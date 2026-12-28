//! Which conversation an agent's window shows. A window can move on to another one (`/new`,
//! `/resume`), and Herdall must not type the answer for one conversation into another.
//!
//! What tells it (measured with Grok Build 1.0.116, Antigravity CLI 1.6.4 and Gemini CLI 0.74.1):
//! - Grok keeps every conversation of the window loaded, with its `events.jsonl` open, and moves
//!   between them without a word. So only a window with one conversation is sure to show it.
//! - Antigravity keeps `presence/<conversation>.lock` open for the conversation on its screen.
//! - Gemini writes into a conversation's chat file as soon as it is resumed, so the window shows
//!   the chat file of its folder that was written last. What another window wrote is no sign, but
//!   each resume adds a line of its own (`RESUMED`): one more of them than windows that are known to
//!   have opened the conversation, and it may be this window that shows it. Versions before 0.39
//!   (`.json` files) leave no mark, so nothing is typed into them.

use super::host::SessionHost;
use crate::protocol::AgentKind;
use std::collections::HashSet;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Gemini writes the end of a turn around the hook that tells of it.
const WRITES_AROUND_HOOK: Duration = Duration::from_secs(5);

/// How the line begins that Gemini (0.39 to 0.74.1) adds to a chat file when it opens it again, and
/// also after it compressed the conversation.
const RESUMED: &str = r#"{"$set":{"sessionId":"#;
/// Gemini puts a chat file it could not read aside under this name and the time in milliseconds,
/// and then opens the conversation without that line.
const PUT_ASIDE: &str = ".jsonl.unreadable-";

/// `is_alive` tells whether a session of another window still runs. Blocking. Without a mark the
/// answer is no: then nobody knows what the window shows.
pub fn shows(agent: AgentKind, native_id: &str, host: &SessionHost, is_alive: impl Fn(&SessionHost) -> bool) -> bool {
    match agent {
        AgentKind::Antigravity => host.process.is_some_and(|p| holds_lock(&open_files(p.pid), native_id)),
        AgentKind::Gemini => !host.is_behind && is_newest_chat(host, is_alive),
        AgentKind::Grok => {
            !host.is_behind && host.process.is_some_and(|p| is_only_loaded(&open_files(p.pid), native_id))
        }
        _ => !host.is_behind,
    }
}

/// `<...>/sessions/<folder>/<conversation>/events.jsonl`. A subagent has one too while it works.
fn is_only_loaded(files: &[PathBuf], conversation: &str) -> bool {
    let mut loaded = files
        .iter()
        .filter(|f| f.file_name().is_some_and(|n| n == "events.jsonl"))
        .filter_map(|f| f.parent()?.file_name())
        .peekable();
    loaded.peek().is_some() && loaded.all(|id| id == conversation)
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
    let is_other_window = |name: &str, path: &Path, at: SystemTime| {
        let stem = name.split('.').next().unwrap_or(name);
        host.elsewhere.iter().any(|(id, other)| {
            id.get(..8).is_some_and(|start| stem.ends_with(start))
                && (at <= last_hook(other) || (other.is_working && is_alive(other)))
                && resumed_since(path, host.last_event_at_ms).is_some_and(|resumed| {
                    resumed <= other.opened_at_ms.iter().filter(|at| **at > host.last_event_at_ms).count()
                })
        })
    };
    !files.flatten().filter(|file| file.path() != chat).any(|file| {
        let name = file.file_name().to_string_lossy().into_owned();
        if let Some((_, at)) = name.split_once(PUT_ASIDE) {
            return at.parse::<i64>().map_or(true, |at| at > host.last_event_at_ms);
        }
        name.starts_with("session-")
            && written(&file.path()).is_some_and(|at| at > own && !is_other_window(&name, &file.path(), at))
    })
}

/// How often the conversation in this file was opened again, leaving out what surely happened before
/// `since_ms`: the line has no time, but a message that came after it has. `None` when the file
/// cannot be read.
fn resumed_since(chat: &Path, since_ms: i64) -> Option<usize> {
    #[derive(serde::Deserialize)]
    struct Message {
        id: String,
        timestamp: chrono::DateTime<chrono::Utc>,
    }
    let mut resumed = 0;
    let mut seen = HashSet::new();
    for line in BufReader::new(std::fs::File::open(chat).ok()?).lines() {
        let line = line.ok()?;
        if line.starts_with(RESUMED) {
            resumed += 1;
        } else if let Ok(message) = serde_json::from_str::<Message>(&line) {
            // Written again when its tools end, still with the time of its beginning.
            if seen.insert(message.id) && message.timestamp.timestamp_millis() <= since_ms {
                resumed = 0;
            }
        }
    }
    Some(resumed)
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
    fn a_grok_window_with_two_conversations_may_show_either() {
        let tmp = tempfile::TempDir::new().unwrap();
        let open = |id: &str| {
            let folder = tmp.path().join("sessions/%2Ftmp").join(id);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::File::create(folder.join("events.jsonl")).unwrap()
        };
        let host = SessionHost {
            process: Some(ProcessIdentity { pid: std::process::id(), start_time_usec: 1 }),
            ..Default::default()
        };
        let is_shown = |id: &str| shows(AgentKind::Grok, id, &host, |_| true);
        assert!(!is_shown("one"), "no mark, no paste");
        let _one = open("one");
        assert!(is_shown("one") && !is_shown("two"));
        // `/new`, and later perhaps `/resume` back, which no hook tells.
        let _two = open("two");
        assert!(!is_shown("one") && !is_shown("two"));
    }

    /// Measured with Gemini 0.39 and 0.74.1: the other window works on a conversation, and this
    /// window opens the very same one.
    #[test]
    fn gemini_tells_a_conversation_that_this_window_opened_from_one_that_another_works_on() {
        let tmp = tempfile::TempDir::new().unwrap();
        let now = chrono::Utc::now().timestamp_millis();
        let ago = |seconds: i64| now - seconds * 1000;
        let message = |id: &str, seconds: i64| {
            let at = chrono::DateTime::from_timestamp_millis(ago(seconds)).unwrap().to_rfc3339();
            format!(r#"{{"id":"{id}","timestamp":"{at}","type":"user","content":"x"}}"#)
        };
        let resumed = || r#"{"$set":{"sessionId":"bbbbbbbb-2"}}"#.to_string();
        let mine = tmp.path().join("session-2026-12-26T07-01-aaaaaaaa.jsonl");
        std::fs::write(&mine, "").unwrap();
        std::fs::File::options().append(true).open(&mine).unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(60)).unwrap();
        // This window spoke last a minute ago, the other one just now.
        let is_shown = |lines: &[String], opened: &[i64]| {
            std::fs::write(tmp.path().join("session-2026-12-26T07-01-bbbbbbbb.jsonl"), lines.join("\n")).unwrap();
            let other = SessionHost {
                last_event_at_ms: now,
                opened_at_ms: opened.iter().map(|s| ago(*s)).collect(),
                ..Default::default()
            };
            let host = SessionHost {
                chat_file: Some(mine.to_string_lossy().into_owned()),
                last_event_at_ms: ago(60),
                elsewhere: vec![("bbbbbbbb-2".into(), other)],
                ..Default::default()
            };
            shows(AgentKind::Gemini, "aaaaaaaa-1", &host, |_| true)
        };
        assert!(is_shown(&[message("1", 90), message("2", 5)], &[]));
        assert!(!is_shown(&[message("1", 90), resumed(), message("2", 5)], &[]), "nobody told of it");
        // `gemini --resume`, or a prompt after `/resume`, in the other window.
        assert!(is_shown(&[message("1", 90), resumed(), message("2", 5)], &[10]));
        assert!(!is_shown(&[message("1", 90), resumed(), resumed(), message("2", 5)], &[10]));
        // Before this window's last word. Then the conversation of this window was its own.
        assert!(is_shown(&[message("1", 90), resumed(), message("2", 70), message("3", 5)], &[80]));
        assert!(!is_shown(&[message("1", 90), message("2", 70), resumed(), message("3", 5)], &[80]));
        // The end of a tool writes an old message once more; it proves nothing.
        assert!(!is_shown(&[message("1", 90), resumed(), message("1", 90)], &[]));

        // A damaged chat file is put aside, and the conversation goes on without the line.
        let aside = tmp.path().join(format!("session-2026-12-26T07-01-bbbbbbbb.jsonl.unreadable-{}", ago(30)));
        std::fs::write(&aside, "").unwrap();
        assert!(!is_shown(&[message("1", 90)], &[]));
        std::fs::rename(&aside, aside.with_file_name(format!("session-b.jsonl.unreadable-{}", ago(70)))).unwrap();
        assert!(is_shown(&[message("1", 90)], &[]));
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
