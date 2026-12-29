//! A stand-in for the relay's cloud board over HTTP, for the tests of this module.

use super::{BoardAccess, CloudLink, ItemKind, SessionItem};
use crate::engine::SessionEngine;
use crate::protocol::{RawHookEnvelope, SessionSnapshot, SessionStatus};
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone)]
pub struct FakeBoard {
    pub link: CloudLink,
    inner: Arc<Mutex<Inner>>,
}

#[derive(Default)]
struct Inner {
    /// Answers everything with this status instead.
    status: Option<u16>,
    items: HashMap<String, (i64, String)>,
    /// `PUT /devices/<slot>` and the like, in order.
    requests: Vec<String>,
}

impl FakeBoard {
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let board = Self { link: CloudLink::generate(&url).unwrap(), inner: Default::default() };
        let app = axum::Router::new().fallback(answer).with_state(board.clone());
        tokio::spawn(async move { axum::serve(listener, app).await });
        board
    }

    pub fn viewer(&self) -> BoardAccess {
        self.link.viewer().unwrap()
    }

    pub fn answer_with(&self, status: Option<u16>) {
        self.inner.lock().unwrap().status = status;
    }

    pub fn requests(&self, start: &str) -> Vec<String> {
        let inner = self.inner.lock().unwrap();
        inner.requests.iter().filter(|r| r.starts_with(start)).cloned().collect()
    }

    pub fn put(&self, kind: ItemKind, id: &str, seq: i64, plain: &[u8]) {
        let board = self.viewer();
        let slot = board.slot(kind, id);
        let sealed = board.seal(kind, &slot, seq, plain).unwrap();
        self.inner.lock().unwrap().items.insert(path(kind, &slot), (seq, sealed));
    }

    /// What is on the board under this name, opened.
    pub fn get(&self, kind: ItemKind, id: &str) -> Option<Value> {
        let board = self.viewer();
        let slot = board.slot(kind, id);
        let (seq, sealed) = self.inner.lock().unwrap().items.get(&path(kind, &slot)).cloned()?;
        Some(serde_json::from_slice(&board.open(kind, &slot, seq, &sealed).unwrap()).unwrap())
    }

    /// The live frame of a session item.
    pub fn frame(&self, session: &SessionSnapshot, rev: i64, at_ms: i64) -> String {
        let board = self.viewer();
        let slot = board.slot(ItemKind::Session, &session.session_key);
        let item = SessionItem { v: 1, session: Some(session.clone()), url: None };
        let e = board.seal(ItemKind::Session, &slot, rev, &serde_json::to_vec(&item).unwrap()).unwrap();
        json!({ "t": "item", "slot": slot, "seq": rev, "rev": rev, "at_ms": at_ms, "e": e }).to_string()
    }
}

fn path(kind: ItemKind, slot: &str) -> String {
    format!("{}s/{slot}", kind.as_str())
}

async fn answer(State(board): State<FakeBoard>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    let body = axum::body::to_bytes(body, usize::MAX).await.unwrap();
    // /v1/cloud/<board>/<path>
    let path = parts.uri.path().splitn(5, '/').nth(4).unwrap_or("").to_string();
    let mut inner = board.inner.lock().unwrap();
    inner.requests.push(format!("{} /{path}", parts.method));
    let mut status = inner.status.unwrap_or(200);
    let mut reply = json!({ "ok": status == 200 });
    match parts.method.as_str() {
        _ if status != 200 => {}
        "PUT" => {
            let body: Value = serde_json::from_slice(&body).unwrap();
            let seq = body["seq"].as_i64().unwrap();
            let known = inner.items.get(&path).map(|(seq, _)| *seq);
            if let Some(known) = known.filter(|known| *known >= seq) {
                reply = json!({ "ok": true, "stale": true, "rev": 1, "seq": known });
            } else {
                inner.items.insert(path, (seq, body["e"].as_str().unwrap().to_string()));
            }
        }
        "DELETE" => {
            inner.items.remove(&path);
        }
        "GET" => {
            let items = inner.items.iter().filter_map(|(at, (seq, e))| {
                let slot = at.strip_prefix(&format!("{path}/"))?;
                Some(json!({ "slot": slot, "seq": seq, "rev": 1, "at_ms": 1, "e": e }))
            });
            reply["items"] = items.collect();
        }
        _ => status = 404,
    }
    let status = StatusCode::from_u16(status).unwrap();
    (status, [("x-robots-tag", "noindex")], axum::Json(reply)).into_response()
}

/// Waits for something another task does.
pub async fn until(mut is_done: impl FnMut() -> bool) {
    for _ in 0..400 {
        if is_done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("it did not happen in time");
}

/// A Claude hook of the session `claude:c1`, as it arrives at the daemon of the machine.
pub async fn hook(engine: &SessionEngine, event: &str, at_ms: i64, mut payload: Value) -> SessionSnapshot {
    payload["session_id"] = "c1".into();
    payload["cwd"] = "/home/user/app".into();
    let envelope: RawHookEnvelope = serde_json::from_value(json!({
        "agent": "claude", "event_hint": event, "received_at_ms": at_ms, "payload": payload,
    }))
    .unwrap();
    engine.ingest_and_wait(envelope).await.unwrap().unwrap()
}

/// A session as a machine writes it.
pub fn session(key: &str, status: SessionStatus, at_ms: i64) -> SessionSnapshot {
    serde_json::from_value(json!({
        "session_key": key, "agent": "claude", "surface": "cli", "project_name": "app", "status": status,
        "seq": 1, "turn_seq": 1, "started_at_ms": at_ms, "status_changed_at_ms": at_ms, "last_event_at_ms": at_ms,
    }))
    .unwrap()
}
