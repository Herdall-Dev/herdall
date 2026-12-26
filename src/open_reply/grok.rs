//! Grok with its shared leader (`grok --leader`): a prompt over the leader's own ACP command.

use super::{refused, unconfirmed, OpenReplies, START_TIMEOUT};
use crate::phone_error;
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{ChildStdin, ChildStdout};

/// The two opening requests are 0 and 1.
const PROMPT_ID: usize = 2;

pub async fn send(replies: &OpenReplies, session_key: &str, session_id: &str, cwd: &str, text: &str) -> Result<()> {
    let mut seen = replies.watch_prompt(session_key, text);
    let mut child = super::dispatch::cli_command(&crate::handoff::resolve_cli_program("grok"))
        .args(["agent", "--leader", "stdio"])
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| phone_error::PhoneError::new(phone_error::START_FAILED, format!("grok did not start: {e}")))?;
    let mut leader = Leader {
        stdin: child.stdin.take().context("no stdin")?,
        lines: BufReader::new(child.stdout.take().context("no stdout")?).lines(),
    };
    let result = tokio::select! {
        result = tokio::time::timeout(START_TIMEOUT, leader.prompt(session_id, cwd, text)) => {
            result.unwrap_or_else(|_| unconfirmed())
        }
        true = seen.within(START_TIMEOUT) => Ok(()),
        _ = replies.closing() => unconfirmed(),
    };
    // The turn runs in the leader; closing our side does not stop it.
    drop(leader);
    let _ = tokio::time::timeout(std::time::Duration::from_millis(500), child.wait()).await;
    result
}

struct Leader {
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
}

impl Leader {
    async fn prompt(&mut self, session_id: &str, cwd: &str, text: &str) -> Result<()> {
        let opening = [
            ("initialize", json!({
                "protocolVersion": 1,
                "clientCapabilities": {"fs": {"readTextFile": false, "writeTextFile": false}}
            })),
            ("session/resume", json!({"sessionId": session_id, "cwd": cwd, "mcpServers": []})),
        ];
        for (id, (method, params)) in opening.into_iter().enumerate() {
            self.request(id, method, params).await?;
            loop {
                let message = self.next().await?;
                if message["id"] == id && message.get("method").is_none() {
                    if message.get("error").is_some() {
                        return refused(&format!("Grok did not accept {method}"));
                    }
                    break;
                }
            }
        }
        let prompt = json!({"sessionId": session_id, "prompt": [{"type": "text", "text": text}]});
        self.request(PROMPT_ID, "session/prompt", prompt).await?;
        loop {
            // Requests of the leader (open approvals) are never answered here.
            let message = self.next().await?;
            if is_running(&message, session_id, text) {
                return Ok(());
            }
            if message["id"] == PROMPT_ID && message.get("method").is_none() {
                return match message.get("error") {
                    Some(_) => refused("Grok did not accept the message"),
                    None => Ok(()),
                };
            }
        }
    }

    async fn request(&mut self, id: usize, method: &str, params: Value) -> Result<()> {
        let line = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        self.stdin.write_all(format!("{line}\n").as_bytes()).await?;
        Ok(())
    }

    async fn next(&mut self) -> Result<Value> {
        loop {
            let Some(line) = self.lines.next_line().await? else {
                return unconfirmed();
            };
            if let Ok(message) = serde_json::from_str(&line) {
                return Ok(message);
            }
        }
    }
}

fn is_running(message: &Value, session_id: &str, text: &str) -> bool {
    message["method"] == "_x.ai/queue/changed"
        && message["params"]["sessionId"] == session_id
        && message["params"]["runningText"] == text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_waiting_message_is_not_a_running_one() {
        let changed = |running: Value| {
            json!({"method": "_x.ai/queue/changed", "params": {
                "sessionId": "s", "entries": [{"text": "Devam"}], "runningText": running
            }})
        };
        assert!(is_running(&changed(json!("Devam")), "s", "Devam"));
        assert!(!is_running(&changed(Value::Null), "s", "Devam"));
        assert!(!is_running(&changed(json!("Devam")), "other", "Devam"));
    }
}
