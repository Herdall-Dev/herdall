use crate::protocol::PairedDeviceInfo;
use crate::store::SqliteStore;
use anyhow::{bail, Context, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use qrcode::{Color, QrCode};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

pub const PAIRING_CODE_TTL_MS: i64 = 5 * 60 * 1000;
pub const MAX_PAIRING_ATTEMPTS: u8 = 5;
const PAIR_EXCHANGE_WINDOW_MS: i64 = 60 * 1000;
const MAX_EXCHANGE_HITS_PER_WINDOW: usize = 20;
const LAST_SEEN_TOUCH_INTERVAL_MS: i64 = 60 * 1000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivePairingCode {
    pub code: String,
    pub expires_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairingExchangeResult {
    pub device_id: String,
    pub device_token: String,
    pub e2ee_key: String,
    pub device_name: String,
    pub platform: String,
}

struct PendingCode {
    code: String,
    expires_at_ms: i64,
    failed_attempts: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairValidationError {
    RateLimited,
    Rejected,
}

#[derive(Clone)]
pub struct PairingManager {
    inner: Arc<Mutex<PairingState>>,
    revoked_tx: broadcast::Sender<String>,
}

impl Default for PairingManager {
    fn default() -> Self {
        let (revoked_tx, _) = broadcast::channel(64);
        Self {
            inner: Arc::new(Mutex::new(PairingState::default())),
            revoked_tx,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairingStatusSnapshot {
    pub pending: bool,
    pub expires_at_ms: Option<i64>,
    pub last_paired: Option<PairedDeviceInfo>,
}

#[derive(Default)]
struct PairingState {
    pending: Option<PendingCode>,
    last_paired: Option<PairedDeviceInfo>,
    last_touched: HashMap<String, i64>,
    exchange_hits: VecDeque<i64>,
}

fn random_b64url(len_bytes: usize) -> String {
    let mut bytes = vec![0u8; len_bytes];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn random_hex(len_bytes: usize) -> String {
    let mut bytes = vec![0u8; len_bytes];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256_hex(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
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

fn sanitize_label(raw: &str, fallback: &str, max_len: usize) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(max_len)
        .collect();
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned
    }
}

impl PairingManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn subscribe_revocations(&self) -> broadcast::Receiver<String> {
        self.revoked_tx.subscribe()
    }

    /// Starts a new 5-minute single-use 128-bit pairing code (replacing any prior unused code).
    pub fn start_pairing(&self, now_ms: i64) -> ActivePairingCode {
        let code = random_b64url(16);
        let expires_at_ms = now_ms + PAIRING_CODE_TTL_MS;
        let mut st = self.inner.lock().expect("pairing mutex poisoned");
        st.pending = Some(PendingCode {
            code: code.clone(),
            expires_at_ms,
            failed_attempts: 0,
        });
        st.last_paired = None;
        ActivePairingCode {
            code,
            expires_at_ms,
        }
    }

    pub fn pairing_status(&self, now_ms: i64) -> PairingStatusSnapshot {
        let mut st = self.inner.lock().expect("pairing mutex poisoned");
        if st
            .pending
            .as_ref()
            .is_some_and(|p| now_ms > p.expires_at_ms)
        {
            st.pending = None;
        }
        PairingStatusSnapshot {
            pending: st.pending.is_some(),
            expires_at_ms: st.pending.as_ref().map(|p| p.expires_at_ms),
            last_paired: st.last_paired.clone(),
        }
    }

    /// Returns the currently active (unexpired) pairing code without burning it.
    /// Used by remote E2EE pairing (`pair_c`) to derive the decryption key before burning.
    pub fn active_pairing_code(&self, now_ms: i64) -> Option<String> {
        let mut st = self.inner.lock().expect("pairing mutex poisoned");
        if st
            .pending
            .as_ref()
            .is_some_and(|p| now_ms > p.expires_at_ms)
        {
            st.pending = None;
        }
        st.pending.as_ref().map(|p| p.code.clone())
    }

    /// Records a failed remote pairing attempt (e.g. GCM authentication failure on `pair_c`),
    /// enforcing the exact same 20/min window and 5-attempt lockout as direct LAN pairing.
    pub fn record_failed_pair_attempt(&self, now_ms: i64) -> PairValidationError {
        let mut st = self.inner.lock().expect("pairing mutex poisoned");
        let cutoff = now_ms.saturating_sub(PAIR_EXCHANGE_WINDOW_MS);
        while st.exchange_hits.front().is_some_and(|&ts| ts < cutoff) {
            st.exchange_hits.pop_front();
        }
        if st.exchange_hits.len() >= MAX_EXCHANGE_HITS_PER_WINDOW {
            return PairValidationError::RateLimited;
        }
        st.exchange_hits.push_back(now_ms);
        if let Some(pending) = st.pending.as_mut() {
            if now_ms > pending.expires_at_ms {
                st.pending = None;
            } else {
                pending.failed_attempts = pending.failed_attempts.saturating_add(1);
                if pending.failed_attempts >= MAX_PAIRING_ATTEMPTS {
                    st.pending = None;
                }
            }
        }
        PairValidationError::Rejected
    }

    /// Pure in-memory rate-limited validation of the single-use pairing code. Runs BEFORE any
    /// `spawn_blocking` / SQLite work so unauthenticated floods cannot saturate the blocking pool
    /// or probe whether a pairing session is active.
    pub fn validate_and_burn_code(
        &self,
        code: &str,
        now_ms: i64,
    ) -> std::result::Result<(), PairValidationError> {
        let mut st = self.inner.lock().expect("pairing mutex poisoned");
        let cutoff = now_ms.saturating_sub(PAIR_EXCHANGE_WINDOW_MS);
        while st.exchange_hits.front().is_some_and(|&ts| ts < cutoff) {
            st.exchange_hits.pop_front();
        }
        if st.exchange_hits.len() >= MAX_EXCHANGE_HITS_PER_WINDOW {
            return Err(PairValidationError::RateLimited);
        }
        st.exchange_hits.push_back(now_ms);

        let Some(pending) = st.pending.as_mut() else {
            return Err(PairValidationError::Rejected);
        };
        if now_ms > pending.expires_at_ms {
            st.pending = None;
            return Err(PairValidationError::Rejected);
        }
        if !constant_time_eq(code.trim().as_bytes(), pending.code.as_bytes()) {
            pending.failed_attempts = pending.failed_attempts.saturating_add(1);
            if pending.failed_attempts >= MAX_PAIRING_ATTEMPTS {
                st.pending = None;
            }
            return Err(PairValidationError::Rejected);
        }
        // Valid match: immediately burn single-use code before DB write.
        st.pending = None;
        Ok(())
    }

    /// Mints and persists a new per-device 256-bit Bearer token (SHA-256 hash only in SQLite).
    pub fn mint_and_store_device(
        &self,
        db_path: &Path,
        device_name: &str,
        platform: &str,
        now_ms: i64,
    ) -> Result<PairingExchangeResult> {
        let clean_name = sanitize_label(device_name, "Mobile Device", 64);
        let clean_platform = sanitize_label(platform, "unknown", 24).to_ascii_lowercase();
        let device_id = format!("dev_{}", random_hex(8));
        let device_token = random_b64url(32); // 256-bit token
        let e2ee_key = random_b64url(32); // 256-bit per-device E2EE root secret
        let token_hash = sha256_hex(&device_token);

        let store = SqliteStore::open_rw(db_path)?;
        store.insert_paired_device(
            &device_id,
            &clean_name,
            &clean_platform,
            &token_hash,
            Some(&e2ee_key),
            now_ms,
        )?;

        {
            let mut st = self.inner.lock().expect("pairing mutex poisoned");
            st.last_paired = Some(PairedDeviceInfo {
                device_id: device_id.clone(),
                device_name: clean_name.clone(),
                platform: clean_platform.clone(),
                created_at_ms: now_ms,
                last_seen_ms: now_ms,
                revoked_at_ms: None,
            });
        }

        Ok(PairingExchangeResult {
            device_id,
            device_token,
            e2ee_key,
            device_name: clean_name,
            platform: clean_platform,
        })
    }

    /// Combined validate + mint helper (primarily for synchronous unit tests).
    pub fn exchange_code(
        &self,
        db_path: &Path,
        code: &str,
        device_name: &str,
        platform: &str,
        now_ms: i64,
    ) -> Result<PairingExchangeResult> {
        match self.validate_and_burn_code(code, now_ms) {
            Ok(()) => self.mint_and_store_device(db_path, device_name, platform, now_ms),
            Err(PairValidationError::RateLimited) => bail!("too many pairing attempts"),
            Err(PairValidationError::Rejected) => bail!("pairing rejected"),
        }
    }

    /// Validates a device Bearer token against active (non-revoked) rows in SQLite `paired_devices`.
    pub fn verify_device_token(
        &self,
        db_path: &Path,
        raw_token: &str,
        now_ms: i64,
    ) -> Option<PairedDeviceInfo> {
        let trimmed = raw_token.trim();
        if trimmed.len() < 16 {
            return None;
        }
        let token_hash = sha256_hex(trimmed);
        let reader = SqliteStore::open_reader(db_path).ok()?;
        let device = reader.lookup_active_device_by_hash(&token_hash).ok()??;

        let should_touch = {
            let mut st = self.inner.lock().expect("pairing mutex poisoned");
            let last = st.last_touched.get(&device.device_id).copied().unwrap_or(0);
            if now_ms - last >= LAST_SEEN_TOUCH_INTERVAL_MS {
                st.last_touched.insert(device.device_id.clone(), now_ms);
                true
            } else {
                false
            }
        };
        if should_touch {
            if let Ok(rw) = SqliteStore::open_rw(db_path) {
                let _ = rw.touch_device_last_seen(&device.device_id, now_ms);
            }
        }
        Some(device)
    }

    pub fn list_devices(&self, db_path: &Path) -> Result<Vec<PairedDeviceInfo>> {
        let reader = SqliteStore::open_reader(db_path)?;
        reader.list_paired_devices()
    }

    pub fn revoke_device(&self, db_path: &Path, device_id: &str, now_ms: i64) -> Result<bool> {
        let rw = SqliteStore::open_rw(db_path)?;
        let revoked = rw.revoke_device(device_id, now_ms)?;
        if revoked {
            let mut st = self.inner.lock().expect("pairing mutex poisoned");
            st.last_touched.remove(device_id);
            let _ = self.revoked_tx.send(device_id.to_string());
        }
        Ok(revoked)
    }
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        let safe = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b',');
        if safe {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn build_pairing_uri(
    hosts: &[String],
    port: u16,
    fp_b64url: &str,
    code: &str,
    host_name: &str,
) -> String {
    build_pairing_uri_with_relay(hosts, port, fp_b64url, code, host_name, None)
}

pub fn build_pairing_uri_with_relay(
    hosts: &[String],
    port: u16,
    fp_b64url: &str,
    code: &str,
    host_name: &str,
    relay: Option<(&str, &str, &str)>,
) -> String {
    let mut uri = if hosts.is_empty() && port == 0 && relay.is_some() {
        format!(
            "herdall://pair?v=1&fp={}&c={}&n={}",
            percent_encode(fp_b64url),
            percent_encode(code),
            percent_encode(host_name),
        )
    } else {
        let joined_hosts = hosts.join(",");
        format!(
            "herdall://pair?v=1&h={}&p={port}&fp={}&c={}&n={}",
            percent_encode(&joined_hosts),
            percent_encode(fp_b64url),
            percent_encode(code),
            percent_encode(host_name),
        )
    };
    if let Some((relay_url, room_id, pairing_ticket)) = relay {
        uri.push_str(&format!(
            "&r={}&rid={}&pt={}",
            percent_encode(relay_url),
            percent_encode(room_id),
            percent_encode(pairing_ticket),
        ));
    }
    uri
}

/// Returns the current terminal width in columns via `TIOCGWINSZ`, or `None` when not a TTY.
pub fn terminal_columns() -> Option<usize> {
    let mut ws = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: `ioctl(STDOUT_FILENO, TIOCGWINSZ, &mut ws)` only writes to `ws`.
    let rc = unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut ws) };
    if rc == 0 && ws.ws_col > 0 {
        Some(ws.ws_col as usize)
    } else {
        None
    }
}

/// Renders a compact half-block Unicode QR code with ISO/IEC 18004 4-module quiet zone.
pub fn render_qr_unicode(uri: &str) -> Result<String> {
    render_qr_unicode_with_options(uri, 4, false)
}

/// Renders a terminal-safe QR code with explicit ANSI black-on-white polarity so dark SSH
/// terminals scan reliably on iOS/Android cameras. Returns `Err` with a helpful hint if the
/// terminal is narrower than the QR width (`max_cols`).
pub fn render_qr_terminal(uri: &str, ansi_bw: bool, max_cols: Option<usize>) -> Result<String> {
    let qr = QrCode::new(uri.as_bytes()).context("failed to encode pairing QR code")?;
    let quiet = 4usize;
    let total = qr.width() + quiet * 2;
    if let Some(cols) = max_cols {
        if cols < total {
            anyhow::bail!(
                "terminal width ({cols} cols) is narrower than pairing QR ({total} cols); widen your terminal or run with `--show-uri`"
            );
        }
    }
    render_qr_unicode_with_options(uri, quiet, ansi_bw)
}

pub fn render_qr_unicode_with_options(uri: &str, quiet: usize, ansi_bw: bool) -> Result<String> {
    let qr = QrCode::new(uri.as_bytes()).context("failed to encode pairing QR code")?;
    let w = qr.width();
    let total = w + quiet * 2;
    let is_dark = |x: usize, y: usize| -> bool {
        if x < quiet || y < quiet || x >= w + quiet || y >= w + quiet {
            return false;
        }
        qr[(x - quiet, y - quiet)] == Color::Dark
    };

    let mut out = String::new();
    let mut y = 0;
    while y < total {
        if ansi_bw {
            out.push_str("\x1b[30;47m");
        }
        for x in 0..total {
            let top = is_dark(x, y);
            let bottom = if y + 1 < total {
                is_dark(x, y + 1)
            } else {
                false
            };
            let ch = match (top, bottom) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            };
            out.push(ch);
        }
        if ansi_bw {
            out.push_str("\x1b[0m");
        }
        out.push('\n');
        y += 2;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn pairing_single_use_lockout_expiry_token_hash_and_qr() {
        let tmp = TempDir::new().unwrap();
        let db = tmp.path().join("herdall.db");
        let _ = SqliteStore::open_writer(&db).unwrap();
        let mgr = PairingManager::new();
        let t0 = 2_000_000_000_000i64;

        // 1. 5 bad attempts burn the code
        let p1 = mgr.start_pairing(t0);
        for _ in 0..MAX_PAIRING_ATTEMPTS {
            assert!(mgr.exchange_code(&db, "wrong", "Phone", "ios", t0 + 100).is_err());
        }
        assert!(mgr.exchange_code(&db, &p1.code, "Phone", "ios", t0 + 200).is_err());

        // 2. Expired code is rejected
        let p2 = mgr.start_pairing(t0);
        assert!(mgr
            .exchange_code(&db, &p2.code, "Phone", "ios", t0 + PAIRING_CODE_TTL_MS + 1)
            .is_err());

        // 3. Valid single-use exchange creates revocable device token
        let p3 = mgr.start_pairing(t0);
        let st_pending = mgr.pairing_status(t0 + 50);
        assert!(st_pending.pending);
        assert_eq!(st_pending.expires_at_ms, Some(p3.expires_at_ms));
        assert!(st_pending.last_paired.is_none());

        let res = mgr
            .exchange_code(&db, &p3.code, "Alex's iPhone", "iOS", t0 + 100)
            .unwrap();
        assert_eq!(res.platform, "ios");
        assert!(res.device_token.len() >= 40);
        let st_paired = mgr.pairing_status(t0 + 105);
        assert!(!st_paired.pending);
        assert_eq!(
            st_paired.last_paired.as_ref().map(|d| d.device_id.as_str()),
            Some(res.device_id.as_str())
        );
        // Reuse fails immediately
        assert!(mgr.exchange_code(&db, &p3.code, "Clone", "ios", t0 + 101).is_err());

        // Token verifies, then fails after revoke
        let verified = mgr.verify_device_token(&db, &res.device_token, t0 + 200).unwrap();
        assert_eq!(verified.device_id, res.device_id);
        assert!(mgr.revoke_device(&db, &res.device_id, t0 + 300).unwrap());
        assert!(mgr.verify_device_token(&db, &res.device_token, t0 + 400).is_none());

        // Pairing URI & QR rendering
        let uri = build_pairing_uri(
            &["192.168.1.42".into(), "100.64.0.5".into()],
            7338,
            "fp_abc123",
            &p3.code,
            "Alex's MacBook",
        );
        assert!(uri.starts_with("herdall://pair?v=1&h=192.168.1.42,100.64.0.5&p=7338&fp=fp_abc123"));
        assert!(uri.contains("Alex%27s%20MacBook"));
        let qr = render_qr_unicode(&uri).unwrap();
        assert!(qr.contains('█') || qr.contains('▀') || qr.contains('▄'));
    }

    #[test]
    fn relay_only_pairing_uri_omits_lan_and_terminal_qr_checks_width() {
        let uri = build_pairing_uri_with_relay(
            &[],
            0,
            "",
            "123456",
            "prod-vps-01",
            Some(("https://relay.herdall.dev", "room_abc123", "ticket_xyz")),
        );
        assert!(uri.starts_with("herdall://pair?v=1&"));
        assert!(!uri.contains("&h="));
        assert!(!uri.contains("&p="));
        assert!(uri.contains("&fp="));
        assert!(uri.contains("&r=https%3A%2F%2Frelay.herdall.dev"));
        assert!(uri.contains("&rid=room_abc123"));
        assert!(uri.contains("&pt=ticket_xyz"));

        let ansi_qr = render_qr_terminal(&uri, true, Some(200)).unwrap();
        assert!(ansi_qr.contains("\x1b[30;47m"));
        assert!(ansi_qr.contains("\x1b[0m"));
        // Narrow terminal must fail cleanly rather than wrap QR lines
        assert!(render_qr_terminal(&uri, true, Some(16)).is_err());
    }
}
