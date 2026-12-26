//! Which conversation an agent's window shows. A window can move on to another one (`/new`,
//! `/resume`), and Herdall must not type the answer for one conversation into another.
//!
//! Grok tells every switch with a hook. The other two leave a mark (measured with Antigravity CLI
//! 1.6.4 and Gemini CLI 0.74.1):
//! - Antigravity keeps `presence/<conversation>.lock` open for the conversation on its screen.
//! - Gemini writes into a conversation's chat file as soon as it is resumed, so the window shows
//!   the chat file of its folder that was written last.

use super::host::SessionHost;
use crate::protocol::AgentKind;
use std::path::{Path, PathBuf};

/// `is_alive` tells whether a session of another window still runs. Blocking. Without a mark the
/// answer is no: then nobody knows what the window shows.
pub fn shows(agent: AgentKind, native_id: &str, host: &SessionHost, is_alive: impl Fn(&SessionHost) -> bool) -> bool {
    match agent {
        AgentKind::Antigravity => host.process.is_some_and(|p| holds_lock(&open_files(p.pid), native_id)),
        AgentKind::Gemini => host.chat_file.as_deref().is_some_and(|chat| {
            let others: Vec<&str> =
                host.elsewhere.iter().filter(|(_, other)| is_alive(other)).map(|(id, _)| id.as_str()).collect();
            is_newest_chat(Path::new(chat), &others)
        }),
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

/// `others` are conversations in other windows, which write to the same folder.
fn is_newest_chat(chat: &Path, others: &[&str]) -> bool {
    let written = |path: &Path| path.metadata().and_then(|m| m.modified()).ok();
    let (Some(own), Some(folder)) = (written(chat), chat.parent()) else {
        return false;
    };
    let Ok(files) = std::fs::read_dir(folder) else {
        return false;
    };
    // `session-<time>-<first 8 of the id>.jsonl`, `.json` in older versions.
    let is_other_window = |name: &str| {
        let stem = name.split('.').next().unwrap_or(name);
        others.iter().any(|id| id.get(..8).is_some_and(|start| stem.ends_with(start)))
    };
    !files.flatten().any(|file| {
        let name = file.file_name().to_string_lossy().into_owned();
        name.starts_with("session-")
            && !is_other_window(&name)
            && written(&file.path()).is_some_and(|at| at > own)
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
        let chat = |id: &str, age: u64| {
            let path = tmp.path().join(format!("session-2026-12-26T07-01-{id}.jsonl"));
            let file = std::fs::File::create(&path).unwrap();
            file.set_modified(SystemTime::now() - Duration::from_secs(age)).unwrap();
            path.to_string_lossy().into_owned()
        };
        let mine = SessionHost { chat_file: Some(chat("aaaaaaaa", 60)), ..Default::default() };
        let is_shown = |host: &SessionHost, is_alive: bool| shows(AgentKind::Gemini, "aaaaaaaa-1", host, |_| is_alive);
        chat("bbbbbbbb", 90);
        assert!(is_shown(&mine, true));
        // `/resume` of an older one, or the work of another window in this folder.
        chat("bbbbbbbb", 30);
        assert!(!is_shown(&mine, true));
        let elsewhere = vec![("bbbbbbbb-2".to_string(), SessionHost::default())];
        let with_other = SessionHost { elsewhere, ..mine.clone() };
        assert!(is_shown(&with_other, true));
        assert!(!is_shown(&with_other, false));
        assert!(!is_shown(&SessionHost::default(), true));
    }
}
