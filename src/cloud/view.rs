//! The part that runs on the user's computer: reads the cloud board and lists its sessions next to
//! the local ones.

use super::{adopt_session, BoardAccess, CloudConfig, CloudHandle, ItemKind, SessionItem};
use crate::engine::{SessionEngine, CLOUD_VISIBLE_MS};
use crate::protocol::StreamEvent;
use crate::relay::proxy::connect_relay;
use anyhow::{ensure, Context, Result};
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use tokio::sync::{broadcast, watch};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::Message;
use tracing::{debug, warn};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const PING_INTERVAL: Duration = Duration::from_secs(25);
const MAX_BACKOFF: Duration = Duration::from_secs(60);
const CLOSED_CODE: u16 = 4003;
/// Longer than the key of any real session.
const MAX_KEY_CHARS: usize = 160;

/// What the board sends. Kinds from a newer relay are skipped.
#[derive(Debug, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
enum Frame {
    Item { slot: String, seq: i64, rev: i64, at_ms: i64, e: String },
    Gone { slot: String },
    Synced { rev: i64, slots: Vec<String> },
    #[serde(other)]
    Unknown,
}

enum End {
    /// The configuration changed or the daemon stops.
    Asked,
    Lost,
    /// The link was removed on another device.
    Closed,
}

struct Listed {
    key: String,
    last_event_at_ms: i64,
}

pub struct CloudWatcher {
    engine: SessionEngine,
    cloud: CloudHandle,
    http: Option<reqwest::Client>,
    /// The session behind each slot that is listed here.
    listed: HashMap<String, Listed>,
    rev: i64,
    /// The whole board came in once since `rev` was 0.
    is_loaded: bool,
}

impl CloudWatcher {
    pub fn new(engine: SessionEngine, cloud: CloudHandle) -> Self {
        let http = super::http_client().map_err(|e| warn!("cloud board: {e:#}")).ok();
        Self { engine, cloud, http, listed: HashMap::new(), rev: 0, is_loaded: false }
    }

    pub async fn run(mut self, mut stop: watch::Receiver<bool>) {
        let mut changed = self.cloud.subscribe();
        let mut backoff = Duration::from_secs(1);
        while !*stop.borrow() {
            let cfg = changed.borrow_and_update().clone().filter(|c| c.show_here);
            let Some(cfg) = cfg else {
                self.forget_all().await;
                tokio::select! {
                    _ = stop.changed() => {}
                    res = changed.changed() => if res.is_err() { return },
                }
                continue;
            };
            let end = tokio::select! {
                _ = stop.changed() => End::Asked,
                _ = changed.changed() => End::Asked,
                end = self.watch(&cfg, &mut backoff) => end,
            };
            match end {
                End::Asked => {
                    // Another link is another board, and other settings mark the sessions otherwise.
                    self.start_over();
                    if self.cloud.config().map(|c| c.link) != Some(cfg.link) {
                        self.forget_all().await;
                    }
                }
                End::Closed => {
                    if let Err(e) = self.cloud.forget_closed(&cfg.link) {
                        warn!("could not remove the cloud link here: {e:#}");
                        tokio::time::sleep(MAX_BACKOFF).await;
                    }
                }
                End::Lost => {
                    let wait = backoff;
                    backoff = (backoff * 2).min(MAX_BACKOFF);
                    tokio::select! {
                        _ = stop.changed() => {}
                        _ = changed.changed() => backoff = Duration::from_secs(1),
                        _ = tokio::time::sleep(wait) => {}
                    }
                }
            }
        }
    }

    async fn watch(&mut self, cfg: &CloudConfig, backoff: &mut Duration) -> End {
        let board = match cfg.link.viewer() {
            Ok(board) => board,
            Err(e) => {
                warn!("the cloud link is damaged: {e:#}");
                return End::Lost;
            }
        };
        let request = match self.request(&board) {
            Ok(request) => request,
            Err(e) => {
                warn!("cloud board request failed: {e:#}");
                return End::Lost;
            }
        };
        let mut ws = match tokio::time::timeout(CONNECT_TIMEOUT, connect_relay(request)).await {
            Ok(Ok((ws, _))) => ws,
            Ok(Err(e)) => {
                debug!("cloud board not reachable: {e:#}");
                return End::Lost;
            }
            Err(_) => return End::Lost,
        };
        let mut events = self.engine.subscribe();
        let mut ping = tokio::time::interval(PING_INTERVAL);
        let mut is_answered = true;
        // Before that, a session the user removed can have a new turn that is still on its way.
        let mut is_synced = false;
        loop {
            tokio::select! {
                _ = ping.tick() => {
                    if !is_answered || ws.send(Message::Text("ping".into())).await.is_err() {
                        return End::Lost;
                    }
                    is_answered = false;
                    // For the ones that could not be deleted before and for events that were lost.
                    if is_synced {
                        self.remove_from_board(&board, cfg).await;
                    }
                }
                event = events.recv() => match event {
                    Ok(StreamEvent::SessionRemoved { session_key, .. }) => {
                        if is_synced && self.listed.values().any(|l| l.key == session_key) {
                            self.remove_from_board(&board, cfg).await;
                        }
                    }
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => return End::Asked,
                },
                message = ws.next() => match message {
                    Some(Ok(Message::Text(text))) => {
                        is_answered = true;
                        *backoff = Duration::from_secs(1);
                        if text.as_str() != "pong" {
                            is_synced |= self.take(&board, cfg, text.as_str()).await;
                        }
                    }
                    Some(Ok(Message::Close(Some(frame))))
                        if frame.code == CloseCode::Library(CLOSED_CODE) => return End::Closed,
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return End::Lost,
                    Some(Ok(_)) => {}
                },
            }
        }
    }

    fn request(&self, board: &BoardAccess) -> Result<tokio_tungstenite::tungstenite::handshake::client::Request> {
        let url = board.url(&format!("/live?after={}", self.rev)).replacen("http", "ws", 1);
        let mut request = url.into_client_request()?;
        for (name, value) in board.auth_headers() {
            request.headers_mut().insert(name, HeaderValue::from_str(&value)?);
        }
        Ok(request)
    }

    /// Returns whether everything on the board has come in now.
    async fn take(&mut self, board: &BoardAccess, cfg: &CloudConfig, text: &str) -> bool {
        match serde_json::from_str(text) {
            Ok(Frame::Item { slot, seq, rev, at_ms, e }) => {
                match open_item(board, &slot, seq, &e) {
                    Ok(item) => self.show(cfg, slot, item, at_ms).await,
                    Err(e) => debug!("skipping an unreadable cloud session: {e:#}"),
                }
                self.rev = self.rev.max(rev);
            }
            Ok(Frame::Gone { slot }) => self.forget(&slot).await,
            Ok(Frame::Synced { rev, slots }) => {
                let there: HashSet<String> = slots.into_iter().collect();
                let gone: Vec<String> =
                    self.listed.keys().filter(|slot| !there.contains(*slot)).cloned().collect();
                for slot in gone {
                    self.forget(&slot).await;
                }
                self.rev = self.rev.max(rev);
                self.is_loaded = true;
                self.cloud.loaded_tx.send_replace(Some(cfg.link.clone()));
                // What the user removed while there was no connection.
                self.remove_from_board(board, cfg).await;
                return true;
            }
            Ok(Frame::Unknown) => {}
            Err(e) => debug!("unknown cloud board frame: {e}"),
        }
        false
    }

    async fn show(&mut self, cfg: &CloudConfig, slot: String, item: SessionItem, written_at_ms: i64) {
        let now_ms = Utc::now().timestamp_millis();
        let Some(mut session) = adopt_session(item, written_at_ms, now_ms, cfg.phone_has_link) else {
            return self.forget(&slot).await;
        };
        if let Some(cloud) = session.cloud.as_mut() {
            cloud.already_told = !self.is_loaded;
        }
        let listed = Listed { key: session.session_key.clone(), last_event_at_ms: session.last_event_at_ms };
        self.listed.insert(slot, listed);
        let _ = self.engine.set_cloud_session(session, written_at_ms, now_ms).await;
    }

    async fn forget(&mut self, slot: &str) {
        if let Some(Listed { key, .. }) = self.listed.remove(slot) {
            let _ = self.engine.remove_cloud_session(key).await;
        }
    }

    /// A session the user removed here also leaves the phones that read the board themselves.
    async fn remove_from_board(&self, board: &BoardAccess, cfg: &CloudConfig) {
        let Some(http) = self.http.as_ref().filter(|_| cfg.phone_has_link) else {
            return;
        };
        let now_ms = Utc::now().timestamp_millis();
        let Ok((_, visible)) = self.engine.list_sessions(false, now_ms).await else {
            return;
        };
        let visible: HashSet<String> = visible.into_iter().map(|s| s.session_key).collect();
        for (slot, Listed { key, last_event_at_ms }) in &self.listed {
            // One that only became too old here can still be pinned on a phone.
            if visible.contains(key) || now_ms - last_event_at_ms > CLOUD_VISIBLE_MS {
                continue;
            }
            // Only the user's own removal counts, not a copy that ran here and left the list.
            if !matches!(self.engine.get_local_session(key.clone()).await, Ok(None)) {
                continue;
            }
            if let Err(e) = board.remove_session(http, slot).await {
                debug!("a removed cloud session stays on the board for now: {e:#}");
                return;
            }
        }
    }

    async fn forget_all(&mut self) {
        self.start_over();
        self.cloud.loaded_tx.send_replace(None);
        let slots: Vec<String> = self.listed.keys().cloned().collect();
        for slot in slots {
            self.forget(&slot).await;
        }
    }

    fn start_over(&mut self) {
        self.rev = 0;
        self.is_loaded = false;
    }
}

fn open_item(board: &BoardAccess, slot: &str, seq: i64, sealed: &str) -> Result<SessionItem> {
    let plain = board.open(ItemKind::Session, slot, seq, sealed)?;
    let item: SessionItem = serde_json::from_slice(&plain).context("unknown session format")?;
    // A machine may only write under the session's own name, so it can never cover another one.
    if let Some(s) = &item.session {
        ensure!(s.session_key.chars().count() <= MAX_KEY_CHARS, "session key too long");
        ensure!(board.slot(ItemKind::Session, &s.session_key) == slot, "wrong slot");
    }
    Ok(item)
}

#[cfg(test)]
mod tests {
    use super::super::fake_board::{session, FakeBoard};
    use super::*;
    use crate::paths::HerdallPaths;
    use crate::protocol::{SessionSnapshot, SessionStatus};
    use crate::store::SqliteStore;

    fn computer(relay: &FakeBoard, dir: &std::path::Path) -> (CloudWatcher, CloudConfig) {
        let engine = SessionEngine::start(SqliteStore::open_writer(&dir.join("c.db")).unwrap()).unwrap();
        let cfg = CloudConfig { link: relay.link.clone(), show_here: true, phone_has_link: true };
        let cloud = CloudHandle::new(HerdallPaths::from_root(dir.join("d")), Some(cfg.clone()));
        (CloudWatcher::new(engine, cloud), cfg)
    }

    fn synced(relay: &FakeBoard, sessions: &[&SessionSnapshot]) -> String {
        let board = relay.viewer();
        let slots: Vec<String> =
            sessions.iter().map(|s| board.slot(ItemKind::Session, &s.session_key)).collect();
        serde_json::json!({ "t": "synced", "rev": 9, "slots": slots }).to_string()
    }

    #[tokio::test]
    async fn only_what_comes_after_the_first_load_is_news() {
        let tmp = tempfile::TempDir::new().unwrap();
        let relay = FakeBoard::start().await;
        let (mut watcher, cfg) = computer(&relay, tmp.path());
        let board = relay.viewer();
        let now = Utc::now().timestamp_millis();
        let old = session("claude:old", SessionStatus::Error, now);
        let new = session("claude:new", SessionStatus::Error, now);

        assert!(!watcher.take(&board, &cfg, &relay.frame(&old, 1, now)).await);
        // The connection broke here: the rest of the board is still no news.
        watcher.take(&board, &cfg, &relay.frame(&new, 2, now)).await;
        assert!(watcher.take(&board, &cfg, &synced(&relay, &[&old, &new])).await);
        watcher.take(&board, &cfg, &relay.frame(&new, 3, now)).await;

        let is_told = |s: SessionSnapshot| s.cloud.unwrap().already_told;
        let get = |key: &str| watcher.engine.get_session(key.to_string());
        assert!(is_told(get("claude:old").await.unwrap().unwrap()));
        assert!(!is_told(get("claude:new").await.unwrap().unwrap()));
    }

    #[tokio::test]
    async fn a_removal_reaches_the_board_later_when_it_could_not_at_once() {
        let tmp = tempfile::TempDir::new().unwrap();
        let relay = FakeBoard::start().await;
        let (mut watcher, cfg) = computer(&relay, tmp.path());
        let board = relay.viewer();
        let now = Utc::now().timestamp_millis();
        let kept = session("claude:kept", SessionStatus::Idle, now);
        let removed = session("claude:removed", SessionStatus::Idle, now);
        for (rev, s) in [(1, &kept), (2, &removed)] {
            relay.put(ItemKind::Session, &s.session_key, rev, b"{}");
            watcher.take(&board, &cfg, &relay.frame(s, rev, now)).await;
        }
        // Without a connection nobody hears of it.
        let key = removed.session_key.clone();
        watcher.engine.set_session_pref(key, None, None, true, now + 1).await.unwrap();

        relay.answer_with(Some(429));
        watcher.take(&board, &cfg, &synced(&relay, &[&kept, &removed])).await;
        assert_eq!(relay.requests("DELETE").len(), 1);
        relay.answer_with(None);
        watcher.remove_from_board(&board, &cfg).await;
        assert!(relay.get(ItemKind::Session, "claude:removed").is_none());
        assert!(relay.get(ItemKind::Session, "claude:kept").is_some());
    }

    #[tokio::test]
    async fn an_overlong_key_is_refused() {
        let relay = FakeBoard::start().await;
        let now = Utc::now().timestamp_millis();
        let open = |key: String| {
            let frame = relay.frame(&session(&key, SessionStatus::Idle, now), 1, now);
            let Ok(Frame::Item { slot, seq, e, .. }) = serde_json::from_str(&frame) else {
                panic!("no item");
            };
            open_item(&relay.viewer(), &slot, seq, &e)
        };
        assert!(open(format!("claude:{}", "a".repeat(100))).is_ok());
        assert!(open(format!("claude:{}", "a".repeat(200))).is_err());
    }
}
