use crate::engine::SessionEngine;
use chrono::Utc;
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tokio::sync::watch;

const ACTIVE_POLL_INTERVAL: Duration = Duration::from_millis(500);
const MISSING_DIR_POLL_INTERVAL: Duration = Duration::from_secs(5);
const DIR_RESCAN_TICKS: u32 = 4; // every ~2s when log dir exists
const RECENT_FILE_WINDOW: Duration = Duration::from_secs(10 * 60);
const MAX_TRACKED_LOG_FILES: usize = 8;
const MAX_READ_PER_POLL: usize = 128 * 1024;
const MAX_PARTIAL_LINE_BYTES: usize = 4 * 1024;
const MAX_NEW_FILE_BACKFILL_BYTES: u64 = 64 * 1024;

const ADDED_MARKER: &str = "updatePendingApprovalsQueue: added to queue and marked seen: ";
const REMOVED_MARKER: &str = "updatePendingApprovalsQueue: adding to removed list: ";
const RESPONDED_MARKER: &str = "RespondToSubagentToolConfirmation succeeded for ";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubagentApprovalEvent {
    pub child_conversation_id: String,
    pub pending: bool,
}

/// Strictly extracts Antigravity CLI subagent approval queue transitions from a single log line.
/// Never reads or retains prompts, tool arguments, or other log prose.
pub fn parse_subagent_approval_line(line: &str) -> Option<SubagentApprovalEvent> {
    let (rest, pending) = if let Some(idx) = line.find(ADDED_MARKER) {
        (&line[idx + ADDED_MARKER.len()..], true)
    } else if let Some(idx) = line.find(REMOVED_MARKER) {
        (&line[idx + REMOVED_MARKER.len()..], false)
    } else {
        let idx = line.find(RESPONDED_MARKER)?;
        (&line[idx + RESPONDED_MARKER.len()..], false)
    };

    let conv_id = rest.split_whitespace().next()?.trim();
    if conv_id.len() < 8
        || conv_id.len() > 128
        || !conv_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }

    Some(SubagentApprovalEvent {
        child_conversation_id: conv_id.to_string(),
        pending,
    })
}

struct TrackedLogFile {
    offset: u64,
    partial: Vec<u8>,
}

pub struct AntigravityLogTailer {
    log_dir: PathBuf,
    tracked: HashMap<PathBuf, TrackedLogFile>,
    seeded: bool,
}

impl AntigravityLogTailer {
    pub fn new(home_dir: &Path) -> Self {
        Self {
            log_dir: home_dir.join(".gemini/antigravity-cli/log"),
            tracked: HashMap::new(),
            seeded: false,
        }
    }

    pub fn log_dir_exists(&self) -> bool {
        self.log_dir.is_dir()
    }

    /// Scans `log_dir` for recently modified `cli-*.log` regular files.
    /// On the very first scan (`!seeded`), offsets are initialized to current EOF so historical
    /// approvals from prior sessions are never replayed.
    pub fn refresh_tracked_files(&mut self) {
        let Ok(entries) = fs::read_dir(&self.log_dir) else {
            return;
        };
        let now = SystemTime::now();
        let mut candidates: Vec<(SystemTime, PathBuf, u64)> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !name.starts_with("cli-") || !name.ends_with(".log") {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() || !meta.file_type().is_file() {
                continue;
            }
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            let is_recent = now
                .duration_since(modified)
                .map(|age| age <= RECENT_FILE_WINDOW)
                .unwrap_or(true);
            if is_recent || self.tracked.contains_key(&path) {
                candidates.push((modified, path, meta.len()));
            }
        }

        // Keep newest MAX_TRACKED_LOG_FILES active logs.
        candidates.sort_by_key(|a| std::cmp::Reverse(a.0));
        candidates.truncate(MAX_TRACKED_LOG_FILES);

        let keep: std::collections::HashSet<PathBuf> =
            candidates.iter().map(|(_, p, _)| p.clone()).collect();
        self.tracked.retain(|p, _| keep.contains(p));

        for (_, path, len) in candidates {
            self.tracked.entry(path).or_insert_with(|| {
                let start_offset = if !self.seeded || len > MAX_NEW_FILE_BACKFILL_BYTES {
                    len
                } else {
                    0
                };
                TrackedLogFile {
                    offset: start_offset,
                    partial: Vec::new(),
                }
            });
        }
        self.seeded = true;
    }

    /// Reads newly appended bytes (bounded per file) and returns parsed subagent approval events.
    pub fn poll_events(&mut self) -> Vec<SubagentApprovalEvent> {
        let mut events = Vec::new();
        let mut buf = [0u8; 8192];

        for (path, state) in &mut self.tracked {
            let Ok(mut file) = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
                .open(path)
            else {
                continue;
            };
            let Ok(meta) = file.metadata() else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let file_len = meta.len();
            if file_len < state.offset {
                state.offset = 0;
                state.partial.clear();
            }
            if file_len == state.offset {
                continue;
            }
            if file.seek(SeekFrom::Start(state.offset)).is_err() {
                continue;
            }

            let mut read_total = 0usize;
            let mut chunk_data = Vec::new();
            while read_total < MAX_READ_PER_POLL {
                let max_read = buf.len().min(MAX_READ_PER_POLL - read_total);
                match file.read(&mut buf[..max_read]) {
                    Ok(0) => break,
                    Ok(n) => {
                        chunk_data.extend_from_slice(&buf[..n]);
                        read_total += n;
                        state.offset = state.offset.saturating_add(n as u64);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
            if chunk_data.is_empty() {
                continue;
            }

            let combined = if state.partial.is_empty() {
                chunk_data
            } else {
                let mut merged = Vec::with_capacity(state.partial.len() + chunk_data.len());
                merged.extend_from_slice(&state.partial);
                merged.extend_from_slice(&chunk_data);
                state.partial.clear();
                merged
            };

            let mut start = 0usize;
            for (idx, &b) in combined.iter().enumerate() {
                if b == b'\n' {
                    let line_bytes = combined[start..idx]
                        .strip_suffix(b"\r")
                        .unwrap_or(&combined[start..idx]);
                    if let Ok(line) = std::str::from_utf8(line_bytes) {
                        if let Some(ev) = parse_subagent_approval_line(line) {
                            events.push(ev);
                        }
                    }
                    start = idx + 1;
                }
            }

            if start < combined.len() {
                let rem = &combined[start..];
                if rem.len() <= MAX_PARTIAL_LINE_BYTES {
                    state.partial.extend_from_slice(rem);
                }
            }
        }

        events
    }
}

pub async fn run_antigravity_subagent_log_watcher(
    home_dir: PathBuf,
    engine: SessionEngine,
    mut stop_rx: watch::Receiver<bool>,
) {
    let mut tailer = AntigravityLogTailer::new(&home_dir);
    let mut tick_count: u32 = 0;

    loop {
        if *stop_rx.borrow() {
            break;
        }

        let dir_exists = tailer.log_dir_exists();
        if dir_exists {
            if !tailer.seeded || tick_count.is_multiple_of(DIR_RESCAN_TICKS) {
                tailer.refresh_tracked_files();
            }
            tick_count = tick_count.wrapping_add(1);

            let events = tailer.poll_events();
            if !events.is_empty() {
                let now_ms = Utc::now().timestamp_millis();
                for ev in events {
                    let _ = engine
                        .report_antigravity_subagent_approval(
                            ev.child_conversation_id,
                            ev.pending,
                            now_ms,
                        )
                        .await;
                }
            }
        }

        let sleep_dur = if dir_exists {
            ACTIVE_POLL_INTERVAL
        } else {
            MISSING_DIR_POLL_INTERVAL
        };
        tokio::select! {
            biased;
            _ = stop_rx.changed() => {
                if *stop_rx.borrow() {
                    break;
                }
            }
            _ = tokio::time::sleep(sleep_dur) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;

    #[test]
    fn parses_subagent_approval_queue_lines_strictly() {
        let added = "I1212 00:20:47.210498    2255 subagent_manager.go:1003] updatePendingApprovalsQueue: added to queue and marked seen: 8d8c1a16-0edf-44a5-bb28-6c9927feea4f step 286";
        assert_eq!(
            parse_subagent_approval_line(added),
            Some(SubagentApprovalEvent {
                child_conversation_id: "8d8c1a16-0edf-44a5-bb28-6c9927feea4f".into(),
                pending: true,
            })
        );

        let removed = "I1212 00:20:50.078619  390711 subagent_manager.go:957] updatePendingApprovalsQueue: adding to removed list: 8d8c1a16-0edf-44a5-bb28-6c9927feea4f step 286";
        assert_eq!(
            parse_subagent_approval_line(removed),
            Some(SubagentApprovalEvent {
                child_conversation_id: "8d8c1a16-0edf-44a5-bb28-6c9927feea4f".into(),
                pending: false,
            })
        );

        let responded = "I1212 00:20:50.077700  390769 subagent_manager.go:1153] TriggerSubagentApprovalFast: RespondToSubagentToolConfirmation succeeded for 8d8c1a16-0edf-44a5-bb28-6c9927feea4f step 286";
        assert_eq!(
            parse_subagent_approval_line(responded),
            Some(SubagentApprovalEvent {
                child_conversation_id: "8d8c1a16-0edf-44a5-bb28-6c9927feea4f".into(),
                pending: false,
            })
        );

        assert_eq!(parse_subagent_approval_line("unrelated log line"), None);
        assert_eq!(
            parse_subagent_approval_line("updatePendingApprovalsQueue: added to queue and marked seen: ../bad"),
            None
        );
    }

    #[test]
    fn tailer_skips_historical_lines_catches_new_appends_and_ignores_symlinks() {
        let tmp = TempDir::new().unwrap();
        let log_dir = tmp.path().join(".gemini/antigravity-cli/log");
        fs::create_dir_all(&log_dir).unwrap();

        let existing = log_dir.join("cli-20261212_000001.log");
        fs::write(
            &existing,
            "I1212 00:00:01.000000 1 subagent_manager.go:1003] updatePendingApprovalsQueue: added to queue and marked seen: 11111111-1111-1111-1111-111111111111 step 1\n",
        )
        .unwrap();

        // Symlink MUST be ignored
        let outside = tmp.path().join("outside.log");
        fs::write(&outside, "").unwrap();
        std::os::unix::fs::symlink(&outside, log_dir.join("cli-20261212_999999.log")).unwrap();

        let mut tailer = AntigravityLogTailer::new(tmp.path());
        tailer.refresh_tracked_files();
        // Historical line before daemon start MUST NOT replay
        assert!(tailer.poll_events().is_empty());

        // Appending a new approval & resolution is detected incrementally (even across partial writes)
        let mut f = OpenOptions::new().append(true).open(&existing).unwrap();
        write!(
            f,
            "I1212 00:10:00.000000 1 subagent_manager.go:1003] updatePendingApprovalsQueue: added to queue and marked seen: 8d8c1a16-0edf-44a5-bb28-"
        )
        .unwrap();
        f.flush().unwrap();
        assert!(tailer.poll_events().is_empty());

        writeln!(f, "6c9927feea4f step 42").unwrap();
        f.flush().unwrap();
        assert_eq!(
            tailer.poll_events(),
            vec![SubagentApprovalEvent {
                child_conversation_id: "8d8c1a16-0edf-44a5-bb28-6c9927feea4f".into(),
                pending: true,
            }]
        );

        // Brand-new cli-*.log created after startup reads from offset 0
        let newer = log_dir.join("cli-20261212_001005.log");
        fs::write(
            &newer,
            "I1212 00:10:05.000000 1 subagent_manager.go:957] updatePendingApprovalsQueue: adding to removed list: 8d8c1a16-0edf-44a5-bb28-6c9927feea4f step 42\n",
        )
        .unwrap();
        tailer.refresh_tracked_files();
        assert_eq!(
            tailer.poll_events(),
            vec![SubagentApprovalEvent {
                child_conversation_id: "8d8c1a16-0edf-44a5-bb28-6c9927feea4f".into(),
                pending: false,
            }]
        );
    }
}
