//! Which quiet sessions are still open on the computer, and the history of the others.
//!
//! A session counts as open when its own window still runs, or when the app it belongs to still
//! lists it. Where nobody can tell, it does not count: it leaves the list after its usual time and
//! is found in the history.

use crate::handoff::extract_native_session_id;
use crate::open_reply::dispatch::ReplyDesk;
use crate::open_reply::host::HostState;
use crate::protocol::{AgentKind, AgentSurface, SessionSnapshot, SessionStatus};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tokio::sync::watch;

const LOOK_EVERY: Duration = Duration::from_secs(10);
/// An app lists every session that was never archived, and a shared server outlives its windows:
/// there only recent sessions count, or the list would fill up with old ones.
const RECENT_MS: i64 = 7 * 24 * 60 * 60 * 1000;
const HISTORY_PAGE: usize = 50;
const MAX_APP_FILE_BYTES: u64 = 4 * 1024 * 1024;

/// What is known about the place of one session.
#[derive(Debug, Clone, Copy, Default)]
struct Place {
    /// Whether the app it belongs to still lists it. None without such an app.
    listed_in_app: Option<bool>,
    /// Its window holds a reply channel open.
    has_channel: bool,
    /// None when no hook ever told the session's process.
    process: Option<HostState>,
    /// Its window went on to another conversation.
    is_behind: bool,
    is_unloaded: bool,
}

fn is_open(s: &SessionSnapshot, place: Place, now_ms: i64) -> bool {
    let is_recent = now_ms - s.last_event_at_ms <= RECENT_MS;
    if let Some(is_listed) = place.listed_in_app {
        return is_listed && is_recent;
    }
    if place.has_channel {
        return true;
    }
    if s.status == SessionStatus::Ended {
        return false;
    }
    match place.process {
        None | Some(HostState::Gone | HostState::Cursor) => false,
        Some(HostState::CodexServer | HostState::GrokLeader) => !place.is_unloaded && is_recent,
        Some(HostState::Own) => {
            !place.is_behind
                && match s.agent {
                    // The process is the whole editor or app, not this conversation.
                    AgentKind::Windsurf | AgentKind::Devin | AgentKind::Custom => false,
                    AgentKind::Antigravity | AgentKind::Grok | AgentKind::Cline => {
                        !matches!(s.surface, AgentSurface::Desktop | AgentSurface::Ide)
                    }
                    // Can be a server that nobody looks at.
                    AgentKind::Opencode => is_recent,
                    AgentKind::Claude | AgentKind::Codex | AgentKind::Gemini => true,
                }
        }
    }
}

/// Claude Desktop keeps one small file per session, with the id of the Claude Code session in it
/// and whether the user archived it. Nothing else is read from them.
#[derive(Default)]
struct ClaudeDesktop {
    files: HashMap<PathBuf, (SystemTime, u64, Option<DesktopSession>)>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DesktopSession {
    cli_session_id: String,
    #[serde(default)]
    is_archived: bool,
}

impl ClaudeDesktop {
    /// Claude Code session id to "still listed". Reads only files that changed since last time.
    fn sessions(&mut self, home: &Path) -> HashMap<String, bool> {
        let mut files = HashMap::new();
        for base in ["Library/Application Support/Claude", ".config/Claude"] {
            // <account>/<organization>/local_<id>.json
            for path in children(&home.join(base).join("claude-code-sessions"))
                .iter()
                .flat_map(|account| children(account))
                .flat_map(|organization| children(&organization))
            {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if !name.starts_with("local_") || !name.ends_with(".json") {
                    continue;
                }
                let Ok(meta) = path.symlink_metadata() else {
                    continue;
                };
                let Some(changed) = meta.modified().ok().filter(|_| meta.is_file()) else {
                    continue;
                };
                let known = self.files.remove(&path).filter(|(at, len, _)| (*at, *len) == (changed, meta.len()));
                let entry = known.unwrap_or_else(|| (changed, meta.len(), read_desktop_session(&path)));
                files.insert(path, entry);
            }
        }
        self.files = files;
        let mut listed = HashMap::new();
        for session in self.files.values().filter_map(|(_, _, s)| s.as_ref()) {
            *listed.entry(session.cli_session_id.clone()).or_insert(false) |= !session.is_archived;
        }
        listed
    }
}

fn read_desktop_session(path: &Path) -> Option<DesktopSession> {
    let mut text = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_APP_FILE_BYTES)
        .read_to_end(&mut text)
        .ok()?;
    serde_json::from_slice(&text).ok()
}

fn children(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|e| e.path()).collect())
        .unwrap_or_default()
}

/// Codex moves the file of an archived session (`rollout-<time>-<id>.jsonl`) to its own folder.
#[derive(Default)]
struct CodexArchive {
    names: HashMap<PathBuf, Vec<String>>,
}

impl CodexArchive {
    fn holds(&mut self, codex_home: &Path, id: &str) -> bool {
        self.names
            .entry(codex_home.to_path_buf())
            .or_insert_with(|| {
                children(&codex_home.join("archived_sessions"))
                    .iter()
                    .filter_map(|p| Some(p.file_name()?.to_str()?.to_string()))
                    .collect()
            })
            .iter()
            .any(|name| name.contains(id))
    }
}

/// Keeps the engine told which sessions are open.
pub async fn keep_open_sessions(desk: ReplyDesk, mut stop: watch::Receiver<bool>) {
    let mut look = tokio::time::interval(LOOK_EVERY);
    look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut desktop = ClaudeDesktop::default();
    loop {
        tokio::select! {
            biased;
            _ = stop.changed() => return,
            _ = look.tick() => {}
        }
        let now_ms = chrono::Utc::now().timestamp_millis();
        let Ok((open, back)) = open_now(&desk, desktop, now_ms).await else {
            return;
        };
        desktop = back;
        if desk.engine.set_open_sessions(open, now_ms).await.is_err() {
            return;
        }
    }
}

async fn open_now(
    desk: &ReplyDesk,
    mut desktop: ClaudeDesktop,
    now_ms: i64,
) -> Result<(HashSet<String>, ClaudeDesktop)> {
    let sessions = desk.engine.list_session_hosts().await?;
    let desk = desk.clone();
    Ok(tokio::task::spawn_blocking(move || {
        let in_desktop = |s: &SessionSnapshot| s.agent == AgentKind::Claude && s.surface == AgentSurface::Desktop;
        let desktop_sessions = if sessions.iter().any(|(s, _)| in_desktop(s)) {
            desktop.sessions(&desk.home_dir)
        } else {
            HashMap::new()
        };
        let mut codex = CodexArchive::default();
        let open = sessions
            .into_iter()
            .filter(|(s, host)| {
                let id = extract_native_session_id(s.agent, &s.session_key).unwrap_or_default();
                let listed_in_app = if id.is_empty() {
                    None
                } else if in_desktop(s) {
                    desktop_sessions.get(&id).copied()
                } else if s.agent == AgentKind::Codex {
                    let home = host.codex_home.as_ref().map_or_else(|| desk.home_dir.join(".codex"), PathBuf::from);
                    if codex.holds(&home, &id) {
                        Some(false)
                    } else {
                        (s.surface == AgentSurface::Desktop).then_some(true)
                    }
                } else {
                    None
                };
                let place = Place {
                    listed_in_app,
                    has_channel: desk.replies.channel_status(&s.session_key).is_some(),
                    process: host.process.map(|p| desk.replies.hosts.state(p)),
                    is_behind: host.is_behind,
                    is_unloaded: desk.replies.is_unloaded(&s.session_key),
                };
                is_open(s, place, now_ms)
            })
            .map(|(s, _)| s.session_key)
            .collect();
        (open, desktop)
    })
    .await?)
}

/// `GET /v1/history` and the relay's `history_res`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryResponse {
    /// Newest first. All are old news (`kept_open`), with `reply_route` as it is right now.
    pub sessions: Vec<SessionSnapshot>,
    /// Older ones exist: ask again with `before_ms` = `last_event_at_ms` of the last one.
    pub has_more: bool,
}

/// Where a page of about `max` ends. Never between two of the same time: the next page starts
/// below the time of the last one.
pub(crate) fn page_end<T>(items: &[T], max: usize, time: impl Fn(&T) -> i64) -> usize {
    let mut end = max.min(items.len());
    while end > 0 && end < items.len() && time(&items[end]) == time(&items[end - 1]) {
        end += 1;
    }
    end
}

/// One page of the sessions that are not in the list.
pub async fn history(desk: &ReplyDesk, before_ms: Option<i64>, now_ms: i64) -> Result<HistoryResponse> {
    let mut found = desk.engine.list_history(before_ms, now_ms).await?;
    let end = page_end(&found, HISTORY_PAGE, |(s, _)| s.last_event_at_ms);
    let has_more = found.len() > end;
    found.truncate(end);
    let sessions = desk
        .routes(found)
        .await
        .into_iter()
        .map(|(mut session, _, _, route)| {
            // Nobody knows its process, and it left the list: a note would wait there for nobody.
            session.reply_route = Some(route.unwrap_or("closed").to_string());
            session.kept_open = true;
            session
        })
        .collect();
    Ok(HistoryResponse { sessions, has_more })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 24 * 60 * 60 * 1000;

    #[test]
    fn a_page_never_ends_between_two_of_the_same_time() {
        let end = |times: &[i64], max| page_end(times, max, |t| *t);
        assert_eq!(end(&[9, 8, 7], 2), 2);
        assert_eq!(end(&[9, 8, 8, 8, 7], 2), 4);
        assert_eq!(end(&[8, 8], 1), 2);
        assert_eq!((end(&[], 5), end(&[9, 8], 5)), (0, 2));
    }

    fn session(agent: AgentKind, surface: AgentSurface, status: SessionStatus) -> SessionSnapshot {
        let mut s: SessionSnapshot = serde_json::from_value(serde_json::json!({
            "session_key": format!("{}:s", agent.as_str()), "agent": agent, "surface": surface,
            "status": status, "project_name": "demo", "started_at_ms": 0, "last_event_at_ms": 0,
            "status_changed_at_ms": 0, "seq": 1, "turn_seq": 1
        }))
        .unwrap();
        s.last_event_at_ms = 100 * DAY;
        s
    }

    #[test]
    fn a_window_is_open_while_its_own_process_shows_the_session() {
        use AgentSurface::{Cli, Desktop, Ide};
        use HostState::*;
        let days = |days: i64| (100 + days) * DAY;
        let of = |agent, surface, process, now| {
            let place = Place { process, ..Default::default() };
            is_open(&session(agent, surface, SessionStatus::Idle), place, now)
        };
        for agent in [AgentKind::Claude, AgentKind::Codex, AgentKind::Gemini, AgentKind::Grok, AgentKind::Antigravity] {
            assert!(of(agent, Cli, Some(Own), days(20)), "{agent:?}");
            assert!(!of(agent, Cli, Some(Gone), days(0)), "{agent:?}");
            assert!(!of(agent, Cli, None, days(0)), "{agent:?}");
        }
        // An editor that runs says nothing about one conversation in it.
        assert!(of(AgentKind::Claude, Ide, Some(Own), days(1)));
        for (agent, surface) in [
            (AgentKind::Windsurf, Ide),
            (AgentKind::Cline, Ide),
            (AgentKind::Antigravity, Desktop),
            (AgentKind::Custom, Cli),
        ] {
            assert!(!of(agent, surface, Some(Own), days(0)), "{agent:?}");
        }
        assert!(!of(AgentKind::Grok, Cli, Some(Cursor), days(0)));
        // Shared servers outlive their windows.
        for (agent, process) in [(AgentKind::Codex, CodexServer), (AgentKind::Grok, GrokLeader), (AgentKind::Opencode, Own)] {
            assert!(of(agent, Cli, Some(process), days(7)) && !of(agent, Cli, Some(process), days(8)));
        }

        let claude = session(AgentKind::Claude, Cli, SessionStatus::Idle);
        let here = Place { process: Some(Own), ..Default::default() };
        assert!(!is_open(&claude, Place { is_behind: true, ..here }, days(0)), "the window went on");
        let ended = session(AgentKind::Claude, Cli, SessionStatus::Ended);
        assert!(!is_open(&ended, here, days(0)));
        assert!(is_open(&ended, Place { has_channel: true, ..Default::default() }, days(0)));
    }

    #[test]
    fn an_app_that_lists_its_sessions_has_the_last_word() {
        let ended = session(AgentKind::Claude, AgentSurface::Desktop, SessionStatus::Ended);
        let listed = Place { listed_in_app: Some(true), ..Default::default() };
        assert!(is_open(&ended, listed, 107 * DAY) && !is_open(&ended, listed, 108 * DAY));
        let archived = Place {
            listed_in_app: Some(false),
            process: Some(HostState::Own),
            has_channel: true,
            ..Default::default()
        };
        assert!(!is_open(&ended, archived, 100 * DAY));
    }

    #[test]
    fn reads_the_archive_marks_of_claude_desktop_and_codex() {
        let home = tempfile::TempDir::new().unwrap();
        let dir = home.path().join("Library/Application Support/Claude/claude-code-sessions/account/org");
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
        write("local_1.json", r#"{"cliSessionId":"a","isArchived":false,"title":"x"}"#);
        write("local_2.json", r#"{"cliSessionId":"b","isArchived":true}"#);
        write("local_3.json", r#"{"sessionId":"not started"}"#);
        write("local_4.json", "{ half a fi");
        write("tasks.json", r#"{"cliSessionId":"c","isArchived":false}"#);
        // The same session again, archived only once.
        write("local_5.json", r#"{"cliSessionId":"a","isArchived":true}"#);
        let mut desktop = ClaudeDesktop::default();
        let listed = HashMap::from([("a".to_string(), true), ("b".to_string(), false)]);
        assert_eq!(desktop.sessions(home.path()), listed);
        assert_eq!(desktop.sessions(home.path()), listed);

        write("local_1.json", r#"{"cliSessionId":"a","isArchived":true, "title":"x"}"#);
        std::fs::remove_file(dir.join("local_2.json")).unwrap();
        assert_eq!(desktop.sessions(home.path()), HashMap::from([("a".to_string(), false)]));

        let codex = home.path().join(".codex");
        std::fs::create_dir_all(codex.join("archived_sessions")).unwrap();
        std::fs::write(codex.join("archived_sessions/rollout-2026-12-01T10-00-00-id-1.jsonl"), "").unwrap();
        let mut archive = CodexArchive::default();
        assert!(archive.holds(&codex, "id-1") && !archive.holds(&codex, "id-2"));
        assert!(!archive.holds(Path::new("/nowhere"), "id-1"));
    }
}
