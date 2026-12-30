//! Starts Herdall on a cloud machine. Nothing that a setup script starts survives into the session
//! there, and not every agent tells when a session begins. So the first hook that finds no daemon
//! starts one, whatever its agent and event. It does not wait for it: it leaves its event in a
//! folder, where the daemon takes it before it reads its socket.
//!
//! The folder is also the mark of such a machine: only `herdall cloud install` makes it, and a
//! daemon that runs for a paired computer removes it. Without it a hook starts nothing, or a
//! `HERDALL_CLOUD_LINK` in the wrong place would take over from the user's own daemon.

use super::{MachineLink, MACHINE_LINK_ENV};
use crate::engine::SessionEngine;
use crate::emit::{send_ping, EMIT_IO_TIMEOUT};
use crate::paths::{DaemonLock, HerdallPaths};
use crate::protocol::{RawHookEnvelope, UdsRequest};
use anyhow::{Context, Result};
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tracing::warn;

/// Far more than arrive while a daemon starts. It only matters when none ever does.
const MAX_WAITING: usize = 64;
/// An older event would turn a session back to something that is long over.
const MAX_AGE: Duration = Duration::from_secs(10 * 60);
/// A daemon that ends still writes its last states, and keeps the lock meanwhile.
const LOCK_TIMEOUT: Duration = Duration::from_secs(10);

fn folder(paths: &HerdallPaths) -> PathBuf {
    paths.root.join("cloud-waiting")
}

pub fn is_cloud_machine(paths: &HerdallPaths) -> bool {
    folder(paths).is_dir()
}

pub fn mark_cloud_machine(paths: &HerdallPaths) -> Result<()> {
    let folder = folder(paths);
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)
        .with_context(|| format!("failed to create {}", folder.display()))
}

pub fn unmark_cloud_machine(paths: &HerdallPaths) {
    match fs::remove_dir_all(folder(paths)) {
        Err(e) if e.kind() != ErrorKind::NotFound => warn!("the mark of a cloud machine stays: {e}"),
        _ => {}
    }
}

/// Runs inside a hook, after its event (`line`) could not be delivered. Silent and quick: agents read
/// what a hook prints, and wait for it.
pub fn after_failed_send(paths: &HerdallPaths, line: &[u8], failure: &anyhow::Error) {
    // Anything else means that a daemon is there.
    let is_nobody_there = failure
        .downcast_ref::<io::Error>()
        .is_some_and(|e| matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused));
    if !is_nobody_there || !is_cloud_machine(paths) {
        return;
    }
    if has_link() && !hand_over(paths, line) {
        let _ = spawn_daemon();
    }
}

pub fn has_link() -> bool {
    std::env::var(MACHINE_LINK_ENV).is_ok_and(|raw| MachineLink::decode(&raw).is_ok())
}

/// Whether a daemon is there by now. It may have looked into the folder just before the event came.
fn hand_over(paths: &HerdallPaths, line: &[u8]) -> bool {
    let left = leave(paths, line);
    let Ok(mut daemon) = UnixStream::connect(paths.socket_path()) else {
        return false;
    };
    // Whoever removes the file delivers it.
    if left.map_or(true, |file| fs::remove_file(file).is_ok()) {
        let _ = daemon.set_write_timeout(Some(EMIT_IO_TIMEOUT));
        let _ = daemon.write_all(line);
    }
    true
}

fn leave(paths: &HerdallPaths, line: &[u8]) -> io::Result<PathBuf> {
    let folder = folder(paths);
    if fs::read_dir(&folder)?.count() >= MAX_WAITING {
        return Err(io::Error::other("too many events wait"));
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let name = format!("{now:020}-{}", std::process::id());
    // The daemon must not find half an event.
    let unfinished = folder.join(format!(".{name}"));
    OpenOptions::new().create_new(true).write(true).mode(0o600).open(&unfinished)?.write_all(line)?;
    let file = folder.join(name);
    fs::rename(unfinished, &file)?;
    Ok(file)
}

/// For the daemon that a hook spawned. Several hooks may do that at once: one daemon gets the lock,
/// the others end when it answers.
pub async fn acquire_lock(paths: &HerdallPaths) -> Result<DaemonLock> {
    let deadline = Instant::now() + LOCK_TIMEOUT;
    loop {
        match paths.acquire_daemon_lock() {
            Err(e) if Instant::now() > deadline || send_ping(&paths.socket_path()).is_ok() => return Err(e),
            Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
            lock => return lock,
        }
    }
}

fn spawn_daemon() -> io::Result<()> {
    let mut command = Command::new(std::env::current_exe()?);
    command
        .args(["daemon", "--foreground", "--cloud", "--port", "0"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: `setsid` is async-signal-safe and touches no memory of this process.
    unsafe {
        command.pre_exec(|| {
            // The daemon must outlive the hook, whose whole process group may be killed.
            libc::setsid();
            Ok(())
        });
    }
    command.spawn().map(|_| ())
}

/// Hands the events that came before the daemon to the engine, in their order.
pub async fn take_waiting(paths: &HerdallPaths, engine: &SessionEngine) {
    for envelope in waiting(paths) {
        if let Err(e) = engine.ingest(envelope).await {
            warn!("failed to enqueue a waiting hook envelope: {e}");
        }
    }
}

fn waiting(paths: &HerdallPaths) -> Vec<RawHookEnvelope> {
    let Ok(entries) = fs::read_dir(folder(paths)) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| !path.file_name().is_some_and(|name| name.to_string_lossy().starts_with('.')))
        .collect();
    files.sort();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let oldest = format!("{:020}", now.saturating_sub(MAX_AGE).as_nanos());
    files
        .into_iter()
        .filter_map(|path| {
            let line = fs::read(&path);
            // It holds what the user wrote, so it goes even when nobody can read it. If it is gone
            // already, its hook delivers it.
            fs::remove_file(&path).ok()?;
            if path.file_name()?.to_str()? < oldest.as_str() {
                return None;
            }
            match serde_json::from_slice(&line.ok()?) {
                Ok(UdsRequest::Hook(envelope)) => Some(envelope),
                _ => None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn line(event: &str) -> Vec<u8> {
        let hook = serde_json::json!({ "op": "hook", "agent": "codex", "event_hint": event, "received_at_ms": 1 });
        serde_json::to_vec(&hook).unwrap()
    }

    fn events(paths: &HerdallPaths) -> Vec<String> {
        waiting(paths).into_iter().map(|e| e.event_hint).collect()
    }

    #[test]
    fn events_wait_in_order_and_are_gone_once_taken() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join("h"));
        assert!(leave(&paths, &line("Lost")).is_err());
        mark_cloud_machine(&paths).unwrap();
        for event in ["UserPromptSubmit", "PreToolUse", "PostToolUse"] {
            leave(&paths, &line(event)).unwrap();
        }
        leave(&paths, b"not an event").unwrap();
        fs::write(folder(&paths).join(".half"), b"{").unwrap();
        for entry in fs::read_dir(folder(&paths)).unwrap() {
            let entry = entry.unwrap();
            let mode = entry.metadata().unwrap().permissions().mode();
            assert!(entry.file_name() == ".half" || mode & 0o777 == 0o600);
        }
        assert_eq!(events(&paths), ["UserPromptSubmit", "PreToolUse", "PostToolUse"]);
        assert!(events(&paths).is_empty());
    }

    #[test]
    fn an_event_is_delivered_once_also_when_the_daemon_came_meanwhile() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join("h"));
        mark_cloud_machine(&paths).unwrap();
        assert!(!hand_over(&paths, &line("UserPromptSubmit")));
        assert_eq!(events(&paths), ["UserPromptSubmit"]);

        let daemon = std::os::unix::net::UnixListener::bind(paths.socket_path()).unwrap();
        assert!(hand_over(&paths, &line("PreToolUse")));
        assert!(events(&paths).is_empty());
        let mut got = Vec::new();
        io::Read::read_to_end(&mut daemon.accept().unwrap().0, &mut got).unwrap();
        assert_eq!(got, line("PreToolUse"));
    }

    #[test]
    fn an_event_from_long_ago_is_dropped() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join("h"));
        mark_cloud_machine(&paths).unwrap();
        let file = leave(&paths, &line("UserPromptSubmit")).unwrap();
        fs::rename(&file, folder(&paths).join(format!("{:020}-1", 1_800_000_000_000_000_000u64 / 2))).unwrap();
        leave(&paths, &line("Stop")).unwrap();
        assert_eq!(events(&paths), ["Stop"]);
        assert_eq!(fs::read_dir(folder(&paths)).unwrap().count(), 0);
    }

    #[test]
    fn a_daemon_that_never_starts_does_not_fill_the_disk() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join("h"));
        mark_cloud_machine(&paths).unwrap();
        for i in 0..MAX_WAITING + 5 {
            assert_eq!(leave(&paths, &line("PreToolUse")).is_ok(), i < MAX_WAITING);
        }
        assert_eq!(events(&paths).len(), MAX_WAITING);
    }
}
