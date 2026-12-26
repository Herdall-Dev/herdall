//! Which conversation an agent's window shows. A window can move on to another one (`/new`,
//! `/resume`), and Herdall must not type the answer for one conversation into another.
//!
//! Grok tells every switch with a hook. The other two leave a mark (measured with Antigravity CLI
//! 1.6.4 and Gemini CLI 0.74.1):
//! - Antigravity keeps `presence/<conversation>.lock` open for the conversation on its screen.
//! - Gemini writes into a conversation's chat file as soon as it is resumed, so the window shows
//!   the chat file of its folder that was written last. Versions before 0.39 (`.json` files) do
//!   not, so nothing is typed into them.

use super::host::SessionHost;
use crate::protocol::AgentKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Gemini writes the end of a turn around the hook that tells of it.
const WRITES_AROUND_HOOK: Duration = Duration::from_secs(5);

/// `is_alive` tells whether a session of another window still runs. Blocking. Without a mark the
/// answer is no: then nobody knows what the window shows.
pub fn shows(agent: AgentKind, native_id: &str, host: &SessionHost, is_alive: impl Fn(&SessionHost) -> bool) -> bool {
    match agent {
        AgentKind::Antigravity => host.process.is_some_and(|p| holds_lock(&open_files(p.pid), native_id)),
        AgentKind::Gemini => !host.is_behind && is_newest_chat(host, is_alive),
        _ => !host.is_behind,
    }
}

fn holds_lock(files: &[PathBuf], conversation: &str) -> bool {
    let name = format!("{conversation}.lock");
    files.iter().any(|f| {
        f.file_name().is_some_and(|n| n == name.as_str())
            && f.parent().and_then(Path::file_name).is_some_and(|d| d == "presence")
    })
}

/// Other windows write to the same folder. What one of them wrote says nothing about this window,
/// but a write that none of its hooks explains is a `/resume`, perhaps in this window.
fn is_newest_chat(host: &SessionHost, is_alive: impl Fn(&SessionHost) -> bool) -> bool {
    let Some(chat) = host.chat_file.as_deref().map(Path::new) else {
        return false;
    };
    if chat.extension().is_none_or(|e| e != "jsonl") {
        return false;
    }
    let written = |path: &Path| path.metadata().and_then(|m| m.modified()).ok();
    let last_hook = |host: &SessionHost| {
        SystemTime::UNIX_EPOCH + Duration::from_millis(host.last_event_at_ms.max(0) as u64) + WRITES_AROUND_HOOK
    };
    let (Some(own), Some(folder)) = (written(chat), chat.parent()) else {
        return false;
    };
    // A new Gemini process adds a summary to an older chat; that is no sign of this window.
    let own = own.min(last_hook(host));
    let Ok(files) = std::fs::read_dir(folder) else {
        return false;
    };
    // `session-<time>-<first 8 of the id>.jsonl`
    let is_other_window = |name: &str, at: SystemTime| {
        let stem = name.split('.').next().unwrap_or(name);
        host.elsewhere.iter().any(|(id, other)| {
            id.get(..8).is_some_and(|start| stem.ends_with(start))
                && (at <= last_hook(other) || (other.is_working && is_alive(other)))
        })
    };
    !files.flatten().filter(|file| file.path() != chat).any(|file| {
        let name = file.file_name().to_string_lossy().into_owned();
        name.starts_with("session-")
            && written(&file.path()).is_some_and(|at| at > own && !is_other_window(&name, at))
    })
}

#[cfg(target_os = "linux")]
fn open_files(pid: u32) -> Vec<PathBuf> {
    let Ok(files) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
        return Vec::new();
    };
    files.flatten().filter_map(|f| std::fs::read_link(f.path()).ok()).collect()
}

#[cfg(not(target_os = "linux"))]
fn open_files(pid: u32) -> Vec<PathBuf> {
    let mut lsof = std::process::Command::new("/usr/sbin/lsof");
    lsof.args(["-nP", "-w", "-a", "-p", &pid.to_string(), "-Fn"]);
    let listed = super::terminal::output(lsof, None).unwrap_or_default();
    listed.lines().filter_map(|l| l.strip_prefix('n')).map(PathBuf::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::ProcessIdentity;
    use std::time::{Duration, SystemTime};

    #[test]
    fn antigravity_shows_the_conversation_whose_lock_it_holds() {
        let tmp = tempfile::TempDir::new().unwrap();
        let folder = tmp.path().join("presence");
        std::fs::create_dir(&folder).unwrap();
        // `/new` leaves the old file there, but closes it.
        std::fs::write(folder.join("old.lock"), "").unwrap();
        let _held = std::fs::File::create(folder.join("new.lock")).unwrap();
        let host = SessionHost {
            process: Some(ProcessIdentity { pid: std::process::id(), start_time_usec: 1 }),
            ..Default::default()
        };
        let is_shown = |id: &str, host: &SessionHost| shows(AgentKind::Antigravity, id, host, |_| true);
        assert!(is_shown("new", &host));
        assert!(!is_shown("old", &host));
        assert!(!is_shown("new", &SessionHost::default()));
    }

    #[test]
    fn gemini_shows_the_chat_that_was_written_last() {
        let tmp = tempfile::TempDir::new().unwrap();
        let now = SystemTime::now();
        let ms_ago = |age: u64| chrono::Utc::now().timestamp_millis() - age as i64 * 1000;
        let chat = |id: &str, age: u64, extension: &str| {
            let path = tmp.path().join(format!("session-2026-12-26T07-01-{id}.{extension}"));
            let file = std::fs::File::create(&path).unwrap();
            file.set_modified(now - Duration::from_secs(age)).unwrap();
            path.to_string_lossy().into_owned()
        };
        let is_shown = |host: &SessionHost, is_alive: bool| shows(AgentKind::Gemini, "aaaaaaaa-1", host, |_| is_alive);
        let mine = SessionHost {
            chat_file: Some(chat("aaaaaaaa", 60, "jsonl")),
            last_event_at_ms: ms_ago(60),
            ..Default::default()
        };
        chat("bbbbbbbb", 90, "jsonl");
        assert!(is_shown(&mine, true));
        assert!(!is_shown(&SessionHost { is_behind: true, ..mine.clone() }, true));

        // `/resume` of an older one.
        chat("bbbbbbbb", 30, "jsonl");
        assert!(!is_shown(&mine, true));

        // The other one lives in another window: (its last hook, does it work, is it alive, shown).
        for (hook_age, is_working, is_alive, expected) in [
            (30, false, true, true),
            (30, false, false, true), // that window was closed since
            (50, true, true, true),   // in the middle of a turn
            (50, true, false, false),
            (50, false, true, false), // nobody told of this write: resumed, perhaps here
        ] {
            let other = SessionHost { last_event_at_ms: ms_ago(hook_age), is_working, ..Default::default() };
            let host = SessionHost { elsewhere: vec![("bbbbbbbb-2".into(), other)], ..mine.clone() };
            assert_eq!(is_shown(&host, is_alive), expected, "{hook_age} {is_working} {is_alive}");
        }

        // A summary that a new process adds to this chat does not bring the window back.
        chat("aaaaaaaa", 10, "jsonl");
        assert!(!is_shown(&mine, true));

        // Gemini before 0.39 leaves no mark.
        let old = SessionHost { chat_file: Some(chat("cccccccc", 0, "json")), last_event_at_ms: ms_ago(0), ..Default::default() };
        assert!(!is_shown(&old, true));
        assert!(!is_shown(&SessionHost::default(), true));
    }
}
