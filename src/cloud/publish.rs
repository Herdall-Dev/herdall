//! The part that runs on a cloud machine: writes every change of a session to the cloud board, and
//! keeps the list of phones that want alerts from here.

use super::{cursor, is_from_relay, session_page, BoardAccess, ItemKind, SessionItem, HEARTBEAT_MS, MAX_SEALED_CHARS};
use crate::apns::{validate_and_store_push_tokens, RegisterPushTokensPayload};
use crate::engine::SessionEngine;
use crate::adapters::grok::CLOUD_AGENT_NAME_EVENT;
use crate::protocol::{AgentKind, RawHookEnvelope, SessionSnapshot, SessionStatus, StreamEvent, WaitReason};
use crate::relay::RelayHandle;
use crate::store::SqliteStore;
use anyhow::{Context, Result};
use chrono::Utc;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::{broadcast, watch};
use tokio::time::Instant;
use tracing::{debug, info, warn};

/// A session that keeps working is written at most this often.
const WORK_INTERVAL: Duration = Duration::from_secs(5);
/// A turn that begins, ends or asks something goes out at once; the small wait joins the bursts.
const NEWS_DELAY: Duration = Duration::from_millis(400);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(60);
const PHONES_INTERVAL: Duration = Duration::from_secs(2 * 60);
/// Sealing adds the nonce and the tag, base64 a third.
const MAX_PLAIN_BYTES: usize = MAX_SEALED_CHARS / 4 * 3 - 28;

pub struct Publisher {
    engine: SessionEngine,
    relay: RelayHandle,
    board: BoardAccess,
    db_path: PathBuf,
    http: reqwest::Client,
    /// How Claude Code on the web names the one session of its machine.
    claude_id: Option<String>,
    /// Where a Cursor machine tells the name of its agent.
    cursor_socket: PathBuf,
    /// When each changed session is written next.
    due: HashMap<String, Instant>,
    written: HashMap<String, Written>,
    /// Each session as it was before it ended, see `without_pause`.
    before_end: HashMap<String, SessionSnapshot>,
    retry_delay: Duration,
    /// Sessions that a phone wants no alerts about.
    muted: HashSet<String>,
}

struct Written {
    news: News,
    /// The `seq` of the snapshot, to tell whether a state already went out.
    state: u64,
    /// The snapshot without what readers replace, to tell whether there is anything new for them.
    content: Vec<u8>,
    at: Instant,
    seq: i64,
}

/// What the user wants to know right away when it changes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct News {
    status: SessionStatus,
    turn: u32,
    asks: Option<WaitReason>,
}

impl News {
    fn of(s: &SessionSnapshot) -> Self {
        Self {
            status: s.status,
            turn: s.turn_seq,
            asks: s.waiting.as_ref().map(|w| w.reason),
        }
    }
}

enum Refusal {
    /// The user removed the link, or it never was one. Trying again cannot help.
    Final(u16),
    Temporary(String),
}

impl Publisher {
    pub fn new(engine: SessionEngine, relay: RelayHandle, board: BoardAccess, db_path: PathBuf) -> Result<Self> {
        Ok(Self {
            engine,
            relay,
            board,
            db_path,
            http: super::http_client()?,
            claude_id: std::env::var("CLAUDE_CODE_REMOTE_SESSION_ID").ok(),
            cursor_socket: cursor::socket_path(),
            due: HashMap::new(),
            written: HashMap::new(),
            before_end: HashMap::new(),
            retry_delay: Duration::ZERO,
            muted: HashSet::new(),
        })
    }

    pub async fn run(mut self, mut stop: watch::Receiver<bool>) {
        let mut events = self.engine.subscribe();
        info!("cloud board {}...: writing sessions", &self.board.board_id[..8]);
        // Changes from before this start may never have gone out.
        self.mark_all_due().await;
        let mut phones = tokio::time::interval(PHONES_INTERVAL);
        let mut heartbeat = tokio::time::interval(Duration::from_millis(HEARTBEAT_MS as u64 / 4));
        loop {
            let next = self.due.values().min().copied();
            let outcome = tokio::select! {
                biased;
                _ = stop.changed() => {
                    // The last state of a turn is worth a short wait.
                    let _ = tokio::time::timeout(Duration::from_secs(3), self.write_all()).await;
                    return;
                }
                event = events.recv() => {
                    match event {
                        Ok(event) => self.note(event),
                        Err(broadcast::error::RecvError::Lagged(_)) => self.mark_all_due().await,
                        Err(broadcast::error::RecvError::Closed) => return,
                    }
                    Ok(())
                }
                _ = tokio::time::sleep_until(next.unwrap_or_else(Instant::now)), if next.is_some() => {
                    self.write_due().await
                }
                _ = phones.tick() => self.refresh_phones().await,
                _ = heartbeat.tick() => {
                    self.repeat_silent_work().await;
                    Ok(())
                }
            };
            match outcome {
                Ok(()) => {}
                Err(Refusal::Final(status)) => {
                    warn!("the relay no longer takes this cloud link (HTTP {status}); create a new one");
                    // The user ended the link, so no phone wants alerts from here any more.
                    if let Err(e) = forget_other_phones(&self.db_path, &[]) {
                        warn!("the phones could not be removed: {e:#}");
                    }
                    return;
                }
                Err(Refusal::Temporary(why)) => debug!("cloud board: {why}; trying again"),
            }
        }
    }

    fn note(&mut self, event: StreamEvent) {
        let (key, delay) = match event {
            StreamEvent::SessionUpdated { session, .. } => {
                let delay = match self.written.get(&session.session_key) {
                    Some(w) if w.news == News::of(&session) => {
                        WORK_INTERVAL.saturating_sub(w.at.elapsed()).max(NEWS_DELAY)
                    }
                    _ => NEWS_DELAY,
                };
                let key = session.session_key.clone();
                if session.status != SessionStatus::Ended {
                    self.before_end.insert(key.clone(), *session);
                }
                (key, delay)
            }
            StreamEvent::SessionRemoved { session_key, taken_back: true, .. } => {
                self.before_end.remove(&session_key);
                (session_key, NEWS_DELAY)
            }
            _ => return,
        };
        let at = Instant::now() + delay.max(self.retry_delay);
        self.due.entry(key).and_modify(|due| *due = at.min(*due)).or_insert(at);
    }

    async fn mark_all_due(&mut self) {
        let now_ms = Utc::now().timestamp_millis();
        if let Ok((_, sessions)) = self.engine.list_sessions(false, now_ms).await {
            let now = Instant::now();
            for s in sessions {
                self.due.insert(s.session_key.clone(), now);
                if s.status != SessionStatus::Ended {
                    self.before_end.insert(s.session_key.clone(), s);
                }
            }
        }
    }

    /// A long command changes nothing for minutes. Readers must not take that for a dead machine.
    async fn repeat_silent_work(&mut self) {
        let too_old = Duration::from_millis(HEARTBEAT_MS as u64);
        for (key, w) in &self.written {
            if w.news.status == SessionStatus::Running && w.at.elapsed() >= too_old {
                self.due.entry(key.clone()).or_insert_with(Instant::now);
            }
        }
    }

    async fn write_due(&mut self) -> Result<(), Refusal> {
        let now = Instant::now();
        let ready: Vec<String> =
            self.due.iter().filter(|(_, at)| **at <= now).map(|(key, _)| key.clone()).collect();
        self.write(ready).await
    }

    async fn write_all(&mut self) -> Result<(), Refusal> {
        let all = self.due.keys().cloned().collect();
        self.write(all).await
    }

    async fn write(&mut self, keys: Vec<String>) -> Result<(), Refusal> {
        for key in keys {
            if let Err(refusal) = self.write_session(&key).await {
                self.retry_delay = (self.retry_delay * 2).clamp(Duration::from_secs(2), MAX_RETRY_DELAY);
                let later = Instant::now() + self.retry_delay;
                self.due.values_mut().for_each(|at| *at = later.max(*at));
                return Err(refusal);
            }
            self.due.remove(&key);
            self.retry_delay = Duration::ZERO;
        }
        Ok(())
    }

    async fn write_session(&mut self, key: &str) -> Result<(), Refusal> {
        let mut session = self.engine.get_session(key.to_string()).await.map_err(temporary)?;
        // The mute can be older than what this machine knows about the session.
        if session.as_ref().is_some_and(|s| !s.muted && self.muted.contains(key)) {
            let now_ms = Utc::now().timestamp_millis();
            let muted = self.engine.set_session_pref(key.to_string(), None, Some(true), false, now_ms);
            session = muted.await.map_err(temporary)?;
        }
        if let Some(ended) = session.take_if(|s| s.status == SessionStatus::Ended) {
            session = self.without_pause(ended);
            if session.is_none() {
                return Ok(());
            }
        }
        if let Some(s) = session.as_mut() {
            if let Some(named) = self.name_cursor_agent(s).await {
                // The engine may be past the state that has to go out, see `without_pause`.
                if named.status == SessionStatus::Ended && s.status != SessionStatus::Ended {
                    s.agent_title = named.agent_title;
                } else {
                    *s = named;
                }
            }
        }
        let news = match &session {
            Some(s) => News::of(s),
            // Never written, so there is nothing to take back.
            None if !self.written.contains_key(key) => return Ok(()),
            None => News { status: SessionStatus::Ended, turn: 0, asks: None },
        };
        // Grows even when the clock was set back while the machine slept.
        let seq = Utc::now()
            .timestamp_millis()
            .max(self.written.get(key).map_or(0, |w| w.seq + 1));
        let slot = self.board.slot(ItemKind::Session, key);
        let state = session.as_ref().map_or(0, |s| s.seq);
        let content = session.as_ref().map(content_for_readers).transpose().map_err(temporary)?.unwrap_or_default();
        // A mute, for example. Written again, a finished session that the user removed would come back.
        if news.status != SessionStatus::Running && self.written.get(key).is_some_and(|w| w.content == content) {
            return Ok(());
        }
        let url = session.as_ref().and_then(|s| page_of(s, self.claude_id.as_deref()));
        let plain = session_plaintext(session, url).map_err(temporary)?;
        let sealed = self.board.seal(ItemKind::Session, &slot, seq, &plain).map_err(temporary)?;
        let body = serde_json::json!({ "seq": seq, "e": sealed });
        self.request(reqwest::Method::PUT, &format!("/sessions/{slot}"), Some(&body)).await?;
        self.written.insert(key.to_string(), Written { news, state, content, at: Instant::now(), seq });
        Ok(())
    }

    /// The session with the name that Cursor gave its agent, when that is news. The name can come late
    /// and change, so it is read again with every turn.
    async fn name_cursor_agent(&self, session: &SessionSnapshot) -> Option<SessionSnapshot> {
        let id = cursor_cloud_id(session)?;
        let is_same_state = self.written.get(&session.session_key).is_some_and(|w| w.news == News::of(session));
        if session.agent_title.is_some() && is_same_state {
            return None;
        }
        let title = cursor::agent_name(&self.cursor_socket, id).await?;
        let envelope: RawHookEnvelope = serde_json::from_value(serde_json::json!({
            "agent": AgentKind::Grok,
            "event_hint": CLOUD_AGENT_NAME_EVENT,
            "received_at_ms": Utc::now().timestamp_millis(),
            "payload": { "conversation_id": id, "title": title },
        }))
        .ok()?;
        self.engine.ingest_and_wait(envelope).await.ok()?
    }

    /// The machine of Claude Code on the web pauses minutes after a turn, and that ends the session
    /// here. For the user nothing happened: the turn is still finished, the question still open. So the state before the end
    /// stays on the board. Written again it would bring a removed session back and alert twice, so
    /// it only goes out when it did not yet. `None` means that there is nothing to write.
    fn without_pause(&self, ended: SessionSnapshot) -> Option<SessionSnapshot> {
        // Without one it had ended before this daemon started, which was written back then.
        let before = self.before_end.get(&ended.session_key)?;
        // Elsewhere the user closed the session, and nobody can answer its question any more.
        let took_question = before.status == SessionStatus::WaitingInput && self.claude_id.is_none();
        // Otherwise only an end in the middle of the work is news. The turn differs when events were lost.
        let is_news =
            took_question || before.status == SessionStatus::Running || before.turn_seq != ended.turn_seq;
        let written = self.written.get(&ended.session_key).filter(|w| w.state >= before.seq);
        match written {
            Some(w) if !is_news || w.news.status == SessionStatus::Ended => None,
            _ if is_news => Some(ended),
            _ => Some(before.clone()),
        }
    }

    async fn refresh_phones(&mut self) -> Result<(), Refusal> {
        let body = self.request(reqwest::Method::GET, "/devices", None).await?;
        let listed: DeviceList = serde_json::from_slice(&body).map_err(temporary)?;
        let mut kept = Vec::new();
        let mut phones = Vec::new();
        let mut muted = HashSet::new();
        let mut hide_details = false;
        for item in listed.items {
            match open_device(&self.board, &item) {
                Ok(DeviceItem::Wishes { muted: keys, hide_alert_details }) => {
                    muted.extend(keys);
                    hide_details |= hide_alert_details;
                }
                Ok(DeviceItem::Phone(phone)) => phones.push((device_id(&item.slot), phone)),
                Err(e) => debug!("skipping an unreadable phone: {e:#}"),
            }
        }
        // First what an alert may say and about which session, then who gets one.
        self.relay.follow_alert_privacy(hide_details);
        self.apply_mutes(muted).await;
        for (id, phone) in phones {
            if let Err(e) = store_phone(&self.db_path, &id, *phone).await {
                warn!("a phone could not be registered for alerts: {e:#}");
            }
            kept.push(id);
        }
        forget_other_phones(&self.db_path, &kept).map_err(temporary)
    }

    /// The engine sends no alerts about a muted session.
    async fn apply_mutes(&mut self, muted: HashSet<String>) {
        let now_ms = Utc::now().timestamp_millis();
        for key in muted.symmetric_difference(&self.muted) {
            let is_muted = Some(muted.contains(key));
            if let Err(e) = self.engine.set_session_pref(key.clone(), None, is_muted, false, now_ms).await {
                debug!("a session could not be muted: {e:#}");
            }
        }
        self.muted = muted;
    }

    async fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<Vec<u8>, Refusal> {
        let mut req = self.http.request(method, self.board.url(path));
        for (name, value) in self.board.auth_headers() {
            req = req.header(name, value);
        }
        if let Some(body) = body {
            req = req.json(body);
        }
        // Only the kind of a failure is logged: its text can hold the address of the proxy.
        let failed = |e: reqwest::Error| {
            let kind = if e.is_timeout() { "timed out" } else { "not reachable" };
            Refusal::Temporary(format!("the relay is {kind}"))
        };
        let resp = req.send().await.map_err(failed)?;
        match resp.status().as_u16() {
            200 => Ok(resp.bytes().await.map_err(failed)?.to_vec()),
            // 403 can also come from a proxy that blocks the address, but not with our answer.
            status @ (403 | 410) if is_from_relay(&resp) => Err(Refusal::Final(status)),
            status => Err(Refusal::Temporary(format!("the relay answered {status}"))),
        }
    }
}

fn temporary(e: impl std::fmt::Display) -> Refusal {
    Refusal::Temporary(e.to_string())
}

/// Readers have marks of their own, and the counter moves with every event.
fn content_for_readers(session: &SessionSnapshot) -> Result<Vec<u8>> {
    let mut s = session.clone();
    s.seq = 0;
    s.pinned = false;
    s.muted = false;
    s.kept_open = false;
    s.reply_route = Default::default();
    Ok(serde_json::to_vec(&s)?)
}

/// The session as readers get it, small enough for the board.
fn session_plaintext(session: Option<SessionSnapshot>, url: Option<String>) -> Result<Vec<u8>> {
    let session = session.map(crate::relay::client::relay_view);
    let mut item = SessionItem { v: 1, session, url };
    let shorten: [fn(&mut SessionSnapshot); 3] = [
        |s| s.file_deltas.clear(),
        |s| {
            s.plan_steps.clear();
            s.files_touched.clear();
        },
        |s| {
            s.last_outcome_detail = None;
            s.run = None;
        },
    ];
    let mut plain = serde_json::to_vec(&item)?;
    for step in shorten {
        if plain.len() <= MAX_PLAIN_BYTES {
            break;
        }
        if let Some(s) = item.session.as_mut() {
            step(s);
        }
        plain = serde_json::to_vec(&item)?;
    }
    Ok(plain)
}

/// The page of a session at its own service. On a machine of the user's own there is none.
fn page_of(session: &SessionSnapshot, claude_id: Option<&str>) -> Option<String> {
    match session.agent {
        AgentKind::Claude => {
            let id = claude_id?.trim();
            // The page uses another prefix than the environment.
            let id = id.strip_prefix("cse_").or_else(|| id.strip_prefix("session_"))?;
            (!id.is_empty()).then(|| session_page(AgentKind::Claude, &format!("session_{id}")))?
        }
        AgentKind::Grok => {
            session_page(AgentKind::Grok, cursor_cloud_id(session)?)
        }
        // Its hooks put `devin-` before the id that the page has.
        AgentKind::Devin => session_page(AgentKind::Devin, session.session_key.strip_prefix("devin:devin-")?),
        _ => None,
    }
}

/// Cursor's cloud names a session like its agent. Elsewhere the names look different.
fn cursor_cloud_id(session: &SessionSnapshot) -> Option<&str> {
    session.session_key.strip_prefix("grok:").filter(|id| id.starts_with("bc-"))
}

#[derive(Deserialize)]
struct DeviceList {
    items: Vec<DeviceEntry>,
}

#[derive(Deserialize)]
struct DeviceEntry {
    slot: String,
    seq: i64,
    e: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum DeviceItem {
    Phone(Box<PhoneItem>),
    Wishes {
        muted: HashSet<String>,
        /// Only computers send it, see `wishes.rs`.
        #[serde(default)]
        hide_alert_details: bool,
    },
}

/// What a phone leaves on the board so that machines can alert it.
#[derive(Deserialize)]
struct PhoneItem {
    platform: String,
    /// Android alerts are sealed with this key of the phone.
    e2ee_key: String,
    /// Stands for the phone's push token, which only the relay can read out of it. It works for
    /// this board alone, and only while the phone is on it.
    alert_handle: String,
}

impl PhoneItem {
    fn push_tokens(&self) -> Result<RegisterPushTokensPayload> {
        // The relay takes the token from the handle. This only has to look like one here.
        let token = Some(crate::bridge::pairing::sha256_hex(&self.alert_handle));
        let grant = Some(self.alert_handle.clone());
        match self.platform.as_str() {
            "ios" => Ok(RegisterPushTokensPayload { alert_token: token, alert_grant: grant, ..Default::default() }),
            "android" => Ok(RegisterPushTokensPayload { fcm_token: token, fcm_grant: grant, ..Default::default() }),
            _ => anyhow::bail!("unknown phone platform"),
        }
    }
}

fn open_device(board: &BoardAccess, item: &DeviceEntry) -> Result<DeviceItem> {
    let plain = board.open(ItemKind::Device, &item.slot, item.seq, &item.e)?;
    serde_json::from_slice(&plain).context("unknown phone format")
}

const PHONE_ID_PREFIX: &str = "cloud_";

fn device_id(slot: &str) -> String {
    format!("{PHONE_ID_PREFIX}{}", &slot[..slot.len().min(22)])
}

async fn store_phone(db_path: &Path, id: &str, phone: PhoneItem) -> Result<()> {
    let tokens = phone.push_tokens()?;
    let now_ms = Utc::now().timestamp_millis();
    let store = SqliteStore::open_rw(db_path)?;
    let known = store.lookup_device_e2ee_key(id)?;
    if known.is_none_or(|(key, _)| key != phone.e2ee_key) {
        store.delete_device(id)?;
        // No token opens anything here: the hash of a random value nobody knows.
        let no_token = crate::bridge::pairing::sha256_hex(&super::b64(
            &crate::relay::crypto::random_bytes::<32>()?,
        ));
        store.insert_paired_device(id, "Phone", &phone.platform, &no_token, Some(&phone.e2ee_key), now_ms)?;
    }
    drop(store);
    validate_and_store_push_tokens(db_path.to_path_buf(), id.to_string(), tokens)
        .await
        .map_err(|(_, why)| anyhow::anyhow!(why))
}

fn forget_other_phones(db_path: &Path, kept: &[String]) -> Result<()> {
    let store = SqliteStore::open_rw(db_path)?;
    for device in store.list_paired_devices()? {
        if device.device_id.starts_with(PHONE_ID_PREFIX) && !kept.contains(&device.device_id) {
            store.delete_device(&device.device_id)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::fake_board::{hook, session, FakeBoard};
    use super::*;
    use crate::paths::HerdallPaths;
    use crate::relay::RelayConfig;
    use serde_json::json;

    #[test]
    fn a_phone_and_what_is_wished_are_told_apart() {
        let mutes = serde_json::from_str(r#"{"muted":["claude:a"]}"#).unwrap();
        assert!(matches!(
            mutes,
            DeviceItem::Wishes { muted, hide_alert_details: false } if muted.contains("claude:a")
        ));
        let computer = serde_json::from_value(super::super::wishes::item(&Default::default(), true)).unwrap();
        assert!(matches!(computer, DeviceItem::Wishes { hide_alert_details: true, .. }));
        let phone = r#"{"platform":"ios","e2ee_key":"k","alert_handle":"hch1.abc"}"#;
        let phone = serde_json::from_str(phone).unwrap();
        assert!(matches!(phone, DeviceItem::Phone(p) if p.alert_handle == "hch1.abc"));
    }

    #[test]
    fn only_a_session_in_the_cloud_of_its_maker_has_a_page() {
        let page = |key: &str, claude_id: Option<&str>| {
            let mut s = session(key, SessionStatus::Idle, 1);
            s.agent = key.split(':').next().unwrap().parse().unwrap();
            page_of(&s, claude_id)
        };
        let claude = Some("https://claude.ai/code/session_01AbC".to_string());
        assert_eq!(page("claude:a", Some("cse_01AbC")), claude);
        assert_eq!(page("claude:a", Some("session_01AbC\n")), claude);
        for bad in [Some("cse_../evil"), Some("cse_"), Some("else"), None] {
            assert_eq!(page("claude:a", bad), None);
        }
        let cursor = Some("https://cursor.com/agents/bc-01ab-CD".to_string());
        assert_eq!(page("grok:bc-01ab-CD", None), cursor);
        assert_eq!(page("devin:devin-01ab", None).as_deref(), Some("https://app.devin.ai/sessions/01ab"));
        // Another agent on Claude's machine is not on Claude's page.
        for key in ["grok:01ab-CD", "grok:bc-1/x", "codex:bc-1", "devin:01ab", "devin:devin-"] {
            assert_eq!(page(key, Some("cse_01AbC")), None, "{key}");
        }
    }

    async fn machine(relay: &FakeBoard, dir: &Path) -> (SessionEngine, Publisher) {
        let db_path = dir.join("vm.db");
        let engine = SessionEngine::start(SqliteStore::open_writer(&db_path).unwrap()).unwrap();
        let config = RelayConfig { enabled: false, ..RelayConfig::generate_new(false).unwrap() };
        let handle = RelayHandle::new(HerdallPaths::from_root(dir.join("d")), config);
        let board = relay.link.machine_link().unwrap().publisher().unwrap();
        let publisher = Publisher::new(engine.clone(), handle, board, db_path).unwrap();
        (engine, publisher)
    }

    /// Takes in what the engine said and writes everything, like `run` does a moment later.
    async fn settle(publisher: &mut Publisher, events: &mut broadcast::Receiver<StreamEvent>) {
        while let Ok(event) = events.try_recv() {
            publisher.note(event);
        }
        assert!(publisher.write_all().await.is_ok());
    }

    #[tokio::test]
    async fn the_pause_of_the_machine_does_not_change_the_board() {
        let tmp = tempfile::TempDir::new().unwrap();
        let relay = FakeBoard::start().await;
        let (engine, mut publisher) = machine(&relay, tmp.path()).await;
        publisher.claude_id = Some("cse_01AbC".into());
        let mut events = engine.subscribe();
        let now = Utc::now().timestamp_millis();
        let on_board = || relay.get(ItemKind::Session, "claude:c1").unwrap()["session"].clone();
        let writes = || relay.requests("PUT").len();

        // A finished turn that went out is not written again: that would bring a removed one back.
        hook(&engine, "UserPromptSubmit", now, json!({ "prompt": "Fix the login page" })).await;
        let done = hook(&engine, "Stop", now + 90_000, json!({})).await;
        settle(&mut publisher, &mut events).await;
        let before = writes();
        engine.set_session_pref("claude:c1".into(), None, Some(true), false, now + 91_000).await.unwrap();
        settle(&mut publisher, &mut events).await;
        assert_eq!(writes(), before, "a mute is nothing new for readers");
        hook(&engine, "SessionEnd", now + 400_000, json!({ "reason": "other" })).await;
        settle(&mut publisher, &mut events).await;
        assert_eq!(writes(), before);
        assert_eq!(on_board()["status"], "idle");
        assert_eq!(on_board()["status_changed_at_ms"], done.status_changed_at_ms);

        // The user goes on in the same session. Its question is still open when the machine pauses,
        // and it goes out although the end came before the write.
        hook(&engine, "SessionStart", now + 500_000, json!({ "source": "resume" })).await;
        hook(&engine, "UserPromptSubmit", now + 501_000, json!({ "prompt": "And the logout" })).await;
        settle(&mut publisher, &mut events).await;
        assert_eq!(on_board()["status"], "running");
        assert_eq!(on_board()["last_prompt_preview"], "And the logout");
        hook(&engine, "Elicitation", now + 502_000, json!({ "message": "Which page?" })).await;
        hook(&engine, "SessionEnd", now + 800_000, json!({ "reason": "other" })).await;
        settle(&mut publisher, &mut events).await;
        assert_eq!(on_board()["status"], "waiting_input");
        assert_eq!(on_board()["waiting"]["message_preview"], "Which page?");

        // Work that was cut off is news, but only once.
        hook(&engine, "UserPromptSubmit", now + 900_000, json!({ "prompt": "The first one" })).await;
        settle(&mut publisher, &mut events).await;
        hook(&engine, "SessionEnd", now + 901_000, json!({ "reason": "other" })).await;
        settle(&mut publisher, &mut events).await;
        assert_eq!(on_board()["status"], "ended");
        let before = writes();
        engine.set_session_pref("claude:c1".into(), None, Some(true), false, now + 902_000).await.unwrap();
        settle(&mut publisher, &mut events).await;
        assert_eq!(writes(), before);
    }

    /// The metadata of a Cursor machine: agent `bc-1` with `name`.
    fn cursor_metadata(socket: &Path, name: std::sync::Arc<std::sync::Mutex<&'static str>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::UnixListener::bind(socket).unwrap();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut request = [0; 512];
                let n = stream.read(&mut request).await.unwrap();
                let request = String::from_utf8_lossy(&request[..n]).to_string();
                let name = *name.lock().unwrap();
                let (status, body) = match request.split_whitespace().nth(1) {
                    Some("/v1/meta-data/agent/id") => ("200 OK", "bc-1"),
                    Some("/v1/meta-data/agent/name") if !name.is_empty() => ("200 OK", name),
                    _ => ("404 Not Found", "{}"),
                };
                let _ = stream.write_all(format!("HTTP/1.1 {status}\r\n\r\n{body}").as_bytes()).await;
            }
        });
    }

    /// The hooks of a real agent on 2026-12-30: the first turn has no prompt and no answer.
    #[tokio::test]
    async fn the_first_turn_of_a_cursor_agent_is_called_by_its_name() {
        let tmp = tempfile::TempDir::new().unwrap();
        let relay = FakeBoard::start().await;
        let (engine, mut publisher) = machine(&relay, tmp.path()).await;
        publisher.cursor_socket = tmp.path().join("api.sock");
        let name = std::sync::Arc::new(std::sync::Mutex::new(""));
        cursor_metadata(&publisher.cursor_socket, name.clone());
        let mut events = engine.subscribe();
        let now = Utc::now().timestamp_millis();
        let cursor_hook = |id: &'static str, event: &'static str, at_ms: i64, mut payload: serde_json::Value| {
            payload["conversation_id"] = id.into();
            payload["hook_event_name"] = event.into();
            payload["cursor_version"] = "3.40".into();
            payload["workspace_roots"] = json!(["/agent/repos/shop"]);
            let envelope = json!({ "agent": "grok", "event_hint": event, "received_at_ms": at_ms, "payload": payload });
            engine.ingest_and_wait(serde_json::from_value(envelope).unwrap())
        };
        let on_board = |key: &str| relay.get(ItemKind::Session, key).unwrap()["session"].clone();

        // The name can come later than the first hook.
        let read = json!({ "tool_name": "Read", "tool_use_id": "t1", "tool_input": { "path": "README.md" } });
        cursor_hook("bc-1", "preToolUse", now, read.clone()).await.unwrap();
        cursor_hook("task-call-1", "preToolUse", now, read).await.unwrap();
        settle(&mut publisher, &mut events).await;
        assert!(on_board("grok:bc-1")["agent_title"].is_null());
        *name.lock().unwrap() = "Read the README";
        cursor_hook("bc-1", "stop", now + 1_000, json!({ "status": "completed" })).await.unwrap();
        settle(&mut publisher, &mut events).await;
        let first = on_board("grok:bc-1");
        assert_eq!((&first["agent_title"], &first["status"]), (&json!("Read the README"), &json!("idle")));

        *name.lock().unwrap() = "Read and fix the README";
        cursor_hook("bc-1", "beforeSubmitPrompt", now + 2_000, json!({ "prompt": "Fix it" })).await.unwrap();
        settle(&mut publisher, &mut events).await;
        assert_eq!(on_board("grok:bc-1")["agent_title"], "Read and fix the README");
        assert!(on_board("grok:task-call-1")["agent_title"].is_null());
        let written = relay.get(ItemKind::Session, "grok:bc-1").unwrap();
        assert_eq!(written["url"], "https://cursor.com/agents/bc-1");

        // The end comes before the failure was written.
        *name.lock().unwrap() = "Fix the README";
        cursor_hook("bc-1", "stop", now + 3_000, json!({ "status": "error" })).await.unwrap();
        cursor_hook("bc-1", "sessionEnd", now + 3_100, json!({ "reason": "completed" })).await.unwrap();
        settle(&mut publisher, &mut events).await;
        let failed = on_board("grok:bc-1");
        assert_eq!((&failed["agent_title"], &failed["status"]), (&json!("Fix the README"), &json!("error")));
    }

    #[tokio::test]
    async fn a_question_ends_with_its_session_on_a_machine_that_does_not_pause() {
        let tmp = tempfile::TempDir::new().unwrap();
        let relay = FakeBoard::start().await;
        let (engine, mut publisher) = machine(&relay, tmp.path()).await;
        publisher.claude_id = None;
        let mut events = engine.subscribe();
        let now = Utc::now().timestamp_millis();
        let status = || relay.get(ItemKind::Session, "claude:c1").unwrap()["session"]["status"].clone();
        hook(&engine, "UserPromptSubmit", now, json!({ "prompt": "Fix it" })).await;
        hook(&engine, "Elicitation", now + 1_000, json!({ "message": "Which page?" })).await;
        settle(&mut publisher, &mut events).await;
        assert_eq!(status(), "waiting_input");
        hook(&engine, "SessionEnd", now + 2_000, json!({ "reason": "other" })).await;
        settle(&mut publisher, &mut events).await;
        assert_eq!(status(), "ended");
        let before = relay.requests("PUT").len();
        engine.set_session_pref("claude:c1".into(), None, Some(true), false, now + 3_000).await.unwrap();
        settle(&mut publisher, &mut events).await;
        assert_eq!(relay.requests("PUT").len(), before);
    }

    #[tokio::test]
    async fn a_session_that_ended_before_the_start_is_left_alone_until_it_goes_on() {
        let tmp = tempfile::TempDir::new().unwrap();
        let relay = FakeBoard::start().await;
        let (engine, mut publisher) = machine(&relay, tmp.path()).await;
        let now = Utc::now().timestamp_millis();
        hook(&engine, "UserPromptSubmit", now - 2, json!({ "prompt": "Fix it" })).await;
        hook(&engine, "SessionEnd", now - 1, json!({ "reason": "other" })).await;
        let mut events = engine.subscribe();
        publisher.mark_all_due().await;
        settle(&mut publisher, &mut events).await;
        assert!(relay.requests("PUT").is_empty());

        hook(&engine, "UserPromptSubmit", now, json!({ "prompt": "Go on" })).await;
        settle(&mut publisher, &mut events).await;
        let item = relay.get(ItemKind::Session, "claude:c1").unwrap();
        assert_eq!(item["session"]["status"], "running");
    }

    #[tokio::test]
    async fn a_phone_is_registered_with_its_handle_until_the_link_ends() {
        let tmp = tempfile::TempDir::new().unwrap();
        let relay = FakeBoard::start().await;
        let (_engine, mut publisher) = machine(&relay, tmp.path()).await;
        // An FCM token can be long, and the handle holds it sealed.
        let handle = format!("hch1.{}", "a".repeat(6_000));
        for platform in ["ios", "android", "toaster"] {
            let phone = json!({ "platform": platform, "e2ee_key": "k", "alert_handle": handle });
            relay.put(ItemKind::Device, platform, 1, phone.to_string().as_bytes());
        }
        assert!(publisher.refresh_phones().await.is_ok());

        let store = SqliteStore::open_reader(&tmp.path().join("vm.db")).unwrap();
        let placeholder = Some(crate::bridge::pairing::sha256_hex(&handle));
        let phones = store.list_active_push_targets().unwrap();
        assert_eq!(phones.len(), 2);
        for phone in phones {
            let (token, grant, other) = match phone.platform.as_str() {
                "ios" => (phone.tokens.alert_token, phone.tokens.alert_grant, phone.tokens.fcm_token),
                _ => (phone.tokens.fcm_token, phone.tokens.fcm_grant, phone.tokens.alert_token),
            };
            assert_eq!((token, grant, other), (placeholder.clone(), Some(handle.clone()), None));
        }

        relay.answer_with(Some(410));
        let (_stop, stopped) = watch::channel(false);
        tokio::time::timeout(Duration::from_secs(5), publisher.run(stopped)).await.unwrap();
        assert!(store.list_active_push_targets().unwrap().is_empty());
    }
}
