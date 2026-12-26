//! The connection between a plugin inside an agent and the daemon: `herdall reply-channel`.
//!
//! The plugin starts the command and speaks JSON lines with it over stdin and stdout. The command
//! keeps the socket to the daemon open, comes back after a daemon restart, and ends when the plugin
//! closes its stdin, so an agent that crashed never looks reachable.

use super::{ChannelStatus, OpenReplies, Taken};
use crate::protocol::{make_session_key, AgentKind, UdsRequest};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::watch;

const MAX_LINE_BYTES: u64 = 64 * 1024;
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(30);

/// Daemon to plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptFrame {
    #[serde(rename = "type")]
    pub kind: String,
    pub id: String,
    pub session_id: String,
    pub text: String,
    /// The plugin throws the message away after this time: a computer that slept in between must
    /// not start it when it wakes up.
    pub expires_at: i64,
}

impl PromptFrame {
    pub fn new(id: &str, session_id: &str, text: &str, lifetime: Duration) -> Self {
        Self {
            kind: "prompt".into(),
            id: id.into(),
            session_id: session_id.into(),
            text: text.into(),
            expires_at: crate::steering::now_epoch_ms() + lifetime.as_millis() as i64,
        }
    }
}

/// Plugin to daemon.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum PluginFrame {
    State {
        session_id: String,
        /// Cline's hooks name a session by its task, its plugins do not.
        #[serde(default)]
        task_id: Option<String>,
        /// `idle`, `busy`, `waiting` or `gone`.
        status: String,
        #[serde(default)]
        stopped: bool,
        #[serde(default)]
        last_turn_at: i64,
    },
    Result {
        id: String,
        /// `started`, `refused` or `failed`. Anything else (`queued`) proves nothing.
        outcome: String,
        #[serde(default)]
        reason: Option<String>,
    },
    #[serde(other)]
    Other,
}

/// The daemon's side: runs until the plugin is gone or the daemon stops.
pub async fn serve<R, W>(
    replies: OpenReplies,
    agent: AgentKind,
    reader: R,
    mut writer: W,
    mut shutdown: watch::Receiver<bool>,
) where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let Some((id, mut prompts)) = replies.open_channel(agent) else {
        return;
    };
    let _close = CloseOnDrop(&replies, id);
    let mut lines = Lines::new(reader);
    loop {
        tokio::select! {
            biased;
            _ = shutdown.changed() => break,
            prompt = prompts.recv() => {
                let Some(prompt) = prompt else { break };
                if write_line(&mut writer, &prompt).await.is_err() {
                    break;
                }
            }
            line = lines.next() => {
                let Some(line) = line else { break };
                if let Ok(frame) = serde_json::from_slice(&line) {
                    apply(&replies, id, agent, frame);
                }
            }
        }
    }
}

struct CloseOnDrop<'a>(&'a OpenReplies, u64);

impl Drop for CloseOnDrop<'_> {
    fn drop(&mut self) {
        self.0.close_channel(self.1);
    }
}

fn apply(replies: &OpenReplies, channel_id: u64, agent: AgentKind, frame: PluginFrame) {
    match frame {
        PluginFrame::State {
            session_id,
            task_id,
            status,
            stopped,
            last_turn_at,
        } => {
            let named_by = match agent {
                // Before its first turn a Cline session has no name that Herdall knows.
                AgentKind::Cline => match &task_id {
                    Some(task) => task,
                    None => return,
                },
                _ => &session_id,
            };
            if named_by.trim().is_empty() {
                return;
            }
            let status = match status.as_str() {
                "gone" => None,
                "idle" if stopped => Some(ChannelStatus::Stopped),
                "idle" => Some(ChannelStatus::Idle),
                _ => Some(ChannelStatus::Occupied),
            };
            let key = make_session_key(agent, named_by);
            replies.set_channel_session(channel_id, &key, &session_id, status, last_turn_at);
        }
        PluginFrame::Result { id, outcome, reason } => match outcome.as_str() {
            "started" => replies.settle(channel_id, &id, Taken::Started),
            "refused" | "failed" => {
                let reason = reason.unwrap_or_else(|| outcome.clone());
                replies.settle(channel_id, &id, Taken::Refused(reason));
            }
            _ => {}
        },
        PluginFrame::Other => {}
    }
}

/// Lines of bounded length. `next` can be dropped half way and called again.
struct Lines<R> {
    reader: BufReader<tokio::io::Take<R>>,
    line: Vec<u8>,
}

impl<R: AsyncRead + Unpin> Lines<R> {
    fn new(reader: R) -> Self {
        Self {
            reader: BufReader::new(reader.take(MAX_LINE_BYTES)),
            line: Vec::new(),
        }
    }

    async fn next(&mut self) -> Option<Vec<u8>> {
        let left = MAX_LINE_BYTES.saturating_sub(self.line.len() as u64);
        self.reader.get_mut().set_limit(left);
        match self.reader.read_until(b'\n', &mut self.line).await {
            Ok(_) if self.line.ends_with(b"\n") => {
                self.line.pop();
                Some(std::mem::take(&mut self.line))
            }
            // The other side is gone, or its line is longer than anything we speak.
            _ => None,
        }
    }
}

async fn write_line<W: AsyncWrite + Unpin>(writer: &mut W, value: &impl Serialize) -> Result<()> {
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    write_raw(writer, &line).await
}

async fn write_raw<W: AsyncWrite + Unpin>(writer: &mut W, line: &[u8]) -> Result<()> {
    writer.write_all(line).await?;
    writer.flush().await?;
    Ok(())
}

/// `herdall reply-channel`: copies lines between the plugin and the daemon. Ends with the plugin.
pub async fn run_client<R, W>(socket: &Path, agent: AgentKind, plugin_in: R, mut plugin_out: W) -> Result<()>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut from_plugin = Lines::new(plugin_in);
    // What the daemon has to hear again when it comes back, by session.
    let mut states: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut retry = FIRST_RETRY;
    loop {
        if let Some((from_daemon, mut to_daemon)) = connect(socket, agent, &states).await {
            let connected_at = tokio::time::Instant::now();
            let mut from_daemon = Lines::new(from_daemon);
            loop {
                tokio::select! {
                    line = from_plugin.next() => {
                        let Some(line) = line else { return Ok(()) };
                        remember(&mut states, agent, &line);
                        if write_raw(&mut to_daemon, &with_newline(&line)).await.is_err() {
                            break;
                        }
                    }
                    line = from_daemon.next() => {
                        let Some(line) = line else { break };
                        write_raw(&mut plugin_out, &with_newline(&line)).await?;
                    }
                }
            }
            if connected_at.elapsed() > LAST_RETRY {
                retry = FIRST_RETRY;
            }
        }
        let wait = tokio::time::sleep(retry);
        tokio::pin!(wait);
        loop {
            tokio::select! {
                _ = &mut wait => break,
                line = from_plugin.next() => {
                    let Some(line) = line else { return Ok(()) };
                    remember(&mut states, agent, &line);
                }
            }
        }
        retry = (retry * 2).min(LAST_RETRY);
    }
}

async fn connect(
    socket: &Path,
    agent: AgentKind,
    states: &BTreeMap<String, Vec<u8>>,
) -> Option<(tokio::net::unix::OwnedReadHalf, tokio::net::unix::OwnedWriteHalf)> {
    let (read, mut write) = UnixStream::connect(socket).await.ok()?.into_split();
    write_line(&mut write, &UdsRequest::ReplyChannel { agent }).await.ok()?;
    for state in states.values() {
        write_raw(&mut write, &with_newline(state)).await.ok()?;
    }
    Some((read, write))
}

fn remember(states: &mut BTreeMap<String, Vec<u8>>, agent: AgentKind, line: &[u8]) {
    #[derive(Deserialize)]
    struct State {
        r#type: String,
        session_id: String,
        status: Option<String>,
    }
    let Ok(state) = serde_json::from_slice::<State>(line) else {
        return;
    };
    if state.r#type != "state" {
        return;
    }
    if state.status.as_deref() == Some("gone") {
        states.remove(&state.session_id);
    } else {
        // The same rule as `set_channel_session`: the window moved on to this session.
        if agent != AgentKind::Opencode {
            states.clear();
        }
        states.insert(state.session_id, line.to_vec());
    }
}

fn with_newline(line: &[u8]) -> Vec<u8> {
    let mut out = line.to_vec();
    out.push(b'\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::UnixListener;

    async fn line(reader: &mut (impl AsyncBufReadExt + Unpin)) -> String {
        let mut s = String::new();
        reader.read_line(&mut s).await.unwrap();
        s.trim_end().to_string()
    }

    /// A daemon that serves channels on `socket` until the returned task is aborted.
    fn daemon(socket: &Path, replies: OpenReplies) -> tokio::task::JoinHandle<()> {
        let _ = std::fs::remove_file(socket);
        let listener = UnixListener::bind(socket).unwrap();
        tokio::spawn(async move {
            let mut served = tokio::task::JoinSet::new();
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                let replies = replies.clone();
                served.spawn(async move {
                    let (_stop, stopped) = watch::channel(false);
                    let (read, write) = stream.into_split();
                    let mut read = BufReader::new(read);
                    let first = line(&mut read).await;
                    let Ok(UdsRequest::ReplyChannel { agent }) = serde_json::from_str(&first) else {
                        panic!("not a channel: {first}");
                    };
                    serve(replies, agent, read, write, stopped).await;
                });
            }
        })
    }

    async fn until(what: impl Fn() -> bool) {
        for _ in 0..500 {
            if what() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("did not happen");
    }

    #[tokio::test]
    async fn a_message_goes_through_the_command_and_back_and_survives_a_daemon_restart() {
        let tmp = tempfile::TempDir::new().unwrap();
        let socket = tmp.path().join("d.sock");
        let replies = OpenReplies::new();
        let first = daemon(&socket, replies.clone());

        let (plugin_in, mut plugin_writes) = tokio::io::duplex(4096);
        let (plugin_reads, plugin_out) = tokio::io::duplex(4096);
        let path = socket.clone();
        let command =
            tokio::spawn(async move { run_client(&path, AgentKind::Claude, plugin_in, plugin_out).await });
        plugin_writes
            .write_all(b"{\"type\":\"state\",\"session_id\":\"s1\",\"status\":\"idle\",\"later\":1}\n{\"type\":\"new\"}\nnot json\n")
            .await
            .unwrap();
        until(|| replies.channel_status("claude:s1") == Some(ChannelStatus::Idle)).await;

        // The daemon restarts; the plugin says nothing and is reachable again.
        first.abort();
        let _ = first.await;
        until(|| replies.channel_status("claude:s1").is_none()).await;
        let _second = daemon(&socket, replies.clone());
        until(|| replies.channel_status("claude:s1").is_some()).await;

        let sender = replies.clone();
        let send = tokio::spawn(async move {
            sender.send_by_channel("claude:s1", "Onaylıyorum\n\"tırnak\"", Duration::from_secs(5)).await
        });
        let mut reads = BufReader::new(plugin_reads);
        let prompt: PromptFrame = serde_json::from_str(&line(&mut reads).await).unwrap();
        assert_eq!((prompt.kind.as_str(), prompt.text.as_str()), ("prompt", "Onaylıyorum\n\"tırnak\""));
        for outcome in ["queued", "started"] {
            let answer = format!("{{\"type\":\"result\",\"id\":\"{}\",\"outcome\":\"{outcome}\"}}\n", prompt.id);
            plugin_writes.write_all(answer.as_bytes()).await.unwrap();
        }
        send.await.unwrap().unwrap();

        // The agent closes: the command ends and the session is no longer reachable.
        drop(plugin_writes);
        command.await.unwrap().unwrap();
        until(|| replies.channel_status("claude:s1").is_none()).await;
    }

    #[tokio::test]
    async fn states_map_to_herdalls_sessions() {
        let replies = OpenReplies::new();
        let say = |id: u64, agent: AgentKind, json: &str| {
            apply(&replies, id, agent, serde_json::from_str(json).unwrap())
        };
        let (claude, _rx) = replies.open_channel(AgentKind::Claude).unwrap();
        for (json, expected) in [
            (r#"{"type":"state","session_id":"s","status":"busy"}"#, Some(ChannelStatus::Occupied)),
            (r#"{"type":"state","session_id":"s","status":"waiting","waiting_for":"x"}"#, Some(ChannelStatus::Occupied)),
            (r#"{"type":"state","session_id":"s","status":"idle","stopped":true}"#, Some(ChannelStatus::Stopped)),
            (r#"{"type":"state","session_id":"s","status":"idle"}"#, Some(ChannelStatus::Idle)),
            (r#"{"type":"state","session_id":"s","status":"gone"}"#, None),
        ] {
            say(claude, AgentKind::Claude, json);
            assert_eq!(replies.channel_status("claude:s"), expected, "{json}");
        }
        let (cline, _rx) = replies.open_channel(AgentKind::Cline).unwrap();
        say(cline, AgentKind::Cline, r#"{"type":"state","session_id":"root","status":"idle"}"#);
        assert_eq!(replies.channel_status("cline:root"), None);
        say(cline, AgentKind::Cline, r#"{"type":"state","session_id":"root","task_id":"conv_1","status":"idle"}"#);
        assert_eq!(replies.channel_status("cline:conv_1"), Some(ChannelStatus::Idle));
    }

    #[test]
    fn a_window_that_moved_on_is_remembered_with_its_new_session_only() {
        for (agent, expected) in [(AgentKind::Claude, 1), (AgentKind::Opencode, 2)] {
            let mut states = BTreeMap::new();
            for id in ["f-old", "1-new"] {
                let line = format!(r#"{{"type":"state","session_id":"{id}","status":"idle"}}"#);
                remember(&mut states, agent, line.as_bytes());
            }
            assert_eq!(states.len(), expected);
            assert!(states.contains_key("1-new"));
        }
    }

    #[tokio::test]
    async fn a_line_without_end_closes_the_channel() {
        let mut lines = Lines::new(std::io::Cursor::new(vec![b'a'; MAX_LINE_BYTES as usize * 2]));
        assert!(lines.next().await.is_none());
        let mut lines = Lines::new(std::io::Cursor::new(b"one\ntwo\n".to_vec()));
        assert_eq!(lines.next().await.unwrap(), b"one");
        assert_eq!(lines.next().await.unwrap(), b"two");
        assert!(lines.next().await.is_none());
    }
}
