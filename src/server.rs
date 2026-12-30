use crate::a2ui::projector::{
    build_mission_control_create_surface_full, build_session_detail_create_surface,
    MissionControlProjector,
};
use crate::a2ui::{
    A2uiMessage, AgentFunctionResponseEnvelope, CallAgentFunctionEnvelope,
    MISSION_CONTROL_SURFACE_ID, SESSION_DETAIL_SURFACE_PREFIX,
};
use crate::apns::{
    validate_and_store_push_tokens, ApnsDispatcher, ApnsStatusSnapshot, ApnsTestResponse,
    RegisterPushTokensPayload,
};
use crate::bridge::actions::dispatch_a2ui_action;
use crate::bridge::mdns::BonjourAdvertiser;
use crate::bridge::pairing::{
    build_pairing_uri_with_relay, PairValidationError, PairingManager, PairingStatusSnapshot,
};
use crate::bridge::tls::{load_or_create_tls_identity, short_fingerprint_hex};
use crate::bridge::{
    detect_display_name, detect_host_endpoints, is_allowed_remote_host, load_bridge_config,
    save_bridge_config, BridgeConfig, DEFAULT_BRIDGE_BIND, DEFAULT_BRIDGE_PORT,
};
use crate::emit::{send_ping, MAX_STDIN_BYTES};
use crate::cloud::publish::Publisher;
use crate::cloud::view::CloudWatcher;
use crate::cloud::wishes::tell_machines;
use crate::cloud::{load_config, CloudConfig, CloudHandle, MachineLink};
use crate::engine::{SessionEngine, StreamInit};
use crate::file_preview::{
    load_file_preview_config, save_file_preview_config, FilePreviewConfig, FilePreviewRequest,
    FilePreviewResponse, FilePreviewService,
};
use crate::gate::{
    GateBroker, GateConfig, GateConfigPatch, GateDecision, GateEndReason, GateLeaseLine,
    GateOutcome, GateResolveError, GateWireReply,
};
use crate::steering::{
    format_steering_hook_stdout, SteeringAction, SteeringBroker, SteeringConfig,
    SteeringConfigPatch, SteeringMode,
};
use crate::handoff::{
    build_handoff_brief, collect_handoff_git_state, load_handoff_config, rank_handoff_candidates,
    read_brief_context, save_handoff_config, select_auto_handoff_session, spawn_plan_mode_handoff,
    validate_plan_handoff_repo, HandoffConfig, HandoffConfigPatch, HandoffResponse,
};
use crate::inbox::{decode_b64_flexible, format_inbox_steering_whisper, InboxItem, InboxManager};
use crate::hooks::{
    detect_agent_statuses, install_hooks, resolve_binary_path, sync_agent_hooks, AgentSetupStatus,
    HookActionOptions, HookActionReport,
};
use crate::open_reply::dispatch::{Caller, ReplyDesk};
use crate::open_reply::OpenReplies;
use crate::open_sessions::HistoryResponse;
use crate::paths::{DaemonLock, HerdallPaths, RuntimeMeta};
use crate::phone_error;
use crate::protocol::{
    AgentKind, EventsResponse, GlobalEventsResponse, HealthResponse, IngestDiagnostics,
    PairedDeviceInfo, RawHookEnvelope, RunEventRequest, SessionResponse, SessionSnapshot,
    SessionsResponse, StreamEvent, UdsRequest,
};
use crate::relay::client::{run_relay_client, RelayClientContext};
use crate::relay::crypto::{mint_device_ticket, mint_pairing_ticket};
use crate::relay::{
    load_or_init_relay_config, RelayConfig, RelayConfigPatch, RelayHandle, RelayStatusResponse,
};
use crate::service::service_status;
use crate::store::{SqliteStore, EVENT_TTL_MS};
use anyhow::{Context, Result};
use axum::extract::{DefaultBodyLimit, Path as AxumPath, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::Utc;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::service::TowerToHyperService;
use serde::{Deserialize, Serialize};
use std::convert::Infallible;
use std::net::SocketAddr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, UnixListener, UnixStream};
use tokio::sync::{oneshot, watch, Semaphore};
use tokio_rustls::TlsAcceptor;
use tokio_stream::wrappers::errors::BroadcastStreamRecvError;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;
use tracing::{debug, info, warn};

const SESSION_TTL_MS: i64 = 30 * 86_400_000;
const MAX_UDS_CONNECTIONS: usize = 64;
const MAX_TLS_CONNECTIONS: usize = 64;
const TLS_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
const UDS_READ_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_UDS_LINE_BYTES: usize = MAX_STDIN_BYTES + 64 * 1024;
const MAX_POST_BODY_BYTES: usize = 16 * 1024;
/// `MAX_REPLY_CHARS` letters of any script, written as JSON escapes.
const MAX_REPLY_BODY_BYTES: usize = 128 * 1024;
const MAX_INBOX_POST_BODY_BYTES: usize = 3 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ListenerMode {
    Loopback,
    RemoteTls,
}

#[derive(Clone)]
pub struct AppState {
    pub engine: SessionEngine,
    pub paths: HerdallPaths,
    pub home_dir: PathBuf,
    pub db_path: PathBuf,
    pub auth_token: String,
    pub started_at: Instant,
    pub sse_clients: Arc<AtomicUsize>,
    pub shutdown_rx: watch::Receiver<bool>,
    pub pairing: PairingManager,
    pub host_name: String,
    pub local_hostname: String,
    pub tls_port: Option<u16>,
    pub tls_fingerprint: Option<String>,
    pub apns: Arc<ApnsDispatcher>,
    pub relay: RelayHandle,
    pub cloud: CloudHandle,
    pub gate: Arc<GateBroker>,
    pub steering: Arc<SteeringBroker>,
    pub replies: ReplyDesk,
    pub inbox: Arc<InboxManager>,
    pub handoff_cfg: Arc<std::sync::Mutex<HandoffConfig>>,
    pub file_preview_cfg: Arc<std::sync::Mutex<FilePreviewConfig>>,
    pub file_preview_svc: Arc<FilePreviewService>,
    pub mode: ListenerMode,
}

#[derive(Deserialize)]
struct SessionsQuery {
    #[serde(default)]
    include_ended: bool,
}

#[derive(Deserialize)]
struct EventsQuery {
    #[serde(default = "default_events_limit")]
    limit: usize,
    #[serde(default)]
    after_id: i64,
}

#[derive(Deserialize)]
struct GlobalEventsQuery {
    #[serde(default)]
    since_seq: u64,
    #[serde(default = "default_global_events_limit")]
    limit: usize,
}

#[derive(Deserialize)]
struct StreamQuery {
    #[serde(default)]
    include_ended: bool,
    #[serde(default)]
    since_seq: Option<u64>,
}

#[derive(Deserialize)]
struct A2uiStreamQuery {
    #[serde(default)]
    include_ended: bool,
    #[serde(default)]
    since_seq: Option<u64>,
    #[serde(default)]
    detail_session: Option<String>,
    /// The app knows `SessionSnapshot.kept_open`.
    #[serde(default)]
    kept_open: bool,
}

#[derive(Deserialize)]
struct PairExchangeRequest {
    code: String,
    #[serde(default)]
    device_name: String,
    #[serde(default)]
    platform: String,
}

#[derive(Serialize, Deserialize)]
pub struct PairStartResponse {
    pub code: String,
    pub expires_at_ms: i64,
    pub tls_port: u16,
    pub fingerprint_b64url: String,
    pub hosts: Vec<String>,
    pub hostname: String,
    pub pairing_uri: String,
}

#[derive(Serialize, Deserialize)]
pub struct PairExchangeResponse {
    pub device_id: String,
    pub device_token: String,
    pub device_name: String,
    pub platform: String,
    pub daemon_epoch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub e2ee_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relay_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_ticket: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct DevicesListResponse {
    pub devices: Vec<PairedDeviceInfo>,
}

#[derive(Serialize, Deserialize)]
pub struct RevokeDeviceResponse {
    pub ok: bool,
    pub revoked: bool,
}

#[derive(Serialize, Deserialize)]
pub struct RunEventResponse {
    pub ok: bool,
    pub session: SessionSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeStatusSnapshot {
    pub enabled: bool,
    pub listening: bool,
    pub bind_addr: String,
    pub tls_port: u16,
    pub advertise_mdns: bool,
    pub fingerprint_b64url: Option<String>,
    pub hostname: String,
    pub lan_ips: Vec<String>,
    pub tailscale_ips: Vec<String>,
    pub has_tailscale: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupStatusResponse {
    pub version: String,
    pub daemon_epoch: String,
    pub uptime_sec: u64,
    pub binary_installed: bool,
    pub binary_path: String,
    pub uds_ok: bool,
    pub service_installed: bool,
    pub service_running: bool,
    pub agents: Vec<AgentSetupStatus>,
    pub bridge: BridgeStatusSnapshot,
    pub active_devices_count: usize,
    pub active_sessions_count: usize,
    pub ingest_diagnostics: IngestDiagnostics,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminHooksSyncRequest {
    pub agents: Vec<AgentKind>,
    #[serde(default = "default_true")]
    pub install_bin: bool,
    #[serde(default)]
    pub allow_debug: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminHooksSyncResponse {
    pub ok: bool,
    pub binary_path: String,
    pub reports: Vec<HookActionReport>,
    pub agents: Vec<AgentSetupStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminBridgeConfigRequest {
    pub enabled: bool,
    #[serde(default)]
    pub tls_port: Option<u16>,
    #[serde(default)]
    pub advertise_mdns: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminBridgeConfigResponse {
    pub ok: bool,
    pub restart_required: bool,
    pub bridge: BridgeStatusSnapshot,
}

fn default_events_limit() -> usize {
    50
}

fn default_global_events_limit() -> usize {
    200
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn is_allowed_loopback_host(host: &str) -> bool {
    let h = host.trim().to_ascii_lowercase();
    let bare = match h.split_once(':') {
        Some((name, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => name,
        None => h.as_str(),
        _ => return false,
    };
    matches!(bare, "127.0.0.1" | "localhost")
}

fn verify_host_and_origin(state: &AppState, headers: &HeaderMap) -> Result<(), StatusCode> {
    let mut hosts = headers.get_all(header::HOST).iter();
    let Some(first_host) = hosts.next() else {
        return Err(StatusCode::FORBIDDEN);
    };
    if hosts.next().is_some() {
        return Err(StatusCode::FORBIDDEN);
    }
    let Ok(host_val) = first_host.to_str() else {
        return Err(StatusCode::FORBIDDEN);
    };
    let host_ok = match state.mode {
        ListenerMode::Loopback => is_allowed_loopback_host(host_val),
        ListenerMode::RemoteTls => is_allowed_remote_host(host_val, &state.local_hostname),
    };
    if !host_ok {
        return Err(StatusCode::FORBIDDEN);
    }
    if headers.contains_key(header::ORIGIN) {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(())
}

/// Enforces exact-one Host allowlist (DNS rebinding guard), rejects any browser `Origin` header,
/// and validates `Authorization: Bearer <token>` (master token on loopback; per-device revocable
/// SHA-256 token on remote TLS). Returns `Some(device_id)` on remote TLS, `None` on loopback.
async fn verify_request_async(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<Option<String>, StatusCode> {
    verify_host_and_origin(state, headers)?;
    let Some(auth_val) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    else {
        return Err(StatusCode::UNAUTHORIZED);
    };
    let Some(provided) = auth_val.strip_prefix("Bearer ") else {
        return Err(StatusCode::UNAUTHORIZED);
    };
    let token = provided.trim();
    match state.mode {
        ListenerMode::Loopback => {
            if !constant_time_eq(token.as_bytes(), state.auth_token.as_bytes()) {
                return Err(StatusCode::UNAUTHORIZED);
            }
            Ok(None)
        }
        ListenerMode::RemoteTls => {
            let pairing = state.pairing.clone();
            let db_path = state.db_path.clone();
            let owned = token.to_string();
            let now_ms = Utc::now().timestamp_millis();
            let found = tokio::task::spawn_blocking(move || {
                pairing.verify_device_token(&db_path, &owned, now_ms)
            })
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            match found {
                Some(dev) => Ok(Some(dev.device_id)),
                None => Err(StatusCode::UNAUTHORIZED),
            }
        }
    }
}

/// Sends an SSE event while immediately aborting if `shutdown_watch` fires (prevents slow/stalled
/// clients that fill the 128-slot `mpsc` buffer from deadlocking graceful shutdown).
async fn send_sse_or_shutdown(
    tx: &tokio::sync::mpsc::Sender<Result<Event, Infallible>>,
    ev: Event,
    shutdown_watch: &mut watch::Receiver<bool>,
) -> bool {
    if *shutdown_watch.borrow() {
        return false;
    }
    tokio::select! {
        biased;
        _ = shutdown_watch.changed() => false,
        res = tx.send(Ok(ev)) => res.is_ok(),
    }
}

struct SseClientGuard {
    counter: Arc<AtomicUsize>,
}

impl SseClientGuard {
    fn new(counter: Arc<AtomicUsize>) -> Self {
        counter.fetch_add(1, Ordering::Relaxed);
        Self { counter }
    }
}

impl Drop for SseClientGuard {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::Relaxed);
    }
}

fn to_sse_event(ev: &StreamEvent) -> Option<Event> {
    let data = serde_json::to_string(ev).ok()?;
    let mut sse = Event::default().event(ev.event_name()).data(data);
    // Emit `id:` only on terminal frames of a `seq` so a disconnect between `event_appended(N)`
    // and `session_updated(N)` reconnects with `Last-Event-ID: N-1` and never misses `session_updated(N)`.
    if ev.is_terminal_for_seq() {
        sse = sse.id(ev.seq().to_string());
    }
    Some(sse)
}

fn to_a2ui_sse_event(msg: &A2uiMessage, seq_id: Option<u64>) -> Option<Event> {
    let data = serde_json::to_string(msg).ok()?;
    let mut sse = Event::default().event(msg.sse_event_name()).data(data);
    if let Some(id) = seq_id {
        sse = sse.id(id.to_string());
    }
    Some(sse)
}

async fn health_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<HealthResponse>, StatusCode> {
    let authed_device = verify_request_async(&state, &headers).await?;
    let health = state
        .engine
        .health_snapshot()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let gate_cfg = state.gate.config();
    let can_approve = match authed_device {
        None => state.gate.authorize_loopback(),
        Some(ref dev_id) => state.gate.authorize_remote_lan(dev_id),
    };
    let steer_cfg = state.steering.config();
    let can_steer = match authed_device {
        None => state.steering.authorize_loopback(),
        Some(ref dev_id) => state.steering.authorize_remote_lan(dev_id),
    };
    let h_cfg = state
        .handoff_cfg
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let remote_handoff_enabled = match authed_device {
        None => true,
        Some(ref dev_id) => h_cfg.can_device_launch_plan(dev_id),
    };
    let remote_idle_reply_enabled = match authed_device {
        None => true,
        Some(ref dev_id) => h_cfg.can_device_idle_reply(dev_id),
    };
    let remote_open_reply_enabled = match authed_device {
        None => h_cfg.open_reply_enabled,
        Some(ref dev_id) => h_cfg.can_device_open_reply(dev_id),
    };
    let fp_cfg = state
        .file_preview_cfg
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let is_remote = authed_device.is_some() || state.mode == ListenerMode::RemoteTls;
    Ok(Json(HealthResponse {
        ok: true,
        version: env!("CARGO_PKG_VERSION").to_string(),
        daemon_epoch: state.engine.daemon_epoch().to_string(),
        uptime_sec: state.started_at.elapsed().as_secs(),
        active_sessions: health.active_sessions,
        sse_clients: state.sse_clients.load(Ordering::Relaxed),
        ingest_diagnostics: health.ingest_diagnostics,
        gate_enabled: gate_cfg.enabled,
        can_approve,
        steering_enabled: steer_cfg.enabled,
        can_steer,
        inbox_enabled: true,
        remote_handoff_enabled,
        remote_idle_reply_enabled,
        open_reply_enabled: h_cfg.open_reply_enabled,
        remote_open_reply_enabled,
        history_enabled: true,
        file_preview_mode: fp_cfg.effective_mode_for(is_remote).as_str().to_string(),
        file_preview_remote_enabled: fp_cfg.allow_remote,
        long_turn_notify_secs: Some(state.apns.current_long_turn_secs()),
        alert_host_tag: Some(state.apns.alert_host_tag()),
        host_os: Some(std::env::consts::OS.to_string()),
    }))
}

async fn sessions_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<SessionsQuery>,
) -> Result<Json<SessionsResponse>, StatusCode> {
    verify_request_async(&state, &headers).await?;
    let now_ms = Utc::now().timestamp_millis();
    let (seq, sessions, quotas, flight_log) = state
        .engine
        .list_mission_snapshot(q.include_ended, now_ms)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(SessionsResponse {
        daemon_epoch: state.engine.daemon_epoch().to_string(),
        seq,
        sessions,
        quotas,
        flight_log,
    }))
}

#[derive(Deserialize)]
struct HistoryQuery {
    #[serde(default)]
    before_ms: Option<i64>,
}

async fn history_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<HistoryQuery>,
) -> Result<Json<HistoryResponse>, StatusCode> {
    verify_request_async(&state, &headers).await?;
    crate::open_sessions::history(&state.replies, q.before_ms, Utc::now().timestamp_millis())
        .await
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn single_session_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(session_key): AxumPath<String>,
) -> Result<Json<SessionResponse>, StatusCode> {
    verify_request_async(&state, &headers).await?;
    let session = state
        .engine
        .get_session(session_key)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(SessionResponse {
        daemon_epoch: state.engine.daemon_epoch().to_string(),
        session,
    }))
}

async fn session_events_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(session_key): AxumPath<String>,
    Query(q): Query<EventsQuery>,
) -> Result<Json<EventsResponse>, StatusCode> {
    verify_request_async(&state, &headers).await?;
    let db_path = state.db_path.clone();
    let events = tokio::task::spawn_blocking(move || -> Result<_> {
        let reader = SqliteStore::open_reader(&db_path)?;
        reader.list_events(&session_key, q.after_id, q.limit)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(EventsResponse { events }))
}

async fn global_events_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<GlobalEventsQuery>,
) -> Result<Json<GlobalEventsResponse>, StatusCode> {
    verify_request_async(&state, &headers).await?;
    let db_path = state.db_path.clone();
    let events = tokio::task::spawn_blocking(move || -> Result<_> {
        let reader = SqliteStore::open_reader(&db_path)?;
        reader.list_events_since_seq(q.since_seq, q.limit)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(GlobalEventsResponse {
        daemon_epoch: state.engine.daemon_epoch().to_string(),
        events,
    }))
}

async fn stream_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<StreamQuery>,
) -> Result<Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>>, StatusCode> {
    verify_request_async(&state, &headers).await?;

    // Resolve cursor from `Last-Event-ID` header or `?since_seq=` query parameter.
    let header_seq = headers
        .get("last-event-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok());
    let since_seq = header_seq.or(q.since_seq);

    // Subscribe to broadcast BEFORE fetching replay/snapshot so no concurrent event is dropped.
    let rx = state.engine.subscribe();
    let now_ms = Utc::now().timestamp_millis();
    let init = state
        .engine
        .replay_or_snapshot(since_seq, q.include_ended, now_ms)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let (initial_events, last_seq) = match init {
        StreamInit::Replay { events, last_seq } => (events, last_seq),
        StreamInit::Snapshot { snapshot, last_seq } => (vec![*snapshot], last_seq),
    };
    let mut last_sent_key: (u64, u8) = (last_seq, 1);

    let guard = SseClientGuard::new(state.sse_clients.clone());
    let engine = state.engine.clone();
    let include_ended = q.include_ended;
    let mut shutdown_watch = state.shutdown_rx.clone();

    let (tx, rx_out) = tokio::sync::mpsc::channel::<Result<Event, Infallible>>(128);
    tokio::spawn(async move {
        let _guard = guard;
        for ev in initial_events {
            if let Some(sse_ev) = to_sse_event(&ev) {
                if !send_sse_or_shutdown(&tx, sse_ev, &mut shutdown_watch).await {
                    return;
                }
            }
        }

        let mut live = BroadcastStream::new(rx);
        loop {
            tokio::select! {
                biased;
                _ = tx.closed() => break,
                _ = shutdown_watch.changed() => {
                    if *shutdown_watch.borrow() {
                        break;
                    }
                }
                item = live.next() => {
                    match item {
                        Some(Ok(ev)) => {
                            let key = ev.dedup_key();
                            if key <= last_sent_key {
                                continue;
                            }
                            last_sent_key = key;
                            if let Some(sse_ev) = to_sse_event(&ev) {
                                if !send_sse_or_shutdown(&tx, sse_ev, &mut shutdown_watch).await {
                                    break;
                                }
                            }
                        }
                        Some(Err(BroadcastStreamRecvError::Lagged(n))) => {
                            warn!("SSE client lagged by {n} frames; sending resync snapshot");
                            let now = Utc::now().timestamp_millis();
                            if let Ok(StreamInit::Snapshot { snapshot, last_seq }) =
                                engine.replay_or_snapshot(Some(u64::MAX), include_ended, now).await
                            {
                                last_sent_key = (last_seq, 1);
                                if let Some(sse_ev) = to_sse_event(&snapshot) {
                                    if !send_sse_or_shutdown(&tx, sse_ev, &mut shutdown_watch).await {
                                        break;
                                    }
                                }
                            }
                        }
                        None => break,
                    }
                }
            }
        }
    });

    let stream = tokio_stream::wrappers::ReceiverStream::new(rx_out);
    Ok(Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keep-alive"),
    ))
}

async fn a2ui_surface_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(surface_id): AxumPath<String>,
) -> Result<Json<A2uiMessage>, StatusCode> {
    verify_request_async(&state, &headers).await?;
    if surface_id == MISSION_CONTROL_SURFACE_ID {
        let now_ms = Utc::now().timestamp_millis();
        let (seq, sessions, quotas, flight_log) = state
            .engine
            .list_mission_snapshot(false, now_ms)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let host_power = state.engine.get_host_power().await.ok().flatten();
        return Ok(Json(build_mission_control_create_surface_full(
            &state.host_name,
            state.engine.daemon_epoch(),
            seq,
            &sessions,
            &quotas,
            &flight_log,
            host_power.as_ref(),
        )));
    }
    if let Some(session_key) = surface_id.strip_prefix(SESSION_DETAIL_SURFACE_PREFIX) {
        let session = state
            .engine
            .get_session(session_key.to_string())
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .ok_or(StatusCode::NOT_FOUND)?;
        let db_path = state.db_path.clone();
        let sk = session_key.to_string();
        let events = tokio::task::spawn_blocking(move || -> Result<_> {
            let reader = SqliteStore::open_reader(&db_path)?;
            reader.list_events(&sk, 0, 50)
        })
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        return Ok(Json(build_session_detail_create_surface(
            state.engine.daemon_epoch(),
            &session,
            &events,
        )));
    }
    Err(StatusCode::NOT_FOUND)
}

async fn a2ui_action_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CallAgentFunctionEnvelope>,
) -> Result<(StatusCode, Json<AgentFunctionResponseEnvelope>), StatusCode> {
    verify_request_async(&state, &headers).await?;
    let (ok, resp) = dispatch_a2ui_action(&state.engine, req).await;
    let code = if ok {
        StatusCode::OK
    } else {
        StatusCode::BAD_REQUEST
    };
    Ok((code, Json(resp)))
}

async fn a2ui_stream_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<A2uiStreamQuery>,
) -> Result<Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>>, StatusCode> {
    let authed_device_id = verify_request_async(&state, &headers).await?;

    let header_seq = headers
        .get("last-event-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok());
    let _since_seq = header_seq.or(q.since_seq);

    // Subscribe BEFORE snapshotting so no live event or revocation is missed during initial projection.
    let rx = state.engine.subscribe();
    let mut revoke_rx = state.pairing.subscribe_revocations();
    let now_ms = Utc::now().timestamp_millis();
    let (init_seq, init_sessions, init_quotas, init_flight_log) = state
        .engine
        .list_mission_snapshot(q.include_ended, now_ms)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let init_host_power = state.engine.get_host_power().await.ok().flatten();

    let mut projector = MissionControlProjector::new(
        state.host_name.clone(),
        state.engine.daemon_epoch(),
        q.detail_session.clone(),
    );
    projector.set_knows_kept_open(q.kept_open);
    let init_msg = projector.reset_with_snapshot_full(
        init_seq,
        init_sessions,
        init_quotas,
        init_flight_log,
        init_host_power,
    );

    // Optional initial detail surface snapshot if `detail_session` is watched.
    let initial_detail = if let Some(ref sk) = q.detail_session {
        if let Ok(Some(sess)) = state.engine.get_session(sk.clone()).await {
            let db_path = state.db_path.clone();
            let sk_owned = sk.clone();
            let events = tokio::task::spawn_blocking(move || -> Result<_> {
                let reader = SqliteStore::open_reader(&db_path)?;
                reader.list_events(&sk_owned, 0, 50)
            })
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default();
            Some(projector.init_detail_surface(&sess, events))
        } else {
            None
        }
    } else {
        None
    };

    let mut last_sent_key: (u64, u8) = (init_seq, 1);
    let guard = SseClientGuard::new(state.sse_clients.clone());
    let engine = state.engine.clone();
    let db_path_for_resync = state.db_path.clone();
    let detail_session_key = q.detail_session.clone();
    let include_ended = q.include_ended;
    let mut shutdown_watch = state.shutdown_rx.clone();

    let (tx, rx_out) = tokio::sync::mpsc::channel::<Result<Event, Infallible>>(128);
    tokio::spawn(async move {
        let _guard = guard;
        if let Some(ev) = to_a2ui_sse_event(&init_msg, Some(init_seq)) {
            if !send_sse_or_shutdown(&tx, ev, &mut shutdown_watch).await {
                return;
            }
        }
        if let Some(detail_msg) = initial_detail {
            if let Some(ev) = to_a2ui_sse_event(&detail_msg, None) {
                if !send_sse_or_shutdown(&tx, ev, &mut shutdown_watch).await {
                    return;
                }
            }
        }

        let mut live = BroadcastStream::new(rx);
        loop {
            tokio::select! {
                biased;
                _ = tx.closed() => break,
                _ = shutdown_watch.changed() => {
                    if *shutdown_watch.borrow() {
                        break;
                    }
                }
                revoked = revoke_rx.recv(), if authed_device_id.is_some() => {
                    match revoked {
                        Ok(ref id) if authed_device_id.as_deref() == Some(id.as_str()) => {
                            info!("terminating active A2UI SSE stream for revoked device {id}");
                            break;
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            if let Some(ref dev_id) = authed_device_id {
                                let p = state.pairing.clone();
                                let db = state.db_path.clone();
                                let target = dev_id.clone();
                                let still_active = tokio::task::spawn_blocking(move || {
                                    p.list_devices(&db)
                                        .map(|list| list.into_iter().any(|d| d.device_id == target && d.revoked_at_ms.is_none()))
                                        .unwrap_or(false)
                                })
                                .await
                                .unwrap_or(false);
                                if !still_active {
                                    info!("terminating lagged A2UI SSE stream for revoked device {dev_id}");
                                    break;
                                }
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        _ => {}
                    }
                }
                item = live.next() => {
                    match item {
                        Some(Ok(ev)) => {
                            let key = ev.dedup_key();
                            if key <= last_sent_key {
                                continue;
                            }
                            last_sent_key = key;
                            let msgs = projector.apply_stream_event(&ev);
                            let total = msgs.len();
                            let terminal = ev.is_terminal_for_seq();
                            let seq = ev.seq();
                            for (idx, msg) in msgs.into_iter().enumerate() {
                                let id = if terminal && idx + 1 == total {
                                    Some(seq)
                                } else {
                                    None
                                };
                                if let Some(sse_ev) = to_a2ui_sse_event(&msg, id) {
                                    if !send_sse_or_shutdown(&tx, sse_ev, &mut shutdown_watch).await {
                                        return;
                                    }
                                }
                            }
                        }
                        Some(Err(BroadcastStreamRecvError::Lagged(n))) => {
                            warn!("A2UI SSE client lagged by {n} frames; sending createSurface resync");
                            let now = Utc::now().timestamp_millis();
                            if let Ok((seq, sessions, quotas, flight_log)) =
                                engine.list_mission_snapshot(include_ended, now).await
                            {
                                let resync_power = engine.get_host_power().await.ok().flatten();
                                last_sent_key = (seq, 1);
                                let resync = projector.reset_with_snapshot_full(
                                    seq,
                                    sessions,
                                    quotas,
                                    flight_log,
                                    resync_power,
                                );
                                if let Some(sse_ev) = to_a2ui_sse_event(&resync, Some(seq)) {
                                    if !send_sse_or_shutdown(&tx, sse_ev, &mut shutdown_watch).await {
                                        return;
                                    }
                                }
                                if let Some(ref sk) = detail_session_key {
                                    if let Ok(Some(sess)) = engine.get_session(sk.clone()).await {
                                        let db_p = db_path_for_resync.clone();
                                        let sk_owned = sk.clone();
                                        let events = tokio::task::spawn_blocking(move || -> Result<_> {
                                            let reader = SqliteStore::open_reader(&db_p)?;
                                            reader.list_events(&sk_owned, 0, 50)
                                        })
                                        .await
                                        .ok()
                                        .and_then(Result::ok)
                                        .unwrap_or_default();
                                        let detail_resync = projector.init_detail_surface(&sess, events);
                                        if let Some(sse_ev) = to_a2ui_sse_event(&detail_resync, None) {
                                            if !send_sse_or_shutdown(&tx, sse_ev, &mut shutdown_watch).await {
                                                return;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        None => break,
                    }
                }
            }
        }
    });

    let stream = tokio_stream::wrappers::ReceiverStream::new(rx_out);
    Ok(Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keep-alive"),
    ))
}

async fn admin_pair_start_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<PairStartResponse>, (StatusCode, String)> {
    if state.mode != ListenerMode::Loopback {
        return Err((StatusCode::FORBIDDEN, "loopback only".into()));
    }
    verify_request_async(&state, &headers)
        .await
        .map_err(|s| (s, "unauthorized".into()))?;
    let relay_cfg = state.relay.config();
    let Some(fp) = state.tls_fingerprint.clone() else {
        return Err((
            StatusCode::CONFLICT,
            "TLS identity fingerprint is unavailable on this daemon".into(),
        ));
    };
    if state.tls_port.is_none() && !relay_cfg.enabled {
        return Err((
            StatusCode::CONFLICT,
            "neither LAN TLS bridge nor Remote E2EE Relay is enabled; run `herdall bridge enable` or `herdall relay enable`".into(),
        ));
    }
    let tls_port = state.tls_port.unwrap_or(0);

    let now_ms = Utc::now().timestamp_millis();
    let active = state.pairing.start_pairing(now_ms);
    let hosts = if state.tls_port.is_some() {
        detect_host_endpoints().ordered_pair_hosts()
    } else {
        // Relay-only host (e.g. headless Linux VPS): omit unreachable LAN hosts so mobile skips the 2.5s LAN probe.
        Vec::new()
    };

    let relay_tuple = if relay_cfg.enabled {
        let room_id = relay_cfg.room_id();
        let relay_url = relay_cfg.normalized_url();
        relay_cfg
            .room_gate_key()
            .and_then(|gate| mint_pairing_ticket(&gate, &room_id, active.expires_at_ms / 1000))
            .ok()
            .map(|pt| (relay_url, room_id, pt))
    } else {
        None
    };

    let uri = build_pairing_uri_with_relay(
        &hosts,
        tls_port,
        &fp,
        &active.code,
        &state.host_name,
        relay_tuple
            .as_ref()
            .map(|(u, r, pt)| (u.as_str(), r.as_str(), pt.as_str())),
    );
    Ok(Json(PairStartResponse {
        code: active.code,
        expires_at_ms: active.expires_at_ms,
        tls_port,
        fingerprint_b64url: fp,
        hosts,
        hostname: state.host_name.clone(),
        pairing_uri: uri,
    }))
}

async fn admin_devices_list_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<DevicesListResponse>, StatusCode> {
    if state.mode != ListenerMode::Loopback {
        return Err(StatusCode::FORBIDDEN);
    }
    verify_request_async(&state, &headers).await?;
    let pairing = state.pairing.clone();
    let db_path = state.db_path.clone();
    let devices = tokio::task::spawn_blocking(move || pairing.list_devices(&db_path))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(DevicesListResponse { devices }))
}

async fn admin_devices_revoke_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(device_id): AxumPath<String>,
) -> Result<Json<RevokeDeviceResponse>, StatusCode> {
    if state.mode != ListenerMode::Loopback {
        return Err(StatusCode::FORBIDDEN);
    }
    verify_request_async(&state, &headers).await?;
    let pairing = state.pairing.clone();
    let db_path = state.db_path.clone();
    let now_ms = Utc::now().timestamp_millis();
    let dev_id_for_gate = device_id.clone();
    let revoked =
        tokio::task::spawn_blocking(move || pairing.revoke_device(&db_path, &device_id, now_ms))
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    state.gate.remove_approved_device(&dev_id_for_gate);
    state.steering.remove_approved_device(&dev_id_for_gate);
    {
        let mut h_guard = state.handoff_cfg.lock().unwrap_or_else(|e| e.into_inner());
        if h_guard.forget_device(&dev_id_for_gate) {
            let snapshot = h_guard.clone();
            drop(h_guard);
            let _ = save_handoff_config(&state.paths, &snapshot);
        }
    }
    Ok(Json(RevokeDeviceResponse { ok: true, revoked }))
}

fn build_bridge_snapshot(
    paths: &HerdallPaths,
    live_tls_port: Option<u16>,
    live_fp: Option<&str>,
) -> BridgeStatusSnapshot {
    let cfg = load_bridge_config(paths).unwrap_or_default();
    let endpoints = detect_host_endpoints();
    let has_tailscale = !endpoints.tailscale_ips.is_empty();
    let host_clean = detect_display_name();
    BridgeStatusSnapshot {
        enabled: cfg.enabled,
        listening: live_tls_port.is_some(),
        bind_addr: cfg.bind_addr,
        tls_port: live_tls_port.unwrap_or(cfg.tls_port),
        advertise_mdns: cfg.advertise_mdns,
        fingerprint_b64url: live_fp.map(ToString::to_string),
        hostname: host_clean,
        lan_ips: endpoints.lan_ips,
        tailscale_ips: endpoints.tailscale_ips,
        has_tailscale,
    }
}

async fn admin_pair_status_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<PairingStatusSnapshot>, StatusCode> {
    if state.mode != ListenerMode::Loopback {
        return Err(StatusCode::FORBIDDEN);
    }
    verify_request_async(&state, &headers).await?;
    Ok(Json(state.pairing.pairing_status(Utc::now().timestamp_millis())))
}

async fn admin_setup_status_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SetupStatusResponse>, StatusCode> {
    if state.mode != ListenerMode::Loopback {
        return Err(StatusCode::FORBIDDEN);
    }
    verify_request_async(&state, &headers).await?;

    let health = state
        .engine
        .health_snapshot()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let paths = state.paths.clone();
    let home = state.home_dir.clone();
    let db_path = state.db_path.clone();
    let pairing = state.pairing.clone();
    let live_tls_port = state.tls_port;
    let live_fp = state.tls_fingerprint.clone();

    let (binary_installed, binary_path, uds_ok, svc_installed, svc_running, agents, bridge, active_devices) =
        tokio::task::spawn_blocking(move || {
            let bin = paths.installed_binary_path();
            let bin_installed = bin.is_file();
            let uds_ok = send_ping(&paths.socket_path()).is_ok();
            let svc = service_status(&home, &paths);
            let agents = detect_agent_statuses(&home);
            let bridge = build_bridge_snapshot(&paths, live_tls_port, live_fp.as_deref());
            let active_devices = pairing
                .list_devices(&db_path)
                .map(|list| list.into_iter().filter(|d| d.revoked_at_ms.is_none()).count())
                .unwrap_or(0);
            (
                bin_installed,
                bin.display().to_string(),
                uds_ok,
                svc.plist_installed,
                svc.running,
                agents,
                bridge,
                active_devices,
            )
        })
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(SetupStatusResponse {
        version: env!("CARGO_PKG_VERSION").to_string(),
        daemon_epoch: state.engine.daemon_epoch().to_string(),
        uptime_sec: state.started_at.elapsed().as_secs(),
        binary_installed,
        binary_path,
        uds_ok,
        service_installed: svc_installed,
        service_running: svc_running,
        agents,
        bridge,
        active_devices_count: active_devices,
        active_sessions_count: health.active_sessions,
        ingest_diagnostics: health.ingest_diagnostics,
    }))
}

async fn admin_hooks_sync_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<AdminHooksSyncRequest>,
) -> Result<Json<AdminHooksSyncResponse>, (StatusCode, String)> {
    if state.mode != ListenerMode::Loopback {
        return Err((StatusCode::FORBIDDEN, "loopback only".into()));
    }
    verify_request_async(&state, &headers)
        .await
        .map_err(|s| (s, "unauthorized".into()))?;

    let paths = state.paths.clone();
    let home = state.home_dir.clone();
    let allow_debug = req.allow_debug || cfg!(test);
    let install_bin = req.install_bin;
    let enabled_agents = req.agents;

    let res = tokio::task::spawn_blocking(move || -> Result<AdminHooksSyncResponse> {
        let bin = resolve_binary_path(&paths, None, install_bin, allow_debug, false)?;
        if enabled_agents.contains(&AgentKind::Claude) {
            crate::hooks::claude_version::detect_and_store(&home, &paths);
        }
        let reports = sync_agent_hooks(&home, &paths, &bin, &enabled_agents, false)?;
        let agents = detect_agent_statuses(&home);
        Ok(AdminHooksSyncResponse {
            ok: true,
            binary_path: bin.display().to_string(),
            reports,
            agents,
        })
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    // Its hooks came or went, and with them the way in for replies.
    if res.is_ok() && state.replies.is_on() {
        state.replies.sync_plugins().await;
    }
    res.map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("{e:#}")))
}

async fn admin_bridge_config_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<AdminBridgeConfigRequest>,
) -> Result<Json<AdminBridgeConfigResponse>, (StatusCode, String)> {
    if state.mode != ListenerMode::Loopback {
        return Err((StatusCode::FORBIDDEN, "loopback only".into()));
    }
    verify_request_async(&state, &headers)
        .await
        .map_err(|s| (s, "unauthorized".into()))?;

    let paths = state.paths.clone();
    let live_tls_port = state.tls_port;
    let live_fp = state.tls_fingerprint.clone();

    let res = tokio::task::spawn_blocking(move || -> Result<AdminBridgeConfigResponse> {
        let existing = load_bridge_config(&paths).unwrap_or_default();
        if req.tls_port == Some(0) {
            anyhow::bail!("tls_port must be between 1 and 65535");
        }
        let next_port = req
            .tls_port
            .or_else(|| (existing.tls_port != 0).then_some(existing.tls_port))
            .or(live_tls_port)
            .unwrap_or(DEFAULT_BRIDGE_PORT);
        let cfg = BridgeConfig {
            enabled: req.enabled,
            bind_addr: if existing.bind_addr.is_empty() {
                DEFAULT_BRIDGE_BIND.to_string()
            } else {
                existing.bind_addr
            },
            tls_port: next_port,
            advertise_mdns: req.advertise_mdns.unwrap_or(existing.advertise_mdns),
        };
        let mut fp = live_fp;
        if cfg.enabled {
            let endpoints = detect_host_endpoints();
            let identity = load_or_create_tls_identity(&paths, &endpoints)?;
            fp = Some(identity.fingerprint_sha256_b64url);
        }
        save_bridge_config(&paths, &cfg)?;
        let restart_required = (cfg.enabled != live_tls_port.is_some())
            || (cfg.enabled && live_tls_port != Some(cfg.tls_port));
        let mut bridge = build_bridge_snapshot(&paths, live_tls_port, fp.as_deref());
        bridge.tls_port = cfg.tls_port;
        Ok(AdminBridgeConfigResponse {
            ok: true,
            restart_required,
            bridge,
        })
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    res.map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("{e:#}")))
}

async fn pair_exchange_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<PairExchangeRequest>,
) -> Result<Json<PairExchangeResponse>, (StatusCode, String)> {
    verify_host_and_origin(&state, &headers).map_err(|s| (s, "forbidden host/origin".into()))?;
    let now_ms = Utc::now().timestamp_millis();
    // Validate & rate-limit purely in-memory BEFORE spawning blocking SQLite work, and return
    // uniform generic errors so unauthenticated peers cannot probe pairing-session state.
    if let Err(err) = state.pairing.validate_and_burn_code(&req.code, now_ms) {
        return match err {
            PairValidationError::RateLimited => Err((
                StatusCode::TOO_MANY_REQUESTS,
                "too many pairing attempts".into(),
            )),
            PairValidationError::Rejected => {
                Err((StatusCode::UNAUTHORIZED, "pairing rejected".into()))
            }
        };
    }

    let pairing = state.pairing.clone();
    let db_path = state.db_path.clone();
    let exchanged = tokio::task::spawn_blocking(move || {
        pairing.mint_and_store_device(&db_path, &req.device_name, &req.platform, now_ms)
    })
    .await
    .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "internal error".into()))?
    .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "internal error".into()))?;

    let relay_cfg = state.relay.config();
    let (relay_url, room_id, client_ticket) = if relay_cfg.enabled {
        let rid = relay_cfg.room_id();
        let ticket = relay_cfg
            .room_gate_key()
            .and_then(|gate| mint_device_ticket(&gate, &rid, &exchanged.device_id))
            .ok();
        (Some(relay_cfg.normalized_url()), Some(rid), ticket)
    } else {
        (None, None, None)
    };

    Ok(Json(PairExchangeResponse {
        device_id: exchanged.device_id,
        device_token: exchanged.device_token,
        device_name: exchanged.device_name,
        platform: exchanged.platform,
        daemon_epoch: state.engine.daemon_epoch().to_string(),
        e2ee_key: Some(exchanged.e2ee_key),
        relay_url,
        room_id,
        client_ticket,
    }))
}

async fn run_event_by_id_handler(
    State(state): State<AppState>,
    AxumPath(run_id): AxumPath<String>,
    headers: HeaderMap,
    Json(mut req): Json<RunEventRequest>,
) -> Result<Json<RunEventResponse>, (StatusCode, String)> {
    if state.mode != ListenerMode::Loopback {
        return Err((StatusCode::FORBIDDEN, "loopback only".into()));
    }
    verify_request_async(&state, &headers)
        .await
        .map_err(|s| (s, "unauthorized".into()))?;
    req.run_id = Some(run_id);
    let now_ms = Utc::now().timestamp_millis();
    let session = state
        .engine
        .ingest_run_event(req, now_ms)
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("{e:#}")))?;
    Ok(Json(RunEventResponse { ok: true, session }))
}

async fn run_event_body_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<RunEventRequest>,
) -> Result<Json<RunEventResponse>, (StatusCode, String)> {
    if state.mode != ListenerMode::Loopback {
        return Err((StatusCode::FORBIDDEN, "loopback only".into()));
    }
    verify_request_async(&state, &headers)
        .await
        .map_err(|s| (s, "unauthorized".into()))?;
    let now_ms = Utc::now().timestamp_millis();
    let session = state
        .engine
        .ingest_run_event(req, now_ms)
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("{e:#}")))?;
    Ok(Json(RunEventResponse { ok: true, session }))
}

#[derive(Debug, Clone, Serialize)]
struct RegisterPushTokensResponse {
    ok: bool,
}

async fn register_push_tokens_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<RegisterPushTokensPayload>,
) -> Result<Json<RegisterPushTokensResponse>, (StatusCode, String)> {
    let authed_device_id = verify_request_async(&state, &headers)
        .await
        .map_err(|s| (s, "unauthorized".to_string()))?;

    let device_id = match state.mode {
        ListenerMode::RemoteTls => authed_device_id.ok_or_else(|| {
            (
                StatusCode::UNAUTHORIZED,
                "device token required".to_string(),
            )
        })?,
        ListenerMode::Loopback => req
            .device_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .ok_or_else(|| (StatusCode::BAD_REQUEST, "missing device_id".to_string()))?,
    };

    validate_and_store_push_tokens(state.db_path.clone(), device_id, req)
        .await
        .map_err(|(code, msg)| {
            (
                StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
                msg,
            )
        })?;

    Ok(Json(RegisterPushTokensResponse { ok: true }))
}

async fn admin_relay_status_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<RelayStatusResponse>, StatusCode> {
    if state.mode != ListenerMode::Loopback {
        return Err(StatusCode::FORBIDDEN);
    }
    verify_request_async(&state, &headers).await?;
    Ok(Json(state.relay.status()))
}

async fn admin_relay_update_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(patch): Json<RelayConfigPatch>,
) -> Result<Json<RelayStatusResponse>, (StatusCode, String)> {
    if state.mode != ListenerMode::Loopback {
        return Err((StatusCode::FORBIDDEN, "loopback only".into()));
    }
    verify_request_async(&state, &headers)
        .await
        .map_err(|s| (s, "unauthorized".into()))?;
    let relay = state.relay.clone();
    let updated = tokio::task::spawn_blocking(move || relay.apply_patch(patch, cfg!(test)))
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("{e:#}")))?;
    Ok(Json(updated))
}

async fn admin_relay_rotate_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<RelayStatusResponse>, (StatusCode, String)> {
    if state.mode != ListenerMode::Loopback {
        return Err((StatusCode::FORBIDDEN, "loopback only".into()));
    }
    verify_request_async(&state, &headers)
        .await
        .map_err(|s| (s, "unauthorized".into()))?;
    let relay = state.relay.clone();
    let updated = tokio::task::spawn_blocking(move || relay.rotate_room())
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")))?;
    Ok(Json(updated))
}

/// Stores the cloud link of this computer (`null` removes it). `herdall cloud` and the Mac app make
/// it; the relay is told by them.
async fn admin_cloud_update_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(cfg): Json<Option<CloudConfig>>,
) -> Result<StatusCode, (StatusCode, String)> {
    if state.mode != ListenerMode::Loopback {
        return Err((StatusCode::FORBIDDEN, "loopback only".into()));
    }
    verify_request_async(&state, &headers).await.map_err(|s| (s, "unauthorized".into()))?;
    if let Some(cfg) = &cfg {
        cfg.link.viewer().map_err(|e| (StatusCode::BAD_REQUEST, format!("{e:#}")))?;
    }
    state.cloud.set(cfg).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")))?;
    Ok(StatusCode::OK)
}

async fn admin_apns_status_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ApnsStatusSnapshot>, StatusCode> {
    if state.mode != ListenerMode::Loopback {
        return Err(StatusCode::FORBIDDEN);
    }
    verify_request_async(&state, &headers).await?;
    Ok(Json(state.apns.status_snapshot()))
}

#[derive(Deserialize)]
struct HandoffQuery {
    #[serde(default)]
    session_key: Option<String>,
    #[serde(default)]
    target_agent: Option<AgentKind>,
}

pub async fn build_handoff_response(
    engine: &SessionEngine,
    db_path: &Path,
    home_dir: &Path,
    session_key: Option<&str>,
    target_agent: Option<AgentKind>,
) -> Result<HandoffResponse, StatusCode> {
    let now_ms = Utc::now().timestamp_millis();
    let (_seq, mut sessions, quotas, _flight_log) = engine
        .list_mission_snapshot(true, now_ms)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    // The work of a cloud session is on its machine, and the folders it names are not ours.
    sessions.retain(|s| s.cloud.is_none());

    let session = if let Some(key) = session_key {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            return Err(StatusCode::BAD_REQUEST);
        }
        sessions
            .into_iter()
            .find(|s| s.session_key == trimmed)
            .ok_or(StatusCode::NOT_FOUND)?
    } else {
        select_auto_handoff_session(&sessions, &quotas, now_ms)
            .cloned()
            .ok_or(StatusCode::NOT_FOUND)?
    };

    if let Some(target) = target_agent {
        if target == AgentKind::Custom {
            return Err(StatusCode::BAD_REQUEST);
        }
    }

    let db_path = db_path.to_path_buf();
    let key_for_context = session.session_key.clone();
    let home = home_dir.to_path_buf();
    let repo_root_opt = session
        .project_root
        .as_deref()
        .or(session.cwd.as_deref())
        .map(PathBuf::from);
    let blocking_fut = tokio::task::spawn_blocking(move || {
        (
            read_brief_context(&db_path, &key_for_context),
            detect_agent_statuses(&home),
        )
    });
    let git_fut = async move {
        match repo_root_opt {
            Some(root) => collect_handoff_git_state(&root).await,
            None => None,
        }
    };
    let (blocking_res, git) = tokio::join!(blocking_fut, git_fut);
    let (mut brief_ctx, statuses) =
        blocking_res.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    brief_ctx.git = git;

    let candidates = rank_handoff_candidates(&session, &statuses, &quotas, now_ms);
    let recommended_target = candidates.iter().find(|c| !c.exhausted).map(|c| c.agent);
    let effective_target = target_agent.or(recommended_target);
    let source_quota = quotas.iter().find(|qt| qt.agent == session.agent);
    let brief_markdown = build_handoff_brief(
        &session,
        &brief_ctx,
        source_quota,
        effective_target,
        now_ms,
    );
    let source_still_running = session.status.is_active() || session.has_running_subagents();

    Ok(HandoffResponse {
        ok: true,
        session_key: session.session_key,
        source_agent: session.agent,
        source_still_running,
        recommended_target,
        brief_markdown,
        candidates,
    })
}

async fn admin_handoff_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<HandoffQuery>,
) -> Result<Json<HandoffResponse>, StatusCode> {
    if state.mode != ListenerMode::Loopback {
        return Err(StatusCode::NOT_FOUND);
    }
    verify_request_async(&state, &headers).await?;
    let resp = build_handoff_response(
        &state.engine,
        &state.db_path,
        &state.home_dir,
        q.session_key.as_deref(),
        q.target_agent,
    )
    .await?;
    Ok(Json(resp))
}

/// Strictly read-only authenticated handoff brief endpoint accessible to paired mobile clients
/// (synthesizes a secret-redacted Markdown brief; never executes commands or writes files).
async fn remote_handoff_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<HandoffQuery>,
) -> Result<Json<HandoffResponse>, StatusCode> {
    verify_request_async(&state, &headers).await?;
    let resp = build_handoff_response(
        &state.engine,
        &state.db_path,
        &state.home_dir,
        q.session_key.as_deref(),
        q.target_agent,
    )
    .await?;
    Ok(Json(resp))
}

#[derive(Debug, Clone, Deserialize)]
struct GateDecideRequest {
    gate_id: String,
    payload_digest: String,
    decision: GateDecision,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    answers: Option<std::collections::BTreeMap<String, String>>,
    #[serde(default)]
    remember_for_session: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct TeleportQuery {
    session_key: String,
}

async fn admin_teleport_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<TeleportQuery>,
) -> Result<Json<crate::protocol::LocalTeleportHints>, StatusCode> {
    if state.mode != ListenerMode::Loopback {
        return Err(StatusCode::NOT_FOUND);
    }
    verify_request_async(&state, &headers).await?;
    let mut hints = state
        .engine
        .get_teleport_hints(q.session_key.clone())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;
    // A shared server's hooks name the pane of whichever window started it.
    if state.replies.is_shared_host(&q.session_key).await {
        hints.tmux_pane = None;
        hints.tmux_socket = None;
        hints.iterm_session_id = None;
        hints.term_session_id = None;
        hints.kitty_window_id = None;
        hints.wezterm_pane = None;
        hints.zellij_session = None;
    }
    Ok(Json(hints))
}

async fn admin_host_power_get_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Option<crate::protocol::HostPowerState>>, StatusCode> {
    if state.mode != ListenerMode::Loopback {
        return Err(StatusCode::NOT_FOUND);
    }
    verify_request_async(&state, &headers).await?;
    let power = state
        .engine
        .get_host_power()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(power))
}

async fn admin_host_power_put_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(mut power): Json<crate::protocol::HostPowerState>,
) -> Result<Json<crate::protocol::HostPowerState>, StatusCode> {
    if state.mode != ListenerMode::Loopback {
        return Err(StatusCode::NOT_FOUND);
    }
    verify_request_async(&state, &headers).await?;
    if power.updated_at_ms == 0 {
        power.updated_at_ms = Utc::now().timestamp_millis();
    }
    if let Some(pct) = power.battery_pct {
        power.battery_pct = Some(pct.min(100));
    }
    let updated = state
        .engine
        .set_host_power(power)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(updated))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GateDecideResponse {
    pub ok: bool,
    pub decision: GateDecision,
}

#[derive(Debug, Clone, Deserialize)]
struct GateExtendRequest {
    gate_id: String,
    payload_digest: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GateExtendResponse {
    pub ok: bool,
    pub expires_at_ms: i64,
    pub max_expires_at_ms: i64,
}

async fn admin_gate_status_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<GateConfig>, StatusCode> {
    if state.mode != ListenerMode::Loopback {
        return Err(StatusCode::NOT_FOUND);
    }
    verify_request_async(&state, &headers).await?;
    Ok(Json(state.gate.config()))
}

async fn admin_gate_update_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(patch): Json<GateConfigPatch>,
) -> Result<Json<GateConfig>, (StatusCode, String)> {
    if state.mode != ListenerMode::Loopback {
        return Err((StatusCode::NOT_FOUND, "loopback only".into()));
    }
    verify_request_async(&state, &headers)
        .await
        .map_err(|s| (s, "unauthorized".into()))?;
    let gate = state.gate.clone();
    let home = state.home_dir.clone();
    let paths = state.paths.clone();
    let updated = tokio::task::spawn_blocking(move || -> Result<GateConfig> {
        let cfg = gate.update_config(patch)?;
        // Refresh hooks for all installed gate-capable agents (`emit` <-> `gate`).
        let statuses = detect_agent_statuses(&home);
        let installed_agents: Vec<AgentKind> = statuses
            .iter()
            .filter(|s| s.hooks_installed)
            .map(|s| s.agent)
            .collect();
        if !installed_agents.is_empty() {
            let bin = paths.installed_binary_path();
            if bin.is_file() {
                // Daemon-internal refresh (gate config change): it rewrites the installed agents'
                // emit/gate commands and must never write TCC-protected ~/Documents (Cline).
                let _ = install_hooks(&HookActionOptions {
                    home_dir: home,
                    herdall_paths: paths,
                    binary_path: bin,
                    agents: installed_agents,
                    dry_run: false,
                    may_write_documents: false,
                });
            }
        }
        Ok(cfg)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| (StatusCode::BAD_REQUEST, format!("{e:#}")))?;
    Ok(Json(updated))
}

/// Says why a decision was refused; the body stays the plain text it always was.
const ERROR_CODE_HEADER: &str = "x-herdall-error-code";

struct Refusal {
    status: StatusCode,
    code: Option<&'static str>,
    message: String,
}

impl From<(StatusCode, String)> for Refusal {
    fn from((status, message): (StatusCode, String)) -> Self {
        Self {
            status,
            code: (status == StatusCode::FORBIDDEN).then_some(phone_error::NOT_ALLOWED),
            message,
        }
    }
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        let mut response = (self.status, self.message).into_response();
        if let Some(code) = self.code {
            response
                .headers_mut()
                .insert(ERROR_CODE_HEADER, HeaderValue::from_static(code));
        }
        response
    }
}

async fn gate_decide_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<GateDecideRequest>,
) -> Result<Json<GateDecideResponse>, Refusal> {
    let authed_device_id = verify_request_async(&state, &headers)
        .await
        .map_err(|s| (s, "unauthorized".to_string()))?;

    let actor = match state.mode {
        ListenerMode::Loopback => {
            if !state.gate.authorize_loopback() {
                return Err((StatusCode::FORBIDDEN, "local Mac approvals are disabled".to_string()).into());
            }
            "local_mac".to_string()
        }
        ListenerMode::RemoteTls => {
            let dev_id = authed_device_id.ok_or_else(|| {
                (StatusCode::UNAUTHORIZED, "device token required".to_string())
            })?;
            if !state.gate.authorize_remote_lan(&dev_id) {
                return Err((
                    StatusCode::FORBIDDEN,
                    "remote LAN approval is not enabled for this device".to_string(),
                )
                .into());
            }
            format!("lan:{dev_id}")
        }
    };

    let gate_id = req.gate_id;
    match state.gate.decide_with_options(
        &gate_id,
        &req.payload_digest,
        req.decision,
        req.reason.as_deref(),
        req.answers,
        req.remember_for_session,
        &actor,
    ) {
        Ok(resolved) => {
            let now_ms = Utc::now().timestamp_millis();
            let active_rules = state
                .gate
                .active_allow_rules_for_session(&resolved.session_key, now_ms);
            let _ = state
                .engine
                .set_session_allow_rules(resolved.session_key.clone(), active_rules)
                .await;
            let _ = state
                .engine
                .set_waiting_gate(
                    resolved.session_key,
                    None,
                    Some(gate_id),
                    resolved.decision != GateDecision::Defer,
                    now_ms,
                )
                .await;
            Ok(Json(GateDecideResponse {
                ok: true,
                decision: resolved.decision,
            }))
        }
        Err(e) => Err(Refusal {
            status: gate_resolve_error_status(&e),
            code: Some(state.gate.refusal_code(&gate_id, &e)),
            message: e.message().to_string(),
        }),
    }
}

fn gate_resolve_error_status(err: &GateResolveError) -> StatusCode {
    match err {
        GateResolveError::NotFound | GateResolveError::DigestMismatch => StatusCode::CONFLICT,
        GateResolveError::NotExtendable => StatusCode::UNPROCESSABLE_ENTITY,
    }
}

async fn gate_extend_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<GateExtendRequest>,
) -> Result<Json<GateExtendResponse>, Refusal> {
    let authed_device_id = verify_request_async(&state, &headers)
        .await
        .map_err(|s| (s, "unauthorized".to_string()))?;

    let actor = match state.mode {
        ListenerMode::Loopback => {
            if !state.gate.authorize_loopback() {
                return Err((StatusCode::FORBIDDEN, "local Mac approvals are disabled".to_string()).into());
            }
            "local_mac".to_string()
        }
        ListenerMode::RemoteTls => {
            let dev_id = authed_device_id.ok_or_else(|| {
                (StatusCode::UNAUTHORIZED, "device token required".to_string())
            })?;
            if !state.gate.authorize_remote_lan(&dev_id) {
                return Err((
                    StatusCode::FORBIDDEN,
                    "remote LAN approval is not enabled for this device".to_string(),
                )
                .into());
            }
            format!("lan:{dev_id}")
        }
    };

    // The UDS wait loop observes the new deadline, re-arms its timer, writes the lease line and
    // publishes the new expiry on the session snapshot.
    match state.gate.extend(
        &req.gate_id,
        &req.payload_digest,
        &actor,
        Utc::now().timestamp_millis(),
    ) {
        Ok(extended) => Ok(Json(GateExtendResponse {
            ok: true,
            expires_at_ms: extended.expires_at_ms,
            max_expires_at_ms: extended.max_expires_at_ms,
        })),
        Err(e) => Err(Refusal {
            status: gate_resolve_error_status(&e),
            code: Some(state.gate.refusal_code(&req.gate_id, &e)),
            message: e.message().to_string(),
        }),
    }
}

#[derive(Deserialize)]
struct GateRuleRevokeRequest {
    session_key: String,
    #[serde(default)]
    pattern: Option<String>,
}

#[derive(Serialize)]
struct GateRuleRevokeResponse {
    ok: bool,
    removed: bool,
    remaining_count: usize,
}

async fn gate_rules_revoke_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<GateRuleRevokeRequest>,
) -> Result<Json<GateRuleRevokeResponse>, (StatusCode, String)> {
    let authed_device_id = verify_request_async(&state, &headers)
        .await
        .map_err(|s| (s, "unauthorized".into()))?;

    match state.mode {
        ListenerMode::Loopback => {
            if !state.gate.authorize_loopback() {
                return Err((StatusCode::FORBIDDEN, "local Mac approvals are disabled".into()));
            }
        }
        ListenerMode::RemoteTls => {
            let dev_id = authed_device_id.ok_or_else(|| {
                (StatusCode::UNAUTHORIZED, "device token required".into())
            })?;
            if !state.gate.authorize_remote_lan(&dev_id) {
                return Err((
                    StatusCode::FORBIDDEN,
                    "remote LAN approval is not enabled for this device".into(),
                ));
            }
        }
    };

    let now_ms = Utc::now().timestamp_millis();
    let (removed, remaining) =
        state
            .gate
            .revoke_session_rule(&req.session_key, req.pattern.as_deref(), now_ms);
    let remaining_count = remaining.len();
    let _ = state
        .engine
        .set_session_allow_rules(req.session_key, remaining)
        .await;
    Ok(Json(GateRuleRevokeResponse {
        ok: true,
        removed,
        remaining_count,
    }))
}

async fn admin_apns_test_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ApnsTestResponse>, StatusCode> {
    if state.mode != ListenerMode::Loopback {
        return Err(StatusCode::FORBIDDEN);
    }
    verify_request_async(&state, &headers).await?;
    Ok(Json(state.apns.send_test_push().await))
}

#[derive(Deserialize)]
struct SteeringEnqueueRequest {
    session_key: String,
    mode: SteeringMode,
    text: String,
}

#[derive(Deserialize)]
struct SteeringCancelRequest {
    session_key: String,
    #[serde(default)]
    note_id: Option<String>,
}

#[derive(Deserialize)]
struct SteeringBrakeRequest {
    session_key: String,
    #[serde(default)]
    reason: Option<String>,
}

#[derive(Serialize)]
struct SteeringOpResponse {
    ok: bool,
    session_key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    note_id: Option<String>,
    pending_steering_count: u8,
    brake_pending: bool,
}

#[derive(Deserialize)]
struct DigestQuery {
    #[serde(default)]
    since_ms: Option<i64>,
}

async fn admin_steering_status_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SteeringConfig>, StatusCode> {
    if state.mode != ListenerMode::Loopback {
        return Err(StatusCode::NOT_FOUND);
    }
    verify_request_async(&state, &headers).await?;
    Ok(Json(state.steering.config()))
}

async fn admin_steering_update_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(patch): Json<SteeringConfigPatch>,
) -> Result<Json<SteeringConfig>, (StatusCode, String)> {
    if state.mode != ListenerMode::Loopback {
        return Err((StatusCode::NOT_FOUND, "loopback only".into()));
    }
    verify_request_async(&state, &headers)
        .await
        .map_err(|s| (s, "unauthorized".into()))?;
    let steering = state.steering.clone();
    let home = state.home_dir.clone();
    let paths = state.paths.clone();
    let (updated, cleared_keys) = tokio::task::spawn_blocking(move || -> Result<(SteeringConfig, Vec<String>)> {
        let res = steering.update_config(patch)?;
        let statuses = detect_agent_statuses(&home);
        let opencode_installed = statuses
            .iter()
            .any(|s| s.agent == AgentKind::Opencode && s.hooks_installed);
        if opencode_installed {
            let bin = paths.installed_binary_path();
            if bin.is_file() {
                // Only update OpenCode's herdall.js plugin — NEVER call `sync_agent_hooks` with a
                // single-element slice because `sync_agent_hooks` uninstalls every omitted agent!
                let _ = install_hooks(&HookActionOptions {
                    home_dir: home,
                    herdall_paths: paths,
                    binary_path: bin,
                    agents: vec![AgentKind::Opencode],
                    dry_run: false,
                    // Daemon-internal: OpenCode's plugin only; never ~/Documents.
                    may_write_documents: false,
                });
            }
        }
        Ok(res)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| (StatusCode::BAD_REQUEST, format!("{e:#}")))?;

    let now_ms = Utc::now().timestamp_millis();
    for sk in cleared_keys {
        let _ = state.engine.set_steering_state(sk, 0, false, None, now_ms).await;
    }
    Ok(Json(updated))
}

async fn authorize_steering_actor(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<String, (StatusCode, String)> {
    let authed_device_id = verify_request_async(state, headers)
        .await
        .map_err(|s| (s, "unauthorized".into()))?;
    match state.mode {
        ListenerMode::Loopback => {
            if !state.steering.authorize_loopback() {
                return Err((StatusCode::FORBIDDEN, "local Mac steering is disabled".into()));
            }
            Ok("local_mac".to_string())
        }
        ListenerMode::RemoteTls => {
            let dev_id = authed_device_id
                .ok_or_else(|| (StatusCode::UNAUTHORIZED, "device token required".into()))?;
            if !state.steering.authorize_remote_lan(&dev_id) {
                return Err((
                    StatusCode::FORBIDDEN,
                    "remote LAN steering is not enabled for this device".into(),
                ));
            }
            Ok(format!("lan:{dev_id}"))
        }
    }
}

async fn steering_enqueue_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<SteeringEnqueueRequest>,
) -> Result<Json<SteeringOpResponse>, (StatusCode, String)> {
    let actor = authorize_steering_actor(&state, &headers).await?;
    if state
        .engine
        .get_local_session(req.session_key.clone())
        .await
        .ok()
        .flatten()
        .is_none()
    {
        return Err((StatusCode::NOT_FOUND, "session not found".into()));
    }
    let now_ms = Utc::now().timestamp_millis();
    let (note, st) = state
        .steering
        .enqueue(&req.session_key, req.mode, &req.text, &actor, now_ms)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let _ = state
        .engine
        .set_steering_state(
            req.session_key.clone(),
            st.pending_count,
            st.brake_pending,
            st.last_delivered_at_ms,
            now_ms,
        )
        .await;
    Ok(Json(SteeringOpResponse {
        ok: true,
        session_key: req.session_key,
        note_id: Some(note.note_id),
        pending_steering_count: st.pending_count,
        brake_pending: st.brake_pending,
    }))
}

async fn steering_cancel_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<SteeringCancelRequest>,
) -> Result<Json<SteeringOpResponse>, (StatusCode, String)> {
    let actor = authorize_steering_actor(&state, &headers).await?;
    let now_ms = Utc::now().timestamp_millis();
    let st = state
        .steering
        .cancel(&req.session_key, req.note_id.as_deref(), &actor, now_ms);
    let _ = state
        .engine
        .set_steering_state(
            req.session_key.clone(),
            st.pending_count,
            st.brake_pending,
            st.last_delivered_at_ms,
            now_ms,
        )
        .await;
    Ok(Json(SteeringOpResponse {
        ok: true,
        session_key: req.session_key,
        note_id: req.note_id,
        pending_steering_count: st.pending_count,
        brake_pending: st.brake_pending,
    }))
}

async fn steering_brake_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<SteeringBrakeRequest>,
) -> Result<Json<SteeringOpResponse>, (StatusCode, String)> {
    let actor = authorize_steering_actor(&state, &headers).await?;
    if state
        .engine
        .get_local_session(req.session_key.clone())
        .await
        .ok()
        .flatten()
        .is_none()
    {
        return Err((StatusCode::NOT_FOUND, "session not found".into()));
    }
    let now_ms = Utc::now().timestamp_millis();
    let st = state
        .steering
        .request_brake(&req.session_key, req.reason.as_deref(), &actor, now_ms);
    let _ = state
        .engine
        .set_steering_state(
            req.session_key.clone(),
            st.pending_count,
            st.brake_pending,
            st.last_delivered_at_ms,
            now_ms,
        )
        .await;
    Ok(Json(SteeringOpResponse {
        ok: true,
        session_key: req.session_key,
        note_id: None,
        pending_steering_count: st.pending_count,
        brake_pending: st.brake_pending,
    }))
}

async fn catch_up_digest_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<DigestQuery>,
) -> Result<Json<crate::protocol::CatchUpDigest>, StatusCode> {
    verify_request_async(&state, &headers).await?;
    let now_ms = Utc::now().timestamp_millis();
    let since_ms = q.since_ms.unwrap_or(now_ms.saturating_sub(15 * 60 * 1000));
    let digest = state
        .engine
        .catch_up_digest(since_ms, now_ms)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(digest))
}

#[derive(Deserialize)]
struct ChannelPopRequest {
    #[serde(default)]
    session_key: Option<String>,
}

#[derive(Deserialize)]
struct InboxUploadRequest {
    session_key: String,
    data_b64: String,
    #[serde(default)]
    caption: Option<String>,
}

#[derive(Serialize)]
struct InboxUploadResponse {
    ok: bool,
    item: InboxItem,
    whispered_to_agent: bool,
}

#[derive(Deserialize)]
struct InboxListQuery {
    session_key: String,
}

#[derive(Deserialize)]
struct HandoffLaunchRequest {
    session_key: String,
    target_agent: AgentKind,
}

#[derive(Serialize)]
struct HandoffLaunchResponse {
    ok: bool,
    target_agent: AgentKind,
    launched: String,
    brief_path: String,
}

#[derive(Deserialize)]
struct SessionReplyRequest {
    session_key: String,
    text: String,
}

#[derive(Serialize)]
struct SessionReplyResponse {
    ok: bool,
    agent: AgentKind,
    launched: String,
    delivery: &'static str,
}

async fn admin_channel_pop_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ChannelPopRequest>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if state.mode != ListenerMode::Loopback {
        return Err(StatusCode::NOT_FOUND);
    }
    verify_request_async(&state, &headers).await?;
    if !state.steering.config().enabled {
        return Ok(Json(serde_json::json!({
            "note": serde_json::Value::Null,
            "inbox_items": [],
        })));
    }
    let now_ms = Utc::now().timestamp_millis();
    let target_sk = match req
        .session_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(sk) => Some(sk.to_string()),
        None => {
            let (_, mut sessions, _, _) = state
                .engine
                .list_mission_snapshot(false, now_ms)
                .await
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            sessions.retain(|s| s.cloud.is_none());
            // Prefer a Claude session that actually has queued notes; fall back to any Claude session
            // without ever stealing steering notes queued for non-Claude agents.
            sessions
                .iter()
                .find(|s| s.agent == AgentKind::Claude && s.pending_steering_count > 0)
                .or_else(|| sessions.iter().find(|s| s.agent == AgentKind::Claude))
                .map(|s| s.session_key.clone())
        }
    };

    let Some(sk) = target_sk else {
        return Ok(Json(serde_json::json!({
            "note": serde_json::Value::Null,
            "inbox_items": [],
        })));
    };
    let popped = state.steering.pop_next_note_for_session(&sk, now_ms);
    let note_val = if let Some((note, st)) = popped {
        let _ = state
            .engine
            .set_steering_state(
                sk.clone(),
                st.pending_count,
                st.brake_pending,
                st.last_delivered_at_ms,
                now_ms,
            )
            .await;
        serde_json::to_value(note).unwrap_or(serde_json::Value::Null)
    } else {
        serde_json::Value::Null
    };
    let inbox_items = state.inbox.list_for_session(&sk, now_ms);
    Ok(Json(serde_json::json!({
        "session_key": sk,
        "note": note_val,
        "inbox_items": inbox_items,
    })))
}

async fn inbox_upload_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<InboxUploadRequest>,
) -> Result<Json<InboxUploadResponse>, (StatusCode, String)> {
    let authed_device = verify_request_async(&state, &headers)
        .await
        .map_err(|s| (s, "unauthorized".into()))?;
    let session_key = req.session_key.trim().to_string();
    if session_key.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "missing session_key".into()));
    }
    if state.engine.runs_on_cloud(session_key.clone()).await {
        let error = crate::cloud::not_listening();
        return Err((StatusCode::BAD_REQUEST, error.to_string()));
    }
    let bytes = decode_b64_flexible(&req.data_b64)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let now_ms = Utc::now().timestamp_millis();
    let inbox = state.inbox.clone();
    let sk_clone = session_key.clone();
    let cap_clone = req.caption.clone();
    let item = tokio::task::spawn_blocking(move || {
        inbox.store_image(&sk_clone, &bytes, cap_clone.as_deref(), now_ms)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;

    // If steering is enabled & authorized for this caller, whisper the local inbox path to the agent.
    let can_whisper = match state.mode {
        ListenerMode::Loopback => state.steering.authorize_loopback(),
        ListenerMode::RemoteTls => authed_device
            .as_deref()
            .is_some_and(|d| state.steering.authorize_remote_lan(d)),
    };
    let mut whispered = false;
    if can_whisper && session_key != "shared-inbox" {
        let actor = authed_device
            .as_deref()
            .map(|d| format!("lan:{d}"))
            .unwrap_or_else(|| "local_mac".to_string());
        let note_text = format_inbox_steering_whisper(&item);
        if let Ok((_, st)) =
            state
                .steering
                .enqueue(&session_key, SteeringMode::Whisper, &note_text, &actor, now_ms)
        {
            let _ = state
                .engine
                .set_steering_state(
                    session_key,
                    st.pending_count,
                    st.brake_pending,
                    st.last_delivered_at_ms,
                    now_ms,
                )
                .await;
            whispered = true;
        }
    }

    Ok(Json(InboxUploadResponse {
        ok: true,
        item,
        whispered_to_agent: whispered,
    }))
}

async fn inbox_list_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<InboxListQuery>,
) -> Result<Json<Vec<InboxItem>>, StatusCode> {
    if state.mode != ListenerMode::Loopback {
        return Err(StatusCode::NOT_FOUND);
    }
    verify_request_async(&state, &headers).await?;
    let now_ms = Utc::now().timestamp_millis();
    Ok(Json(state.inbox.list_for_session(&q.session_key, now_ms)))
}

async fn admin_handoff_config_get_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<HandoffConfig>, StatusCode> {
    if state.mode != ListenerMode::Loopback {
        return Err(StatusCode::NOT_FOUND);
    }
    verify_request_async(&state, &headers).await?;
    let cfg = state
        .handoff_cfg
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    Ok(Json(cfg))
}

async fn admin_handoff_config_update_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(patch): Json<HandoffConfigPatch>,
) -> Result<Json<HandoffConfig>, (StatusCode, String)> {
    if state.mode != ListenerMode::Loopback {
        return Err((StatusCode::NOT_FOUND, "loopback only".into()));
    }
    verify_request_async(&state, &headers)
        .await
        .map_err(|s| (s, "unauthorized".into()))?;
    let (updated, is_switched) = {
        let mut guard = state.handoff_cfg.lock().unwrap_or_else(|e| e.into_inner());
        let was_on = guard.open_reply_enabled;
        guard.apply(patch);
        (guard.clone(), guard.open_reply_enabled != was_on)
    };
    save_handoff_config(&state.paths, &updated)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    if is_switched {
        state.replies.sync_plugins().await;
    }
    Ok(Json(updated))
}

async fn admin_file_preview_config_get_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<FilePreviewConfig>, StatusCode> {
    if state.mode != ListenerMode::Loopback {
        return Err(StatusCode::NOT_FOUND);
    }
    verify_request_async(&state, &headers).await?;
    let cfg = state
        .file_preview_cfg
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    Ok(Json(cfg))
}

async fn admin_file_preview_config_update_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(cfg): Json<FilePreviewConfig>,
) -> Result<Json<FilePreviewConfig>, (StatusCode, String)> {
    if state.mode != ListenerMode::Loopback {
        return Err((StatusCode::NOT_FOUND, "loopback only".into()));
    }
    verify_request_async(&state, &headers)
        .await
        .map_err(|s| (s, "unauthorized".into()))?;
    save_file_preview_config(&state.paths.file_preview_config_path(), &cfg)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    {
        let mut guard = state
            .file_preview_cfg
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *guard = cfg.clone();
    }
    Ok(Json(cfg))
}

async fn session_file_preview_handler(
    State(state): State<AppState>,
    AxumPath(session_key): AxumPath<String>,
    headers: HeaderMap,
    Json(req): Json<FilePreviewRequest>,
) -> Result<Json<FilePreviewResponse>, StatusCode> {
    let authed_device = verify_request_async(&state, &headers).await?;
    let exists = state
        .engine
        .get_local_session(session_key.clone())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .is_some();
    if !exists {
        return Err(StatusCode::NOT_FOUND);
    }
    let is_remote = authed_device.is_some() || state.mode == ListenerMode::RemoteTls;
    let resolved = state
        .engine
        .resolve_session_file_path(&session_key, &req.path)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let cfg = state
        .file_preview_cfg
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let resp = state
        .file_preview_svc
        .preview(&cfg, is_remote, resolved, &req)
        .await;
    Ok(Json(resp))
}

async fn handoff_launch_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<HandoffLaunchRequest>,
) -> Result<Json<HandoffLaunchResponse>, (StatusCode, String)> {
    let authed_device = verify_request_async(&state, &headers)
        .await
        .map_err(|s| (s, "unauthorized".into()))?;
    let cfg = state
        .handoff_cfg
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    if state.mode == ListenerMode::RemoteTls {
        let dev_id = authed_device
            .ok_or_else(|| (StatusCode::UNAUTHORIZED, "device token required".into()))?;
        if !cfg.can_device_launch_plan(&dev_id) {
            return Err((
                StatusCode::FORBIDDEN,
                "remote Plan-Mode handoff is not enabled for this device".into(),
            ));
        }
    }

    let sess = state
        .engine
        .get_local_session(req.session_key.clone())
        .await
        .ok()
        .flatten()
        .ok_or_else(|| (StatusCode::NOT_FOUND, "session not found".into()))?;
    let repo_raw = sess
        .project_root
        .as_deref()
        .or(sess.cwd.as_deref())
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "session has no workspace directory".into()))?;
    let repo_root = if state.mode == ListenerMode::RemoteTls {
        validate_plan_handoff_repo(&cfg, repo_raw)
            .map_err(|e| (StatusCode::FORBIDDEN, e.to_string()))?
    } else {
        std::fs::canonicalize(Path::new(repo_raw))
            .map_err(|_| (StatusCode::BAD_REQUEST, "workspace directory not found".into()))?
    };

    let handoff_resp = build_handoff_response(
        &state.engine,
        &state.db_path,
        &state.home_dir,
        Some(&sess.session_key),
        Some(req.target_agent),
    )
    .await
    .map_err(|code| (code, "failed to synthesize handoff brief".into()))?;
    let brief = handoff_resp.brief_markdown;
    let paths = state.paths.clone();
    let target = req.target_agent;
    let (launched, brief_path) = tokio::task::spawn_blocking(move || {
        spawn_plan_mode_handoff(&paths, target, &repo_root, &brief)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| {
        let msg = e.to_string();
        let status = if msg.contains(crate::handoff::HANDOFF_CAPACITY_ERROR_PREFIX) {
            StatusCode::TOO_MANY_REQUESTS
        } else {
            StatusCode::BAD_REQUEST
        };
        (status, msg)
    })?;

    Ok(Json(HandoffLaunchResponse {
        ok: true,
        target_agent: target,
        launched,
        brief_path: brief_path.to_string_lossy().into_owned(),
    }))
}

async fn admin_open_reply_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if state.mode != ListenerMode::Loopback {
        return Err(StatusCode::NOT_FOUND);
    }
    verify_request_async(&state, &headers).await?;
    let (enabled, agents) = state.replies.agents().await;
    Ok(Json(serde_json::json!({"enabled": enabled, "agents": agents})))
}

async fn session_reply_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<SessionReplyRequest>,
) -> Result<Json<SessionReplyResponse>, Refusal> {
    let authed_device = verify_request_async(&state, &headers)
        .await
        .map_err(|s| (s, "unauthorized".into()))?;
    let caller = match (state.mode, authed_device) {
        (ListenerMode::Loopback, _) => Caller::Computer,
        (ListenerMode::RemoteTls, Some(device)) => Caller::Phone(device),
        (ListenerMode::RemoteTls, None) => {
            return Err((StatusCode::UNAUTHORIZED, "device token required".into()).into())
        }
    };
    let done = state
        .replies
        .reply(&caller, &req.session_key, &req.text)
        .await
        .map_err(|e| {
            let code = phone_error::code_of(&e);
            Refusal {
                status: reply_status(code),
                code: Some(code),
                message: e.to_string(),
            }
        })?;
    Ok(Json(SessionReplyResponse {
        ok: true,
        agent: done.agent,
        launched: done.launched,
        delivery: done.delivery,
    }))
}

fn reply_status(code: &str) -> StatusCode {
    match code {
        phone_error::NOT_ALLOWED | phone_error::FOLDER_NOT_ALLOWED => StatusCode::FORBIDDEN,
        phone_error::SESSION_NOT_FOUND => StatusCode::NOT_FOUND,
        // Apps before 1.1.0 read every 409 as "works again, send a note", so nothing else gets it.
        phone_error::SESSION_ACTIVE | phone_error::REPLY_UNCONFIRMED => StatusCode::CONFLICT,
        phone_error::TOO_BUSY => StatusCode::TOO_MANY_REQUESTS,
        _ => StatusCode::BAD_REQUEST,
    }
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/v1/health", get(health_handler))
        .route("/v1/sessions", get(sessions_handler))
        .route("/v1/history", get(history_handler))
        .route("/v1/sessions/{session_key}", get(single_session_handler))
        .route(
            "/v1/sessions/{session_key}/events",
            get(session_events_handler),
        )
        .route(
            "/v1/sessions/{session_key}/file-preview",
            post(session_file_preview_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/runs/event",
            post(run_event_body_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/runs/{run_id}/event",
            post(run_event_by_id_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route("/v1/events", get(global_events_handler))
        .route("/v1/stream", get(stream_handler))
        .route("/v1/a2ui/stream", get(a2ui_stream_handler))
        .route("/v1/a2ui/surfaces/{surface_id}", get(a2ui_surface_handler))
        .route(
            "/v1/a2ui/action",
            post(a2ui_action_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route("/v1/handoff", get(remote_handoff_handler))
        .route("/v1/digest", get(catch_up_digest_handler))
        .route(
            "/v1/gate/decide",
            post(gate_decide_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/gate/extend",
            post(gate_extend_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/gate/rules/revoke",
            post(gate_rules_revoke_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/steering/enqueue",
            post(steering_enqueue_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/steering/cancel",
            post(steering_cancel_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/steering/brake",
            post(steering_brake_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/inbox/upload",
            post(inbox_upload_handler).layer(DefaultBodyLimit::max(MAX_INBOX_POST_BODY_BYTES)),
        )
        .route("/v1/inbox/list", get(inbox_list_handler))
        .route(
            "/v1/handoff/launch",
            post(handoff_launch_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/session/reply",
            post(session_reply_handler).layer(DefaultBodyLimit::max(MAX_REPLY_BODY_BYTES)),
        )
        .route("/v1/admin/pair/start", post(admin_pair_start_handler))
        .route("/v1/admin/pair/status", get(admin_pair_status_handler))
        .route("/v1/admin/setup-status", get(admin_setup_status_handler))
        .route("/v1/admin/handoff", get(admin_handoff_handler))
        .route("/v1/admin/teleport", get(admin_teleport_handler))
        .route(
            "/v1/admin/host-power",
            get(admin_host_power_get_handler)
                .put(admin_host_power_put_handler)
                .post(admin_host_power_put_handler)
                .layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/admin/gate",
            get(admin_gate_status_handler)
                .post(admin_gate_update_handler)
                .layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/admin/steering",
            get(admin_steering_status_handler)
                .post(admin_steering_update_handler)
                .layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/admin/channel/pop",
            post(admin_channel_pop_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/admin/handoff-config",
            get(admin_handoff_config_get_handler)
                .post(admin_handoff_config_update_handler)
                .layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route("/v1/admin/open-reply", get(admin_open_reply_handler))
        .route(
            "/v1/admin/file-preview",
            get(admin_file_preview_config_get_handler)
                .post(admin_file_preview_config_update_handler)
                .layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/admin/hooks/sync",
            post(admin_hooks_sync_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/admin/bridge/config",
            post(admin_bridge_config_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route("/v1/admin/devices", get(admin_devices_list_handler))
        .route(
            "/v1/admin/devices/{device_id}/revoke",
            post(admin_devices_revoke_handler),
        )
        .route("/v1/admin/apns/status", get(admin_apns_status_handler))
        .route("/v1/admin/apns/test", post(admin_apns_test_handler))
        .route(
            "/v1/admin/relay",
            get(admin_relay_status_handler)
                .post(admin_relay_update_handler)
                .layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route("/v1/admin/relay/rotate", post(admin_relay_rotate_handler))
        .route(
            "/v1/admin/cloud",
            put(admin_cloud_update_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/devices/push-tokens",
            post(register_push_tokens_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/pair/exchange",
            post(pair_exchange_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .with_state(state)
}

/// Remote TLS router: NEVER exposes `/v1/admin/*` and authenticates strictly via per-device tokens.
pub fn build_remote_router(state: AppState) -> Router {
    Router::new()
        .route("/v1/health", get(health_handler))
        .route("/v1/sessions", get(sessions_handler))
        .route("/v1/history", get(history_handler))
        .route("/v1/sessions/{session_key}", get(single_session_handler))
        .route(
            "/v1/sessions/{session_key}/events",
            get(session_events_handler),
        )
        .route(
            "/v1/sessions/{session_key}/file-preview",
            post(session_file_preview_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route("/v1/a2ui/stream", get(a2ui_stream_handler))
        .route("/v1/a2ui/surfaces/{surface_id}", get(a2ui_surface_handler))
        .route(
            "/v1/a2ui/action",
            post(a2ui_action_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route("/v1/handoff", get(remote_handoff_handler))
        .route("/v1/digest", get(catch_up_digest_handler))
        .route(
            "/v1/gate/decide",
            post(gate_decide_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/gate/extend",
            post(gate_extend_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/gate/rules/revoke",
            post(gate_rules_revoke_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/steering/enqueue",
            post(steering_enqueue_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/steering/cancel",
            post(steering_cancel_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/steering/brake",
            post(steering_brake_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/inbox/upload",
            post(inbox_upload_handler).layer(DefaultBodyLimit::max(MAX_INBOX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/handoff/launch",
            post(handoff_launch_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/session/reply",
            post(session_reply_handler).layer(DefaultBodyLimit::max(MAX_REPLY_BODY_BYTES)),
        )
        .route(
            "/v1/devices/push-tokens",
            post(register_push_tokens_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .route(
            "/v1/pair/exchange",
            post(pair_exchange_handler).layer(DefaultBodyLimit::max(MAX_POST_BODY_BYTES)),
        )
        .with_state(state)
}

fn bind_uds_listener(socket_path: &Path) -> Result<UnixListener> {
    HerdallPaths::validate_socket_path_len(socket_path)?;
    if socket_path.symlink_metadata().is_ok() {
        std::fs::remove_file(socket_path)
            .with_context(|| format!("failed to remove stale socket {}", socket_path.display()))?;
    }
    let listener = UnixListener::bind(socket_path)
        .with_context(|| format!("failed to bind UDS at {}", socket_path.display()))?;
    if let Err(e) = std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o600)) {
        let _ = std::fs::remove_file(socket_path);
        return Err(e.into());
    }
    Ok(listener)
}

struct StartupSocketGuard {
    path: PathBuf,
    armed: bool,
}

impl StartupSocketGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }
    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for StartupSocketGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

type UdsVersionCtx = (
    Arc<crate::hooks::claude_version::ClaudeVersionWatcher>,
    PathBuf,
    HerdallPaths,
    Arc<crate::codex_turn_errors::CodexTurnErrorWatch>,
);

#[derive(Clone)]
struct UdsBrokers {
    gate: Arc<GateBroker>,
    steering: Arc<SteeringBroker>,
    replies: OpenReplies,
}

async fn handle_uds_connection(
    stream: UnixStream,
    engine: SessionEngine,
    brokers: UdsBrokers,
    version_ctx: UdsVersionCtx,
    permit: tokio::sync::OwnedSemaphorePermit,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let UdsBrokers {
        gate,
        steering,
        replies,
    } = brokers;
    let (read_half, mut write_half) = stream.into_split();
    let limited = read_half.take(MAX_UDS_LINE_BYTES as u64);
    let mut reader = BufReader::new(limited);
    let mut line = String::new();

    match tokio::time::timeout(UDS_READ_TIMEOUT, reader.read_line(&mut line)).await {
        Ok(Ok(0)) => return,
        Ok(Ok(_)) => {}
        Ok(Err(e)) => {
            debug!("UDS read error: {e}");
            return;
        }
        Err(_) => {
            debug!("UDS read timed out after {:?}", UDS_READ_TIMEOUT);
            return;
        }
    }

    let req: UdsRequest = match serde_json::from_str(line.trim()) {
        Ok(r) => r,
        Err(e) => {
            warn!("dropping malformed UDS request: {e}");
            return;
        }
    };

    match req {
        UdsRequest::Ping => {
            let _ = write_half.write_all(b"{\"ok\":true}\n").await;
            let _ = write_half.flush().await;
        }
        UdsRequest::Hook(envelope) => {
            replies.observe_hook(&envelope);
            let (watcher, home, paths, codex_errors) = version_ctx;
            if envelope.agent == AgentKind::Claude {
                if let Some(raw) = envelope.payload.get("version").and_then(serde_json::Value::as_str) {
                    if let Some(v) = watcher.note(raw) {
                        let home = home.clone();
                        tokio::task::spawn_blocking(move || {
                            crate::hooks::claude_version::observe_and_resync(&home, &paths, v);
                        });
                    }
                }
            }
            // Codex API-error endings: a failed model request schedules one rollout read; a
            // session that ends with one pending reads it now, so its ending lands first.
            let codex_check = codex_errors.observe(&envelope);
            if let crate::codex_turn_errors::WatchAction::CheckNow(request) = &codex_check {
                crate::codex_turn_errors::check_now(&engine, &home, request.clone()).await;
            }
            // Ingest first so the fold clears the waiting state; the cancelled gate's wait loop
            // then only records the fallback.
            let host_answer = host_answer_scope(&envelope);
            if let Err(e) = engine.ingest(envelope).await {
                warn!("failed to enqueue hook envelope: {e}");
            }
            if let crate::codex_turn_errors::WatchAction::Schedule {
                session_key,
                generation,
            } = codex_check
            {
                tokio::spawn(crate::codex_turn_errors::run_scheduled_check(
                    codex_errors,
                    engine.clone(),
                    home,
                    session_key,
                    generation,
                    crate::codex_turn_errors::CHECK_DELAY,
                ));
            }
            if let Some(scope) = host_answer {
                let n = gate.cancel_for_session_event(&scope.event(), scope.reason);
                if n > 0 {
                    debug!("cancelled {n} gate(s) as {:?} for {}", scope.reason, scope.session_key);
                }
            }
        }
        UdsRequest::ReplyChannel { agent } => {
            // Open as long as the agent's session: it has its own limit, not a hook's place.
            drop(permit);
            let mut reader = reader;
            reader.get_mut().set_limit(u64::MAX);
            crate::open_reply::channel::serve(replies, agent, reader, write_half, shutdown_rx).await;
        }
        UdsRequest::PollSteering(poll) => {
            let reply = if steering.config().enabled {
                let session_key = crate::protocol::make_session_key(poll.agent, &poll.session_id);
                let now_ms = Utc::now().timestamp_millis();
                let (action, st_opt) = steering.poll_for_hook(
                    poll.agent,
                    &poll.event_hint,
                    &session_key,
                    poll.continuation_active,
                    now_ms,
                );
                if let Some(st) = st_opt {
                    let _ = engine
                        .set_steering_state(
                            session_key,
                            st.pending_count,
                            st.brake_pending,
                            st.last_delivered_at_ms,
                            now_ms,
                        )
                        .await;
                }
                let action_kind = match &action {
                    SteeringAction::None => None,
                    SteeringAction::Brake { .. } => Some("brake".to_string()),
                    SteeringAction::DeliverNote { mode, .. } => Some(mode.as_str().to_string()),
                };
                crate::protocol::UdsSteeringReply {
                    stdout: format_steering_hook_stdout(poll.agent, &poll.event_hint, &action),
                    action_kind,
                }
            } else {
                crate::protocol::UdsSteeringReply {
                    stdout: None,
                    action_kind: None,
                }
            };
            let mut out = serde_json::to_vec(&reply).unwrap_or_default();
            out.push(b'\n');
            let _ = write_half.write_all(&out).await;
            let _ = write_half.flush().await;
        }
        UdsRequest::Gate(envelope) => {
            // Release the fast-path UDS permit immediately so long-waiting gates never starve `herdall emit`.
            drop(permit);

            if !crate::gate::is_supported_gate_event(envelope.agent, &envelope.event_hint) {
                write_uds_json_line(&mut write_half, &GateWireReply::defer()).await;
                return;
            }

            // Record the event in SessionEngine first (avoids duplicate emit hook).
            // For agents whose passive PreToolUse adapter intentionally ignores non-question tools
            // (e.g. Antigravity `run_command`/`write_to_file`), fall back to looking up or bootstrapping
            // the session by `conversationId`/`sessionId` so opt-in Gate still works end-to-end.
            let ingested = match engine.ingest_and_wait(envelope.clone()).await {
                Ok(Some(snap)) => snap,
                Ok(None) => {
                    let fallback_sid = envelope.payload.as_object().and_then(|o| {
                        ["conversationId", "sessionId", "session_id", "conversation_id"]
                            .iter()
                            .find_map(|k| {
                                o.get(*k)
                                    .and_then(|v| v.as_str())
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_string)
                            })
                    });
                    let Some(sid) = fallback_sid else {
                        write_uds_json_line(&mut write_half, &GateWireReply::defer()).await;
                        return;
                    };
                    let sk = crate::protocol::make_session_key(envelope.agent, &sid);
                    if let Ok(Some(existing)) = engine.get_local_session(sk).await {
                        existing
                    } else {
                        let mut boot = envelope.clone();
                        boot.event_hint = "SessionStart".to_string();
                        if let Some(obj) = boot.payload.as_object_mut() {
                            obj.insert("hookEventName".into(), serde_json::Value::String("SessionStart".into()));
                            obj.insert("hook_event_name".into(), serde_json::Value::String("SessionStart".into()));
                        }
                        match engine.ingest_and_wait(boot).await {
                            Ok(Some(snap)) => snap,
                            _ => {
                                write_uds_json_line(&mut write_half, &GateWireReply::defer()).await;
                                return;
                            }
                        }
                    }
                }
                Err(_) => {
                    write_uds_json_line(&mut write_half, &GateWireReply::defer()).await;
                    return;
                }
            };

            let (tool_name, tool_input) = crate::gate::gate_tool_fields(
                envelope.agent,
                &envelope.event_hint,
                &envelope.payload,
            );
            let tool_input = tool_input.as_deref();
            let cwd = envelope
                .payload
                .as_object()
                .and_then(|o| o.get("cwd"))
                .and_then(|v| v.as_str())
                .or(ingested.cwd.as_deref());
            let now_ms = Utc::now().timestamp_millis();

            // If Safe Brake is armed on a pre-tool gate hook (e.g. Cline/Codex/Gemini/Antigravity),
            // honor the user's Pause Turn immediately as a Deny with the brake reason.
            if steering.config().enabled
                && crate::steering::hook_supports_brake(envelope.agent, &envelope.event_hint)
                && steering.peek_state(&ingested.session_key, now_ms).brake_pending
            {
                let (action, st_opt) = steering.poll_for_hook(
                    envelope.agent,
                    &envelope.event_hint,
                    &ingested.session_key,
                    false,
                    now_ms,
                );
                if let Some(st) = st_opt {
                    let _ = engine
                        .set_steering_state(
                            ingested.session_key.clone(),
                            st.pending_count,
                            st.brake_pending,
                            st.last_delivered_at_ms,
                            now_ms,
                        )
                        .await;
                }
                if let SteeringAction::Brake { reason } = action {
                    let deny = GateWireReply {
                        decision: GateDecision::Deny,
                        reason: Some(reason),
                        answers: None,
                        original_questions: None,
                        hook_event_name: None,
                    };
                    write_uds_json_line(&mut write_half, &deny).await;
                    ingest_gemini_denied_tool(&engine, &envelope).await;
                    return;
                }
            }

            // A lease is only offered when the gate hook the agent runs outlives it; an older
            // install would be killed by the agent at its old timeout right after an extend. A
            // Codex session keeps the handlers it loaded at start, so its install must also
            // predate the session (`codex_session_gate_lease_ready`).
            let lease_capable = envelope.gate_lease
                && crate::gate::is_lease_capable_agent(envelope.agent)
                && {
                    let home = version_ctx.1.clone();
                    let agent = envelope.agent;
                    let session_id = payload_session_id(&envelope.payload).unwrap_or_default();
                    tokio::task::spawn_blocking(move || match agent {
                        AgentKind::Claude => {
                            crate::hooks::claude_version::claude_gate_lease_ready(&home)
                        }
                        AgentKind::Codex => crate::hooks::codex_hooks::codex_session_gate_lease_ready(
                            &home,
                            &session_id,
                        ),
                        _ => false,
                    })
                    .await
                    .unwrap_or(false)
                };
            let register_ctx = crate::gate::GateRegisterContext {
                origin_session_key: payload_session_id(&envelope.payload)
                    .map(|sid| crate::protocol::make_session_key(envelope.agent, &sid)),
                agent_id: envelope
                    .payload
                    .get("agent_id")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                lease_capable,
                origin_request_id: crate::gate::gate_origin_request_id(
                    envelope.agent,
                    &envelope.payload,
                ),
            };
            let (info, mut decision_rx, mut deadline_rx) = match gate.register_or_auto_allow_with(
                ingested.session_key.clone(),
                envelope.agent,
                tool_name,
                tool_input,
                cwd,
                now_ms,
                register_ctx,
            ) {
                Ok(crate::gate::GateRegisterOutcome::AutoAllowed { .. }) => {
                    let _ = engine
                        .set_waiting_gate(ingested.session_key, None, None, true, now_ms)
                        .await;
                    write_uds_json_line(&mut write_half, &GateWireReply::allow()).await;
                    return;
                }
                Ok(crate::gate::GateRegisterOutcome::Pending(info, rx, deadline)) => {
                    (*info, rx, deadline)
                }
                Err(_) => {
                    write_uds_json_line(&mut write_half, &GateWireReply::defer()).await;
                    return;
                }
            };

            let gate_id = info.gate_id.clone();
            let session_key = ingested.session_key.clone();
            let lease_capable = info.max_expires_at_ms.is_some();
            let gate_turn_seq = engine
                .set_waiting_gate(session_key.clone(), Some(info), None, false, now_ms)
                .await
                .ok()
                .flatten()
                .map(|snap| snap.turn_seq);

            // Keep underlying read_half open to detect peer EOF (e.g., user answered in terminal).
            let mut raw_read = reader.into_inner().into_inner();
            let mut eof_buf = [0u8; 16];
            let mut deadline_ms = *deadline_rx.borrow_and_update();
            let mut deadline_open = true;
            let timer = tokio::time::sleep(gate_wait_duration(deadline_ms));
            tokio::pin!(timer);

            let outcome = loop {
                tokio::select! {
                    biased;
                    _ = shutdown_rx.changed() => {
                        let cancelled = gate.cancel(&gate_id, GateEndReason::DaemonShutdown).is_some();
                        break settle_cancelled_gate(
                            cancelled,
                            &mut decision_rx,
                            GateEndReason::DaemonShutdown,
                        )
                        .await;
                    }
                    res = &mut decision_rx => {
                        break res.unwrap_or_else(|_| GateOutcome {
                            reply: GateWireReply::defer(),
                            end_reason: None,
                        });
                    }
                    eof = raw_read.read(&mut eof_buf) => {
                        let reason = match eof {
                            Ok(0) | Err(_) => GateEndReason::TerminalEof,
                            Ok(_) => GateEndReason::UnexpectedPeerData,
                        };
                        let cancelled = gate.cancel(&gate_id, reason).is_some();
                        break settle_cancelled_gate(cancelled, &mut decision_rx, reason).await;
                    }
                    changed = deadline_rx.changed(), if deadline_open => {
                        if changed.is_err() {
                            // The broker dropped the entry; its decision arrives on decision_rx.
                            deadline_open = false;
                            continue;
                        }
                        let next = *deadline_rx.borrow_and_update();
                        if next == deadline_ms {
                            continue;
                        }
                        deadline_ms = next;
                        timer
                            .as_mut()
                            .reset(tokio::time::Instant::now() + gate_wait_duration(next));
                        if lease_capable {
                            let lease = GateLeaseLine { lease_until_ms: next };
                            write_uds_json_line(&mut write_half, &lease).await;
                        }
                        let _ = engine
                            .update_waiting_gate_expiry(session_key.clone(), gate_id.clone(), next)
                            .await;
                    }
                    _ = &mut timer => {
                        // The deadline check and the cancel are one step under the broker's lock,
                        // so an extend that lands after the deadline arm was polled wins over the
                        // stale timer. The timer waits for the newer deadline, and the deadline
                        // arm sends its lease line and snapshot update on the next iteration.
                        match gate.cancel_if_expired(&gate_id, deadline_ms, GateEndReason::Timeout) {
                            Err(extended_to) => {
                                timer
                                    .as_mut()
                                    .reset(tokio::time::Instant::now() + gate_wait_duration(extended_to));
                                continue;
                            }
                            Ok(cancelled) => {
                                break settle_cancelled_gate(
                                    cancelled,
                                    &mut decision_rx,
                                    GateEndReason::Timeout,
                                )
                                .await;
                            }
                        }
                    }
                }
            };
            let reply = outcome.reply;
            let ended_at_ms = Utc::now().timestamp_millis();
            if let Some(reason) = outcome.end_reason {
                debug!("gate {gate_id} ended without a decision: {}", reason.as_str());
                let fallback = crate::engine::GateFallbackUpdate {
                    reason: reason.fallback_reason().to_string(),
                    gate_turn_seq,
                };
                let _ = engine
                    .end_waiting_gate_with_fallback(session_key, gate_id, fallback, ended_at_ms)
                    .await;
            } else {
                let _ = engine
                    .set_waiting_gate(
                        session_key,
                        None,
                        Some(gate_id),
                        reply.decision != GateDecision::Defer,
                        ended_at_ms,
                    )
                    .await;
            }

            write_uds_json_line(&mut write_half, &reply).await;
            if reply.decision == GateDecision::Deny {
                ingest_gemini_denied_tool(&engine, &envelope).await;
            }
        }
    }
}

/// A denied Gemini BeforeTool never gets an AfterTool (`coreToolHookTriggers.js:76-85`), so the
/// gated tool span would stay open. Close it with a synthetic Gemini `AfterTool` that carries
/// `error: "denied via Herdall"` (a failed `ToolFinished` for that tool). Other agents report the
/// denial themselves.
async fn ingest_gemini_denied_tool(engine: &SessionEngine, envelope: &RawHookEnvelope) {
    if envelope.agent != AgentKind::Gemini || !envelope.event_hint.eq_ignore_ascii_case("BeforeTool") {
        return;
    }
    let Some(obj) = envelope.payload.as_object() else {
        return;
    };
    let mut payload = serde_json::Map::new();
    for key in ["session_id", "cwd", "tool_name", "tool_input"] {
        if let Some(v) = obj.get(key) {
            payload.insert(key.into(), v.clone());
        }
    }
    payload.insert("hook_event_name".into(), serde_json::Value::String("AfterTool".into()));
    payload.insert(
        "error".into(),
        serde_json::Value::String("denied via Herdall".into()),
    );
    let mut synthetic = envelope.clone();
    synthetic.event_hint = "AfterTool".into();
    synthetic.received_at_ms = Utc::now().timestamp_millis();
    synthetic.payload = serde_json::Value::Object(payload);
    synthetic.usage_hint = None;
    synthetic.outcome_detail = None;
    synthetic.gate_lease = false;
    let _ = engine.ingest(synthetic).await;
}

/// Write one JSON line to a hook connection. Errors are ignored: a vanished client is noticed by
/// the wait loop's EOF arm, and every client fails safe on a missing reply.
async fn write_uds_json_line<T: Serialize>(
    write_half: &mut tokio::net::unix::OwnedWriteHalf,
    value: &T,
) {
    let mut out = serde_json::to_vec(value).unwrap_or_default();
    out.push(b'\n');
    let _ = write_half.write_all(&out).await;
    let _ = write_half.flush().await;
}

/// The outcome of a gate the wait loop tried to cancel. When the broker had already resolved it
/// (a decide, or a host-answer cancel, on another task got there first), the real outcome is
/// waiting on the decision channel and wins over the loop's own defer.
async fn settle_cancelled_gate(
    cancelled_here: bool,
    decision_rx: &mut tokio::sync::oneshot::Receiver<GateOutcome>,
    reason: GateEndReason,
) -> GateOutcome {
    let own = GateOutcome {
        reply: GateWireReply::defer(),
        end_reason: Some(reason),
    };
    if cancelled_here {
        return own;
    }
    decision_rx.await.unwrap_or(own)
}

fn gate_wait_duration(deadline_ms: i64) -> Duration {
    Duration::from_millis((deadline_ms - Utc::now().timestamp_millis()).max(100) as u64)
}

/// Which pending gates a passive hook event shows were answered at the computer (Claude,
/// OpenCode) or left behind by a finished turn (Claude, Codex, OpenCode).
struct HostAnswerScope {
    session_key: String,
    agent_id: Option<String>,
    /// `Some` for tool-completion events (match that tool only); `None` cancels every gate of the
    /// session, or of the event's own thread when `thread_scoped`.
    tool_name: Option<String>,
    /// A Codex boundary: only the sending thread's gates (`agent_id` equal) are cleared.
    thread_scoped: bool,
    /// The completed call's input, only when the payload arrived uncompacted.
    tool_input: Option<serde_json::Value>,
    /// An OpenCode reply event's prompt id: only the gate registered with it is cancelled.
    request_id: Option<String>,
    emitted_at_ms: i64,
    /// `SessionEnded` when the session is over: nobody answered, and a late phone is told so.
    reason: GateEndReason,
}

impl HostAnswerScope {
    fn event(&self) -> crate::gate::HostAnswerEvent<'_> {
        crate::gate::HostAnswerEvent {
            session_key: &self.session_key,
            agent_id: self.agent_id.as_deref(),
            tool_name: self.tool_name.as_deref(),
            tool_input: self.tool_input.as_ref(),
            emitted_at_ms: self.emitted_at_ms,
            thread_scoped: self.thread_scoped,
            request_id: self.request_id.as_deref(),
        }
    }
}

/// Keys every uncompacted Claude tool-completion payload carries (`tool_response` on
/// `PostToolUse`, `permission_mode` on every hook of current Claude Code). The hook's over-budget
/// compaction (`emit::compact_parsed_payload`) drops `tool_response`, and older emitters also
/// dropped `permission_mode`; current ones keep it (approval posture) and instead mark the payload
/// with `emit::COMPACTED_MARKER_KEY`. One of these keys present and no marker means `tool_input`
/// is the call's real input, not a truncated summary of it.
const CLAUDE_UNCOMPACTED_MARKER_KEYS: [&str; 2] = ["tool_response", "permission_mode"];

/// Which gates a passive hook event clears (`host_answer_clears`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HostAnswerClear {
    /// A tool-completion event: that tool's gates of the same thread only.
    Tool,
    /// A turn or session boundary: every gate of the session.
    Session,
    /// A turn boundary of one thread: every gate of that thread (`agent_id` equal in both
    /// directions), none of a sibling thread's.
    Thread,
    /// A reply to one prompt, named by its id (`opencode_answered_request_id`): that prompt's
    /// gate only.
    Request,
}

/// Which hook events clear an agent's pending gates, and how far; `None` for anything else.
///
/// - Claude does not kill the gate hook when the user answers its terminal dialog, so the gate's
///   socket stays open and the phone keeps a stale card. A later hook event of the same session is
///   the only signal: a tool finishing means its permission was answered, and a turn or session
///   boundary means nothing in it is still waiting. Claude subagents run inside the main turn, so
///   its boundaries clear the whole session.
/// - Codex runs `PermissionRequest` before its own prompt and never alongside it, so a tool event
///   can never mean "answered on the host"; only the turn boundaries clear its gates. Every thread
///   of a Codex multi-agent session sends the root `session_id` (a `ThreadSpawn` subagent adds
///   its `agent_id`), so a boundary clears only its own thread's gates: the main thread's
///   `UserPromptSubmit`, `Stop` and `Interrupt` (main thread only) carry no `agent_id`, and a
///   subagent's `UserPromptSubmit` and `SubagentStop` carry its own. (Esc kills the gate hook
///   itself, which the gate sees as `TerminalEof`; `SessionEnd` releases them through the
///   ended-session path, recorded as `session_ended`.)
/// - OpenCode's plugin gate does not block OpenCode, whose own prompt stays live meanwhile (OC4,
///   spike 0.6), and every reply event names the prompt it answered: V1 `permission.replied`,
///   `question.replied` and `question.rejected` by `properties.requestID`, V2 `permission.replied`
///   by `requestID` and `form.replied`/`form.cancelled` by `properties.id`. So a reply clears that
///   prompt's gate only, and a turn ending clears the session's: V1 `session.idle` and
///   `session.error`, V2 (which has neither) `session.execution.succeeded|failed|interrupted`.
///   Subagents are child sessions with their own ids, so the session rule is never too wide.
fn host_answer_clears(agent: AgentKind, event: &str) -> Option<HostAnswerClear> {
    match (agent, event) {
        (AgentKind::Claude, "PostToolUse" | "PostToolUseFailure") => Some(HostAnswerClear::Tool),
        (
            AgentKind::Claude,
            "UserPromptSubmit" | "Stop" | "StopFailure" | "Interrupt" | "SessionEnd",
        ) => Some(HostAnswerClear::Session),
        (AgentKind::Codex, "UserPromptSubmit" | "Stop" | "Interrupt" | "SubagentStop") => {
            Some(HostAnswerClear::Thread)
        }
        (
            AgentKind::Opencode,
            "permission.replied" | "question.replied" | "question.rejected" | "form.replied"
            | "form.cancelled",
        ) => Some(HostAnswerClear::Request),
        (
            AgentKind::Opencode,
            "session.idle"
            | "session.error"
            | "session.execution.succeeded"
            | "session.execution.failed"
            | "session.execution.interrupted",
        ) => Some(HostAnswerClear::Session),
        _ => None,
    }
}

/// The gates a passive hook event clears, per `host_answer_clears`.
fn host_answer_scope(envelope: &RawHookEnvelope) -> Option<HostAnswerScope> {
    let clear = host_answer_clears(envelope.agent, envelope.event_hint.as_str())?;
    let tool_scoped = clear == HostAnswerClear::Tool;
    let session_id = payload_session_id(&envelope.payload)?;
    let str_field = |key: &str| {
        envelope
            .payload
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let tool_name = if tool_scoped {
        // Without a tool name there is nothing to match safely; leave the gate to its timer.
        Some(str_field("tool_name")?)
    } else {
        None
    };
    let request_id = if clear == HostAnswerClear::Request {
        // Without the id there is nothing to match safely; the turn ending clears the gate.
        Some(opencode_answered_request_id(envelope.event_hint.as_str(), &envelope.payload)?)
    } else {
        None
    };
    // An intact input tells parallel calls of the same tool apart; a compacted one cannot, so the
    // match then falls back to the tool name alone.
    let tool_input = if tool_scoped
        && envelope.payload.get(crate::emit::COMPACTED_MARKER_KEY).is_none()
        && CLAUDE_UNCOMPACTED_MARKER_KEYS
            .iter()
            .any(|k| envelope.payload.get(*k).is_some())
    {
        envelope.payload.get("tool_input").cloned()
    } else {
        None
    };
    Some(HostAnswerScope {
        session_key: crate::protocol::make_session_key(envelope.agent, &session_id),
        agent_id: str_field("agent_id"),
        tool_name,
        thread_scoped: clear == HostAnswerClear::Thread,
        tool_input,
        request_id,
        emitted_at_ms: envelope.received_at_ms,
        reason: if envelope.event_hint == "SessionEnd" {
            GateEndReason::SessionEnded
        } else {
            GateEndReason::AnsweredOnHost
        },
    })
}

/// The prompt id an OpenCode reply event names: `properties.id` on the V2 form events
/// (`form.replied {id, sessionID, answer}`, `form.cancelled {id, sessionID}`), else
/// `properties.requestID` (`permission.replied`, V1 `question.replied|rejected`).
fn opencode_answered_request_id(event: &str, payload: &serde_json::Value) -> Option<String> {
    let key = if event.starts_with("form.") { "id" } else { "requestID" };
    payload
        .get("properties")?
        .get(key)?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// The raw session id a hook payload carries, under any supported agent's key: a top-level key,
/// else the `properties.sessionID` of an OpenCode plugin body (`{event_type, properties}`).
fn payload_session_id(payload: &serde_json::Value) -> Option<String> {
    let obj = payload.as_object()?;
    let pick = |v: Option<&serde_json::Value>| {
        v.and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    ["session_id", "sessionId", "conversationId", "conversation_id"]
        .iter()
        .find_map(|k| pick(obj.get(*k)))
        .or_else(|| pick(obj.get("properties").and_then(|p| p.get("sessionID"))))
}

pub struct RunningServer {
    pub http_addr: SocketAddr,
    pub tls_addr: Option<SocketAddr>,
    pub tls_fingerprint: Option<String>,
    pub daemon_epoch: String,
    pub shutdown_tx: oneshot::Sender<()>,
    pub join_handle: tokio::task::JoinHandle<Result<()>>,
    #[cfg(test)]
    pub(crate) gate: Arc<GateBroker>,
}

/// `machine` is set on a cloud machine: it is no computer to pair with, it only writes its sessions
/// to the cloud board and alerts the phones that are registered there.
pub async fn start_daemon_server(
    paths: HerdallPaths,
    port: u16,
    machine: Option<MachineLink>,
) -> Result<RunningServer> {
    let home_dir = std::env::var("HOME")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| paths.root.parent().unwrap_or(&paths.root).to_path_buf());
    start_server(paths, home_dir, port, machine).await
}

pub async fn start_daemon_server_with_home(
    paths: HerdallPaths,
    home_dir: PathBuf,
    port: u16,
) -> Result<RunningServer> {
    start_server(paths, home_dir, port, None).await
}

async fn start_server(
    paths: HerdallPaths,
    home_dir: PathBuf,
    port: u16,
    machine: Option<MachineLink>,
) -> Result<RunningServer> {
    let publisher_board = machine.as_ref().map(MachineLink::publisher).transpose()?;
    paths.ensure_dirs()?;
    // 1. Acquire single-instance flock BEFORE touching UDS, TCP, or SQLite.
    let daemon_lock: DaemonLock = match machine {
        Some(_) => crate::cloud::start::acquire_lock(&paths).await?,
        None => paths.acquire_daemon_lock()?,
    };

    // 2. Prepare auth token, SQLite writer, and actor before exposing sockets.
    let auth_token = paths.load_or_create_token()?;
    let db_path = paths.db_path();
    let writer_store = SqliteStore::open_writer(&db_path)?;
    let engine = SessionEngine::start_with_quotas_path(writer_store, Some(paths.quotas_path()))?;
    let daemon_epoch = engine.daemon_epoch().to_string();

    // 3. Bind UDS + loopback TCP with automatic socket cleanup on any startup error.
    let socket_path = paths.socket_path();
    let uds_listener = bind_uds_listener(&socket_path)?;
    let mut sock_guard = StartupSocketGuard::new(socket_path.clone());
    if machine.is_none() {
        crate::cloud::start::unmark_cloud_machine(&paths);
    }
    let tcp_listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], port)))
        .await
        .with_context(|| format!("failed to bind HTTP server on 127.0.0.1:{port}"))?;
    let http_addr = tcp_listener.local_addr()?;

    // 4. Always load/create persistent TLS identity so `fp` is available for Relay-only pairing too,
    //    and optionally bind the LAN/Tailscale Remote TLS Bridge (`~/.herdall/bridge.json`).
    let endpoints = detect_host_endpoints();
    let host_name = match machine {
        Some(_) => "Cloud".to_string(),
        None => detect_display_name(),
    };
    let identity = load_or_create_tls_identity(&paths, &endpoints)?;
    let fp_b64 = identity.fingerprint_sha256_b64url.clone();
    let fp_short = short_fingerprint_hex(&identity.cert_der);
    let tls_fingerprint = Some(fp_b64.clone());

    let bridge_cfg = load_bridge_config(&paths)?;
    let (tls_setup, tls_addr) = if bridge_cfg.enabled && machine.is_none() {
        let bind_target = format!("{}:{}", bridge_cfg.bind_addr, bridge_cfg.tls_port);
        let tls_listener = TcpListener::bind(&bind_target)
            .await
            .with_context(|| format!("failed to bind remote TLS bridge on {bind_target}"))?;
        let bound_addr = tls_listener.local_addr()?;
        let bonjour = if bridge_cfg.advertise_mdns {
            Some(BonjourAdvertiser::start(
                &host_name,
                bound_addr.port(),
                &fp_short,
            ))
        } else {
            None
        };
        (
            Some((tls_listener, TlsAcceptor::from(identity.server_config), bonjour)),
            Some(bound_addr),
        )
    } else {
        (None, None)
    };

    // 4b. Load or initialize Remote E2EE Relay config (`~/.herdall/relay.json`, 0600).
    let relay_cfg = match &machine {
        // The relay takes the write token as a room secret, so phones can allow alerts from here.
        Some(link) => RelayConfig {
            enabled: true,
            url: link.relay_url.clone(),
            host_secret: link.publish_token()?,
            push_privacy_mode: false,
        },
        None => load_or_init_relay_config(&paths)?,
    };
    let cloud_cfg = load_config(&paths).unwrap_or_else(|e| {
        warn!("cloud sessions are not shown: {e:#}");
        None
    });
    let cloud = CloudHandle::new(paths.clone(), cloud_cfg);
    let relay_handle = RelayHandle::new(paths.clone(), relay_cfg);

    // Run one initial retention prune cleanly through the actor.
    let _ = engine
        .prune_expired(Utc::now().timestamp_millis(), EVENT_TTL_MS, SESSION_TTL_MS)
        .await;

    // 5. Write runtime.json metadata (0600).
    let meta = RuntimeMeta {
        pid: std::process::id(),
        port: http_addr.port(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        daemon_epoch: daemon_epoch.clone(),
        tls_port: tls_addr.map(|a| a.port()),
        tls_fingerprint: tls_fingerprint.clone(),
    };
    if let Err(e) = paths.write_runtime_meta(&meta) {
        warn!("failed to write runtime.json: {e}");
    }

    let (stop_watch_tx, stop_watch_rx) = watch::channel(false);
    let pairing = PairingManager::new();
    let sse_clients = Arc::new(AtomicUsize::new(0));
    let started_at = Instant::now();
    let gate_broker = Arc::new(GateBroker::new(paths.clone(), daemon_epoch.clone()));
    let apns = Arc::new(
        ApnsDispatcher::from_paths_with_relay(
            &paths,
            db_path.clone(),
            host_name.clone(),
            relay_handle.subscribe(),
        )
        .with_gate(gate_broker.clone()),
    );
    #[cfg(test)]
    let gate_for_test = gate_broker.clone();
    let steering_broker = Arc::new(SteeringBroker::from_paths(paths.clone()));
    let inbox_manager = Arc::new(InboxManager::new(paths.clone()));
    let _ = inbox_manager.prune_expired(Utc::now().timestamp_millis());
    let handoff_cfg = Arc::new(std::sync::Mutex::new(load_handoff_config(&paths)));
    let file_preview_cfg = Arc::new(std::sync::Mutex::new(load_file_preview_config(
        &paths.file_preview_config_path(),
    )));
    let file_preview_svc = Arc::new(FilePreviewService::with_home_dir(Some(home_dir.clone())));

    // Claude Code version awareness: versioned hook events are only kept for a Claude Code that
    // accepts them. Probe once at startup (only when Claude hooks are installed) and re-sync if
    // the allowed event set changed or the gate hooks predate the renewable lease timeout;
    // statusLine-observed versions are handled on the UDS path.
    let claude_versions = Arc::new(crate::hooks::claude_version::ClaudeVersionWatcher::new(
        crate::hooks::claude_version::load_stored_version(&paths),
    ));
    {
        let probe_home = home_dir.clone();
        let probe_paths = paths.clone();
        tokio::task::spawn_blocking(move || {
            if !crate::hooks::claude_version::claude_hooks_installed(&probe_home) {
                return;
            }
            // Upgrades only swap the binary: re-write gate hooks still on the pre-lease timeout.
            crate::hooks::claude_version::resync_if_gate_lease_stale(&probe_home, &probe_paths);
            if let Some(v) = crate::hooks::claude_version::probe_installed_version(&probe_home) {
                crate::hooks::claude_version::observe_and_resync(&probe_home, &probe_paths, v);
            }
        });
    }
    let uds_version_ctx = (
        claude_versions,
        home_dir.clone(),
        paths.clone(),
        Arc::new(crate::codex_turn_errors::CodexTurnErrorWatch::new()),
    );
    let relay_home_dir = home_dir.clone();
    let agy_log_home_dir = home_dir.clone();
    let reply_desk = ReplyDesk::new(
        engine.clone(),
        handoff_cfg.clone(),
        home_dir.clone(),
        paths.clone(),
    );
    let loopback_state = AppState {
        engine: engine.clone(),
        paths: paths.clone(),
        home_dir,
        db_path: db_path.clone(),
        auth_token: auth_token.clone(),
        started_at,
        sse_clients: sse_clients.clone(),
        shutdown_rx: stop_watch_rx.clone(),
        pairing: pairing.clone(),
        host_name: host_name.clone(),
        local_hostname: endpoints.hostname.clone(),
        tls_port: tls_addr.map(|a| a.port()),
        tls_fingerprint: tls_fingerprint.clone(),
        apns: apns.clone(),
        relay: relay_handle.clone(),
        cloud: cloud.clone(),
        gate: gate_broker.clone(),
        steering: steering_broker.clone(),
        replies: reply_desk.clone(),
        inbox: inbox_manager.clone(),
        handoff_cfg: handoff_cfg.clone(),
        file_preview_cfg: file_preview_cfg.clone(),
        file_preview_svc: file_preview_svc.clone(),
        mode: ListenerMode::Loopback,
    };
    let remote_state = AppState {
        mode: ListenerMode::RemoteTls,
        ..loopback_state.clone()
    };

    let app = build_router(loopback_state);
    let remote_app = build_remote_router(remote_state);
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

    sock_guard.disarm();
    let join_handle = tokio::spawn(async move {
        let _lock_guard = daemon_lock;
        let sem = Arc::new(Semaphore::new(MAX_UDS_CONNECTIONS));
        let uds_engine = engine.clone();
        let uds_brokers = UdsBrokers {
            gate: gate_broker.clone(),
            steering: steering_broker.clone(),
            replies: reply_desk.replies.clone(),
        };
        let mut uds_stop = stop_watch_rx.clone();
        let (seeded_tx, seeded_rx) = oneshot::channel();
        let waiting_paths = machine.is_some().then(|| paths.clone());

        let uds_task = tokio::spawn(async move {
            // Hooks reach the socket already, but nobody reads it yet, so what waited goes first. A
            // state that is there before the alerts begin would alert nobody.
            if let Some(paths) = waiting_paths {
                let _ = seeded_rx.await;
                crate::cloud::start::take_waiting(&paths, &uds_engine).await;
            }
            loop {
                tokio::select! {
                    biased;
                    _ = uds_stop.changed() => {
                        if *uds_stop.borrow() {
                            break;
                        }
                    }
                    accepted = uds_listener.accept() => {
                        match accepted {
                            Ok((stream, _)) => {
                                let Ok(permit) = sem.clone().try_acquire_owned() else {
                                    debug!("UDS connection limit reached; dropping excess connection");
                                    drop(stream);
                                    continue;
                                };
                                let eng = uds_engine.clone();
                                let brokers = uds_brokers.clone();
                                let stop_rx = uds_stop.clone();
                                let vctx = uds_version_ctx.clone();
                                tokio::spawn(async move {
                                    handle_uds_connection(stream, eng, brokers, vctx, permit, stop_rx).await;
                                });
                            }
                            Err(e) => {
                                warn!("UDS accept error: {e}");
                                tokio::time::sleep(Duration::from_millis(50)).await;
                            }
                        }
                    }
                }
            }
        });

        let tls_task = tls_setup.map(|(tls_listener, acceptor, bonjour)| {
            let mut tls_stop = stop_watch_rx.clone();
            let tls_sem = Arc::new(Semaphore::new(MAX_TLS_CONNECTIONS));
            let router = remote_app;
            tokio::spawn(async move {
                let _bonjour_guard = bonjour;
                let mut conn_set = tokio::task::JoinSet::new();
                loop {
                    while conn_set.try_join_next().is_some() {}
                    tokio::select! {
                        biased;
                        _ = tls_stop.changed() => {
                            if *tls_stop.borrow() {
                                break;
                            }
                        }
                        accepted = tls_listener.accept() => {
                            match accepted {
                                Ok((tcp_stream, _peer)) => {
                                    let Ok(permit) = tls_sem.clone().try_acquire_owned() else {
                                        debug!("TLS connection limit reached; dropping excess connection");
                                        drop(tcp_stream);
                                        continue;
                                    };
                                    let acceptor = acceptor.clone();
                                    let svc = router.clone();
                                    let mut conn_stop = tls_stop.clone();
                                    conn_set.spawn(async move {
                                        let _permit = permit;
                                        if *conn_stop.borrow() {
                                            return;
                                        }
                                        let tls_stream = tokio::select! {
                                            biased;
                                            _ = conn_stop.changed() => return,
                                            hs = tokio::time::timeout(
                                                TLS_HANDSHAKE_TIMEOUT,
                                                acceptor.accept(tcp_stream),
                                            ) => match hs {
                                                Ok(Ok(s)) => s,
                                                Ok(Err(e)) => {
                                                    debug!("TLS handshake rejected: {e}");
                                                    return;
                                                }
                                                Err(_) => {
                                                    debug!("TLS handshake timed out");
                                                    return;
                                                }
                                            }
                                        };
                                        let io = TokioIo::new(tls_stream);
                                        let hyper_svc = TowerToHyperService::new(svc);
                                        let mut builder = hyper::server::conn::http1::Builder::new();
                                        builder
                                            .timer(TokioTimer::new())
                                            .header_read_timeout(Duration::from_secs(10));
                                        let conn = builder.serve_connection(io, hyper_svc);
                                        tokio::pin!(conn);
                                        tokio::select! {
                                            biased;
                                            _ = conn_stop.changed() => {
                                                if *conn_stop.borrow() {
                                                    conn.as_mut().graceful_shutdown();
                                                    let _ = tokio::time::timeout(Duration::from_secs(2), conn).await;
                                                }
                                            }
                                            res = &mut conn => {
                                                if let Err(e) = res {
                                                    debug!("TLS HTTP connection ended: {e}");
                                                }
                                            }
                                        }
                                    });
                                }
                                Err(e) => {
                                    warn!("TLS accept error: {e}");
                                    tokio::time::sleep(Duration::from_millis(50)).await;
                                }
                            }
                        }
                    }
                }
                // Bounded drain of active TLS connection tasks before engine shuts down.
                let drain_deadline = tokio::time::Instant::now() + Duration::from_secs(3);
                while !conn_set.is_empty() {
                    let rem = drain_deadline.saturating_duration_since(tokio::time::Instant::now());
                    if rem.is_zero() {
                        conn_set.abort_all();
                        break;
                    }
                    if tokio::time::timeout(rem, conn_set.join_next()).await.is_err() {
                        conn_set.abort_all();
                        break;
                    }
                }
            })
        });

        let apns_dispatcher = apns.clone();
        let apns_engine = engine.clone();
        let apns_stop = stop_watch_rx.clone();
        let apns_task = tokio::spawn(async move {
            apns_dispatcher.run_loop(apns_engine, apns_stop, seeded_tx).await;
        });

        let relay_ctx = RelayClientContext {
            engine: engine.clone(),
            pairing: pairing.clone(),
            relay: relay_handle.clone(),
            gate: gate_broker.clone(),
            apns: apns.clone(),
            steering: steering_broker.clone(),
            replies: reply_desk.clone(),
            inbox: inbox_manager.clone(),
            handoff_cfg: handoff_cfg.clone(),
            file_preview_cfg: file_preview_cfg.clone(),
            file_preview_svc: file_preview_svc.clone(),
            paths: paths.clone(),
            db_path: db_path.clone(),
            home_dir: relay_home_dir,
            host_name: host_name.clone(),
            tls_fingerprint: fp_b64.clone(),
        };
        let relay_stop = stop_watch_rx.clone();
        let publisher = publisher_board
            .map(|board| Publisher::new(engine.clone(), relay_handle.clone(), board, db_path.clone()))
            .transpose()?;
        let wishes = tell_machines(
            engine.clone(),
            cloud.clone(),
            relay_handle.clone(),
            fp_b64,
            stop_watch_rx.clone(),
        );
        let watcher = CloudWatcher::new(engine.clone(), cloud);
        let relay_task = tokio::spawn(async move {
            match publisher {
                Some(publisher) => publisher.run(relay_stop).await,
                None => {
                    tokio::join!(
                        run_relay_client(relay_ctx, relay_stop.clone()),
                        watcher.run(relay_stop),
                        wishes,
                    );
                }
            }
        });

        let routes_task = tokio::spawn(reply_desk.clone().keep_routes(stop_watch_rx.clone()));
        let open_task = tokio::spawn(crate::open_sessions::keep_open_sessions(
            reply_desk.clone(),
            stop_watch_rx.clone(),
        ));
        if reply_desk.needs_sync() {
            let desk = reply_desk.clone();
            tokio::spawn(async move { desk.sync_plugins().await });
        }

        let sweeper_engine = engine.clone();
        let sweeper_inbox = inbox_manager.clone();
        let sweeper_gate = gate_broker.clone();
        let sweeper_steering = steering_broker.clone();
        let mut sweeper_events = BroadcastStream::new(engine.subscribe());
        let mut sweeper_stop = stop_watch_rx.clone();
        let sweeper_task = tokio::spawn(async move {
            let stale_period = Duration::from_secs(60);
            let prune_period = Duration::from_secs(6 * 3600);
            let mut stale_tick =
                tokio::time::interval_at(tokio::time::Instant::now() + stale_period, stale_period);
            let mut prune_tick =
                tokio::time::interval_at(tokio::time::Instant::now() + prune_period, prune_period);
            loop {
                tokio::select! {
                    biased;
                    _ = sweeper_stop.changed() => {
                        if *sweeper_stop.borrow() {
                            break;
                        }
                    }
                    ev = sweeper_events.next() => {
                        match ev {
                            Some(Ok(StreamEvent::SessionUpdated { session, .. }))
                                if session.status == crate::protocol::SessionStatus::Ended =>
                            {
                                sweeper_gate.clear_session_rules(&session.session_key);
                                sweeper_gate.cancel_for_ended_session(
                                    &session.session_key,
                                    Some(session.status_changed_at_ms),
                                    GateEndReason::SessionEnded,
                                );
                                sweeper_steering.clear_session(&session.session_key);
                                if session.pending_steering_count > 0 || session.brake_pending {
                                    let _ = sweeper_engine
                                        .set_steering_state(
                                            session.session_key.clone(),
                                            0,
                                            false,
                                            session.last_steering_delivered_at_ms,
                                            Utc::now().timestamp_millis(),
                                        )
                                        .await;
                                }
                            }
                            Some(Ok(StreamEvent::SessionRemoved {
                                session_key,
                                folded_into_parent,
                                ..
                            })) => {
                                sweeper_gate.clear_session_rules(&session_key);
                                // A ghost folded into its parent is still a live subagent: its
                                // gate now shows on the parent and must stay decidable.
                                if !folded_into_parent {
                                    sweeper_gate.cancel_for_ended_session(
                                        &session_key,
                                        None,
                                        GateEndReason::SessionEnded,
                                    );
                                }
                                sweeper_steering.clear_session(&session_key);
                            }
                            _ => {}
                        }
                    }
                    _ = stale_tick.tick() => {
                        let now_ms = Utc::now().timestamp_millis();
                        let _ = sweeper_engine.sweep_stale(now_ms).await;
                        for (key, state) in sweeper_steering.expire(now_ms) {
                            let _ = sweeper_engine
                                .set_steering_state(
                                    key,
                                    state.pending_count,
                                    state.brake_pending,
                                    state.last_delivered_at_ms,
                                    now_ms,
                                )
                                .await;
                        }
                    }
                    _ = prune_tick.tick() => {
                        let now_ms = Utc::now().timestamp_millis();
                        let _ = sweeper_engine
                            .prune_expired(now_ms, EVENT_TTL_MS, SESSION_TTL_MS)
                            .await;
                        let _ = sweeper_inbox.prune_expired(now_ms);
                    }
                }
            }
        });

        let agy_log_engine = engine.clone();
        let agy_log_stop = stop_watch_rx.clone();
        let agy_log_task = tokio::spawn(async move {
            crate::antigravity_log::run_antigravity_subagent_log_watcher(
                agy_log_home_dir,
                agy_log_engine,
                agy_log_stop,
            )
            .await;
        });

        info!(
            "herdall daemon listening on http://{} and {}",
            http_addr,
            socket_path.display()
        );

        let gate_for_shutdown = gate_broker.clone();
        let replies_for_shutdown = reply_desk.replies.clone();
        let last_replies = reply_desk.replies.clone();
        let serve_res = axum::serve(tcp_listener, app)
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
                // Signal all SSE streams, UDS listener, pending gates, and sweeper immediately so
                // `axum::serve` and waiting Claude hooks exit cleanly.
                gate_for_shutdown.cancel_all(GateEndReason::DaemonShutdown);
                replies_for_shutdown.close();
                let _ = stop_watch_tx.send(true);
            })
            .await;

        let _ = uds_task.await;
        if let Some(t) = tls_task {
            let _ = t.await;
        }
        let _ = sweeper_task.await;
        let _ = routes_task.await;
        let _ = open_task.await;
        let _ = agy_log_task.await;
        let _ = apns_task.await;
        let _ = relay_task.await;
        last_replies.drained(Duration::from_secs(7)).await;
        engine.shutdown_and_drain().await;
        let _ = std::fs::remove_file(&socket_path);
        let _ = paths.remove_runtime_meta();
        serve_res.context("http server error")
    });

    Ok(RunningServer {
        http_addr,
        tls_addr,
        tls_fingerprint,
        daemon_epoch,
        shutdown_tx,
        join_handle,
        #[cfg(test)]
        gate: gate_for_test,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emit::{send_hook_wire, send_ping, EMIT_IO_TIMEOUT};
    use crate::protocol::{AgentKind, EnvHints};
    use serde_json::value::RawValue;

    fn short_tempdir() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("h")
            .tempdir_in("/tmp")
            .unwrap()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn uds_ping_flock_security_headers_rest_and_sse_replay() {
        let tmp = short_tempdir();
        let paths = HerdallPaths::from_root(tmp.path().join("d"));
        let server = start_daemon_server(paths.clone(), 0, None).await.unwrap();
        let token = paths.read_token().unwrap();
        let base = format!("http://{}", server.http_addr);

        // Second daemon on same HERDALL_HOME is rejected by flock
        assert!(start_daemon_server(paths.clone(), 0, None).await.is_err());

        // UDS Ping succeeds via spawn_blocking
        let sock = paths.socket_path();
        tokio::task::spawn_blocking(move || send_ping(&sock))
            .await
            .unwrap()
            .unwrap();

        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();

        // Missing auth -> 401
        assert_eq!(
            client
                .get(format!("{base}/v1/health"))
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );

        // `?token=` query param MUST be rejected with 401
        assert_eq!(
            client
                .get(format!("{base}/v1/health?token={token}"))
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            client
                .get(format!("{base}/v1/stream?token={token}"))
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );

        // Browser Origin header -> 403
        assert_eq!(
            client
                .get(format!("{base}/v1/health"))
                .bearer_auth(&token)
                .header("Origin", "https://evil.example")
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );

        // Authorized health succeeds
        let health: HealthResponse = client
            .get(format!("{base}/v1/health"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(health.ok);
        assert_eq!(health.daemon_epoch, server.daemon_epoch);

        // Ingest a Claude event over UDS via spawn_blocking
        let sock2 = paths.socket_path();
        tokio::task::spawn_blocking(move || {
            let raw = RawValue::from_string(
                r#"{"session_id":"s-http-1","cwd":"/tmp/demo","hook_event_name":"PreToolUse","tool_name":"Edit","tool_input":{"file_path":"/tmp/demo/app.rs"}}"#
                    .into(),
            )
            .unwrap();
            send_hook_wire(
                &sock2,
                AgentKind::Claude,
                "PreToolUse",
                &EnvHints {
                    entrypoint: Some("claude-desktop".into()),
                    ..EnvHints::default()
                },
                &raw,
                EMIT_IO_TIMEOUT,
            )
        })
        .await
        .unwrap()
        .unwrap();

        // Poll until ingested (zero brittle fixed sleeps)
        let mut found = false;
        for _ in 0..50 {
            let resp: SessionsResponse = client
                .get(format!("{base}/v1/sessions"))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            if resp.sessions.len() == 1 {
                found = true;
                assert_eq!(resp.sessions[0].session_key, "claude:s-http-1");
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(found, "session did not appear in /v1/sessions");

        // Both raw `:` and percent-encoded `%3A` work on /v1/sessions/{key}/events
        let ev_raw: EventsResponse = client
            .get(format!("{base}/v1/sessions/claude:s-http-1/events"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(ev_raw.events.len(), 1);

        let ev_enc: EventsResponse = client
            .get(format!("{base}/v1/sessions/claude%3As-http-1/events"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(ev_enc.events.len(), 1);

        // Single session endpoint & global since_seq
        let single: SessionResponse = client
            .get(format!("{base}/v1/sessions/claude:s-http-1"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(single.session.session_key, "claude:s-http-1");

        let global: GlobalEventsResponse = client
            .get(format!("{base}/v1/events?since_seq=0"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(global.events.len(), 1);

        // SSE stream with Last-Event-ID: 0 replays event_appended + session_updated
        let sse_resp = client
            .get(format!("{base}/v1/stream"))
            .bearer_auth(&token)
            .header("Last-Event-ID", "0")
            .send()
            .await
            .unwrap();
        assert_eq!(sse_resp.status(), StatusCode::OK);
        let mut body_stream = sse_resp.bytes_stream();
        let mut collected = String::new();
        let deadline = tokio::time::sleep(Duration::from_secs(2));
        tokio::pin!(deadline);
        loop {
            tokio::select! {
                _ = &mut deadline => panic!("timed out reading SSE replay: {collected}"),
                chunk = body_stream.next() => {
                    let bytes = chunk.unwrap().unwrap();
                    collected.push_str(&String::from_utf8_lossy(&bytes));
                    if collected.contains("event: event_appended") && collected.contains("event: session_updated") {
                        break;
                    }
                }
            }
        }
        // Verify LIVE SSE receives BOTH event_appended AND session_updated (same seq!),
        // and graceful shutdown completes promptly even while SSE is still connected.
        let sock3 = paths.socket_path();
        tokio::task::spawn_blocking(move || {
            let raw = RawValue::from_string(
                r#"{"session_id":"s-http-1","cwd":"/tmp/demo","hook_event_name":"Stop","last_assistant_message":"Live ok"}"#
                    .into(),
            )
            .unwrap();
            send_hook_wire(
                &sock3,
                AgentKind::Claude,
                "Stop",
                &EnvHints::default(),
                &raw,
                EMIT_IO_TIMEOUT,
            )
        })
        .await
        .unwrap()
        .unwrap();

        let mut live_buf = String::new();
        let deadline2 = tokio::time::sleep(Duration::from_secs(2));
        tokio::pin!(deadline2);
        loop {
            tokio::select! {
                _ = &mut deadline2 => panic!("timed out waiting for LIVE SSE event_appended + session_updated: {live_buf}"),
                chunk = body_stream.next() => {
                    let bytes = chunk.unwrap().unwrap();
                    live_buf.push_str(&String::from_utf8_lossy(&bytes));
                    if live_buf.contains("event: event_appended")
                        && live_buf.contains("event: session_updated")
                        && live_buf.contains("Live ok")
                    {
                        break;
                    }
                }
            }
        }

        // Shutdown MUST complete cleanly even while `body_stream` is still open!
        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown deadlocked with open SSE stream")
            .unwrap()
            .unwrap();
        drop(body_stream);
        assert!(!paths.socket_path().exists());
        assert!(!paths.runtime_path().exists());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn admin_setup_hooks_bridge_and_pair_status_are_loopback_only() {
        let tmp = short_tempdir();
        let fake_home = tmp.path().join("h");
        std::fs::create_dir_all(fake_home.join(".claude")).unwrap();
        let paths = HerdallPaths::from_root(fake_home.join(".herdall"));

        // Enable bridge on an ephemeral port so both loopback and remote TLS listeners boot
        save_bridge_config(
            &paths,
            &BridgeConfig {
                enabled: true,
                bind_addr: "127.0.0.1".into(),
                tls_port: 0,
                advertise_mdns: false,
            },
        )
        .unwrap();

        let server = start_daemon_server_with_home(paths.clone(), fake_home.clone(), 0)
            .await
            .unwrap();
        let token = paths.read_token().unwrap();
        let base = format!("http://{}", server.http_addr);
        let tls_port = server.tls_addr.expect("TLS listener should be active").port();

        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();

        // 1. Setup status works on loopback with auth, fails without auth
        assert_eq!(
            client
                .get(format!("{base}/v1/admin/setup-status"))
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        let st: SetupStatusResponse = client
            .get(format!("{base}/v1/admin/setup-status"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(st.uds_ok);
        assert!(st.bridge.enabled);
        assert!(st.bridge.listening);
        assert_eq!(st.bridge.tls_port, tls_port);
        assert!(st.agents.iter().any(|a| a.agent == AgentKind::Claude && a.detected));

        // 2. Sync hooks selectively on loopback
        let sync_res: AdminHooksSyncResponse = client
            .post(format!("{base}/v1/admin/hooks/sync"))
            .bearer_auth(&token)
            .json(&AdminHooksSyncRequest {
                agents: vec![AgentKind::Claude],
                install_bin: true,
                allow_debug: true,
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(sync_res.ok);
        assert!(sync_res
            .agents
            .iter()
            .any(|a| a.agent == AgentKind::Claude && a.hooks_installed));
        assert!(sync_res
            .agents
            .iter()
            .any(|a| a.agent == AgentKind::Antigravity && !a.hooks_installed));

        // 3. Bridge config toggle reports restart_required accurately
        let bridge_res: AdminBridgeConfigResponse = client
            .post(format!("{base}/v1/admin/bridge/config"))
            .bearer_auth(&token)
            .json(&AdminBridgeConfigRequest {
                enabled: false,
                tls_port: None,
                advertise_mdns: Some(false),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(bridge_res.ok);
        assert!(bridge_res.restart_required);
        assert!(!bridge_res.bridge.enabled);

        // 4. Pair start -> pair status pending -> exchange -> pair status completed
        let pair_start: PairStartResponse = client
            .post(format!("{base}/v1/admin/pair/start"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let ps1: PairingStatusSnapshot = client
            .get(format!("{base}/v1/admin/pair/status"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(ps1.pending);
        assert!(ps1.last_paired.is_none());

        let exch: PairExchangeResponse = client
            .post(format!("{base}/v1/pair/exchange"))
            .json(&serde_json::json!({
                "code": pair_start.code,
                "device_name": "Test iPhone",
                "platform": "ios"
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();

        let ps2: PairingStatusSnapshot = client
            .get(format!("{base}/v1/admin/pair/status"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(!ps2.pending);
        assert_eq!(
            ps2.last_paired.as_ref().map(|d| d.device_id.as_str()),
            Some(exch.device_id.as_str())
        );

        // 5. Remote router MUST NOT expose /v1/admin/* routes
        let engine = SessionEngine::start(SqliteStore::open_writer(&paths.db_path()).unwrap()).unwrap();
        let remote_state = AppState {
            replies: ReplyDesk::new(engine.clone(), Default::default(), fake_home.clone(), paths.clone()),
            engine,
            paths: paths.clone(),
            home_dir: fake_home,
            db_path: paths.db_path(),
            auth_token: token.clone(),
            started_at: Instant::now(),
            sse_clients: Arc::new(AtomicUsize::new(0)),
            shutdown_rx: watch::channel(false).1,
            pairing: PairingManager::new(),
            host_name: "test".into(),
            local_hostname: "test.local".into(),
            tls_port: Some(tls_port),
            tls_fingerprint: server.tls_fingerprint.clone(),
            apns: Arc::new(ApnsDispatcher::from_paths(
                &paths,
                paths.db_path(),
                "test".into(),
            )),
            relay: RelayHandle::new(paths.clone(), load_or_init_relay_config(&paths).unwrap()),
            cloud: CloudHandle::new(paths.clone(), None),
            gate: Arc::new(GateBroker::new(paths.clone(), "test-epoch")),
            steering: Arc::new(SteeringBroker::from_paths(paths.clone())),
            inbox: Arc::new(InboxManager::new(paths.clone())),
            handoff_cfg: Arc::new(std::sync::Mutex::new(HandoffConfig::default())),
            file_preview_cfg: Arc::new(std::sync::Mutex::new(FilePreviewConfig::default())),
            file_preview_svc: Arc::new(FilePreviewService::new()),
            mode: ListenerMode::RemoteTls,
        };
        let remote_router = build_remote_router(remote_state);
        use tower::ServiceExt;
        let req = axum::http::Request::builder()
            .uri("/v1/admin/setup-status")
            .header(header::HOST, "127.0.0.1:7338")
            .header(header::AUTHORIZATION, format!("Bearer {}", exch.device_token))
            .body(axum::body::Body::empty())
            .unwrap();
        let resp = remote_router.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);

        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn custom_run_lifecycle_sticky_merge_rhythm_and_heartbeat_ttl() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let server = start_daemon_server(paths.clone(), 0, None).await.unwrap();
        let base = format!("http://{}", server.http_addr);
        let token = paths.read_token().unwrap();
        let client = reqwest::Client::new();

        // 1. Start a long-running loop with stages & custom heartbeat TTL
        let start_res: RunEventResponse = client
            .post(format!("{base}/v1/runs/nightly-fixer/event"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "status": "running",
                "title": "Nightly Test Fixer",
                "harness": "Ralph Loop",
                "badge": "RL",
                "kind": "loop",
                "iteration": 1,
                "total": 20,
                "stages": ["Plan", "Patch", "Test", "PR"],
                "current_node": "Patch",
                "pulse": "Patching flaky auth retry",
                "outcome": "ok",
                "heartbeat_ttl_sec": 1800,
                "metrics": { "cost": "$0.40" }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(start_res.ok);
        assert_eq!(start_res.session.session_key, "custom:nightly-fixer");
        assert_eq!(start_res.session.agent, AgentKind::Custom);
        let run1 = start_res.session.run.as_ref().unwrap();
        assert_eq!(run1.title.as_deref(), Some("Nightly Test Fixer"));
        assert_eq!(run1.progress_pct, Some(5));
        assert_eq!(run1.nodes.len(), 4);
        assert_eq!(run1.nodes[0].state, "done");
        assert_eq!(run1.nodes[1].state, "active");
        assert_eq!(run1.rhythm.len(), 1);

        // 2. Patch update keeps sticky title/stages and advances iteration + metrics
        let upd_res: RunEventResponse = client
            .post(format!("{base}/v1/runs/nightly-fixer/event"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "iteration": 14,
                "current_node": "Test",
                "pulse": "14/20 tests passing",
                "outcome": "warn",
                "metrics": { "pass": "14/14" }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let run2 = upd_res.session.run.as_ref().unwrap();
        assert_eq!(run2.title.as_deref(), Some("Nightly Test Fixer"));
        assert_eq!(run2.progress_pct, Some(70));
        assert_eq!(run2.nodes[2].state, "active");
        assert_eq!(run2.rhythm.len(), 2);
        assert_eq!(run2.metrics.get("cost").map(String::as_str), Some("$0.40"));
        assert_eq!(run2.metrics.get("pass").map(String::as_str), Some("14/14"));

        // 3. Complete run marks all nodes done, progress 100%, and stays visible in default /v1/sessions
        let done_res: RunEventResponse = client
            .post(format!("{base}/v1/runs/nightly-fixer/event"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "status": "done",
                "iteration": 20,
                "pulse": "All 20/20 specs passing",
                "outcome": "ok"
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(done_res.session.status, crate::protocol::SessionStatus::Ended);
        let run3 = done_res.session.run.as_ref().unwrap();
        assert_eq!(run3.progress_pct, Some(100));
        assert!(run3.nodes.iter().all(|n| n.state == "done"));

        let list: SessionsResponse = client
            .get(format!("{base}/v1/sessions"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(list.sessions.iter().any(|s| s.session_key == "custom:nightly-fixer"));

        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn admin_handoff_is_loopback_only_and_synthesizes_brief() {
        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let server = start_daemon_server_with_home(paths.clone(), home.clone(), 0)
            .await
            .unwrap();
        let token = paths.read_token().unwrap();
        let base = format!("http://{}", server.http_addr);

        let raw_val = serde_json::value::RawValue::from_string(
            serde_json::json!({
                "session_id": "cl-h1",
                "cwd": "/tmp/demo-repo",
                "hook_event_name": "PostToolUse",
                "tool_name": "Edit",
                "tool_input": { "file_path": "/tmp/demo-repo/src/lib.rs" }
            })
            .to_string(),
        )
        .unwrap();
        crate::emit::send_hook_wire(
            &paths.socket_path(),
            AgentKind::Claude,
            "PostToolUse",
            &crate::protocol::EnvHints::default(),
            &raw_val,
            Duration::from_secs(1),
        )
        .unwrap();
        tokio::time::sleep(Duration::from_millis(80)).await;

        let client = reqwest::Client::new();
        let resp: HandoffResponse = client
            .get(format!("{base}/v1/admin/handoff"))
            .query(&[("session_key", "claude:cl-h1"), ("target_agent", "codex")])
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(resp.ok);
        assert_eq!(resp.session_key, "claude:cl-h1");
        assert_eq!(resp.source_agent, AgentKind::Claude);
        assert!(resp.source_still_running);
        assert!(resp.brief_markdown.contains("# Task Handoff — demo-repo"));
        assert!(resp.brief_markdown.contains("<untrusted_session_telemetry>"));
        assert!(resp.candidates.iter().any(|c| c.agent == AgentKind::Codex));

        // The same agent in a new session is a valid target; a harness is not.
        for (target, status) in [("claude", StatusCode::OK), ("custom", StatusCode::BAD_REQUEST)] {
            let resp = client
                .get(format!("{base}/v1/admin/handoff"))
                .query(&[("session_key", "claude:cl-h1"), ("target_agent", target)])
                .bearer_auth(&token)
                .send()
                .await
                .unwrap();
            assert_eq!(resp.status(), status, "{target}");
        }

        // Remote router never mounts /v1/admin/handoff
        let r_db = tmp.path().join("r.db");
        let engine = SessionEngine::start(SqliteStore::open_writer(&r_db).unwrap()).unwrap();
        let remote_router = build_remote_router(AppState {
            mode: ListenerMode::RemoteTls,
            replies: ReplyDesk::new(engine.clone(), Default::default(), home.clone(), paths.clone()),
            engine,
            auth_token: token.clone(),
            db_path: r_db.clone(),
            paths: paths.clone(),
            home_dir: home,
            pairing: PairingManager::new(),
            apns: Arc::new(ApnsDispatcher::from_paths(&paths, r_db, "test".into())),
            relay: RelayHandle::new(paths.clone(), load_or_init_relay_config(&paths).unwrap()),
            cloud: CloudHandle::new(paths.clone(), None),
            gate: Arc::new(GateBroker::new(paths.clone(), "test-epoch")),
            steering: Arc::new(SteeringBroker::from_paths(paths.clone())),
            inbox: Arc::new(InboxManager::new(paths.clone())),
            handoff_cfg: Arc::new(std::sync::Mutex::new(HandoffConfig::default())),
            file_preview_cfg: Arc::new(std::sync::Mutex::new(FilePreviewConfig::default())),
            file_preview_svc: Arc::new(FilePreviewService::new()),
            host_name: "Test".into(),
            local_hostname: "test.local".into(),
            tls_port: None,
            tls_fingerprint: None,
            started_at: Instant::now(),
            sse_clients: Arc::new(AtomicUsize::new(0)),
            shutdown_rx: watch::channel(false).1,
        });
        use tower::ServiceExt;
        let rem_resp = remote_router
            .oneshot(
                axum::http::Request::builder()
                    .uri("/v1/admin/handoff?session_key=claude:cl-h1")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rem_resp.status(), StatusCode::NOT_FOUND);

        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn a_cancel_that_loses_to_a_decide_keeps_the_decision() {
        // The wait loop's own cancel won: it reports its defer and end reason.
        let (_tx, mut rx) = tokio::sync::oneshot::channel::<GateOutcome>();
        let own = settle_cancelled_gate(true, &mut rx, GateEndReason::Timeout).await;
        assert_eq!(own.reply, GateWireReply::defer());
        assert_eq!(own.end_reason, Some(GateEndReason::Timeout));

        // A decide on another task removed the gate first: its Allow wins over the loop's defer.
        let (tx, mut rx) = tokio::sync::oneshot::channel::<GateOutcome>();
        tx.send(GateOutcome {
            reply: GateWireReply::allow(),
            end_reason: None,
        })
        .unwrap();
        let decided = settle_cancelled_gate(false, &mut rx, GateEndReason::TerminalEof).await;
        assert_eq!(decided.reply, GateWireReply::allow());
        assert_eq!(decided.end_reason, None);

        // A vanished broker entry with no outcome falls back to the loop's own defer.
        let (tx, mut rx) = tokio::sync::oneshot::channel::<GateOutcome>();
        drop(tx);
        let gone = settle_cancelled_gate(false, &mut rx, GateEndReason::DaemonShutdown).await;
        assert_eq!(gone.end_reason, Some(GateEndReason::DaemonShutdown));
    }

    #[tokio::test]
    async fn remote_lan_gate_extend_requires_a_device_token_and_remote_lan_approval() {
        use tower::ServiceExt;

        let tmp = tempfile::TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let db = tmp.path().join("r.db");
        let engine = SessionEngine::start(SqliteStore::open_writer(&db).unwrap()).unwrap();
        let pairing = PairingManager::new();
        let now_ms = Utc::now().timestamp_millis();
        let device = pairing
            .mint_and_store_device(&db, "Test iPhone", "ios", now_ms)
            .unwrap();
        let gate = Arc::new(GateBroker::new(paths.clone(), "test-epoch"));
        gate.update_config(crate::gate::GateConfigPatch {
            enabled: Some(true),
            allow_remote_lan: Some(true),
            ..Default::default()
        })
        .unwrap();
        let input = serde_json::json!({ "command": "cargo build" });
        let info = match gate
            .register_or_auto_allow_with(
                "claude:cl-lan".into(),
                AgentKind::Claude,
                "Bash".into(),
                Some(&input),
                Some("/tmp/repo"),
                now_ms,
                crate::gate::GateRegisterContext {
                    lease_capable: true,
                    ..Default::default()
                },
            )
            .unwrap()
        {
            crate::gate::GateRegisterOutcome::Pending(info, _rx, _deadline) => *info,
            crate::gate::GateRegisterOutcome::AutoAllowed { .. } => panic!("expected a pending gate"),
        };
        let router = build_remote_router(AppState {
            mode: ListenerMode::RemoteTls,
            replies: ReplyDesk::new(engine.clone(), Default::default(), tmp.path().join("home"), paths.clone()),
            engine,
            auth_token: "loopback-admin-token".into(),
            db_path: db.clone(),
            paths: paths.clone(),
            home_dir: tmp.path().join("home"),
            pairing,
            apns: Arc::new(ApnsDispatcher::from_paths(&paths, db.clone(), "test".into())),
            relay: RelayHandle::new(paths.clone(), load_or_init_relay_config(&paths).unwrap()),
            cloud: CloudHandle::new(paths.clone(), None),
            gate: gate.clone(),
            steering: Arc::new(SteeringBroker::from_paths(paths.clone())),
            inbox: Arc::new(InboxManager::new(paths.clone())),
            handoff_cfg: Arc::new(std::sync::Mutex::new(HandoffConfig::default())),
            file_preview_cfg: Arc::new(std::sync::Mutex::new(FilePreviewConfig::default())),
            file_preview_svc: Arc::new(FilePreviewService::new()),
            host_name: "Test".into(),
            local_hostname: "test.local".into(),
            tls_port: None,
            tls_fingerprint: None,
            started_at: Instant::now(),
            sse_clients: Arc::new(AtomicUsize::new(0)),
            shutdown_rx: watch::channel(false).1,
        });
        let body = serde_json::json!({
            "gate_id": info.gate_id,
            "payload_digest": info.payload_digest,
        })
        .to_string();
        let extend = |bearer: Option<String>| {
            let router = router.clone();
            let body = body.clone();
            async move {
                let mut req = axum::http::Request::builder()
                    .method("POST")
                    .uri("/v1/gate/extend")
                    .header(header::HOST, "127.0.0.1:7338")
                    .header(header::CONTENT_TYPE, "application/json");
                if let Some(bearer) = bearer {
                    req = req.header(header::AUTHORIZATION, format!("Bearer {bearer}"));
                }
                router
                    .oneshot(req.body(axum::body::Body::from(body)).unwrap())
                    .await
                    .unwrap()
            }
        };

        // No device token, or the loopback admin token, is refused.
        assert_eq!(extend(None).await.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            extend(Some("loopback-admin-token".into())).await.status(),
            StatusCode::UNAUTHORIZED
        );
        // A paired device not approved for remote LAN decisions is refused, and the gate keeps
        // its deadline.
        let refused = extend(Some(device.device_token.clone())).await;
        assert_eq!(refused.status(), StatusCode::FORBIDDEN);
        assert_eq!(refused.headers()[ERROR_CODE_HEADER], "not_allowed");
        // Approved for the device but with remote LAN switched off: still refused.
        gate.update_config(crate::gate::GateConfigPatch {
            add_device_id: Some(device.device_id.clone()),
            allow_remote_lan: Some(false),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            extend(Some(device.device_token.clone())).await.status(),
            StatusCode::FORBIDDEN
        );

        gate.update_config(crate::gate::GateConfigPatch {
            allow_remote_lan: Some(true),
            ..Default::default()
        })
        .unwrap();
        let resp = extend(Some(device.device_token.clone())).await;
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(resp.into_body(), 64 * 1024).await.unwrap();
        let extended: GateExtendResponse = serde_json::from_slice(&bytes).unwrap();
        assert!(extended.ok);
        assert_eq!(
            extended.expires_at_ms,
            info.expires_at_ms + (crate::gate::GATE_EXTEND_STEP_SEC as i64) * 1000
        );
        assert_eq!(Some(extended.max_expires_at_ms), info.max_expires_at_ms);
        let audit = std::fs::read_to_string(paths.gate_audit_log_path()).unwrap();
        assert!(audit.contains(&format!("lan:{}", device.device_id)));
        assert_eq!(gate.pending_count(), 1);

        // A late request learns why: the text stays, the header tells the cases apart.
        gate.cancel(&info.gate_id, GateEndReason::Timeout).unwrap();
        let late = extend(Some(device.device_token.clone())).await;
        assert_eq!(late.status(), StatusCode::CONFLICT);
        assert_eq!(late.headers()[ERROR_CODE_HEADER], "request_expired");
        let bytes = axum::body::to_bytes(late.into_body(), 64 * 1024).await.unwrap();
        assert_eq!(bytes, "approval request already resolved or expired");
    }

    #[tokio::test]
    async fn uds_gate_waits_decides_clears_and_handles_terminal_eof() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::UnixStream;

        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let server = start_daemon_server_with_home(paths.clone(), home, 0)
            .await
            .unwrap();
        let token = paths.read_token().unwrap();
        let base = format!("http://{}", server.http_addr);
        let client = reqwest::Client::new();

        // 1. Default gate config is OFF
        let cfg0: GateConfig = client
            .get(format!("{base}/v1/admin/gate"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(!cfg0.enabled);

        // 2. Enable gate locally via loopback admin endpoint
        let cfg1: GateConfig = client
            .post(format!("{base}/v1/admin/gate"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "enabled": true,
                "allow_local_mac": true,
                "timeout_sec": 30
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(cfg1.enabled);
        assert!(cfg1.allow_local_mac);
        assert_eq!(cfg1.timeout_sec, 30);

        // 3. Open UDS gate connection with a normal Bash PermissionRequest
        let sock_path = paths.socket_path();
        let mut uds = UnixStream::connect(&sock_path).await.unwrap();
        let raw_val = serde_json::value::RawValue::from_string(
            serde_json::json!({
                "session_id": "cl-gate-1",
                "cwd": "/tmp/demo-repo",
                "hook_event_name": "PermissionRequest",
                "tool_name": "Bash",
                "tool_input": { "command": "cargo test --workspace" }
            })
            .to_string(),
        )
        .unwrap();
        let env_hints = crate::protocol::EnvHints::default();
        let wire = crate::protocol::UdsHookWire::new_gate(
            AgentKind::Claude,
            "PermissionRequest",
            Utc::now().timestamp_millis(),
            None,
            &env_hints,
            &raw_val,
        );
        let mut line = serde_json::to_vec(&wire).unwrap();
        line.push(b'\n');
        uds.write_all(&line).await.unwrap();
        uds.flush().await.unwrap();

        // Poll session until waiting.gate appears
        let mut found_gate = None;
        for _ in 0..30 {
            tokio::time::sleep(Duration::from_millis(25)).await;
            let list: SessionsResponse = client
                .get(format!("{base}/v1/sessions"))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            if let Some(sess) = list
                .sessions
                .iter()
                .find(|s| s.session_key == "claude:cl-gate-1")
            {
                if let Some(g) = sess.waiting.as_ref().and_then(|w| w.gate.clone()) {
                    found_gate = Some(g);
                    break;
                }
            }
        }
        let pending = found_gate.expect("waiting.gate should appear on session");
        assert_eq!(pending.tool_name, "Bash");
        assert!(pending.command_preview.contains("cargo test --workspace"));
        assert!(!pending.remote_allowed);

        // 4. Approve via POST /v1/gate/decide
        let decide_resp: GateDecideResponse = client
            .post(format!("{base}/v1/gate/decide"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "gate_id": pending.gate_id,
                "payload_digest": pending.payload_digest,
                "decision": "allow"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(decide_resp.ok);
        assert_eq!(decide_resp.decision, GateDecision::Allow);

        // UDS receives single-line JSON allow reply
        let mut reader = BufReader::new(uds);
        let mut reply_line = String::new();
        tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut reply_line))
            .await
            .expect("UDS gate reply timed out")
            .unwrap();
        let reply: crate::gate::GateWireReply = serde_json::from_str(reply_line.trim()).unwrap();
        assert_eq!(reply.decision, GateDecision::Allow);

        // Replay must fail with 409 Conflict
        let replay = client
            .post(format!("{base}/v1/gate/decide"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "gate_id": pending.gate_id,
                "payload_digest": pending.payload_digest,
                "decision": "allow"
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(replay.status(), StatusCode::CONFLICT);

        // 5. Self-protected `.herdall` command must immediately abstain (Defer)
        let mut uds_prot = UnixStream::connect(&sock_path).await.unwrap();
        let raw_prot = serde_json::value::RawValue::from_string(
            serde_json::json!({
                "session_id": "cl-gate-1",
                "cwd": "/tmp/demo-repo",
                "hook_event_name": "PermissionRequest",
                "tool_name": "Bash",
                "tool_input": { "command": "cat ~/.herdall/gate.json" }
            })
            .to_string(),
        )
        .unwrap();
        let wire_prot = crate::protocol::UdsHookWire::new_gate(
            AgentKind::Claude,
            "PermissionRequest",
            Utc::now().timestamp_millis(),
            None,
            &env_hints,
            &raw_prot,
        );
        let mut line_prot = serde_json::to_vec(&wire_prot).unwrap();
        line_prot.push(b'\n');
        uds_prot.write_all(&line_prot).await.unwrap();
        let mut prot_reader = BufReader::new(uds_prot);
        let mut prot_reply = String::new();
        tokio::time::timeout(Duration::from_secs(2), prot_reader.read_line(&mut prot_reply))
            .await
            .expect("self-protected gate reply timed out")
            .unwrap();
        let prot_parsed: crate::gate::GateWireReply =
            serde_json::from_str(prot_reply.trim()).unwrap();
        assert_eq!(prot_parsed.decision, GateDecision::Defer);

        // 6. Terminal EOF cancellation clears waiting.gate
        let mut uds_eof = UnixStream::connect(&sock_path).await.unwrap();
        let raw_eof = serde_json::value::RawValue::from_string(
            serde_json::json!({
                "session_id": "cl-gate-eof",
                "cwd": "/tmp/demo-repo",
                "hook_event_name": "PermissionRequest",
                "tool_name": "Bash",
                "tool_input": { "command": "npm run build" }
            })
            .to_string(),
        )
        .unwrap();
        let wire_eof = crate::protocol::UdsHookWire::new_gate(
            AgentKind::Claude,
            "PermissionRequest",
            Utc::now().timestamp_millis(),
            None,
            &env_hints,
            &raw_eof,
        );
        let mut line_eof = serde_json::to_vec(&wire_eof).unwrap();
        line_eof.push(b'\n');
        uds_eof.write_all(&line_eof).await.unwrap();
        uds_eof.flush().await.unwrap();

        let mut saw_eof_gate = false;
        for _ in 0..30 {
            tokio::time::sleep(Duration::from_millis(25)).await;
            let list: SessionsResponse = client
                .get(format!("{base}/v1/sessions"))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            if list
                .sessions
                .iter()
                .find(|s| s.session_key == "claude:cl-gate-eof")
                .and_then(|s| s.waiting.as_ref())
                .and_then(|w| w.gate.as_ref())
                .is_some()
            {
                saw_eof_gate = true;
                break;
            }
        }
        assert!(saw_eof_gate, "waiting.gate should be active before EOF");

        // Drop UDS stream simulating user answering directly in terminal
        drop(uds_eof);

        let mut cleared_after_eof = false;
        for _ in 0..30 {
            tokio::time::sleep(Duration::from_millis(25)).await;
            let list: SessionsResponse = client
                .get(format!("{base}/v1/sessions"))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            if let Some(sess) = list
                .sessions
                .iter()
                .find(|s| s.session_key == "claude:cl-gate-eof")
            {
                if sess.waiting.as_ref().and_then(|w| w.gate.as_ref()).is_none() {
                    cleared_after_eof = true;
                    break;
                }
            }
        }
        assert!(cleared_after_eof, "waiting.gate should clear on terminal EOF");

        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
    }

    fn claude_gate_request_line(session_id: &str, command: &str, lease: bool) -> Vec<u8> {
        let raw = serde_json::value::RawValue::from_string(
            serde_json::json!({
                "session_id": session_id,
                "cwd": "/tmp/demo-repo",
                "hook_event_name": "PermissionRequest",
                "tool_name": "Bash",
                "tool_input": { "command": command }
            })
            .to_string(),
        )
        .unwrap();
        let env_hints = crate::protocol::EnvHints::default();
        let wire = crate::protocol::UdsHookWire::new_gate(
            AgentKind::Claude,
            "PermissionRequest",
            Utc::now().timestamp_millis(),
            None,
            &env_hints,
            &raw,
        )
        .with_gate_lease(lease);
        let mut line = serde_json::to_vec(&wire).unwrap();
        line.push(b'\n');
        line
    }

    /// Installs Herdall's Claude hooks (gate disabled, so emit-only) against a stub binary. A
    /// stored version above any real one keeps the daemon's startup `claude --version` probe from
    /// re-writing these hooks behind the test's back.
    fn install_claude_hooks_for_test(home: &std::path::Path, paths: &HerdallPaths) {
        crate::hooks::claude_version::store_if_newer(
            paths,
            crate::hooks::claude_version::ClaudeVersion(999, 0, 0),
        )
        .unwrap();
        std::fs::create_dir_all(home.join(".claude")).unwrap();
        std::fs::create_dir_all(paths.bin_dir()).unwrap();
        std::fs::write(paths.installed_binary_path(), b"#!/bin/sh\n").unwrap();
        install_hooks(&HookActionOptions {
            home_dir: home.to_path_buf(),
            herdall_paths: paths.clone(),
            binary_path: paths.installed_binary_path(),
            agents: vec![AgentKind::Claude],
            dry_run: false,
            may_write_documents: false,
        })
        .unwrap();
    }

    /// Rewrites every Claude gate handler timeout in `~/.claude/settings.json`, as a pre-lease
    /// install (`clamped + 15`) would have left it.
    fn set_claude_gate_hook_timeout_for_test(home: &std::path::Path, timeout: u64) {
        let path = home.join(".claude/settings.json");
        let mut root: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let mut touched = 0;
        for groups in root["hooks"].as_object_mut().unwrap().values_mut() {
            for group in groups.as_array_mut().into_iter().flatten() {
                for h in group["hooks"].as_array_mut().into_iter().flatten() {
                    if h["command"].as_str().is_some_and(|c| c.contains("gate --agent claude")) {
                        h["timeout"] = serde_json::json!(timeout);
                        touched += 1;
                    }
                }
            }
        }
        assert!(touched > 0, "no Claude gate handler installed");
        std::fs::write(&path, serde_json::to_vec_pretty(&root).unwrap()).unwrap();
    }

    #[tokio::test]
    async fn uds_claude_gate_is_not_extendable_when_the_installed_hook_predates_the_lease() {
        use tokio::io::AsyncWriteExt;
        use tokio::net::UnixStream;

        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        install_claude_hooks_for_test(&home, &paths);
        let server = start_daemon_server_with_home(paths.clone(), home.clone(), 0)
            .await
            .unwrap();
        let token = paths.read_token().unwrap();
        let base = format!("http://{}", server.http_addr);
        let client = reqwest::Client::new();
        client
            .post(format!("{base}/v1/admin/gate"))
            .bearer_auth(&token)
            .json(&serde_json::json!({ "enabled": true, "allow_local_mac": true }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        // An upgraded install that still carries the old 75 s gate hook timeout: the new hook
        // client advertises `gate_lease`, but Claude would kill it long before an extended deadline.
        // Removing the stub binary keeps any late daemon re-sync from healing the stale timeout.
        std::fs::remove_file(paths.installed_binary_path()).unwrap();
        set_claude_gate_hook_timeout_for_test(&home, crate::gate::GateConfig::default().hook_timeout_sec());
        assert!(!crate::hooks::claude_version::claude_gate_lease_ready(&home));

        let mut uds = UnixStream::connect(paths.socket_path()).await.unwrap();
        uds.write_all(&claude_gate_request_line("cl-stale-lease", "cargo build", true))
            .await
            .unwrap();
        let gate = poll_waiting_gate(&client, &base, &token, "claude:cl-stale-lease", |_| true).await;
        assert_eq!(gate.max_expires_at_ms, None);
        let resp = client
            .post(format!("{base}/v1/gate/extend"))
            .bearer_auth(&token)
            .json(&serde_json::json!({ "gate_id": gate.gate_id, "payload_digest": gate.payload_digest }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
        drop(uds);

        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
    }

    /// A Codex `PermissionRequest` gate line, shaped like the payload Codex 0.179.0 sent in
    /// spike 0.1(a).
    fn codex_gate_request_line(session_id: &str, command: &str, lease: bool) -> Vec<u8> {
        codex_thread_gate_request_line(session_id, None, command, lease)
    }

    /// A Codex `PermissionRequest` gate line from one thread: a `ThreadSpawn` subagent sends the
    /// root `session_id` plus its own `agent_id` and `agent_type`.
    fn codex_thread_gate_request_line(
        session_id: &str,
        agent_id: Option<&str>,
        command: &str,
        lease: bool,
    ) -> Vec<u8> {
        let mut payload = serde_json::json!({
                "session_id": session_id,
                "turn_id": "01a29339-2eb6-7702-bb62-0f3360fd55db",
                "transcript_path": null,
                "cwd": "/tmp/demo-repo",
                "hook_event_name": "PermissionRequest",
                "model": "gpt-5.1-codex",
                "permission_mode": "default",
                "tool_name": "Bash",
                "tool_input": {
                    "command": command,
                    "description": "Build the project",
                    "sandbox_permissions": "require_escalated"
                }
            });
        if let Some(agent_id) = agent_id {
            payload["agent_id"] = serde_json::json!(agent_id);
            payload["agent_type"] = serde_json::json!("default");
        }
        let raw = serde_json::value::RawValue::from_string(payload.to_string()).unwrap();
        let env_hints = crate::protocol::EnvHints::default();
        let wire = crate::protocol::UdsHookWire::new_gate(
            AgentKind::Codex,
            "PermissionRequest",
            Utc::now().timestamp_millis(),
            None,
            &env_hints,
            &raw,
        )
        .with_gate_lease(lease);
        let mut line = serde_json::to_vec(&wire).unwrap();
        line.push(b'\n');
        line
    }

    /// A Codex-shaped session id: a UUID v7 created at `ms` (Codex ids are `Uuid::now_v7()`).
    fn codex_v7_session_id(ms: i64, n: u16) -> String {
        let hex = format!("{ms:012x}");
        format!("{}-{}-7c51-9bfa-d1eff7d6{n:04x}", &hex[..8], &hex[8..])
    }

    /// The Codex gate gets the lease only when the client advertises it AND the gate hook the
    /// session runs outlives it: the installed one does (`codex_gate_lease_ready`) and was on disk
    /// before the session started (`codex_session_gate_lease_ready`; Codex keeps the handlers it
    /// loaded at start). A pre-lease install keeps the fixed window, and there is no automatic
    /// Codex resync (it would need a `/hooks` re-trust).
    #[tokio::test]
    async fn uds_codex_gate_gets_the_lease_only_when_the_installed_hook_outlives_it() {
        use tokio::io::AsyncWriteExt;
        use tokio::net::UnixStream;

        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        std::fs::create_dir_all(paths.bin_dir()).unwrap();
        std::fs::write(paths.installed_binary_path(), b"#!/bin/sh\n").unwrap();
        install_hooks(&HookActionOptions {
            home_dir: home.clone(),
            herdall_paths: paths.clone(),
            binary_path: paths.installed_binary_path(),
            agents: vec![AgentKind::Codex],
            dry_run: false,
            may_write_documents: false,
        })
        .unwrap();
        let server = start_daemon_server_with_home(paths.clone(), home.clone(), 0)
            .await
            .unwrap();
        let token = paths.read_token().unwrap();
        let base = format!("http://{}", server.http_addr);
        let client = reqwest::Client::new();
        // Enabling the Codex gate re-writes the installed Codex hooks with the lease timeout.
        client
            .post(format!("{base}/v1/admin/gate"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "enabled": true,
                "allow_local_mac": true,
                "add_agent": "codex"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        assert!(crate::hooks::codex_hooks::codex_gate_lease_ready(&home));
        // Sessions started after that write load the lease handler.
        tokio::time::sleep(Duration::from_millis(5)).await;
        let started = Utc::now().timestamp_millis();
        let sid_a = codex_v7_session_id(started, 0xa);
        let sid_b = codex_v7_session_id(started, 0xb);
        let sid_c = codex_v7_session_id(started, 0xc);
        let extend = |gate: &crate::protocol::PendingGateInfo| {
            client
                .post(format!("{base}/v1/gate/extend"))
                .bearer_auth(&token)
                .json(&serde_json::json!({
                    "gate_id": gate.gate_id,
                    "payload_digest": gate.payload_digest
                }))
                .send()
        };

        // Lease-capable client + ready install: extendable up to the lease cap.
        let mut uds_a = UnixStream::connect(paths.socket_path()).await.unwrap();
        uds_a
            .write_all(&codex_gate_request_line(&sid_a, "cargo build", true))
            .await
            .unwrap();
        let gate_a = poll_waiting_gate(&client, &base, &token, &format!("codex:{sid_a}"), |_| true).await;
        let max_a = gate_a.max_expires_at_ms.expect("Codex lease cap");
        // The initial window is still the configured one; only "More time" moves past it.
        assert_eq!(
            max_a - gate_a.expires_at_ms,
            ((crate::gate::MAX_GATE_LEASE_SEC - crate::gate::DEFAULT_GATE_TIMEOUT_SEC) as i64)
                * 1000
        );
        assert!(extend(&gate_a).await.unwrap().status().is_success());

        // A client without lease support (old hook binary) is not extendable.
        let mut uds_b = UnixStream::connect(paths.socket_path()).await.unwrap();
        uds_b
            .write_all(&codex_gate_request_line(&sid_b, "cargo check", false))
            .await
            .unwrap();
        let gate_b = poll_waiting_gate(&client, &base, &token, &format!("codex:{sid_b}"), |_| true).await;
        assert_eq!(gate_b.max_expires_at_ms, None);
        assert_eq!(extend(&gate_b).await.unwrap().status(), StatusCode::UNPROCESSABLE_ENTITY);

        // A Codex session started before the gate rewrite still runs the handler it loaded then
        // (the old 75 s gate), so its gate keeps the fixed window; so does an id that is not a
        // UUID v7 (no creation time to compare).
        let mut uds_old = Vec::new();
        for (sid, cmd) in [
            (codex_v7_session_id(started - 60_000, 0xd), "cargo fmt"),
            ("cx-not-a-uuid".to_string(), "cargo tree"),
        ] {
            let mut uds = UnixStream::connect(paths.socket_path()).await.unwrap();
            uds.write_all(&codex_gate_request_line(&sid, cmd, true)).await.unwrap();
            let gate = poll_waiting_gate(&client, &base, &token, &format!("codex:{sid}"), |_| true).await;
            assert_eq!(gate.max_expires_at_ms, None, "{sid}");
            assert_eq!(extend(&gate).await.unwrap().status(), StatusCode::UNPROCESSABLE_ENTITY);
            uds_old.push(uds);
        }

        // A pre-lease install (75 s gate hook timeout): Codex would kill the hook long before an
        // extended deadline, so the lease is refused.
        let path = home.join(".codex/hooks.json");
        let mut root: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        root["hooks"]["PermissionRequest"][0]["hooks"][0]["timeout"] = serde_json::json!(75);
        std::fs::write(&path, serde_json::to_vec_pretty(&root).unwrap()).unwrap();
        assert!(!crate::hooks::codex_hooks::codex_gate_lease_ready(&home));
        let mut uds_c = UnixStream::connect(paths.socket_path()).await.unwrap();
        uds_c
            .write_all(&codex_gate_request_line(&sid_c, "cargo doc", true))
            .await
            .unwrap();
        let gate_c = poll_waiting_gate(&client, &base, &token, &format!("codex:{sid_c}"), |_| true).await;
        assert_eq!(gate_c.max_expires_at_ms, None);
        assert_eq!(extend(&gate_c).await.unwrap().status(), StatusCode::UNPROCESSABLE_ENTITY);
        drop((uds_a, uds_b, uds_c, uds_old));

        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
    }

    #[test]
    fn host_answer_scope_keeps_the_claude_tool_input_only_when_uncompacted() {
        let envelope = |payload: &serde_json::value::RawValue| RawHookEnvelope {
            agent: AgentKind::Claude,
            event_hint: "PostToolUse".into(),
            received_at_ms: 1_800_000_000_000,
            parent_pid: None,
            env_hints: Default::default(),
            payload: serde_json::from_str(payload.get()).unwrap(),
            usage_hint: None,
            outcome_detail: None,
            turn_end_hint: None,
            gate_lease: false,
        };
        let raw = |stdout: String| {
            serde_json::json!({
                "session_id": "cl-1",
                "hook_event_name": "PostToolUse",
                "permission_mode": "default",
                "transcript_path": "/tmp/t.jsonl",
                "cwd": "/tmp/repo",
                "tool_name": "Bash",
                "tool_input": { "command": "cargo test", "description": "Run tests" },
                "tool_response": { "stdout": stdout }
            })
            .to_string()
        };

        let small = crate::emit::prepare_wire_payload(raw("ok".into()).as_bytes()).unwrap();
        let scope = host_answer_scope(&envelope(&small)).unwrap();
        assert_eq!(scope.session_key, "claude:cl-1");
        assert_eq!(scope.tool_name.as_deref(), Some("Bash"));
        assert_eq!(scope.emitted_at_ms, 1_800_000_000_000);
        assert_eq!(
            scope.tool_input,
            Some(serde_json::json!({ "command": "cargo test", "description": "Run tests" }))
        );

        // Over the hook's budget the payload is compacted: it keeps `permission_mode` (approval
        // posture) but carries the compaction marker, so the (possibly truncated) input must not
        // be used to tell calls apart.
        let huge = "x".repeat(crate::emit::COMPACT_THRESHOLD_BYTES + 1024);
        let compacted = crate::emit::prepare_wire_payload(raw(huge).as_bytes()).unwrap();
        let compacted_env = envelope(&compacted);
        assert_eq!(compacted_env.payload["permission_mode"], "default");
        assert_eq!(compacted_env.payload[crate::emit::COMPACTED_MARKER_KEY], true);
        let scope = host_answer_scope(&compacted_env).unwrap();
        assert_eq!(scope.tool_name.as_deref(), Some("Bash"));
        assert_eq!(scope.tool_input, None);

        // An older emitter's compacted payload has neither marker key nor the compaction marker.
        let mut legacy: serde_json::Value = serde_json::from_str(compacted.get()).unwrap();
        let legacy_obj = legacy.as_object_mut().unwrap();
        legacy_obj.remove("permission_mode");
        legacy_obj.remove(crate::emit::COMPACTED_MARKER_KEY);
        let legacy_raw = serde_json::value::RawValue::from_string(legacy.to_string()).unwrap();
        let scope = host_answer_scope(&envelope(&legacy_raw)).unwrap();
        assert_eq!(scope.tool_input, None);
    }

    /// Codex runs `PermissionRequest` before its own prompt and never alongside it (CX9), so there
    /// is no tool-scoped clear: only the turn boundaries clear its gates, and only the gates of
    /// the thread that sent the boundary (every thread sends the root `session_id`). `SessionEnd`
    /// is left to the ended-session release (`session_ended`).
    #[test]
    fn host_answer_scope_clears_codex_gates_only_on_turn_and_session_boundaries() {
        let envelope = |event: &str, payload: &str| RawHookEnvelope {
            agent: AgentKind::Codex,
            event_hint: event.into(),
            received_at_ms: 1_800_000_000_000,
            parent_pid: None,
            env_hints: Default::default(),
            payload: serde_json::from_str(payload).unwrap(),
            usage_hint: None,
            outcome_detail: None,
            turn_end_hint: None,
            gate_lease: false,
        };
        for (event, fixture) in [
            ("UserPromptSubmit", include_str!("../tests/fixtures/codex_user_prompt_submit.json")),
            ("Stop", include_str!("../tests/fixtures/codex_stop.json")),
            ("Interrupt", include_str!("../tests/fixtures/codex_interrupt.json")),
        ] {
            let scope = host_answer_scope(&envelope(event, fixture))
                .unwrap_or_else(|| panic!("{event} must clear the session's Codex gates"));
            assert_eq!(scope.session_key, "codex:01a29339-2ea7-7c51-9bfa-d1eff7d6b729");
            assert_eq!(scope.tool_name, None, "{event}");
            assert_eq!(scope.tool_input, None, "{event}");
            assert_eq!(scope.emitted_at_ms, 1_800_000_000_000);
            assert!(scope.thread_scoped, "{event}");
            assert_eq!(scope.agent_id, None, "{event} is a main-thread boundary");
        }
        // A ThreadSpawn subagent's boundaries carry the root session_id plus its own agent_id.
        for (event, fixture) in [
            (
                "UserPromptSubmit",
                include_str!("../tests/fixtures/codex_subagent_user_prompt_submit.json"),
            ),
            ("SubagentStop", include_str!("../tests/fixtures/codex_subagent_stop.json")),
        ] {
            let scope = host_answer_scope(&envelope(event, fixture))
                .unwrap_or_else(|| panic!("subagent {event} must clear its own Codex gates"));
            assert_eq!(scope.session_key, "codex:01a29339-2ea7-7c51-9bfa-d1eff7d6b729");
            assert_eq!(scope.tool_name, None, "{event}");
            assert!(scope.thread_scoped, "{event}");
            assert_eq!(
                scope.agent_id.as_deref(),
                Some("01a2933a-1c22-7e31-9d4f-6b2a1f7c8d02"),
                "{event}"
            );
        }
        let post_tool = serde_json::json!({
            "session_id": "01a29339-2ea7-7c51-9bfa-d1eff7d6b729",
            "hook_event_name": "PostToolUse",
            "tool_name": "Bash",
            "tool_input": { "command": "touch sample.txt" },
            "tool_use_id": "call_78"
        })
        .to_string();
        for event in ["PostToolUse", "PreToolUse", "PermissionRequest", "Notification"] {
            assert!(host_answer_scope(&envelope(event, &post_tool)).is_none(), "{event}");
        }
        let session_end = include_str!("../tests/fixtures/codex_session_end.json");
        assert!(host_answer_scope(&envelope("SessionEnd", session_end)).is_none());
    }

    fn opencode_envelope(event: &str, payload: serde_json::Value) -> RawHookEnvelope {
        RawHookEnvelope {
            agent: AgentKind::Opencode,
            event_hint: event.into(),
            received_at_ms: 1_800_000_000_000,
            parent_pid: None,
            env_hints: Default::default(),
            payload,
            usage_hint: None,
            outcome_detail: None,
            turn_end_hint: None,
            gate_lease: false,
        }
    }

    /// The body herdall.js's V2 `setup()` sends for `event` (recorded from the spike 0.6 stream).
    fn opencode_v2_forwarded_body(event: &str) -> serde_json::Value {
        let all: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/opencode_v2_forwarded.json")).unwrap();
        all["forwarded"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["event"] == event)
            .unwrap_or_else(|| panic!("no forwarded {event}"))["body"]
            .clone()
    }

    /// OpenCode's own prompt stays live while the plugin gate waits (OC4, spike 0.6): a reply
    /// event clears the gate of the prompt it names, by request id, and a turn ending (V1
    /// `session.idle`/`session.error`, V2 `session.execution.*` endings) clears the session's.
    #[test]
    fn host_answer_scope_clears_opencode_gates_by_request_id_and_on_turn_endings() {
        let v1: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/opencode_v1_host_answers.json")).unwrap();
        for (event, session, request) in [
            ("permission.replied", "ses_d6cc1830cffe1H72iarMAAwb2e", "per_2933e7eb2001lp4mHzznY4vuQO"),
            ("question.replied", "ses_d6cc00930ffeFGxMhmXkpKX1PN", "que_2933ff8700017SL75M7eDBdjoA"),
            ("question.rejected", "ses_d6cbf8fe1ffep04Vw0jXFtVZrQ", "que_293407043001S4g9n1LTafl1vF"),
        ] {
            let scope = host_answer_scope(&opencode_envelope(event, v1[event].clone()))
                .unwrap_or_else(|| panic!("V1 {event} must clear its prompt's gate"));
            assert_eq!(scope.session_key, format!("opencode:{session}"), "{event}");
            assert_eq!(scope.request_id.as_deref(), Some(request), "{event}");
            assert_eq!(scope.tool_name, None, "{event}");
            assert!(!scope.thread_scoped, "{event}");
        }
        let v2_session = "opencode:ses_d6cc10dcbffeucxZTTEH82bSO2";
        for (event, request) in [
            ("permission.replied", "per_2933f02c8001hvlwl66jGom7Tq"),
            ("form.replied", "frm_1"),
            ("form.cancelled", "frm_1"),
        ] {
            let scope = host_answer_scope(&opencode_envelope(event, opencode_v2_forwarded_body(event)))
                .unwrap_or_else(|| panic!("V2 {event} must clear its prompt's gate"));
            assert_eq!(scope.session_key, v2_session, "{event}");
            assert_eq!(scope.request_id.as_deref(), Some(request), "{event}");
        }

        // Turn endings clear every gate of the session (no request id).
        let scope = host_answer_scope(&opencode_envelope("session.idle", v1["session.idle"].clone())).unwrap();
        assert_eq!(scope.session_key, "opencode:ses_d6cc1830cffe1H72iarMAAwb2e");
        assert_eq!(scope.request_id, None);
        assert_eq!(scope.tool_name, None);
        let error: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/opencode_session_error_api.json")).unwrap();
        let scope = host_answer_scope(&opencode_envelope("session.error", error)).unwrap();
        assert_eq!(scope.session_key, "opencode:ses_7f3a9c21e5ffQm2K8vXr1bN4tD");
        assert_eq!(scope.request_id, None);
        for event in [
            "session.execution.succeeded",
            "session.execution.failed",
            "session.execution.interrupted",
        ] {
            let scope = host_answer_scope(&opencode_envelope(event, opencode_v2_forwarded_body(event)))
                .unwrap_or_else(|| panic!("V2 {event} must clear the session's gates"));
            assert_eq!(scope.session_key, v2_session, "{event}");
            assert_eq!(scope.request_id, None, "{event}");
        }

        // A reply without its id matches nothing safely; other events clear nothing.
        let mut no_id = v1["permission.replied"].clone();
        no_id["properties"].as_object_mut().unwrap().remove("requestID");
        assert!(host_answer_scope(&opencode_envelope("permission.replied", no_id)).is_none());
        for event in ["session.execution.started", "permission.asked", "form.created"] {
            assert!(
                host_answer_scope(&opencode_envelope(event, opencode_v2_forwarded_body(event))).is_none(),
                "{event}"
            );
        }
        let tool_after = serde_json::json!({
            "event_type": "tool.execute.after",
            "session_id": "ses_d6cc1830cffe1H72iarMAAwb2e",
            "call_id": "call_fake_1",
            "tool": "bash"
        });
        assert!(host_answer_scope(&opencode_envelope("tool.execute.after", tool_after)).is_none());
        // The same names from another agent clear nothing.
        let mut claude = opencode_envelope("permission.replied", v1["permission.replied"].clone());
        claude.agent = AgentKind::Claude;
        assert!(host_answer_scope(&claude).is_none());
    }

    #[test]
    fn payload_session_id_reads_top_level_keys_then_the_opencode_properties_session() {
        let v1: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/opencode_v1_host_answers.json")).unwrap();
        assert_eq!(
            payload_session_id(&v1["question.rejected"]).as_deref(),
            Some("ses_d6cbf8fe1ffep04Vw0jXFtVZrQ")
        );
        assert_eq!(
            payload_session_id(&opencode_v2_forwarded_body("permission.asked")).as_deref(),
            Some("ses_d6cc10dcbffeucxZTTEH82bSO2")
        );
        // A top-level id wins; blank values are skipped.
        assert_eq!(
            payload_session_id(&serde_json::json!({
                "session_id": "top",
                "properties": {"sessionID": "nested"}
            }))
            .as_deref(),
            Some("top")
        );
        assert_eq!(
            payload_session_id(&serde_json::json!({
                "session_id": "  ",
                "properties": {"sessionID": "nested"}
            }))
            .as_deref(),
            Some("nested")
        );
        assert_eq!(payload_session_id(&serde_json::json!({"properties": {"sessionID": ""}})), None);
        assert_eq!(payload_session_id(&serde_json::json!({"properties": "ses_x"})), None);
    }

    /// Claude subagents run inside the main turn, so a Claude boundary still clears every gate of
    /// the session, a subagent's included; only Codex boundaries are thread-scoped.
    #[test]
    fn host_answer_scope_keeps_claude_boundaries_session_wide() {
        let payload = serde_json::json!({
            "session_id": "cl-1",
            "hook_event_name": "Stop",
            "permission_mode": "default",
            "stop_hook_active": false
        });
        let envelope = RawHookEnvelope {
            agent: AgentKind::Claude,
            event_hint: "Stop".into(),
            received_at_ms: 1_800_000_000_000,
            parent_pid: None,
            env_hints: Default::default(),
            payload,
            usage_hint: None,
            outcome_detail: None,
            turn_end_hint: None,
            gate_lease: false,
        };
        let scope = host_answer_scope(&envelope).unwrap();
        assert_eq!(scope.tool_name, None);
        assert!(!scope.thread_scoped);
        assert_eq!(scope.reason, GateEndReason::AnsweredOnHost);

        // The end of the session is no answer: a late phone hears that the agent moved on.
        let end = RawHookEnvelope { event_hint: "SessionEnd".into(), ..envelope };
        assert_eq!(host_answer_scope(&end).unwrap().reason, GateEndReason::SessionEnded);
    }

    /// A passive Codex hook line, built from a recorded Codex 0.179.0 payload fixture with its
    /// `session_id` replaced.
    fn codex_uds_line(event: &str, fixture: &str, session_id: &str) -> Vec<u8> {
        let mut payload: serde_json::Value = serde_json::from_str(fixture).unwrap();
        payload["session_id"] = serde_json::json!(session_id);
        let raw = serde_json::value::RawValue::from_string(payload.to_string()).unwrap();
        let env_hints = crate::protocol::EnvHints::default();
        let wire = crate::protocol::UdsHookWire::new(
            AgentKind::Codex,
            event,
            Utc::now().timestamp_millis(),
            None,
            &env_hints,
            &raw,
        );
        let mut line = serde_json::to_vec(&wire).unwrap();
        line.push(b'\n');
        line
    }

    /// A Codex gate left pending past its turn (IN1) is cleared by that turn's `Interrupt` or
    /// `Stop`, and a boundary of another session leaves it alone.
    #[tokio::test]
    async fn uds_codex_gate_is_cleared_by_interrupt_and_stop_of_its_session() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::UnixStream;

        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let server = start_daemon_server_with_home(paths.clone(), home, 0)
            .await
            .unwrap();
        let token = paths.read_token().unwrap();
        let base = format!("http://{}", server.http_addr);
        let client = reqwest::Client::new();
        client
            .post(format!("{base}/v1/admin/gate"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "enabled": true,
                "allow_local_mac": true,
                "add_agent": "codex"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let sock_path = paths.socket_path();
        let send_hook = |event: &'static str, fixture: &'static str, session_id: &'static str| {
            let sock_path = sock_path.clone();
            async move {
                let mut uds = UnixStream::connect(&sock_path).await.unwrap();
                uds.write_all(&codex_uds_line(event, fixture, session_id)).await.unwrap();
                uds.flush().await.unwrap();
            }
        };
        let expect_defer = |uds: UnixStream, what: &'static str| async move {
            let mut reader = BufReader::new(uds);
            let mut reply_line = String::new();
            tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut reply_line))
                .await
                .unwrap_or_else(|_| panic!("{what} never cleared the Codex gate"))
                .unwrap();
            let reply: GateWireReply = serde_json::from_str(reply_line.trim()).unwrap();
            assert_eq!(reply.decision, GateDecision::Defer, "{what}");
        };
        let interrupt = include_str!("../tests/fixtures/codex_interrupt.json");
        let stop = include_str!("../tests/fixtures/codex_stop.json");

        let mut uds_a = UnixStream::connect(&sock_path).await.unwrap();
        uds_a
            .write_all(&codex_gate_request_line("cx-turn-a", "touch sample.txt", false))
            .await
            .unwrap();
        poll_waiting_gate(&client, &base, &token, "codex:cx-turn-a", |_| true).await;
        let mut uds_b = UnixStream::connect(&sock_path).await.unwrap();
        uds_b
            .write_all(&codex_gate_request_line("cx-turn-b", "cargo build", false))
            .await
            .unwrap();
        poll_waiting_gate(&client, &base, &token, "codex:cx-turn-b", |_| true).await;

        // Another session's boundary leaves both gates pending.
        send_hook("Interrupt", interrupt, "cx-turn-other").await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(server.gate.pending_count(), 2);

        send_hook("Interrupt", interrupt, "cx-turn-a").await;
        expect_defer(uds_a, "Interrupt").await;
        assert_eq!(server.gate.pending_count(), 1);

        send_hook("Stop", stop, "cx-turn-b").await;
        expect_defer(uds_b, "Stop").await;
        assert_eq!(server.gate.pending_count(), 0);

        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
    }

    /// A line from herdall.js to the daemon: `herdall gate` for an asked prompt, `herdall emit`
    /// for everything else.
    fn opencode_uds_line(gate: bool, event: &str, payload: &serde_json::Value) -> Vec<u8> {
        let raw = serde_json::value::RawValue::from_string(payload.to_string()).unwrap();
        let env_hints = crate::protocol::EnvHints::default();
        let now = Utc::now().timestamp_millis();
        let wire = if gate {
            crate::protocol::UdsHookWire::new_gate(AgentKind::Opencode, event, now, None, &env_hints, &raw)
        } else {
            crate::protocol::UdsHookWire::new(AgentKind::Opencode, event, now, None, &env_hints, &raw)
        };
        let mut line = serde_json::to_vec(&wire).unwrap();
        line.push(b'\n');
        line
    }

    /// Answering in OpenCode removes the phone card at once (E2): the reply event cancels the
    /// gate of the prompt it names (a reply to another prompt leaves it), and the turn's
    /// `session.idle` clears whatever is left of the session.
    #[tokio::test]
    async fn uds_opencode_gate_is_cancelled_by_its_host_reply_and_by_the_turn_ending() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::UnixStream;

        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let server = start_daemon_server_with_home(paths.clone(), home, 0)
            .await
            .unwrap();
        let token = paths.read_token().unwrap();
        let base = format!("http://{}", server.http_addr);
        let client = reqwest::Client::new();
        client
            .post(format!("{base}/v1/admin/gate"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "enabled": true,
                "allow_local_mac": true,
                "add_agent": "opencode"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let sock_path = paths.socket_path();
        let send_hook = |event: &'static str, payload: serde_json::Value| {
            let sock_path = sock_path.clone();
            async move {
                let mut uds = UnixStream::connect(&sock_path).await.unwrap();
                uds.write_all(&opencode_uds_line(false, event, &payload)).await.unwrap();
                uds.flush().await.unwrap();
            }
        };
        let expect_answered = |uds: UnixStream, what: &'static str| async move {
            let mut reader = BufReader::new(uds);
            let mut reply_line = String::new();
            tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut reply_line))
                .await
                .unwrap_or_else(|_| panic!("{what} never cleared the OpenCode gate"))
                .unwrap();
            let reply: GateWireReply = serde_json::from_str(reply_line.trim()).unwrap();
            assert_eq!(reply.decision, GateDecision::Defer, "{what}");
        };
        let asked: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/opencode_v1_gate_events.json")).unwrap();
        let answers: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/opencode_v1_host_answers.json")).unwrap();
        let session = "ses_d6cc1830cffe1H72iarMAAwb2e";
        let session_key = format!("opencode:{session}");
        let body = |event: &serde_json::Value| {
            serde_json::json!({
                "event_type": event["type"],
                "properties": event["properties"],
                "cwd": "/Users/me/work/demo",
                "worktree": "/"
            })
        };
        let permission = body(&asked["events"][0]);
        // A second prompt of the same session (its question, moved into that session).
        let mut question = body(&asked["events"][1]);
        question["properties"]["sessionID"] = serde_json::json!(session);

        let mut uds_perm = UnixStream::connect(&sock_path).await.unwrap();
        uds_perm
            .write_all(&opencode_uds_line(true, "permission.asked", &permission))
            .await
            .unwrap();
        poll_waiting_gate(&client, &base, &token, &session_key, |_| true).await;
        let mut uds_question = UnixStream::connect(&sock_path).await.unwrap();
        uds_question
            .write_all(&opencode_uds_line(true, "question.asked", &question))
            .await
            .unwrap();
        for _ in 0..80 {
            if server.gate.pending_count() == 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert_eq!(server.gate.pending_count(), 2);

        // A reply to another prompt of the session leaves both gates pending.
        let mut other = answers["permission.replied"].clone();
        other["properties"]["requestID"] = serde_json::json!("per_2933e7eb2001someoneelse00");
        send_hook("permission.replied", other).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(server.gate.pending_count(), 2);

        // Allow in OpenCode's own prompt: that permission's card goes, the question stays.
        send_hook("permission.replied", answers["permission.replied"].clone()).await;
        expect_answered(uds_perm, "permission.replied").await;
        assert_eq!(server.gate.pending_count(), 1);

        // The turn ends: the session's remaining gate is cleared.
        send_hook("session.idle", answers["session.idle"].clone()).await;
        expect_answered(uds_question, "session.idle").await;
        assert_eq!(server.gate.pending_count(), 0);

        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
    }

    /// Every thread of a Codex multi-agent session sends the root `session_id`; a boundary clears
    /// only the gates of the thread that sent it. Subagent B's first `UserPromptSubmit` leaves
    /// subagent A's and the main thread's gates pending, the main thread's `Stop` clears only its
    /// own, and A's `SubagentStop` clears A's.
    #[tokio::test]
    async fn uds_codex_boundary_clears_only_the_gates_of_its_own_thread() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::UnixStream;

        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let server = start_daemon_server_with_home(paths.clone(), home, 0)
            .await
            .unwrap();
        let token = paths.read_token().unwrap();
        let base = format!("http://{}", server.http_addr);
        let client = reqwest::Client::new();
        client
            .post(format!("{base}/v1/admin/gate"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "enabled": true,
                "allow_local_mac": true,
                "add_agent": "codex"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let sock_path = paths.socket_path();
        let root = "01a29339-2ea7-7c51-9bfa-d1eff7d6b729";
        let sub_a = "01a2933a-0b11-7d20-8c3e-5a1f0e6b7c01";
        let sub_b = "01a2933a-1c22-7e31-9d4f-6b2a1f7c8d02";
        let send_hook = |event: &'static str, payload: serde_json::Value| {
            let sock_path = sock_path.clone();
            async move {
                let mut uds = UnixStream::connect(&sock_path).await.unwrap();
                uds.write_all(&codex_uds_line(event, &payload.to_string(), root)).await.unwrap();
                uds.flush().await.unwrap();
            }
        };
        let expect_defer = |uds: UnixStream, what: &'static str| async move {
            let mut reader = BufReader::new(uds);
            let mut reply_line = String::new();
            tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut reply_line))
                .await
                .unwrap_or_else(|_| panic!("{what} never cleared the Codex gate"))
                .unwrap();
            let reply: GateWireReply = serde_json::from_str(reply_line.trim()).unwrap();
            assert_eq!(reply.decision, GateDecision::Defer, "{what}");
        };
        let fixture = |raw: &str| serde_json::from_str::<serde_json::Value>(raw).unwrap();
        // Subagent B's prompt and subagent A's stop, from the ThreadSpawn payload shapes.
        let b_prompt = fixture(include_str!("../tests/fixtures/codex_subagent_user_prompt_submit.json"));
        let mut a_stop = fixture(include_str!("../tests/fixtures/codex_subagent_stop.json"));
        a_stop["agent_id"] = serde_json::json!(sub_a);
        let main_stop = fixture(include_str!("../tests/fixtures/codex_stop.json"));
        assert_eq!(b_prompt["agent_id"], sub_b);

        let mut uds_main = UnixStream::connect(&sock_path).await.unwrap();
        uds_main
            .write_all(&codex_thread_gate_request_line(root, None, "cargo build", false))
            .await
            .unwrap();
        let mut uds_a = UnixStream::connect(&sock_path).await.unwrap();
        uds_a
            .write_all(&codex_thread_gate_request_line(root, Some(sub_a), "touch a.txt", false))
            .await
            .unwrap();
        let key = format!("codex:{root}");
        for _ in 0..100 {
            if server.gate.pending_count() == 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(server.gate.pending_count(), 2, "both gates of {key} pending");

        send_hook("UserPromptSubmit", b_prompt).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(server.gate.pending_count(), 2, "a sibling's prompt cleared a gate");

        send_hook("Stop", main_stop).await;
        expect_defer(uds_main, "main-thread Stop").await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(server.gate.pending_count(), 1, "the main Stop cleared the subagent's gate");

        send_hook("SubagentStop", a_stop).await;
        expect_defer(uds_a, "SubagentStop").await;
        assert_eq!(server.gate.pending_count(), 0);

        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
    }

    /// One Claude UDS request line: a gate request (`gate`) or a passive hook event.
    fn claude_uds_line(gate: bool, event: &str, payload: serde_json::Value) -> Vec<u8> {
        let raw = serde_json::value::RawValue::from_string(payload.to_string()).unwrap();
        let env_hints = crate::protocol::EnvHints::default();
        let now = Utc::now().timestamp_millis();
        let wire = if gate {
            crate::protocol::UdsHookWire::new_gate(AgentKind::Claude, event, now, None, &env_hints, &raw)
        } else {
            crate::protocol::UdsHookWire::new(AgentKind::Claude, event, now, None, &env_hints, &raw)
        };
        let mut line = serde_json::to_vec(&wire).unwrap();
        line.push(b'\n');
        line
    }

    #[tokio::test]
    async fn uds_claude_gate_answered_in_the_terminal_is_cancelled_by_later_hook_events() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::UnixStream;

        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let server = start_daemon_server_with_home(paths.clone(), home, 0)
            .await
            .unwrap();
        let token = paths.read_token().unwrap();
        let base = format!("http://{}", server.http_addr);
        let client = reqwest::Client::new();
        client
            .post(format!("{base}/v1/admin/gate"))
            .bearer_auth(&token)
            .json(&serde_json::json!({ "enabled": true, "allow_local_mac": true }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let sock_path = paths.socket_path();
        let send_hook = |event: &'static str, payload: serde_json::Value| {
            let sock_path = sock_path.clone();
            async move {
                let mut uds = UnixStream::connect(&sock_path).await.unwrap();
                uds.write_all(&claude_uds_line(false, event, payload)).await.unwrap();
                uds.flush().await.unwrap();
            }
        };
        let audit_count = |needle: &str| {
            std::fs::read_to_string(paths.gate_audit_log_path())
                .unwrap_or_default()
                .lines()
                .filter(|l| l.contains(needle) && l.contains("\"actor\":\"answered_on_host\""))
                .count()
        };

        // A Bash permission gate that the user then answers in Claude's terminal dialog.
        let uds_bash = {
            let mut uds = UnixStream::connect(&sock_path).await.unwrap();
            uds.write_all(&claude_gate_request_line("cl-host-1", "cargo test", false))
                .await
                .unwrap();
            uds
        };
        let gate = poll_waiting_gate(&client, &base, &token, "claude:cl-host-1", |_| true).await;

        // Another tool finishing in the same session leaves the gate pending.
        send_hook(
            "PostToolUse",
            serde_json::json!({
                "session_id": "cl-host-1",
                "hook_event_name": "PostToolUse",
                "tool_name": "Edit",
                "tool_input": { "file_path": "/tmp/demo-repo/a.rs" }
            }),
        )
        .await;
        // So does a parallel call of the same tool with a different, intact input.
        send_hook(
            "PostToolUse",
            serde_json::json!({
                "session_id": "cl-host-1",
                "hook_event_name": "PostToolUse",
                "permission_mode": "default",
                "tool_name": "Bash",
                "tool_input": { "command": "git status" },
                "tool_response": { "stdout": "clean" }
            }),
        )
        .await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(server.gate.pending_count(), 1);
        assert_eq!(audit_count(&gate.gate_id), 0);

        // The same call finishing means it was answered at the computer: the gate defers at once,
        // while its hook socket is still open (no terminal EOF involved).
        let started = Instant::now();
        send_hook(
            "PostToolUse",
            serde_json::json!({
                "session_id": "cl-host-1",
                "hook_event_name": "PostToolUse",
                "permission_mode": "default",
                "tool_name": "Bash",
                "tool_input": { "command": "cargo test" },
                "tool_response": { "stdout": "ok" }
            }),
        )
        .await;
        let mut reader = BufReader::new(uds_bash);
        let mut reply_line = String::new();
        tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut reply_line))
            .await
            .expect("gate answered on the host never deferred")
            .unwrap();
        let elapsed = started.elapsed();
        let reply: GateWireReply = serde_json::from_str(reply_line.trim()).unwrap();
        assert_eq!(reply.decision, GateDecision::Defer);
        assert!(elapsed < Duration::from_millis(100), "deferred after {elapsed:?}");
        assert_eq!(audit_count(&gate.gate_id), 1);
        assert_eq!(server.gate.pending_count(), 0);

        // An Elicitation gate never sees a PostToolUse; the turn ending (Stop) cancels it.
        let mut uds_elicit = UnixStream::connect(&sock_path).await.unwrap();
        uds_elicit
            .write_all(&claude_uds_line(
                true,
                "Elicitation",
                serde_json::json!({
                    "session_id": "cl-host-2",
                    "cwd": "/tmp/demo-repo",
                    "hook_event_name": "Elicitation",
                    "mcp_server_name": "deploy",
                    "message": "Which environment?",
                    "requested_schema": {
                        "type": "object",
                        "properties": { "env": { "type": "string" } }
                    }
                }),
            ))
            .await
            .unwrap();
        let elicit = poll_waiting_gate(&client, &base, &token, "claude:cl-host-2", |_| true).await;
        send_hook(
            "Stop",
            serde_json::json!({ "session_id": "cl-host-2", "hook_event_name": "Stop" }),
        )
        .await;
        let mut reader = BufReader::new(uds_elicit);
        let mut reply_line = String::new();
        tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut reply_line))
            .await
            .expect("elicitation gate never deferred on Stop")
            .unwrap();
        let reply: GateWireReply = serde_json::from_str(reply_line.trim()).unwrap();
        assert_eq!(reply.decision, GateDecision::Defer);
        assert_eq!(audit_count(&elicit.gate_id), 1);
        assert_eq!(server.gate.pending_count(), 0);

        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
    }

    /// Polls `/v1/sessions` until `session_key` satisfies `pred`, then returns that snapshot.
    async fn poll_session(
        client: &reqwest::Client,
        base: &str,
        token: &str,
        session_key: &str,
        what: &str,
        pred: impl Fn(&SessionSnapshot) -> bool,
    ) -> SessionSnapshot {
        for _ in 0..80 {
            let list: SessionsResponse = client
                .get(format!("{base}/v1/sessions"))
                .bearer_auth(token)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            if let Some(sess) = list
                .sessions
                .into_iter()
                .find(|s| s.session_key == session_key)
                .filter(|s| pred(s))
            {
                return sess;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("{session_key} never showed {what}");
    }

    /// A denied Gemini BeforeTool never gets an AfterTool (GM8), so the phone Deny closes the
    /// gated tool span itself: a failed `ToolFinished` ("denied via Herdall") for that tool.
    #[tokio::test]
    async fn uds_gemini_gate_deny_closes_the_denied_tool_span() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::UnixStream;

        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let server = start_daemon_server_with_home(paths.clone(), home, 0)
            .await
            .unwrap();
        let token = paths.read_token().unwrap();
        let base = format!("http://{}", server.http_addr);
        let client = reqwest::Client::new();
        client
            .post(format!("{base}/v1/admin/gate"))
            .bearer_auth(&token)
            .json(&serde_json::json!({ "enabled": true, "allow_local_mac": true, "add_agent": "gemini" }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();

        let line = |gate: bool, event: &str, payload: serde_json::Value| {
            let raw = serde_json::value::RawValue::from_string(payload.to_string()).unwrap();
            let now = Utc::now().timestamp_millis();
            let hints = crate::protocol::EnvHints::default();
            let wire = if gate {
                crate::protocol::UdsHookWire::new_gate(AgentKind::Gemini, event, now, None, &hints, &raw)
            } else {
                crate::protocol::UdsHookWire::new(AgentKind::Gemini, event, now, None, &hints, &raw)
            };
            let mut out = serde_json::to_vec(&wire).unwrap();
            out.push(b'\n');
            out
        };
        let sock = paths.socket_path();
        let mut prompt = UnixStream::connect(&sock).await.unwrap();
        prompt
            .write_all(&line(
                false,
                "BeforeAgent",
                serde_json::json!({
                    "session_id": "g-deny", "cwd": "/tmp/demo-repo",
                    "hook_event_name": "BeforeAgent", "prompt": "Deploy it"
                }),
            ))
            .await
            .unwrap();
        prompt.flush().await.unwrap();
        poll_session(&client, &base, &token, "gemini:g-deny", "a running turn", |s| {
            s.status == crate::protocol::SessionStatus::Running
        })
        .await;

        // Gemini 0.34 BeforeTool payload (`hookEventHandler.js` `fireBeforeToolEvent`). The
        // installed `*` emit hook and the gate hook both receive it, in parallel (GM8), with no
        // call id; together they must still open one tool span.
        let before_tool = serde_json::json!({
            "session_id": "g-deny",
            "transcript_path": "/tmp/t.json",
            "cwd": "/tmp/demo-repo",
            "hook_event_name": "BeforeTool",
            "timestamp": "2026-12-20T12:00:00.000Z",
            "tool_name": "run_shell_command",
            "tool_input": { "command": "npm run deploy", "description": "Deploy" }
        });
        let mut emit = UnixStream::connect(&sock).await.unwrap();
        emit.write_all(&line(false, "BeforeTool", before_tool.clone()))
            .await
            .unwrap();
        emit.flush().await.unwrap();
        poll_session(&client, &base, &token, "gemini:g-deny", "the emitted tool", |s| {
            s.active_tools.iter().any(|t| t.name == "run_shell_command")
        })
        .await;
        let mut uds = UnixStream::connect(&sock).await.unwrap();
        uds.write_all(&line(true, "BeforeTool", before_tool)).await.unwrap();
        let gate = poll_waiting_gate(&client, &base, &token, "gemini:g-deny", |_| true).await;
        let snap = poll_session(&client, &base, &token, "gemini:g-deny", "the gated tool", |s| {
            s.active_tools.iter().any(|t| t.name == "run_shell_command")
        })
        .await;
        assert_eq!(snap.active_tools.len(), 1, "{:?}", snap.active_tools);
        client
            .post(format!("{base}/v1/gate/decide"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "gate_id": gate.gate_id,
                "payload_digest": gate.payload_digest,
                "decision": "deny"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let mut reply = String::new();
        tokio::time::timeout(Duration::from_secs(5), BufReader::new(uds).read_line(&mut reply))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            serde_json::from_str::<GateWireReply>(reply.trim()).unwrap().decision,
            GateDecision::Deny
        );
        let closed = poll_session(&client, &base, &token, "gemini:g-deny", "a closed tool span", |s| {
            s.active_tools.is_empty() && s.waiting.is_none()
        })
        .await;
        assert_eq!(closed.last_error.as_deref(), Some("denied via Herdall"));
        assert_eq!(closed.status, crate::protocol::SessionStatus::Running);

        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn uds_gate_records_why_each_approval_fell_back_to_the_computer() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::UnixStream;

        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let server = start_daemon_server_with_home(paths.clone(), home, 0)
            .await
            .unwrap();
        let token = paths.read_token().unwrap();
        let base = format!("http://{}", server.http_addr);
        let client = reqwest::Client::new();
        let set_gate_enabled = |enabled: bool| {
            let client = client.clone();
            let url = format!("{base}/v1/admin/gate");
            let token = token.clone();
            async move {
                client
                    .post(url)
                    .bearer_auth(token)
                    .json(&serde_json::json!({ "enabled": enabled, "allow_local_mac": true }))
                    .send()
                    .await
                    .unwrap()
                    .error_for_status()
                    .unwrap();
            }
        };
        set_gate_enabled(true).await;
        let sock_path = paths.socket_path();
        let open_gate = |session_id: &'static str, command: &'static str| {
            let sock_path = sock_path.clone();
            async move {
                let mut uds = UnixStream::connect(&sock_path).await.unwrap();
                uds.write_all(&claude_gate_request_line(session_id, command, false))
                    .await
                    .unwrap();
                uds
            }
        };
        let send_hook = |event: &'static str, payload: serde_json::Value| {
            let sock_path = sock_path.clone();
            async move {
                let mut uds = UnixStream::connect(&sock_path).await.unwrap();
                uds.write_all(&claude_uds_line(false, event, payload)).await.unwrap();
                uds.flush().await.unwrap();
            }
        };
        let read_reply = |uds: UnixStream, what: &'static str| async move {
            let mut line = String::new();
            tokio::time::timeout(Duration::from_secs(5), BufReader::new(uds).read_line(&mut line))
                .await
                .unwrap_or_else(|_| panic!("{what}: no reply"))
                .unwrap();
            serde_json::from_str::<GateWireReply>(line.trim()).unwrap()
        };
        let fallback_of = |s: &SessionSnapshot| {
            s.last_gate_fallback
                .as_ref()
                .map(|f| (f.gate_id.clone(), f.reason.clone()))
        };

        // timeout: the window ends with no decision.
        server.gate.set_initial_window_ms_for_test(1_000);
        let uds = open_gate("cl-fb-timeout", "cargo test").await;
        let gate = poll_waiting_gate(&client, &base, &token, "claude:cl-fb-timeout", |_| true).await;
        server.gate.set_initial_window_ms_for_test(0);
        assert_eq!(read_reply(uds, "timeout").await.decision, GateDecision::Defer);
        let snap = poll_session(&client, &base, &token, "claude:cl-fb-timeout", "a fallback", |s| {
            s.last_gate_fallback.is_some()
        })
        .await;
        assert_eq!(fallback_of(&snap), Some((gate.gate_id.clone(), "timeout".into())));
        assert!(snap.waiting.as_ref().and_then(|w| w.gate.as_ref()).is_none());

        // The next prompt clears it.
        send_hook(
            "UserPromptSubmit",
            serde_json::json!({
                "session_id": "cl-fb-timeout", "cwd": "/tmp/demo-repo",
                "hook_event_name": "UserPromptSubmit", "prompt": "Try a smaller test"
            }),
        )
        .await;
        poll_session(&client, &base, &token, "claude:cl-fb-timeout", "a cleared fallback", |s| {
            s.last_gate_fallback.is_none()
        })
        .await;

        // terminal_eof: the hook went away (the user answered in the terminal).
        let uds = open_gate("cl-fb-eof", "cargo build").await;
        let gate = poll_waiting_gate(&client, &base, &token, "claude:cl-fb-eof", |_| true).await;
        drop(uds);
        let snap = poll_session(&client, &base, &token, "claude:cl-fb-eof", "a fallback", |s| {
            s.last_gate_fallback.is_some()
        })
        .await;
        assert_eq!(fallback_of(&snap), Some((gate.gate_id, "answered_on_host".into())));

        // unexpected_peer_data: a stray byte after the request line.
        let mut uds = open_gate("cl-fb-peer", "cargo doc").await;
        let gate = poll_waiting_gate(&client, &base, &token, "claude:cl-fb-peer", |_| true).await;
        uds.write_all(b"x").await.unwrap();
        uds.flush().await.unwrap();
        assert_eq!(read_reply(uds, "peer data").await.decision, GateDecision::Defer);
        let snap = poll_session(&client, &base, &token, "claude:cl-fb-peer", "a fallback", |s| {
            s.last_gate_fallback.is_some()
        })
        .await;
        assert_eq!(fallback_of(&snap), Some((gate.gate_id, "answered_on_host".into())));

        // answered_on_host: PostToolUse clears the wait before the gate's own end is recorded,
        // and the fallback is still recorded.
        let uds = open_gate("cl-fb-host", "cargo fmt").await;
        let gate = poll_waiting_gate(&client, &base, &token, "claude:cl-fb-host", |_| true).await;
        send_hook(
            "PostToolUse",
            serde_json::json!({
                "session_id": "cl-fb-host", "cwd": "/tmp/demo-repo",
                "hook_event_name": "PostToolUse", "permission_mode": "default",
                "tool_name": "Bash", "tool_input": { "command": "cargo fmt" },
                "tool_response": { "stdout": "" }
            }),
        )
        .await;
        assert_eq!(read_reply(uds, "host answer").await.decision, GateDecision::Defer);
        let snap = poll_session(&client, &base, &token, "claude:cl-fb-host", "a fallback", |s| {
            s.last_gate_fallback.is_some()
        })
        .await;
        assert_eq!(fallback_of(&snap), Some((gate.gate_id, "answered_on_host".into())));
        assert!(snap.waiting.is_none(), "PostToolUse already cleared the wait");
        assert_ne!(snap.status, crate::protocol::SessionStatus::WaitingInput);

        // A remote decision is not a fallback, and the new gate clears the previous fallback.
        let uds = open_gate("cl-fb-host", "cargo clippy").await;
        let gate = poll_waiting_gate(&client, &base, &token, "claude:cl-fb-host", |_| true).await;
        let snap = poll_session(&client, &base, &token, "claude:cl-fb-host", "the new gate", |s| {
            s.waiting.as_ref().and_then(|w| w.gate.as_ref()).is_some()
        })
        .await;
        assert_eq!(snap.last_gate_fallback, None);
        client
            .post(format!("{base}/v1/gate/decide"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "gate_id": gate.gate_id,
                "payload_digest": gate.payload_digest,
                "decision": "allow"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        assert_eq!(read_reply(uds, "allow").await.decision, GateDecision::Allow);
        let snap = poll_session(&client, &base, &token, "claude:cl-fb-host", "a cleared gate", |s| {
            s.waiting.as_ref().and_then(|w| w.gate.as_ref()).is_none()
        })
        .await;
        assert_eq!(snap.last_gate_fallback, None);

        // shutdown: turning approvals off releases open gates.
        let uds = open_gate("cl-fb-off", "cargo bench").await;
        let gate = poll_waiting_gate(&client, &base, &token, "claude:cl-fb-off", |_| true).await;
        set_gate_enabled(false).await;
        assert_eq!(read_reply(uds, "gate disabled").await.decision, GateDecision::Defer);
        let snap = poll_session(&client, &base, &token, "claude:cl-fb-off", "a fallback", |s| {
            s.last_gate_fallback.is_some()
        })
        .await;
        assert_eq!(fallback_of(&snap), Some((gate.gate_id, "shutdown".into())));
        set_gate_enabled(true).await;

        // The sweeper releases the gate of a session that ended (Codex: no host-answer cancel).
        client
            .post(format!("{base}/v1/admin/gate"))
            .bearer_auth(&token)
            .json(&serde_json::json!({ "enabled_agents": ["claude", "codex"] }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let codex_payload = |event: &str| {
            serde_json::json!({
                "session_id": "cx-fb-end", "cwd": "/tmp/demo-repo", "hook_event_name": event,
                "tool_name": "Bash", "tool_input": { "command": "make deploy" }
            })
        };
        let codex_line = |gate: bool, event: &str| {
            let raw = serde_json::value::RawValue::from_string(codex_payload(event).to_string())
                .unwrap();
            let env_hints = crate::protocol::EnvHints::default();
            let now = Utc::now().timestamp_millis();
            let wire = if gate {
                crate::protocol::UdsHookWire::new_gate(AgentKind::Codex, event, now, None, &env_hints, &raw)
            } else {
                crate::protocol::UdsHookWire::new(AgentKind::Codex, event, now, None, &env_hints, &raw)
            };
            let mut line = serde_json::to_vec(&wire).unwrap();
            line.push(b'\n');
            line
        };
        let mut uds = UnixStream::connect(&sock_path).await.unwrap();
        uds.write_all(&codex_line(true, "PermissionRequest")).await.unwrap();
        poll_waiting_gate(&client, &base, &token, "codex:cx-fb-end", |_| true).await;
        let mut end = UnixStream::connect(&sock_path).await.unwrap();
        end.write_all(&codex_line(false, "SessionEnd")).await.unwrap();
        end.flush().await.unwrap();
        assert_eq!(read_reply(uds, "ended session").await.decision, GateDecision::Defer);
        assert_eq!(server.gate.pending_count(), 0);
        let audit = std::fs::read_to_string(paths.gate_audit_log_path()).unwrap();
        assert_eq!(audit.matches("\"actor\":\"session_ended\"").count(), 1);

        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
    }

    async fn poll_waiting_gate(
        client: &reqwest::Client,
        base: &str,
        token: &str,
        session_key: &str,
        pred: impl Fn(&crate::protocol::PendingGateInfo) -> bool,
    ) -> crate::protocol::PendingGateInfo {
        for _ in 0..80 {
            let list: SessionsResponse = client
                .get(format!("{base}/v1/sessions"))
                .bearer_auth(token)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            if let Some(g) = list
                .sessions
                .iter()
                .find(|s| s.session_key == session_key)
                .and_then(|s| s.waiting.as_ref())
                .and_then(|w| w.gate.clone())
                .filter(|g| pred(g))
            {
                return g;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("waiting.gate never matched on {session_key}");
    }

    fn claude_line_with_hints(
        gate: bool,
        event: &str,
        env_hints: &crate::protocol::EnvHints,
        payload: serde_json::Value,
    ) -> Vec<u8> {
        let raw = serde_json::value::RawValue::from_string(payload.to_string()).unwrap();
        let now = Utc::now().timestamp_millis();
        let wire = if gate {
            crate::protocol::UdsHookWire::new_gate(AgentKind::Claude, event, now, None, env_hints, &raw)
        } else {
            crate::protocol::UdsHookWire::new(AgentKind::Claude, event, now, None, env_hints, &raw)
        };
        let mut line = serde_json::to_vec(&wire).unwrap();
        line.push(b'\n');
        line
    }

    #[tokio::test]
    async fn uds_gate_of_a_subagent_ghost_stays_decidable_after_the_ghost_folds_into_its_parent() {
        use crate::protocol::{EnvHints, ProcessIdentity};
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::UnixStream;

        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let server = start_daemon_server_with_home(paths.clone(), home, 0)
            .await
            .unwrap();
        let token = paths.read_token().unwrap();
        let base = format!("http://{}", server.http_addr);
        let client = reqwest::Client::new();
        client
            .post(format!("{base}/v1/admin/gate"))
            .bearer_auth(&token)
            .json(&serde_json::json!({ "enabled": true, "allow_local_mac": true }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let sock_path = paths.socket_path();
        let parent_proc = ProcessIdentity { pid: 9_100, start_time_usec: 9_100_000 };
        let child_proc = ProcessIdentity { pid: 9_200, start_time_usec: 9_200_000 };

        // The child's gate opens before its parent is known, on the child's own ghost session.
        let mut uds = UnixStream::connect(&sock_path).await.unwrap();
        uds.write_all(&claude_line_with_hints(
            true,
            "PermissionRequest",
            &EnvHints {
                agent_proc: Some(child_proc),
                ancestor_procs: vec![parent_proc],
                ..EnvHints::default()
            },
            serde_json::json!({
                "session_id": "cl-ghost", "cwd": "/repo/fold/api",
                "hook_event_name": "PermissionRequest",
                "tool_name": "Bash", "tool_input": { "command": "rm -rf build" }
            }),
        ))
        .await
        .unwrap();
        let gate = poll_waiting_gate(&client, &base, &token, "claude:cl-ghost", |_| true).await;

        // The parent's delegating tool call folds the ghost into the parent (SessionRemoved).
        let mut parent = UnixStream::connect(&sock_path).await.unwrap();
        parent
            .write_all(&claude_line_with_hints(
                false,
                "PreToolUse",
                &EnvHints {
                    agent_proc: Some(parent_proc),
                    project_root_hint: Some("/repo/fold".into()),
                    ..EnvHints::default()
                },
                serde_json::json!({
                    "session_id": "cl-parent", "cwd": "/repo/fold",
                    "hook_event_name": "PreToolUse", "tool_name": "Bash",
                    "tool_use_id": "bash-fold", "tool_input": { "command": "cd api && claude" }
                }),
            ))
            .await
            .unwrap();
        parent.flush().await.unwrap();
        let carried = poll_waiting_gate(&client, &base, &token, "claude:cl-parent", |g| {
            g.gate_id == gate.gate_id
        })
        .await;
        assert_eq!(carried.payload_digest, gate.payload_digest);
        let list: SessionsResponse = client
            .get(format!("{base}/v1/sessions"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(!list.sessions.iter().any(|s| s.session_key == "claude:cl-ghost"));

        // Give the sweeper time to see the removal: the gate is still pending and decidable.
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(server.gate.pending_count(), 1);
        client
            .post(format!("{base}/v1/gate/decide"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "gate_id": gate.gate_id,
                "payload_digest": gate.payload_digest,
                "decision": "allow"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let mut line = String::new();
        tokio::time::timeout(Duration::from_secs(5), BufReader::new(uds).read_line(&mut line))
            .await
            .expect("no reply to the folded gate")
            .unwrap();
        let reply: GateWireReply = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(reply.decision, GateDecision::Allow);
        // The decision clears the card the parent carried for the folded ghost.
        poll_session(&client, &base, &token, "claude:cl-parent", "a cleared gate", |s| {
            s.waiting.as_ref().and_then(|w| w.gate.as_ref()).is_none()
        })
        .await;
        let audit = std::fs::read_to_string(paths.gate_audit_log_path()).unwrap();
        assert_eq!(audit.matches("\"actor\":\"session_ended\"").count(), 0);

        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn uds_gate_released_at_daemon_shutdown_reports_a_shutdown_fallback_after_restart() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::UnixStream;

        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let server = start_daemon_server_with_home(paths.clone(), home.clone(), 0)
            .await
            .unwrap();
        let token = paths.read_token().unwrap();
        let base = format!("http://{}", server.http_addr);
        let client = reqwest::Client::new();
        client
            .post(format!("{base}/v1/admin/gate"))
            .bearer_auth(&token)
            .json(&serde_json::json!({ "enabled": true, "allow_local_mac": true }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let mut uds = UnixStream::connect(paths.socket_path()).await.unwrap();
        uds.write_all(&claude_gate_request_line("cl-fb-restart", "cargo publish", false))
            .await
            .unwrap();
        let gate = poll_waiting_gate(&client, &base, &token, "claude:cl-fb-restart", |_| true).await;

        let _ = server.shutdown_tx.send(());
        let mut line = String::new();
        tokio::time::timeout(Duration::from_secs(5), BufReader::new(&mut uds).read_line(&mut line))
            .await
            .expect("no reply at shutdown")
            .unwrap();
        let reply: GateWireReply = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(reply.decision, GateDecision::Defer);
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
        let audit = std::fs::read_to_string(paths.gate_audit_log_path()).unwrap();
        assert_eq!(audit.matches("\"actor\":\"daemon_shutdown\"").count(), 1);

        let server = start_daemon_server_with_home(paths.clone(), home, 0)
            .await
            .unwrap();
        let base = format!("http://{}", server.http_addr);
        let token = paths.read_token().unwrap();
        let snap = poll_session(&client, &base, &token, "claude:cl-fb-restart", "a fallback", |s| {
            s.last_gate_fallback.is_some()
        })
        .await;
        let fallback = snap.last_gate_fallback.unwrap();
        assert_eq!(fallback.gate_id, gate.gate_id);
        assert_eq!(fallback.reason, "shutdown");
        assert!(snap.waiting.as_ref().and_then(|w| w.gate.as_ref()).is_none());

        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn uds_gate_lease_extends_claude_gates_and_defers_unextended_ones_on_time() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::UnixStream;

        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        install_claude_hooks_for_test(&home, &paths);
        let server = start_daemon_server_with_home(paths.clone(), home.clone(), 0)
            .await
            .unwrap();
        // Shrink the initial window so the "original deadline" passes within the test.
        const WINDOW_MS: i64 = 2_500;
        server.gate.set_initial_window_ms_for_test(WINDOW_MS);
        let token = paths.read_token().unwrap();
        let base = format!("http://{}", server.http_addr);
        let client = reqwest::Client::new();
        // Enabling the gate re-writes the installed Claude hooks with the lease timeout.
        client
            .post(format!("{base}/v1/admin/gate"))
            .bearer_auth(&token)
            .json(&serde_json::json!({ "enabled": true, "allow_local_mac": true }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        assert!(crate::hooks::claude_version::claude_gate_lease_ready(&home));
        let sock_path = paths.socket_path();
        let extend = |gate_id: String, digest: String| {
            let client = client.clone();
            let url = format!("{base}/v1/gate/extend");
            let token = token.clone();
            async move {
                client
                    .post(url)
                    .bearer_auth(token)
                    .json(&serde_json::json!({ "gate_id": gate_id, "payload_digest": digest }))
                    .send()
                    .await
                    .unwrap()
            }
        };

        // A: lease-capable Claude gate that gets extended once. B: same, never extended.
        // C: Claude gate from a client without lease support.
        let mut uds_a = UnixStream::connect(&sock_path).await.unwrap();
        uds_a
            .write_all(&claude_gate_request_line("cl-lease-a", "cargo build", true))
            .await
            .unwrap();
        let b_started = Instant::now();
        let mut uds_b = UnixStream::connect(&sock_path).await.unwrap();
        uds_b
            .write_all(&claude_gate_request_line("cl-lease-b", "cargo check", true))
            .await
            .unwrap();
        let mut uds_c = UnixStream::connect(&sock_path).await.unwrap();
        uds_c
            .write_all(&claude_gate_request_line("cl-lease-c", "cargo doc", false))
            .await
            .unwrap();
        let gate_a = poll_waiting_gate(&client, &base, &token, "claude:cl-lease-a", |_| true).await;
        let gate_b = poll_waiting_gate(&client, &base, &token, "claude:cl-lease-b", |_| true).await;
        let gate_c = poll_waiting_gate(&client, &base, &token, "claude:cl-lease-c", |_| true).await;
        let max_a = gate_a.max_expires_at_ms.expect("lease-capable gate exposes its cap");
        assert_eq!(
            max_a - gate_a.expires_at_ms,
            (crate::gate::MAX_GATE_LEASE_SEC as i64) * 1000 - WINDOW_MS
        );
        assert!(gate_b.max_expires_at_ms.is_some());
        assert_eq!(gate_c.max_expires_at_ms, None);

        // C cannot be extended; a wrong digest on A is a conflict and does not consume it.
        let resp = extend(gate_c.gate_id.clone(), gate_c.payload_digest.clone()).await;
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let resp = extend(gate_a.gate_id.clone(), "0000".into()).await;
        assert_eq!(resp.status(), StatusCode::CONFLICT);

        // Extend A once: the response, the hook's lease line and the snapshot all agree.
        let ext: GateExtendResponse = extend(gate_a.gate_id.clone(), gate_a.payload_digest.clone())
            .await
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(ext.ok);
        assert_eq!(ext.max_expires_at_ms, max_a);
        assert!(ext.expires_at_ms >= gate_a.expires_at_ms + 60_000);
        let mut reader_a = BufReader::new(uds_a);
        let mut lease_line = String::new();
        tokio::time::timeout(Duration::from_secs(2), reader_a.read_line(&mut lease_line))
            .await
            .expect("lease line timed out")
            .unwrap();
        let lease: crate::gate::GateLeaseLine = serde_json::from_str(lease_line.trim()).unwrap();
        assert_eq!(lease.lease_until_ms, ext.expires_at_ms);
        poll_waiting_gate(&client, &base, &token, "claude:cl-lease-a", |g| {
            g.expires_at_ms == ext.expires_at_ms
        })
        .await;

        // B and C were not extended: both defer once their original window ends.
        for (uds, name) in [(&mut uds_b, "B"), (&mut uds_c, "C")] {
            let mut line = String::new();
            tokio::time::timeout(Duration::from_secs(5), BufReader::new(uds).read_line(&mut line))
                .await
                .unwrap_or_else(|_| panic!("gate {name} never deferred"))
                .unwrap();
            let reply: GateWireReply = serde_json::from_str(line.trim()).unwrap();
            assert_eq!(reply.decision, GateDecision::Defer, "gate {name}");
        }
        assert!(b_started.elapsed() >= Duration::from_millis((WINDOW_MS - 200) as u64));

        // A outlives its original deadline and still resolves with the remote decision.
        let wait_ms = gate_a.expires_at_ms + 300 - Utc::now().timestamp_millis();
        if wait_ms > 0 {
            tokio::time::sleep(Duration::from_millis(wait_ms as u64)).await;
        }
        client
            .post(format!("{base}/v1/gate/decide"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "gate_id": gate_a.gate_id,
                "payload_digest": gate_a.payload_digest,
                "decision": "allow"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let mut reply_line = String::new();
        tokio::time::timeout(Duration::from_secs(2), reader_a.read_line(&mut reply_line))
            .await
            .expect("gate A reply timed out")
            .unwrap();
        let reply: GateWireReply = serde_json::from_str(reply_line.trim()).unwrap();
        assert_eq!(reply.decision, GateDecision::Allow);

        // D: the real blocking hook client rides the lease line past its own initial timeout.
        let d_line = claude_gate_request_line("cl-lease-d", "cargo fmt", true);
        let d_sock = sock_path.clone();
        let hook = tokio::task::spawn_blocking(move || {
            use std::io::Write;
            let mut stream = std::os::unix::net::UnixStream::connect(d_sock).unwrap();
            stream.write_all(&d_line).unwrap();
            crate::gate::await_gate_reply(stream, Duration::from_millis(1_000))
        });
        let gate_d = poll_waiting_gate(&client, &base, &token, "claude:cl-lease-d", |_| true).await;
        extend(gate_d.gate_id.clone(), gate_d.payload_digest.clone())
            .await
            .error_for_status()
            .unwrap();
        tokio::time::sleep(Duration::from_millis(1_500)).await;
        assert!(!hook.is_finished(), "lease line must keep the hook client waiting");
        client
            .post(format!("{base}/v1/gate/decide"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "gate_id": gate_d.gate_id,
                "payload_digest": gate_d.payload_digest,
                "decision": "allow"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let d_reply = tokio::time::timeout(Duration::from_secs(3), hook)
            .await
            .expect("hook client never returned")
            .unwrap();
        assert_eq!(d_reply, Some(GateWireReply::allow()));

        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn phase_4a_admin_teleport_host_power_and_deny_with_reason_end_to_end() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let server = start_daemon_server_with_home(paths.clone(), tmp.path().to_path_buf(), 0)
            .await
            .unwrap();
        let token = std::fs::read_to_string(paths.token_path())
            .unwrap()
            .trim()
            .to_string();
        let base = format!("http://{}", server.http_addr);
        let client = reqwest::Client::new();

        // Enable local Mac gate
        client
            .post(format!("{base}/v1/admin/gate"))
            .bearer_auth(&token)
            .json(&serde_json::json!({ "enabled": true, "allow_local_mac": true, "timeout_sec": 30 }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();

        // Update host power via loopback admin endpoint & verify A2UI /host/power
        client
            .put(format!("{base}/v1/admin/host-power"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "on_ac": true,
                "battery_pct": 92,
                "awake_guard_active": true,
                "updated_at_ms": 1_800_000_000_000i64
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let surface: serde_json::Value = client
            .get(format!("{base}/v1/a2ui/surfaces/mission_control"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(
            surface["createSurface"]["dataModel"]["host"]["power"]["awake_guard_active"],
            true
        );
        assert_eq!(
            surface["createSurface"]["dataModel"]["host"]["power"]["battery_pct"],
            92
        );

        // Send a Claude Edit PermissionRequest gate over UDS with tmux teleport hints
        let mut uds = tokio::net::UnixStream::connect(paths.socket_path())
            .await
            .unwrap();
        let raw_payload = serde_json::value::RawValue::from_string(
            serde_json::json!({
                "session_id": "cl-4a-edit",
                "hook_event_name": "PermissionRequest",
                "cwd": "/tmp/herdall",
                "tool_name": "Edit",
                "tool_input": {
                    "file_path": "/tmp/herdall/src/lib.rs",
                    "old_string": "pub mod old;",
                    "new_string": "pub mod new;"
                }
            })
            .to_string(),
        )
        .unwrap();
        let env_hints = crate::protocol::EnvHints {
            term_program: Some("iTerm.app".into()),
            has_tmux: true,
            tmux_pane: Some("%7".into()),
            ..Default::default()
        };
        let wire = crate::protocol::UdsHookWire::new_gate(
            AgentKind::Claude,
            "PermissionRequest",
            Utc::now().timestamp_millis(),
            None,
            &env_hints,
            &raw_payload,
        );
        let mut line = serde_json::to_vec(&wire).unwrap();
        line.push(b'\n');
        uds.write_all(&line).await.unwrap();
        uds.flush().await.unwrap();

        // Poll session until waiting.gate appears with FileEdit diff_preview
        let mut gate_info = None;
        for _ in 0..40 {
            tokio::time::sleep(Duration::from_millis(25)).await;
            let list: SessionsResponse = client
                .get(format!("{base}/v1/sessions"))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            if let Some(g) = list
                .sessions
                .iter()
                .find(|s| s.session_key == "claude:cl-4a-edit")
                .and_then(|s| s.waiting.as_ref())
                .and_then(|w| w.gate.as_ref())
            {
                gate_info = Some(g.clone());
                break;
            }
        }
        let gate_info = gate_info.expect("expected pending FileEdit gate");
        assert_eq!(gate_info.kind, crate::protocol::GatePromptKind::FileEdit);
        assert!(gate_info
            .diff_preview
            .as_deref()
            .unwrap()
            .contains("+pub mod new;"));

        // Verify loopback-only /v1/admin/teleport returns tmux_pane
        let tp: crate::protocol::LocalTeleportHints = client
            .get(format!(
                "{base}/v1/admin/teleport?session_key=claude:cl-4a-edit"
            ))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(tp.tmux_pane.as_deref(), Some("%7"));

        // Deny with steering reason -> verify UDS reply includes reason!
        client
            .post(format!("{base}/v1/gate/decide"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "gate_id": gate_info.gate_id,
                "payload_digest": gate_info.payload_digest,
                "decision": "deny",
                "reason": "Keep changes narrow; explain plan first"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();

        let mut reply_buf = String::new();
        let mut reader = BufReader::new(uds);
        reader.read_line(&mut reply_buf).await.unwrap();
        let wire_reply: GateWireReply = serde_json::from_str(reply_buf.trim()).unwrap();
        assert_eq!(wire_reply.decision, GateDecision::Deny);
        assert_eq!(
            wire_reply.reason.as_deref(),
            Some("Keep changes narrow; explain plan first")
        );

        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn phase_5_steering_safe_brake_watch_turn_and_catch_up_digest_end_to_end() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let server = start_daemon_server_with_home(paths.clone(), tmp.path().to_path_buf(), 0)
            .await
            .unwrap();
        let token = paths.read_token().unwrap();
        let base = format!("http://{}", server.http_addr);
        let client = reqwest::Client::new();

        // 1. Ingest a running Claude session via UDS
        {
            let mut uds = UnixStream::connect(paths.socket_path()).await.unwrap();
            let hook_req = serde_json::json!({
                "op": "hook",
                "agent": "claude",
                "event_hint": "UserPromptSubmit",
                "received_at_ms": Utc::now().timestamp_millis(),
                "payload": {
                    "session_id": "cl-5-steer",
                    "cwd": "/tmp/demo",
                    "prompt": "refactor api",
                    "hook_event_name": "UserPromptSubmit"
                }
            });
            let mut line = serde_json::to_vec(&hook_req).unwrap();
            line.push(b'\n');
            uds.write_all(&line).await.unwrap();
            uds.flush().await.unwrap();
        }
        tokio::time::sleep(Duration::from_millis(80)).await;

        // 2. Steering defaults OFF -> enqueue returns 403 Forbidden
        let forbidden = client
            .post(format!("{base}/v1/steering/enqueue"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "session_key": "claude:cl-5-steer",
                "mode": "whisper",
                "text": "Keep diff small"
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

        // 3. Enable steering via loopback /v1/admin/steering
        let enabled_cfg: SteeringConfig = client
            .post(format!("{base}/v1/admin/steering"))
            .bearer_auth(&token)
            .json(&serde_json::json!({"enabled": true, "allow_local_mac": true}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(enabled_cfg.enabled);
        assert!(enabled_cfg.allow_local_mac);

        // 4. Enqueue whisper note + Safe Brake -> verify snapshot state
        let enq_res: serde_json::Value = client
            .post(format!("{base}/v1/steering/enqueue"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "session_key": "claude:cl-5-steer",
                "mode": "whisper",
                "text": "Use existing helper"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(enq_res["pending_steering_count"], 1);

        let brake_res: serde_json::Value = client
            .post(format!("{base}/v1/steering/brake"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "session_key": "claude:cl-5-steer",
                "reason": "Pause and summarize"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(brake_res["brake_pending"], true);

        // 5. UDS PollSteering on PreToolUse pops brake first
        {
            let mut uds = UnixStream::connect(paths.socket_path()).await.unwrap();
            let poll = UdsRequest::PollSteering(crate::protocol::UdsPollSteeringPayload {
                agent: AgentKind::Claude,
                event_hint: "PreToolUse".into(),
                session_id: "cl-5-steer".into(),
                continuation_active: false,
            });
            let mut line = serde_json::to_vec(&poll).unwrap();
            line.push(b'\n');
            uds.write_all(&line).await.unwrap();
            uds.flush().await.unwrap();
            let mut buf = String::new();
            let mut reader = BufReader::new(uds);
            reader.read_line(&mut buf).await.unwrap();
            let reply: crate::protocol::UdsSteeringReply =
                serde_json::from_str(buf.trim()).unwrap();
            assert_eq!(reply.action_kind.as_deref(), Some("brake"));
            assert!(reply.stdout.unwrap().contains("permissionDecision"));
        }

        // 6. UDS PollSteering on PostToolUse pops whisper note next
        {
            let mut uds = UnixStream::connect(paths.socket_path()).await.unwrap();
            let poll = UdsRequest::PollSteering(crate::protocol::UdsPollSteeringPayload {
                agent: AgentKind::Claude,
                event_hint: "PostToolUse".into(),
                session_id: "cl-5-steer".into(),
                continuation_active: false,
            });
            let mut line = serde_json::to_vec(&poll).unwrap();
            line.push(b'\n');
            uds.write_all(&line).await.unwrap();
            uds.flush().await.unwrap();
            let mut buf = String::new();
            let mut reader = BufReader::new(uds);
            reader.read_line(&mut buf).await.unwrap();
            let reply: crate::protocol::UdsSteeringReply =
                serde_json::from_str(buf.trim()).unwrap();
            assert_eq!(reply.action_kind.as_deref(), Some("whisper"));
            assert!(reply.stdout.unwrap().contains("Use existing helper"));
        }

        // 7. Arm Watch This Turn via A2UI action & verify snapshot + /v1/digest
        let act_res = client
            .post(format!("{base}/v1/a2ui/action"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "version": "1.0",
                "callAgentFunction": {
                    "callId": "watch-1",
                    "surfaceId": "mission_control",
                    "function": "watch_turn",
                    "arguments": {"session_key": "claude:cl-5-steer"}
                }
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json::<serde_json::Value>()
            .await
            .unwrap();
        assert_eq!(act_res["agentFunctionResponse"]["ok"], true);
        assert_eq!(act_res["agentFunctionResponse"]["result"]["watched"], true);

        let digest: crate::protocol::CatchUpDigest = client
            .get(format!("{base}/v1/digest?since_ms=0"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(digest.generated_at_ms > 0);

        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn phase_6_airdrop_inbox_channel_pop_and_handoff_config_end_to_end() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let server = start_daemon_server_with_home(paths.clone(), tmp.path().to_path_buf(), 0)
            .await
            .unwrap();
        let token = paths.read_token().unwrap();
        let base = format!("http://{}", server.http_addr);
        let client = reqwest::Client::new();

        // 1. Ingest a Claude session
        {
            let mut uds = UnixStream::connect(paths.socket_path()).await.unwrap();
            let hook_req = serde_json::json!({
                "op": "hook",
                "agent": "claude",
                "event_hint": "SessionStart",
                "received_at_ms": Utc::now().timestamp_millis(),
                "payload": {
                    "session_id": "cl-6-airdrop",
                    "cwd": tmp.path().to_string_lossy(),
                    "hook_event_name": "SessionStart"
                }
            });
            let mut line = serde_json::to_vec(&hook_req).unwrap();
            line.push(b'\n');
            uds.write_all(&line).await.unwrap();
            uds.flush().await.unwrap();
        }
        tokio::time::sleep(Duration::from_millis(80)).await;

        // 2. Enable local steering so AirDrop automatically whispers to the agent
        client
            .post(format!("{base}/v1/admin/steering"))
            .bearer_auth(&token)
            .json(&serde_json::json!({"enabled": true, "allow_local_mac": true}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();

        // 3. Reject malicious SVG upload
        use base64::Engine;
        let svg_b64 = base64::engine::general_purpose::STANDARD.encode(b"<svg onload=alert(1)>");
        let bad_resp = client
            .post(format!("{base}/v1/inbox/upload"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "session_key": "claude:cl-6-airdrop",
                "data_b64": svg_b64,
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(bad_resp.status(), StatusCode::BAD_REQUEST);

        // 4. Upload valid PNG with caption -> stored 0600 & auto-whispered
        let mut png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        png.extend_from_slice(&[1u8; 32]);
        let png_b64 = base64::engine::general_purpose::STANDARD.encode(&png);
        let up_res: serde_json::Value = client
            .post(format!("{base}/v1/inbox/upload"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "session_key": "claude:cl-6-airdrop",
                "data_b64": png_b64,
                "caption": "Header overlaps toolbar on iPhone SE"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(up_res["ok"], true);
        assert_eq!(up_res["whispered_to_agent"], true);
        let saved_path = up_res["item"]["path"].as_str().unwrap();
        assert!(std::path::Path::new(saved_path).is_file());

        // 5. Channel/MCP pop returns the whispered note AND inbox_items
        let pop_res: serde_json::Value = client
            .post(format!("{base}/v1/admin/channel/pop"))
            .bearer_auth(&token)
            .json(&serde_json::json!({"session_key": "claude:cl-6-airdrop"}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(pop_res["note"]["text"]
            .as_str()
            .unwrap()
            .contains("Header overlaps toolbar"));
        assert_eq!(pop_res["inbox_items"].as_array().unwrap().len(), 1);

        // 6. Baton Pass 2.0 opt-in handoff config defaults OFF and updates cleanly
        let h_def: HandoffConfig = client
            .get(format!("{base}/v1/admin/handoff-config"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(!h_def.allow_remote_plan_handoff);

        let h_upd: HandoffConfig = client
            .post(format!("{base}/v1/admin/handoff-config"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "allow_remote_plan_handoff": true,
                "add_repo_root": tmp.path().to_string_lossy(),
                "add_device_id": "dev-plan-1"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(h_upd.allow_remote_plan_handoff);
        assert!(h_upd.approved_device_ids.contains("dev-plan-1"));

        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn review_regressions_steering_hooks_acp_antigravity_gate_eviction_and_revocation() {
        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let paths = HerdallPaths::from_root(home.join(".herdall"));
        paths.ensure_dirs().unwrap();

        // Create fake installed binary so admin_steering / admin_gate hook sync runs for real!
        let fake_bin = paths.installed_binary_path();
        std::fs::write(&fake_bin, b"#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&fake_bin, std::fs::Permissions::from_mode(0o700)).unwrap();

        // Install Claude + OpenCode + Grok hooks BEFORE toggling steering/gate.
        sync_agent_hooks(
            &home,
            &paths,
            &fake_bin,
            &[AgentKind::Claude, AgentKind::Opencode, AgentKind::Grok],
            false,
        )
        .unwrap();
        assert!(home.join(".claude/settings.json").is_file());
        assert!(home.join(".config/opencode/plugins/herdall.js").is_file());

        let server = start_daemon_server_with_home(paths.clone(), home.clone(), 0)
            .await
            .unwrap();
        let token = paths.read_token().unwrap();
        let base = format!("http://{}", server.http_addr);
        let client = reqwest::Client::new();

        // 1. Toggling Steering ON with OpenCode installed MUST NOT uninstall Claude or Grok hooks!
        let st_cfg: SteeringConfig = client
            .post(format!("{base}/v1/admin/steering"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "enabled": true,
                "allow_local_mac": true,
                "add_device_id": "dev-rev-1"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(st_cfg.enabled);
        let claude_after_steer = std::fs::read_to_string(home.join(".claude/settings.json")).unwrap();
        assert!(
            claude_after_steer.contains("emit --agent claude"),
            "updating steering wiped Claude hooks!"
        );
        let opencode_js =
            std::fs::read_to_string(home.join(".config/opencode/plugins/herdall.js")).unwrap();
        assert!(opencode_js.contains("const HERDALL_STEERING_ACTIVE = true;"));

        // 2. Enabling Gate with `["claude", "antigravity", "grok"]` strips Antigravity (passive-only)
        //    while wiring Grok/Cursor & Claude gate hooks and allowing ACP gates!
        let gate_cfg: GateConfig = client
            .post(format!("{base}/v1/admin/gate"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "enabled": true,
                "allow_local_mac": true,
                "add_device_id": "dev-rev-1",
                "enabled_agents": ["claude", "antigravity", "grok"]
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(gate_cfg.enabled);
        assert!(gate_cfg.enabled_agents.contains(&AgentKind::Claude));
        assert!(gate_cfg.enabled_agents.contains(&AgentKind::Grok));
        assert!(!gate_cfg.enabled_agents.contains(&AgentKind::Antigravity));
        let cursor_hooks = std::fs::read_to_string(home.join(".cursor/hooks.json")).unwrap();
        assert!(cursor_hooks.contains("gate --agent grok --event beforeShellExecution"));
        let claude_hooks = std::fs::read_to_string(home.join(".claude/settings.json")).unwrap();
        assert!(claude_hooks.contains("gate --agent claude --event Elicitation"));

        // 3. ACP JSON-RPC telemetry + permission request end-to-end over UDS (`agent: custom`, NO Claude spoofing!)
        let acp_new = serde_json::json!({
            "op": "hook",
            "agent": "custom",
            "event_hint": "session_started",
            "received_at_ms": Utc::now().timestamp_millis(),
            "payload": {
                "jsonrpc": "2.0",
                "method": "session/new",
                "params": { "sessionId": "zed-9", "cwd": "/tmp/acp-proj" }
            }
        });
        {
            let mut s = UnixStream::connect(paths.socket_path()).await.unwrap();
            let mut b = serde_json::to_vec(&acp_new).unwrap();
            b.push(b'\n');
            s.write_all(&b).await.unwrap();
            s.flush().await.unwrap();
        }
        tokio::time::sleep(Duration::from_millis(60)).await;
        let acp_sess: SessionResponse = client
            .get(format!("{base}/v1/sessions/custom:acp-zed-9"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(acp_sess.session.session_key, "custom:acp-zed-9");
        assert_eq!(acp_sess.session.agent, AgentKind::Custom);

        // ACP permission request opens a real pending gate on `custom:acp-zed-9` and resolves cleanly!
        let sock_for_acp = paths.socket_path();
        let acp_gate_task = tokio::spawn(async move {
            let mut s = UnixStream::connect(&sock_for_acp).await.unwrap();
            let req = serde_json::json!({
                "op": "gate",
                "agent": "custom",
                "event_hint": "session/request_permission",
                "received_at_ms": Utc::now().timestamp_millis(),
                "payload": {
                    "jsonrpc": "2.0",
                    "id": 77,
                    "method": "session/request_permission",
                    "params": {
                        "sessionId": "zed-9",
                        "cwd": "/tmp/acp-proj",
                        "toolCall": { "title": "Bash", "rawInput": { "command": "cargo check" } }
                    }
                }
            });
            let mut b = serde_json::to_vec(&req).unwrap();
            b.push(b'\n');
            s.write_all(&b).await.unwrap();
            s.flush().await.unwrap();
            let mut rdr = BufReader::new(s);
            let mut line = String::new();
            rdr.read_line(&mut line).await.unwrap();
            serde_json::from_str::<GateWireReply>(line.trim()).unwrap()
        });
        let acp_gate = loop {
            tokio::time::sleep(Duration::from_millis(25)).await;
            let sr: SessionResponse = client
                .get(format!("{base}/v1/sessions/custom:acp-zed-9"))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            if let Some(g) = sr.session.waiting.and_then(|w| w.gate) {
                break g;
            }
        };
        assert_eq!(acp_gate.command_preview, "cargo check");
        client
            .post(format!("{base}/v1/gate/decide"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "gate_id": acp_gate.gate_id,
                "payload_digest": acp_gate.payload_digest,
                "decision": "allow"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let acp_reply = acp_gate_task.await.unwrap();
        assert_eq!(acp_reply.decision, GateDecision::Allow);

        // 4. Legacy Antigravity `PreToolUse` gate frame immediately defers (passive-only, zero pending gate),
        //    while Grok `beforeShellExecution` gate registers, resolves with `remember_for_session: true`!
        let sock_for_ag = paths.socket_path();
        let ag_reply = {
            let mut s = UnixStream::connect(&sock_for_ag).await.unwrap();
            let req = serde_json::json!({
                "op": "gate",
                "agent": "antigravity",
                "event_hint": "PreToolUse",
                "received_at_ms": Utc::now().timestamp_millis(),
                "payload": {
                    "hookEventName": "PreToolUse",
                    "conversationId": "ag-gate-99",
                    "cwd": "/tmp/ag-proj",
                    "toolCall": {
                        "id": "tc-1",
                        "name": "run_command",
                        "args": { "CommandLine": "cargo test --lib" }
                    }
                }
            });
            let mut b = serde_json::to_vec(&req).unwrap();
            b.push(b'\n');
            s.write_all(&b).await.unwrap();
            s.flush().await.unwrap();
            let mut rdr = BufReader::new(s);
            let mut line = String::new();
            rdr.read_line(&mut line).await.unwrap();
            serde_json::from_str::<GateWireReply>(line.trim()).unwrap()
        };
        assert_eq!(ag_reply.decision, GateDecision::Defer);

        let sock_for_grok = paths.socket_path();
        let grok_gate_task = tokio::spawn(async move {
            let mut s = UnixStream::connect(&sock_for_grok).await.unwrap();
            let req = serde_json::json!({
                "op": "gate",
                "agent": "grok",
                "event_hint": "beforeShellExecution",
                "received_at_ms": Utc::now().timestamp_millis(),
                "payload": {
                    "conversation_id": "grok-gate-99",
                    "cwd": "/tmp/grok-proj",
                    "command": "cargo test --lib"
                }
            });
            let mut b = serde_json::to_vec(&req).unwrap();
            b.push(b'\n');
            s.write_all(&b).await.unwrap();
            s.flush().await.unwrap();
            let mut rdr = BufReader::new(s);
            let mut line = String::new();
            rdr.read_line(&mut line).await.unwrap();
            serde_json::from_str::<GateWireReply>(line.trim()).unwrap()
        });
        let grok_gate = loop {
            tokio::time::sleep(Duration::from_millis(25)).await;
            let resp = client
                .get(format!("{base}/v1/sessions/grok:grok-gate-99"))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap();
            if resp.status().is_success() {
                let sr: SessionResponse = resp.json().await.unwrap();
                if let Some(g) = sr.session.waiting.and_then(|w| w.gate) {
                    break g;
                }
            }
        };
        assert_eq!(grok_gate.command_preview, "cargo test --lib");
        // Allow WITH `remember_for_session: true` -> creates RAM rule `cargo test*`!
        client
            .post(format!("{base}/v1/gate/decide"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "gate_id": grok_gate.gate_id,
                "payload_digest": grok_gate.payload_digest,
                "decision": "allow",
                "remember_for_session": true
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        assert_eq!(grok_gate_task.await.unwrap().decision, GateDecision::Allow);

        // Send Claude session + rule, then SessionEnd -> rule MUST be auto-evicted on SessionEnd!
        let cl_end = serde_json::json!({
            "op": "hook",
            "agent": "claude",
            "event_hint": "SessionStart",
            "received_at_ms": Utc::now().timestamp_millis(),
            "payload": { "session_id": "cl-evict-1", "hook_event_name": "SessionStart", "cwd": "/tmp/p" }
        });
        {
            let mut s = UnixStream::connect(paths.socket_path()).await.unwrap();
            let mut b = serde_json::to_vec(&cl_end).unwrap();
            b.push(b'\n');
            s.write_all(&b).await.unwrap();
        }
        // Send second Claude session with queued note + Codex session with queued note -> channel pop picks Claude #2!
        for (ag, sid) in [("claude", "cl-chan-2"), ("codex", "cx-chan-1")] {
            let start = serde_json::json!({
                "op": "hook",
                "agent": ag,
                "event_hint": "SessionStart",
                "received_at_ms": Utc::now().timestamp_millis(),
                "payload": { "session_id": sid, "hook_event_name": "SessionStart", "cwd": "/tmp/p" }
            });
            let mut s = UnixStream::connect(paths.socket_path()).await.unwrap();
            let mut b = serde_json::to_vec(&start).unwrap();
            b.push(b'\n');
            s.write_all(&b).await.unwrap();
        }
        tokio::time::sleep(Duration::from_millis(80)).await;
        client
            .post(format!("{base}/v1/steering/enqueue"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "session_key": "codex:cx-chan-1",
                "mode": "whisper",
                "text": "Codex note must not be stolen"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        client
            .post(format!("{base}/v1/steering/enqueue"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "session_key": "claude:cl-chan-2",
                "mode": "whisper",
                "text": "Claude channel note"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let pop_default: serde_json::Value = client
            .post(format!("{base}/v1/admin/channel/pop"))
            .bearer_auth(&token)
            .json(&serde_json::json!({}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(pop_default["session_key"], "claude:cl-chan-2");
        assert_eq!(pop_default["note"]["text"], "Claude channel note");

        // 5. Device revocation cleans gate, steering, AND handoff_cfg!
        client
            .post(format!("{base}/v1/admin/handoff-config"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "allow_remote_plan_handoff": true,
                "add_device_id": "dev-rev-1"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        client
            .post(format!("{base}/v1/admin/devices/dev-rev-1/revoke"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let g_after: GateConfig = client
            .get(format!("{base}/v1/admin/gate"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let s_after: SteeringConfig = client
            .get(format!("{base}/v1/admin/steering"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let h_after: HandoffConfig = client
            .get(format!("{base}/v1/admin/handoff-config"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(!g_after.approved_device_ids.contains("dev-rev-1"));
        assert!(!s_after.approved_device_ids.contains("dev-rev-1"));
        assert!(!h_after.approved_device_ids.contains("dev-rev-1"));

        // 6. Session rule eviction on SessionEnd: verify a Claude rule auto-evicts when SessionEnd arrives!
        let sock_for_cl1 = paths.socket_path();
        let cl_gate_1 = tokio::spawn(async move {
            let mut s = UnixStream::connect(&sock_for_cl1).await.unwrap();
            let req = serde_json::json!({
                "op": "gate",
                "agent": "claude",
                "event_hint": "PermissionRequest",
                "received_at_ms": Utc::now().timestamp_millis(),
                "payload": {
                    "session_id": "cl-evict-1",
                    "hook_event_name": "PermissionRequest",
                    "cwd": "/tmp/p",
                    "tool_name": "Bash",
                    "tool_input": { "command": "cargo check" }
                }
            });
            let mut b = serde_json::to_vec(&req).unwrap();
            b.push(b'\n');
            s.write_all(&b).await.unwrap();
            s.flush().await.unwrap();
            let mut rdr = BufReader::new(s);
            let mut line = String::new();
            rdr.read_line(&mut line).await.unwrap();
            serde_json::from_str::<GateWireReply>(line.trim()).unwrap()
        });
        let g1 = loop {
            tokio::time::sleep(Duration::from_millis(25)).await;
            let sr: SessionResponse = client
                .get(format!("{base}/v1/sessions/claude:cl-evict-1"))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            if let Some(g) = sr.session.waiting.and_then(|w| w.gate) {
                break g;
            }
        };
        client
            .post(format!("{base}/v1/gate/decide"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "gate_id": g1.gate_id,
                "payload_digest": g1.payload_digest,
                "decision": "allow",
                "remember_for_session": true
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        assert_eq!(cl_gate_1.await.unwrap().decision, GateDecision::Allow);

        // Now send SessionEnd for `cl-evict-1` -> sweeper evicts `cargo check*` rule!
        {
            let end = serde_json::json!({
                "op": "hook",
                "agent": "claude",
                "event_hint": "SessionEnd",
                "received_at_ms": Utc::now().timestamp_millis(),
                "payload": { "session_id": "cl-evict-1", "hook_event_name": "SessionEnd", "cwd": "/tmp/p" }
            });
            let mut s = UnixStream::connect(paths.socket_path()).await.unwrap();
            let mut b = serde_json::to_vec(&end).unwrap();
            b.push(b'\n');
            s.write_all(&b).await.unwrap();
        }
        tokio::time::sleep(Duration::from_millis(120)).await;

        // Re-sending `cargo check` on `cl-evict-1` MUST NOT auto-allow; it must become a pending gate!
        let sock_for_cl2 = paths.socket_path();
        let cl_gate_2 = tokio::spawn(async move {
            let mut s = UnixStream::connect(&sock_for_cl2).await.unwrap();
            let req = serde_json::json!({
                "op": "gate",
                "agent": "claude",
                "event_hint": "PermissionRequest",
                "received_at_ms": Utc::now().timestamp_millis(),
                "payload": {
                    "session_id": "cl-evict-1",
                    "hook_event_name": "PermissionRequest",
                    "cwd": "/tmp/p",
                    "tool_name": "Bash",
                    "tool_input": { "command": "cargo check" }
                }
            });
            let mut b = serde_json::to_vec(&req).unwrap();
            b.push(b'\n');
            s.write_all(&b).await.unwrap();
            s.flush().await.unwrap();
            let mut rdr = BufReader::new(s);
            let mut line = String::new();
            rdr.read_line(&mut line).await.unwrap();
            serde_json::from_str::<GateWireReply>(line.trim()).unwrap()
        });
        let g2 = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                tokio::time::sleep(Duration::from_millis(25)).await;
                let sr: SessionResponse = client
                    .get(format!("{base}/v1/sessions/claude:cl-evict-1"))
                    .bearer_auth(&token)
                    .send()
                    .await
                    .unwrap()
                    .json()
                    .await
                    .unwrap();
                if let Some(g) = sr.session.waiting.and_then(|w| w.gate) {
                    return g;
                }
            }
        })
        .await
        .expect("session allow rule was NOT evicted on SessionEnd!");
        client
            .post(format!("{base}/v1/gate/decide"))
            .bearer_auth(&token)
            .json(&serde_json::json!({
                "gate_id": g2.gate_id,
                "payload_digest": g2.payload_digest,
                "decision": "deny"
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        assert_eq!(cl_gate_2.await.unwrap().decision, GateDecision::Deny);

        let _ = server.shutdown_tx.send(());
        tokio::time::timeout(Duration::from_secs(3), server.join_handle)
            .await
            .expect("shutdown timed out")
            .unwrap()
            .unwrap();
    }
}
