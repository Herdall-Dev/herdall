use crate::a2ui::projector::{build_session_detail_create_surface, MissionControlProjector};
use crate::a2ui::{CallAgentFunctionEnvelope, CallAgentFunctionPayload, A2UI_VERSION};
use crate::apns::{validate_and_store_push_tokens, ApnsDispatcher, RegisterPushTokensPayload};
use crate::bridge::actions::dispatch_a2ui_action;
use crate::bridge::pairing::PairingManager;
use crate::bridge::tls::ensure_rustls_provider;
use crate::engine::SessionEngine;
use crate::file_preview::{FilePreviewConfig, FilePreviewRequest, FilePreviewService};
use crate::gate::{GateBroker, GateDecision};
use crate::handoff::{
    build_handoff_brief, spawn_plan_mode_handoff, validate_plan_handoff_repo, HandoffBriefContext,
    HandoffConfig,
};
use crate::inbox::{
    decode_b64_flexible, format_inbox_steering_whisper, InboxChunkInput, InboxManager,
};
use crate::paths::HerdallPaths;
use crate::open_reply::dispatch::{Caller, ReplyDesk};
use crate::open_sessions::{page_end, HistoryResponse};
use crate::phone_error;
use crate::steering::{SteeringBroker, SteeringMode};
use crate::protocol::{
    AgentKind, AgentQuota, DailyFlightLog, HostPowerState, RunNode, SessionSnapshot, SessionStatus,
    StreamEvent,
};
use crate::server::build_handoff_response;
use crate::relay::crypto::{
    compute_revocation_proof, decode_b64url_12, decode_b64url_32, decode_b64url_65_p256_pub,
    decrypt_pair_request, encrypt_pair_response, host_accept_handshake, mint_device_ticket,
    random_bytes, EphemeralP256, SessionCipher,
};
use crate::relay::proxy::{connect_relay, WsStream};
use crate::relay::{RelayConfig, RelayHandle};
use crate::store::SqliteStore;
use anyhow::{anyhow, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::{broadcast, mpsc, watch};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::Message;
use tracing::{debug, info, warn};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const PING_INTERVAL: Duration = Duration::from_secs(25);
const PONG_TIMEOUT: Duration = Duration::from_secs(10);
const SLEEP_WAKE_JUMP_THRESHOLD: Duration = Duration::from_secs(30);
const HEALTHY_RESET_THRESHOLD: Duration = Duration::from_secs(30);
const MAX_OUTER_H2C_BYTES: usize = 480 * 1024; // Safety margin under 512 KiB DO limit.

#[derive(Clone)]
pub struct RelayClientContext {
    pub engine: SessionEngine,
    pub pairing: PairingManager,
    pub relay: RelayHandle,
    pub gate: Arc<GateBroker>,
    pub apns: Arc<ApnsDispatcher>,
    pub steering: Arc<SteeringBroker>,
    pub replies: ReplyDesk,
    pub inbox: Arc<InboxManager>,
    pub handoff_cfg: Arc<std::sync::Mutex<HandoffConfig>>,
    pub file_preview_cfg: Arc<std::sync::Mutex<FilePreviewConfig>>,
    pub file_preview_svc: Arc<FilePreviewService>,
    pub paths: HerdallPaths,
    pub db_path: PathBuf,
    pub home_dir: PathBuf,
    pub host_name: String,
    pub tls_fingerprint: String,
}

struct RemoteClientSession {
    device_id: String,
    authenticated: bool,
    include_ended: bool,
    cipher: SessionCipher,
    projector: MissionControlProjector,
    last_sent_key: Option<(u64, u8)>,
}

#[derive(Debug, Deserialize)]
struct InnerPairExchangeRequest {
    #[allow(dead_code)]
    t: String,
    code: String,
    device_name: String,
    platform: String,
}

#[derive(Debug, Serialize)]
struct RemotePairExchangeResponse {
    device_id: String,
    device_token: String,
    device_name: String,
    platform: String,
    daemon_epoch: String,
    e2ee_key: String,
    relay_url: String,
    room_id: String,
    client_ticket: String,
}

fn to_ws_host_url(base_url: &str, room_id: &str) -> Result<String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    let ws_base = if let Some(rest) = trimmed.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        return Err(anyhow!("unsupported relay URL scheme: {trimmed}"));
    };
    Ok(format!("{ws_base}/v1/rooms/{room_id}/host"))
}

pub async fn run_relay_client(ctx: RelayClientContext, mut shutdown_rx: watch::Receiver<bool>) {
    ensure_rustls_provider();
    let mut cfg_rx = ctx.relay.subscribe();
    let mut backoff = Duration::from_secs(1);

    loop {
        if *shutdown_rx.borrow() {
            break;
        }
        let cfg = cfg_rx.borrow_and_update().clone();
        if !cfg.enabled {
            ctx.relay.set_connected(false);
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                res = cfg_rx.changed() => {
                    if res.is_err() {
                        break;
                    }
                }
            }
            backoff = Duration::from_secs(1);
            continue;
        }

        let room_id = cfg.room_id();
        let ws_url = match to_ws_host_url(&cfg.normalized_url(), &room_id) {
            Ok(u) => u,
            Err(e) => {
                warn!("relay client invalid URL: {e:#}");
                ctx.relay.set_connected(false);
                if wait_backoff(&mut backoff, &mut cfg_rx, &mut shutdown_rx).await {
                    break;
                }
                continue;
            }
        };

        let gate_key_b64 = match cfg.room_gate_key_b64() {
            Ok(k) => k,
            Err(e) => {
                warn!("relay gate key derivation failed: {e:#}");
                break;
            }
        };

        let mut req = match ws_url.as_str().into_client_request() {
            Ok(r) => r,
            Err(e) => {
                warn!("relay WS request build failed: {e}");
                if wait_backoff(&mut backoff, &mut cfg_rx, &mut shutdown_rx).await {
                    break;
                }
                continue;
            }
        };
        if let Ok(auth_val) = HeaderValue::from_str(&format!("Bearer {}", cfg.host_secret)) {
            req.headers_mut().insert("Authorization", auth_val);
        }
        if let Ok(gate_val) = HeaderValue::from_str(&gate_key_b64) {
            req.headers_mut().insert("X-Herdall-Gate-Key", gate_val);
        }

        let connect_fut = tokio::time::timeout(CONNECT_TIMEOUT, connect_relay(req));
        let connect_res = tokio::select! {
            biased;
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
                continue;
            }
            res = cfg_rx.changed() => {
                if res.is_err() {
                    break;
                }
                backoff = Duration::from_secs(1);
                continue;
            }
            res = connect_fut => res,
        };

        match connect_res {
            Ok(Ok((ws_stream, _resp))) => {
                let connected_at = Instant::now();
                ctx.relay.set_connected(true);
                info!("relay connected to {} (room={}...)", cfg.normalized_url(), &room_id[..8]);

                let exit_reason =
                    run_connected_session(&ctx, &cfg, ws_stream, &mut cfg_rx, &mut shutdown_rx)
                        .await;
                ctx.relay.set_connected(false);

                if connected_at.elapsed() >= HEALTHY_RESET_THRESHOLD {
                    backoff = Duration::from_secs(1);
                }

                match exit_reason {
                    SessionExit::Shutdown => break,
                    SessionExit::ConfigChanged => {
                        backoff = Duration::from_secs(1);
                        continue;
                    }
                    SessionExit::Disconnected => {
                        if wait_backoff(&mut backoff, &mut cfg_rx, &mut shutdown_rx).await {
                            break;
                        }
                    }
                }
            }
            Ok(Err(e)) => {
                ctx.relay.set_connected(false);
                warn!("relay connect failed ({}): {e:#}", cfg.normalized_url());
                if wait_backoff(&mut backoff, &mut cfg_rx, &mut shutdown_rx).await {
                    break;
                }
            }
            Err(_) => {
                ctx.relay.set_connected(false);
                warn!("relay connect timed out after {}s", CONNECT_TIMEOUT.as_secs());
                if wait_backoff(&mut backoff, &mut cfg_rx, &mut shutdown_rx).await {
                    break;
                }
            }
        }
    }

    ctx.relay.set_connected(false);
}

async fn wait_backoff(
    backoff: &mut Duration,
    cfg_rx: &mut watch::Receiver<RelayConfig>,
    shutdown_rx: &mut watch::Receiver<bool>,
) -> bool {
    let delay = *backoff;
    *backoff = (*backoff * 2).min(Duration::from_secs(30));
    tokio::select! {
        biased;
        _ = shutdown_rx.changed() => *shutdown_rx.borrow(),
        res = cfg_rx.changed() => {
            if res.is_err() {
                true
            } else {
                *backoff = Duration::from_secs(1);
                false
            }
        }
        _ = tokio::time::sleep(delay) => false,
    }
}

enum SessionExit {
    Shutdown,
    ConfigChanged,
    Disconnected,
}

type WsSink = futures_util::stream::SplitSink<WsStream, Message>;

async fn send_json_frame(ws_tx: &mut WsSink, value: &Value) -> bool {
    let Ok(text) = serde_json::to_string(value) else {
        return true;
    };
    ws_tx.send(Message::Text(text.into())).await.is_ok()
}

fn estimate_outer_h2c_bytes(conn_id: &str, plain_len: usize) -> usize {
    let escaped_conn_id_len = serde_json::to_string(conn_id)
        .map(|s| s.len())
        .unwrap_or_else(|_| conn_id.len() + 2);
    48 + escaped_conn_id_len + ((plain_len + 25) * 4 / 3 + 4)
}

fn inner_fits_outer_h2c_budget(conn_id: &str, inner: &Value) -> bool {
    serde_json::to_vec(inner)
        .is_ok_and(|plain| estimate_outer_h2c_bytes(conn_id, plain.len()) <= MAX_OUTER_H2C_BYTES)
}

/// The newest sessions of the page that fit into one frame; the phone asks for the rest again.
fn fitted_history_reply(conn_id: &str, call_id: &str, mut page: HistoryResponse) -> Value {
    let reply = |page: &HistoryResponse| json!({ "t": "history_res", "call_id": call_id, "ok": true, "history": page });
    page.sessions.iter_mut().for_each(strip_relay_private_fields);
    let whole = reply(&page);
    if inner_fits_outer_h2c_budget(conn_id, &whole) {
        return whole;
    }
    // One that would not even fit alone goes without its long parts, or is left out.
    page.sessions.retain_mut(|session| {
        let fits = |session: &SessionSnapshot| {
            let alone = HistoryResponse { sessions: vec![session.clone()], has_more: false };
            inner_fits_outer_h2c_budget(conn_id, &reply(&alone))
        };
        fits(session) || {
            session.last_outcome_detail = None;
            session.plan_steps.clear();
            fits(session)
        }
    });
    // Never an empty page that says there is more: the phone would ask forever.
    page.has_more &= !page.sessions.is_empty();
    loop {
        let fitted = reply(&page);
        if page.sessions.len() <= 1 || inner_fits_outer_h2c_budget(conn_id, &fitted) {
            return fitted;
        }
        let half = page.sessions.len() / 2;
        let end = page_end(&page.sessions, half, |s| s.last_event_at_ms);
        page.sessions.truncate(if end < page.sessions.len() { end } else { half });
        page.has_more = true;
    }
}

fn trim_file_preview_reply_to_budget(conn_id: &str, reply: &mut Value) {
    if inner_fits_outer_h2c_budget(conn_id, reply) {
        return;
    }
    for _ in 0..8 {
        if inner_fits_outer_h2c_budget(conn_id, reply) {
            return;
        }
        let plain_len = serde_json::to_vec(reply).map(|v| v.len()).unwrap_or(0);
        let outer_est = estimate_outer_h2c_bytes(conn_id, plain_len);
        if outer_est <= MAX_OUTER_H2C_BYTES {
            return;
        }
        let excess_outer = outer_est - MAX_OUTER_H2C_BYTES;
        let trim_bytes = ((excess_outer * 3) / 4).saturating_add(1024);
        let Some(preview) = reply.get_mut("preview").and_then(Value::as_object_mut) else {
            return;
        };
        // Only text may be shortened. An image part has its own size limit and no `content`.
        let Some(content) = preview.get("content").and_then(Value::as_str) else {
            return;
        };
        if content.is_empty() {
            return;
        }
        let mut end = content.len().saturating_sub(trim_bytes).min(content.len());
        while end > 0 && !content.is_char_boundary(end) {
            end -= 1;
        }
        let shortened = content[..end].to_string();
        preview.insert("content".to_string(), Value::String(shortened));
        preview.insert("truncated".to_string(), Value::Bool(true));
    }
    if !inner_fits_outer_h2c_budget(conn_id, reply) {
        if let Some(preview) = reply.get_mut("preview").and_then(Value::as_object_mut) {
            preview.insert("content".to_string(), Value::String(String::new()));
            preview.insert("truncated".to_string(), Value::Bool(true));
        }
    }
}

fn cap_plan_steps_active_window(steps: &[RunNode], cap: usize) -> Vec<RunNode> {
    if steps.len() <= cap {
        return steps.to_vec();
    }
    let mut chosen: Vec<usize> = Vec::with_capacity(cap);
    for (idx, s) in steps.iter().enumerate() {
        if chosen.len() >= cap {
            break;
        }
        if matches!(s.state.as_str(), "active" | "error") {
            chosen.push(idx);
        }
    }
    for (idx, s) in steps.iter().enumerate() {
        if chosen.len() >= cap {
            break;
        }
        if s.state == "pending" && !chosen.contains(&idx) {
            chosen.push(idx);
        }
    }
    for (idx, _) in steps.iter().enumerate().rev() {
        if chosen.len() >= cap {
            break;
        }
        if !chosen.contains(&idx) {
            chosen.push(idx);
        }
    }
    chosen.sort_unstable();
    chosen.into_iter().map(|i| steps[i].clone()).collect()
}

/// Projects an initial or resync `createSurface` inner payload that is guaranteed to fit within
/// `MAX_OUTER_H2C_BYTES` (480 KiB) by progressively trimming a cloned session list before
/// re-projecting:
/// 1. Strip `last_outcome_detail` on non-active sessions.
/// 2. Strip `plan_steps` on `Idle`/`Ended`/`Stale` sessions.
/// 3. Strip `last_outcome_detail` on remaining sessions.
/// 4. Cap `plan_steps` to 8 active/next steps on remaining sessions.
/// 5. Emergency fallback (only if still over budget): strip secondary fields / lowest-priority sessions.
#[allow(clippy::too_many_arguments)]
fn build_bounded_mission_snapshot_inner(
    projector: &mut MissionControlProjector,
    conn_id: &str,
    seq: u64,
    sessions: Vec<SessionSnapshot>,
    quotas: Vec<AgentQuota>,
    flight_log: DailyFlightLog,
    host_power: Option<HostPowerState>,
    caps: Option<Value>,
) -> Value {
    let mut project_and_wrap = |list: &[SessionSnapshot]| -> Value {
        let msg = projector.reset_with_snapshot_full(
            seq,
            list.to_vec(),
            quotas.clone(),
            flight_log.clone(),
            host_power.clone(),
        );
        match caps.as_ref() {
            Some(c) => json!({ "t": "a2ui", "msg": msg, "caps": c }),
            None => json!({ "t": "a2ui", "msg": msg }),
        }
    };

    let mut trimmed: Vec<SessionSnapshot> = sessions.into_iter().map(relay_view).collect();
    let inner0 = project_and_wrap(&trimmed);
    if inner_fits_outer_h2c_budget(conn_id, &inner0) {
        return inner0;
    }

    // Stage 1: strip `last_outcome_detail` on non-active sessions.
    for s in &mut trimmed {
        if !s.status.is_active() {
            s.last_outcome_detail = None;
        }
    }
    let inner1 = project_and_wrap(&trimmed);
    if inner_fits_outer_h2c_budget(conn_id, &inner1) {
        return inner1;
    }

    // Stage 2: strip `plan_steps` on Idle / Ended / Stale sessions.
    for s in &mut trimmed {
        if matches!(
            s.status,
            SessionStatus::Idle | SessionStatus::Ended | SessionStatus::Stale
        ) {
            s.plan_steps.clear();
        }
    }
    let inner2 = project_and_wrap(&trimmed);
    if inner_fits_outer_h2c_budget(conn_id, &inner2) {
        return inner2;
    }

    // Stage 3: strip `last_outcome_detail` on remaining sessions.
    for s in &mut trimmed {
        s.last_outcome_detail = None;
    }
    let inner3 = project_and_wrap(&trimmed);
    if inner_fits_outer_h2c_budget(conn_id, &inner3) {
        return inner3;
    }

    // Stage 4: cap `plan_steps` to 8 active/next steps on remaining sessions.
    for s in &mut trimmed {
        if s.plan_steps.len() > 8 {
            s.plan_steps = cap_plan_steps_active_window(&s.plan_steps, 8);
        }
    }
    let inner4 = project_and_wrap(&trimmed);
    if inner_fits_outer_h2c_budget(conn_id, &inner4) {
        return inner4;
    }

    // Stage 5a (emergency fallback): clear remaining checklists and secondary metadata on
    // non-active sessions first.
    for s in &mut trimmed {
        s.plan_steps.clear();
        if !s.status.is_active() {
            s.files_touched.clear();
            s.file_deltas.clear();
            s.advisories.clear();
        }
    }
    let mut inner = project_and_wrap(&trimmed);
    if inner_fits_outer_h2c_budget(conn_id, &inner) {
        return inner;
    }

    // Stage 5b: clear secondary metadata (`files_touched`, `file_deltas`, `advisories`) on
    // active sessions too before evicting any sessions.
    for s in &mut trimmed {
        s.files_touched.clear();
        s.file_deltas.clear();
        s.advisories.clear();
    }
    inner = project_and_wrap(&trimmed);
    if !inner_fits_outer_h2c_budget(conn_id, &inner) && !trimmed.is_empty() {
        trimmed.sort_by(|a, b| {
            // Sessions of a cloud machine go first: it writes the times and sizes itself, and must
            // not push out what runs on this computer.
            (a.cloud.is_some())
                .cmp(&b.cloud.is_some())
                .then_with(|| b.pinned.cmp(&a.pinned))
                .then_with(|| b.status.is_active().cmp(&a.status.is_active()))
                .then_with(|| b.last_event_at_ms.cmp(&a.last_event_at_ms))
        });
    }
    while !inner_fits_outer_h2c_budget(conn_id, &inner) && !trimmed.is_empty() {
        let next_len = (trimmed.len() * 3 / 4).min(trimmed.len() - 1);
        trimmed.truncate(next_len);
        inner = project_and_wrap(&trimmed);
    }
    inner
}

fn has_relay_private_fields(snapshot: &SessionSnapshot) -> bool {
    snapshot
        .pull_request
        .as_ref()
        .is_some_and(|pr| pr.url.is_some())
}

/// The single relay choke point for snapshots: every `SessionSnapshot` the relay client hands to
/// its `MissionControlProjector` or detail-surface builders goes through here. Strips what never
/// crosses the relay, even end-to-end encrypted: the pull request URL (it names the private
/// repository and organization). LAN and loopback keep it.
pub(crate) fn relay_view(mut snapshot: SessionSnapshot) -> SessionSnapshot {
    strip_relay_private_fields(&mut snapshot);
    snapshot
}

fn strip_relay_private_fields(snapshot: &mut SessionSnapshot) {
    if let Some(pr) = snapshot.pull_request.as_mut() {
        pr.url = None;
    }
}

/// `relay_view` for engine stream events. Borrows when nothing needs stripping.
fn relay_view_event(ev: &StreamEvent) -> Cow<'_, StreamEvent> {
    let needs_strip = match ev {
        StreamEvent::InitialSnapshot { sessions, .. } => {
            sessions.iter().any(has_relay_private_fields)
        }
        StreamEvent::SessionUpdated { session, .. } => has_relay_private_fields(session),
        StreamEvent::SessionRemoved { .. }
        | StreamEvent::EventAppended { .. }
        | StreamEvent::QuotasUpdated { .. }
        | StreamEvent::FlightLogUpdated { .. }
        | StreamEvent::HostPowerUpdated { .. } => false,
    };
    if !needs_strip {
        return Cow::Borrowed(ev);
    }
    let mut owned = ev.clone();
    match &mut owned {
        StreamEvent::InitialSnapshot { sessions, .. } => {
            sessions.iter_mut().for_each(strip_relay_private_fields);
        }
        StreamEvent::SessionUpdated { session, .. } => strip_relay_private_fields(session),
        _ => {}
    }
    Cow::Owned(owned)
}

/// Pre-checks the outer encrypted frame size BEFORE calling `encrypt_frame_b64` so `tx_seq` is
/// NEVER burned on oversized frames.
fn encrypt_h2c_frame_if_within_budget(
    conn_id: &str,
    cipher: &mut SessionCipher,
    inner: &Value,
) -> std::result::Result<Option<String>, ()> {
    let Ok(plain) = serde_json::to_vec(inner) else {
        return Ok(None);
    };
    let est_outer = estimate_outer_h2c_bytes(conn_id, plain.len());
    if est_outer > MAX_OUTER_H2C_BYTES {
        warn!(
            "skipping oversized relay h2c frame (est {} bytes > {} cap) for conn {} before encrypting",
            est_outer,
            MAX_OUTER_H2C_BYTES,
            conn_id
        );
        return Ok(None);
    }
    let Ok(enc_b64) = cipher.encrypt_frame_b64(&plain) else {
        return Err(());
    };
    let outer = json!({
        "t": "h2c",
        "conn_id": conn_id,
        "e": enc_b64,
    });
    let Ok(text) = serde_json::to_string(&outer) else {
        return Ok(None);
    };
    if text.len() > MAX_OUTER_H2C_BYTES {
        warn!(
            "skipping oversized relay h2c frame ({} bytes > {} cap) for conn {}",
            text.len(),
            MAX_OUTER_H2C_BYTES,
            conn_id
        );
        return Ok(None);
    }
    Ok(Some(text))
}

async fn send_encrypted_inner(
    ws_tx: &mut WsSink,
    conn_id: &str,
    session: &mut RemoteClientSession,
    inner: &Value,
) -> bool {
    match encrypt_h2c_frame_if_within_budget(conn_id, &mut session.cipher, inner) {
        Ok(Some(text)) => ws_tx.send(Message::Text(text.into())).await.is_ok(),
        Ok(None) => true,
        Err(()) => false,
    }
}

/// Sends an encrypted detail `createSurface` with progressive event trimming (`50 -> 25 -> 10 -> 0`)
/// so large logs never breach the 480 KiB outer frame cap.
async fn send_detail_surface_bounded(
    ws_tx: &mut WsSink,
    conn_id: &str,
    session: &mut RemoteClientSession,
    daemon_epoch: &str,
    snap: &crate::protocol::SessionSnapshot,
    events: Vec<crate::protocol::CanonicalEvent>,
) -> bool {
    match build_bounded_detail_surface_inner(
        &mut session.projector,
        conn_id,
        daemon_epoch,
        snap,
        events,
    ) {
        Some(inner) => send_encrypted_inner(ws_tx, conn_id, session, &inner).await,
        None => {
            warn!(
                "detail surface for {} still exceeds 480 KiB cap even with 0 events; skipping",
                snap.session_key
            );
            true
        }
    }
}

/// Builds the detail `createSurface` inner payload for the relay (through `relay_view`), trimming
/// events `50 -> 25 -> 10 -> 0` until it fits. `None` when even 0 events do not fit.
fn build_bounded_detail_surface_inner(
    projector: &mut MissionControlProjector,
    conn_id: &str,
    daemon_epoch: &str,
    snap: &SessionSnapshot,
    events: Vec<crate::protocol::CanonicalEvent>,
) -> Option<Value> {
    let snap = relay_view(snap.clone());
    let init_msg = projector.init_detail_surface(&snap, events.clone());
    for cap in [usize::MAX, 25, 10, 0] {
        let msg = if cap == usize::MAX {
            init_msg.clone()
        } else {
            let trimmed: Vec<_> = events.iter().take(cap).cloned().collect();
            build_session_detail_create_surface(daemon_epoch, &snap, &trimmed)
        };
        let inner = json!({ "t": "a2ui", "msg": msg });
        let plain = serde_json::to_vec(&inner).ok()?;
        // Check approximate base64url + JSON overhead before consuming a tx_seq!
        let est_outer = estimate_outer_h2c_bytes(conn_id, plain.len());
        if est_outer <= MAX_OUTER_H2C_BYTES {
            return Some(inner);
        }
    }
    None
}

async fn run_connected_session(
    ctx: &RelayClientContext,
    cfg: &RelayConfig,
    ws_stream: WsStream,
    cfg_rx: &mut watch::Receiver<RelayConfig>,
    shutdown_rx: &mut watch::Receiver<bool>,
) -> SessionExit {
    let (mut ws_tx, mut ws_rx) = ws_stream.split();
    let room_id = cfg.room_id();
    let room_gate_key = match cfg.room_gate_key() {
        Ok(k) => k,
        Err(_) => return SessionExit::Disconnected,
    };

    let mut active_clients: HashMap<String, RemoteClientSession> = HashMap::new();
    let mut stream_rx: Option<broadcast::Receiver<crate::protocol::StreamEvent>> = None;
    let mut revoked_rx = ctx.pairing.subscribe_revocations();
    let (fp_res_tx, mut fp_res_rx) = mpsc::channel::<(String, String, Value)>(16);

    let mut ping_interval = tokio::time::interval(PING_INTERVAL);
    ping_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ping_interval.tick().await; // consume immediate first tick

    let mut pending_pong_deadline: Option<Instant> = None;
    let mut last_wall_clock = SystemTime::now();

    loop {
        let pong_sleep = async {
            if let Some(deadline) = pending_pong_deadline {
                tokio::time::sleep_until(tokio::time::Instant::from_std(deadline)).await;
            } else {
                std::future::pending::<()>().await;
            }
        };

        let engine_recv = async {
            if let Some(ref mut rx) = stream_rx {
                rx.recv().await
            } else {
                std::future::pending().await
            }
        };

        tokio::select! {
            biased;
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    let _ = ws_tx.send(Message::Close(None)).await;
                    return SessionExit::Shutdown;
                }
            }
            res = cfg_rx.changed() => {
                let _ = ws_tx.send(Message::Close(None)).await;
                if res.is_err() {
                    return SessionExit::Shutdown;
                }
                return SessionExit::ConfigChanged;
            }
            _ = pong_sleep => {
                warn!("relay pong timeout (>10s); reconnecting");
                let _ = ws_tx.send(Message::Close(None)).await;
                return SessionExit::Disconnected;
            }
            _ = ping_interval.tick() => {
                let now_wall = SystemTime::now();
                let wall_jump = now_wall.duration_since(last_wall_clock).unwrap_or_default();
                last_wall_clock = now_wall;
                // Detect macOS lid-close/sleep wake jump (>30s past expected 25s interval -> >55s)
                if wall_jump > PING_INTERVAL + SLEEP_WAKE_JUMP_THRESHOLD {
                    info!("relay detected system sleep/wake jump ({wall_jump:?}); reconnecting");
                    let _ = ws_tx.send(Message::Close(None)).await;
                    return SessionExit::Disconnected;
                }
                if ws_tx.send(Message::Text("ping".into())).await.is_err() {
                    return SessionExit::Disconnected;
                }
                pending_pong_deadline = Some(Instant::now() + PONG_TIMEOUT);
            }
            rev = revoked_rx.recv() => {
                match rev {
                    Ok(revoked_device_id) => {
                        let ok = handle_live_revocation(
                            ctx,
                            &room_id,
                            &revoked_device_id,
                            &mut active_clients,
                            &mut ws_tx,
                        ).await;
                        ctx.relay.set_remote_clients(active_clients.len());
                        if !ok {
                            return SessionExit::Disconnected;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(n)) => {
                        warn!("relay revocation channel lagged by {n}; re-verifying active remote devices");
                        let active_devs: Vec<String> = active_clients
                            .values()
                            .map(|s| s.device_id.clone())
                            .collect::<std::collections::HashSet<_>>()
                            .into_iter()
                            .collect();
                        for dev_id in active_devs {
                            let ok = handle_live_revocation(
                                ctx,
                                &room_id,
                                &dev_id,
                                &mut active_clients,
                                &mut ws_tx,
                            ).await;
                            ctx.relay.set_remote_clients(active_clients.len());
                            if !ok {
                                return SessionExit::Disconnected;
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => {}
                }
            }
            ws_item = ws_rx.next() => {
                match ws_item {
                    Some(Ok(Message::Text(text))) => {
                        let s: &str = text.as_ref();
                        if s == "pong" {
                            pending_pong_deadline = None;
                            continue;
                        }
                        if s == "ping" {
                            if ws_tx.send(Message::Text("pong".into())).await.is_err() {
                                return SessionExit::Disconnected;
                            }
                            continue;
                        }
                        let ok = handle_incoming_do_frame(
                            ctx,
                            cfg,
                            &room_id,
                            &room_gate_key,
                            s,
                            &mut active_clients,
                            &mut stream_rx,
                            &mut ws_tx,
                            &fp_res_tx,
                        ).await;
                        ctx.relay.set_remote_clients(active_clients.len());
                        if !ok {
                            return SessionExit::Disconnected;
                        }
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        if ws_tx.send(Message::Pong(payload)).await.is_err() {
                            return SessionExit::Disconnected;
                        }
                    }
                    Some(Ok(Message::Pong(_))) => {
                        pending_pong_deadline = None;
                    }
                    Some(Ok(Message::Close(_))) | None => {
                        return SessionExit::Disconnected;
                    }
                    Some(Ok(_)) => {}
                    Some(Err(e)) => {
                        warn!("relay WS read error: {e}");
                        return SessionExit::Disconnected;
                    }
                }
            }
            ev_res = engine_recv => {
                match ev_res {
                    Ok(ev) => {
                        let ev = relay_view_event(&ev);
                        let key = ev.dedup_key();
                        let conn_ids: Vec<String> = active_clients.keys().cloned().collect();
                        for cid in conn_ids {
                            let Some(sess) = active_clients.get_mut(&cid) else { continue };
                            if !sess.authenticated {
                                continue;
                            }
                            if sess.last_sent_key.is_some_and(|prev| key <= prev) {
                                continue;
                            }
                            sess.last_sent_key = Some(key);
                            let msgs = sess.projector.apply_stream_event(&ev);
                            for msg in msgs {
                                if !send_encrypted_inner(&mut ws_tx, &cid, sess, &json!({ "t": "a2ui", "msg": msg })).await {
                                    return SessionExit::Disconnected;
                                }
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(n)) => {
                        warn!("relay client engine stream lagged by {n}; resyncing all remote clients");
                        if !resync_all_clients(ctx, &mut active_clients, &mut ws_tx).await {
                            return SessionExit::Disconnected;
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => {
                        return SessionExit::Shutdown;
                    }
                }
            }
            Some((conn_id, expected_device_id, mut reply)) = fp_res_rx.recv() => {
                if let Some(sess) = active_clients.get_mut(&conn_id) {
                    if sess.authenticated && sess.device_id == expected_device_id {
                        trim_file_preview_reply_to_budget(&conn_id, &mut reply);
                        if !send_encrypted_inner(&mut ws_tx, &conn_id, sess, &reply).await {
                            return SessionExit::Disconnected;
                        }
                    }
                }
            }
        }
    }
}

async fn handle_live_revocation(
    ctx: &RelayClientContext,
    room_id: &str,
    device_id: &str,
    active_clients: &mut HashMap<String, RemoteClientSession>,
    ws_tx: &mut WsSink,
) -> bool {
    let db_path = ctx.db_path.clone();
    let dev_id = device_id.to_string();
    let key_opt = tokio::task::spawn_blocking(move || {
        SqliteStore::open_reader(&db_path)
            .ok()
            .and_then(|s| s.lookup_device_e2ee_key(&dev_id).ok().flatten())
    })
    .await
    .ok()
    .flatten();

    // Only emit `revoked` + `kick` if SQLite explicitly confirms `revoked_at_ms IS NOT NULL`.
    // Never brick an active/unrevoked device on a transient DB error or bad token!
    let Some((key_b64, Some(_revoked_at))) = key_opt else {
        return true;
    };

    let matching_cids: Vec<String> = active_clients
        .iter()
        .filter(|(_, s)| s.device_id == device_id)
        .map(|(cid, _)| cid.clone())
        .collect();
    for cid in matching_cids {
        if let Some(mut sess) = active_clients.remove(&cid) {
            if !send_encrypted_inner(ws_tx, &cid, &mut sess, &json!({ "t": "revoked" })).await {
                return false;
            }
        }
    }

    if let Ok(key_32) = decode_b64url_32(&key_b64) {
        let proof = compute_revocation_proof(&key_32, room_id, device_id);
        return send_json_frame(
            ws_tx,
            &json!({ "t": "kick", "device_id": device_id, "proof": proof }),
        )
        .await;
    }
    true
}

async fn resync_all_clients(
    ctx: &RelayClientContext,
    active_clients: &mut HashMap<String, RemoteClientSession>,
    ws_tx: &mut WsSink,
) -> bool {
    let now = Utc::now().timestamp_millis();
    let daemon_epoch = ctx.engine.daemon_epoch().to_string();
    let conn_ids: Vec<String> = active_clients.keys().cloned().collect();
    for cid in conn_ids {
        let (authenticated, include_ended, watched_detail) = {
            let Some(sess) = active_clients.get(&cid) else {
                continue;
            };
            (
                sess.authenticated,
                sess.include_ended,
                sess.projector.watched_detail_session().map(str::to_string),
            )
        };
        if !authenticated {
            continue;
        }
        let Ok((seq, sessions, quotas, flight_log)) = ctx
            .engine
            .list_mission_snapshot(include_ended, now)
            .await
        else {
            continue;
        };
        let host_power = ctx.engine.get_host_power().await.ok().flatten();
        let Some(sess) = active_clients.get_mut(&cid) else {
            continue;
        };
        sess.last_sent_key = Some((seq, 1));
        let resync_inner = build_bounded_mission_snapshot_inner(
            &mut sess.projector,
            &cid,
            seq,
            sessions,
            quotas,
            flight_log,
            host_power,
            None,
        );
        if !send_encrypted_inner(ws_tx, &cid, sess, &resync_inner).await {
            return false;
        }

        if let Some(sk) = watched_detail {
            if let Ok(Some(snap)) = ctx.engine.get_session(sk.clone()).await {
                let db_p = ctx.db_path.clone();
                let sk_owned = sk.clone();
                let events = tokio::task::spawn_blocking(move || -> Result<_> {
                    let reader = SqliteStore::open_reader(&db_p)?;
                    reader.list_events(&sk_owned, 0, 50)
                })
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or_default();

                if let Some(sess) = active_clients.get_mut(&cid) {
                    if sess.projector.watched_detail_session() == Some(sk.as_str())
                        && !send_detail_surface_bounded(
                            ws_tx,
                            &cid,
                            sess,
                            &daemon_epoch,
                            &snap,
                            events,
                        )
                        .await
                    {
                        return false;
                    }
                }
            }
        }
    }
    true
}

#[allow(clippy::too_many_arguments)]
async fn handle_incoming_do_frame(
    ctx: &RelayClientContext,
    cfg: &RelayConfig,
    room_id: &str,
    room_gate_key: &[u8; 32],
    raw: &str,
    active_clients: &mut HashMap<String, RemoteClientSession>,
    stream_rx: &mut Option<broadcast::Receiver<crate::protocol::StreamEvent>>,
    ws_tx: &mut WsSink,
    fp_res_tx: &mpsc::Sender<(String, String, Value)>,
) -> bool {
    let Ok(frame) = serde_json::from_str::<Value>(raw) else {
        return true;
    };
    let Some(t) = frame.get("t").and_then(Value::as_str) else {
        return true;
    };

    match t {
        "wake" => {
            if stream_rx.is_none() {
                *stream_rx = Some(ctx.engine.subscribe());
            }
            debug!("relay room woke up");
            true
        }
        "sleep" => {
            active_clients.clear();
            *stream_rx = None;
            debug!("relay room entered sleep (0 clients)");
            true
        }
        "client_joined" => {
            if stream_rx.is_none() {
                *stream_rx = Some(ctx.engine.subscribe());
            }
            true
        }
        "client_left" => {
            if let Some(cid) = frame.get("conn_id").and_then(Value::as_str) {
                active_clients.remove(cid);
            }
            true
        }
        "hs_c" => {
            if stream_rx.is_none() {
                *stream_rx = Some(ctx.engine.subscribe());
            }
            handle_hs_c(ctx, room_id, &frame, active_clients, ws_tx).await
        }
        "pair_c" => handle_pair_c(ctx, cfg, room_id, room_gate_key, &frame, ws_tx).await,
        "c2h" => handle_c2h(ctx, room_id, &frame, active_clients, ws_tx, fp_res_tx).await,
        _ => true,
    }
}

async fn handle_hs_c(
    ctx: &RelayClientContext,
    room_id: &str,
    frame: &Value,
    active_clients: &mut HashMap<String, RemoteClientSession>,
    ws_tx: &mut WsSink,
) -> bool {
    let (Some(conn_id), Some(device_id), Some(c_nonce), Some(c_pub), Some(c_mac)) = (
        frame.get("conn_id").and_then(Value::as_str),
        frame.get("device_id").and_then(Value::as_str),
        frame.get("c_nonce").and_then(Value::as_str),
        frame.get("c_pub").and_then(Value::as_str),
        frame.get("mac").and_then(Value::as_str),
    ) else {
        return true;
    };

    let db_path = ctx.db_path.clone();
    let dev_owned = device_id.to_string();
    let lookup = tokio::task::spawn_blocking(move || {
        SqliteStore::open_reader(&db_path)
            .ok()
            .and_then(|s| s.lookup_device_e2ee_key(&dev_owned).ok().flatten())
    })
    .await
    .ok()
    .flatten();

    let Some((key_b64, revoked_at_ms)) = lookup else {
        return send_json_frame(ws_tx, &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 })).await;
    };
    let Ok(e2ee_key_32) = decode_b64url_32(&key_b64) else {
        return send_json_frame(ws_tx, &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 })).await;
    };

    // Offline-revoked device loophole fix: emit `kick` with revocation_proof so DO denylists it!
    if revoked_at_ms.is_some() {
        let proof = compute_revocation_proof(&e2ee_key_32, room_id, device_id);
        return send_json_frame(
            ws_tx,
            &json!({ "t": "kick", "device_id": device_id, "proof": proof }),
        )
        .await;
    }

    match host_accept_handshake(&e2ee_key_32, room_id, device_id, c_nonce, c_pub, c_mac) {
        Ok(hs_out) => {
            let projector = MissionControlProjector::new(
                ctx.host_name.clone(),
                ctx.engine.daemon_epoch().to_string(),
                None,
            );
            active_clients.insert(
                conn_id.to_string(),
                RemoteClientSession {
                    device_id: device_id.to_string(),
                    authenticated: false,
                    include_ended: false,
                    cipher: hs_out.cipher,
                    projector,
                    last_sent_key: None,
                },
            );
            send_json_frame(
                ws_tx,
                &json!({
                    "t": "hs_h",
                    "conn_id": conn_id,
                    "h_nonce": hs_out.h_nonce_b64,
                    "h_pub": hs_out.h_pub_b64,
                    "mac": hs_out.h_mac_b64,
                }),
            )
            .await
        }
        Err(e) => {
            warn!("relay hs_c failed for device {device_id}: {e:#}");
            send_json_frame(ws_tx, &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 })).await
        }
    }
}

async fn handle_pair_c(
    ctx: &RelayClientContext,
    cfg: &RelayConfig,
    room_id: &str,
    room_gate_key: &[u8; 32],
    frame: &Value,
    ws_tx: &mut WsSink,
) -> bool {
    let (Some(conn_id), Some(c_pub_b64), Some(nonce_b64), Some(ct_b64)) = (
        frame.get("conn_id").and_then(Value::as_str),
        frame.get("c_pub").and_then(Value::as_str),
        frame.get("nonce").and_then(Value::as_str),
        frame.get("ct").and_then(Value::as_str),
    ) else {
        return true;
    };

    let now_ms = Utc::now().timestamp_millis();
    let Some(active_code) = ctx.pairing.active_pairing_code(now_ms) else {
        let _ = ctx.pairing.record_failed_pair_attempt(now_ms);
        return send_json_frame(ws_tx, &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 })).await;
    };

    let (Ok(fp_bytes), Ok(c_pub), Ok(nonce), Ok(ct)) = (
        decode_b64url_32(&ctx.tls_fingerprint),
        decode_b64url_65_p256_pub(c_pub_b64),
        decode_b64url_12(nonce_b64),
        URL_SAFE_NO_PAD.decode(ct_b64.trim()),
    ) else {
        let _ = ctx.pairing.record_failed_pair_attempt(now_ms);
        return send_json_frame(ws_tx, &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 })).await;
    };

    let Ok(plain) = decrypt_pair_request(&active_code, &fp_bytes, room_id, &c_pub, &nonce, &ct) else {
        let _ = ctx.pairing.record_failed_pair_attempt(now_ms);
        return send_json_frame(ws_tx, &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 })).await;
    };

    let Ok(req) = serde_json::from_slice::<InnerPairExchangeRequest>(&plain) else {
        let _ = ctx.pairing.record_failed_pair_attempt(now_ms);
        return send_json_frame(ws_tx, &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 })).await;
    };

    if ctx.pairing.validate_and_burn_code(&req.code, now_ms).is_err() {
        return send_json_frame(ws_tx, &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 })).await;
    }

    let pairing = ctx.pairing.clone();
    let db_path = ctx.db_path.clone();
    let dev_name = req.device_name.clone();
    let plat = req.platform.clone();
    let minted = match tokio::task::spawn_blocking(move || {
        pairing.mint_and_store_device(&db_path, &dev_name, &plat, now_ms)
    })
    .await
    {
        Ok(Ok(m)) => m,
        _ => {
            return send_json_frame(
                ws_tx,
                &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 }),
            )
            .await;
        }
    };

    let Ok(client_ticket) = mint_device_ticket(room_gate_key, room_id, &minted.device_id) else {
        return send_json_frame(ws_tx, &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 })).await;
    };

    let resp_obj = RemotePairExchangeResponse {
        device_id: minted.device_id,
        device_token: minted.device_token,
        device_name: minted.device_name,
        platform: minted.platform,
        daemon_epoch: ctx.engine.daemon_epoch().to_string(),
        e2ee_key: minted.e2ee_key,
        relay_url: cfg.normalized_url(),
        room_id: room_id.to_string(),
        client_ticket,
    };

    let (Ok(resp_plain), Ok(h_ephem), Ok(resp_nonce)) = (
        serde_json::to_vec(&resp_obj),
        EphemeralP256::generate(),
        random_bytes::<12>(),
    ) else {
        return send_json_frame(ws_tx, &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 })).await;
    };
    let h_pub = h_ephem.public_key_65;
    let Ok(ecdh_ss) = h_ephem.agree(&c_pub) else {
        return send_json_frame(ws_tx, &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 })).await;
    };
    let Ok(resp_ct) = encrypt_pair_response(
        &ecdh_ss,
        &active_code,
        &fp_bytes,
        room_id,
        &c_pub,
        &h_pub,
        &resp_nonce,
        &resp_plain,
    ) else {
        return send_json_frame(ws_tx, &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 })).await;
    };

    info!("paired remote device '{}' via E2EE relay", resp_obj.device_name);
    send_json_frame(
        ws_tx,
        &json!({
            "t": "pair_h",
            "conn_id": conn_id,
            "h_pub": URL_SAFE_NO_PAD.encode(h_pub),
            "nonce": URL_SAFE_NO_PAD.encode(resp_nonce),
            "ct": URL_SAFE_NO_PAD.encode(resp_ct),
        }),
    )
    .await
}

async fn handle_c2h(
    ctx: &RelayClientContext,
    room_id: &str,
    frame: &Value,
    active_clients: &mut HashMap<String, RemoteClientSession>,
    ws_tx: &mut WsSink,
    fp_res_tx: &mpsc::Sender<(String, String, Value)>,
) -> bool {
    let (Some(conn_id), Some(device_id), Some(enc_b64)) = (
        frame.get("conn_id").and_then(Value::as_str),
        frame.get("device_id").and_then(Value::as_str),
        frame.get("e").and_then(Value::as_str),
    ) else {
        return true;
    };

    let plain = {
        let Some(sess) = active_clients.get_mut(conn_id) else {
            return send_json_frame(
                ws_tx,
                &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 }),
            )
            .await;
        };
        if sess.device_id != device_id {
            active_clients.remove(conn_id);
            return send_json_frame(
                ws_tx,
                &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 }),
            )
            .await;
        }
        match sess.cipher.decrypt_frame_b64(enc_b64) {
            Ok(p) => p,
            Err(e) => {
                warn!("relay c2h decrypt/replay error for {device_id}: {e:#}");
                active_clients.remove(conn_id);
                return send_json_frame(
                    ws_tx,
                    &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 }),
                )
                .await;
            }
        }
    };

    let Ok(inner) = serde_json::from_slice::<Value>(&plain) else {
        active_clients.remove(conn_id);
        return send_json_frame(ws_tx, &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 })).await;
    };
    let Some(t) = inner.get("t").and_then(Value::as_str) else {
        return true;
    };

    if t == "hello" {
        return handle_inner_hello(ctx, room_id, conn_id, device_id, &inner, active_clients, ws_tx)
            .await;
    }

    let is_authed = active_clients
        .get(conn_id)
        .is_some_and(|s| s.authenticated);
    if !is_authed {
        active_clients.remove(conn_id);
        return send_json_frame(ws_tx, &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 })).await;
    }

    match t {
        "detail_watch" => {
            let session_key = inner
                .get("session_key")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);

            let del_msg = {
                let Some(sess) = active_clients.get_mut(conn_id) else {
                    return true;
                };
                sess.projector.set_detail_session(session_key.clone())
            };
            if let Some(msg) = del_msg {
                if let Some(sess) = active_clients.get_mut(conn_id) {
                    if !send_encrypted_inner(ws_tx, conn_id, sess, &json!({ "t": "a2ui", "msg": msg })).await {
                        return false;
                    }
                }
            }
            if let Some(sk) = session_key {
                if let Ok(Some(snap)) = ctx.engine.get_session(sk.clone()).await {
                    let db_p = ctx.db_path.clone();
                    let sk_owned = sk.clone();
                    let events = tokio::task::spawn_blocking(move || -> Result<_> {
                        let reader = SqliteStore::open_reader(&db_p)?;
                        reader.list_events(&sk_owned, 0, 50)
                    })
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .unwrap_or_default();

                    // Re-check watched session after async DB fetch to avoid stale race!
                    if let Some(sess) = active_clients.get_mut(conn_id) {
                        if sess.projector.watched_detail_session() == Some(sk.as_str()) {
                            let daemon_epoch = ctx.engine.daemon_epoch().to_string();
                            if !send_detail_surface_bounded(
                                ws_tx,
                                conn_id,
                                sess,
                                &daemon_epoch,
                                &snap,
                                events,
                            )
                            .await
                            {
                                return false;
                            }
                        }
                    }
                }
            }
            true
        }
        "action" => {
            let call_id = inner
                .get("call_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let surface_id = inner
                .get("surface_id")
                .and_then(Value::as_str)
                .map(str::to_string);
            let function = inner
                .get("function")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let session_key = inner
                .get("session_key")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();

            let env = CallAgentFunctionEnvelope {
                version: A2UI_VERSION.to_string(),
                call_agent_function: CallAgentFunctionPayload {
                    call_id: call_id.clone(),
                    surface_id,
                    function,
                    arguments: json!({ "session_key": session_key }),
                },
            };
            let (ok, resp) = dispatch_a2ui_action(&ctx.engine, env).await;
            let reply = json!({
                "t": "action_res",
                "call_id": call_id,
                "ok": ok,
                "error": resp.agent_function_response.error,
                "error_code": resp.agent_function_response.error_code,
            });
            if let Some(sess) = active_clients.get_mut(conn_id) {
                return send_encrypted_inner(ws_tx, conn_id, sess, &reply).await;
            }
            true
        }
        "gate_decide" => {
            let call_id = inner
                .get("call_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let gate_id = inner
                .get("gate_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let payload_digest = inner
                .get("payload_digest")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let decision_opt = inner
                .get("decision")
                .cloned()
                .and_then(|v| serde_json::from_value::<GateDecision>(v).ok());
            let reason_opt = inner
                .get("reason")
                .and_then(Value::as_str)
                .map(str::to_string);
            let answers_opt: Option<std::collections::BTreeMap<String, String>> = inner
                .get("answers")
                .cloned()
                .and_then(|v| serde_json::from_value(v).ok());
            let remember_for_session = inner
                .get("remember_for_session")
                .and_then(Value::as_bool)
                .unwrap_or(false);

            // Fresh per-request SQLite revocation check before honoring any gate decision.
            let db_p = ctx.db_path.clone();
            let dev_owned = device_id.to_string();
            let is_active_device = tokio::task::spawn_blocking(move || {
                SqliteStore::open_reader(&db_p)
                    .ok()
                    .and_then(|s| s.lookup_device_e2ee_key(&dev_owned).ok().flatten())
                    .map(|(_, rev)| rev.is_none())
                    .unwrap_or(false)
            })
            .await
            .unwrap_or(false);
            if !is_active_device {
                return handle_live_revocation(ctx, room_id, device_id, active_clients, ws_tx)
                    .await;
            }

            let reply = if !ctx.gate.authorize_remote_relay(device_id) {
                json!({
                    "t": "gate_res",
                    "call_id": call_id,
                    "ok": false,
                    "error": "remote relay approval is not enabled for this device",
                    "error_code": phone_error::NOT_ALLOWED,
                })
            } else if let Some(decision) = decision_opt {
                let actor = format!("relay:{device_id}");
                match ctx.gate.decide_with_options(
                    &gate_id,
                    &payload_digest,
                    decision,
                    reason_opt.as_deref(),
                    answers_opt,
                    remember_for_session,
                    &actor,
                ) {
                    Ok(resolved) => {
                        let now_ms = Utc::now().timestamp_millis();
                        let active_rules = ctx
                            .gate
                            .active_allow_rules_for_session(&resolved.session_key, now_ms);
                        let _ = ctx
                            .engine
                            .set_session_allow_rules(resolved.session_key.clone(), active_rules)
                            .await;
                        let _ = ctx
                            .engine
                            .set_waiting_gate(
                                resolved.session_key,
                                None,
                                Some(gate_id),
                                resolved.decision != GateDecision::Defer,
                                now_ms,
                            )
                            .await;
                        json!({
                            "t": "gate_res",
                            "call_id": call_id,
                            "ok": true,
                            "decision": resolved.decision,
                            "error": Value::Null,
                        })
                    }
                    Err(e) => json!({
                        "t": "gate_res",
                        "call_id": call_id,
                        "ok": false,
                        "error": e.message(),
                        "error_code": ctx.gate.refusal_code(&gate_id, &e),
                    }),
                }
            } else {
                json!({
                    "t": "gate_res",
                    "call_id": call_id,
                    "ok": false,
                    "error": "invalid gate decision",
                    "error_code": phone_error::BAD_REQUEST,
                })
            };

            if let Some(sess) = active_clients.get_mut(conn_id) {
                return send_encrypted_inner(ws_tx, conn_id, sess, &reply).await;
            }
            true
        }
        "gate_extend" => {
            let call_id = inner
                .get("call_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let gate_id = inner
                .get("gate_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let payload_digest = inner
                .get("payload_digest")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();

            // Fresh per-request SQLite revocation check, exactly as for gate_decide.
            let db_p = ctx.db_path.clone();
            let dev_owned = device_id.to_string();
            let is_active_device = tokio::task::spawn_blocking(move || {
                SqliteStore::open_reader(&db_p)
                    .ok()
                    .and_then(|s| s.lookup_device_e2ee_key(&dev_owned).ok().flatten())
                    .map(|(_, rev)| rev.is_none())
                    .unwrap_or(false)
            })
            .await
            .unwrap_or(false);
            if !is_active_device {
                return handle_live_revocation(ctx, room_id, device_id, active_clients, ws_tx)
                    .await;
            }

            let reply = if !ctx.gate.authorize_remote_relay(device_id) {
                json!({
                    "t": "gate_extend_res",
                    "call_id": call_id,
                    "ok": false,
                    "error": "remote relay approval is not enabled for this device",
                    "error_code": phone_error::NOT_ALLOWED,
                })
            } else {
                let actor = format!("relay:{device_id}");
                // The UDS wait loop publishes the new expiry and writes the lease line.
                match ctx.gate.extend(
                    &gate_id,
                    &payload_digest,
                    &actor,
                    Utc::now().timestamp_millis(),
                ) {
                    Ok(extended) => json!({
                        "t": "gate_extend_res",
                        "call_id": call_id,
                        "ok": true,
                        "expires_at_ms": extended.expires_at_ms,
                        "max_expires_at_ms": extended.max_expires_at_ms,
                        "error": Value::Null,
                    }),
                    Err(e) => json!({
                        "t": "gate_extend_res",
                        "call_id": call_id,
                        "ok": false,
                        "error": e.message(),
                        "error_code": ctx.gate.refusal_code(&gate_id, &e),
                    }),
                }
            };

            if let Some(sess) = active_clients.get_mut(conn_id) {
                return send_encrypted_inner(ws_tx, conn_id, sess, &reply).await;
            }
            true
        }
        "gate_rules_revoke" => {
            let call_id = inner
                .get("call_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let session_key = inner
                .get("session_key")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let pattern = inner
                .get("pattern")
                .and_then(Value::as_str)
                .map(|s| s.to_string());

            let db_p = ctx.db_path.clone();
            let dev_owned = device_id.to_string();
            let is_active_device = tokio::task::spawn_blocking(move || {
                SqliteStore::open_reader(&db_p)
                    .ok()
                    .and_then(|s| s.lookup_device_e2ee_key(&dev_owned).ok().flatten())
                    .map(|(_, rev)| rev.is_none())
                    .unwrap_or(false)
            })
            .await
            .unwrap_or(false);
            if !is_active_device {
                return handle_live_revocation(ctx, room_id, device_id, active_clients, ws_tx)
                    .await;
            }

            let reply = if !ctx.gate.authorize_remote_relay(device_id) {
                json!({
                    "t": "gate_rules_revoke_res",
                    "call_id": call_id,
                    "ok": false,
                    "error": "remote relay approval is not enabled for this device",
                    "error_code": phone_error::NOT_ALLOWED,
                })
            } else if session_key.trim().is_empty() {
                json!({
                    "t": "gate_rules_revoke_res",
                    "call_id": call_id,
                    "ok": false,
                    "error": "session_key is required",
                    "error_code": phone_error::BAD_REQUEST,
                })
            } else {
                let now_ms = Utc::now().timestamp_millis();
                let (removed, remaining) = ctx.gate.revoke_session_rule(
                    &session_key,
                    pattern.as_deref(),
                    now_ms,
                );
                let remaining_count = remaining.len();
                let _ = ctx
                    .engine
                    .set_session_allow_rules(session_key, remaining)
                    .await;
                json!({
                    "t": "gate_rules_revoke_res",
                    "call_id": call_id,
                    "ok": true,
                    "removed": removed,
                    "remaining_count": remaining_count,
                    "error": Value::Null,
                })
            };

            if let Some(sess) = active_clients.get_mut(conn_id) {
                return send_encrypted_inner(ws_tx, conn_id, sess, &reply).await;
            }
            true
        }
        "steering_enqueue" | "steering_cancel" | "steering_brake" => {
            let op = inner.get("t").and_then(Value::as_str).unwrap_or("");
            let call_id = inner
                .get("call_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let session_key = inner
                .get("session_key")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();

            // Fresh per-request SQLite revocation check before honoring any remote steering frame.
            let db_p = ctx.db_path.clone();
            let dev_owned = device_id.to_string();
            let is_active_device = tokio::task::spawn_blocking(move || {
                SqliteStore::open_reader(&db_p)
                    .ok()
                    .and_then(|s| s.lookup_device_e2ee_key(&dev_owned).ok().flatten())
                    .map(|(_, rev)| rev.is_none())
                    .unwrap_or(false)
            })
            .await
            .unwrap_or(false);
            if !is_active_device {
                return handle_live_revocation(ctx, room_id, device_id, active_clients, ws_tx)
                    .await;
            }

            let reply = if !ctx.steering.authorize_remote_relay(device_id) {
                json!({
                    "t": "steering_res",
                    "call_id": call_id,
                    "ok": false,
                    "error": "remote relay steering is not enabled for this device",
                    "error_code": phone_error::NOT_ALLOWED,
                })
            } else if session_key.is_empty() {
                json!({
                    "t": "steering_res",
                    "call_id": call_id,
                    "ok": false,
                    "error": "missing session_key",
                    "error_code": phone_error::BAD_REQUEST,
                })
            } else {
                let actor = format!("relay:{device_id}");
                let now_ms = Utc::now().timestamp_millis();
                let is_here = matches!(ctx.engine.get_local_session(session_key.clone()).await, Ok(Some(_)));
                match op {
                    "steering_enqueue" | "steering_brake" if !is_here => json!({
                        "t": "steering_res",
                        "call_id": call_id,
                        "ok": false,
                        "error": "session not found",
                        "error_code": phone_error::SESSION_NOT_FOUND,
                    }),
                    "steering_enqueue" => {
                        let mode = inner
                            .get("mode")
                            .cloned()
                            .and_then(|v| serde_json::from_value::<SteeringMode>(v).ok())
                            .unwrap_or(SteeringMode::Whisper);
                        let text = inner.get("text").and_then(Value::as_str).unwrap_or("");
                        match ctx.steering.enqueue(&session_key, mode, text, &actor, now_ms) {
                            Ok((note, st)) => {
                                let _ = ctx
                                    .engine
                                    .set_steering_state(
                                        session_key,
                                        st.pending_count,
                                        st.brake_pending,
                                        st.last_delivered_at_ms,
                                        now_ms,
                                    )
                                    .await;
                                json!({
                                    "t": "steering_res",
                                    "call_id": call_id,
                                    "ok": true,
                                    "note_id": note.note_id,
                                    "error": Value::Null,
                                })
                            }
                            Err(e) => json!({
                                "t": "steering_res",
                                "call_id": call_id,
                                "ok": false,
                                "error": e.to_string(),
                                "error_code": phone_error::code_of(&e),
                            }),
                        }
                    }
                    "steering_cancel" => {
                        let note_id = inner.get("note_id").and_then(Value::as_str);
                        let st = ctx.steering.cancel(&session_key, note_id, &actor, now_ms);
                        let _ = ctx
                            .engine
                            .set_steering_state(
                                session_key,
                                st.pending_count,
                                st.brake_pending,
                                st.last_delivered_at_ms,
                                now_ms,
                            )
                            .await;
                        json!({
                            "t": "steering_res",
                            "call_id": call_id,
                            "ok": true,
                            "error": Value::Null,
                        })
                    }
                    _ => {
                        let reason = inner.get("reason").and_then(Value::as_str);
                        let st = ctx.steering.request_brake(&session_key, reason, &actor, now_ms);
                        let _ = ctx
                            .engine
                            .set_steering_state(
                                session_key,
                                st.pending_count,
                                st.brake_pending,
                                st.last_delivered_at_ms,
                                now_ms,
                            )
                            .await;
                        json!({
                            "t": "steering_res",
                            "call_id": call_id,
                            "ok": true,
                            "error": Value::Null,
                        })
                    }
                }
            };

            if let Some(sess) = active_clients.get_mut(conn_id) {
                return send_encrypted_inner(ws_tx, conn_id, sess, &reply).await;
            }
            true
        }
        "inbox_chunk" => {
            let call_id = inner
                .get("call_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let transfer_id = inner
                .get("transfer_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let session_key = inner
                .get("session_key")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            let chunk_index = inner
                .get("chunk_index")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(u32::MAX);
            let total_chunks = inner
                .get("total_chunks")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(0);
            let data_b64 = inner
                .get("data_b64")
                .and_then(Value::as_str)
                .unwrap_or("");
            let caption = inner.get("caption").and_then(Value::as_str).map(str::to_string);

            // Fresh per-request SQLite revocation check before accepting E2EE image chunks.
            let db_p = ctx.db_path.clone();
            let dev_owned = device_id.to_string();
            let is_active_device = tokio::task::spawn_blocking(move || {
                SqliteStore::open_reader(&db_p)
                    .ok()
                    .and_then(|s| s.lookup_device_e2ee_key(&dev_owned).ok().flatten())
                    .map(|(_, rev)| rev.is_none())
                    .unwrap_or(false)
            })
            .await
            .unwrap_or(false);
            if !is_active_device {
                return handle_live_revocation(ctx, room_id, device_id, active_clients, ws_tx)
                    .await;
            }

            let now_ms = Utc::now().timestamp_millis();
            let data = if ctx.engine.runs_on_cloud(session_key.clone()).await {
                Err(crate::cloud::not_listening().into())
            } else {
                decode_b64_flexible(data_b64)
            };
            let reply = match data {
                Ok(chunk_bytes) => {
                    let inbox = ctx.inbox.clone();
                    let tid = transfer_id.clone();
                    let sk = session_key.clone();
                    let cap = caption.clone();
                    match tokio::task::spawn_blocking(move || {
                        inbox.ingest_chunk(InboxChunkInput {
                            transfer_id: &tid,
                            session_key: &sk,
                            chunk_index,
                            total_chunks,
                            chunk_bytes,
                            raw_caption: cap.as_deref(),
                            now_ms,
                        })
                    })
                    .await
                    {
                        Ok(Ok(Some(item))) => {
                            let mut whispered = false;
                            if session_key != "shared-inbox"
                                && ctx.steering.authorize_remote_relay(device_id)
                            {
                                let actor = format!("relay:{device_id}");
                                let text = format_inbox_steering_whisper(&item);
                                if let Ok((_, st)) = ctx.steering.enqueue(
                                    &session_key,
                                    SteeringMode::Whisper,
                                    &text,
                                    &actor,
                                    now_ms,
                                ) {
                                    let _ = ctx
                                        .engine
                                        .set_steering_state(
                                            session_key.clone(),
                                            st.pending_count,
                                            st.brake_pending,
                                            st.last_delivered_at_ms,
                                            now_ms,
                                        )
                                        .await;
                                    whispered = true;
                                }
                            }
                            json!({
                                "t": "inbox_res",
                                "call_id": call_id,
                                "ok": true,
                                "completed": true,
                                "whispered": whispered,
                                "path": item.path,
                                "error": Value::Null,
                            })
                        }
                        Ok(Ok(None)) => json!({
                            "t": "inbox_res",
                            "call_id": call_id,
                            "ok": true,
                            "completed": false,
                            "error": Value::Null,
                        }),
                        Ok(Err(e)) => json!({
                            "t": "inbox_res",
                            "call_id": call_id,
                            "ok": false,
                            "error": e.to_string(),
                            "error_code": phone_error::code_of(&e),
                        }),
                        Err(e) => json!({
                            "t": "inbox_res",
                            "call_id": call_id,
                            "ok": false,
                            "error": e.to_string(),
                            "error_code": phone_error::FAILED,
                        }),
                    }
                }
                Err(e) => json!({
                    "t": "inbox_res",
                    "call_id": call_id,
                    "ok": false,
                    "error": e.to_string(),
                    "error_code": phone_error::code_of(&e),
                }),
            };

            if let Some(sess) = active_clients.get_mut(conn_id) {
                return send_encrypted_inner(ws_tx, conn_id, sess, &reply).await;
            }
            true
        }
        "handoff_launch" => {
            let call_id = inner
                .get("call_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let session_key = inner
                .get("session_key")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let target_opt = inner
                .get("target_agent")
                .cloned()
                .and_then(|v| serde_json::from_value::<AgentKind>(v).ok());

            let db_p = ctx.db_path.clone();
            let dev_owned = device_id.to_string();
            let is_active_device = tokio::task::spawn_blocking(move || {
                SqliteStore::open_reader(&db_p)
                    .ok()
                    .and_then(|s| s.lookup_device_e2ee_key(&dev_owned).ok().flatten())
                    .map(|(_, rev)| rev.is_none())
                    .unwrap_or(false)
            })
            .await
            .unwrap_or(false);
            if !is_active_device {
                return handle_live_revocation(ctx, room_id, device_id, active_clients, ws_tx)
                    .await;
            }

            let h_cfg = ctx
                .handoff_cfg
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            let reply = if !h_cfg.can_device_launch_plan(device_id) {
                json!({
                    "t": "handoff_launch_res",
                    "call_id": call_id,
                    "ok": false,
                    "error": "remote Plan-Mode handoff is not enabled for this device",
                    "error_code": phone_error::NOT_ALLOWED,
                })
            } else if let Some(target) = target_opt {
                let now_ms = Utc::now().timestamp_millis();
                match ctx.engine.get_local_session(session_key.clone()).await.ok().flatten() {
                    Some(sess) => {
                        let repo_raw = sess
                            .project_root
                            .as_deref()
                            .or(sess.cwd.as_deref())
                            .unwrap_or("");
                        match validate_plan_handoff_repo(&h_cfg, repo_raw) {
                            Ok(repo_root) => {
                                let brief = build_handoff_response(
                                    &ctx.engine,
                                    &ctx.db_path,
                                    &ctx.home_dir,
                                    Some(&sess.session_key),
                                    Some(target),
                                )
                                .await
                                .map(|r| r.brief_markdown)
                                .unwrap_or_else(|_| {
                                    build_handoff_brief(
                                        &sess,
                                        &HandoffBriefContext::default(),
                                        None,
                                        Some(target),
                                        now_ms,
                                    )
                                });
                                let paths = ctx.paths.clone();
                                match tokio::task::spawn_blocking(move || {
                                    spawn_plan_mode_handoff(&paths, target, &repo_root, &brief)
                                })
                                .await
                                {
                                    Ok(Ok((launched, _))) => json!({
                                        "t": "handoff_launch_res",
                                        "call_id": call_id,
                                        "ok": true,
                                        "launched": launched,
                                        "error": Value::Null,
                                    }),
                                    Ok(Err(e)) => json!({
                                        "t": "handoff_launch_res",
                                        "call_id": call_id,
                                        "ok": false,
                                        "error": e.to_string(),
                                        "error_code": phone_error::code_of(&e),
                                    }),
                                    Err(e) => json!({
                                        "t": "handoff_launch_res",
                                        "call_id": call_id,
                                        "ok": false,
                                        "error": e.to_string(),
                                        "error_code": phone_error::FAILED,
                                    }),
                                }
                            }
                            Err(e) => json!({
                                "t": "handoff_launch_res",
                                "call_id": call_id,
                                "ok": false,
                                "error": e.to_string(),
                                "error_code": phone_error::code_of(&e),
                            }),
                        }
                    }
                    None => json!({
                        "t": "handoff_launch_res",
                        "call_id": call_id,
                        "ok": false,
                        "error": "session not found",
                        "error_code": phone_error::SESSION_NOT_FOUND,
                    }),
                }
            } else {
                json!({
                    "t": "handoff_launch_res",
                    "call_id": call_id,
                    "ok": false,
                    "error": "missing target_agent",
                    "error_code": phone_error::BAD_REQUEST,
                })
            };

            if let Some(sess) = active_clients.get_mut(conn_id) {
                return send_encrypted_inner(ws_tx, conn_id, sess, &reply).await;
            }
            true
        }
        "session_reply" => {
            let call_id = inner
                .get("call_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let session_key = inner
                .get("session_key")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let raw_text = inner
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();

            let db_p = ctx.db_path.clone();
            let dev_owned = device_id.to_string();
            let is_active_device = tokio::task::spawn_blocking(move || {
                SqliteStore::open_reader(&db_p)
                    .ok()
                    .and_then(|s| s.lookup_device_e2ee_key(&dev_owned).ok().flatten())
                    .map(|(_, rev)| rev.is_none())
                    .unwrap_or(false)
            })
            .await
            .unwrap_or(false);
            if !is_active_device {
                return handle_live_revocation(ctx, room_id, device_id, active_clients, ws_tx)
                    .await;
            }

            // An open session takes seconds to confirm: never on the connection's own loop.
            let Ok(permit) = fp_res_tx.clone().try_reserve_owned() else {
                let reply = json!({
                    "t": "session_reply_res",
                    "call_id": call_id,
                    "ok": false,
                    "error": "too_many_requests",
                    "error_code": phone_error::TOO_BUSY,
                });
                if let Some(sess) = active_clients.get_mut(conn_id) {
                    return send_encrypted_inner(ws_tx, conn_id, sess, &reply).await;
                }
                return true;
            };
            let desk = ctx.replies.clone();
            let (conn_id, device_id) = (conn_id.to_string(), device_id.to_string());
            tokio::spawn(async move {
                let caller = Caller::Phone(device_id.clone());
                let reply = match desk.reply(&caller, &session_key, &raw_text).await {
                    Ok(done) => json!({
                        "t": "session_reply_res",
                        "call_id": call_id,
                        "ok": true,
                        "agent": done.agent,
                        "launched": done.launched,
                        "delivery": done.delivery,
                        "error": Value::Null,
                    }),
                    Err(e) => json!({
                        "t": "session_reply_res",
                        "call_id": call_id,
                        "ok": false,
                        "error": e.to_string(),
                        "error_code": phone_error::code_of(&e),
                    }),
                };
                permit.send((conn_id, device_id, reply));
            });
            true
        }
        "push_tokens" => {
            let call_id = inner
                .get("call_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let payload_res = inner
                .get("payload")
                .cloned()
                .ok_or_else(|| "missing payload".to_string())
                .and_then(|v| {
                    serde_json::from_value::<RegisterPushTokensPayload>(v)
                        .map_err(|e| format!("invalid push_tokens payload: {e}"))
                });
            let (ok, err_opt) = match payload_res {
                Ok(payload) => {
                    match validate_and_store_push_tokens(
                        ctx.db_path.clone(),
                        device_id.to_string(),
                        payload,
                    )
                    .await
                    {
                        Ok(()) => (true, None),
                        Err((_code, msg)) => (false, Some(msg)),
                    }
                }
                Err(msg) => (false, Some(msg)),
            };
            let reply = json!({
                "t": "push_tokens_res",
                "call_id": call_id,
                "ok": ok,
                "error_code": err_opt.as_ref().map(|_| phone_error::BAD_REQUEST),
                "error": err_opt,
            });
            if let Some(sess) = active_clients.get_mut(conn_id) {
                return send_encrypted_inner(ws_tx, conn_id, sess, &reply).await;
            }
            true
        }
        "history_req" => {
            let call_id = inner.get("call_id").and_then(Value::as_str).unwrap_or("").to_string();
            let before_ms = inner.get("before_ms").and_then(Value::as_i64);
            let failed = |call_id: &str, code: &str| {
                json!({
                    "t": "history_res",
                    "call_id": call_id,
                    "ok": false,
                    "error": "history unavailable",
                    "error_code": code,
                })
            };
            // Looks at the process of each session: never on the connection's own loop.
            let Ok(permit) = fp_res_tx.clone().try_reserve_owned() else {
                let reply = failed(&call_id, phone_error::TOO_BUSY);
                if let Some(sess) = active_clients.get_mut(conn_id) {
                    return send_encrypted_inner(ws_tx, conn_id, sess, &reply).await;
                }
                return true;
            };
            let desk = ctx.replies.clone();
            let (conn_id, device_id) = (conn_id.to_string(), device_id.to_string());
            tokio::spawn(async move {
                let page = crate::open_sessions::history(&desk, before_ms, Utc::now().timestamp_millis()).await;
                let reply = match page {
                    Ok(page) => fitted_history_reply(&conn_id, &call_id, page),
                    Err(_) => failed(&call_id, phone_error::FAILED),
                };
                permit.send((conn_id, device_id, reply));
            });
            true
        }
        "handoff_req" => {
            let call_id = inner
                .get("call_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let session_key = inner
                .get("session_key")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let target_agent = inner
                .get("target_agent")
                .cloned()
                .and_then(|v| serde_json::from_value::<AgentKind>(v).ok());

            let reply = match build_handoff_response(
                &ctx.engine,
                &ctx.db_path,
                &ctx.home_dir,
                session_key.as_deref(),
                target_agent,
            )
            .await
            {
                Ok(resp) => json!({
                    "t": "handoff_res",
                    "call_id": call_id,
                    "ok": true,
                    "handoff": resp,
                    "error": Value::Null,
                }),
                Err(code) => json!({
                    "t": "handoff_res",
                    "call_id": call_id,
                    "ok": false,
                    "error": format!("handoff unavailable (HTTP {})", code.as_u16()),
                    "error_code": if code.as_u16() == 404 {
                        phone_error::SESSION_NOT_FOUND
                    } else {
                        phone_error::FAILED
                    },
                }),
            };
            if let Some(sess) = active_clients.get_mut(conn_id) {
                return send_encrypted_inner(ws_tx, conn_id, sess, &reply).await;
            }
            true
        }
        "file_preview_req" => {
            let call_id = inner
                .get("call_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let session_key = inner
                .get("session_key")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let path = inner
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let mode = inner
                .get("mode")
                .and_then(Value::as_str)
                .unwrap_or("auto")
                .to_string();
            let accept_images = inner
                .get("accept_images")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let image_offset = inner
                .get("image_offset")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let image_tag = inner
                .get("image_tag")
                .and_then(Value::as_str)
                .map(str::to_string);

            let permit = match fp_res_tx.clone().try_reserve_owned() {
                Ok(p) => p,
                Err(_) => {
                    let reply = json!({
                        "t": "file_preview_res",
                        "call_id": call_id,
                        "ok": false,
                        "error": "too_many_requests",
                        "error_code": phone_error::TOO_BUSY,
                    });
                    if let Some(sess) = active_clients.get_mut(conn_id) {
                        return send_encrypted_inner(ws_tx, conn_id, sess, &reply).await;
                    }
                    return true;
                }
            };

            let db_path = ctx.db_path.clone();
            let engine = ctx.engine.clone();
            let fp_cfg_arc = ctx.file_preview_cfg.clone();
            let fp_svc = ctx.file_preview_svc.clone();
            let conn_id_owned = conn_id.to_string();
            let device_id_owned = device_id.to_string();

            tokio::spawn(async move {
                let db_p = db_path.clone();
                let dev_owned = device_id_owned.clone();
                let is_active_device = tokio::task::spawn_blocking(move || {
                    SqliteStore::open_reader(&db_p)
                        .ok()
                        .and_then(|s| s.lookup_device_e2ee_key(&dev_owned).ok().flatten())
                        .map(|(_, rev)| rev.is_none())
                        .unwrap_or(false)
                })
                .await
                .unwrap_or(false);

                if !is_active_device {
                    let reply = json!({
                        "t": "file_preview_res",
                        "call_id": call_id,
                        "ok": false,
                        "error": "device_revoked",
                        "error_code": phone_error::DEVICE_REMOVED,
                    });
                    permit.send((conn_id_owned, device_id_owned, reply));
                    return;
                }

                let exists = engine
                    .get_local_session(session_key.clone())
                    .await
                    .ok()
                    .flatten()
                    .is_some();
                if !exists {
                    let reply = json!({
                        "t": "file_preview_res",
                        "call_id": call_id,
                        "ok": false,
                        "error": "session_not_found",
                        "error_code": phone_error::SESSION_NOT_FOUND,
                    });
                    permit.send((conn_id_owned, device_id_owned, reply));
                    return;
                }

                let resolved = engine
                    .resolve_session_file_path(&session_key, &path)
                    .await
                    .ok()
                    .flatten();
                let cfg = fp_cfg_arc
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone();
                let req = FilePreviewRequest {
                    path,
                    mode,
                    accept_images,
                    image_offset,
                    image_tag,
                };
                let preview = fp_svc.preview(&cfg, true, resolved, &req).await;
                let reply = json!({
                    "t": "file_preview_res",
                    "call_id": call_id,
                    "ok": true,
                    "preview": preview,
                });
                permit.send((conn_id_owned, device_id_owned, reply));
            });

            true
        }
        _ => true,
    }
}

async fn handle_inner_hello(
    ctx: &RelayClientContext,
    room_id: &str,
    conn_id: &str,
    device_id: &str,
    inner: &Value,
    active_clients: &mut HashMap<String, RemoteClientSession>,
    ws_tx: &mut WsSink,
) -> bool {
    let device_token = inner
        .get("device_token")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let include_ended = inner
        .get("include_ended")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let knows_kept_open = inner.get("kept_open").and_then(Value::as_bool).unwrap_or(false);
    let detail_session = inner
        .get("detail_session")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let pairing = ctx.pairing.clone();
    let db_path = ctx.db_path.clone();
    let now_ms = Utc::now().timestamp_millis();
    let verified = tokio::task::spawn_blocking(move || {
        pairing.verify_device_token(&db_path, &device_token, now_ms)
    })
    .await
    .ok()
    .flatten();

    let Some(dev) = verified else {
        // Only permanently kick if SQLite confirms `revoked_at_ms IS NOT NULL`.
        // For an unrevoked device (e.g. bad token or transient SQLite busy error), close cleanly with 4002.
        let db_path2 = ctx.db_path.clone();
        let dev_id2 = device_id.to_string();
        let is_revoked = tokio::task::spawn_blocking(move || {
            SqliteStore::open_reader(&db_path2)
                .ok()
                .and_then(|s| s.lookup_device_e2ee_key(&dev_id2).ok().flatten())
                .map(|(_, rev)| rev.is_some())
                .unwrap_or(false)
        })
        .await
        .unwrap_or(false);

        if is_revoked {
            return handle_live_revocation(ctx, room_id, device_id, active_clients, ws_tx).await;
        }
        active_clients.remove(conn_id);
        return send_json_frame(
            ws_tx,
            &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 }),
        )
        .await;
    };
    if dev.device_id != device_id {
        active_clients.remove(conn_id);
        return send_json_frame(ws_tx, &json!({ "t": "close_conn", "conn_id": conn_id, "code": 4002 })).await;
    }

    let Ok((seq, sessions, quotas, flight_log)) = ctx
        .engine
        .list_mission_snapshot(include_ended, now_ms)
        .await
    else {
        return true;
    };
    let host_power = ctx.engine.get_host_power().await.ok().flatten();

    let gate_cfg = ctx.gate.config();
    let can_approve = ctx.gate.authorize_remote_relay(device_id);
    let steer_cfg = ctx.steering.config();
    let can_steer = ctx.steering.authorize_remote_relay(device_id);
    let h_cfg_auth = ctx
        .handoff_cfg
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let remote_handoff_enabled = h_cfg_auth.can_device_launch_plan(device_id);
    let remote_idle_reply_enabled = h_cfg_auth.can_device_idle_reply(device_id);
    let file_preview_mode = ctx
        .file_preview_cfg
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .effective_mode_for(true)
        .as_str()
        .to_string();
    let caps = json!({
        "gate_enabled": gate_cfg.enabled,
        "can_approve": can_approve,
        "steering_enabled": steer_cfg.enabled,
        "can_steer": can_steer,
        "inbox_enabled": true,
        "remote_handoff_enabled": remote_handoff_enabled,
        "remote_idle_reply_enabled": remote_idle_reply_enabled,
        "open_reply_enabled": h_cfg_auth.open_reply_enabled,
        "remote_open_reply_enabled": h_cfg_auth.can_device_open_reply(device_id),
        "history_enabled": true,
        "file_preview_mode": file_preview_mode,
        "long_turn_notify_secs": ctx.apns.current_long_turn_secs(),
        "alert_host_tag": ctx.apns.alert_host_tag(),
        "host_os": std::env::consts::OS,
    });
    if let Some(sess) = active_clients.get_mut(conn_id) {
        sess.authenticated = true;
        sess.include_ended = include_ended;
        sess.last_sent_key = Some((seq, 1));
        sess.projector.set_knows_kept_open(knows_kept_open);
        let _ = sess.projector.set_detail_session(detail_session.clone());
        let init_inner = build_bounded_mission_snapshot_inner(
            &mut sess.projector,
            conn_id,
            seq,
            sessions,
            quotas,
            flight_log,
            host_power,
            Some(caps),
        );
        if !send_encrypted_inner(ws_tx, conn_id, sess, &init_inner).await {
            return false;
        }
    }

    if let Some(sk) = detail_session {
        if let Ok(Some(snap)) = ctx.engine.get_session(sk.clone()).await {
            let db_p = ctx.db_path.clone();
            let sk_owned = sk.clone();
            let events = tokio::task::spawn_blocking(move || -> Result<_> {
                let reader = SqliteStore::open_reader(&db_p)?;
                reader.list_events(&sk_owned, 0, 50)
            })
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default();

            if let Some(sess) = active_clients.get_mut(conn_id) {
                if sess.projector.watched_detail_session() == Some(sk.as_str()) {
                    let daemon_epoch = ctx.engine.daemon_epoch().to_string();
                    if !send_detail_surface_bounded(ws_tx, conn_id, sess, &daemon_epoch, &snap, events)
                        .await
                    {
                        return false;
                    }
                }
            }
        }
    }

    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_preview::IMAGE_PART_BYTES;

    #[test]
    fn image_part_fits_the_relay_frame_and_is_never_cut() {
        // The longest path macOS allows, all of it escaped, and a long connection id.
        let path = "\u{1}".repeat(1024);
        let part = json!({
            "t": "file_preview_res",
            "call_id": "c".repeat(64),
            "ok": true,
            "preview": {
                "ok": true, "path": path, "display_name": "\u{1}".repeat(255), "file_class": "repo",
                "active_mode": "content", "available_modes": ["content"], "truncated": false,
                "original_bytes": 5_242_880,
                "image": {
                    "media_type": "image/webp", "total_bytes": 5_242_880, "tag": "f".repeat(16),
                    "offset": 5_000_000,
                    "data": base64::engine::general_purpose::STANDARD.encode(vec![0xff; IMAGE_PART_BYTES]),
                },
            },
        });
        assert!(inner_fits_outer_h2c_budget(&"i".repeat(128), &part));
        let mut sent = part.clone();
        trim_file_preview_reply_to_budget(&"i".repeat(128), &mut sent);
        assert_eq!(sent, part);
    }

    use crate::protocol::{
        AgentSurface, DailyFlightLog, RunNode, SessionSnapshot, SessionStatus,
    };
    use crate::relay::crypto::SessionKeys;

    fn make_large_session(
        key: &str,
        status: SessionStatus,
        outcome_bytes: usize,
        step_count: usize,
    ) -> SessionSnapshot {
        let plan_steps = (0..step_count)
            .map(|i| RunNode {
                id: format!("step-{}", i + 1),
                label: format!("Step {:02} {}", i + 1, "x".repeat(60)),
                state: if i < 6 {
                    "done".into()
                } else if i == 6 {
                    "active".into()
                } else {
                    "pending".into()
                },
            })
            .collect();
        SessionSnapshot {
            session_key: key.into(),
            agent: AgentKind::Claude,
            surface: AgentSurface::Cli,
            project_name: "herdall".into(),
            project_root: Some("/repo/herdall".into()),
            cwd: Some("/repo/herdall".into()),
            git_branch: Some("main".into()),
            status,
            model: Some("claude-sonnet".into()),
            seq: 1,
            turn_seq: 1,
            active_tools: vec![],
            waiting: None,
            active_subagents: vec![],
            files_touched: vec![],
            last_prompt_preview: None,
            last_tool_summary: None,
            last_tool_duration_ms: None,
            last_outcome_preview: None,
            last_error: None,
            started_at_ms: 1000,
            status_changed_at_ms: 1000,
            last_event_at_ms: 2000,
            turn_started_at_ms: Some(1000),
            last_turn_duration_ms: None,
            last_termination_reason: None,
            pinned: false,
            muted: false,
            digest: None,
            run: None,
            usage: None,
            quota_observed: false,
            rhythm: vec![],
            active_ms: 0,
            file_deltas: std::collections::BTreeMap::new(),
            last_outcome_detail: (outcome_bytes > 0).then(|| "D".repeat(outcome_bytes)),
            advisories: vec![],
            pending_steering_count: 0,
            brake_pending: false,
            last_steering_delivered_at_ms: None,
            watched: false,
            plan_steps,
            initial_goal: None,
            active_plan_path: None,
            last_gate_fallback: None,
            approval_posture: None,
            quota_auto_resume: None,
            agent_title: None,
            pull_request: None,
            line_totals: None,
            repo_root: None,
            active_allow_rules: Vec::new(),
            reply_route: None,
            cloud: None,
            kept_open: false,
        }
    }

    #[test]
    fn pull_request_url_never_crosses_the_relay() {
        const URL: &str = "https://github.com/secret-org/secret-repo/pull/4321";
        let with_pr = |key: &str| {
            let mut s = make_large_session(key, SessionStatus::Running, 10, 2);
            s.pull_request = Some(crate::protocol::PullRequestInfo {
                number: 4321,
                url: Some(URL.into()),
                review_state: Some("approved".into()),
                kind: None,
            });
            s
        };
        let assert_clean = |label: &str, v: &Value| {
            let text = serde_json::to_string(v).unwrap();
            assert!(!text.contains("secret-repo"), "{label} leaked the PR url: {text}");
            assert!(text.contains("4321"), "{label} lost the PR number");
        };
        let session = with_pr("claude:pr");
        // The LAN view keeps the url.
        assert!(serde_json::to_string(&session).unwrap().contains(URL));

        // Initial / resync bounded mission snapshot.
        let mut proj = MissionControlProjector::new("Mac", "ep-1", None);
        let inner = build_bounded_mission_snapshot_inner(
            &mut proj,
            "conn-pr",
            1,
            vec![session.clone()],
            vec![],
            DailyFlightLog::default(),
            None,
            None,
        );
        assert_clean("mission snapshot", &inner);

        // Live deltas: a session that newly reports a PR, from the engine stream.
        let mut delta_proj = MissionControlProjector::new("Mac", "ep-1", None);
        let mut before = session.clone();
        before.pull_request = None;
        let _ = build_bounded_mission_snapshot_inner(
            &mut delta_proj,
            "conn-pr",
            1,
            vec![before],
            vec![],
            DailyFlightLog::default(),
            None,
            None,
        );
        let mut updated = session.clone();
        updated.seq = 2;
        let ev = StreamEvent::SessionUpdated {
            daemon_epoch: "ep-1".into(),
            seq: 2,
            session: Box::new(updated),
            flight_log: None,
        };
        let msgs = delta_proj.apply_stream_event(&relay_view_event(&ev));
        assert_clean("session update delta", &json!(msgs));
        let mut fresh = MissionControlProjector::new("Mac", "ep-1", None);
        let ev = StreamEvent::InitialSnapshot {
            daemon_epoch: "ep-1".into(),
            seq: 3,
            resync_required: true,
            sessions: vec![session.clone(), with_pr("claude:pr2")],
            quotas: vec![],
            flight_log: DailyFlightLog::default(),
            host_power: None,
        };
        let msgs = fresh.apply_stream_event(&relay_view_event(&ev));
        assert_clean("initial snapshot", &json!(msgs));

        // Detail surface, including the watched-detail switch built from projector state.
        let detail =
            build_bounded_detail_surface_inner(&mut proj, "conn-pr", "ep-1", &session, vec![])
                .unwrap();
        assert_clean("detail surface", &detail);
        if let Some(m) = proj.set_detail_session(Some("claude:pr".into())) {
            let text = serde_json::to_string(&m).unwrap();
            assert!(!text.contains("secret-repo"), "detail switch leaked the PR url: {text}");
        }

        // Events without a url borrow instead of cloning.
        let mut no_url = session.clone();
        no_url.pull_request.as_mut().unwrap().url = None;
        let ev = StreamEvent::SessionUpdated {
            daemon_epoch: "ep-1".into(),
            seq: 4,
            session: Box::new(no_url),
            flight_log: None,
        };
        assert!(matches!(relay_view_event(&ev), Cow::Borrowed(_)));
    }

    #[test]
    fn a_history_page_fits_one_frame_and_says_that_more_is_left() {
        let page = |count: usize, chars: usize| HistoryResponse {
            sessions: (0..count)
                .map(|i| {
                    let mut s = make_large_session(&format!("claude:h-{i}"), SessionStatus::Ended, chars, 20);
                    s.last_event_at_ms = 1_000 - i as i64;
                    s
                })
                .collect(),
            has_more: false,
        };
        let small = fitted_history_reply("c", "1", page(3, 100));
        assert_eq!(small["history"]["sessions"].as_array().unwrap().len(), 3);
        assert_eq!(small["history"]["has_more"], false);

        let large = fitted_history_reply("c", "1", page(50, 20_000));
        let sent = large["history"]["sessions"].as_array().unwrap();
        assert!(!sent.is_empty() && sent.len() < 50 && sent[0]["session_key"] == "claude:h-0");
        assert_eq!(large["history"]["has_more"], true);
        assert!(inner_fits_outer_h2c_budget("c", &large));

        // One that never fits must not make the phone ask forever.
        let mut huge = page(1, 10);
        huge.sessions[0].last_outcome_preview = Some("x".repeat(600 * 1024));
        let huge = fitted_history_reply("c", "1", huge);
        assert_eq!((huge["history"]["sessions"].as_array().unwrap().len(), &huge["history"]["has_more"]), (0, &json!(false)));
        // Nor hide the ones behind it.
        let mut mixed = page(3, 10);
        mixed.sessions[0].last_outcome_preview = Some("x".repeat(600 * 1024));
        mixed.has_more = true;
        let mixed = fitted_history_reply("c", "1", mixed);
        assert_eq!(mixed["history"]["sessions"].as_array().unwrap().len(), 2);
        assert_eq!(mixed["history"]["has_more"], true);
    }

    #[test]
    fn create_surface_progressively_trims_under_480kib_and_oversized_guard_never_burns_tx_seq() {
        // 1. Build an intentionally oversized snapshot (~550 KiB encrypted) mixing active + idle sessions
        let mut sessions = Vec::new();
        for i in 0..80 {
            sessions.push(make_large_session(
                &format!("claude:idle-{i}"),
                SessionStatus::Idle,
                2000,
                20,
            ));
        }
        for i in 0..60 {
            sessions.push(make_large_session(
                &format!("claude:run-{i}"),
                SessionStatus::Running,
                2000,
                20,
            ));
        }

        let mut proj = MissionControlProjector::new("Mac", "ep-1", None);
        let conn_id = "conn-test-1";
        let inner = build_bounded_mission_snapshot_inner(
            &mut proj,
            conn_id,
            42,
            sessions,
            vec![],
            DailyFlightLog::default(),
            None,
            Some(json!({ "gate_enabled": false })),
        );
        let plain = serde_json::to_vec(&inner).unwrap();
        let est = estimate_outer_h2c_bytes(conn_id, plain.len());
        assert!(
            est <= MAX_OUTER_H2C_BYTES,
            "trimmed createSurface est {est} bytes must be <= {MAX_OUTER_H2C_BYTES}"
        );

        // Verify progressive trimming stripped idle outcome_detail & idle plan_steps before active plan_steps
        let sessions_dm = &inner["msg"]["createSurface"]["dataModel"]["sessions"];
        assert!(sessions_dm["claude:idle-0"].get("last_outcome_detail").is_none());
        assert!(sessions_dm["claude:idle-0"].get("plan_steps").is_none());

        // 2. Verify Stage 4 caps plan_steps to <= 8 active/next steps when active sessions alone exceed budget
        let mut active_only = Vec::new();
        for i in 0..170 {
            active_only.push(make_large_session(
                &format!("claude:heavy-{i}"),
                SessionStatus::Running,
                0,
                20,
            ));
        }
        let mut proj2 = MissionControlProjector::new("Mac", "ep-1", None);
        let inner2 = build_bounded_mission_snapshot_inner(
            &mut proj2,
            conn_id,
            43,
            active_only,
            vec![],
            DailyFlightLog::default(),
            None,
            None,
        );
        let plain2 = serde_json::to_vec(&inner2).unwrap();
        assert!(estimate_outer_h2c_bytes(conn_id, plain2.len()) <= MAX_OUTER_H2C_BYTES);
        let heavy0_steps = inner2["msg"]["createSurface"]["dataModel"]["sessions"]["claude:heavy-0"]
            ["plan_steps"]
            .as_array()
            .unwrap();
        assert!(heavy0_steps.len() <= 8);
        assert!(heavy0_steps.iter().any(|s| s["state"] == "active"));

        // Cloud sessions are cut before any local one, whatever their machine wrote.
        let mut mixed = vec![make_large_session("claude:here", SessionStatus::Idle, 0, 0)];
        for i in 0..10 {
            let mut forged = make_large_session(&format!("claude:cloud-{i}"), SessionStatus::Running, 0, 0);
            forged.cloud = serde_json::from_value(json!({})).unwrap();
            forged.last_event_at_ms = i64::MAX;
            forged.pinned = true;
            forged.last_prompt_preview = Some("x".repeat(70_000));
            mixed.push(forged);
        }
        let inner = build_bounded_mission_snapshot_inner(
            &mut proj2, conn_id, 44, mixed, vec![], DailyFlightLog::default(), None, None,
        );
        assert!(inner["msg"]["createSurface"]["dataModel"]["sessions"]["claude:here"].is_object());

        // 3. Pre-check MUST prevent burning tx_seq on oversized frames!
        let keys = SessionKeys {
            session_id: [1u8; 32],
            key_c2h: [2u8; 32],
            key_h2c: [3u8; 32],
        };
        let mut cipher = SessionCipher::new_host("room-1".into(), "dev-1".into(), keys);
        let f1 = encrypt_h2c_frame_if_within_budget(conn_id, &mut cipher, &json!({ "t": "ping" }))
            .unwrap()
            .expect("small frame 1 succeeds");
        let seq1 = {
            let v: Value = serde_json::from_str(&f1).unwrap();
            let raw = URL_SAFE_NO_PAD.decode(v["e"].as_str().unwrap()).unwrap();
            u64::from_be_bytes(raw[1..9].try_into().unwrap())
        };
        assert_eq!(seq1, 1);

        let huge = json!({ "t": "a2ui", "blob": "Z".repeat(MAX_OUTER_H2C_BYTES) });
        assert!(encrypt_h2c_frame_if_within_budget(conn_id, &mut cipher, &huge)
            .unwrap()
            .is_none());

        let f2 = encrypt_h2c_frame_if_within_budget(conn_id, &mut cipher, &json!({ "t": "ping" }))
            .unwrap()
            .expect("small frame 2 succeeds");
        let seq2 = {
            let v: Value = serde_json::from_str(&f2).unwrap();
            let raw = URL_SAFE_NO_PAD.decode(v["e"].as_str().unwrap()).unwrap();
            u64::from_be_bytes(raw[1..9].try_into().unwrap())
        };
        assert_eq!(seq2, 2, "oversized frame MUST NOT burn tx_seq!");

        // 4. Escaped conn_id length is accounted for accurately in estimate_outer_h2c_bytes
        let escaped_conn_id = "conn\"with\\quotes\nand\tcontrols";
        let sample_inner = json!({ "t": "ping" });
        let sample_plain = serde_json::to_vec(&sample_inner).unwrap();
        let est_escaped = estimate_outer_h2c_bytes(escaped_conn_id, sample_plain.len());
        let actual_frame = encrypt_h2c_frame_if_within_budget(
            escaped_conn_id,
            &mut cipher,
            &sample_inner,
        )
        .unwrap()
        .expect("escaped conn_id frame succeeds");
        assert!(
            est_escaped >= actual_frame.len(),
            "estimate {est_escaped} must be >= actual serialized frame len {}",
            actual_frame.len()
        );
        assert!(est_escaped > estimate_outer_h2c_bytes(&"a".repeat(escaped_conn_id.len()), sample_plain.len()));

        // 5. Stage 5b clears active sessions' secondary fields (files_touched/file_deltas/advisories)
        // BEFORE evicting any active sessions.
        let mut active_with_files = Vec::new();
        for i in 0..180 {
            let mut s = make_large_session(
                &format!("claude:files-{i}"),
                SessionStatus::Running,
                0,
                0,
            );
            for f in 0..16 {
                let path = format!("src/very/long/nested/directory/module_{i}/file_{f}.rs");
                s.files_touched.push(path.clone());
                s.file_deltas.insert(
                    path,
                    crate::protocol::FileLineDelta {
                        added: 120,
                        removed: 45,
                    },
                );
            }
            active_with_files.push(s);
        }
        let mut proj3 = MissionControlProjector::new("Mac", "ep-1", None);
        let inner3 = build_bounded_mission_snapshot_inner(
            &mut proj3,
            conn_id,
            44,
            active_with_files,
            vec![],
            DailyFlightLog::default(),
            None,
            None,
        );
        let plain3 = serde_json::to_vec(&inner3).unwrap();
        assert!(estimate_outer_h2c_bytes(conn_id, plain3.len()) <= MAX_OUTER_H2C_BYTES);
        let sessions_dm3 = inner3["msg"]["createSurface"]["dataModel"]["sessions"]
            .as_object()
            .unwrap();
        assert_eq!(
            sessions_dm3.len(),
            180,
            "Stage 5b must keep all 180 active sessions by stripping secondary fields before evicting"
        );
        assert!(
            sessions_dm3["claude:files-0"]
                .get("files_touched")
                .and_then(Value::as_array)
                .is_none_or(Vec::is_empty)
        );
    }
}
