//! Codex: `codex queue` stores a message for a session, and the session starts it when it is free.
//!
//! The command's success only means "stored". The start is proven by the session's own
//! `UserPromptSubmit` hook. A message that did not start is taken back, because Codex would run it
//! much later: after the user's next turn, or when they open the session again.

use super::host::SessionHost;
use super::{refused, unconfirmed, OpenReplies, START_TIMEOUT};
use crate::phone_error;
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

/// The first version with `codex queue`.
pub const FIRST_VERSION: (u32, u32, u32) = (0, 149, 0);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(5);
const TAKE_BACK_TIMEOUT: Duration = Duration::from_secs(6);

pub async fn send(
    replies: &OpenReplies,
    host: &SessionHost,
    home: &Path,
    session_key: &str,
    thread: &str,
    text: &str,
) -> Result<()> {
    let codex_home = host
        .codex_home
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".codex"));
    let mut seen = replies.watch_prompt(session_key, text);
    let queue_id = queue(&codex_home, thread, text).await?;
    // A daemon that stops takes the message back at once, or Codex would run it some day.
    tokio::select! {
        has_started = seen.within(START_TIMEOUT) => if has_started { return Ok(()) },
        _ = replies.closing() => {}
    }
    match tokio::time::timeout(TAKE_BACK_TIMEOUT, take_back(&codex_home, thread, &queue_id)).await {
        Ok(Ok(true)) => refused("Codex did not start it, so it was taken back"),
        // Not in the queue any more: it did start.
        _ if seen.within(Duration::from_secs(1)).await => Ok(()),
        _ => unconfirmed(),
    }
}

fn command(codex_home: &Path) -> Command {
    // The shared server keeps its own copy of the native program, which needs no Node.
    let own = codex_home.join("packages/app-server-daemon/current/bin/codex");
    let program = if own.is_file() {
        own
    } else {
        crate::handoff::resolve_cli_program("codex")
    };
    let mut command = super::dispatch::cli_command(&program);
    command.env("CODEX_HOME", codex_home).kill_on_drop(true);
    command
}

async fn queue(codex_home: &Path, thread: &str, text: &str) -> Result<String> {
    let run = command(codex_home)
        .args(["queue", "--thread", thread])
        // One argument: a text that starts with `-` is an option otherwise.
        .arg(format!("--message={text}"))
        .stdin(Stdio::null())
        .output();
    let Ok(out) = tokio::time::timeout(COMMAND_TIMEOUT, run).await else {
        return unconfirmed();
    };
    let out = out.map_err(|e| start_failed(&e.to_string()))?;
    let said = String::from_utf8_lossy(&out.stdout);
    match queue_id(&said) {
        Some(id) if out.status.success() => Ok(id),
        _ => Err(start_failed(String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or(""))),
    }
}

fn start_failed(why: &str) -> anyhow::Error {
    phone_error::PhoneError::new(
        phone_error::START_FAILED,
        format!("codex queue failed: {}", crate::redact::truncate_utf8(why, 200)),
    )
    .into()
}

/// `Queued message <id> for thread <thread>.`
fn queue_id(said: &str) -> Option<String> {
    let mut words = said.split_whitespace().skip_while(|w| *w != "message");
    words.next()?;
    words.next().map(str::to_string)
}

/// Deletes the message from the queue over a private `codex app-server`; false when it is no
/// longer there.
async fn take_back(codex_home: &Path, thread: &str, queue_id: &str) -> Result<bool> {
    let mut child = command(codex_home)
        .arg("app-server")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdin = child.stdin.take().context("no stdin")?;
    let mut lines = BufReader::new(child.stdout.take().context("no stdout")?).lines();
    let requests = [
        json!({"id": 1, "method": "initialize", "params": {
            "clientInfo": {"name": "herdall", "title": "Herdall", "version": env!("CARGO_PKG_VERSION")},
            "capabilities": {"experimentalApi": true}
        }}),
        json!({"id": 2, "method": "thread/queue/delete", "params": {
            "threadId": thread, "queuedSubmissionId": queue_id
        }}),
    ];
    let mut result = Value::Null;
    for request in &requests {
        stdin.write_all(format!("{request}\n").as_bytes()).await?;
        result = loop {
            let line = lines.next_line().await?.ok_or_else(|| anyhow!("codex app-server ended"))?;
            let Ok(message) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if message["id"] == request["id"] && message.get("method").is_none() {
                if let Some(error) = message.get("error") {
                    bail!("codex app-server: {error}");
                }
                break message["result"].clone();
            }
        };
        if request["id"] == 1 {
            stdin.write_all(b"{\"method\":\"initialized\"}\n").await?;
        }
    }
    Ok(result["deleted"] == true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_queue_id_is_read_from_the_commands_answer() {
        assert_eq!(queue_id("Queued message q-1 for thread t-1.\n").as_deref(), Some("q-1"));
        assert_eq!(queue_id("something else"), None);
        assert_eq!(queue_id(""), None);
    }
}
