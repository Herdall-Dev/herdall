use crate::cli::{api_base, local_sse_client, render_sessions_table};
use crate::engine::{ENDED_VISIBLE_MS, IDLE_VISIBLE_MS};
use crate::paths::HerdallPaths;
use crate::protocol::{SessionSnapshot, SessionStatus, StreamEvent};
use anyhow::{Context, Result};
use chrono::Utc;
use std::collections::HashMap;
use std::io::Write;
use std::time::Duration;
use tokio_stream::StreamExt;

fn redraw(sessions: &HashMap<String, SessionSnapshot>, include_ended: bool, status_note: &str) {
    let now_ms = Utc::now().timestamp_millis();
    let mut list: Vec<SessionSnapshot> = sessions
        .values()
        .filter(|s| {
            if include_ended || s.kept_open {
                return true;
            }
            match s.status {
                SessionStatus::Ended => now_ms - s.last_event_at_ms <= ENDED_VISIBLE_MS,
                SessionStatus::Idle | SessionStatus::Stale | SessionStatus::Error => {
                    now_ms - s.last_event_at_ms <= IDLE_VISIBLE_MS
                }
                SessionStatus::Running | SessionStatus::WaitingInput => true,
            }
        })
        .cloned()
        .collect();
    list.sort_by_key(|a| std::cmp::Reverse(a.last_event_at_ms));

    let mut stdout = std::io::stdout().lock();
    let _ = write!(
        stdout,
        "\x1b[2J\x1b[Hherdall watch — {} {} (Ctrl+C to exit)\n\n{}",
        Utc::now().format("%H:%M:%S UTC"),
        status_note,
        render_sessions_table(&list)
    );
    let _ = stdout.flush();
}

#[derive(Default)]
struct SseFrameParser {
    buf: Vec<u8>,
    event_id: Option<String>,
    data_lines: Vec<String>,
}

impl SseFrameParser {
    /// Buffers raw bytes and decodes UTF-8 only on complete `\n`-delimited lines so multi-byte
    /// characters (`→`, Turkish letters, emoji) split across TCP chunks never corrupt.
    fn feed(&mut self, chunk: &[u8]) -> Vec<(Option<String>, String)> {
        self.buf.extend_from_slice(chunk);
        let mut frames = Vec::new();
        while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
            let mut line_bytes: Vec<u8> = self.buf.drain(..=pos).collect();
            line_bytes.pop(); // '\n'
            if line_bytes.last() == Some(&b'\r') {
                line_bytes.pop();
            }
            let line = String::from_utf8_lossy(&line_bytes);
            if line.is_empty() {
                if !self.data_lines.is_empty() {
                    let data = self.data_lines.join("\n");
                    self.data_lines.clear();
                    frames.push((self.event_id.take(), data));
                }
                continue;
            }
            if line.starts_with(':') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("id:") {
                let id = rest.trim();
                if !id.is_empty() {
                    self.event_id = Some(id.to_string());
                }
            } else if let Some(rest) = line.strip_prefix("data:") {
                self.data_lines
                    .push(rest.strip_prefix(' ').unwrap_or(rest).to_string());
            }
        }
        frames
    }
}

pub async fn run_watch(paths: &HerdallPaths, port: u16, include_ended: bool) -> Result<()> {
    let client = local_sse_client()?;
    let base = api_base(port);
    let url = format!("{base}/v1/stream?include_ended={include_ended}");

    let mut sessions: HashMap<String, SessionSnapshot> = HashMap::new();
    let mut last_event_id: Option<String> = None;
    let mut backoff = Duration::from_millis(500);
    let mut tick = tokio::time::interval_at(
        tokio::time::Instant::now() + Duration::from_secs(5),
        Duration::from_secs(5),
    );

    loop {
        let token = paths
            .read_token()
            .context("could not read auth.token — is herdall daemon running?")?;
        let mut req = client.get(&url).bearer_auth(&token);
        if let Some(ref id) = last_event_id {
            req = req.header("Last-Event-ID", id);
        }

        let resp = tokio::select! {
            _ = tokio::signal::ctrl_c() => return Ok(()),
            res = req.send() => res,
        };

        let resp = match resp {
            Ok(r) if r.status().is_success() => {
                backoff = Duration::from_millis(500);
                r
            }
            Ok(r) => {
                redraw(
                    &sessions,
                    include_ended,
                    &format!("[reconnecting: HTTP {}]", r.status()),
                );
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => return Ok(()),
                    _ = tokio::time::sleep(backoff) => {}
                }
                backoff = (backoff * 2).min(Duration::from_secs(5));
                continue;
            }
            Err(_) => {
                // Never log raw URL/headers that could contain credentials.
                redraw(
                    &sessions,
                    include_ended,
                    &format!("[daemon unreachable at {base}, retrying...]"),
                );
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => return Ok(()),
                    _ = tokio::time::sleep(backoff) => {}
                }
                backoff = (backoff * 2).min(Duration::from_secs(5));
                continue;
            }
        };

        let mut parser = SseFrameParser::default();
        let mut stream = resp.bytes_stream();

        loop {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => return Ok(()),
                _ = tick.tick() => {
                    redraw(&sessions, include_ended, "[live]");
                }
                chunk = stream.next() => {
                    match chunk {
                        Some(Ok(bytes)) => {
                            let mut changed = false;
                            for (id, data) in parser.feed(&bytes) {
                                if let Some(eid) = id {
                                    last_event_id = Some(eid);
                                }
                                if let Ok(ev) = serde_json::from_str::<StreamEvent>(&data) {
                                    match ev {
                                        StreamEvent::InitialSnapshot { sessions: init, .. } => {
                                            sessions.clear();
                                            for s in init {
                                                sessions.insert(s.session_key.clone(), s);
                                            }
                                            changed = true;
                                        }
                                        StreamEvent::SessionUpdated { session, .. } => {
                                            sessions.insert(session.session_key.clone(), *session);
                                            changed = true;
                                        }
                                        StreamEvent::SessionRemoved { session_key, .. } => {
                                            sessions.remove(&session_key);
                                            changed = true;
                                        }
                                        StreamEvent::EventAppended { .. }
                                        | StreamEvent::QuotasUpdated { .. }
                                        | StreamEvent::FlightLogUpdated { .. }
                                        | StreamEvent::HostPowerUpdated { .. } => {}
                                    }
                                }
                            }
                            if changed {
                                redraw(&sessions, include_ended, "[live]");
                            }
                        }
                        Some(Err(_)) | None => {
                            redraw(&sessions, include_ended, "[stream closed, reconnecting...]");
                            break;
                        }
                    }
                }
            }
        }

        tokio::select! {
            _ = tokio::signal::ctrl_c() => return Ok(()),
            _ = tokio::time::sleep(backoff) => {}
        }
        backoff = (backoff * 2).min(Duration::from_secs(5));
    }
}
