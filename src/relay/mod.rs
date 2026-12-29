pub mod client;
pub mod crypto;
pub(crate) mod proxy;

use crate::paths::HerdallPaths;
use anyhow::{bail, Context, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::fs;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::sync::watch;

pub const DEFAULT_RELAY_URL: &str = "https://relay.herdall.dev";

fn default_true() -> bool {
    true
}

fn default_relay_url() -> String {
    DEFAULT_RELAY_URL.to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_relay_url")]
    pub url: String,
    pub host_secret: String,
    #[serde(default)]
    pub push_privacy_mode: bool,
}

impl RelayConfig {
    pub fn generate_new(enabled: bool) -> Result<Self> {
        let bytes = crypto::random_bytes::<32>()?;
        Ok(Self {
            enabled,
            url: DEFAULT_RELAY_URL.to_string(),
            host_secret: URL_SAFE_NO_PAD.encode(bytes),
            push_privacy_mode: false,
        })
    }

    pub fn room_id(&self) -> String {
        crypto::derive_room_id(&self.host_secret)
    }

    pub fn room_gate_key(&self) -> Result<[u8; 32]> {
        crypto::derive_room_gate_key(&self.host_secret)
    }

    pub fn room_gate_key_b64(&self) -> Result<String> {
        Ok(URL_SAFE_NO_PAD.encode(self.room_gate_key()?))
    }

    pub fn normalized_url(&self) -> String {
        self.url.trim().trim_end_matches('/').to_string()
    }

    pub fn is_custom_url(&self) -> bool {
        !self
            .normalized_url()
            .eq_ignore_ascii_case(DEFAULT_RELAY_URL)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayStatusResponse {
    pub enabled: bool,
    pub url: String,
    pub connected: bool,
    pub remote_clients: usize,
    pub push_privacy_mode: bool,
    pub using_custom_url: bool,
    pub room_id: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RelayConfigPatch {
    pub enabled: Option<bool>,
    pub url: Option<String>,
    pub push_privacy_mode: Option<bool>,
}

/// Validates and normalizes a relay base URL. Only `https://` is permitted in production;
/// `http://127.0.0.1` / `http://localhost` is allowed only when `allow_loopback_http` is `true`.
pub fn validate_relay_url(raw: &str, allow_loopback_http: bool) -> Result<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() || trimmed.len() > 256 {
        bail!("relay URL must be 1..=256 characters");
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        bail!("relay URL contains whitespace or control characters");
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("https://") {
        let rest = &trimmed["https://".len()..];
        if rest.is_empty() || rest.starts_with('/') {
            bail!("relay URL is missing host");
        }
        return Ok(trimmed.to_string());
    }
    if allow_loopback_http
        && (lower.starts_with("http://127.0.0.1:")
            || lower == "http://127.0.0.1"
            || lower.starts_with("http://localhost:")
            || lower == "http://localhost")
    {
        return Ok(trimmed.to_string());
    }
    bail!("relay URL must start with https://")
}

pub fn load_relay_config_raw(paths: &HerdallPaths) -> Result<Option<RelayConfig>> {
    let path = paths.relay_config_path();
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&path)
        .with_context(|| format!("failed to read relay config at {}", path.display()))?;
    let mut cfg: RelayConfig = serde_json::from_str(&raw)
        .with_context(|| format!("failed to parse relay config at {}", path.display()))?;
    cfg.url = cfg.normalized_url();
    if cfg.url.is_empty() {
        cfg.url = DEFAULT_RELAY_URL.to_string();
    }
    Ok(Some(cfg))
}

pub fn save_relay_config(paths: &HerdallPaths, cfg: &RelayConfig) -> Result<()> {
    paths.ensure_dirs()?;
    let bytes = serde_json::to_vec_pretty(cfg)?;
    HerdallPaths::atomic_write(&paths.relay_config_path(), &bytes, Some(0o600))
}

/// Loads `~/.herdall/relay.json` or initializes a fresh secret + config (`0600`).
/// In `#[cfg(test)]` builds, newly generated configs default to `enabled = false` so existing
/// daemon integration tests never dial the public internet unless they write `relay.json` first.
pub fn load_or_init_relay_config(paths: &HerdallPaths) -> Result<RelayConfig> {
    if let Some(cfg) = load_relay_config_raw(paths)? {
        return Ok(cfg);
    }
    let default_enabled = !cfg!(test);
    let cfg = RelayConfig::generate_new(default_enabled)?;
    save_relay_config(paths, &cfg)?;
    Ok(cfg)
}

pub fn rotate_host_secret(cfg: &mut RelayConfig) -> Result<()> {
    let bytes = crypto::random_bytes::<32>()?;
    cfg.host_secret = URL_SAFE_NO_PAD.encode(bytes);
    Ok(())
}

#[derive(Clone)]
pub struct RelayHandle {
    paths: HerdallPaths,
    cfg_tx: watch::Sender<RelayConfig>,
    connected: Arc<AtomicBool>,
    remote_clients: Arc<AtomicUsize>,
}

impl RelayHandle {
    pub fn new(paths: HerdallPaths, initial: RelayConfig) -> Self {
        let (cfg_tx, _) = watch::channel(initial);
        Self {
            paths,
            cfg_tx,
            connected: Arc::new(AtomicBool::new(false)),
            remote_clients: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub fn config(&self) -> RelayConfig {
        self.cfg_tx.borrow().clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<RelayConfig> {
        self.cfg_tx.subscribe()
    }

    pub fn set_connected(&self, connected: bool) {
        self.connected.store(connected, Ordering::Relaxed);
        if !connected {
            self.remote_clients.store(0, Ordering::Relaxed);
        }
    }

    pub fn set_remote_clients(&self, count: usize) {
        self.remote_clients.store(count, Ordering::Relaxed);
    }

    pub fn status(&self) -> RelayStatusResponse {
        let cfg = self.config();
        RelayStatusResponse {
            enabled: cfg.enabled,
            url: cfg.normalized_url(),
            connected: self.connected.load(Ordering::Relaxed),
            remote_clients: self.remote_clients.load(Ordering::Relaxed),
            push_privacy_mode: cfg.push_privacy_mode,
            using_custom_url: cfg.is_custom_url(),
            room_id: cfg.room_id(),
        }
    }

    pub fn apply_patch(
        &self,
        patch: RelayConfigPatch,
        allow_loopback_http: bool,
    ) -> Result<RelayStatusResponse> {
        let mut next = self.config();
        if let Some(enabled) = patch.enabled {
            next.enabled = enabled;
        }
        if let Some(url) = patch.url {
            next.url = validate_relay_url(&url, allow_loopback_http)?;
        }
        if let Some(privacy) = patch.push_privacy_mode {
            next.push_privacy_mode = privacy;
        }
        save_relay_config(&self.paths, &next)?;
        let _ = self.cfg_tx.send(next);
        Ok(self.status())
    }

    /// On a cloud machine the user's computers decide this, so it is not stored there.
    pub fn follow_alert_privacy(&self, hide_details: bool) {
        self.cfg_tx.send_if_modified(|cfg| {
            std::mem::replace(&mut cfg.push_privacy_mode, hide_details) != hide_details
        });
    }

    pub fn rotate_room(&self) -> Result<RelayStatusResponse> {
        let mut next = self.config();
        rotate_host_secret(&mut next)?;
        save_relay_config(&self.paths, &next)?;
        self.set_connected(false);
        let _ = self.cfg_tx.send(next);
        Ok(self.status())
    }
}
