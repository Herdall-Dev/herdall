//! Where a session runs: its process, and the terminal pane it sits in.

use crate::protocol::{AgentKind, ProcessIdentity, RawHookEnvelope};
use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

/// What a session's last hook said about its place. The process and `codex_home` are kept over a
/// daemon restart; the terminal is not (terminal hints never go to SQLite), so a pasted reply is possible
/// again after the session's next hook.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionHost {
    pub process: Option<ProcessIdentity>,
    pub tmux_socket: Option<String>,
    pub tmux_pane: Option<String>,
    pub rex_block: Option<String>,
    /// The `CODEX_HOME` the session's file lies in.
    pub codex_home: Option<String>,
    /// The file Gemini keeps this conversation in.
    pub chat_file: Option<String>,
    /// When a window came to this conversation from another one, or began with it (`gemini --resume`).
    /// Only the last few.
    pub opened_at_ms: Vec<i64>,
    // The rest is only set by `SessionEngine::list_reply_hosts`.
    pub last_event_at_ms: i64,
    pub is_working: bool,
    /// Gemini's conversations in other processes, by their own id.
    pub elsewhere: Vec<(String, SessionHost)>,
    /// Another conversation of the same process spoke after this one, so the window shows that one.
    pub is_behind: bool,
}

impl SessionHost {
    /// None for a hook that does not know its agent's process; an older answer stays then.
    pub fn from_hook(envelope: &RawHookEnvelope) -> Option<Self> {
        let hints = &envelope.env_hints;
        let process = hints.agent_proc?;
        let transcript = envelope.payload.get("transcript_path").and_then(|v| v.as_str());
        let codex_home = transcript
            .filter(|_| envelope.agent == AgentKind::Codex)
            .and_then(|path| path.rsplit_once("/sessions/"))
            .map(|(home, _)| home.to_string())
            .filter(|home| home.starts_with('/'));
        Some(Self {
            process: Some(process),
            tmux_socket: hints.tmux_socket.clone(),
            tmux_pane: hints.tmux_pane.clone(),
            rex_block: hints.rex_block.clone(),
            codex_home,
            chat_file: transcript
                .filter(|path| envelope.agent == AgentKind::Gemini && path.starts_with('/'))
                .map(str::to_string),
            ..Self::default()
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostState {
    /// The process ended (or its pid belongs to another one now).
    Gone,
    /// The agent's own process, in its own terminal.
    Own,
    /// Codex's background server. It outlives the window, and its hooks report the pane of
    /// whichever terminal started it, which can be another session's.
    CodexServer,
    /// Grok's shared leader; the same applies.
    GrokLeader,
    /// Cursor reports through the same hooks as Grok, and has no measured way in.
    Cursor,
}

/// Looks at processes; remembers what kind each one is.
#[derive(Clone, Default)]
pub struct HostProbe {
    kinds: Arc<Mutex<HashMap<(u32, u64), HostState>>>,
}

impl HostProbe {
    /// Blocking: may run `ps` once per process.
    pub fn state(&self, process: ProcessIdentity) -> HostState {
        let key = (process.pid, process.start_time_usec);
        if crate::emit::process_start_time(process.pid) != Some(process.start_time_usec) {
            self.lock().remove(&key);
            return HostState::Gone;
        }
        if let Some(kind) = self.lock().get(&key) {
            return *kind;
        }
        let Some(command) = ps(process.pid, "command=") else {
            return HostState::Own;
        };
        let kind = kind_of_command(&command);
        self.lock().insert(key, kind);
        kind
    }

    pub fn is_alive(&self, host: &SessionHost) -> bool {
        host.process.is_some_and(|p| self.state(p) != HostState::Gone)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<(u32, u64), HostState>> {
        self.kinds.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn kind_of_command(command: &str) -> HostState {
    let mut words = command.split_whitespace();
    let path = words.next().unwrap_or("");
    let program = path.rsplit('/').next().unwrap_or("");
    // The first words after the program; a prompt further back must not decide this.
    let first: Vec<&str> = words.take(3).collect();
    if program.starts_with("codex") && first.contains(&"app-server") {
        HostState::CodexServer
    } else if program.starts_with("grok") && first.windows(2).any(|w| w == ["agent", "leader"]) {
        HostState::GrokLeader
    } else if program.to_ascii_lowercase().starts_with("cursor")
        || path.contains("/cursor-agent/")
        || first.iter().any(|w| w.contains("cursor-agent"))
    {
        HostState::Cursor
    } else {
        HostState::Own
    }
}

/// One `ps` field list of one process, without header.
pub(super) fn ps(pid: u32, fields: &str) -> Option<String> {
    let out = Command::new("/bin/ps")
        .args(["-o", fields, "-p", &pid.to_string()])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_background_processes_are_told_apart() {
        for (command, kind) in [
            ("/opt/x/bin/codex app-server --listen unix:///tmp/x", HostState::CodexServer),
            ("codex -c model=x app-server", HostState::CodexServer),
            ("codex --no-daemon", HostState::Own),
            ("codex explain what the app does please app-server", HostState::Own),
            ("/Users/x/.grok/bin/grok agent leader --socket x", HostState::GrokLeader),
            ("grok --debug agent leader", HostState::GrokLeader),
            ("grok --leader", HostState::Own),
            ("node /opt/homebrew/bin/gemini", HostState::Own),
            ("/Users/x/.local/share/cursor-agent/versions/1/node index.js", HostState::Cursor),
            ("node /Users/x/.local/share/cursor-agent/versions/1/index.js", HostState::Cursor),
            ("/Applications/Cursor.app/Contents/MacOS/Cursor", HostState::Cursor),
        ] {
            assert_eq!(kind_of_command(command), kind, "{command}");
        }
    }

    #[test]
    fn a_codex_session_names_its_own_home() {
        for (file, home) in [
            ("/work/proj/.codex/sessions/2026/12/26/r.jsonl", Some("/work/proj/.codex")),
            ("/Users/x/sessions/ch/sessions/2026/12/26/r.jsonl", Some("/Users/x/sessions/ch")),
            ("relative/sessions/r.jsonl", None),
        ] {
            let hook: RawHookEnvelope = serde_json::from_value(serde_json::json!({
                "agent": "codex", "event_hint": "Stop", "received_at_ms": 1,
                "env_hints": {"agent_proc": {"pid": 1, "start_time_usec": 2}},
                "payload": {"session_id": "s", "transcript_path": file}
            }))
            .unwrap();
            assert_eq!(SessionHost::from_hook(&hook).unwrap().codex_home.as_deref(), home);
        }
    }

    #[test]
    fn an_ended_process_is_gone_and_a_reused_pid_too() {
        let probe = HostProbe::default();
        let mut child = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let start = crate::emit::process_start_time(child.id()).unwrap();
        let alive = ProcessIdentity { pid: child.id(), start_time_usec: start };
        assert_eq!(probe.state(alive), HostState::Own);
        let reused = ProcessIdentity { start_time_usec: start + 1, ..alive };
        assert_eq!(probe.state(reused), HostState::Gone);
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(probe.state(alive), HostState::Gone);
    }
}
