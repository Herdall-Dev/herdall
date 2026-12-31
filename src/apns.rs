use crate::engine::SessionEngine;
use crate::gate::GateBroker;
use crate::paths::HerdallPaths;
use crate::protocol::{
    ActivityPhase, AgentKind, AgentSurface, RunKind, SessionSnapshot, SessionStatus, StreamEvent,
    WaitReason,
};
use crate::quota_alerts::{low_quota_alerts, QuotaAlert};
use crate::relay::crypto::{decode_b64url_32, encrypt_fcm_envelope};
use crate::relay::RelayConfig;
use crate::store::{ActivePushTarget, DevicePushTokens, PushTokenUpdate, SqliteStore};
use anyhow::{anyhow, bail, Context, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::Utc;
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{oneshot, watch};
use tracing::{info, warn};

pub const DEFAULT_IOS_BUNDLE_ID: &str = "dev.herdall.ios";
pub const DEFAULT_LONG_TURN_NOTIFY_SECS: u64 = 60;
const APNS_SANDBOX_HOST: &str = "https://api.sandbox.push.apple.com";
const APNS_PRODUCTION_HOST: &str = "https://api.push.apple.com";
const JWT_CACHE_TTL_SEC: i64 = 45 * 60; // Apple expires provider JWTs at 60m; cache 45m.
const LIVE_ACTIVITY_ROLLOVER_MS: i64 = (7 * 60 + 50) * 60 * 1000; // 7h 50m (before 8h hard limit)
const PUSH_TO_START_COOLDOWN: Duration = Duration::from_secs(60);
const RUNNING_UPDATE_DEBOUNCE: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApnsConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub team_id: String,
    pub key_id: String,
    #[serde(default = "default_bundle_id")]
    pub bundle_id: String,
    pub key_path: PathBuf,
    /// Minimum unattended turn duration (seconds) before sending an APNs alert when a turn
    /// finishes waiting for the user (`Idle`, or `Ended` for custom runs). `0` disables.
    #[serde(default = "default_long_turn_notify_secs")]
    pub long_turn_notify_secs: u64,
}

fn default_true() -> bool {
    true
}

fn default_bundle_id() -> String {
    DEFAULT_IOS_BUNDLE_ID.to_string()
}

fn default_long_turn_notify_secs() -> u64 {
    DEFAULT_LONG_TURN_NOTIFY_SECS
}

pub fn load_apns_config(paths: &HerdallPaths) -> Result<Option<ApnsConfig>> {
    let path = paths.apns_config_path();
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&path)
        .with_context(|| format!("failed to read APNs config at {}", path.display()))?;
    let cfg: ApnsConfig = serde_json::from_str(&raw)
        .with_context(|| format!("failed to parse APNs config at {}", path.display()))?;
    Ok(Some(cfg))
}

pub fn save_apns_config(paths: &HerdallPaths, cfg: &ApnsConfig) -> Result<()> {
    paths.ensure_dirs()?;
    let bytes = serde_json::to_vec_pretty(cfg)?;
    HerdallPaths::atomic_write(&paths.apns_config_path(), &bytes, Some(0o600))
}

pub fn parse_p8_pkcs8_der(pem_text: &str) -> Result<Vec<u8>> {
    let mut cursor = Cursor::new(pem_text.as_bytes());
    let key = rustls_pemfile::pkcs8_private_keys(&mut cursor)
        .next()
        .transpose()
        .context("failed to parse PKCS#8 PEM private key")?
        .ok_or_else(|| anyhow!("no PKCS#8 PRIVATE KEY block found in .p8 file"))?;
    let der = key.secret_pkcs8_der().to_vec();
    let rng = SystemRandom::new();
    EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &der, &rng)
        .map_err(|e| anyhow!("invalid APNs ES256 P-256 PKCS#8 key: {e}"))?;
    Ok(der)
}

pub fn validate_p8_key_file(path: &Path) -> Result<Vec<u8>> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("failed to read APNs .p8 key file {}", path.display()))?;
    parse_p8_pkcs8_der(&text)
}

pub fn is_valid_hex_token(raw: &str) -> bool {
    let trimmed = raw.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 512
        && trimmed.len().is_multiple_of(2)
        && trimmed.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn is_valid_fcm_token(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed.len() >= 64
        && trimmed.len() <= 4096
        && trimmed.bytes().all(|b| (0x21..=0x7E).contains(&b))
}

pub fn is_valid_push_grant(raw: &str) -> bool {
    let trimmed = raw.trim();
    // A handle of a cloud board holds the sealed push token itself.
    let max_len = if trimmed.starts_with("hch1.") { 8 * 1024 } else { 1024 };
    if trimmed.is_empty() || trimmed.len() > max_len {
        return false;
    }
    let mut parts = trimmed.split('.');
    let (Some(p), Some(s), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    !p.is_empty()
        && !s.is_empty()
        && p.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RegisterPushTokensPayload {
    #[serde(default)]
    pub device_id: Option<String>,
    #[serde(default)]
    pub apns_env: Option<String>,
    #[serde(default)]
    pub alert_token: Option<String>,
    #[serde(default)]
    pub live_activity_token: Option<String>,
    #[serde(default)]
    pub live_activity_started_at_ms: Option<i64>,
    #[serde(default)]
    pub push_to_start_token: Option<String>,
    #[serde(default)]
    pub clear_live_activity_token: bool,
    #[serde(default)]
    pub clear_push_to_start_token: bool,
    #[serde(default)]
    pub fcm_token: Option<String>,
    #[serde(default)]
    pub alert_grant: Option<String>,
    #[serde(default)]
    pub live_activity_grant: Option<String>,
    #[serde(default)]
    pub push_to_start_grant: Option<String>,
    #[serde(default)]
    pub fcm_grant: Option<String>,
}

/// Shared validator + SQLite writer used by BOTH `POST /v1/devices/push-tokens` (LAN/Tailscale)
/// and the E2EE Relay `push_tokens` RPC.
pub async fn validate_and_store_push_tokens(
    db_path: PathBuf,
    device_id: String,
    req: RegisterPushTokensPayload,
) -> std::result::Result<(), (u16, String)> {
    let apns_env = match req.apns_env.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(v) if v.eq_ignore_ascii_case("sandbox") => Some("sandbox".to_string()),
        Some(v) if v.eq_ignore_ascii_case("production") => Some("production".to_string()),
        Some(other) => {
            return Err((
                400,
                format!("invalid apns_env '{other}' (expected 'sandbox' or 'production')"),
            ))
        }
    };

    let normalize_hex = |name: &str, opt: Option<String>| -> std::result::Result<Option<String>, (u16, String)> {
        match opt.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            None => Ok(None),
            Some(tok) if is_valid_hex_token(tok) => Ok(Some(tok.to_ascii_lowercase())),
            Some(_) => Err((400, format!("invalid hex format for {name}"))),
        }
    };

    let fcm_token = match req.fcm_token.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(tok) if is_valid_fcm_token(tok) => Some(tok.to_string()),
        Some(_) => return Err((400, "invalid format for fcm_token".to_string())),
    };

    let normalize_grant = |name: &str, opt: Option<String>| -> std::result::Result<Option<String>, (u16, String)> {
        match opt.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            None => Ok(None),
            Some(g) if is_valid_push_grant(g) => Ok(Some(g.to_string())),
            Some(_) => Err((400, format!("invalid grant format for {name}"))),
        }
    };

    let update = PushTokenUpdate {
        apns_env,
        alert_token: normalize_hex("alert_token", req.alert_token)?,
        live_activity_token: normalize_hex("live_activity_token", req.live_activity_token)?,
        live_activity_started_at_ms: req.live_activity_started_at_ms,
        push_to_start_token: normalize_hex("push_to_start_token", req.push_to_start_token)?,
        clear_live_activity_token: req.clear_live_activity_token,
        clear_push_to_start_token: req.clear_push_to_start_token,
        fcm_token,
        alert_grant: normalize_grant("alert_grant", req.alert_grant)?,
        live_activity_grant: normalize_grant("live_activity_grant", req.live_activity_grant)?,
        push_to_start_grant: normalize_grant("push_to_start_grant", req.push_to_start_grant)?,
        fcm_grant: normalize_grant("fcm_grant", req.fcm_grant)?,
    };

    let now_ms = Utc::now().timestamp_millis();
    tokio::task::spawn_blocking(move || {
        let mut store = SqliteStore::open_rw(&db_path)?;
        store.upsert_device_push_tokens(&device_id, &update, now_ms)?;
        Ok::<(), anyhow::Error>(())
    })
    .await
    .map_err(|_| (500, "task join error".to_string()))?
    .map_err(|e| (500, format!("{e:#}")))?;

    Ok(())
}

/// Canonical alert transition timestamp matching `projector.rs` (`AttentionItem.since_ms`)
/// so Android FCM deduplication matches live SSE `AttentionItem` 100%.
pub fn alert_since_ms(session: &SessionSnapshot) -> i64 {
    session
        .waiting
        .as_ref()
        .map(|w| w.since_ms)
        .unwrap_or(session.status_changed_at_ms)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AndroidFcmAlertPayload {
    title: String,
    body: String,
    session_key: String,
    status: String,
    since_ms: i64,
    is_completion: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gate_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    payload_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    surface: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    harness_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    subtitle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    host_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    room_id: Option<String>,
    /// Absent for session alerts, `quota_low` for a low account limit. Apps that do not know it
    /// show the title and body as a completion alert.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    quota_window: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    remaining_pct: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resets_at_ms: Option<i64>,
}

pub struct ApnsJwtSigner {
    team_id: String,
    key_id: String,
    key_pair: EcdsaKeyPair,
    rng: SystemRandom,
    cached: Mutex<Option<(String, i64)>>,
}

impl ApnsJwtSigner {
    pub fn from_pkcs8_der(team_id: String, key_id: String, der: &[u8]) -> Result<Self> {
        let rng = SystemRandom::new();
        let key_pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, der, &rng)
            .map_err(|e| anyhow!("failed to initialize APNs ES256 keypair: {e}"))?;
        Ok(Self {
            team_id,
            key_id,
            key_pair,
            rng,
            cached: Mutex::new(None),
        })
    }

    pub fn bearer_token(&self, now_sec: i64) -> Result<String> {
        {
            let guard = self.cached.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((ref tok, issued_at)) = *guard {
                if now_sec - issued_at < JWT_CACHE_TTL_SEC && now_sec >= issued_at {
                    return Ok(tok.clone());
                }
            }
        }

        let header = serde_json::json!({
            "alg": "ES256",
            "kid": self.key_id,
        });
        let claims = serde_json::json!({
            "iss": self.team_id,
            "iat": now_sec,
        });
        let header_b64 = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&header)?);
        let claims_b64 = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claims)?);
        let signing_input = format!("{header_b64}.{claims_b64}");
        let sig = self
            .key_pair
            .sign(&self.rng, signing_input.as_bytes())
            .map_err(|e| anyhow!("ES256 JWT signing failed: {e}"))?;
        let sig_b64 = URL_SAFE_NO_PAD.encode(sig.as_ref());
        let jwt = format!("{signing_input}.{sig_b64}");

        let mut guard = self.cached.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some((jwt.clone(), now_sec));
        Ok(jwt)
    }
}

/// Exact Swift `HerdallActivityAttributes.StepItem` representation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApnsStepItem {
    pub label: String,
    pub state: String,
}

/// Exact Swift `HerdallActivityAttributes` static attributes representation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApnsLiveActivityAttributes {
    pub host_name: String,
}

/// Exact Swift `HerdallActivityAttributes.ContentState` representation (camelCase keys).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApnsLiveActivityContentState {
    pub phase: String,
    pub session_key: String,
    pub deep_link_uri: String,
    pub running_count: i32,
    pub waiting_count: i32,
    pub error_count: i32,
    pub headline_agent: String,
    pub harness_name: String,
    pub headline_project: String,
    pub headline_detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hero_metric: Option<String>,
    pub compact_chip_text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress_fraction: Option<f64>,
    pub steps: Vec<ApnsStepItem>,
    pub started_at_ms: i64,
    pub is_attention: bool,
    pub updated_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_digest: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApnsStatusSnapshot {
    pub configured: bool,
    pub enabled: bool,
    pub team_id: Option<String>,
    pub key_id: Option<String>,
    pub bundle_id: String,
    #[serde(default = "default_long_turn_notify_secs")]
    pub long_turn_notify_secs: u64,
    pub key_exists: bool,
    pub registered_devices: usize,
    pub alert_tokens_count: usize,
    pub live_activity_tokens_count: usize,
    pub push_to_start_tokens_count: usize,
    pub last_push_at_ms: Option<i64>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApnsTestDeviceResult {
    pub device_id: String,
    pub apns_env: String,
    pub kind: String,
    pub ok: bool,
    pub status: u16,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApnsTestResponse {
    pub ok: bool,
    pub results: Vec<ApnsTestDeviceResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Default)]
struct DispatcherTelemetry {
    last_push_at_ms: Option<i64>,
    last_error: Option<String>,
}

/// One alert, rendered for every transport.
#[derive(Clone)]
struct OutgoingAlert {
    collapse_id: String,
    apns_priority: u8,
    direct_payload: serde_json::Value,
    relay_alert: serde_json::Value,
    fcm_priority: &'static str,
    fcm_payload: AndroidFcmAlertPayload,
}

/// Actions of an alert that only offers Mute. The iOS app registers it from 1.0.0 on; older ones show
/// no button.
const CATEGORY_MUTE_ONLY: &str = "HERDALL_SESSION";

impl OutgoingAlert {
    /// The same alert for a phone that may not answer: no request to hand back, only Mute.
    fn without_request(&self) -> Self {
        let mut alert = self.clone();
        if let Some(root) = alert.direct_payload.as_object_mut() {
            root.remove("gate_id");
            root.remove("payload_digest");
            if let Some(aps) = root.get_mut("aps").and_then(|a| a.as_object_mut()) {
                if aps.contains_key("category") {
                    aps.insert("category".into(), CATEGORY_MUTE_ONLY.into());
                }
            }
        }
        // The relay passes only the answer category on. The phone adds Mute itself.
        if let Some(root) = alert.relay_alert.as_object_mut() {
            root.remove("gate_id");
            root.remove("payload_digest");
            root.remove("category");
        }
        alert.fcm_payload.gate_id = None;
        alert.fcm_payload.payload_digest = None;
        alert
    }
}

/// What the phones' Live Activities show, so nothing is sent twice.
#[derive(Default)]
struct LiveActivityMemory {
    /// The state as an answering phone sees it.
    state: Option<String>,
    /// The last variant per device: with the request, or without it for a watch-only phone.
    devices: HashMap<String, String>,
}

/// What a phone's Live Activity needs in this round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LiveActivityPush {
    None,
    /// Only what this phone may do changed. That updates a running activity, it never starts one.
    UpdateOnly,
    Full,
}

impl LiveActivityMemory {
    fn note_state(&mut self, state: &ApnsLiveActivityContentState) -> bool {
        let fingerprint = live_state_fingerprint(state);
        if self.state.as_deref() == Some(fingerprint.as_str()) {
            return false;
        }
        self.state = Some(fingerprint);
        true
    }

    fn note_device(
        &mut self,
        device_id: &str,
        variant: &ApnsLiveActivityContentState,
        state_changed: bool,
    ) -> LiveActivityPush {
        let fingerprint = live_state_fingerprint(variant);
        let previous = self
            .devices
            .insert(device_id.to_string(), fingerprint.clone());
        match previous {
            Some(last) if last == fingerprint => LiveActivityPush::None,
            _ if state_changed => LiveActivityPush::Full,
            Some(_) => LiveActivityPush::UpdateOnly,
            None => LiveActivityPush::None,
        }
    }

    fn clear(&mut self) {
        self.state = None;
        self.devices.clear();
    }
}

struct ActiveApnsClient {
    config: ApnsConfig,
    signer: ApnsJwtSigner,
    http: reqwest::Client,
}

pub struct ApnsDispatcher {
    paths: HerdallPaths,
    db_path: PathBuf,
    host_name: String,
    client: Option<ActiveApnsClient>,
    relay_http: reqwest::Client,
    relay_rx: watch::Receiver<RelayConfig>,
    telemetry: Mutex<DispatcherTelemetry>,
    /// Says which phone may answer. Without it no push offers an answer.
    gate: Option<Arc<GateBroker>>,
}

impl ApnsDispatcher {
    pub fn from_paths(paths: &HerdallPaths, db_path: PathBuf, host_name: String) -> Self {
        let default_relay = RelayConfig::generate_new(false).unwrap_or(RelayConfig {
            enabled: false,
            url: crate::relay::DEFAULT_RELAY_URL.to_string(),
            host_secret: String::new(),
            push_privacy_mode: false,
        });
        let (_, relay_rx) = watch::channel(default_relay);
        Self::from_paths_with_relay(paths, db_path, host_name, relay_rx)
    }

    pub fn from_paths_with_relay(
        paths: &HerdallPaths,
        db_path: PathBuf,
        host_name: String,
        relay_rx: watch::Receiver<RelayConfig>,
    ) -> Self {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut init_error: Option<String> = None;
        let client = match load_apns_config(paths) {
            Ok(Some(cfg)) if cfg.enabled => match Self::build_active_client(cfg) {
                Ok(active) => {
                    info!(
                        "APNs direct push enabled (team={} key={} bundle={})",
                        active.config.team_id, active.config.key_id, active.config.bundle_id
                    );
                    Some(active)
                }
                Err(e) => {
                    warn!("APNs config present but failed to initialize: {e:#}");
                    init_error = Some(format!("{e:#}"));
                    None
                }
            },
            Ok(_) => None,
            Err(e) => {
                warn!("failed to load APNs config: {e:#}");
                init_error = Some(format!("{e:#}"));
                None
            }
        };
        let relay_http = reqwest::Client::builder()
            .use_rustls_tls()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10))
            .build()
            .expect("failed to build relay push HTTP client");
        Self {
            paths: paths.clone(),
            db_path,
            host_name,
            client,
            relay_http,
            relay_rx,
            telemetry: Mutex::new(DispatcherTelemetry {
                last_push_at_ms: None,
                last_error: init_error,
            }),
            gate: None,
        }
    }

    pub fn with_gate(mut self, gate: Arc<GateBroker>) -> Self {
        self.gate = Some(gate);
        self
    }

    fn may_answer(&self, device_id: &str) -> bool {
        self.gate
            .as_ref()
            .is_some_and(|gate| gate.may_device_answer(device_id))
    }

    /// The part of a low-limit alert's id that names this computer. A phone stores it with the
    /// paired computer, so a tap opens the right one also without a room id.
    pub fn alert_host_tag(&self) -> String {
        short_sha256(alert_host_scope(
            &self.relay_rx.borrow().room_id(),
            &self.host_name,
        ))
    }

    fn build_active_client(config: ApnsConfig) -> Result<ActiveApnsClient> {
        let der = validate_p8_key_file(&config.key_path)?;
        let signer =
            ApnsJwtSigner::from_pkcs8_der(config.team_id.clone(), config.key_id.clone(), &der)?;
        let http = reqwest::Client::builder()
            .use_rustls_tls()
            .http2_adaptive_window(true)
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10))
            .build()
            .context("failed to build APNs HTTP/2 client")?;
        Ok(ActiveApnsClient {
            config,
            signer,
            http,
        })
    }

    pub fn is_active(&self) -> bool {
        self.client.is_some() || self.relay_rx.borrow().enabled
    }

    /// How long a turn has to take for a "finished" alert; `0` switches those alerts off.
    pub fn current_long_turn_secs(&self) -> u64 {
        self.client
            .as_ref()
            .map(|c| c.config.long_turn_notify_secs)
            .or_else(|| {
                load_apns_config(&self.paths)
                    .ok()
                    .flatten()
                    .map(|c| c.long_turn_notify_secs)
            })
            .unwrap_or(DEFAULT_LONG_TURN_NOTIFY_SECS)
    }

    pub fn status_snapshot(&self) -> ApnsStatusSnapshot {
        let cfg = load_apns_config(&self.paths).ok().flatten();
        let tokens = SqliteStore::open_reader(&self.db_path)
            .ok()
            .and_then(|s| s.list_active_ios_push_tokens().ok())
            .unwrap_or_default();
        let alert_tokens_count = tokens.iter().filter(|t| t.alert_token.is_some()).count();
        let live_activity_tokens_count = tokens
            .iter()
            .filter(|t| t.live_activity_token.is_some())
            .count();
        let push_to_start_tokens_count = tokens
            .iter()
            .filter(|t| t.push_to_start_token.is_some())
            .count();
        let tel = self.telemetry.lock().unwrap_or_else(|e| e.into_inner());

        ApnsStatusSnapshot {
            configured: cfg.is_some(),
            enabled: cfg.as_ref().map(|c| c.enabled).unwrap_or(false) && self.client.is_some(),
            team_id: cfg.as_ref().map(|c| c.team_id.clone()),
            key_id: cfg.as_ref().map(|c| c.key_id.clone()),
            bundle_id: cfg
                .as_ref()
                .map(|c| c.bundle_id.clone())
                .unwrap_or_else(|| DEFAULT_IOS_BUNDLE_ID.to_string()),
            long_turn_notify_secs: cfg
                .as_ref()
                .map(|c| c.long_turn_notify_secs)
                .unwrap_or(DEFAULT_LONG_TURN_NOTIFY_SECS),
            key_exists: cfg
                .as_ref()
                .map(|c| c.key_path.is_file())
                .unwrap_or(false),
            registered_devices: tokens.len(),
            alert_tokens_count,
            live_activity_tokens_count,
            push_to_start_tokens_count,
            last_push_at_ms: tel.last_push_at_ms,
            last_error: tel.last_error.clone(),
        }
    }

    pub async fn send_test_push(&self) -> ApnsTestResponse {
        let relay_cfg = self.relay_rx.borrow().clone();
        if self.client.is_none() && !relay_cfg.enabled {
            return ApnsTestResponse {
                ok: false,
                results: vec![],
                error: Some(
                    "Neither Direct APNs nor Remote E2EE Relay is enabled. Enable Relay or run `herdall apns configure ...`."
                        .to_string(),
                ),
            };
        }

        let targets = self.load_push_targets().await;

        if targets.is_empty() {
            return ApnsTestResponse {
                ok: false,
                results: vec![],
                error: Some(
                    "No paired mobile device has registered push tokens yet. Open Herdall on your phone to sync tokens."
                        .to_string(),
                ),
            };
        }

        let mut results = Vec::new();
        let mut any_ok = false;
        let mut dummy_retry_after = HashMap::new();
        let direct_payload = serde_json::json!({
            "aps": {
                "alert": {
                    "title": format!("Herdall · {}", self.host_name),
                    "subtitle": "APNs Direct Push",
                    "body": "Background push & Live Activity delivery is active."
                },
                "sound": "default",
                "interruption-level": "active"
            }
        });

        for target in &targets {
            let dev = &target.tokens;
            if let Some(ref alert_tok) = dev.alert_token {
                let res = if let Some(ref active) = self.client {
                    self.send_apns_request(
                        active,
                        dev,
                        "alert_token",
                        alert_tok,
                        "alert",
                        &active.config.bundle_id,
                        10,
                        Some("herdall.test"),
                        &direct_payload,
                    )
                    .await
                } else if relay_cfg.enabled {
                    if let Some(ref grant) = dev.alert_grant {
                        let req_body = serde_json::json!({
                            "platform": "ios",
                            "kind": "alert",
                            "token": alert_tok,
                            "grant": grant,
                            "alert": {
                                "title": non_empty_utf16(&format!("Herdall · {}", self.host_name), 120, "Herdall"),
                                "subtitle": "Herdall Push Relay",
                                "body": "Remote push & Live Activity delivery is active.",
                                "collapse_id": "herdall.test",
                                "priority": 10
                            }
                        });
                        self.send_relay_push(
                            &relay_cfg,
                            &dev.device_id,
                            &dev.apns_env,
                            "alert_token",
                            "alert_grant",
                            alert_tok,
                            "alert",
                            &req_body,
                            &mut dummy_retry_after,
                        )
                        .await
                    } else {
                        continue;
                    }
                } else {
                    continue;
                };
                if res.ok {
                    any_ok = true;
                }
                results.push(res);
            }

            if relay_cfg.enabled {
                if let (Some(fcm_tok), Some(fcm_grant), Some(key_b64)) = (
                    dev.fcm_token.as_ref(),
                    dev.fcm_grant.as_ref(),
                    target.e2ee_key.as_ref(),
                ) {
                    if let Ok(key_32) = decode_b64url_32(key_b64) {
                        let payload = AndroidFcmAlertPayload {
                            title: format!("Herdall · {}", self.host_name),
                            body: "Encrypted Android push delivery is active.".to_string(),
                            session_key: "test".to_string(),
                            status: "waiting_input".to_string(),
                            since_ms: Utc::now().timestamp_millis(),
                            is_completion: false,
                            gate_id: None,
                            payload_digest: None,
                            agent: None,
                            surface: None,
                            harness_name: None,
                            subtitle: None,
                            host_name: Some(non_empty_utf16(&self.host_name, 64, "Herdall Host")),
                            room_id: Some(relay_cfg.room_id()),
                            kind: None,
                            quota_window: None,
                            remaining_pct: None,
                            resets_at_ms: None,
                        };
                        if let Ok(plain) = serde_json::to_vec(&payload) {
                            if let Ok(enc) = encrypt_fcm_envelope(&key_32, &dev.device_id, &plain) {
                                let req_body = serde_json::json!({
                                    "platform": "android",
                                    "kind": "fcm",
                                    "token": fcm_tok,
                                    "grant": fcm_grant,
                                    "fcm": {
                                        "priority": "high",
                                        "collapse_key": "herdall.test",
                                        "e": enc
                                    }
                                });
                                let res = self
                                    .send_relay_push(
                                        &relay_cfg,
                                        &dev.device_id,
                                        "fcm",
                                        "fcm_token",
                                        "fcm_grant",
                                        fcm_tok,
                                        "fcm",
                                        &req_body,
                                        &mut dummy_retry_after,
                                    )
                                    .await;
                                if res.ok {
                                    any_ok = true;
                                }
                                results.push(res);
                            }
                        }
                    }
                }
            }
        }

        if results.is_empty() {
            return ApnsTestResponse {
                ok: false,
                results,
                error: Some(
                    "Registered devices have no push tokens/grants yet. Open Herdall on your phone to sync."
                        .to_string(),
                ),
            };
        }

        ApnsTestResponse {
            ok: any_ok,
            results,
            error: None,
        }
    }

    pub async fn run_loop(
        self: Arc<Self>,
        engine: SessionEngine,
        mut stop_rx: watch::Receiver<bool>,
        seeded: oneshot::Sender<()>,
    ) {
        let mut relay_rx = self.relay_rx.clone();
        let mut gate_rx = self.gate.as_ref().map(|gate| gate.subscribe_config());
        let mut rx = engine.subscribe();
        let mut alerted_transitions: HashSet<(String, String, i64)> = HashSet::new();
        let mut last_active_session_key: Option<String> = None;
        let mut live_memory = LiveActivityMemory::default();
        let mut last_live_push_at: Option<Instant> = None;
        let mut last_pts_attempt: HashMap<String, Instant> = HashMap::new();
        let mut retry_after: HashMap<String, Instant> = HashMap::new();
        let mut quota_alerted_agents: HashSet<AgentKind> = HashSet::new();
        let mut pending_debounce = false;
        let mut was_active = self.client.is_some() || relay_rx.borrow().enabled;

        // Seed current alertable transitions silently so restarts never spam old alerts.
        self.seed_current_transitions(
            &engine,
            &mut alerted_transitions,
            &mut last_active_session_key,
        )
        .await;
        // What happens from here on is alerted.
        let _ = seeded.send(());

        let mut flush_timer = tokio::time::interval(Duration::from_secs(1));
        flush_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        loop {
            let mut urgent_trigger = false;
            let mut normal_trigger = false;
            let mut quota_trigger = false;

            tokio::select! {
                biased;
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        break;
                    }
                }
                res = relay_rx.changed() => {
                    if res.is_err() {
                        break;
                    }
                    let now_active = self.client.is_some() || relay_rx.borrow_and_update().enabled;
                    if !was_active && now_active {
                        self.seed_current_transitions(
                            &engine,
                            &mut alerted_transitions,
                            &mut last_active_session_key,
                        )
                        .await;
                    }
                    was_active = now_active;
                    continue;
                }
                // A phone's permission changed: its Live Activity has to follow.
                _ = async {
                    match gate_rx.as_mut() {
                        Some(changed) => changed.changed().await.is_ok(),
                        None => std::future::pending().await,
                    }
                } => {
                    urgent_trigger = true;
                }
                ev = rx.recv() => {
                    match ev {
                        Ok(StreamEvent::SessionUpdated { session, .. }) => {
                            if matches!(
                                session.status,
                                SessionStatus::WaitingInput
                                    | SessionStatus::Error
                                    | SessionStatus::Ended
                                    | SessionStatus::Idle
                            ) {
                                urgent_trigger = true;
                            } else {
                                normal_trigger = true;
                            }
                        }
                        Ok(StreamEvent::SessionRemoved { .. }) => {
                            urgent_trigger = true;
                        }
                        Ok(StreamEvent::InitialSnapshot { .. }) => {
                            normal_trigger = true;
                        }
                        Ok(StreamEvent::QuotasUpdated { .. }) => {
                            quota_trigger = true;
                        }
                        Ok(StreamEvent::EventAppended { .. })
                        | Ok(StreamEvent::FlightLogUpdated { .. })
                        | Ok(StreamEvent::HostPowerUpdated { .. }) => {}
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            urgent_trigger = true;
                            quota_trigger = true;
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
                _ = flush_timer.tick() => {
                    if pending_debounce
                        && last_live_push_at
                            .map(|t| t.elapsed() >= RUNNING_UPDATE_DEBOUNCE)
                            .unwrap_or(true)
                    {
                        urgent_trigger = true;
                    }
                }
            }

            let relay_cfg = relay_rx.borrow().clone();
            if self.client.is_none() && !relay_cfg.enabled {
                continue;
            }

            if quota_trigger {
                self.dispatch_quota_alerts(
                    &engine,
                    &relay_cfg,
                    &mut quota_alerted_agents,
                    &mut retry_after,
                )
                .await;
            }

            if !urgent_trigger && !normal_trigger {
                continue;
            }

            if normal_trigger
                && !urgent_trigger
                && last_live_push_at
                    .map(|t| t.elapsed() < RUNNING_UPDATE_DEBOUNCE)
                    .unwrap_or(false)
            {
                pending_debounce = true;
                continue;
            }

            pending_debounce = false;
            self.dispatch_cycle(
                &engine,
                &relay_cfg,
                &mut alerted_transitions,
                &mut last_active_session_key,
                &mut live_memory,
                &mut last_live_push_at,
                &mut last_pts_attempt,
                &mut retry_after,
            )
            .await;
        }
    }

    async fn seed_current_transitions(
        &self,
        engine: &SessionEngine,
        alerted_transitions: &mut HashSet<(String, String, i64)>,
        last_active_session_key: &mut Option<String>,
    ) {
        let long_turn_secs = self.current_long_turn_secs();
        let now_ms = Utc::now().timestamp_millis();
        if let Ok((_, mut initial_sessions)) = engine.list_sessions(false, now_ms).await {
            alerted_transitions.extend(alert_keys(&initial_sessions, long_turn_secs));
            take_old_news(&mut initial_sessions);
            if let Some(st) =
                project_live_surface_for_apns(&initial_sessions, &self.host_name, None, now_ms)
            {
                if st.phase != "completed" {
                    *last_active_session_key = Some(st.session_key);
                }
            }
        }
    }

    async fn load_push_targets(&self) -> Vec<ActivePushTarget> {
        let db_path = self.db_path.clone();
        tokio::task::spawn_blocking(move || {
            SqliteStore::open_reader(&db_path)
                .and_then(|s| s.list_active_push_targets())
                .unwrap_or_default()
        })
        .await
        .unwrap_or_default()
    }

    /// Whether `deliver_alert` has a way to reach this phone right now.
    fn can_deliver_alert(&self, relay_cfg: &RelayConfig, target: &ActivePushTarget) -> bool {
        let dev = &target.tokens;
        let ios = dev.alert_token.is_some()
            && (self.client.is_some() || (relay_cfg.enabled && dev.alert_grant.is_some()));
        let android = relay_cfg.enabled
            && dev.fcm_token.is_some()
            && dev.fcm_grant.is_some()
            && target.e2ee_key.is_some();
        ios || android
    }

    /// Sends one alert to every phone: iOS over direct APNs when configured, else the relay;
    /// Android always end-to-end encrypted over the relay.
    async fn deliver_alert(
        &self,
        relay_cfg: &RelayConfig,
        targets: &[ActivePushTarget],
        alert: &OutgoingAlert,
        retry_after: &mut HashMap<String, Instant>,
    ) {
        let watch_only = alert.without_request();
        for target in targets {
            let dev = &target.tokens;
            let alert = if self.may_answer(&dev.device_id) {
                alert
            } else {
                &watch_only
            };
            if let Some(ref alert_tok) = dev.alert_token {
                if let Some(ref active) = self.client {
                    let _ = self
                        .send_apns_request(
                            active,
                            dev,
                            "alert_token",
                            alert_tok,
                            "alert",
                            &active.config.bundle_id,
                            alert.apns_priority,
                            Some(&alert.collapse_id),
                            &alert.direct_payload,
                        )
                        .await;
                } else if relay_cfg.enabled {
                    if let Some(ref grant) = dev.alert_grant {
                        let req_body = serde_json::json!({
                            "platform": "ios",
                            "kind": "alert",
                            "token": alert_tok,
                            "grant": grant,
                            "alert": &alert.relay_alert
                        });
                        let _ = self
                            .send_relay_push(
                                relay_cfg,
                                &dev.device_id,
                                &dev.apns_env,
                                "alert_token",
                                "alert_grant",
                                alert_tok,
                                "alert",
                                &req_body,
                                retry_after,
                            )
                            .await;
                    }
                }
            }

            if !relay_cfg.enabled {
                continue;
            }
            let (Some(fcm_tok), Some(fcm_grant), Some(key_b64)) = (
                dev.fcm_token.as_ref(),
                dev.fcm_grant.as_ref(),
                target.e2ee_key.as_ref(),
            ) else {
                continue;
            };
            let Ok(key_32) = decode_b64url_32(key_b64) else {
                continue;
            };
            let Ok(plain) = serde_json::to_vec(&alert.fcm_payload) else {
                continue;
            };
            let Ok(enc) = encrypt_fcm_envelope(&key_32, &dev.device_id, &plain) else {
                continue;
            };
            let req_body = serde_json::json!({
                "platform": "android",
                "kind": "fcm",
                "token": fcm_tok,
                "grant": fcm_grant,
                "fcm": {
                    "priority": alert.fcm_priority,
                    "collapse_key": &alert.collapse_id,
                    "e": enc
                }
            });
            let _ = self
                .send_relay_push(
                    relay_cfg,
                    &dev.device_id,
                    "fcm",
                    "fcm_token",
                    "fcm_grant",
                    fcm_tok,
                    "fcm",
                    &req_body,
                    retry_after,
                )
                .await;
        }
    }

    /// One low-priority alert per agent, window and reset period once an account limit runs low.
    /// The period is claimed in SQLite before sending, so a restart or a failed send never
    /// repeats it. An agent's first round after start sends only its lowest window
    /// (`alerted_agents` holds the agents past that round).
    async fn dispatch_quota_alerts(
        &self,
        engine: &SessionEngine,
        relay_cfg: &RelayConfig,
        alerted_agents: &mut HashSet<AgentKind>,
        retry_after: &mut HashMap<String, Instant>,
    ) {
        // `0` switches informational alerts (finished turns) off; this is one of them.
        if self.current_long_turn_secs() == 0 {
            return;
        }
        let now_ms = Utc::now().timestamp_millis();
        let Ok((_, _, quotas)) = engine.list_sessions_and_quotas(false, now_ms).await else {
            return;
        };
        let low = low_quota_alerts(&quotas, now_ms);
        if low.is_empty() {
            return;
        }
        // Nobody to tell: leave the period unclaimed for a phone that pairs later.
        let targets = self.load_push_targets().await;
        if !targets.iter().any(|t| self.can_deliver_alert(relay_cfg, t)) {
            return;
        }

        let db_path = self.db_path.clone();
        let claimed = tokio::task::spawn_blocking(move || -> Result<Vec<QuotaAlert>> {
            let mut store = SqliteStore::open_rw(&db_path)?;
            let mut claimed = Vec::new();
            for a in low {
                if store.claim_quota_alert(
                    a.agent.as_str(),
                    a.window_label,
                    a.period_marker_ms,
                    a.period_end_ms,
                    now_ms,
                )? {
                    claimed.push(a);
                }
            }
            Ok(claimed)
        })
        .await
        .map_err(anyhow::Error::from)
        .and_then(|r| r);
        let claimed = match claimed {
            Ok(c) => c,
            Err(e) => {
                warn!("failed to record low-limit alert, not sending it: {e:#}");
                return;
            }
        };

        let room_id = relay_cfg.room_id();
        let first_round: HashSet<AgentKind> = claimed
            .iter()
            .map(|a| a.agent)
            .filter(|a| !alerted_agents.contains(a))
            .collect();
        for quota in &claimed {
            if !alerted_agents.insert(quota.agent) && first_round.contains(&quota.agent) {
                continue;
            }
            let alert = build_quota_alert(
                quota,
                &chrono::Local,
                now_ms,
                &self.host_name,
                &room_id,
                relay_cfg.push_privacy_mode,
            );
            self.deliver_alert(relay_cfg, &targets, &alert, retry_after)
                .await;
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn dispatch_cycle(
        &self,
        engine: &SessionEngine,
        relay_cfg: &RelayConfig,
        alerted_transitions: &mut HashSet<(String, String, i64)>,
        last_active_session_key: &mut Option<String>,
        live_memory: &mut LiveActivityMemory,
        last_live_push_at: &mut Option<Instant>,
        last_pts_attempt: &mut HashMap<String, Instant>,
        retry_after: &mut HashMap<String, Instant>,
    ) {
        if self.client.is_none() && !relay_cfg.enabled {
            return;
        }

        let now_ms = Utc::now().timestamp_millis();
        let now_sec = now_ms / 1000;

        let Ok((_, mut visible_sessions)) = engine.list_sessions(false, now_ms).await else {
            return;
        };
        let long_turn_secs = self.current_long_turn_secs();
        let current_alert_keys = alert_keys(&visible_sessions, long_turn_secs);
        // Old news of an open window rings nobody and keeps no Live Activity up.
        let old_news = take_old_news(&mut visible_sessions);
        alerted_transitions.extend(alert_keys(&old_news, long_turn_secs));
        // Cloud sessions live in RAM only, so after a start they all arrive as if they were new.
        let already_told = visible_sessions.iter().filter(|s| s.cloud.as_ref().is_some_and(|c| c.already_told));
        alerted_transitions.extend(alert_keys(already_told, long_turn_secs));
        let Ok((_, all_sessions)) = engine.list_sessions(true, now_ms).await else {
            return;
        };

        let targets = self.load_push_targets().await;

        if targets.is_empty() {
            return;
        }

        // 1. Background Alert pushes for newly entered unmuted WaitingInput / Error / long-turn Ready sessions
        alerted_transitions.retain(|k| current_alert_keys.contains(k));

        for s in &visible_sessions {
            if !should_send_alert_push(s, long_turn_secs) {
                continue;
            }
            let since_ms = alert_since_ms(s);
            let transition_key = (
                s.session_key.clone(),
                s.status.as_str().to_string(),
                since_ms,
            );
            if !alerted_transitions.insert(transition_key) {
                continue;
            }

            let (title, subtitle, body, is_completion) = extract_alert_fields(s);
            let room_id = relay_cfg.room_id();
            let host_scope = if !room_id.trim().is_empty() {
                room_id.as_str()
            } else {
                self.host_name.as_str()
            };
            let collapse_id = host_scoped_alert_collapse_id(host_scope, &s.session_key);

            let relay_alert = if relay_cfg.push_privacy_mode {
                build_relay_privacy_alert_object(&collapse_id, is_completion)
            } else {
                build_relay_alert_object_with_host(
                    &title,
                    &subtitle,
                    &body,
                    s,
                    &collapse_id,
                    is_completion,
                    Some(&self.host_name),
                    Some(&room_id),
                )
            };
            let alert = OutgoingAlert {
                collapse_id,
                apns_priority: alert_apns_priority(is_completion),
                direct_payload: build_alert_payload_with_privacy(s, relay_cfg.push_privacy_mode),
                relay_alert,
                fcm_priority: "high",
                fcm_payload: build_android_fcm_alert_payload_with_host(
                    s,
                    since_ms,
                    Some(&self.host_name),
                    Some(&room_id),
                ),
            };
            self.deliver_alert(relay_cfg, &targets, &alert, retry_after)
                .await;
        }

        // 2. Live Activity pushes (update / start / rollover / end)
        // Under Lock-Screen Privacy Mode, suppress Live Activity completely on BOTH Direct APNs and Relay!
        if relay_cfg.push_privacy_mode {
            return;
        }

        let projected = project_live_surface_for_apns(
            &visible_sessions,
            &self.host_name,
            last_active_session_key.as_deref(),
            now_ms,
        )
        .or_else(|| {
            last_active_session_key.as_deref().and_then(|key| {
                project_live_surface_for_apns(&all_sessions, &self.host_name, Some(key), now_ms)
                    .filter(|st| st.phase == "completed")
            })
        });

        let Some(state) = projected else {
            *last_active_session_key = None;
            live_memory.clear();
            return;
        };

        let state_changed = live_memory.note_state(&state);
        let watch_only_state = state.without_request();
        let pushes: Vec<(&ActivePushTarget, &ApnsLiveActivityContentState, LiveActivityPush)> = targets
            .iter()
            .map(|target| {
                let device_id = target.tokens.device_id.as_str();
                let variant = if self.may_answer(device_id) {
                    &state
                } else {
                    &watch_only_state
                };
                let push = live_memory.note_device(device_id, variant, state_changed);
                (target, variant, push)
            })
            .filter(|(_, _, push)| *push != LiveActivityPush::None)
            .collect();
        if state_changed || !pushes.is_empty() {
            *last_live_push_at = Some(Instant::now());
        }

        if state.phase == "completed" {
            *last_active_session_key = None;
            // A finished session has no request, so this is the same for every phone.
            let end_payload = build_live_activity_end_payload(&state, now_sec, now_sec + 15 * 60);
            for (target, _, _) in &pushes {
                let dev = &target.tokens;
                if let Some(ref la_tok) = dev.live_activity_token {
                    if let Some(ref active) = self.client {
                        let la_topic = format!("{}.push-type.liveactivity", active.config.bundle_id);
                        let _ = self
                            .send_apns_request(
                                active,
                                dev,
                                "live_activity_token",
                                la_tok,
                                "liveactivity",
                                &la_topic,
                                10,
                                None,
                                &end_payload,
                            )
                            .await;
                    } else if relay_cfg.enabled {
                        if let Some(ref grant) = dev.live_activity_grant {
                            let req_body = serde_json::json!({
                                "platform": "ios",
                                "kind": "la",
                                "token": la_tok,
                                "grant": grant,
                                "live_activity": {
                                    "event": "end",
                                    "timestamp": now_sec,
                                    "dismissal_date": now_sec + 15 * 60,
                                    "content_state": &state,
                                    "priority": 10
                                }
                            });
                            let _ = self
                                .send_relay_push(
                                    relay_cfg,
                                    &dev.device_id,
                                    &dev.apns_env,
                                    "live_activity_token",
                                    "live_activity_grant",
                                    la_tok,
                                    "liveactivity",
                                    &req_body,
                                    retry_after,
                                )
                                .await;
                        }
                    }
                    self.clear_token_async(&dev.device_id, "live_activity_token")
                        .await;
                }
            }
            return;
        }

        *last_active_session_key = Some(state.session_key.clone());
        let priority = if state.is_attention { 10 } else { 5 };
        let start_alert_title = non_empty_utf16(
            &format!("{} · {}", state.headline_project, state.harness_name),
            120,
            "Herdall",
        );
        let start_alert_body = non_empty_utf16(&state.headline_detail, 256, "Agent active");

        for (target, state, push) in pushes {
            let dev = &target.tokens;
            if push == LiveActivityPush::UpdateOnly && dev.live_activity_token.is_none() {
                continue;
            }
            let update_payload = build_live_activity_update_payload(state, now_sec);
            let start_payload = build_live_activity_start_payload(&self.host_name, state, now_sec);
            let needs_rollover = dev
                .live_activity_started_at_ms
                .map(|started| now_ms.saturating_sub(started) >= LIVE_ACTIVITY_ROLLOVER_MS)
                .unwrap_or(false);

            if let Some(ref la_tok) = dev.live_activity_token {
                if !needs_rollover {
                    if let Some(ref active) = self.client {
                        let la_topic = format!("{}.push-type.liveactivity", active.config.bundle_id);
                        let _ = self
                            .send_apns_request(
                                active,
                                dev,
                                "live_activity_token",
                                la_tok,
                                "liveactivity",
                                &la_topic,
                                priority,
                                None,
                                &update_payload,
                            )
                            .await;
                    } else if relay_cfg.enabled {
                        if let Some(ref grant) = dev.live_activity_grant {
                            let req_body = serde_json::json!({
                                "platform": "ios",
                                "kind": "la",
                                "token": la_tok,
                                "grant": grant,
                                "live_activity": {
                                    "event": "update",
                                    "timestamp": now_sec,
                                    "content_state": state,
                                    "priority": priority
                                }
                            });
                            let _ = self
                                .send_relay_push(
                                    relay_cfg,
                                    &dev.device_id,
                                    &dev.apns_env,
                                    "live_activity_token",
                                    "live_activity_grant",
                                    la_tok,
                                    "liveactivity",
                                    &req_body,
                                    retry_after,
                                )
                                .await;
                        }
                    }
                    continue;
                }

                if dev.push_to_start_token.is_some() {
                    let end_now = build_live_activity_end_payload(state, now_sec, now_sec);
                    if let Some(ref active) = self.client {
                        let la_topic = format!("{}.push-type.liveactivity", active.config.bundle_id);
                        let _ = self
                            .send_apns_request(
                                active,
                                dev,
                                "live_activity_token",
                                la_tok,
                                "liveactivity",
                                &la_topic,
                                10,
                                None,
                                &end_now,
                            )
                            .await;
                    } else if relay_cfg.enabled {
                        if let Some(ref grant) = dev.live_activity_grant {
                            let req_body = serde_json::json!({
                                "platform": "ios",
                                "kind": "la",
                                "token": la_tok,
                                "grant": grant,
                                "live_activity": {
                                    "event": "end",
                                    "timestamp": now_sec,
                                    "dismissal_date": now_sec,
                                    "content_state": state,
                                    "priority": 10
                                }
                            });
                            let _ = self
                                .send_relay_push(
                                    relay_cfg,
                                    &dev.device_id,
                                    &dev.apns_env,
                                    "live_activity_token",
                                    "live_activity_grant",
                                    la_tok,
                                    "liveactivity",
                                    &req_body,
                                    retry_after,
                                )
                                .await;
                        }
                    }
                    self.clear_token_async(&dev.device_id, "live_activity_token")
                        .await;
                }
            }

            if let Some(ref pts_tok) = dev.push_to_start_token {
                let cooled_down = last_pts_attempt
                    .get(&dev.device_id)
                    .map(|t| t.elapsed() >= PUSH_TO_START_COOLDOWN)
                    .unwrap_or(true);
                if cooled_down {
                    last_pts_attempt.insert(dev.device_id.clone(), Instant::now());
                    if let Some(ref active) = self.client {
                        let la_topic = format!("{}.push-type.liveactivity", active.config.bundle_id);
                        let _ = self
                            .send_apns_request(
                                active,
                                dev,
                                "push_to_start_token",
                                pts_tok,
                                "liveactivity",
                                &la_topic,
                                10,
                                None,
                                &start_payload,
                            )
                            .await;
                    } else if relay_cfg.enabled {
                        if let Some(ref grant) = dev.push_to_start_grant {
                            let req_body = serde_json::json!({
                                "platform": "ios",
                                "kind": "pts",
                                "token": pts_tok,
                                "grant": grant,
                                "live_activity": {
                                    "event": "start",
                                    "timestamp": now_sec,
                                    "host_name": non_empty_utf16(&self.host_name, 64, "Herdall Host"),
                                    "content_state": state,
                                    "alert_title": &start_alert_title,
                                    "alert_body": &start_alert_body,
                                    "priority": 10
                                }
                            });
                            let _ = self
                                .send_relay_push(
                                    relay_cfg,
                                    &dev.device_id,
                                    &dev.apns_env,
                                    "push_to_start_token",
                                    "push_to_start_grant",
                                    pts_tok,
                                    "liveactivity",
                                    &req_body,
                                    retry_after,
                                )
                                .await;
                        }
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn send_relay_push(
        &self,
        relay_cfg: &RelayConfig,
        device_id: &str,
        apns_env: &str,
        token_field: &str,
        grant_field: &str,
        raw_token: &str,
        kind_label: &str,
        req_body: &serde_json::Value,
        retry_after: &mut HashMap<String, Instant>,
    ) -> ApnsTestDeviceResult {
        let token_key = short_sha256(raw_token);
        if let Some(&until) = retry_after.get(&token_key) {
            if Instant::now() < until {
                return ApnsTestDeviceResult {
                    device_id: device_id.to_string(),
                    apns_env: apns_env.to_string(),
                    kind: kind_label.to_string(),
                    ok: false,
                    status: 429,
                    reason: Some("local_retry_after_active".to_string()),
                };
            }
        }

        let url = format!("{}/v1/push/send", relay_cfg.normalized_url());
        match self
            .relay_http
            .post(&url)
            .bearer_auth(&relay_cfg.host_secret)
            .json(req_body)
            .send()
            .await
        {
            Ok(resp) => {
                let status = resp.status().as_u16();
                let retry_hdr = resp
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.trim().parse::<u64>().ok());
                let body = resp.text().await.unwrap_or_default();
                let parsed: Option<serde_json::Value> = serde_json::from_str(&body).ok();

                if (200..300).contains(&status) {
                    retry_after.remove(&token_key);
                    self.record_success();
                    return ApnsTestDeviceResult {
                        device_id: device_id.to_string(),
                        apns_env: apns_env.to_string(),
                        kind: kind_label.to_string(),
                        ok: true,
                        status,
                        reason: None,
                    };
                }

                let invalid_token = status == 410
                    || parsed
                        .as_ref()
                        .and_then(|v| v.get("invalid_token")?.as_bool())
                        .unwrap_or(false);
                let grant_expired = status == 401
                    && parsed
                        .as_ref()
                        .and_then(|v| v.get("grant_expired")?.as_bool())
                        .unwrap_or(false);

                if invalid_token {
                    warn!(
                        "Relay push rejected stale {} for {} (HTTP {}); clearing token & grant",
                        token_field, device_id, status
                    );
                    self.clear_token_async(device_id, token_field).await;
                } else if grant_expired {
                    warn!(
                        "Relay push grant expired ({}) for {}; clearing grant only",
                        grant_field, device_id
                    );
                    self.clear_grant_async(device_id, grant_field).await;
                } else if status == 429 {
                    let secs = retry_hdr.unwrap_or(60).clamp(5, 300);
                    retry_after.insert(token_key, Instant::now() + Duration::from_secs(secs));
                    warn!("Relay push rate-limited for {} (Retry-After={}s)", device_id, secs);
                }

                let reason = parsed
                    .as_ref()
                    .and_then(|v| v.get("error")?.as_str().map(String::from))
                    .or_else(|| (!body.trim().is_empty()).then(|| body.trim().to_string()));
                self.record_error(format!(
                    "Relay push HTTP {} ({})",
                    status,
                    reason.as_deref().unwrap_or("unknown")
                ));
                ApnsTestDeviceResult {
                    device_id: device_id.to_string(),
                    apns_env: apns_env.to_string(),
                    kind: kind_label.to_string(),
                    ok: false,
                    status,
                    reason,
                }
            }
            Err(e) => {
                let msg = format!("relay push transport error: {e}");
                warn!("{msg}");
                self.record_error(msg.clone());
                ApnsTestDeviceResult {
                    device_id: device_id.to_string(),
                    apns_env: apns_env.to_string(),
                    kind: kind_label.to_string(),
                    ok: false,
                    status: 0,
                    reason: Some(msg),
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn send_apns_request(
        &self,
        active: &ActiveApnsClient,
        device: &DevicePushTokens,
        token_field: &str,
        device_token: &str,
        push_type: &str,
        topic: &str,
        priority: u8,
        collapse_id: Option<&str>,
        payload: &serde_json::Value,
    ) -> ApnsTestDeviceResult {
        let now_sec = Utc::now().timestamp();
        let jwt = match active.signer.bearer_token(now_sec) {
            Ok(j) => j,
            Err(e) => {
                let msg = format!("JWT sign error: {e:#}");
                self.record_error(msg.clone());
                return ApnsTestDeviceResult {
                    device_id: device.device_id.clone(),
                    apns_env: device.apns_env.clone(),
                    kind: push_type.to_string(),
                    ok: false,
                    status: 0,
                    reason: Some(msg),
                };
            }
        };

        let host = if device.apns_env.eq_ignore_ascii_case("production") {
            APNS_PRODUCTION_HOST
        } else {
            APNS_SANDBOX_HOST
        };
        let url = format!("{host}/3/device/{device_token}");

        let mut req = active
            .http
            .post(&url)
            .header("authorization", format!("bearer {jwt}"))
            .header("apns-push-type", push_type)
            .header("apns-topic", topic)
            .header("apns-priority", priority.to_string())
            .json(payload);
        if let Some(cid) = collapse_id {
            req = req.header("apns-collapse-id", cid);
        }

        match req.send().await {
            Ok(resp) => {
                let status = resp.status().as_u16();
                let body = resp.text().await.unwrap_or_default();
                let reason = serde_json::from_str::<serde_json::Value>(&body)
                    .ok()
                    .and_then(|v| v.get("reason")?.as_str().map(String::from))
                    .or_else(|| (!body.trim().is_empty()).then(|| body.trim().to_string()));

                if (200..300).contains(&status) {
                    self.record_success();
                    info!(
                        "APNs {} delivered to {} ({}, http={})",
                        push_type, device.device_id, device.apns_env, status
                    );
                    ApnsTestDeviceResult {
                        device_id: device.device_id.clone(),
                        apns_env: device.apns_env.clone(),
                        kind: push_type.to_string(),
                        ok: true,
                        status,
                        reason: None,
                    }
                } else {
                    let is_dead_token = status == 410
                        || matches!(
                            reason.as_deref(),
                            Some("BadDeviceToken") | Some("Unregistered") | Some("DeviceTokenNotForTopic")
                        );
                    if is_dead_token {
                        warn!(
                            "APNs rejected stale {} for device {} (HTTP {}, reason={:?}); clearing token",
                            token_field, device.device_id, status, reason
                        );
                        self.clear_token_async(&device.device_id, token_field).await;
                    } else {
                        warn!(
                            "APNs {} failed for device {} (HTTP {}, reason={:?})",
                            push_type, device.device_id, status, reason
                        );
                    }
                    self.record_error(format!(
                        "HTTP {} ({})",
                        status,
                        reason.as_deref().unwrap_or("unknown")
                    ));
                    ApnsTestDeviceResult {
                        device_id: device.device_id.clone(),
                        apns_env: device.apns_env.clone(),
                        kind: push_type.to_string(),
                        ok: false,
                        status,
                        reason,
                    }
                }
            }
            Err(e) => {
                let msg = format!("network error: {e}");
                warn!("APNs {} transport error: {}", push_type, msg);
                self.record_error(msg.clone());
                ApnsTestDeviceResult {
                    device_id: device.device_id.clone(),
                    apns_env: device.apns_env.clone(),
                    kind: push_type.to_string(),
                    ok: false,
                    status: 0,
                    reason: Some(msg),
                }
            }
        }
    }

    async fn clear_token_async(&self, device_id: &str, field: &str) {
        let db_path = self.db_path.clone();
        let dev_id = device_id.to_string();
        let field_name = field.to_string();
        let now_ms = Utc::now().timestamp_millis();
        let _ = tokio::task::spawn_blocking(move || {
            if let Ok(mut store) = SqliteStore::open_rw(&db_path) {
                let _ = store.clear_device_push_token_field(&dev_id, &field_name, now_ms);
            }
        })
        .await;
    }

    async fn clear_grant_async(&self, device_id: &str, field: &str) {
        let db_path = self.db_path.clone();
        let dev_id = device_id.to_string();
        let field_name = field.to_string();
        let now_ms = Utc::now().timestamp_millis();
        let _ = tokio::task::spawn_blocking(move || {
            if let Ok(mut store) = SqliteStore::open_rw(&db_path) {
                let _ = store.clear_device_push_grant_field(&dev_id, &field_name, now_ms);
            }
        })
        .await;
    }

    fn record_success(&self) {
        let mut tel = self.telemetry.lock().unwrap_or_else(|e| e.into_inner());
        tel.last_push_at_ms = Some(Utc::now().timestamp_millis());
        tel.last_error = None;
    }

    fn record_error(&self, err: String) {
        let mut tel = self.telemetry.lock().unwrap_or_else(|e| e.into_inner());
        tel.last_error = Some(err);
    }
}

pub fn build_live_activity_update_payload(
    state: &ApnsLiveActivityContentState,
    now_sec: i64,
) -> serde_json::Value {
    serde_json::json!({
        "aps": {
            "timestamp": now_sec,
            "event": "update",
            "stale-date": now_sec + 30 * 60,
            "content-state": state,
        }
    })
}

pub fn build_live_activity_start_payload(
    host_name: &str,
    state: &ApnsLiveActivityContentState,
    now_sec: i64,
) -> serde_json::Value {
    let attrs = ApnsLiveActivityAttributes {
        host_name: host_name.to_string(),
    };
    let alert_title = format!("{} · {}", state.headline_project, state.harness_name);
    serde_json::json!({
        "aps": {
            "timestamp": now_sec,
            "event": "start",
            "attributes-type": "HerdallActivityAttributes",
            "attributes": attrs,
            "stale-date": now_sec + 30 * 60,
            "content-state": state,
            "alert": {
                "title": alert_title,
                "body": state.headline_detail,
            }
        }
    })
}

pub fn build_live_activity_end_payload(
    state: &ApnsLiveActivityContentState,
    now_sec: i64,
    dismissal_sec: i64,
) -> serde_json::Value {
    serde_json::json!({
        "aps": {
            "timestamp": now_sec,
            "event": "end",
            "dismissal-date": dismissal_sec,
            "content-state": state,
        }
    })
}

fn is_user_canceled_reason(reason: Option<&str>) -> bool {
    reason.is_some_and(|r| {
        matches!(
            r.trim().to_ascii_lowercase().as_str(),
            "user_canceled" | "user_cancelled" | "canceled" | "cancelled"
        )
    })
}

/// Takes the sessions out that are only listed because they are still open.
fn take_old_news(sessions: &mut Vec<SessionSnapshot>) -> Vec<SessionSnapshot> {
    let (old, news) = std::mem::take(sessions).into_iter().partition(|s| s.kept_open);
    *sessions = news;
    old
}

/// What a phone may already have been told. Old news counts too: pinned, it is news again, and
/// must not ring a second time.
fn alert_keys<'a>(
    sessions: impl IntoIterator<Item = &'a SessionSnapshot>,
    long_turn_secs: u64,
) -> HashSet<(String, String, i64)> {
    sessions
        .into_iter()
        .filter(|s| is_alertable_state(s, long_turn_secs))
        .map(|s| (s.session_key.clone(), s.status.as_str().to_string(), alert_since_ms(s)))
        .collect()
}

fn is_alertable_state(session: &SessionSnapshot, long_turn_notify_secs: u64) -> bool {
    if session.cloud.as_ref().is_some_and(|c| c.alerts_elsewhere) {
        return false;
    }
    if matches!(
        session.status,
        SessionStatus::WaitingInput | SessionStatus::Error
    ) {
        return true;
    }
    // Phase 4A: Critical Cross-Agent File Collision alerts immediately on active sessions.
    if session.status == SessionStatus::Running
        && session.advisories.iter().any(|a| {
            a.kind == crate::protocol::AdvisoryKind::FileCollision
                && a.severity == crate::protocol::AdvisorySeverity::Critical
        })
    {
        return true;
    }
    // Phase 5: "Watch This Turn" 1-shot alert fires even on short turn completions or stalls.
    if session.watched {
        if matches!(session.status, SessionStatus::Idle | SessionStatus::Ended)
            && !is_user_canceled_reason(session.last_termination_reason.as_deref())
        {
            return true;
        }
        if session.advisories.iter().any(|a| {
            matches!(
                a.kind,
                crate::protocol::AdvisoryKind::ToolStall | crate::protocol::AdvisoryKind::FixLoop
            )
        }) {
            return true;
        }
    }
    if long_turn_notify_secs == 0 || is_user_canceled_reason(session.last_termination_reason.as_deref()) {
        return false;
    }
    let threshold_ms = long_turn_notify_secs.saturating_mul(1000);
    match session.status {
        SessionStatus::Idle => session
            .last_turn_duration_ms
            .is_some_and(|dur| dur >= threshold_ms),
        SessionStatus::Ended if session.run.is_some() => session
            .last_turn_duration_ms
            .is_some_and(|dur| dur >= threshold_ms),
        _ => false,
    }
}

pub fn should_send_alert_push(session: &SessionSnapshot, long_turn_notify_secs: u64) -> bool {
    !session.muted && is_alertable_state(session, long_turn_notify_secs)
}

pub fn format_duration_compact(duration_ms: u64) -> String {
    let total_secs = duration_ms / 1000;
    if total_secs < 60 {
        return format!("{total_secs}s");
    }
    let total_mins = total_secs / 60;
    let rem_secs = total_secs % 60;
    if total_mins < 60 {
        if rem_secs == 0 {
            return format!("{total_mins}m");
        }
        return format!("{total_mins}m {rem_secs}s");
    }
    let hours = total_mins / 60;
    let rem_mins = total_mins % 60;
    if rem_mins == 0 {
        format!("{hours}h")
    } else {
        format!("{hours}h {rem_mins}m")
    }
}

fn extract_alert_fields(session: &SessionSnapshot) -> (String, String, String, bool) {
    let (verb, body, is_completion) = match session.status {
        SessionStatus::Error => ("Error".to_string(), session_caption_line(session), false),
        SessionStatus::WaitingInput => {
            let reason = session
                .waiting
                .as_ref()
                .map(|w| w.reason)
                .unwrap_or(WaitReason::Unknown);
            let msg = session
                .waiting
                .as_ref()
                .and_then(|w| w.message_preview.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            match reason {
                WaitReason::Question => (
                    "Question".to_string(),
                    msg.unwrap_or_else(|| "Waiting for your answer".to_string()),
                    false,
                ),
                WaitReason::Permission => (
                    "Approve".to_string(),
                    msg.unwrap_or_else(|| session_caption_line(session)),
                    false,
                ),
                WaitReason::Unknown => (
                    "Input needed".to_string(),
                    msg.unwrap_or_else(|| session_caption_line(session)),
                    false,
                ),
            }
        }
        SessionStatus::Idle => {
            let verb = match session.last_turn_duration_ms {
                Some(dur) if dur >= 1000 => format!("Done ({})", format_duration_compact(dur)),
                _ => "Done".to_string(),
            };
            (verb, completion_alert_body(session), true)
        }
        SessionStatus::Ended => {
            let verb = match session.last_turn_duration_ms {
                Some(dur) if dur >= 1000 => {
                    format!("Completed ({})", format_duration_compact(dur))
                }
                _ => "Completed".to_string(),
            };
            (verb, completion_alert_body(session), true)
        }
        _ => {
            if let Some(adv) = session.advisories.iter().find(|a| {
                matches!(
                    a.kind,
                    crate::protocol::AdvisoryKind::FileCollision
                        | crate::protocol::AdvisoryKind::ToolStall
                        | crate::protocol::AdvisoryKind::FixLoop
                )
            }) {
                let verb = match adv.kind {
                    crate::protocol::AdvisoryKind::FileCollision => "File collision",
                    crate::protocol::AdvisoryKind::ToolStall => "Stalled",
                    crate::protocol::AdvisoryKind::FixLoop => "Fix loop",
                    _ => "Advisory",
                };
                let adv_body = match adv.detail.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(d) => format!("{} — {d}", adv.title),
                    None => adv.title.clone(),
                };
                (verb.to_string(), adv_body, false)
            } else {
                ("Update".to_string(), session_caption_line(session), false)
            }
        }
    };
    let title = format!("{} · {}", session_display_title(session), verb);
    let subtitle = session_harness_name(session);
    (title, subtitle, body, is_completion)
}

fn privacy_alert_body(is_completion: bool) -> &'static str {
    if is_completion {
        "An agent session finished"
    } else {
        "An agent needs your attention"
    }
}

pub fn build_alert_payload(session: &SessionSnapshot) -> serde_json::Value {
    build_alert_payload_with_privacy(session, false)
}

pub fn build_alert_payload_with_privacy(
    session: &SessionSnapshot,
    privacy_mode: bool,
) -> serde_json::Value {
    let (title, subtitle, body, is_completion) = extract_alert_fields(session);
    if privacy_mode {
        return serde_json::json!({
            "aps": {
                "alert": {
                    "title": "Herdall",
                    "body": privacy_alert_body(is_completion),
                },
                "sound": "default",
                "interruption-level": "active",
            }
        });
    }
    let deep_link = session_deep_link_uri(&session.session_key);
    let mut aps = serde_json::Map::new();
    aps.insert(
        "alert".into(),
        serde_json::json!({
            "title": title,
            "subtitle": subtitle,
            "body": body,
        }),
    );
    aps.insert("sound".into(), serde_json::Value::String("default".into()));
    aps.insert(
        "interruption-level".into(),
        serde_json::Value::String("active".into()),
    );
    aps.insert("mutable-content".into(), serde_json::json!(1));
    if !is_completion {
        // Safe lock-screen & Apple Watch triage ONLY: On Mac (Defer) + Mute. NEVER 1-tap Allow!
        aps.insert(
            "category".into(),
            serde_json::Value::String("HERDALL_ATTENTION".into()),
        );
    }
    let mut root = serde_json::Map::new();
    root.insert("aps".into(), serde_json::Value::Object(aps));
    root.insert(
        "session_key".into(),
        serde_json::Value::String(session.session_key.clone()),
    );
    root.insert("deep_link".into(), serde_json::Value::String(deep_link));
    root.insert(
        "agent".into(),
        serde_json::Value::String(session.agent.as_str().into()),
    );
    root.insert(
        "surface".into(),
        serde_json::Value::String(session.surface.as_str().into()),
    );
    let harness_name = truncate_chars(&subtitle, 40);
    if !harness_name.trim().is_empty() {
        root.insert(
            "harness_name".into(),
            serde_json::Value::String(harness_name),
        );
    }
    if let Some(gate) = session.waiting.as_ref().and_then(|w| w.gate.as_ref()) {
        root.insert(
            "gate_id".into(),
            serde_json::Value::String(gate.gate_id.clone()),
        );
        root.insert(
            "payload_digest".into(),
            serde_json::Value::String(gate.payload_digest.clone()),
        );
    }
    serde_json::Value::Object(root)
}

fn host_scoped_alert_collapse_id(host_scope: &str, session_key: &str) -> String {
    format!(
        "herdall.alert.{}.{}",
        short_sha256(host_scope),
        short_sha256(session_key)
    )
}

#[cfg(test)]
fn build_android_fcm_alert_payload(
    session: &SessionSnapshot,
    since_ms: i64,
) -> AndroidFcmAlertPayload {
    build_android_fcm_alert_payload_with_host(session, since_ms, None, None)
}

fn build_android_fcm_alert_payload_with_host(
    session: &SessionSnapshot,
    since_ms: i64,
    host_name: Option<&str>,
    room_id: Option<&str>,
) -> AndroidFcmAlertPayload {
    let (title, subtitle, body, is_completion) = extract_alert_fields(session);
    let pending_gate = session.waiting.as_ref().and_then(|w| w.gate.as_ref());
    let harness_name = non_empty_utf16(&subtitle, 64, session_agent_display_name(session));
    AndroidFcmAlertPayload {
        title: truncate_chars(&title, 120),
        body: truncate_chars(&body, 256),
        session_key: session.session_key.clone(),
        status: session.status.as_str().to_string(),
        since_ms,
        is_completion,
        gate_id: pending_gate.map(|g| g.gate_id.clone()),
        payload_digest: pending_gate.map(|g| g.payload_digest.clone()),
        agent: Some(session.agent.as_str().to_string()),
        surface: Some(session.surface.as_str().to_string()),
        harness_name: Some(harness_name.clone()),
        subtitle: Some(harness_name),
        host_name: host_name.and_then(clean_host_name),
        room_id: room_id.and_then(clean_room_id),
        kind: None,
        quota_window: None,
        remaining_pct: None,
        resets_at_ms: None,
    }
}

fn clean_host_name(host_name: &str) -> Option<String> {
    let clean = truncate_utf16(host_name.trim(), 64).trim().to_string();
    (!clean.is_empty()).then_some(clean)
}

fn clean_room_id(room_id: &str) -> Option<String> {
    let clean = room_id.trim();
    (!clean.is_empty() && clean.len() <= 96).then(|| clean.to_string())
}

const QUOTA_ALERT_KIND: &str = "quota_low";

/// What names this computer in a collapse id: the room, or the name while there is no room.
fn alert_host_scope<'a>(room_id: &'a str, host_name: &'a str) -> &'a str {
    let room = room_id.trim();
    if !room.is_empty() && room.len() <= 96 {
        room
    } else {
        host_name
    }
}

/// A low-limit alert goes out as a completion alert, which every app version and the relay
/// accept. It has no session: iOS gets no `session_key` and Android an empty one, so a tap just
/// opens the app. The collapse id is `herdall.quota.<computer>.<limit>[.<period>]` (iOS sees it as
/// the notification identifier, the only marker that survives the relay's payload check). The limit
/// part is the same on every computer. The period is the reset time in whole minutes since 1970;
/// two computers on one account report it a few minutes apart, so phones compare it with a
/// tolerance. It is left out when the reset is unknown and in private mode, where it would be a new
/// readable fact.
fn build_quota_alert<Tz: chrono::TimeZone>(
    quota: &QuotaAlert,
    tz: &Tz,
    now_ms: i64,
    host_name: &str,
    room_id: &str,
    privacy_mode: bool,
) -> OutgoingAlert
where
    Tz::Offset: std::fmt::Display,
{
    let agent = quota.agent.as_str();
    let title = quota.title(agent_display_name(quota.agent));
    let body = quota.body(now_ms, tz);
    let clean_room = clean_room_id(room_id);
    let clean_host = clean_host_name(host_name);
    let mut collapse_id = format!(
        "herdall.quota.{}.{}",
        short_sha256(alert_host_scope(room_id, host_name)),
        short_sha256(&quota.id())
    );
    if let Some(reset) = quota.resets_at_ms.filter(|_| !privacy_mode) {
        collapse_id.push_str(&format!(".{}", reset / 60_000));
    }
    let apns_priority = alert_apns_priority(true);

    let (direct_payload, mut relay_alert) = if privacy_mode {
        let body = "An agent limit is running low";
        (
            serde_json::json!({
                "aps": {
                    "alert": { "title": "Herdall", "body": body },
                    "sound": "default",
                    "interruption-level": "active",
                    // The phone's extension has to see it to keep a second computer quiet.
                    "mutable-content": 1,
                }
            }),
            serde_json::json!({ "title": "Herdall", "body": body, "mutable_content": true }),
        )
    } else {
        let mut relay = serde_json::json!({
            "title": title,
            "body": body,
            "agent": agent,
            "mutable_content": true,
        });
        if let Some(ref host) = clean_host {
            relay["host_name"] = serde_json::json!(host);
        }
        let mut direct = serde_json::json!({
            "aps": {
                "alert": { "title": title, "body": body },
                "sound": "default",
                "interruption-level": "active",
                "mutable-content": 1,
            },
            "kind": QUOTA_ALERT_KIND,
            "agent": agent,
            "quota_window": quota.window_label,
            "remaining_pct": quota.remaining_pct,
        });
        if let Some(reset) = quota.resets_at_ms {
            direct["resets_at_ms"] = serde_json::json!(reset);
        }
        (direct, relay)
    };
    relay_alert["collapse_id"] = serde_json::json!(collapse_id);
    relay_alert["priority"] = serde_json::json!(apns_priority);

    OutgoingAlert {
        apns_priority,
        direct_payload,
        relay_alert,
        fcm_priority: "normal",
        fcm_payload: AndroidFcmAlertPayload {
            title,
            body,
            session_key: String::new(),
            // Part of the Android app's duplicate check, so it names the window.
            status: format!("{QUOTA_ALERT_KIND}.{}", quota.id()),
            since_ms: now_ms,
            is_completion: true,
            gate_id: None,
            payload_digest: None,
            agent: Some(agent.to_string()),
            surface: None,
            harness_name: None,
            subtitle: None,
            host_name: clean_host,
            room_id: clean_room,
            kind: Some(QUOTA_ALERT_KIND.to_string()),
            quota_window: Some(quota.window_label.to_string()),
            remaining_pct: Some(quota.remaining_pct),
            resets_at_ms: quota.resets_at_ms,
        },
        collapse_id,
    }
}

pub fn project_live_surface_for_apns(
    sessions: &[SessionSnapshot],
    _host_name: &str,
    last_active_key: Option<&str>,
    now_ms: i64,
) -> Option<ApnsLiveActivityContentState> {
    let running = sessions
        .iter()
        .filter(|s| s.status == SessionStatus::Running)
        .count() as i32;
    let waiting = sessions
        .iter()
        .filter(|s| s.status == SessionStatus::WaitingInput)
        .count() as i32;
    let errors = sessions
        .iter()
        .filter(|s| s.status == SessionStatus::Error)
        .count() as i32;
    let active_total = running + waiting + errors;

    if active_total > 0 {
        let primary = pick_spotlight_session(sessions)?;
        let phase = match primary.status {
            SessionStatus::Error => "error",
            SessionStatus::WaitingInput => "waiting",
            _ => "running",
        };
        let is_attention = matches!(
            primary.status,
            SessionStatus::WaitingInput | SessionStatus::Error
        );
        let (steps, progress) = build_steps_and_progress(primary, phase);
        let compact = build_compact_chip(primary, phase, running, waiting, errors);
        let started_at_ms = if primary.started_at_ms > 0 {
            primary.started_at_ms
        } else if primary.status_changed_at_ms > 0 {
            primary.status_changed_at_ms
        } else {
            primary.last_event_at_ms
        };

        let pending_gate = primary.waiting.as_ref().and_then(|w| w.gate.as_ref());
        return Some(sanitize_live_activity_state(ApnsLiveActivityContentState {
            phase: phase.to_string(),
            session_key: primary.session_key.clone(),
            deep_link_uri: session_deep_link_uri(&primary.session_key),
            running_count: running,
            waiting_count: waiting,
            error_count: errors,
            headline_agent: session_harness_badge(primary),
            harness_name: session_harness_name(primary),
            headline_project: session_display_title(primary),
            headline_detail: session_live_headline_detail(primary, phase),
            hero_metric: session_hero_metric(primary, phase),
            compact_chip_text: compact,
            progress_fraction: progress,
            steps,
            started_at_ms,
            is_attention,
            updated_at_ms: now_ms,
            gate_id: pending_gate.map(|g| g.gate_id.clone()),
            payload_digest: pending_gate.map(|g| g.payload_digest.clone()),
        }));
    }

    let last_key = last_active_key.filter(|k| !k.is_empty())?;
    let finished = sessions.iter().find(|s| s.session_key == last_key)?;
    if !matches!(finished.status, SessionStatus::Ended | SessionStatus::Idle) {
        return None;
    }
    let completed_steps = if let Some(ref r) = finished.run {
        if !r.nodes.is_empty() {
            r.nodes
                .iter()
                .take(5)
                .map(|n| ApnsStepItem {
                    label: truncate_chars(&n.label, 10),
                    state: "done".to_string(),
                })
                .collect()
        } else {
            default_done_steps()
        }
    } else {
        default_done_steps()
    };
    let raw_caption = session_caption_line(finished);
    let detail = if raw_caption.eq_ignore_ascii_case("Standing by") || raw_caption.is_empty() {
        "Completed".to_string()
    } else {
        raw_caption
    };
    let started_at_ms = if finished.started_at_ms > 0 {
        finished.started_at_ms
    } else {
        finished.last_event_at_ms
    };

    Some(sanitize_live_activity_state(ApnsLiveActivityContentState {
        phase: "completed".to_string(),
        session_key: finished.session_key.clone(),
        deep_link_uri: session_deep_link_uri(&finished.session_key),
        running_count: 0,
        waiting_count: 0,
        error_count: 0,
        headline_agent: session_harness_badge(finished),
        harness_name: session_harness_name(finished),
        headline_project: session_display_title(finished),
        headline_detail: detail,
        hero_metric: session_hero_metric(finished, "completed"),
        compact_chip_text: "DONE".to_string(),
        progress_fraction: Some(1.0),
        steps: completed_steps,
        started_at_ms,
        is_attention: false,
        updated_at_ms: now_ms,
        gate_id: None,
        payload_digest: None,
    }))
}

fn pick_spotlight_session(sessions: &[SessionSnapshot]) -> Option<&SessionSnapshot> {
    sessions
        .iter()
        .find(|s| s.status == SessionStatus::WaitingInput && !s.muted)
        .or_else(|| {
            sessions
                .iter()
                .find(|s| s.status == SessionStatus::Error && !s.muted)
        })
        .or_else(|| {
            sessions
                .iter()
                .find(|s| s.status == SessionStatus::Running && s.pinned)
        })
        .or_else(|| {
            sessions
                .iter()
                .find(|s| s.status == SessionStatus::Running && s.run.is_some())
        })
        .or_else(|| sessions.iter().find(|s| s.status == SessionStatus::Running))
        .or_else(|| {
            sessions
                .iter()
                .find(|s| matches!(s.status, SessionStatus::WaitingInput | SessionStatus::Error))
        })
        .or_else(|| sessions.first())
}

/// Same priority as the clients' `displayTitle` (KMP `SessionSnapshot.displayTitle`, Mac
/// `displayTitle`): `run.title` > `agent_title` > project name > agent name. The daemon and the
/// iOS app both write the Live Activity headline, so they must agree. `agent_title` is already
/// redacted engine-side, and privacy mode replaces push copy and suppresses Live Activities.
fn session_display_title(s: &SessionSnapshot) -> String {
    if let Some(title) = s
        .run
        .as_ref()
        .and_then(|r| r.title.as_deref())
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        return title.to_string();
    }
    if let Some(title) = s.agent_title.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        return title.to_string();
    }
    let proj = s.project_name.trim();
    if !proj.is_empty() {
        proj.to_string()
    } else {
        session_agent_display_name(s).to_string()
    }
}

fn session_agent_display_name(s: &SessionSnapshot) -> &'static str {
    if s.agent == AgentKind::Grok && s.surface != AgentSurface::Cli {
        return "Cursor";
    }
    agent_display_name(s.agent)
}

fn session_harness_name(s: &SessionSnapshot) -> String {
    if let Some(h) = s
        .run
        .as_ref()
        .and_then(|r| r.harness.as_deref())
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        return h.to_string();
    }
    session_agent_display_name(s).to_string()
}

fn session_harness_badge(s: &SessionSnapshot) -> String {
    if let Some(ref r) = s.run {
        if let Some(b) = r.badge.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            return truncate_chars(&b.to_uppercase(), 3);
        }
        if let Some(h) = r.harness.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            let words: Vec<&str> = h
                .split([' ', '-', '_'])
                .filter(|w| !w.is_empty())
                .collect();
            if words.len() >= 2 {
                let c1 = words[0].chars().next().unwrap_or('R');
                let c2 = words[1].chars().next().unwrap_or('N');
                return format!("{c1}{c2}").to_uppercase();
            }
            return truncate_chars(&h.to_uppercase(), 2);
        }
    }
    match s.agent {
        AgentKind::Antigravity => "AG".to_string(),
        AgentKind::Claude => "CL".to_string(),
        AgentKind::Grok => "GK".to_string(),
        AgentKind::Codex => "CX".to_string(),
        AgentKind::Gemini => "GM".to_string(),
        AgentKind::Opencode => "OC".to_string(),
        AgentKind::Windsurf => "WS".to_string(),
        AgentKind::Cline => "CN".to_string(),
        AgentKind::Devin => "DV".to_string(),
        AgentKind::Custom => "RN".to_string(),
    }
}

fn agent_display_name(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::Antigravity => "Antigravity",
        AgentKind::Claude => "Claude",
        AgentKind::Grok => "Grok Build",
        AgentKind::Codex => "Codex",
        AgentKind::Gemini => "Gemini CLI",
        AgentKind::Opencode => "OpenCode",
        AgentKind::Windsurf => "Windsurf",
        AgentKind::Cline => "Cline",
        AgentKind::Devin => "Devin",
        AgentKind::Custom => "Harness",
    }
}

fn plan_steps_counts(steps: &[crate::protocol::RunNode]) -> (usize, usize, usize) {
    let completed = steps
        .iter()
        .filter(|s| matches!(s.state.as_str(), "done" | "skipped"))
        .count();
    let in_progress = steps.iter().filter(|s| s.state == "active").count();
    (completed, in_progress, steps.len())
}

fn session_live_headline_detail(primary: &SessionSnapshot, phase: &str) -> String {
    if phase == "running" && primary.run.is_none() && !primary.plan_steps.is_empty() {
        let active_labels: Vec<&str> = primary
            .plan_steps
            .iter()
            .filter(|s| s.state == "active")
            .map(|s| s.label.trim())
            .filter(|l| !l.is_empty())
            .collect();
        if let Some(&first_label) = active_labels.first() {
            if active_labels.len() >= 2 {
                let suffix = format!(" (+{})", active_labels.len() - 1);
                if first_label.encode_utf16().count() + suffix.encode_utf16().count() <= 80 {
                    return format!("{first_label}{suffix}");
                }
            }
            return first_label.to_string();
        }
    }
    session_caption_line(primary)
}

fn session_hero_metric(s: &SessionSnapshot, phase: &str) -> Option<String> {
    if let Some(ref r) = s.run {
        if let (Some(cur), Some(tot)) = (r.iteration_current, r.iteration_total) {
            if tot > 0 {
                return Some(format!("{cur} / {tot}"));
            }
        }
        if let Some(pct) = r.progress_pct {
            return Some(format!("{}%", pct.min(100)));
        }
        return None;
    }
    if phase == "running" && !s.plan_steps.is_empty() {
        let (completed, _, total) = plan_steps_counts(&s.plan_steps);
        return Some(format!("{completed}/{total}"));
    }
    None
}

fn count_completion_updated_files(s: &SessionSnapshot) -> usize {
    let digest_files = s
        .digest
        .as_ref()
        .map(|d| d.stats.files_edited as usize)
        .unwrap_or(0);
    let repo_touched = s
        .files_touched
        .iter()
        .filter(|p| {
            crate::redact::classify_touched_path_kind(p) == crate::redact::TouchedPathClass::Repo
        })
        .count();
    digest_files.max(repo_touched)
}

/// Strips any `"Ready · "` or `"Finished · "` prefix ONLY when the remainder is a pure
/// file-count metadata line (`"1 file updated"` / `"N files updated"`), ensuring LLM prose
/// is NEVER emitted over APNs or Relay.
fn extract_metadata_file_count_line(headline: &str) -> Option<String> {
    let trimmed = headline.trim();
    let stripped = trimmed
        .strip_prefix("Ready · ")
        .or_else(|| trimmed.strip_prefix("Finished · "))
        .unwrap_or(trimmed)
        .trim();
    if stripped == "1 file updated" {
        return Some("1 file updated".to_string());
    }
    if let Some(num_str) = stripped.strip_suffix(" files updated") {
        if let Ok(n) = num_str.trim().parse::<usize>() {
            if n == 1 {
                return Some("1 file updated".to_string());
            } else if n > 1 {
                return Some(format!("{n} files updated"));
            }
        }
    }
    None
}

fn completion_file_count_caption(s: &SessionSnapshot) -> Option<String> {
    let files = count_completion_updated_files(s);
    if files == 1 {
        return Some("1 file updated".to_string());
    }
    if files > 1 {
        return Some(format!("{files} files updated"));
    }
    s.digest
        .as_ref()
        .and_then(|d| extract_metadata_file_count_line(&d.headline))
}

/// Metadata-only completion alert body for APNs / Relay / FCM.
/// NEVER duplicates `"Ready"` and NEVER emits plaintext LLM prose (`last_outcome_preview`).
fn completion_alert_body(s: &SessionSnapshot) -> String {
    if let Some(p) = s
        .run
        .as_ref()
        .and_then(|r| r.pulse.as_deref())
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        return p.to_string();
    }
    if let Some(files_line) = completion_file_count_caption(s) {
        return files_line;
    }
    if s.status == SessionStatus::Ended && s.run.is_some() {
        "Run finished".to_string()
    } else {
        "Turn finished".to_string()
    }
}

fn session_caption_line(s: &SessionSnapshot) -> String {
    if let Some(p) = s
        .run
        .as_ref()
        .and_then(|r| r.pulse.as_deref())
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        return p.to_string();
    }
    if !matches!(s.status, SessionStatus::Idle | SessionStatus::Ended) {
        if let Some(ref d) = s.digest {
            if !d.headline.trim().is_empty() {
                return d.headline.clone();
            }
        }
    }
    match s.status {
        SessionStatus::WaitingInput => s
            .waiting
            .as_ref()
            .and_then(|w| w.message_preview.as_deref())
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| "Needs your approval on Mac".to_string()),
        SessionStatus::Error => s
            .last_error
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| "Blocked by error".to_string()),
        SessionStatus::Running => s
            .active_tools
            .last()
            .and_then(|t| {
                let name = t.name.trim();
                let tgt = t
                    .target_summary
                    .as_deref()
                    .map(str::trim)
                    .filter(|v| !v.is_empty());
                match (name.is_empty(), tgt) {
                    (false, Some(tgt)) => Some(format!("{name} → {tgt}")),
                    (false, None) => Some(name.to_string()),
                    (true, Some(tgt)) => Some(tgt.to_string()),
                    (true, None) => None,
                }
            })
            .or_else(|| {
                s.last_tool_summary
                    .as_deref()
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| "Running".to_string()),
        SessionStatus::Idle | SessionStatus::Ended => {
            completion_file_count_caption(s).unwrap_or_else(|| "Standing by".to_string())
        }
        SessionStatus::Stale => "No heartbeat recently".to_string(),
    }
}

fn build_compact_chip(
    primary: &SessionSnapshot,
    phase: &str,
    running: i32,
    waiting: i32,
    errors: i32,
) -> String {
    if errors > 0 {
        return if errors > 1 {
            truncate_chars(&format!("ERR {errors}"), 7)
        } else {
            "ERR".to_string()
        };
    }
    if waiting > 0 {
        return if waiting > 1 {
            truncate_chars(&format!("WAIT {waiting}"), 7)
        } else {
            "WAIT".to_string()
        };
    }
    if phase == "completed" {
        return "DONE".to_string();
    }
    if let Some(ref r) = primary.run {
        if let (Some(cur), Some(tot)) = (r.iteration_current, r.iteration_total) {
            if tot > 0 {
                return truncate_chars(&format!("{cur}/{tot}"), 7);
            }
        }
        if let Some(pct) = r.progress_pct {
            return format!("{}%", pct.min(100));
        }
    }
    if phase == "running"
        && primary.run.is_none()
        && !primary.plan_steps.is_empty()
        && (running <= 1 || primary.pinned)
    {
        let (completed, _, total) = plan_steps_counts(&primary.plan_steps);
        return truncate_chars(&format!("{completed}/{total}"), 7);
    }
    if running > 1 {
        return truncate_chars(&format!("{running} LIVE"), 7);
    }
    let stage = if let Some(ref r) = primary.run {
        match r.kind {
            Some(RunKind::Loop) => "LOOP",
            Some(RunKind::Graph) => "GRAPH",
            Some(RunKind::Workflow) => "FLOW",
            Some(RunKind::Agent) => "AGENT",
            None => "LIVE",
        }
    } else if let Some(ref d) = primary.digest {
        d.phase.badge()
    } else if !primary.active_tools.is_empty() {
        "TOOL"
    } else {
        "LIVE"
    };
    truncate_chars(stage, 6)
}

fn build_steps_and_progress(
    session: &SessionSnapshot,
    phase: &str,
) -> (Vec<ApnsStepItem>, Option<f64>) {
    if let Some(ref r) = session.run {
        let frac = effective_run_progress(r);
        if !r.nodes.is_empty() {
            let steps = r
                .nodes
                .iter()
                .take(5)
                .map(|n| {
                    let st = match n.state.to_ascii_lowercase().as_str() {
                        "done" | "completed" | "ok" => "done",
                        "error" | "failed" => "error",
                        "active" | "running" => {
                            if phase == "error" {
                                "error"
                            } else {
                                "active"
                            }
                        }
                        _ => "pending",
                    };
                    ApnsStepItem {
                        label: truncate_chars(&n.label, 10),
                        state: st.to_string(),
                    }
                })
                .collect();
            return (steps, frac);
        }
        if frac.is_some() {
            return (Vec::new(), frac);
        }
    }

    if phase == "running" && session.run.is_none() && !session.plan_steps.is_empty() {
        let (completed, in_progress, total) = plan_steps_counts(&session.plan_steps);
        let frac = ((completed as f64 + 0.5 * in_progress as f64) / total as f64).clamp(0.06, 1.0);
        return (Vec::new(), Some(frac));
    }

    let current_idx: usize = match session.digest.as_ref().map(|d| d.phase) {
        Some(ActivityPhase::Planning | ActivityPhase::Exploring) => 0,
        Some(ActivityPhase::Editing) => 1,
        Some(ActivityPhase::BuildingTesting | ActivityPhase::Delegating) => 2,
        Some(ActivityPhase::Idle | ActivityPhase::Ended) => 3,
        _ => match session.status {
            SessionStatus::Running => {
                if session.active_tools.is_empty() {
                    0
                } else {
                    2
                }
            }
            SessionStatus::Idle | SessionStatus::Ended => 3,
            _ => {
                if session.files_touched.is_empty() {
                    0
                } else {
                    1
                }
            }
        },
    };
    let labels = ["Read", "Edit", "Build", "Done"];
    let steps = labels
        .iter()
        .enumerate()
        .map(|(idx, lbl)| {
            let st = if idx < current_idx {
                "done"
            } else if idx == current_idx {
                if phase == "error" {
                    "error"
                } else {
                    "active"
                }
            } else {
                "pending"
            };
            ApnsStepItem {
                label: (*lbl).to_string(),
                state: st.to_string(),
            }
        })
        .collect();
    let frac = match session.status {
        SessionStatus::WaitingInput => 0.78,
        SessionStatus::Error => 0.38,
        SessionStatus::Idle | SessionStatus::Ended => 1.0,
        SessionStatus::Stale => 0.25,
        SessionStatus::Running => match current_idx {
            0 => 0.28,
            1 => 0.56,
            2 => 0.82,
            _ => 0.94,
        },
    };
    (steps, Some(frac))
}

fn effective_run_progress(r: &crate::protocol::RunMetadata) -> Option<f64> {
    if let Some(pct) = r.progress_pct {
        return Some((pct.min(100) as f64) / 100.0);
    }
    if let (Some(cur), Some(tot)) = (r.iteration_current, r.iteration_total) {
        if tot > 0 {
            return Some((cur.min(tot) as f64 / tot as f64).clamp(0.0, 1.0));
        }
    }
    if !r.nodes.is_empty() {
        let done = r
            .nodes
            .iter()
            .filter(|n| n.state.eq_ignore_ascii_case("done"))
            .count() as f64;
        let active_boost = if r
            .nodes
            .iter()
            .any(|n| n.state.eq_ignore_ascii_case("active"))
        {
            0.45
        } else {
            0.0
        };
        return Some(((done + active_boost) / r.nodes.len() as f64).clamp(0.08, 1.0));
    }
    None
}

fn default_done_steps() -> Vec<ApnsStepItem> {
    ["Read", "Edit", "Build", "Done"]
        .iter()
        .map(|l| ApnsStepItem {
            label: (*l).to_string(),
            state: "done".to_string(),
        })
        .collect()
}

impl ApnsLiveActivityContentState {
    /// For a phone that may not answer.
    fn without_request(&self) -> Self {
        Self {
            gate_id: None,
            payload_digest: None,
            ..self.clone()
        }
    }
}

fn live_state_fingerprint(state: &ApnsLiveActivityContentState) -> String {
    let mut clone = state.clone();
    clone.updated_at_ms = 0;
    serde_json::to_string(&clone).unwrap_or_default()
}

pub fn session_deep_link_uri(session_key: &str) -> String {
    format!("herdall://session?key={}", percent_encode_query(session_key))
}

fn percent_encode_query(raw: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(raw.len());
    for &b in raw.as_bytes() {
        let unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
        }
    }
    out
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    truncate_utf16(s, max_chars)
}

/// Truncates `s` so that its UTF-16 code-unit length (matching JavaScript `string.length`)
/// never exceeds `max_units`, without splitting Unicode scalar values or surrogate pairs.
fn truncate_utf16(s: &str, max_units: usize) -> String {
    let mut units = 0usize;
    let mut out = String::new();
    for ch in s.chars() {
        let w = ch.len_utf16();
        if units + w > max_units {
            break;
        }
        out.push(ch);
        units += w;
    }
    out
}

fn non_empty_utf16(s: &str, max_units: usize, fallback: &str) -> String {
    let truncated = truncate_utf16(s.trim(), max_units);
    let clean = truncated.trim();
    if clean.is_empty() {
        truncate_utf16(fallback, max_units)
    } else {
        clean.to_string()
    }
}

fn alert_apns_priority(is_completion: bool) -> u8 {
    if is_completion {
        5
    } else {
        10
    }
}

fn is_lower_hex(s: &str, expected_len: usize) -> bool {
    s.len() == expected_len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn build_relay_privacy_alert_object(collapse_id: &str, is_completion: bool) -> serde_json::Value {
    serde_json::json!({
        "title": "Herdall",
        "body": privacy_alert_body(is_completion),
        "collapse_id": truncate_utf16(collapse_id, 64),
        "priority": alert_apns_priority(is_completion)
    })
}

#[cfg(test)]
fn build_relay_alert_object(
    title: &str,
    subtitle: &str,
    body: &str,
    session: &SessionSnapshot,
    collapse_id: &str,
    is_completion: bool,
) -> serde_json::Value {
    build_relay_alert_object_with_host(
        title,
        subtitle,
        body,
        session,
        collapse_id,
        is_completion,
        None,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_relay_alert_object_with_host(
    title: &str,
    subtitle: &str,
    body: &str,
    session: &SessionSnapshot,
    collapse_id: &str,
    is_completion: bool,
    host_name: Option<&str>,
    room_id: Option<&str>,
) -> serde_json::Value {
    let mut obj = serde_json::Map::new();
    obj.insert(
        "title".into(),
        serde_json::Value::String(non_empty_utf16(title, 120, "Herdall")),
    );
    let sub = truncate_utf16(subtitle.trim(), 64);
    let sub_clean = sub.trim();
    if !sub_clean.is_empty() {
        obj.insert("subtitle".into(), serde_json::Value::String(sub_clean.to_string()));
    }
    obj.insert(
        "body".into(),
        serde_json::Value::String(non_empty_utf16(body, 256, "Agent update")),
    );
    let sk = session.session_key.trim();
    if !sk.is_empty() && sk.encode_utf16().count() <= 128 {
        obj.insert("session_key".into(), serde_json::Value::String(sk.to_string()));
    }
    let cid = truncate_utf16(collapse_id.trim(), 64);
    if !cid.trim().is_empty() {
        obj.insert("collapse_id".into(), serde_json::Value::String(cid.trim().to_string()));
    }
    if let Some(hn) = host_name
        .map(|h| truncate_utf16(h.trim(), 64))
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty())
    {
        obj.insert("host_name".into(), serde_json::Value::String(hn));
    }
    if let Some(rid) = room_id.map(str::trim).filter(|r| !r.is_empty() && r.len() <= 96) {
        obj.insert("room_id".into(), serde_json::Value::String(rid.to_string()));
    }
    if !is_completion {
        obj.insert("category".into(), serde_json::Value::String("HERDALL_ATTENTION".into()));
    }
    obj.insert("priority".into(), serde_json::json!(alert_apns_priority(is_completion)));
    obj.insert("mutable_content".into(), serde_json::Value::Bool(true));
    obj.insert(
        "agent".into(),
        serde_json::Value::String(session.agent.as_str().into()),
    );
    obj.insert(
        "surface".into(),
        serde_json::Value::String(session.surface.as_str().into()),
    );
    let fallback_harness = session_harness_name(session);
    let harness_name = non_empty_utf16(subtitle, 40, &fallback_harness);
    obj.insert(
        "harness_name".into(),
        serde_json::Value::String(harness_name),
    );
    if let Some(gate) = session.waiting.as_ref().and_then(|w| w.gate.as_ref()) {
        if is_lower_hex(&gate.gate_id, 32) {
            obj.insert(
                "gate_id".into(),
                serde_json::Value::String(gate.gate_id.clone()),
            );
        }
        if is_lower_hex(&gate.payload_digest, 64) {
            obj.insert(
                "payload_digest".into(),
                serde_json::Value::String(gate.payload_digest.clone()),
            );
        }
    }
    serde_json::Value::Object(obj)
}

fn sanitize_live_activity_state(
    mut state: ApnsLiveActivityContentState,
) -> ApnsLiveActivityContentState {
    state.phase = non_empty_utf16(&state.phase, 32, "running");
    state.session_key = non_empty_utf16(&state.session_key, 128, "session");
    state.deep_link_uri = session_deep_link_uri(&state.session_key);
    state.headline_agent = non_empty_utf16(&state.headline_agent, 32, "RN");
    state.harness_name = non_empty_utf16(&state.harness_name, 64, "Harness");
    state.headline_project = non_empty_utf16(&state.headline_project, 80, "Project");
    state.headline_detail = non_empty_utf16(&state.headline_detail, 160, "Active");
    state.compact_chip_text = non_empty_utf16(&state.compact_chip_text, 32, "LIVE");
    state.hero_metric = state
        .hero_metric
        .as_deref()
        .map(|m| truncate_utf16(m.trim(), 64))
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty());
    state.steps.truncate(8);
    for step in &mut state.steps {
        step.label = non_empty_utf16(&step.label, 32, "Step");
        if !matches!(step.state.as_str(), "done" | "active" | "pending" | "error") {
            step.state = "pending".to_string();
        }
    }
    state.gate_id = state.gate_id.filter(|g| is_lower_hex(g, 32));
    state.payload_digest = state.payload_digest.filter(|d| is_lower_hex(d, 64));
    if state.gate_id.is_none() || state.payload_digest.is_none() {
        state.gate_id = None;
        state.payload_digest = None;
    }
    state
}

fn short_sha256(s: &str) -> String {
    let digest = Sha256::digest(s.as_bytes());
    let mut hex = String::with_capacity(16);
    for b in &digest[..8] {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

pub fn validate_non_empty_id(label: &str, raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        bail!("invalid {label}: must be 1..=64 characters");
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{AgentSurface, RunMetadata, RunNode};
    use crate::store::PushTokenUpdate;
    use ring::signature::{KeyPair, UnparsedPublicKey, ECDSA_P256_SHA256_FIXED};
    use tempfile::TempDir;

    #[tokio::test]
    async fn a_start_alerts_nobody_about_cloud_sessions_that_were_there_before() {
        let tmp = TempDir::new().unwrap();
        let db = tmp.path().join("a.db");
        let engine = SessionEngine::start(SqliteStore::open_writer(&db).unwrap()).unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join("d"));
        let relay = RelayConfig { url: "http://127.0.0.1:1".into(), ..RelayConfig::generate_new(true).unwrap() };
        let (_relay_tx, relay_rx) = watch::channel(relay.clone());
        let apns = ApnsDispatcher::from_paths_with_relay(&paths, db, "Mac".into(), relay_rx);
        let now = Utc::now().timestamp_millis();
        let failed: SessionSnapshot = serde_json::from_value(serde_json::json!({
            "session_key": "claude:c1", "agent": "claude", "surface": "cli", "project_name": "demo", "status": "error",
            "seq": 1, "turn_seq": 1, "started_at_ms": now, "status_changed_at_ms": now, "last_event_at_ms": now,
            "cloud": {}
        }))
        .unwrap();
        // Without a phone a cycle only notes what counts as told.
        for already_told in [false, true] {
            let mut s = failed.clone();
            s.cloud.as_mut().unwrap().already_told = already_told;
            engine.set_cloud_session(s, now, now).await.unwrap();
            let mut told = HashSet::new();
            let (mut active, mut live, mut pushed) = (None, LiveActivityMemory::default(), None);
            let (mut attempts, mut retry) = (HashMap::new(), HashMap::new());
            apns.dispatch_cycle(
                &engine, &relay, &mut told, &mut active, &mut live, &mut pushed, &mut attempts, &mut retry,
            )
            .await;
            assert_eq!(told.contains(&("claude:c1".into(), "error".into(), now)), already_told);
        }
    }

    #[test]
    fn a_handle_of_a_cloud_board_may_be_longer_than_a_grant() {
        let long = "a".repeat(6_000);
        assert!(is_valid_push_grant(&format!("hch1.{long}")));
        assert!(!is_valid_push_grant(&format!("{long}.{long}")));
        assert!(!is_valid_push_grant(&format!("hch1.{}", "a".repeat(9_000))));
    }

    #[test]
    fn old_news_stays_among_the_alerts_a_phone_already_had() {
        let mut failed: SessionSnapshot = serde_json::from_value(serde_json::json!({
            "session_key": "claude:old", "agent": "claude", "surface": "cli", "project_name": "demo", "status": "error",
            "seq": 1, "turn_seq": 1, "active_tools": [], "active_subagents": [], "files_touched": [],
            "started_at_ms": 1_000, "status_changed_at_ms": 2_000, "last_event_at_ms": 2_000
        }))
        .unwrap();
        let first = alert_keys(std::slice::from_ref(&failed), 60);
        assert_eq!(first.len(), 1);
        failed.kept_open = true;
        let mut listed = vec![failed];
        let old = take_old_news(&mut listed);
        assert!(listed.is_empty());
        assert_eq!(alert_keys(&old, 60), first, "pinning it later must not ring again");
    }

    #[test]
    fn signs_and_verifies_apns_es256_jwt_and_caches_within_window() {
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
        let pem_body = base64::engine::general_purpose::STANDARD.encode(pkcs8.as_ref());
        let pem = format!(
            "-----BEGIN PRIVATE KEY-----\n{pem_body}\n-----END PRIVATE KEY-----\n"
        );

        let der = parse_p8_pkcs8_der(&pem).unwrap();
        let signer =
            ApnsJwtSigner::from_pkcs8_der("TEAM123456".into(), "ABC123DEFG".into(), &der).unwrap();

        let t0 = 1_760_000_000i64;
        let jwt1 = signer.bearer_token(t0).unwrap();
        let jwt2 = signer.bearer_token(t0 + 600).unwrap();
        assert_eq!(jwt1, jwt2, "JWT must be cached within 45-min window");

        let jwt3 = signer.bearer_token(t0 + JWT_CACHE_TTL_SEC + 1).unwrap();
        assert_ne!(jwt1, jwt3, "JWT must refresh after 45-min TTL");

        let parts: Vec<&str> = jwt1.split('.').collect();
        assert_eq!(parts.len(), 3);
        let header: serde_json::Value =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[0]).unwrap()).unwrap();
        let claims: serde_json::Value =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();
        assert_eq!(header["alg"], "ES256");
        assert_eq!(header["kid"], "ABC123DEFG");
        assert_eq!(claims["iss"], "TEAM123456");
        assert_eq!(claims["iat"], t0);

        let sig_bytes = URL_SAFE_NO_PAD.decode(parts[2]).unwrap();
        assert_eq!(sig_bytes.len(), 64);
        let pub_key = UnparsedPublicKey::new(
            &ECDSA_P256_SHA256_FIXED,
            signer.key_pair.public_key().as_ref(),
        );
        pub_key
            .verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &sig_bytes)
            .expect("ES256 signature must verify cleanly");
    }

    #[test]
    fn live_activity_payloads_match_swift_camel_case_contract() {
        let now_ms = 1_760_000_000_000i64;
        let sess = SessionSnapshot {
            session_key: "custom:nightly-1".into(),
            agent: AgentKind::Custom,
            surface: AgentSurface::Cli,
            project_name: "eval".into(),
            project_root: None,
            cwd: None,
            git_branch: None,
            status: SessionStatus::Running,
            model: None,
            seq: 5,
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
            started_at_ms: now_ms - 60_000,
            status_changed_at_ms: now_ms - 60_000,
            last_event_at_ms: now_ms,
            turn_started_at_ms: Some(now_ms - 60_000),
            last_turn_duration_ms: None,
            last_termination_reason: None,
            pinned: false,
            muted: false,
            digest: None,
            run: Some(RunMetadata {
                kind: Some(RunKind::Loop),
                title: Some("Nightly Eval".into()),
                harness: Some("LangGraph".into()),
                badge: None,
                accent: None,
                progress_pct: None,
                iteration_current: Some(14),
                iteration_total: Some(20),
                nodes: vec![
                    RunNode {
                        id: "1".into(),
                        label: "Fetch".into(),
                        state: "done".into(),
                    },
                    RunNode {
                        id: "2".into(),
                        label: "Patch".into(),
                        state: "active".into(),
                    },
                ],
                current_node: Some("Patch".into()),
                pulse: Some("98.4% pass".into()),
                heartbeat_ttl_sec: None,
                metrics: Default::default(),
                rhythm: vec![],
            }),
            usage: None,
            quota_observed: false,
            rhythm: vec![],
            active_ms: 0,
            file_deltas: std::collections::BTreeMap::new(),
            last_outcome_detail: None,
            advisories: vec![],
            pending_steering_count: 0,
            brake_pending: false,
            last_steering_delivered_at_ms: None,
            watched: false,
            plan_steps: vec![],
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
        };

        let state =
            project_live_surface_for_apns(&[sess], "Alexs-MacBook-Pro", None, now_ms).unwrap();
        let start_payload =
            build_live_activity_start_payload("Alexs-MacBook-Pro", &state, now_ms / 1000);
        let aps = &start_payload["aps"];
        assert_eq!(aps["event"], "start");
        assert_eq!(aps["attributes-type"], "HerdallActivityAttributes");
        assert_eq!(aps["attributes"]["hostName"], "Alexs-MacBook-Pro");
        assert_eq!(aps["alert"]["title"], "Nightly Eval · LangGraph");
        assert_eq!(aps["alert"]["body"], "98.4% pass");

        let cs = &aps["content-state"];
        assert_eq!(cs["phase"], "running");
        assert_eq!(cs["sessionKey"], "custom:nightly-1");
        assert_eq!(cs["deepLinkUri"], "herdall://session?key=custom%3Anightly-1");
        assert_eq!(cs["headlineAgent"], "LA");
        assert_eq!(cs["harnessName"], "LangGraph");
        assert_eq!(cs["headlineProject"], "Nightly Eval");
        assert_eq!(cs["headlineDetail"], "98.4% pass");
        assert_eq!(cs["heroMetric"], "14 / 20");
        assert_eq!(cs["compactChipText"], "14/20");
        assert_eq!(cs["isAttention"], false);
        assert_eq!(cs["steps"][0]["label"], "Fetch");
        assert_eq!(cs["steps"][0]["state"], "done");
    }

    #[test]
    fn store_v3_push_tokens_partial_merge_clear_and_revoke_cleanup() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("herdall.db");
        let mut store = SqliteStore::open_writer(&db_path).unwrap();
        store
            .insert_paired_device("dev-1", "iPhone", "ios", "hash-1", Some("e2ee-1"), 1000)
            .unwrap();

        let saved1 = store
            .upsert_device_push_tokens(
                "dev-1",
                &PushTokenUpdate {
                    apns_env: Some("sandbox".into()),
                    alert_token: Some("aabbccdd".into()),
                    ..Default::default()
                },
                2000,
            )
            .unwrap();
        assert_eq!(saved1.alert_token.as_deref(), Some("aabbccdd"));
        assert!(saved1.live_activity_token.is_none());

        // Partial update adding live_activity_token must keep alert_token intact
        let saved2 = store
            .upsert_device_push_tokens(
                "dev-1",
                &PushTokenUpdate {
                    live_activity_token: Some("11223344".into()),
                    live_activity_started_at_ms: Some(2500),
                    push_to_start_token: Some("55667788".into()),
                    ..Default::default()
                },
                3000,
            )
            .unwrap();
        assert_eq!(saved2.alert_token.as_deref(), Some("aabbccdd"));
        assert_eq!(saved2.live_activity_token.as_deref(), Some("11223344"));
        assert_eq!(saved2.push_to_start_token.as_deref(), Some("55667788"));
        assert_eq!(store.list_active_ios_push_tokens().unwrap().len(), 1);

        // Clearing single field keeps other tokens
        store
            .clear_device_push_token_field("dev-1", "live_activity_token", 4000)
            .unwrap();
        let after_clear = store.get_device_push_tokens("dev-1").unwrap().unwrap();
        assert!(after_clear.live_activity_token.is_none());
        assert_eq!(after_clear.alert_token.as_deref(), Some("aabbccdd"));

        // Revoking device deletes push tokens
        assert!(store.revoke_device("dev-1", 5000).unwrap());
        assert!(store.get_device_push_tokens("dev-1").unwrap().is_none());
        assert!(store.list_active_ios_push_tokens().unwrap().is_empty());
    }

    #[test]
    fn alert_policy_and_payloads_handle_questions_long_turns_and_cancellations() {
        let now_ms = 1_760_000_000_000i64;
        let base = SessionSnapshot {
            session_key: "antigravity:conv-1".into(),
            agent: AgentKind::Antigravity,
            surface: AgentSurface::Cli,
            project_name: "herdall".into(),
            project_root: None,
            cwd: None,
            git_branch: None,
            status: SessionStatus::Idle,
            model: None,
            seq: 1,
            turn_seq: 1,
            active_tools: vec![],
            waiting: None,
            active_subagents: vec![],
            files_touched: vec!["src/apns.rs".into()],
            last_prompt_preview: None,
            last_tool_summary: None,
            last_tool_duration_ms: None,
            last_outcome_preview: None,
            last_error: None,
            started_at_ms: now_ms - 300_000,
            status_changed_at_ms: now_ms,
            last_event_at_ms: now_ms,
            turn_started_at_ms: None,
            last_turn_duration_ms: Some(135_000),
            last_termination_reason: Some("NO_TOOL_CALL".into()),
            pinned: false,
            muted: false,
            digest: None,
            run: None,
            usage: None,
            quota_observed: false,
            rhythm: vec![],
            active_ms: 0,
            file_deltas: std::collections::BTreeMap::new(),
            last_outcome_detail: None,
            advisories: vec![],
            pending_steering_count: 0,
            brake_pending: false,
            last_steering_delivered_at_ms: None,
            watched: false,
            plan_steps: vec![],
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
        };

        // Long idle turn >= 60s fires Done push with formatted duration
        assert!(should_send_alert_push(&base, 60));
        let ready_payload = build_alert_payload(&base);
        assert_eq!(ready_payload["aps"]["alert"]["title"], "herdall · Done (2m 15s)");
        assert_eq!(ready_payload["aps"]["alert"]["subtitle"], "Antigravity");
        assert_eq!(ready_payload["aps"]["alert"]["body"], "1 file updated");
        assert!(ready_payload["aps"].get("category").is_none());

        // Short idle turn < 60s is suppressed
        let mut short_idle = base.clone();
        short_idle.last_turn_duration_ms = Some(59_999);
        assert!(!should_send_alert_push(&short_idle, 60));

        // Disabled threshold (0) suppresses Idle push but keeps WaitingInput / Error
        assert!(!should_send_alert_push(&base, 0));

        // User-canceled long turn is suppressed
        let mut canceled = base.clone();
        canceled.last_termination_reason = Some("USER_CANCELED".into());
        assert!(!should_send_alert_push(&canceled, 60));

        // Muted session never pushes
        let mut muted = base.clone();
        muted.muted = true;
        assert!(!should_send_alert_push(&muted, 60));

        // Plain closed chat session (Ended without custom run) never pushes
        let mut closed_chat = base.clone();
        closed_chat.status = SessionStatus::Ended;
        assert!(!should_send_alert_push(&closed_chat, 60));

        // Completed long custom run DOES push
        let mut custom_done = base.clone();
        custom_done.status = SessionStatus::Ended;
        custom_done.last_turn_duration_ms = Some(3_660_000);
        custom_done.run = Some(RunMetadata {
            title: Some("Nightly Eval".into()),
            harness: Some("LangGraph".into()),
            pulse: Some("All 48 tasks passed".into()),
            ..RunMetadata::default()
        });
        assert!(should_send_alert_push(&custom_done, 60));
        let done_payload = build_alert_payload(&custom_done);
        assert_eq!(
            done_payload["aps"]["alert"]["title"],
            "Nightly Eval · Completed (1h 1m)"
        );
        assert_eq!(done_payload["aps"]["alert"]["body"], "All 48 tasks passed");

        // Antigravity ask_question WaitingInput(Question) pushes immediately with question body
        let mut question = base.clone();
        question.status = SessionStatus::WaitingInput;
        question.waiting = Some(crate::protocol::WaitingState {
            reason: WaitReason::Question,
            message_preview: Some("Deploy to staging or prod?".into()),
            tool_name: Some("ask_question".into()),
            target_summary: None,
            since_ms: now_ms,
            escalated_from_subagent_id: None,
            gate: None,
            questions: vec![],
        });
        assert!(should_send_alert_push(&question, 0));
        let q_payload = build_alert_payload(&question);
        assert_eq!(q_payload["aps"]["alert"]["title"], "herdall · Question");
        assert_eq!(
            q_payload["aps"]["alert"]["body"],
            "Deploy to staging or prod?"
        );

        // Legacy ApnsConfig JSON without long_turn_notify_secs defaults to 60s
        let legacy: ApnsConfig = serde_json::from_str(
            r#"{"enabled":true,"team_id":"T1","key_id":"K1","bundle_id":"dev.herdall.ios","key_path":"/tmp/k.p8"}"#,
        )
        .unwrap();
        assert_eq!(legacy.long_turn_notify_secs, DEFAULT_LONG_TURN_NOTIFY_SECS);
    }

    #[test]
    fn relay_payload_sanitization_enforces_utf16_limits_and_non_empty_strings() {
        // Surrogate-pair emoji (2 UTF-16 code units each): 100 emojis = 200 UTF-16 units -> capped <= 160!
        let emoji_flood = "🚀".repeat(100);
        let truncated = truncate_utf16(&emoji_flood, 160);
        assert_eq!(truncated.encode_utf16().count(), 160);
        assert_eq!(truncated.chars().count(), 80);

        // Odd limit (5 UTF-16 units) with 2-unit emoji never overflows past 5 units (stops at 4)
        let odd_emoji = truncate_utf16("🚀🚀🚀", 5);
        assert_eq!(odd_emoji.encode_utf16().count(), 4);

        // Whitespace-only message_preview / last_error fall back to non-empty copy
        let now_ms = 1_750_000_000_000i64;
        let mut s = SessionSnapshot {
            session_key: "k".repeat(150),
            agent: AgentKind::Claude,
            surface: AgentSurface::Cli,
            project_name: "   ".to_string(),
            project_root: None,
            cwd: None,
            git_branch: None,
            model: None,
            seq: 1,
            turn_seq: 1,
            status: SessionStatus::WaitingInput,
            started_at_ms: now_ms - 5000,
            last_event_at_ms: now_ms,
            status_changed_at_ms: now_ms,
            active_tools: vec![],
            waiting: Some(crate::protocol::WaitingState {
                reason: WaitReason::Permission,
                message_preview: Some("   \n\t  ".into()),
                tool_name: None,
                target_summary: None,
                since_ms: now_ms,
                escalated_from_subagent_id: None,
                gate: None,
                questions: vec![],
            }),
            active_subagents: vec![],
            last_prompt_preview: None,
            last_error: Some("   ".into()),
            last_tool_summary: Some("  ".into()),
            last_tool_duration_ms: None,
            last_outcome_preview: None,
            files_touched: vec![],
            turn_started_at_ms: None,
            last_turn_duration_ms: None,
            last_termination_reason: None,
            pinned: false,
            muted: false,
            digest: Some(crate::protocol::SessionDigest {
                phase: ActivityPhase::Editing,
                headline: emoji_flood.clone(),
                goal: None,
                detail: None,
                stats: Default::default(),
            }),
            run: Some(RunMetadata {
                title: Some("P".repeat(120)),
                harness: Some("H".repeat(90)),
                ..RunMetadata::default()
            }),
            usage: None,
            quota_observed: false,
            rhythm: vec![],
            active_ms: 0,
            file_deltas: std::collections::BTreeMap::new(),
            last_outcome_detail: None,
            advisories: vec![],
            pending_steering_count: 0,
            brake_pending: false,
            last_steering_delivered_at_ms: None,
            watched: false,
            plan_steps: vec![],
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
        };

        let la = project_live_surface_for_apns(&[s.clone()], "Mac", None, now_ms).unwrap();
        assert!(la.headline_detail.encode_utf16().count() <= 160);
        assert!(!la.headline_detail.trim().is_empty());
        assert!(la.headline_project.encode_utf16().count() <= 80);
        assert!(la.harness_name.encode_utf16().count() <= 64);
        assert!(la.session_key.encode_utf16().count() <= 128);

        // Alert object omits session_key when > 128 UTF-16 units and enforces non-empty title/body
        let alert = build_relay_alert_object("   ", "   ", "   ", &s, "c1", false);
        assert_eq!(alert["title"], "Herdall");
        assert_eq!(alert["body"], "Agent update");
        assert!(alert.get("subtitle").is_none());
        assert!(alert.get("session_key").is_none());
        assert_eq!(alert["category"], "HERDALL_ATTENTION");

        // Whitespace-only waiting preview without digest headline falls back cleanly
        s.digest = None;
        assert_eq!(session_caption_line(&s), "Needs your approval on Mac");
        s.status = SessionStatus::Error;
        assert_eq!(session_caption_line(&s), "Blocked by error");

        // Critical Cross-Agent FileCollision triggers push with readable title/body + safe triage category!
        s.status = SessionStatus::Running;
        s.waiting = None;
        s.advisories = vec![crate::protocol::SessionAdvisory {
            id: "col-1".into(),
            kind: crate::protocol::AdvisoryKind::FileCollision,
            severity: crate::protocol::AdvisorySeverity::Critical,
            title: "File collision on src/server.rs".into(),
            detail: Some("Codex also edited src/server.rs".into()),
            related_sessions: vec!["codex:c1".into()],
            target_path: Some("src/server.rs".into()),
            since_ms: now_ms,
        }];
        assert!(should_send_alert_push(&s, 0));
        let col_payload = build_alert_payload(&s);
        assert!(col_payload["aps"]["alert"]["title"]
            .as_str()
            .unwrap()
            .contains("File collision"));
        assert!(col_payload["aps"]["alert"]["body"]
            .as_str()
            .unwrap()
            .contains("src/server.rs"));
        assert_eq!(col_payload["aps"]["category"], "HERDALL_ATTENTION");

        // Waiting gate alert attaches gate_id & payload_digest for lock-screen Defer (never Allow).
        s.status = SessionStatus::WaitingInput;
        s.advisories.clear();
        s.waiting = Some(crate::protocol::WaitingState {
            reason: WaitReason::Permission,
            message_preview: Some("Approve Bash?".into()),
            tool_name: Some("Bash".into()),
            target_summary: Some("cargo test".into()),
            since_ms: now_ms,
            escalated_from_subagent_id: None,
            gate: Some(crate::protocol::PendingGateInfo {
                gate_id: "g-lock-1".into(),
                payload_digest: "dig-lock-1".into(),
                tool_name: "Bash".into(),
                command_preview: "cargo test".into(),
                expires_at_ms: now_ms + 60_000,
                max_expires_at_ms: None,
                remote_allowed: true,
                kind: crate::protocol::GatePromptKind::Command,
                target_path: None,
                diff_preview: None,
                plan_preview: None,
                lines_added: None,
                lines_removed: None,
                risk_level: crate::protocol::GateRiskLevel::Low,
                risk_reasons: vec![],
                session_rule_suggestion: None,
                questions: vec![],
            }),
            questions: vec![],
        });
        let gate_payload = build_alert_payload(&s);
        assert_eq!(gate_payload["aps"]["category"], "HERDALL_ATTENTION");
        assert_eq!(gate_payload["gate_id"], "g-lock-1");
        assert_eq!(gate_payload["payload_digest"], "dig-lock-1");
    }

    #[test]
    fn notification_copy_category_privacy_and_encrypted_fcm_contract() {
        let now_ms = 1_760_000_000_000i64;
        let base = SessionSnapshot {
            session_key: "claude:sess-1".into(),
            agent: AgentKind::Claude,
            surface: AgentSurface::Cli,
            project_name: "herdall".into(),
            project_root: None,
            cwd: None,
            git_branch: None,
            status: SessionStatus::Idle,
            model: None,
            seq: 2,
            turn_seq: 1,
            active_tools: vec![],
            waiting: None,
            active_subagents: vec![],
            files_touched: vec![],
            last_prompt_preview: None,
            last_tool_summary: None,
            last_tool_duration_ms: None,
            last_outcome_preview: Some("I rotated sk_live_secret in config.rs".into()),
            last_error: None,
            started_at_ms: now_ms - 900_000,
            status_changed_at_ms: now_ms,
            last_event_at_ms: now_ms,
            turn_started_at_ms: None,
            last_turn_duration_ms: Some(852_000), // 14m 12s
            last_termination_reason: None,
            pinned: false,
            muted: false,
            digest: Some(crate::protocol::SessionDigest {
                phase: ActivityPhase::Idle,
                headline: "Ready · 16 files updated".into(),
                goal: None,
                detail: None,
                stats: crate::protocol::SessionDigestStats {
                    files_edited: 16,
                    ..Default::default()
                },
            }),
            run: None,
            usage: None,
            quota_observed: false,
            rhythm: vec![],
            active_ms: 0,
            file_deltas: std::collections::BTreeMap::new(),
            last_outcome_detail: None,
            advisories: vec![],
            pending_steering_count: 0,
            brake_pending: false,
            last_steering_delivered_at_ms: None,
            watched: false,
            plan_steps: vec![],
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
        };

        // 1. Completion alert title uses "Done (<dur>)" and strips "Ready · " from body; omits category!
        let done_direct = build_alert_payload(&base);
        assert_eq!(done_direct["aps"]["alert"]["title"], "herdall · Done (14m 12s)");
        assert_eq!(done_direct["aps"]["alert"]["subtitle"], "Claude");
        assert_eq!(done_direct["aps"]["alert"]["body"], "16 files updated");
        assert!(done_direct["aps"].get("category").is_none());

        // Relay completion alert also omits "category": "HERDALL_ATTENTION"
        let (title, subtitle, body, is_completion) = extract_alert_fields(&base);
        assert!(is_completion);
        let done_relay =
            build_relay_alert_object(&title, &subtitle, &body, &base, "cid-1", is_completion);
        assert_eq!(done_relay["title"], "herdall · Done (14m 12s)");
        assert_eq!(done_relay["body"], "16 files updated");
        assert!(done_relay.get("category").is_none());

        // 2. Completion duration < 1s omits "(<dur>)", and zero repo edits + LLM prose digest headline
        // MUST emit metadata-only "Turn finished" (NEVER plaintext LLM prose!)
        let mut llm_prose_idle = base.clone();
        llm_prose_idle.last_turn_duration_ms = Some(500);
        llm_prose_idle.files_touched = vec![
            "/Users/dev/.gemini/antigravity-cli/brain/11111111-2222-3333-4444-555555555555/plan.md"
                .into(),
        ];
        llm_prose_idle.digest = Some(crate::protocol::SessionDigest {
            phase: ActivityPhase::Idle,
            headline: "I rotated sk_live_secret in config.rs".into(),
            goal: None,
            detail: None,
            stats: Default::default(),
        });
        let prose_direct = build_alert_payload(&llm_prose_idle);
        assert_eq!(prose_direct["aps"]["alert"]["title"], "herdall · Done");
        assert_eq!(prose_direct["aps"]["alert"]["body"], "Turn finished");
        assert!(!prose_direct["aps"]["alert"]["body"]
            .as_str()
            .unwrap()
            .contains("sk_live_secret"));

        // Live Activity completion caption also never leaks LLM prose or "Ready · " prefix
        assert_eq!(session_caption_line(&base), "16 files updated");
        assert_eq!(session_caption_line(&llm_prose_idle), "Standing by");

        // 3. Attention titles: Approve, Question, Input needed, Error
        let mut perm = base.clone();
        perm.status = SessionStatus::WaitingInput;
        perm.waiting = Some(crate::protocol::WaitingState {
            reason: WaitReason::Permission,
            message_preview: Some("cargo test".into()),
            tool_name: Some("Bash".into()),
            target_summary: Some("cargo test".into()),
            since_ms: now_ms,
            escalated_from_subagent_id: None,
            gate: Some(crate::protocol::PendingGateInfo {
                gate_id: "g-1".into(),
                payload_digest: "d-1".into(),
                tool_name: "Bash".into(),
                command_preview: "cargo test".into(),
                expires_at_ms: now_ms + 60_000,
                max_expires_at_ms: None,
                remote_allowed: true,
                kind: crate::protocol::GatePromptKind::Command,
                target_path: None,
                diff_preview: None,
                plan_preview: None,
                lines_added: None,
                lines_removed: None,
                risk_level: crate::protocol::GateRiskLevel::Low,
                risk_reasons: vec![],
                session_rule_suggestion: None,
                questions: vec![],
            }),
            questions: vec![],
        });
        let perm_payload = build_alert_payload(&perm);
        assert_eq!(perm_payload["aps"]["alert"]["title"], "herdall · Approve");
        assert_eq!(perm_payload["aps"]["category"], "HERDALL_ATTENTION");

        let mut generic_wait = perm.clone();
        generic_wait.waiting.as_mut().unwrap().reason = WaitReason::Unknown;
        generic_wait.waiting.as_mut().unwrap().gate = None;
        let wait_payload = build_alert_payload(&generic_wait);
        assert_eq!(wait_payload["aps"]["alert"]["title"], "herdall · Input needed");
        assert_eq!(wait_payload["aps"]["category"], "HERDALL_ATTENTION");

        let mut err = base.clone();
        err.status = SessionStatus::Error;
        err.digest = None;
        err.last_error = Some("Exit code 1".into());
        let err_payload = build_alert_payload(&err);
        assert_eq!(err_payload["aps"]["alert"]["title"], "herdall · Error");
        assert_eq!(err_payload["aps"]["category"], "HERDALL_ATTENTION");

        // 4. push_privacy_mode strips metadata identically on BOTH Direct APNs and Relay
        let priv_done_direct = build_alert_payload_with_privacy(&base, true);
        let priv_done_relay = build_relay_privacy_alert_object("cid-1", true);
        assert_eq!(priv_done_direct["aps"]["alert"]["title"], "Herdall");
        assert_eq!(priv_done_relay["title"], "Herdall");
        assert_eq!(
            priv_done_direct["aps"]["alert"]["body"],
            priv_done_relay["body"]
        );
        assert_eq!(priv_done_direct["aps"]["alert"]["body"], "An agent session finished");
        assert!(priv_done_direct["aps"]["alert"].get("subtitle").is_none());
        assert!(priv_done_direct["aps"].get("category").is_none());
        assert!(priv_done_direct.get("session_key").is_none());
        assert!(priv_done_direct.get("deep_link").is_none());
        assert!(priv_done_direct.get("gate_id").is_none());
        assert!(priv_done_direct.get("payload_digest").is_none());
        assert!(priv_done_relay.get("subtitle").is_none());
        assert!(priv_done_relay.get("session_key").is_none());
        assert!(priv_done_relay.get("category").is_none());

        let priv_attn_direct = build_alert_payload_with_privacy(&perm, true);
        let priv_attn_relay = build_relay_privacy_alert_object("cid-2", false);
        assert_eq!(priv_attn_direct["aps"]["alert"]["title"], "Herdall");
        assert_eq!(priv_attn_relay["title"], "Herdall");
        assert_eq!(
            priv_attn_direct["aps"]["alert"]["body"],
            priv_attn_relay["body"]
        );
        assert_eq!(
            priv_attn_direct["aps"]["alert"]["body"],
            "An agent needs your attention"
        );
        assert!(priv_attn_direct["aps"]["alert"].get("subtitle").is_none());
        assert!(priv_attn_direct["aps"].get("category").is_none());
        assert!(priv_attn_direct.get("session_key").is_none());
        assert!(priv_attn_direct.get("gate_id").is_none());
        assert!(priv_attn_direct.get("payload_digest").is_none());
        assert!(priv_attn_relay.get("category").is_none());

        // 5. Encrypted AndroidFcmAlertPayload includes agent, surface, harness_name, subtitle.
        // Verify Grok + Desktop (run: None) resolves "Cursor" across APNs, Live Activity, and FCM,
        // while Grok + CLI (run: None) resolves "Grok Build".
        let mut cursor_desktop = perm.clone();
        cursor_desktop.agent = AgentKind::Grok;
        cursor_desktop.surface = AgentSurface::Desktop;
        cursor_desktop.run = None;
        let cursor_apns = build_alert_payload(&cursor_desktop);
        assert_eq!(cursor_apns["aps"]["alert"]["subtitle"], "Cursor");
        let cursor_la =
            project_live_surface_for_apns(&[cursor_desktop.clone()], "Mac", None, now_ms).unwrap();
        assert_eq!(cursor_la.harness_name, "Cursor");

        let fcm = build_android_fcm_alert_payload(&cursor_desktop, now_ms);
        let plain = serde_json::to_vec(&fcm).unwrap();
        let key = [0x42u8; 32];
        let enc = encrypt_fcm_envelope(&key, "dev-android-1", &plain).unwrap();
        let dec = crate::relay::crypto::decrypt_fcm_envelope(&key, "dev-android-1", &enc).unwrap();
        let parsed: AndroidFcmAlertPayload = serde_json::from_slice(&dec).unwrap();
        assert_eq!(parsed.title, "herdall · Approve");
        assert_eq!(parsed.agent.as_deref(), Some("grok"));
        assert_eq!(parsed.surface.as_deref(), Some("desktop"));
        assert_eq!(parsed.harness_name.as_deref(), Some("Cursor"));
        assert_eq!(parsed.subtitle.as_deref(), Some("Cursor"));
        assert_eq!(parsed.gate_id.as_deref(), Some("g-1"));
        assert_eq!(parsed.payload_digest.as_deref(), Some("d-1"));

        let mut grok_cli = cursor_desktop.clone();
        grok_cli.surface = AgentSurface::Cli;
        let grok_cli_apns = build_alert_payload(&grok_cli);
        assert_eq!(grok_cli_apns["aps"]["alert"]["subtitle"], "Grok Build");
        let grok_cli_fcm = build_android_fcm_alert_payload(&grok_cli, now_ms);
        assert_eq!(grok_cli_fcm.agent.as_deref(), Some("grok"));
        assert_eq!(grok_cli_fcm.surface.as_deref(), Some("cli"));
        assert_eq!(grok_cli_fcm.harness_name.as_deref(), Some("Grok Build"));
        assert_eq!(grok_cli_fcm.subtitle.as_deref(), Some("Grok Build"));

        // Ended custom run without pulse or repo edits emits metadata-only "Run finished"
        let mut custom_no_pulse = llm_prose_idle.clone();
        custom_no_pulse.status = SessionStatus::Ended;
        custom_no_pulse.run = Some(RunMetadata {
            title: Some("Nightly".into()),
            ..RunMetadata::default()
        });
        let custom_no_pulse_payload = build_alert_payload(&custom_no_pulse);
        assert_eq!(custom_no_pulse_payload["aps"]["alert"]["body"], "Run finished");

        // Legacy JSON without the 4 new optional fields still deserializes cleanly
        let legacy: AndroidFcmAlertPayload = serde_json::from_str(
            r#"{"title":"herdall · Done","body":"Turn finished","session_key":"claude:1","status":"idle","since_ms":1000,"is_completion":true}"#,
        )
        .unwrap();
        assert!(legacy.agent.is_none());
        assert!(legacy.surface.is_none());
        assert!(legacy.harness_name.is_none());
        assert!(legacy.subtitle.is_none());
    }

    #[test]
    fn live_activity_projects_plan_steps_ratio_pure_headline_bar_and_stays_under_3800_bytes() {
        let now_ms = 1_760_000_000_000i64;
        let mut s1 = SessionSnapshot {
            session_key: "claude:plan-1".into(),
            agent: AgentKind::Claude,
            surface: AgentSurface::Cli,
            project_name: "herdall".into(),
            project_root: None,
            cwd: None,
            git_branch: None,
            status: SessionStatus::Running,
            model: None,
            seq: 10,
            turn_seq: 1,
            active_tools: vec![],
            waiting: None,
            active_subagents: vec![],
            files_touched: vec![],
            last_prompt_preview: None,
            last_tool_summary: Some("Editing src/apns.rs".into()),
            last_tool_duration_ms: None,
            last_outcome_preview: None,
            last_error: None,
            started_at_ms: now_ms - 30_000,
            status_changed_at_ms: now_ms - 30_000,
            last_event_at_ms: now_ms,
            turn_started_at_ms: Some(now_ms - 30_000),
            last_turn_duration_ms: None,
            last_termination_reason: None,
            pinned: false,
            muted: false,
            digest: Some(crate::protocol::SessionDigest {
                phase: ActivityPhase::Editing,
                headline: "Editing apns.rs".into(),
                goal: None,
                detail: None,
                stats: Default::default(),
            }),
            run: None,
            usage: None,
            quota_observed: false,
            rhythm: vec![],
            active_ms: 0,
            file_deltas: std::collections::BTreeMap::new(),
            last_outcome_detail: None,
            advisories: vec![],
            pending_steering_count: 0,
            brake_pending: false,
            last_steering_delivered_at_ms: None,
            watched: false,
            plan_steps: vec![
                RunNode { id: "s1".into(), label: "Add protocol fields".into(), state: "done".into() },
                RunNode { id: "s2".into(), label: "Skip legacy path".into(), state: "skipped".into() },
                RunNode { id: "s3".into(), label: "Wire APNs projection".into(), state: "active".into() },
                RunNode { id: "s4".into(), label: "Add relay guard".into(), state: "pending".into() },
                RunNode { id: "s5".into(), label: "Add engine tests".into(), state: "pending".into() },
                RunNode { id: "s6".into(), label: "Add adapter tests".into(), state: "pending".into() },
                RunNode { id: "s7".into(), label: "Run clippy".into(), state: "pending".into() },
                RunNode { id: "s8".into(), label: "Verify all tests".into(), state: "pending".into() },
            ],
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
        };

        // 1. Single active running session with 2/8 (1 done + 1 skipped, 1 active)
        let st = project_live_surface_for_apns(&[s1.clone()], "Mac", None, now_ms).unwrap();
        assert_eq!(st.hero_metric.as_deref(), Some("2/8"));
        assert_eq!(st.compact_chip_text, "2/8");
        assert_eq!(st.headline_detail, "Wire APNs projection");
        assert!(!st.headline_detail.contains("2/8"));
        assert!(st.steps.is_empty(), "must render continuous determinate bar, not 4 segments");
        let frac = st.progress_fraction.unwrap();
        assert!((frac - (2.5 / 8.0)).abs() < 1e-6, "got frac={frac}");

        // Headline title follows the clients' displayTitle: run.title > agent_title > project.
        assert_eq!(st.headline_project, "herdall");
        let mut titled = s1.clone();
        titled.agent_title = Some("  Fix login redirect ".into());
        let st_titled = project_live_surface_for_apns(&[titled.clone()], "Mac", None, now_ms).unwrap();
        assert_eq!(st_titled.headline_project, "Fix login redirect");
        let (alert_title, _, _, _) = extract_alert_fields(&titled);
        assert!(alert_title.starts_with("Fix login redirect · "), "{alert_title}");
        titled.agent_title = Some("   ".into());
        let st_blank = project_live_surface_for_apns(&[titled.clone()], "Mac", None, now_ms).unwrap();
        assert_eq!(st_blank.headline_project, "herdall");
        titled.agent_title = Some("Fix login redirect".into());
        titled.run = Some(RunMetadata {
            title: Some("Nightly Eval".into()),
            ..Default::default()
        });
        let st_run = project_live_surface_for_apns(&[titled], "Mac", None, now_ms).unwrap();
        assert_eq!(st_run.headline_project, "Nightly Eval");

        // 2. Two active steps append concise " (+1)" when it fits cleanly
        let mut two_active = s1.clone();
        two_active.plan_steps[3].state = "active".into();
        let st2 = project_live_surface_for_apns(&[two_active], "Mac", None, now_ms).unwrap();
        assert_eq!(st2.headline_detail, "Wire APNs projection (+1)");
        assert!((st2.progress_fraction.unwrap() - (3.0 / 8.0)).abs() < 1e-6);

        // 3. No active step falls back to session_caption_line(primary)
        let mut no_active = s1.clone();
        no_active.plan_steps[2].state = "pending".into();
        let st_no_active = project_live_surface_for_apns(&[no_active], "Mac", None, now_ms).unwrap();
        assert_eq!(st_no_active.headline_detail, "Editing apns.rs");
        assert_eq!(st_no_active.hero_metric.as_deref(), Some("2/8"));
        assert!(st_no_active.steps.is_empty());

        // 4. Multi-running: unpinned keeps "2 LIVE"; pinned shows "2/8"
        let mut s2 = s1.clone();
        s2.session_key = "codex:other".into();
        s2.plan_steps.clear();
        let st_multi_unpinned =
            project_live_surface_for_apns(&[s1.clone(), s2.clone()], "Mac", None, now_ms).unwrap();
        assert_eq!(st_multi_unpinned.compact_chip_text, "2 LIVE");
        assert_eq!(st_multi_unpinned.hero_metric.as_deref(), Some("2/8"));

        s1.pinned = true;
        let st_multi_pinned =
            project_live_surface_for_apns(&[s1.clone(), s2], "Mac", None, now_ms).unwrap();
        assert_eq!(st_multi_pinned.compact_chip_text, "2/8");

        // 5. 20 max-length (80-byte) plan_steps payload MUST stay strictly <= 3800 bytes
        let mut max_sess = s1;
        max_sess.plan_steps = (0..20)
            .map(|i| RunNode {
                id: format!("step-{}", i + 1),
                label: "🚀".repeat(20), // 80 UTF-8 bytes
                state: if i < 5 {
                    "done".into()
                } else if i == 5 {
                    "active".into()
                } else {
                    "pending".into()
                },
            })
            .collect();
        let max_state =
            project_live_surface_for_apns(&[max_sess], "MacBook-Pro-Long-Hostname", None, now_ms)
                .unwrap();
        let payload = build_live_activity_update_payload(&max_state, now_ms / 1000);
        let bytes = serde_json::to_vec(&payload).unwrap();
        assert!(
            bytes.len() <= 3800,
            "APNs Live Activity payload exceeded 3800 bytes: {}",
            bytes.len()
        );
    }

    #[test]
    fn mutable_content_agent_metadata_privacy_and_priority_contract() {
        let now_ms = 1_760_000_000_000i64;
        let valid_gate_id = "0123456789abcdef0123456789abcdef";
        let valid_digest = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let mut s = SessionSnapshot {
            session_key: "grok:cursor-1".into(),
            agent: AgentKind::Grok,
            surface: AgentSurface::Desktop,
            project_name: "herdall".into(),
            project_root: None,
            cwd: None,
            git_branch: None,
            status: SessionStatus::WaitingInput,
            model: None,
            seq: 5,
            turn_seq: 1,
            active_tools: vec![],
            waiting: Some(crate::protocol::WaitingState {
                reason: WaitReason::Permission,
                message_preview: Some("cargo test".into()),
                tool_name: Some("Bash".into()),
                target_summary: Some("cargo test".into()),
                since_ms: now_ms,
                escalated_from_subagent_id: None,
                gate: Some(crate::protocol::PendingGateInfo {
                    gate_id: valid_gate_id.into(),
                    payload_digest: valid_digest.into(),
                    tool_name: "Bash".into(),
                    command_preview: "cargo test".into(),
                    expires_at_ms: now_ms + 60_000,
                    max_expires_at_ms: None,
                    remote_allowed: true,
                    kind: crate::protocol::GatePromptKind::Command,
                    target_path: None,
                    diff_preview: None,
                    plan_preview: None,
                    lines_added: None,
                    lines_removed: None,
                    risk_level: crate::protocol::GateRiskLevel::Low,
                    risk_reasons: vec![],
                    session_rule_suggestion: None,
                    questions: vec![],
                }),
                questions: vec![],
            }),
            active_subagents: vec![],
            files_touched: vec![],
            last_prompt_preview: None,
            last_tool_summary: None,
            last_tool_duration_ms: None,
            last_outcome_preview: None,
            last_error: None,
            started_at_ms: now_ms - 60_000,
            status_changed_at_ms: now_ms,
            last_event_at_ms: now_ms,
            turn_started_at_ms: None,
            last_turn_duration_ms: Some(12_000),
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
            last_outcome_detail: None,
            advisories: vec![],
            pending_steering_count: 0,
            brake_pending: false,
            last_steering_delivered_at_ms: None,
            watched: false,
            plan_steps: vec![],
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
        };

        // Direct APNs non-privacy attention alert sets mutable-content: 1 + agent/surface/harness_name + gate fields
        let direct_attn = build_alert_payload_with_privacy(&s, false);
        assert_eq!(direct_attn["aps"]["mutable-content"], 1);
        assert_eq!(direct_attn["agent"], "grok");
        assert_eq!(direct_attn["surface"], "desktop");
        assert_eq!(direct_attn["harness_name"], "Cursor");
        assert_eq!(direct_attn["gate_id"], valid_gate_id);
        assert_eq!(direct_attn["payload_digest"], valid_digest);
        assert_eq!(alert_apns_priority(false), 10);
        assert_eq!(alert_apns_priority(true), 5);

        // Relay non-privacy attention alert sets priority: 10, mutable_content: true, agent/surface/harness_name, and valid hex gate fields
        let (title, subtitle, body, is_completion) = extract_alert_fields(&s);
        assert!(!is_completion);
        let relay_attn = build_relay_alert_object(&title, &subtitle, &body, &s, "cid-attn", is_completion);
        assert_eq!(relay_attn["priority"], 10);
        assert_eq!(relay_attn["mutable_content"], true);
        assert_eq!(relay_attn["agent"], "grok");
        assert_eq!(relay_attn["surface"], "desktop");
        assert_eq!(relay_attn["harness_name"], "Cursor");
        assert_eq!(relay_attn["gate_id"], valid_gate_id);
        assert_eq!(relay_attn["payload_digest"], valid_digest);

        // Relay non-privacy alert omits non-hex gate_id / payload_digest so Relay schema never rejects
        let mut s_bad_hex = s.clone();
        if let Some(gate) = s_bad_hex.waiting.as_mut().and_then(|w| w.gate.as_mut()) {
            gate.gate_id = "not-32-hex".into();
            gate.payload_digest = "NOT-64-HEX".into();
        }
        let relay_bad_hex = build_relay_alert_object(&title, &subtitle, &body, &s_bad_hex, "cid-bad", false);
        assert!(relay_bad_hex.get("gate_id").is_none());
        assert!(relay_bad_hex.get("payload_digest").is_none());

        // Direct APNs privacy mode omits mutable-content + all metadata/gate fields
        let direct_priv = build_alert_payload_with_privacy(&s, true);
        assert!(direct_priv["aps"].get("mutable-content").is_none());
        assert!(direct_priv.get("agent").is_none());
        assert!(direct_priv.get("surface").is_none());
        assert!(direct_priv.get("harness_name").is_none());
        assert!(direct_priv.get("gate_id").is_none());
        assert!(direct_priv.get("payload_digest").is_none());

        // Relay privacy mode uses priority 10 for attention, priority 5 for completion, and omits all metadata
        let relay_priv_attn = build_relay_privacy_alert_object("cid-attn", false);
        assert_eq!(relay_priv_attn["priority"], 10);
        assert!(relay_priv_attn.get("mutable_content").is_none());
        assert!(relay_priv_attn.get("agent").is_none());
        assert!(relay_priv_attn.get("surface").is_none());
        assert!(relay_priv_attn.get("harness_name").is_none());
        assert!(relay_priv_attn.get("gate_id").is_none());
        assert!(relay_priv_attn.get("payload_digest").is_none());

        let relay_priv_done = build_relay_privacy_alert_object("cid-done", true);
        assert_eq!(relay_priv_done["priority"], 5);
        assert!(relay_priv_done.get("mutable_content").is_none());
        assert!(relay_priv_done.get("agent").is_none());
        assert!(relay_priv_done.get("surface").is_none());
        assert!(relay_priv_done.get("harness_name").is_none());
        assert!(relay_priv_done.get("gate_id").is_none());
        assert!(relay_priv_done.get("payload_digest").is_none());

        // Completion session direct & relay payloads set mutable-content + priority 5 and omit gate fields
        s.status = SessionStatus::Idle;
        s.waiting = None;
        let direct_done = build_alert_payload_with_privacy(&s, false);
        assert_eq!(direct_done["aps"]["mutable-content"], 1);
        assert_eq!(direct_done["agent"], "grok");
        assert_eq!(direct_done["surface"], "desktop");
        assert_eq!(direct_done["harness_name"], "Cursor");
        assert!(direct_done.get("gate_id").is_none());
        assert!(direct_done.get("payload_digest").is_none());

        let (done_title, done_sub, done_body, done_flag) = extract_alert_fields(&s);
        assert!(done_flag);
        let relay_done = build_relay_alert_object(&done_title, &done_sub, &done_body, &s, "cid-done", done_flag);
        assert_eq!(relay_done["priority"], 5);
        assert_eq!(relay_done["mutable_content"], true);
        assert_eq!(relay_done["agent"], "grok");
        assert_eq!(relay_done["surface"], "desktop");
        assert_eq!(relay_done["harness_name"], "Cursor");
        assert!(relay_done.get("gate_id").is_none());
        assert!(relay_done.get("payload_digest").is_none());
    }

    #[test]
    fn antigravity_idle_outcome_prose_never_leaks_into_apns_or_live_activity() {
        let now_ms = 1_795_000_000_000i64;
        let secret_prose = "SUPER_SECRET_ANTIGRAVITY_SUMMARY_PROSE_999";
        let mut s = SessionSnapshot {
            session_key: "antigravity:ag-priv-1".into(),
            agent: AgentKind::Antigravity,
            surface: AgentSurface::Cli,
            project_name: "herdall".into(),
            project_root: Some("/tmp/herdall".into()),
            cwd: Some("/tmp/herdall".into()),
            git_branch: Some("main".into()),
            status: SessionStatus::Idle,
            model: Some("gemini-4-neon-xhigh".into()),
            seq: 5,
            turn_seq: 1,
            active_tools: vec![],
            waiting: None,
            active_subagents: vec![],
            files_touched: vec![],
            last_prompt_preview: Some("Inspect repo".into()),
            last_tool_summary: None,
            last_tool_duration_ms: None,
            last_outcome_preview: Some(secret_prose.into()),
            last_error: None,
            started_at_ms: now_ms - 30_000,
            status_changed_at_ms: now_ms,
            last_event_at_ms: now_ms,
            turn_started_at_ms: None,
            last_turn_duration_ms: Some(15_000),
            last_termination_reason: Some("NO_TOOL_CALL".into()),
            pinned: false,
            muted: false,
            digest: Some(crate::protocol::SessionDigest {
                phase: crate::protocol::ActivityPhase::Idle,
                headline: secret_prose.into(),
                goal: Some("Inspect repo".into()),
                detail: None,
                stats: crate::protocol::SessionDigestStats::default(),
            }),
            run: None,
            usage: None,
            quota_observed: false,
            rhythm: vec![],
            active_ms: 15_000,
            file_deltas: std::collections::BTreeMap::new(),
            last_outcome_detail: Some(format!("## Summary\n{secret_prose}\n\nPush now?")),
            advisories: vec![],
            pending_steering_count: 0,
            brake_pending: false,
            last_steering_delivered_at_ms: None,
            watched: false,
            plan_steps: vec![],
            initial_goal: Some("Inspect repo".into()),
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
        };
        let direct_json = build_alert_payload_with_privacy(&s, false).to_string();
        assert!(!direct_json.contains(secret_prose));
        let (title, sub, body, is_comp) = extract_alert_fields(&s);
        assert!(is_comp);
        let relay_json = build_relay_alert_object(&title, &sub, &body, &s, "cid-ag", is_comp).to_string();
        assert!(!relay_json.contains(secret_prose));
        let caption = session_caption_line(&s);
        assert!(!caption.contains(secret_prose));
        // Also verify privacy_mode = true leaks nothing
        s.status = SessionStatus::Ended;
        let priv_json = build_alert_payload_with_privacy(&s, true).to_string();
        assert!(!priv_json.contains(secret_prose));
    }

    #[tokio::test]
    async fn clear_push_to_start_token_and_host_scoped_collapse_id() {
        let tmp = tempfile::TempDir::new().unwrap();
        let db = tmp.path().join("herdall.db");
        let store = SqliteStore::open_writer(&db).unwrap();
        store
            .insert_paired_device("dev_multi", "iPhone", "ios", "hash_multi", Some("k"), 1000)
            .unwrap();
        drop(store);

        let pts_tok = "a".repeat(64);
        let pts_grant = format!("{}.{}", "a".repeat(24), "b".repeat(43));
        validate_and_store_push_tokens(
            db.clone(),
            "dev_multi".into(),
            RegisterPushTokensPayload {
                apns_env: Some("production".into()),
                push_to_start_token: Some(pts_tok.clone()),
                push_to_start_grant: Some(pts_grant.clone()),
                ..Default::default()
            },
        )
        .await
        .unwrap();

        let reader = SqliteStore::open_reader(&db).unwrap();
        let targets = reader.list_active_push_targets().unwrap();
        assert_eq!(targets[0].tokens.push_to_start_token.as_deref(), Some(pts_tok.as_str()));
        assert_eq!(targets[0].tokens.push_to_start_grant.as_deref(), Some(pts_grant.as_str()));
        drop(reader);

        // Clearing push_to_start_token removes both token and grant cleanly (dormant host)
        validate_and_store_push_tokens(
            db.clone(),
            "dev_multi".into(),
            RegisterPushTokensPayload {
                clear_push_to_start_token: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();

        let reader2 = SqliteStore::open_reader(&db).unwrap();
        let targets2 = reader2.list_active_push_targets().unwrap();
        assert!(targets2[0].tokens.push_to_start_token.is_none());
        assert!(targets2[0].tokens.push_to_start_grant.is_none());

        // Host-scoped collapse_id differentiates identical session_keys across hosts
        let cid_mac = host_scoped_alert_collapse_id("room_mac_1", "claude:sess-1");
        let cid_vps = host_scoped_alert_collapse_id("room_vps_2", "claude:sess-1");
        assert_ne!(cid_mac, cid_vps);
        assert!(cid_mac.len() <= 64);
        assert!(cid_vps.len() <= 64);
    }

    #[test]
    fn a_phone_that_may_not_answer_gets_only_mute() {
        let alert = OutgoingAlert {
            collapse_id: "herdall.alert.a.b".into(),
            apns_priority: 10,
            direct_payload: serde_json::json!({
                "aps": { "alert": { "title": "T" }, "category": "HERDALL_ATTENTION" },
                "session_key": "claude:s1", "gate_id": "a", "payload_digest": "b",
            }),
            relay_alert: serde_json::json!({
                "title": "T", "category": "HERDALL_ATTENTION", "session_key": "claude:s1",
                "gate_id": "a", "payload_digest": "b",
            }),
            fcm_priority: "high",
            fcm_payload: AndroidFcmAlertPayload {
                title: "T".into(),
                body: "B".into(),
                session_key: "claude:s1".into(),
                status: "waiting_input".into(),
                since_ms: 1,
                is_completion: false,
                gate_id: Some("a".into()),
                payload_digest: Some("b".into()),
                agent: None,
                surface: None,
                harness_name: None,
                subtitle: None,
                host_name: None,
                room_id: None,
                kind: None,
                quota_window: None,
                remaining_pct: None,
                resets_at_ms: None,
            },
        };
        let watch_only = alert.without_request();
        assert_eq!(watch_only.direct_payload["aps"]["category"], "HERDALL_SESSION");
        for payload in [&watch_only.direct_payload, &watch_only.relay_alert] {
            assert_eq!(payload["session_key"], "claude:s1");
            assert!(payload.get("gate_id").is_none() && payload.get("payload_digest").is_none());
        }
        assert!(watch_only.relay_alert.get("category").is_none());
        assert_eq!(watch_only.fcm_payload.gate_id, None);
        assert_eq!(watch_only.fcm_payload.payload_digest, None);
        assert_eq!(watch_only.collapse_id, alert.collapse_id);
        // The original is untouched, and an alert without actions stays without them.
        assert_eq!(alert.direct_payload["gate_id"], "a");
        let mut done = alert.clone();
        done.direct_payload = serde_json::json!({ "aps": { "alert": { "title": "T" } } });
        assert!(done.without_request().direct_payload["aps"].get("category").is_none());
    }

    #[test]
    fn live_activity_memory_is_kept_per_phone() {
        use LiveActivityPush::{Full, None as Nothing, UpdateOnly};
        let waiting = ApnsLiveActivityContentState {
            phase: "waiting".into(),
            session_key: "claude:s1".into(),
            deep_link_uri: String::new(),
            running_count: 0,
            waiting_count: 1,
            error_count: 0,
            headline_agent: "CC".into(),
            harness_name: "Claude".into(),
            headline_project: "demo".into(),
            headline_detail: "Run tests".into(),
            hero_metric: None,
            compact_chip_text: "WAIT".into(),
            progress_fraction: None,
            steps: vec![],
            started_at_ms: 1,
            is_attention: true,
            updated_at_ms: 2,
            gate_id: Some("a".repeat(32)),
            payload_digest: Some("b".repeat(64)),
        };
        let watch_only = waiting.without_request();
        let mut memory = LiveActivityMemory::default();
        assert!(memory.note_state(&waiting));
        assert_eq!(memory.note_device("answers", &waiting, true), Full);
        assert_eq!(memory.note_device("watches", &watch_only, true), Full);

        // Only the clock moved.
        let later = ApnsLiveActivityContentState { updated_at_ms: 9, ..waiting.clone() };
        assert!(!memory.note_state(&later));
        assert_eq!(memory.note_device("answers", &later, false), Nothing);
        assert_eq!(memory.note_device("watches", &later.without_request(), false), Nothing);

        // A new request with the same words means nothing to a phone that only watches.
        let next = ApnsLiveActivityContentState { gate_id: Some("c".repeat(32)), ..waiting.clone() };
        assert!(memory.note_state(&next));
        assert_eq!(memory.note_device("answers", &next, true), Full);
        assert_eq!(memory.note_device("watches", &next.without_request(), true), Nothing);

        // A changed permission updates that phone alone and starts nothing.
        assert!(!memory.note_state(&next));
        assert_eq!(memory.note_device("watches", &next, false), UpdateOnly);
        assert_eq!(memory.note_device("answers", &next, false), Nothing);
        assert_eq!(memory.note_device("paired-later", &next, false), Nothing);
        assert_eq!(memory.note_device("paired-later", &next.without_request(), false), UpdateOnly);
    }

    #[test]
    fn limit_alert_id_names_computer_limit_and_period() {
        let now_ms = 1_798_020_000_000;
        let alert = |reset: Option<i64>, host: &str, room: &str, privacy| {
            let quota = crate::protocol::AgentQuota {
                agent: AgentKind::Antigravity,
                windows: vec![crate::protocol::QuotaWindow {
                    label: "7d".into(),
                    remaining_pct: 3,
                    resets_at_ms: reset,
                    period: None,
                }],
                updated_at_ms: now_ms,
            };
            let due = low_quota_alerts(&[quota], now_ms).remove(0);
            build_quota_alert(&due, &Utc, now_ms, host, room, privacy).collapse_id
        };
        let reset = now_ms + 86_400_000;
        let one = alert(Some(reset), "Studio", "room-1", false);
        let parts: Vec<&str> = one.strip_prefix("herdall.quota.").unwrap().split('.').collect();
        assert_eq!(parts[0], short_sha256("room-1"));
        assert_eq!(parts[1], short_sha256("antigravity.7d"));
        assert_eq!(parts[2], (reset / 60_000).to_string());
        assert!(one.len() <= 64, "{} bytes", one.len());

        // Another computer on the same account differs in the first part only.
        let two = alert(Some(reset), "Laptop", "", false);
        assert_eq!(two.split('.').nth(2), Some(short_sha256("Laptop").as_str()));
        assert_eq!(
            two.split('.').skip(3).collect::<Vec<_>>(),
            one.split('.').skip(3).collect::<Vec<_>>()
        );
        // No period without a known reset, and none in private mode.
        assert_eq!(alert(None, "Studio", "room-1", false).split('.').count(), 4);
        assert_eq!(alert(Some(reset), "Studio", "room-1", true).split('.').count(), 4);
    }

    #[test]
    fn the_host_tag_of_health_is_the_one_in_the_alert() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let relay = RelayConfig::generate_new(false).unwrap();
        let room = relay.room_id();
        let (_tx, rx) = watch::channel(relay);
        let dispatcher =
            ApnsDispatcher::from_paths_with_relay(&paths, tmp.path().join("x.db"), "Studio".into(), rx);
        assert_eq!(dispatcher.alert_host_tag(), short_sha256(&room));
        assert_eq!(dispatcher.current_long_turn_secs(), DEFAULT_LONG_TURN_NOTIFY_SECS);
        // Without a gate broker nobody is offered an answer.
        assert!(!dispatcher.may_answer("dev"));
        let gate = Arc::new(GateBroker::new(paths, "ep"));
        let dispatcher = dispatcher.with_gate(gate.clone());
        assert!(!dispatcher.may_answer("dev"));
        gate.update_config(crate::gate::GateConfigPatch {
            enabled: Some(true),
            allow_remote_lan: Some(true),
            add_device_id: Some("dev".into()),
            ..Default::default()
        })
        .unwrap();
        assert!(dispatcher.may_answer("dev"));
        assert!(!dispatcher.may_answer("other"));
        gate.update_config(crate::gate::GateConfigPatch {
            enabled: Some(false),
            ..Default::default()
        })
        .unwrap();
        assert!(!dispatcher.may_answer("dev"));
    }

    #[test]
    fn quota_alert_is_a_quiet_sessionless_completion_alert_on_every_transport() {
        let now_ms = 1_798_020_000_000;
        let quota = crate::protocol::AgentQuota {
            agent: AgentKind::Claude,
            windows: vec![crate::protocol::QuotaWindow {
                label: "5h".into(),
                remaining_pct: 24,
                resets_at_ms: Some(now_ms + 3_600_000),
                period: None,
            }],
            updated_at_ms: now_ms,
        };
        let due = low_quota_alerts(&[quota], now_ms).remove(0);
        let build = |privacy| build_quota_alert(&due, &Utc, now_ms, "Studio", "room-1", privacy);

        let open = build(false);
        assert_eq!(open.apns_priority, 5);
        assert_eq!(open.fcm_priority, "normal");
        assert!(open.collapse_id.starts_with("herdall.quota."));
        assert!(open.collapse_id.len() <= 64);
        for alert in [&open.direct_payload["aps"]["alert"], &open.relay_alert] {
            assert_eq!(alert["title"], "Claude: 24% left");
            assert_eq!(alert["body"], "5-hour limit. Resets at 11:00.");
        }
        assert_eq!(open.direct_payload["aps"]["sound"], "default");
        assert_eq!(open.direct_payload["aps"]["interruption-level"], "active");
        assert_eq!(open.direct_payload["kind"], "quota_low");
        assert_eq!(open.relay_alert["priority"], 5);
        assert_eq!(open.relay_alert["collapse_id"], open.collapse_id.as_str());
        for payload in [&open.direct_payload, &open.direct_payload["aps"], &open.relay_alert] {
            assert!(payload.get("session_key").is_none());
            assert!(payload.get("deep_link").is_none());
            assert!(payload.get("category").is_none());
        }

        // Every field the oldest Android payload requires is there; the empty key opens the app.
        let fcm = serde_json::to_value(&open.fcm_payload).unwrap();
        assert_eq!(fcm["session_key"], "");
        assert_eq!(fcm["status"], "quota_low.claude.5h");
        assert_eq!(fcm["since_ms"], now_ms);
        assert_eq!(fcm["is_completion"], true);
        assert_eq!(fcm["kind"], "quota_low");
        assert_eq!(fcm["quota_window"], "5h");
        assert_eq!(fcm["remaining_pct"], 24);
        assert_eq!(fcm["resets_at_ms"], now_ms + 3_600_000);

        // Privacy mode names neither the agent nor the number in anything Apple can read.
        let private = build(true);
        for text in [private.direct_payload.to_string(), private.relay_alert.to_string()] {
            assert!(text.contains("An agent limit is running low"));
            assert!(!text.to_lowercase().contains("claude"));
            assert!(!text.contains("24"), "{text}");
            assert!(!text.contains("Studio"));
        }
        assert_eq!(private.fcm_payload.title, "Claude: 24% left");
        // On every path the phone's extension runs, or a second computer would ring again.
        for alert in [&open, &private] {
            assert_eq!(alert.direct_payload["aps"]["mutable-content"], 1);
            assert_eq!(alert.relay_alert["mutable_content"], true);
        }
    }
}
