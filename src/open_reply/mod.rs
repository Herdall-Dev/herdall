//! Messages into a finished session that is still open.
//!
//! What the user writes in Herdall becomes the next turn of the session they see on their screen.
//! Each agent has its own way in (`route_of` picks it, `dispatch` uses it):
//! - Claude Code, OpenCode and Cline run a small Herdall plugin that keeps `herdall reply-channel`
//!   open (`channel`).
//! - Codex has a command that queues a message for a session (`codex`).
//! - Grok's shared leader takes a prompt over ACP (`grok`).
//! - Gemini CLI, Antigravity CLI and Grok without a leader get a guarded paste (`terminal`).
//!
//! Rules for all of them: only text the user wrote for this one send goes this way, because the
//! agent takes it as the user's own word, approvals included. Nothing is held until the agent is
//! free. A message counts as delivered only when the agent's own signal says that the turn began.
//! Silence is "not confirmed", and nothing is ever sent again by itself.

pub mod channel;
pub mod codex;
pub mod dispatch;
pub mod grok;
pub mod host;
pub mod terminal;
pub mod window;

use crate::phone_error;
use crate::protocol::{AgentKind, RawHookEnvelope};
use crate::redact::truncate_utf8;
use anyhow::Result;
use channel::PromptFrame;
use rand::RngCore;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, watch, Notify};

/// Longer than a note: this is the user's next request, not a remark.
pub const MAX_REPLY_CHARS: usize = 8_000;
/// How long an agent may take to begin the turn. Codex without its shared daemon looks into its
/// queue every 10 seconds.
pub const START_TIMEOUT: Duration = Duration::from_secs(12);
/// Channels the daemon holds at once; a new one beyond that is turned away.
pub const MAX_CHANNELS: usize = 128;
const MAX_SESSIONS_PER_CHANNEL: usize = 256;
const MAX_REASON_CHARS: usize = 200;

/// `SessionSnapshot.reply_route`, open-ended on the wire.
pub mod route {
    /// A message starts the next turn of the open session.
    pub const OPEN: &str = "open";
    /// The session is open and its agent could take messages, but Herdall's part is off or missing.
    pub const SETUP: &str = "setup";
    /// The user stopped the agent, which now takes nothing until they type in its window.
    pub const STOPPED: &str = "stopped";
    /// The session is open and only its own window takes messages.
    pub const TERMINAL: &str = "terminal";
    /// The session's process is gone: only a new run can continue it.
    pub const CLOSED: &str = "closed";
    /// The session runs on a cloud machine. Older apps read it like `terminal`.
    pub const CLOUD: &str = "cloud";
}

/// Removes control and direction characters like a note's text, but refuses a text that is too long
/// instead of cutting it: the user would not see that half of a request is missing.
pub fn clean_reply_text(raw: &str) -> Result<String> {
    let cleaned: String = raw
        .replace("\r\n", "\n")
        .chars()
        .filter(|c| !crate::steering::is_disallowed_text_char(*c))
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return phone_error::fail(phone_error::EMPTY_TEXT, "reply prompt cannot be empty");
    }
    if trimmed.chars().count() > MAX_REPLY_CHARS {
        return phone_error::fail(
            phone_error::TEXT_TOO_LONG,
            format!("a reply can have at most {MAX_REPLY_CHARS} characters"),
        );
    }
    Ok(trimmed.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelStatus {
    Idle,
    /// Works, or waits for an answer in its window.
    Occupied,
    Stopped,
}

#[derive(Debug, Clone)]
struct ChannelSession {
    /// The id the plugin knows the session by; Cline's differs from Herdall's.
    native_id: String,
    status: ChannelStatus,
    /// When the session last began a turn in this window. The same conversation can be open in two
    /// windows, and the one the user worked in last gets the message.
    last_turn_at: i64,
}

struct Channel {
    agent: AgentKind,
    tx: mpsc::Sender<PromptFrame>,
    sessions: HashMap<String, ChannelSession>,
}

struct Pending {
    channel_id: u64,
    tx: oneshot::Sender<Taken>,
}

/// The agent's answer to one message.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Taken {
    Started,
    Refused(String),
}

struct PromptWatch {
    id: u64,
    session_key: String,
    text: String,
    tx: oneshot::Sender<()>,
}

#[derive(Default)]
struct Inner {
    next_id: u64,
    channels: HashMap<u64, Channel>,
    pending: HashMap<String, Pending>,
    watches: Vec<PromptWatch>,
    in_flight: HashSet<String>,
    unloaded: HashSet<String>,
}

impl Inner {
    fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    fn channel_for(&self, session_key: &str) -> Option<(u64, &Channel, &ChannelSession)> {
        self.channels
            .iter()
            .filter_map(|(id, c)| c.sessions.get(session_key).map(|s| (*id, c, s)))
            .max_by_key(|(id, _, s)| (s.last_turn_at, *id))
    }
}

/// Everything the daemon knows about ways into open sessions. RAM only.
#[derive(Clone, Default)]
pub struct OpenReplies {
    inner: Arc<Mutex<Inner>>,
    /// Fires when a channel came, went or changed its state.
    changed: Arc<Notify>,
    is_closing: Arc<watch::Sender<bool>>,
    pub hosts: host::HostProbe,
}

impl OpenReplies {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub async fn changed(&self) {
        self.changed.notified().await;
    }

    pub fn poke(&self) {
        self.changed.notify_one();
    }

    /// The daemon stops: every waiting reply ends now instead of with its own timeout.
    pub fn close(&self) {
        self.is_closing.send_replace(true);
    }

    async fn closing(&self) {
        let _ = self.is_closing.subscribe().wait_for(|is_closing| *is_closing).await;
    }

    /// Waits until no reply is on its way any more, for at most `limit`.
    pub async fn drained(&self, limit: Duration) {
        let _ = tokio::time::timeout(limit, async {
            while !self.lock().in_flight.is_empty() {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await;
    }

    fn open_channel(&self, agent: AgentKind) -> Option<(u64, mpsc::Receiver<PromptFrame>)> {
        let mut inner = self.lock();
        if inner.channels.len() >= MAX_CHANNELS {
            return None;
        }
        let id = inner.id();
        let (tx, rx) = mpsc::channel(4);
        inner.channels.insert(
            id,
            Channel {
                agent,
                tx,
                sessions: HashMap::new(),
            },
        );
        Some((id, rx))
    }

    fn close_channel(&self, id: u64) {
        let mut inner = self.lock();
        inner.channels.remove(&id);
        // A message this connection took with it will never be answered.
        inner.pending.retain(|_, p| p.channel_id != id);
        drop(inner);
        self.poke();
    }

    /// `status: None` means that the session is no longer there.
    fn set_channel_session(
        &self,
        id: u64,
        session_key: &str,
        native_id: &str,
        status: Option<ChannelStatus>,
        last_turn_at: i64,
    ) {
        let mut inner = self.lock();
        let Some(channel) = inner.channels.get_mut(&id) else {
            return;
        };
        match status {
            None => {
                channel.sessions.remove(session_key);
            }
            Some(status) => {
                if channel.agent != AgentKind::Opencode {
                    // One window shows one session: a new id means it moved on (`/clear`, `/resume`).
                    channel.sessions.retain(|k, _| k == session_key);
                }
                if channel.sessions.len() >= MAX_SESSIONS_PER_CHANNEL
                    && !channel.sessions.contains_key(session_key)
                {
                    return;
                }
                channel.sessions.insert(
                    session_key.to_string(),
                    ChannelSession {
                        native_id: native_id.to_string(),
                        status,
                        last_turn_at,
                    },
                );
            }
        }
        drop(inner);
        self.poke();
    }

    pub fn channel_status(&self, session_key: &str) -> Option<ChannelStatus> {
        self.lock().channel_for(session_key).map(|(_, _, s)| s.status)
    }

    fn settle(&self, channel_id: u64, message_id: &str, taken: Taken) {
        let mut inner = self.lock();
        if inner.pending.get(message_id).is_some_and(|p| p.channel_id == channel_id) {
            if let Some(p) = inner.pending.remove(message_id) {
                let _ = p.tx.send(taken);
            }
        }
    }

    /// Hands `text` to the session's plugin and waits until its turn began or was refused.
    async fn send_by_channel(&self, session_key: &str, text: &str, timeout: Duration) -> Result<()> {
        let message_id = new_message_id();
        let (tx, rx) = oneshot::channel();
        {
            let mut inner = self.lock();
            let Some((channel_id, channel, session)) = inner.channel_for(session_key) else {
                return not_listening();
            };
            match session.status {
                ChannelStatus::Idle => {}
                ChannelStatus::Occupied => return refused("busy"),
                ChannelStatus::Stopped => return refused("stopped by the user"),
            }
            let frame = PromptFrame::new(&message_id, &session.native_id, text, timeout);
            if channel.tx.try_send(frame).is_err() {
                return not_listening();
            }
            inner.pending.insert(message_id.clone(), Pending { channel_id, tx });
        }
        let _forget = Forget {
            replies: self.clone(),
            what: Forgettable::Message(message_id),
        };
        let taken = tokio::select! {
            taken = tokio::time::timeout(timeout, rx) => taken,
            _ = self.closing() => return unconfirmed(),
        };
        match taken {
            Ok(Ok(Taken::Started)) => Ok(()),
            Ok(Ok(Taken::Refused(reason))) => refused(&truncate_utf8(&reason, MAX_REASON_CHARS)),
            Ok(Err(_)) | Err(_) => unconfirmed(),
        }
    }

    /// Resolves when the session's own prompt hook reports exactly this text.
    fn watch_prompt(&self, session_key: &str, text: &str) -> PromptSeen {
        let (tx, rx) = oneshot::channel();
        let mut inner = self.lock();
        let id = inner.id();
        inner.watches.push(PromptWatch {
            id,
            session_key: session_key.to_string(),
            text: text.to_string(),
            tx,
        });
        PromptSeen {
            rx,
            _forget: Forget {
                replies: self.clone(),
                what: Forgettable::Watch(id),
            },
        }
    }

    /// Codex's shared server runs on after its window closed and drops the session at some time.
    /// Only a message that nobody started shows it: from then on the session counts as closed.
    fn mark_unloaded(&self, session_key: &str) {
        self.lock().unloaded.insert(session_key.to_string());
        self.poke();
    }

    pub(crate) fn is_unloaded(&self, session_key: &str) -> bool {
        self.lock().unloaded.contains(session_key)
    }

    /// Called with every hook before it is ingested; cheap while nobody waits.
    pub fn observe_hook(&self, envelope: &RawHookEnvelope) {
        let mut inner = self.lock();
        if !inner.unloaded.is_empty() {
            if let Some(id) = envelope.payload.get("session_id").and_then(|v| v.as_str()) {
                let key = crate::protocol::make_session_key(envelope.agent, id);
                inner.unloaded.remove(&key);
            }
        }
        if inner.watches.is_empty() {
            return;
        }
        let Some((session_id, prompt)) = prompt_of(envelope) else {
            return;
        };
        let key = crate::protocol::make_session_key(envelope.agent, session_id);
        let was_compacted = envelope
            .payload
            .get(crate::emit::COMPACTED_MARKER_KEY)
            .is_some();
        // Antigravity's plan mode puts its command before every message.
        let in_plan_mode = prompt.strip_prefix("/plan ").filter(|_| envelope.agent == AgentKind::Antigravity);
        let seen = inner.watches.iter().position(|w| {
            let is_same = |prompt: &str| is_same_prompt(&w.text, prompt, was_compacted);
            w.session_key == key && (is_same(prompt) || in_plan_mode.is_some_and(is_same))
        });
        if let Some(i) = seen {
            let _ = inner.watches.swap_remove(i).tx.send(());
        }
    }

    /// One message per session at a time.
    fn begin(&self, session_key: &str) -> Result<Forget> {
        if !self.lock().in_flight.insert(session_key.to_string()) {
            return phone_error::fail(
                phone_error::TOO_BUSY,
                "another message to this session is still on its way",
            );
        }
        Ok(Forget {
            replies: self.clone(),
            what: Forgettable::Session(session_key.to_string()),
        })
    }
}

struct PromptSeen {
    rx: oneshot::Receiver<()>,
    _forget: Forget,
}

impl PromptSeen {
    async fn within(&mut self, timeout: Duration) -> bool {
        matches!(tokio::time::timeout(timeout, &mut self.rx).await, Ok(Ok(())))
    }
}

enum Forgettable {
    Message(String),
    Watch(u64),
    Session(String),
}

/// Also runs when the caller goes away, so nothing stays behind that blocks the session.
struct Forget {
    replies: OpenReplies,
    what: Forgettable,
}

impl Drop for Forget {
    fn drop(&mut self) {
        let mut inner = self.replies.lock();
        match &self.what {
            Forgettable::Message(id) => {
                inner.pending.remove(id);
            }
            Forgettable::Watch(id) => inner.watches.retain(|w| w.id != *id),
            Forgettable::Session(key) => {
                inner.in_flight.remove(key);
            }
        }
    }
}

/// The session id and the user's text of a hook that says "a turn begins with this prompt".
fn prompt_of(envelope: &RawHookEnvelope) -> Option<(&str, &str)> {
    let field = |key: &str| envelope.payload.get(key).and_then(|v| v.as_str());
    match (envelope.agent, envelope.event_hint.as_str()) {
        (AgentKind::Codex, "UserPromptSubmit") | (AgentKind::Gemini, "BeforeAgent") => {
            Some((field("session_id")?, field("prompt")?))
        }
        (AgentKind::Grok, "UserPromptSubmit") => {
            Some((field("sessionId").or_else(|| field("session_id"))?, field("prompt")?))
        }
        (AgentKind::Antigravity, "PreInvocation") => {
            Some((field("conversationId")?, field("lastUserInput")?))
        }
        _ => None,
    }
}

/// A big hook payload arrives redacted and cut, so the same is done to the text it is compared with.
fn is_same_prompt(sent: &str, seen: &str, was_compacted: bool) -> bool {
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    flat(sent) == flat(seen)
        || (was_compacted && flat(&crate::emit::clean_compact_str(sent)) == flat(seen))
}

fn not_listening<T>() -> Result<T> {
    phone_error::fail(
        phone_error::NOT_LISTENING,
        "the open session does not take messages from Herdall",
    )
}

fn refused<T>(reason: &str) -> Result<T> {
    phone_error::fail(
        phone_error::REPLY_REFUSED,
        format!("the agent did not take the message: {reason}"),
    )
}

/// Apps from before this code know "timed out" and say "check there whether it arrived".
fn unconfirmed<T>() -> Result<T> {
    phone_error::fail(
        phone_error::REPLY_UNCONFIRMED,
        "waiting for the agent's confirmation timed out; look at the session before sending it again",
    )
}

fn new_message_id() -> String {
    let mut bytes = [0u8; 8];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("rp{hex}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phone_error::code_of;
    use serde_json::json;

    const KEY: &str = "claude:s1";
    const SOON: Duration = Duration::from_millis(20);
    const LONG: Duration = Duration::from_secs(5);

    fn idle(replies: &OpenReplies, id: u64, last_turn_at: i64) {
        replies.set_channel_session(id, KEY, "s1", Some(ChannelStatus::Idle), last_turn_at);
    }

    fn send(replies: &OpenReplies, timeout: Duration) -> tokio::task::JoinHandle<Result<()>> {
        let replies = replies.clone();
        tokio::spawn(async move { replies.send_by_channel(KEY, "Onaylıyorum", timeout).await })
    }

    #[tokio::test]
    async fn a_message_counts_only_after_the_turn_began() {
        let replies = OpenReplies::new();
        let (id, mut rx) = replies.open_channel(AgentKind::Claude).unwrap();
        idle(&replies, id, 0);
        let task = send(&replies, LONG);
        let msg = rx.recv().await.unwrap();
        assert_eq!((msg.session_id.as_str(), msg.text.as_str()), ("s1", "Onaylıyorum"));
        replies.settle(id + 1, &msg.id, Taken::Started);
        tokio::task::yield_now().await;
        assert!(!task.is_finished());
        replies.settle(id, &msg.id, Taken::Started);
        task.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn a_refusal_a_silence_and_a_lost_channel_are_not_deliveries() {
        let replies = OpenReplies::new();
        let code = |r: Result<()>| code_of(&r.unwrap_err());
        assert_eq!(code(send(&replies, SOON).await.unwrap()), phone_error::NOT_LISTENING);

        let (id, mut rx) = replies.open_channel(AgentKind::Claude).unwrap();
        idle(&replies, id, 0);
        let task = send(&replies, LONG);
        let msg = rx.recv().await.unwrap();
        replies.settle(id, &msg.id, Taken::Refused("busy".into()));
        assert_eq!(code(task.await.unwrap()), phone_error::REPLY_REFUSED);

        assert_eq!(code(send(&replies, SOON).await.unwrap()), phone_error::REPLY_UNCONFIRMED);
        rx.recv().await.unwrap();

        let task = send(&replies, LONG);
        rx.recv().await.unwrap();
        replies.close_channel(id);
        assert_eq!(code(task.await.unwrap()), phone_error::REPLY_UNCONFIRMED);
        assert_eq!(replies.channel_status(KEY), None);
        assert!(replies.lock().pending.is_empty());
    }

    #[tokio::test]
    async fn a_busy_or_stopped_session_gets_nothing() {
        let replies = OpenReplies::new();
        let (id, mut rx) = replies.open_channel(AgentKind::Claude).unwrap();
        for status in [ChannelStatus::Occupied, ChannelStatus::Stopped] {
            replies.set_channel_session(id, KEY, "s1", Some(status), 0);
            let err = send(&replies, SOON).await.unwrap().unwrap_err();
            assert_eq!(code_of(&err), phone_error::REPLY_REFUSED);
        }
        assert!(rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn of_two_windows_with_one_conversation_the_last_used_one_gets_the_message() {
        let replies = OpenReplies::new();
        let (used, mut used_rx) = replies.open_channel(AgentKind::Claude).unwrap();
        let (later, mut later_rx) = replies.open_channel(AgentKind::Claude).unwrap();
        idle(&replies, used, 2_000);
        idle(&replies, later, 1_000);
        let task = send(&replies, LONG);
        let msg = used_rx.recv().await.unwrap();
        assert!(later_rx.try_recv().is_err());
        replies.settle(used, &msg.id, Taken::Started);
        task.await.unwrap().unwrap();
        // Closing one leaves the other.
        replies.close_channel(used);
        assert_eq!(replies.channel_status(KEY), Some(ChannelStatus::Idle));
    }

    #[test]
    fn a_window_that_moved_to_another_conversation_leaves_the_old_one() {
        let replies = OpenReplies::new();
        let (claude, _rx) = replies.open_channel(AgentKind::Claude).unwrap();
        idle(&replies, claude, 0);
        replies.set_channel_session(claude, "claude:s2", "s2", Some(ChannelStatus::Idle), 0);
        assert_eq!(replies.channel_status(KEY), None);
        // One OpenCode server speaks for many sessions.
        let (opencode, _rx2) = replies.open_channel(AgentKind::Opencode).unwrap();
        for s in ["opencode:a", "opencode:b"] {
            replies.set_channel_session(opencode, s, &s[9..], Some(ChannelStatus::Idle), 0);
        }
        assert!(replies.channel_status("opencode:a").is_some());
        replies.set_channel_session(opencode, "opencode:a", "a", None, 0);
        assert!(replies.channel_status("opencode:a").is_none());
        assert!(replies.channel_status("opencode:b").is_some());
    }

    fn hook(agent: AgentKind, event: &str, payload: serde_json::Value) -> RawHookEnvelope {
        RawHookEnvelope {
            agent,
            event_hint: event.into(),
            received_at_ms: 1,
            parent_pid: None,
            env_hints: Default::default(),
            payload,
            usage_hint: None,
            outcome_detail: None,
            turn_end_hint: None,
            gate_lease: false,
        }
    }

    #[tokio::test]
    async fn only_the_sessions_own_hook_with_the_same_text_proves_a_start() {
        let replies = OpenReplies::new();
        let mut seen = replies.watch_prompt("codex:t1", "Onaylıyorum\nikinci satır");
        let other = |id: &str, prompt: &str| {
            hook(AgentKind::Codex, "UserPromptSubmit", json!({"session_id": id, "prompt": prompt}))
        };
        replies.observe_hook(&other("t2", "Onaylıyorum\nikinci satır"));
        replies.observe_hook(&other("t1", "Onaylıyorum"));
        assert!(!seen.within(SOON).await);
        replies.observe_hook(&other("t1", "Onaylıyorum\nikinci satır\n"));
        assert!(seen.within(SOON).await);

        for (agent, event, payload) in [
            (AgentKind::Gemini, "BeforeAgent", json!({"session_id": "x", "prompt": "a b"})),
            (AgentKind::Antigravity, "PreInvocation", json!({"conversationId": "x", "lastUserInput": "a b"})),
            (AgentKind::Antigravity, "PreInvocation", json!({"conversationId": "x", "lastUserInput": "/plan a b"})),
            (AgentKind::Grok, "UserPromptSubmit", json!({"sessionId": "x", "prompt": "a b"})),
        ] {
            let mut seen = replies.watch_prompt(&crate::protocol::make_session_key(agent, "x"), "a b");
            replies.observe_hook(&hook(agent, event, payload));
            assert!(seen.within(SOON).await, "{agent:?}");
        }
        assert!(replies.lock().watches.is_empty());
    }

    #[test]
    fn a_long_prompt_is_recognized_although_its_hook_was_cut() {
        let long = "Onaylıyorum, devam et. ".repeat(300);
        let cut = crate::emit::clean_compact_str(&long);
        assert!(cut.len() < long.len());
        assert!(is_same_prompt(&long, &cut, true));
        assert!(!is_same_prompt(&long, &cut, false));
    }

    #[test]
    fn a_session_has_one_message_on_its_way() {
        let replies = OpenReplies::new();
        let first = replies.begin(KEY).unwrap();
        assert_eq!(code_of(&replies.begin(KEY).err().unwrap()), phone_error::TOO_BUSY);
        assert!(replies.begin("claude:s2").is_ok());
        drop(first);
        assert!(replies.begin(KEY).is_ok());
    }

    #[test]
    fn a_long_text_is_refused_not_cut() {
        assert_eq!(clean_reply_text(" Onayl\u{202E}ıyorum\r\nDevam\u{7} ").unwrap(), "Onaylıyorum\nDevam");
        assert_eq!(clean_reply_text(&"ş".repeat(MAX_REPLY_CHARS)).unwrap().chars().count(), MAX_REPLY_CHARS);
        let long = clean_reply_text(&"a".repeat(MAX_REPLY_CHARS + 1)).unwrap_err();
        assert_eq!(code_of(&long), phone_error::TEXT_TOO_LONG);
        assert_eq!(code_of(&clean_reply_text(" \n").unwrap_err()), phone_error::EMPTY_TEXT);
    }
}
