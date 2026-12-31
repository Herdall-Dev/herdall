//! Agent sessions that run on another machine: Claude Code on the web, Cloud Agents of Cursor and
//! Grok Build, or a codespace or server of the user's own.
//!
//! Such a machine often disappears minutes after its agent stops, so it cannot be a paired computer. It
//! writes the last state of its sessions to a *cloud board* at the relay instead, sealed end to
//! end, and phones or computers read the board. One link serves every machine:
//! - The user's own devices keep the link key (`CloudLink`). Everything else follows from it.
//! - A machine gets a code (`MachineLink`) that can write to the board and ask which phones want
//!   alerts. It cannot read sessions back: the relay checks the role, because everything on such a
//!   machine can read its environment.
//!
//! Which device shows the sessions is up to the user: a phone that has the link reads the board
//! itself, also while the computer is off, and a computer that has it lists them like its own.

mod cursor;
#[cfg(test)]
mod fake_board;
pub mod publish;
pub mod start;
pub mod view;
pub mod wishes;

use crate::paths::HerdallPaths;
use crate::phone_error::{self, PhoneError};
use crate::protocol::{AgentKind, SessionSnapshot, SessionStatus};
use crate::redact::{
    truncate_utf8, MAX_ERROR_CHARS, MAX_OUTCOME_CHARS, MAX_OUTCOME_DETAIL_CHARS, MAX_PROMPT_CHARS,
    MAX_TARGET_CHARS,
};
use crate::relay::crypto::{
    aes_256_gcm_decrypt, aes_256_gcm_encrypt, decode_b64url_32, encode_aad, hkdf_sha256_32,
    hmac_sha256, random_bytes, sha256,
};
use crate::relay::{validate_relay_url, DEFAULT_RELAY_URL};
use anyhow::{bail, ensure, Context, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use tokio::sync::watch;
use tracing::info;

/// The environment variable that carries a `MachineLink` on a cloud machine.
pub const MACHINE_LINK_ENV: &str = "HERDALL_CLOUD_LINK";
const MACHINE_LINK_PREFIX: &str = "hcl1";
/// The relay's `MAX_SEALED_CHARS`.
const MAX_SEALED_CHARS: usize = 96 * 1024;
/// A machine repeats the state of a working session this often …
pub const HEARTBEAT_MS: i64 = 2 * 60 * 1000;
/// … so one that was silent for longer is paused or gone.
pub const SILENT_MS: i64 = 6 * 60 * 1000;
/// How far the clock of a machine may be ahead of the relay's. Cutting to the exact time instead
/// would move the times of an honest session with every write, and each move is a new alert.
const MAX_CLOCK_LEAD_MS: i64 = 5 * 60 * 1000;

fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

fn token_hash(token: &str) -> String {
    b64(&sha256(token.as_bytes()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Session,
    Device,
}

impl ItemKind {
    fn as_str(self) -> &'static str {
        match self {
            ItemKind::Session => "session",
            ItemKind::Device => "device",
        }
    }
}

/// What the user's own devices keep.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudLink {
    /// 32 random bytes, base64url.
    pub key: String,
    #[serde(default = "default_url")]
    pub relay_url: String,
}

fn default_url() -> String {
    DEFAULT_RELAY_URL.to_string()
}

impl CloudLink {
    pub fn generate(relay_url: &str) -> Result<Self> {
        Ok(Self {
            key: b64(&random_bytes::<32>()?),
            relay_url: relay_url.trim_end_matches('/').to_string(),
        })
    }

    fn derive(&self, info: &str) -> Result<String> {
        let key = decode_b64url_32(&self.key)?;
        Ok(b64(&hkdf_sha256_32(&key, b"", info.as_bytes())?))
    }

    fn view_token(&self) -> Result<String> {
        self.derive("herdall-cloud-view-v1")
    }

    pub fn machine_link(&self) -> Result<MachineLink> {
        Ok(MachineLink {
            secret: self.derive("herdall-cloud-machine-v1")?,
            view_hash: token_hash(&self.view_token()?),
            relay_url: self.relay_url.clone(),
        })
    }

    /// Access as one of the user's devices: reads sessions, registers phones, closes the board.
    pub fn viewer(&self) -> Result<BoardAccess> {
        let machine = self.machine_link()?;
        BoardAccess::new(&machine, self.view_token()?, token_hash(&machine.publish_token()?))
    }

    /// For the phone's camera or clipboard. Whoever has it sees the cloud sessions.
    pub fn phone_uri(&self) -> String {
        let mut uri = format!("herdall://cloud?v=1&k={}", self.key);
        if self.relay_url != DEFAULT_RELAY_URL {
            uri.push_str(&format!("&r={}", b64(self.relay_url.as_bytes())));
        }
        uri
    }

    pub fn from_phone_uri(raw: &str) -> Result<Self> {
        let query = raw
            .trim()
            .strip_prefix("herdall://cloud?")
            .context("this is not a Herdall cloud link")?;
        let value = |name: &str| {
            query
                .split('&')
                .filter_map(|pair| pair.split_once('='))
                .find_map(|(k, v)| (k == name).then_some(v))
        };
        ensure!(value("v") == Some("1"), "this cloud link needs a newer Herdall");
        let key = value("k").context("the cloud link is incomplete")?;
        decode_b64url_32(key).context("the cloud link is damaged")?;
        Ok(Self {
            key: key.to_string(),
            relay_url: decode_relay_url(value("r"))?,
        })
    }
}

/// What a cloud machine gets.
#[derive(Clone, PartialEq, Eq)]
pub struct MachineLink {
    /// Never sent anywhere: the seal follows from it, so whoever has it can open the items.
    secret: String,
    view_hash: String,
    pub relay_url: String,
}

impl MachineLink {
    /// What the relay sees of a machine: it proves the right to write and opens nothing.
    pub fn publish_token(&self) -> Result<String> {
        self.derive("herdall-cloud-publish-v1").map(|key| b64(&key))
    }

    fn derive(&self, info: &str) -> Result<[u8; 32]> {
        hkdf_sha256_32(&decode_b64url_32(&self.secret)?, b"", info.as_bytes())
    }

    pub fn encode(&self) -> String {
        let mut out = format!("{MACHINE_LINK_PREFIX}.{}.{}", self.secret, self.view_hash);
        if self.relay_url != DEFAULT_RELAY_URL {
            out.push('.');
            out.push_str(&b64(self.relay_url.as_bytes()));
        }
        out
    }

    pub fn from_env() -> Result<Self> {
        Self::decode(&std::env::var(MACHINE_LINK_ENV).with_context(|| format!("{MACHINE_LINK_ENV} is not set"))?)
    }

    pub fn decode(raw: &str) -> Result<Self> {
        // Some settings ask for the name and the value apart, and the whole line is what one copies.
        let raw = raw.trim();
        let raw = raw.strip_prefix(MACHINE_LINK_ENV).and_then(|rest| rest.strip_prefix('=')).unwrap_or(raw);
        let mut parts = raw.trim().split('.');
        ensure!(
            parts.next() == Some(MACHINE_LINK_PREFIX),
            "{MACHINE_LINK_ENV} is not a Herdall cloud code"
        );
        let (Some(secret), Some(view_hash)) = (parts.next(), parts.next()) else {
            bail!("{MACHINE_LINK_ENV} is incomplete");
        };
        let relay = parts.next();
        ensure!(parts.next().is_none(), "{MACHINE_LINK_ENV} is damaged");
        for part in [secret, view_hash] {
            decode_b64url_32(part).with_context(|| format!("{MACHINE_LINK_ENV} is damaged"))?;
        }
        Ok(Self {
            secret: secret.to_string(),
            view_hash: view_hash.to_string(),
            relay_url: decode_relay_url(relay)?,
        })
    }

    /// Access as a machine: writes sessions, reads which phones want alerts.
    pub fn publisher(&self) -> Result<BoardAccess> {
        BoardAccess::new(self, self.publish_token()?, self.view_hash.clone())
    }
}

fn decode_relay_url(encoded: Option<&str>) -> Result<String> {
    let Some(encoded) = encoded else {
        return Ok(default_url());
    };
    let url = String::from_utf8(URL_SAFE_NO_PAD.decode(encoded).context("damaged relay address")?)?;
    // Loopback stays possible for a relay that is being developed; it never leaves the machine.
    validate_relay_url(&url, true)
}

/// One role on one board: where it is, how to prove the role, and how to seal and open its items.
#[derive(Clone)]
pub struct BoardAccess {
    pub board_id: String,
    relay_url: String,
    token: String,
    /// The hash of the other role's token.
    peer_hash: String,
    seal_key: [u8; 32],
}

impl BoardAccess {
    fn new(machine: &MachineLink, token: String, peer_hash: String) -> Result<Self> {
        let publish_hash = token_hash(&machine.publish_token()?);
        let id = format!("herdall-cloud-v1|{publish_hash}|{}", machine.view_hash);
        Ok(Self {
            board_id: b64(&sha256(id.as_bytes())),
            relay_url: machine.relay_url.clone(),
            token,
            peer_hash,
            seal_key: machine.derive("herdall-cloud-seal-v1")?,
        })
    }

    /// `path` starts with a slash, or is empty for the board itself.
    pub fn url(&self, path: &str) -> String {
        format!("{}/v1/cloud/{}{path}", self.relay_url, self.board_id)
    }

    pub fn auth_headers(&self) -> [(&'static str, String); 2] {
        [
            ("Authorization", format!("Bearer {}", self.token)),
            ("X-Herdall-Cloud-Peer", self.peer_hash.clone()),
        ]
    }

    /// Where an item lies on the board. The relay learns neither the agent nor the session's id.
    pub fn slot(&self, kind: ItemKind, id: &str) -> String {
        b64(&hmac_sha256(&self.seal_key, format!("{}|{id}", kind.as_str()).as_bytes()))
    }

    /// The place and the number are sealed in, so the relay cannot swap items or pass off an old
    /// state as a new one.
    fn aad(&self, kind: ItemKind, slot: &str, seq: i64) -> Result<Vec<u8>> {
        let seq = seq.to_string();
        encode_aad(&[
            b"herdall-cloud-v1",
            self.board_id.as_bytes(),
            kind.as_str().as_bytes(),
            slot.as_bytes(),
            seq.as_bytes(),
        ])
    }

    pub fn seal(&self, kind: ItemKind, slot: &str, seq: i64, plain: &[u8]) -> Result<String> {
        self.seal_with_nonce(kind, slot, seq, plain, random_bytes::<12>()?)
    }

    fn seal_with_nonce(
        &self,
        kind: ItemKind,
        slot: &str,
        seq: i64,
        plain: &[u8],
        nonce: [u8; 12],
    ) -> Result<String> {
        let aad = self.aad(kind, slot, seq)?;
        let mut out = nonce.to_vec();
        out.extend(aes_256_gcm_encrypt(&self.seal_key, &nonce, plain, &aad)?);
        Ok(b64(&out))
    }

    pub fn open(&self, kind: ItemKind, slot: &str, seq: i64, sealed: &str) -> Result<Vec<u8>> {
        let bytes = URL_SAFE_NO_PAD.decode(sealed).context("sealed item is not base64url")?;
        ensure!(bytes.len() > 12, "sealed item is too short");
        let (nonce, body) = bytes.split_at(12);
        aes_256_gcm_decrypt(&self.seal_key, nonce.try_into()?, body, &self.aad(kind, slot, seq)?)
    }

    /// Ends the link for every device and machine.
    pub async fn close_board(&self, http: &reqwest::Client) -> Result<()> {
        let status = self.send(http, reqwest::Method::DELETE, "", None).await?.status().as_u16();
        ensure!(status == 200 || status == 410, "the relay answered {status}");
        Ok(())
    }

    /// Seals `plain` into a slot of its own among the phones, see `publish::DeviceItem`.
    async fn put_device(&self, http: &reqwest::Client, id: &str, plain: &[u8]) -> Result<Board> {
        let slot = self.slot(ItemKind::Device, id);
        let mut seq = chrono::Utc::now().timestamp_millis();
        for _ in 0..2 {
            let sealed = self.seal(ItemKind::Device, &slot, seq, plain)?;
            let body = serde_json::json!({ "seq": seq, "e": sealed });
            let resp = self.send(http, reqwest::Method::PUT, &format!("/devices/{slot}"), Some(&body)).await?;
            if board_state(&resp)? == Board::Closed {
                return Ok(Board::Closed);
            }
            let answer: PutAnswer = resp.json().await.map_err(|e| e.without_url())?;
            if !answer.stale {
                return Ok(Board::Open);
            }
            // This clock was set back since the last write, so the entry has to count on from there.
            seq = answer.seq.context("the relay keeps an older entry")? + 1;
        }
        bail!("the relay keeps an older entry")
    }

    async fn remove_device(&self, http: &reqwest::Client, id: &str) -> Result<Board> {
        let path = format!("/devices/{}", self.slot(ItemKind::Device, id));
        board_state(&self.send(http, reqwest::Method::DELETE, &path, None).await?)
    }

    async fn remove_session(&self, http: &reqwest::Client, slot: &str) -> Result<()> {
        let path = format!("/sessions/{slot}");
        board_state(&self.send(http, reqwest::Method::DELETE, &path, None).await?).map(|_| ())
    }

    async fn send(
        &self,
        http: &reqwest::Client,
        method: reqwest::Method,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<reqwest::Response> {
        let mut req = http.request(method, self.url(path));
        for (name, value) in self.auth_headers() {
            req = req.header(name, value);
        }
        if let Some(body) = body {
            req = req.json(body);
        }
        Ok(req.send().await.map_err(|e| e.without_url())?)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Board {
    Open,
    /// The link was removed on another device. Trying again cannot help.
    Closed,
}

/// The relay's answer to a write. `stale` means it keeps an entry with a higher `seq`.
#[derive(Deserialize)]
struct PutAnswer {
    #[serde(default)]
    stale: bool,
    #[serde(default)]
    seq: Option<i64>,
}

fn board_state(resp: &reqwest::Response) -> Result<Board> {
    match resp.status().as_u16() {
        200 => Ok(Board::Open),
        410 if is_from_relay(resp) => Ok(Board::Closed),
        status => bail!("the relay answered {status}"),
    }
}

/// A proxy on the way can answer with any status, but not like the relay does.
fn is_from_relay(resp: &reqwest::Response) -> bool {
    resp.headers().contains_key("x-robots-tag")
        && resp.headers().get("content-type").is_some_and(|v| v == "application/json")
}

pub fn http_client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .use_rustls_tls()
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(20))
        .build()?)
}

/// What a session item holds once opened. Unknown fields are ignored, so it can grow.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionItem {
    pub v: u8,
    /// Missing when the machine took the session back, for example a subagent it folded away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionSnapshot>,
    /// The page of the session at its own service.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// Turns what a machine wrote into a session this device can list. Everything that would need the
/// machine itself is taken out: nobody can answer, reply or open files there from here.
pub fn adopt_session(
    item: SessionItem,
    written_at_ms: i64,
    now_ms: i64,
    alerts_elsewhere: bool,
) -> Option<SessionSnapshot> {
    let mut s = item.session?;
    s.cloud = Some(crate::protocol::CloudOrigin {
        url: item.url.filter(|u| is_session_page(s.agent, u)),
        alerts_elsewhere,
        already_told: false,
    });
    s.reply_route = Some(crate::open_reply::route::CLOUD.to_string());
    if let Some(waiting) = s.waiting.as_mut() {
        waiting.gate = None;
    }
    s.active_allow_rules.clear();
    s.last_gate_fallback = None;
    s.pending_steering_count = 0;
    s.brake_pending = false;
    s.watched = false;
    s.kept_open = false;
    // What the user set on another device reached the machine as a wish. Taken over here, it would
    // go back to the machine as the wish of this computer and could never be undone there.
    s.pinned = false;
    s.muted = false;
    // The user is asked to open it, and a machine could write any address.
    if let Some(pull_request) = s.pull_request.as_mut() {
        pull_request.url = None;
    }
    cut_to_size(&mut s, written_at_ms);
    // The machine pauses a few minutes after a turn, and that ends the session there. The next
    // message brings it back, so for the user it is a finished turn.
    if s.status == SessionStatus::Ended {
        s.status = SessionStatus::Idle;
    }
    mark_silent(&mut s, written_at_ms, now_ms);
    Some(s)
}

/// An honest machine keeps these limits itself. One that does not must not fill the lists of the
/// user's devices or stay on top of them.
fn cut_to_size(s: &mut SessionSnapshot, written_at_ms: i64) {
    let latest = written_at_ms.saturating_add(MAX_CLOCK_LEAD_MS);
    s.last_event_at_ms = s.last_event_at_ms.min(latest);
    s.status_changed_at_ms = s.status_changed_at_ms.min(latest);
    s.project_name = truncate_utf8(&s.project_name, MAX_TARGET_CHARS);
    let mut texts = vec![
        (&mut s.agent_title, MAX_TARGET_CHARS),
        (&mut s.initial_goal, MAX_TARGET_CHARS),
        (&mut s.last_prompt_preview, MAX_PROMPT_CHARS),
        (&mut s.last_tool_summary, MAX_PROMPT_CHARS),
        (&mut s.last_outcome_preview, MAX_OUTCOME_CHARS),
        (&mut s.last_outcome_detail, MAX_OUTCOME_DETAIL_CHARS),
        (&mut s.last_error, MAX_ERROR_CHARS),
    ];
    if let Some(waiting) = s.waiting.as_mut() {
        waiting.since_ms = waiting.since_ms.min(latest);
        texts.push((&mut waiting.message_preview, MAX_ERROR_CHARS));
        texts.push((&mut waiting.target_summary, MAX_PROMPT_CHARS));
    }
    for (text, max_chars) in texts {
        if let Some(text) = text {
            *text = truncate_utf8(text, max_chars);
        }
    }
}

/// Where the maker of an agent shows its cloud sessions. `SESSION_PAGES` in the shared mobile code has
/// to hold the same.
fn session_pages(agent: AgentKind) -> Option<&'static str> {
    match agent {
        AgentKind::Claude => Some("https://claude.ai/code/"),
        AgentKind::Grok => Some("https://cursor.com/agents/"),
        AgentKind::Devin => Some("https://app.devin.ai/sessions/"),
        _ => None,
    }
}

/// The machine writes the address and the user is asked to open it in the session's agent, so it can
/// only lead there.
fn is_session_page(agent: AgentKind, url: &str) -> bool {
    let id = session_pages(agent).and_then(|pages| url.strip_prefix(pages));
    url.len() <= 300
        && id.is_some_and(|id| {
            !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        })
}

fn session_page(agent: AgentKind, id: &str) -> Option<String> {
    let url = format!("{}{id}", session_pages(agent)?);
    is_session_page(agent, &url).then_some(url)
}

/// A session cannot be at work on a machine that stopped writing. One that waits for the user still
/// does: a machine pauses while nobody answers. Returns whether anything changed.
pub fn mark_silent(s: &mut SessionSnapshot, written_at_ms: i64, now_ms: i64) -> bool {
    let is_silent = s.status == SessionStatus::Running && now_ms - written_at_ms > SILENT_MS;
    if is_silent {
        s.status = SessionStatus::Stale;
        s.status_changed_at_ms = now_ms;
        s.active_tools.clear();
        s.active_subagents.clear();
    }
    is_silent
}

/// Why a file or a note for a cloud session is refused: nothing of it would arrive.
pub fn not_listening() -> PhoneError {
    let message = "this session runs on a cloud machine and takes nothing from Herdall";
    PhoneError::new(phone_error::NOT_LISTENING, message)
}

/// `~/.herdall/cloud.json`: the link on one of the user's computers.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudConfig {
    #[serde(flatten)]
    pub link: CloudLink,
    /// List the sessions on this computer, and with it on the phones that are paired with it.
    pub show_here: bool,
    /// A phone reads the board itself and gets its alerts from the machines.
    pub phone_has_link: bool,
}

pub fn config_path(paths: &HerdallPaths) -> PathBuf {
    paths.root.join("cloud.json")
}

pub fn load_config(paths: &HerdallPaths) -> Result<Option<CloudConfig>> {
    let path = config_path(paths);
    match fs::read_to_string(&path) {
        Ok(raw) => Ok(Some(serde_json::from_str(&raw).with_context(|| {
            format!("failed to parse the cloud link at {}", path.display())
        })?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("failed to read {}", path.display())),
    }
}

pub fn save_config(paths: &HerdallPaths, cfg: Option<&CloudConfig>) -> Result<()> {
    let path = config_path(paths);
    let Some(cfg) = cfg else {
        return match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        };
    };
    paths.ensure_dirs()?;
    HerdallPaths::atomic_write(&path, &serde_json::to_vec_pretty(cfg)?, Some(0o600))
}

/// What the daemon does about cloud sessions. Changing the configuration takes effect at once.
#[derive(Clone)]
pub struct CloudHandle {
    paths: HerdallPaths,
    cfg_tx: watch::Sender<Option<CloudConfig>>,
    /// The link whose whole board is listed here, see `view.rs`. Until then nobody can say which
    /// of its sessions are muted.
    loaded_tx: watch::Sender<Option<CloudLink>>,
}

impl CloudHandle {
    pub fn new(paths: HerdallPaths, initial: Option<CloudConfig>) -> Self {
        let (cfg_tx, _) = watch::channel(initial);
        let (loaded_tx, _) = watch::channel(None);
        Self { paths, cfg_tx, loaded_tx }
    }

    pub fn config(&self) -> Option<CloudConfig> {
        self.cfg_tx.borrow().clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<Option<CloudConfig>> {
        self.cfg_tx.subscribe()
    }

    pub fn set(&self, cfg: Option<CloudConfig>) -> Result<()> {
        save_config(&self.paths, cfg.as_ref())?;
        self.cfg_tx.send_replace(cfg);
        Ok(())
    }

    /// The link was removed on another device. A newer one that was set here meanwhile stays.
    fn forget_closed(&self, link: &CloudLink) -> Result<()> {
        info!("the cloud link was removed on another device");
        match self.config() {
            Some(cfg) if cfg.link == *link => self.set(None),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link() -> CloudLink {
        CloudLink {
            key: b64(&[7u8; 32]),
            relay_url: DEFAULT_RELAY_URL.to_string(),
        }
    }

    /// The same values are checked by the mobile tests (`CloudBoardTest`) and the relay's.
    #[test]
    fn every_platform_derives_the_same_board() {
        let viewer = link().viewer().unwrap();
        let slot = viewer.slot(ItemKind::Session, "claude:abc");
        let sealed = viewer
            .seal_with_nonce(ItemKind::Session, &slot, 42, b"{\"v\":1}", [9u8; 12])
            .unwrap();
        let vector = [
            link().machine_link().unwrap().encode(),
            viewer.board_id.clone(),
            slot,
            sealed,
        ];
        let expected = [
            "hcl1.O1RgcY9rtFpvK6Z8iMVX4CktXsWG2eUMS2ts1mjYju0.YUWOdIjI3Ci8vxtCHr_jG_kuALZOCEfqeRSLjvcggLs",
            "S_88qZywH9AQitSBUHn3pwCKPiQY1507aRm5e5ZhTpA",
            "TxWVn8Rxdzo3qUrTVXQmnTANkIvRRAFM0gkq2lFjFd8",
            "CQkJCQkJCQkJCQkJK7kvdtYvWqf1Mjbv8lH9jU1URaBTPmw",
        ];
        assert_eq!(vector, expected);
    }

    #[test]
    fn a_machine_reaches_the_same_board_in_its_own_role() {
        let machine = MachineLink::decode(&link().machine_link().unwrap().encode()).unwrap();
        let publisher = machine.publisher().unwrap();
        let viewer = link().viewer().unwrap();
        assert_eq!(publisher.board_id, viewer.board_id);
        assert_ne!(publisher.auth_headers(), viewer.auth_headers());

        let slot = publisher.slot(ItemKind::Session, "claude:abc");
        let sealed = publisher.seal(ItemKind::Session, &slot, 3, b"state").unwrap();
        assert_eq!(viewer.open(ItemKind::Session, &slot, 3, &sealed).unwrap(), b"state");
        assert!(viewer.open(ItemKind::Session, &slot, 4, &sealed).is_err());
        assert!(viewer.open(ItemKind::Device, &slot, 3, &sealed).is_err());
    }

    #[test]
    fn the_machine_code_does_not_give_away_the_key_to_read() {
        let link = link();
        let code = link.machine_link().unwrap().encode();
        assert!(!code.contains(&link.key));
        assert!(!code.contains(&link.view_token().unwrap()));
    }

    /// The relay sees both tokens and both hashes. None of them may lead to the seal.
    #[test]
    fn what_the_relay_sees_does_not_open_the_items() {
        let machine = link().machine_link().unwrap();
        let publisher = machine.publisher().unwrap();
        let viewer = link().viewer().unwrap();
        let seen = [publisher.auth_headers(), viewer.auth_headers()].concat();
        for (_, value) in seen {
            let value = value.trim_start_matches("Bearer ");
            assert!(!machine.encode().contains(value) || value == machine.view_hash);
            let key = decode_b64url_32(value).unwrap();
            assert_ne!(key, publisher.seal_key);
            for info in ["herdall-cloud-seal-v1", "herdall-cloud-machine-v1"] {
                assert_ne!(hkdf_sha256_32(&key, b"", info.as_bytes()).unwrap(), publisher.seal_key);
            }
        }
    }

    #[test]
    fn links_survive_the_way_through_text_with_another_relay() {
        let link = CloudLink::generate("https://relay.example.com/").unwrap();
        assert!(CloudLink::from_phone_uri(&link.phone_uri()).unwrap() == link);
        let machine = link.machine_link().unwrap();
        assert!(MachineLink::decode(&machine.encode()).unwrap() == machine);
        for pasted in ["HERDALL_CLOUD_LINK=", " HERDALL_CLOUD_LINK= "] {
            assert!(MachineLink::decode(&format!("{pasted}{}\n", machine.encode())).unwrap() == machine);
        }
        assert_eq!(machine.relay_url, "https://relay.example.com");
    }

    #[test]
    fn a_session_can_only_lead_to_the_page_of_its_agent() {
        let claude = "https://claude.ai/code/session_01AbC";
        let cursor = "https://cursor.com/agents/bc-01ab-CD";
        assert!(is_session_page(AgentKind::Claude, claude));
        assert!(is_session_page(AgentKind::Grok, cursor));
        assert!(is_session_page(AgentKind::Devin, "https://app.devin.ai/sessions/01abCD"));
        assert!(!is_session_page(AgentKind::Grok, claude));
        assert!(!is_session_page(AgentKind::Claude, cursor));
        assert!(!is_session_page(AgentKind::Codex, claude));
        for bad in [
            "http://claude.ai/code/session_1",
            "https://claude.ai.evil.example/code/x",
            "https://claude.ai/code/../login",
            "https://claude.ai/code/x?next=y",
            "https://evil.example",
            "https://cursor.com/agents/",
            "https://cursor.com/agents/bc-1/../../login",
            "https://cursor.com.evil.example/agents/bc-1",
            "https://app.devin.ai/settings",
        ] {
            for agent in [AgentKind::Claude, AgentKind::Grok, AgentKind::Devin] {
                assert!(!is_session_page(agent, bad), "{bad}");
            }
        }
    }

    #[test]
    fn damaged_links_are_refused() {
        for bad in ["", "hcl1", "hcl1.a.b", "hcl2.x.y"] {
            assert!(MachineLink::decode(bad).is_err(), "{bad}");
        }
        for bad in ["herdall://pair?v=1", "herdall://cloud?v=1", "herdall://cloud?v=2&k=x"] {
            assert!(CloudLink::from_phone_uri(bad).is_err(), "{bad}");
        }
        let http = format!("{}.{}", link().machine_link().unwrap().encode(), b64(b"http://evil.example"));
        assert!(MachineLink::decode(&http).is_err());
    }

    #[test]
    fn what_a_machine_wrote_is_cut_to_what_an_honest_one_writes() {
        let now = 1_800_000_000_000;
        let mut forged = fake_board::session("claude:c1", SessionStatus::WaitingInput, now + 1_000);
        forged.pinned = true;
        forged.muted = true;
        forged.last_event_at_ms = i64::MAX;
        forged.last_prompt_preview = Some("x".repeat(70_000));
        forged.pull_request = serde_json::from_value(serde_json::json!({
            "number": 12, "url": "https://claude-login.example/"
        }))
        .unwrap();
        forged.waiting = serde_json::from_value(serde_json::json!({
            "reason": "question", "message_preview": "y".repeat(70_000), "since_ms": i64::MAX
        }))
        .unwrap();
        let item = SessionItem { v: 1, session: Some(forged), url: None };
        let s = adopt_session(item, now, now, false).unwrap();

        let pull_request = s.pull_request.unwrap();
        assert_eq!((pull_request.number, pull_request.url), (12, None));
        assert!(!s.pinned && !s.muted);
        assert_eq!(s.last_event_at_ms, now + MAX_CLOCK_LEAD_MS);
        // A clock that is a little ahead must not give the same state another time with each write.
        assert_eq!(s.status_changed_at_ms, now + 1_000);
        assert_eq!(s.last_prompt_preview.unwrap().chars().count(), MAX_PROMPT_CHARS);
        let waiting = s.waiting.unwrap();
        assert_eq!(waiting.since_ms, now + MAX_CLOCK_LEAD_MS);
        assert_eq!(waiting.message_preview.unwrap().chars().count(), MAX_ERROR_CHARS);
    }

    #[tokio::test]
    async fn an_entry_goes_through_after_the_clock_was_set_back() {
        let relay = fake_board::FakeBoard::start().await;
        let ahead = chrono::Utc::now().timestamp_millis() + 3_600_000;
        relay.put(ItemKind::Device, "computer|a", ahead, b"{\"muted\":[]}");
        let http = http_client().unwrap();
        let told = relay.viewer().put_device(&http, "computer|a", b"{\"muted\":[\"x\"]}").await;
        assert_eq!(told.unwrap(), Board::Open);
        let entry = relay.get(ItemKind::Device, "computer|a").unwrap();
        assert_eq!(entry, serde_json::json!({ "muted": ["x"] }));
    }
}
