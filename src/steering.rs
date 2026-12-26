use crate::paths::HerdallPaths;
use crate::phone_error;
use crate::protocol::AgentKind;
use crate::redact::{redact_secrets, truncate_utf8};
use anyhow::Result;
use chrono::Utc;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub const MAX_STEERING_TEXT_CHARS: usize = 500;
pub const MAX_NOTES_PER_SESSION: usize = 3;
pub const MAX_TRACKED_STEERING_SESSIONS: usize = 64;
pub const DEFAULT_STEERING_NOTE_TTL_MS: i64 = 15 * 60 * 1000;
pub const DEFAULT_BRAKE_TTL_MS: i64 = 5 * 60 * 1000;

/// Separate Mac-only opt-in trust config (`~/.herdall/steering.json`, `0600`).
/// Defaults ALL flags OFF so Herdall stays strictly passive until the user opts in on their Mac.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SteeringConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub allow_local_mac: bool,
    #[serde(default)]
    pub allow_remote_lan: bool,
    #[serde(default)]
    pub allow_remote_relay: bool,
    #[serde(default)]
    pub approved_device_ids: BTreeSet<String>,
    #[serde(default)]
    pub allow_sigint_fallback: bool,
}

impl SteeringConfig {
    pub fn can_device_steer(&self, device_id: &str, is_relay: bool) -> bool {
        if !self.enabled {
            return false;
        }
        let transport_ok = if is_relay {
            self.allow_remote_relay
        } else {
            self.allow_remote_lan
        };
        transport_ok && self.approved_device_ids.contains(device_id)
    }

    pub fn can_local_mac_steer(&self) -> bool {
        self.enabled && self.allow_local_mac
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SteeringConfigPatch {
    pub enabled: Option<bool>,
    pub allow_local_mac: Option<bool>,
    pub allow_remote_lan: Option<bool>,
    pub allow_remote_relay: Option<bool>,
    pub allow_sigint_fallback: Option<bool>,
    pub add_device_id: Option<String>,
    pub remove_device_id: Option<String>,
}

pub fn load_steering_config(paths: &HerdallPaths) -> SteeringConfig {
    let p = paths.steering_config_path();
    let Ok(bytes) = fs::read(&p) else {
        return SteeringConfig::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

pub fn save_steering_config(paths: &HerdallPaths, cfg: &SteeringConfig) -> Result<()> {
    paths.ensure_dirs()?;
    let bytes = serde_json::to_vec_pretty(cfg)?;
    HerdallPaths::atomic_write(&paths.steering_config_path(), &bytes, Some(0o600))
}

/// Fast local check for `herdall emit` so passive mode pays 0ms UDS overhead when steering is OFF.
pub fn fast_steering_enabled(paths: &HerdallPaths) -> bool {
    let p = paths.steering_config_path();
    let Ok(bytes) = fs::read(&p) else {
        return false;
    };
    serde_json::from_slice::<SteeringConfig>(&bytes)
        .map(|c| c.enabled)
        .unwrap_or(false)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SteeringMode {
    /// Delivered mid-flight on the next eligible tool/invocation hook.
    Whisper,
    /// Delivered once the current turn finishes (Stop / AfterAgent hook).
    TurnEnd,
}

impl SteeringMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            SteeringMode::Whisper => "whisper",
            SteeringMode::TurnEnd => "turn_end",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SteeringNote {
    pub note_id: String,
    pub session_key: String,
    pub mode: SteeringMode,
    pub text: String,
    pub created_at_ms: i64,
    pub expires_at_ms: i64,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct BrakeRequest {
    reason: String,
    created_at_ms: i64,
    expires_at_ms: i64,
    source: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SteeringAction {
    None,
    Brake {
        reason: String,
    },
    DeliverNote {
        note_id: String,
        mode: SteeringMode,
        text: String,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SteeringSessionState {
    pub pending_count: u8,
    pub brake_pending: bool,
    pub last_delivered_at_ms: Option<i64>,
}

/// Control characters (except newline and tab) and BiDi marks, which never belong in a text for an agent.
pub(crate) fn is_disallowed_text_char(c: char) -> bool {
    let cp = c as u32;
    (c.is_control() && c != '\n' && c != '\t')
        || (0x202A..=0x202E).contains(&cp)
        || (0x2066..=0x2069).contains(&cp)
        || cp == 0x200E
        || cp == 0x200F
}

/// Strips ASCII control characters (except `\n`), Unicode BiDi override/isolate marks,
/// collapses excessive whitespace, and caps at `MAX_STEERING_TEXT_CHARS`.
pub fn sanitize_steering_text(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|&c| !is_disallowed_text_char(c))
        .map(|c| if c == '\t' { ' ' } else { c })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(truncate_utf8(trimmed, MAX_STEERING_TEXT_CHARS))
}

fn new_note_id() -> String {
    let mut bytes = [0u8; 8];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    let mut hex = String::with_capacity(20);
    hex.push_str("st_");
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

#[derive(Default)]
struct SteeringInner {
    notes: BTreeMap<String, VecDeque<SteeringNote>>,
    brakes: BTreeMap<String, BrakeRequest>,
    last_delivered: BTreeMap<String, i64>,
    /// Sessions that lost an expired note or brake; `SteeringBroker::expire` tells the engine.
    unreported: BTreeSet<String>,
}

#[derive(Clone)]
pub struct SteeringBroker {
    inner: Arc<Mutex<SteeringInner>>,
    paths: Option<HerdallPaths>,
    config: Arc<Mutex<SteeringConfig>>,
    audit_path: Option<PathBuf>,
}

impl SteeringBroker {
    pub fn new(audit_path: Option<PathBuf>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(SteeringInner::default())),
            paths: None,
            config: Arc::new(Mutex::new(SteeringConfig::default())),
            audit_path,
        }
    }

    pub fn from_paths(paths: HerdallPaths) -> Self {
        let cfg = load_steering_config(&paths);
        let audit_path = Some(paths.steering_audit_log_path());
        Self {
            inner: Arc::new(Mutex::new(SteeringInner::default())),
            paths: Some(paths),
            config: Arc::new(Mutex::new(cfg)),
            audit_path,
        }
    }

    pub fn config(&self) -> SteeringConfig {
        self.config.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn update_config(&self, patch: SteeringConfigPatch) -> Result<(SteeringConfig, Vec<String>)> {
        let (updated, cleared_keys) = {
            let mut guard = self.config.lock().unwrap_or_else(|e| e.into_inner());
            let was_enabled = guard.enabled;
            if let Some(v) = patch.enabled {
                guard.enabled = v;
                if v && !guard.allow_local_mac && !guard.allow_remote_lan && !guard.allow_remote_relay {
                    guard.allow_local_mac = true;
                }
            }
            if let Some(v) = patch.allow_local_mac {
                guard.allow_local_mac = v;
            }
            if let Some(v) = patch.allow_remote_lan {
                guard.allow_remote_lan = v;
            }
            if let Some(v) = patch.allow_remote_relay {
                guard.allow_remote_relay = v;
            }
            if let Some(v) = patch.allow_sigint_fallback {
                guard.allow_sigint_fallback = v;
            }
            if let Some(dev) = patch.add_device_id {
                let trimmed = dev.trim();
                if !trimmed.is_empty() {
                    guard.approved_device_ids.insert(trimmed.to_string());
                }
            }
            if let Some(dev) = patch.remove_device_id {
                guard.approved_device_ids.remove(dev.trim());
            }
            let updated = guard.clone();
            let cleared = if was_enabled && !updated.enabled {
                self.clear_all()
            } else {
                Vec::new()
            };
            (updated, cleared)
        };
        if let Some(ref paths) = self.paths {
            save_steering_config(paths, &updated)?;
        }
        Ok((updated, cleared_keys))
    }

    pub fn remove_approved_device(&self, device_id: &str) {
        let updated = {
            let mut guard = self.config.lock().unwrap_or_else(|e| e.into_inner());
            if !guard.approved_device_ids.remove(device_id.trim()) {
                return;
            }
            guard.clone()
        };
        if let Some(ref paths) = self.paths {
            let _ = save_steering_config(paths, &updated);
        }
    }

    pub fn clear_session(&self, session_key: &str) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.notes.remove(session_key);
        guard.brakes.remove(session_key);
    }

    pub fn authorize_loopback(&self) -> bool {
        self.config().can_local_mac_steer()
    }

    pub fn authorize_remote_lan(&self, device_id: &str) -> bool {
        self.config().can_device_steer(device_id, false)
    }

    pub fn authorize_remote_relay(&self, device_id: &str) -> bool {
        self.config().can_device_steer(device_id, true)
    }

    pub fn enqueue(
        &self,
        session_key: &str,
        mode: SteeringMode,
        raw_text: &str,
        source: &str,
        now_ms: i64,
    ) -> Result<(SteeringNote, SteeringSessionState)> {
        let Some(text) = sanitize_steering_text(raw_text) else {
            return phone_error::fail(
                phone_error::EMPTY_TEXT,
                "steering note is empty after sanitization",
            );
        };
        let note = SteeringNote {
            note_id: new_note_id(),
            session_key: session_key.to_string(),
            mode,
            text,
            created_at_ms: now_ms,
            expires_at_ms: now_ms.saturating_add(DEFAULT_STEERING_NOTE_TTL_MS),
            source: source.to_string(),
        };

        let state = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            prune_expired_locked(&mut guard, now_ms);
            if !guard.notes.contains_key(session_key)
                && guard.notes.len() >= MAX_TRACKED_STEERING_SESSIONS
            {
                if let Some(oldest_key) = guard.notes.keys().next().cloned() {
                    guard.notes.remove(&oldest_key);
                }
            }
            let q = guard.notes.entry(session_key.to_string()).or_default();
            if q.len() >= MAX_NOTES_PER_SESSION {
                return phone_error::fail(
                    phone_error::TOO_MANY_NOTES,
                    format!("session already has maximum {MAX_NOTES_PER_SESSION} queued steering notes"),
                );
            }
            q.push_back(note.clone());
            session_state_locked(&guard, session_key)
        };

        self.write_audit(json!({
            "ts_ms": now_ms,
            "action": "enqueued",
            "session_key": session_key,
            "note_id": note.note_id,
            "mode": note.mode.as_str(),
            "source": source,
            "preview": truncate_utf8(&redact_secrets(&note.text), 120),
        }));

        Ok((note, state))
    }

    pub fn cancel(
        &self,
        session_key: &str,
        note_id: Option<&str>,
        source: &str,
        now_ms: i64,
    ) -> SteeringSessionState {
        let (removed_count, cleared_brake, state) = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            prune_expired_locked(&mut guard, now_ms);
            let mut removed = 0usize;
            if let Some(id) = note_id {
                if let Some(q) = guard.notes.get_mut(session_key) {
                    let before = q.len();
                    q.retain(|n| n.note_id != id);
                    removed = before.saturating_sub(q.len());
                    if q.is_empty() {
                        guard.notes.remove(session_key);
                    }
                }
            } else {
                if let Some(q) = guard.notes.remove(session_key) {
                    removed = q.len();
                }
            }
            let brake_cleared = if note_id.is_none() {
                guard.brakes.remove(session_key).is_some()
            } else {
                false
            };
            (removed, brake_cleared, session_state_locked(&guard, session_key))
        };

        if removed_count > 0 || cleared_brake {
            self.write_audit(json!({
                "ts_ms": now_ms,
                "action": "cancelled",
                "session_key": session_key,
                "note_id": note_id,
                "removed_count": removed_count,
                "cleared_brake": cleared_brake,
                "source": source,
            }));
        }
        state
    }

    pub fn request_brake(
        &self,
        session_key: &str,
        raw_reason: Option<&str>,
        source: &str,
        now_ms: i64,
    ) -> SteeringSessionState {
        let reason = raw_reason
            .and_then(sanitize_steering_text)
            .unwrap_or_else(|| {
                "User paused this turn via Herdall. Stop making edits or running commands, summarize your current progress clearly, and wait for further instructions.".to_string()
            });

        let state = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            prune_expired_locked(&mut guard, now_ms);
            guard.brakes.insert(
                session_key.to_string(),
                BrakeRequest {
                    reason: reason.clone(),
                    created_at_ms: now_ms,
                    expires_at_ms: now_ms.saturating_add(DEFAULT_BRAKE_TTL_MS),
                    source: source.to_string(),
                },
            );
            session_state_locked(&guard, session_key)
        };

        self.write_audit(json!({
            "ts_ms": now_ms,
            "action": "brake_requested",
            "session_key": session_key,
            "source": source,
            "preview": truncate_utf8(&redact_secrets(&reason), 120),
        }));
        state
    }

    /// Atomically pops either a pending brake or an eligible steering note for an incoming hook.
    pub fn poll_for_hook(
        &self,
        agent: AgentKind,
        event_hint: &str,
        session_key: &str,
        continuation_active: bool,
        now_ms: i64,
    ) -> (SteeringAction, Option<SteeringSessionState>) {
        let can_brake = hook_supports_brake(agent, event_hint);
        let can_whisper = hook_supports_whisper(agent, event_hint);
        let can_turn_end = !continuation_active && hook_supports_turn_end(agent, event_hint);

        if !can_brake && !can_whisper && !can_turn_end {
            return (SteeringAction::None, None);
        }

        let (action, state_opt) = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            prune_expired_locked(&mut guard, now_ms);

            // 1. Safe Brake takes strict priority over notes.
            if can_brake {
                if let Some(brake) = guard.brakes.remove(session_key) {
                    guard.last_delivered.insert(session_key.to_string(), now_ms);
                    let st = session_state_locked(&guard, session_key);
                    (
                        SteeringAction::Brake {
                            reason: brake.reason,
                        },
                        Some(st),
                    )
                } else {
                    pop_matching_note_locked(&mut guard, session_key, can_whisper, can_turn_end, now_ms)
                }
            } else {
                pop_matching_note_locked(&mut guard, session_key, can_whisper, can_turn_end, now_ms)
            }
        };

        match &action {
            SteeringAction::None => {}
            SteeringAction::Brake { reason } => {
                self.write_audit(json!({
                    "ts_ms": now_ms,
                    "action": "brake_delivered",
                    "session_key": session_key,
                    "agent": agent.as_str(),
                    "event": event_hint,
                    "preview": truncate_utf8(&redact_secrets(reason), 120),
                }));
            }
            SteeringAction::DeliverNote {
                note_id,
                mode,
                text,
            } => {
                self.write_audit(json!({
                    "ts_ms": now_ms,
                    "action": "note_delivered",
                    "session_key": session_key,
                    "agent": agent.as_str(),
                    "event": event_hint,
                    "note_id": note_id,
                    "mode": mode.as_str(),
                    "preview": truncate_utf8(&redact_secrets(text), 120),
                }));
            }
        }

        (action, state_opt)
    }

    /// Pop the next queued note regardless of hook event — used by Phase 6 `herdall mcp` / `herdall channel`.
    pub fn pop_next_note_for_session(
        &self,
        session_key: &str,
        now_ms: i64,
    ) -> Option<(SteeringNote, SteeringSessionState)> {
        let popped = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            prune_expired_locked(&mut guard, now_ms);
            let q = guard.notes.get_mut(session_key)?;
            let note = q.pop_front()?;
            if q.is_empty() {
                guard.notes.remove(session_key);
            }
            guard.last_delivered.insert(session_key.to_string(), now_ms);
            let st = session_state_locked(&guard, session_key);
            Some((note, st))
        };

        if let Some((ref note, _)) = popped {
            self.write_audit(json!({
                "ts_ms": now_ms,
                "action": "note_delivered_channel",
                "session_key": session_key,
                "note_id": note.note_id,
                "mode": note.mode.as_str(),
                "preview": truncate_utf8(&redact_secrets(&note.text), 120),
            }));
        }
        popped
    }

    pub fn list_notes_for_session(&self, session_key: &str, now_ms: i64) -> Vec<SteeringNote> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        prune_expired_locked(&mut guard, now_ms);
        guard
            .notes
            .get(session_key)
            .map(|q| q.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn peek_state(&self, session_key: &str, now_ms: i64) -> SteeringSessionState {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        prune_expired_locked(&mut guard, now_ms);
        session_state_locked(&guard, session_key)
    }

    pub fn clear_all(&self) -> Vec<String> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut keys: BTreeSet<String> = BTreeSet::new();
        keys.extend(guard.notes.keys().cloned());
        keys.extend(guard.brakes.keys().cloned());
        guard.notes.clear();
        guard.brakes.clear();
        keys.into_iter().collect()
    }

    fn write_audit(&self, entry: Value) {
        let Some(ref path) = self.audit_path else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let Ok(mut line) = serde_json::to_string(&entry) else {
            return;
        };
        line.push('\n');
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(path)
        {
            let _ = f.set_permissions(fs::Permissions::from_mode(0o600));
            let _ = f.write_all(line.as_bytes());
        }
    }
}

fn pop_matching_note_locked(
    guard: &mut SteeringInner,
    session_key: &str,
    can_whisper: bool,
    can_turn_end: bool,
    now_ms: i64,
) -> (SteeringAction, Option<SteeringSessionState>) {
    let Some(q) = guard.notes.get_mut(session_key) else {
        return (SteeringAction::None, None);
    };
    let idx = q.iter().position(|n| match n.mode {
        SteeringMode::Whisper => can_whisper,
        SteeringMode::TurnEnd => can_turn_end,
    });
    let Some(i) = idx else {
        return (SteeringAction::None, None);
    };
    let Some(note) = q.remove(i) else {
        return (SteeringAction::None, None);
    };
    if q.is_empty() {
        guard.notes.remove(session_key);
    }
    guard.last_delivered.insert(session_key.to_string(), now_ms);
    let st = session_state_locked(guard, session_key);
    (
        SteeringAction::DeliverNote {
            note_id: note.note_id,
            mode: note.mode,
            text: note.text,
        },
        Some(st),
    )
}

impl SteeringBroker {
    /// Drops what nobody picked up in time and tells whose count changed, so that no session shows
    /// a waiting note that is gone.
    pub fn expire(&self, now_ms: i64) -> Vec<(String, SteeringSessionState)> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        prune_expired_locked(&mut guard, now_ms);
        std::mem::take(&mut guard.unreported)
            .into_iter()
            .map(|key| {
                let state = session_state_locked(&guard, &key);
                (key, state)
            })
            .collect()
    }
}

fn prune_expired_locked(guard: &mut SteeringInner, now_ms: i64) {
    let unreported = &mut guard.unreported;
    guard.notes.retain(|key, q| {
        let before = q.len();
        q.retain(|n| n.expires_at_ms > now_ms);
        if q.len() < before {
            unreported.insert(key.clone());
        }
        !q.is_empty()
    });
    guard.brakes.retain(|key, b| {
        let is_fresh = b.expires_at_ms > now_ms;
        if !is_fresh {
            unreported.insert(key.clone());
        }
        is_fresh
    });
}

fn session_state_locked(guard: &SteeringInner, session_key: &str) -> SteeringSessionState {
    let pending_count = guard
        .notes
        .get(session_key)
        .map(|q| q.len().min(u8::MAX as usize) as u8)
        .unwrap_or(0);
    let brake_pending = guard.brakes.contains_key(session_key);
    let last_delivered_at_ms = guard.last_delivered.get(session_key).copied();
    SteeringSessionState {
        pending_count,
        brake_pending,
        last_delivered_at_ms,
    }
}

pub fn hook_supports_brake(agent: AgentKind, event_hint: &str) -> bool {
    match agent {
        AgentKind::Antigravity => {
            event_hint.eq_ignore_ascii_case("PreInvocation")
                || event_hint.eq_ignore_ascii_case("PostInvocation")
        }
        AgentKind::Claude | AgentKind::Codex | AgentKind::Cline => {
            event_hint.eq_ignore_ascii_case("PreToolUse")
        }
        AgentKind::Gemini => event_hint.eq_ignore_ascii_case("BeforeTool"),
        AgentKind::Opencode => event_hint.eq_ignore_ascii_case("SteeringPoll"),
        _ => false,
    }
}

pub fn hook_supports_whisper(agent: AgentKind, event_hint: &str) -> bool {
    match agent {
        AgentKind::Antigravity => event_hint.eq_ignore_ascii_case("PreInvocation"),
        AgentKind::Claude => event_hint.eq_ignore_ascii_case("PostToolUse"),
        AgentKind::Gemini => event_hint.eq_ignore_ascii_case("AfterTool"),
        AgentKind::Cline => event_hint.eq_ignore_ascii_case("PreToolUse"),
        AgentKind::Opencode => event_hint.eq_ignore_ascii_case("SteeringPoll"),
        _ => false,
    }
}

pub fn hook_supports_turn_end(agent: AgentKind, event_hint: &str) -> bool {
    match agent {
        AgentKind::Claude | AgentKind::Codex | AgentKind::Antigravity => {
            event_hint.eq_ignore_ascii_case("Stop")
        }
        AgentKind::Gemini => event_hint.eq_ignore_ascii_case("AfterAgent"),
        AgentKind::Opencode => event_hint.eq_ignore_ascii_case("SteeringPoll"),
        _ => false,
    }
}

pub fn is_steering_poll_hook(agent: AgentKind, event_hint: &str) -> bool {
    hook_supports_brake(agent, event_hint)
        || hook_supports_whisper(agent, event_hint)
        || hook_supports_turn_end(agent, event_hint)
}

/// Inspects raw hook stdin payload for agent continuation guards so Stop hooks can never loop.
pub fn payload_has_continuation_guard(payload: &Value) -> bool {
    payload
        .get("stop_hook_active")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || payload
            .get("continuationActive")
            .and_then(Value::as_bool)
            .unwrap_or(false)
}

pub fn fence_steering_note(mode: SteeringMode, text: &str) -> String {
    let safe = text.replace("</user_steering_note>", "[/user_steering_note]");
    format!(
        "<user_steering_note mode=\"{}\">\n{}\n</user_steering_note>",
        mode.as_str(),
        safe
    )
}

/// Formats a protocol-native JSON stdout response for a delivered steering note or safe brake.
/// Returns `None` if no steering action applies (caller emits normal passive stdout).
pub fn format_steering_hook_stdout(
    agent: AgentKind,
    event_hint: &str,
    action: &SteeringAction,
) -> Option<String> {
    let val = match (agent, action) {
        (_, SteeringAction::None) => return None,

        // --- Antigravity ---
        (AgentKind::Antigravity, SteeringAction::Brake { reason }) => {
            json!({
                "terminationBehavior": "terminate",
                "errorMessage": reason,
            })
        }
        (AgentKind::Antigravity, SteeringAction::DeliverNote { mode, text, .. }) => {
            let fenced = fence_steering_note(*mode, text);
            if event_hint.eq_ignore_ascii_case("Stop") {
                json!({
                    "decision": "continue",
                    "reason": fenced,
                })
            } else {
                json!({
                    "injectSteps": [{ "userMessage": fenced }],
                })
            }
        }

        // --- Claude Code ---
        (AgentKind::Claude, SteeringAction::Brake { reason }) => {
            json!({
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": "deny",
                    "permissionDecisionReason": reason,
                }
            })
        }
        (AgentKind::Claude, SteeringAction::DeliverNote { mode, text, .. }) => {
            let fenced = fence_steering_note(*mode, text);
            if event_hint.eq_ignore_ascii_case("Stop") {
                json!({
                    "decision": "block",
                    "reason": fenced,
                })
            } else {
                json!({
                    "hookSpecificOutput": {
                        "hookEventName": "PostToolUse",
                        "additionalContext": fenced,
                    }
                })
            }
        }

        // --- Codex ---
        (AgentKind::Codex, SteeringAction::Brake { reason }) => {
            json!({
                "decision": "block",
                "reason": reason,
            })
        }
        (AgentKind::Codex, SteeringAction::DeliverNote { mode, text, .. }) => {
            json!({
                "decision": "block",
                "reason": fence_steering_note(*mode, text),
            })
        }

        // --- Gemini CLI ---
        (AgentKind::Gemini, SteeringAction::Brake { reason }) => {
            json!({
                "decision": "deny",
                "reason": reason,
            })
        }
        (AgentKind::Gemini, SteeringAction::DeliverNote { mode, text, .. }) => {
            let fenced = fence_steering_note(*mode, text);
            if event_hint.eq_ignore_ascii_case("AfterAgent") {
                json!({
                    "decision": "deny",
                    "reason": fenced,
                })
            } else {
                json!({
                    "hookSpecificOutput": {
                        "hookEventName": "AfterTool",
                        "additionalContext": fenced,
                    }
                })
            }
        }

        // --- Cline ---
        (AgentKind::Cline, SteeringAction::Brake { reason }) => {
            json!({
                "cancel": true,
                "errorMessage": reason,
            })
        }
        (AgentKind::Cline, SteeringAction::DeliverNote { mode, text, .. }) => {
            json!({
                "cancel": false,
                "contextModification": fence_steering_note(*mode, text),
            })
        }

        // --- OpenCode Plugin Bridge ---
        (AgentKind::Opencode, SteeringAction::Brake { reason }) => {
            json!({
                "herdall_opencode_action": "abort",
                "reason": reason,
            })
        }
        (AgentKind::Opencode, SteeringAction::DeliverNote { mode, text, .. }) => {
            json!({
                "herdall_opencode_action": "prompt_async",
                "mode": mode.as_str(),
                "text": fence_steering_note(*mode, text),
            })
        }

        _ => return None,
    };

    let mut s = serde_json::to_string(&val).ok()?;
    s.push('\n');
    Some(s)
}

pub fn now_epoch_ms() -> i64 {
    Utc::now().timestamp_millis()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn steering_config_defaults_off_and_roundtrips_0600() {
        let tmp = TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().to_path_buf());
        let def = load_steering_config(&paths);
        assert!(!def.enabled);
        assert!(!def.allow_local_mac);
        assert!(!def.allow_remote_lan);
        assert!(!def.allow_remote_relay);
        assert!(!fast_steering_enabled(&paths));

        let mut cfg = SteeringConfig {
            enabled: true,
            allow_local_mac: true,
            allow_remote_relay: true,
            ..Default::default()
        };
        cfg.approved_device_ids.insert("dev-1".into());
        save_steering_config(&paths, &cfg).unwrap();

        assert!(fast_steering_enabled(&paths));
        let loaded = load_steering_config(&paths);
        assert_eq!(loaded, cfg);
        assert!(loaded.can_local_mac_steer());
        assert!(loaded.can_device_steer("dev-1", true));
        assert!(!loaded.can_device_steer("dev-1", false));
        assert!(!loaded.can_device_steer("dev-2", true));

        let mode = fs::metadata(paths.steering_config_path())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn steering_broker_enforces_sanitization_cap_continuation_guard_and_brake_priority() {
        let tmp = TempDir::new().unwrap();
        let audit_path = tmp.path().join("steering-audit.jsonl");
        let broker = SteeringBroker::new(Some(audit_path.clone()));
        let now = 1_800_000_000_000i64;

        // BiDi override & control chars stripped
        let (note1, st1) = broker
            .enqueue(
                "claude:s1",
                SteeringMode::Whisper,
                "Use \u{202E}existing\x07 helper with sk-ant-api03-secret1234567890",
                "mac_local",
                now,
            )
            .unwrap();
        assert!(!note1.text.contains('\u{202E}'));
        assert!(!note1.text.contains('\x07'));
        assert_eq!(st1.pending_count, 1);

        let (_n2, _) = broker
            .enqueue("claude:s1", SteeringMode::TurnEnd, "Run cargo clippy next", "mac_local", now + 1)
            .unwrap();
        let (_n3, _) = broker
            .enqueue("claude:s1", SteeringMode::Whisper, "Keep diff minimal", "mac_local", now + 2)
            .unwrap();
        // 4th note rejected
        assert!(broker
            .enqueue("claude:s1", SteeringMode::Whisper, "overflow", "mac_local", now + 3)
            .is_err());

        // Safe brake takes priority on PreToolUse
        let st_brake = broker.request_brake("claude:s1", Some("Pause right now"), "dev-1", now + 5);
        assert!(st_brake.brake_pending);
        let (act_brake, st_after_brake) =
            broker.poll_for_hook(AgentKind::Claude, "PreToolUse", "claude:s1", false, now + 10);
        assert!(matches!(act_brake, SteeringAction::Brake { .. }));
        assert!(!st_after_brake.unwrap().brake_pending);
        let brake_stdout =
            format_steering_hook_stdout(AgentKind::Claude, "PreToolUse", &act_brake).unwrap();
        assert!(brake_stdout.contains("\"permissionDecision\":\"deny\""));

        // PostToolUse pops first whisper atomically
        let (act_w, st_after_w) =
            broker.poll_for_hook(AgentKind::Claude, "PostToolUse", "claude:s1", false, now + 20);
        assert!(matches!(
            act_w,
            SteeringAction::DeliverNote {
                mode: SteeringMode::Whisper,
                ..
            }
        ));
        assert_eq!(st_after_w.unwrap().pending_count, 2);
        let whisper_stdout =
            format_steering_hook_stdout(AgentKind::Claude, "PostToolUse", &act_w).unwrap();
        assert!(whisper_stdout.contains("\"additionalContext\""));
        assert!(whisper_stdout.contains("<user_steering_note mode=\\\"whisper\\\">"));

        // Stop hook with continuation_active == true MUST NOT pop TurnEnd (anti-infinite-loop)
        let (act_loop, _) =
            broker.poll_for_hook(AgentKind::Claude, "Stop", "claude:s1", true, now + 30);
        assert_eq!(act_loop, SteeringAction::None);

        // Stop hook with continuation_active == false pops TurnEnd once
        let (act_stop, st_after_stop) =
            broker.poll_for_hook(AgentKind::Claude, "Stop", "claude:s1", false, now + 40);
        assert!(matches!(
            act_stop,
            SteeringAction::DeliverNote {
                mode: SteeringMode::TurnEnd,
                ..
            }
        ));
        assert_eq!(st_after_stop.unwrap().pending_count, 1);
        let stop_stdout =
            format_steering_hook_stdout(AgentKind::Claude, "Stop", &act_stop).unwrap();
        assert!(stop_stdout.contains("\"decision\":\"block\""));

        // Audit file exists with 0600 and redacted secret
        let audit_text = fs::read_to_string(&audit_path).unwrap();
        assert!(!audit_text.contains("sk-ant-api03-secret1234567890"));
        assert!(audit_text.contains("brake_delivered"));
        assert!(audit_text.contains("note_delivered"));
    }

    #[test]
    fn multi_agent_steering_stdout_contracts() {
        let whisper = SteeringAction::DeliverNote {
            note_id: "st_1".into(),
            mode: SteeringMode::Whisper,
            text: "Use helper".into(),
        };
        let turn_end = SteeringAction::DeliverNote {
            note_id: "st_2".into(),
            mode: SteeringMode::TurnEnd,
            text: "Run clippy".into(),
        };
        let brake = SteeringAction::Brake {
            reason: "Paused".into(),
        };

        let ag_w = format_steering_hook_stdout(AgentKind::Antigravity, "PreInvocation", &whisper).unwrap();
        assert!(ag_w.contains("\"injectSteps\""));
        let ag_b = format_steering_hook_stdout(AgentKind::Antigravity, "PreInvocation", &brake).unwrap();
        assert!(ag_b.contains("\"terminationBehavior\":\"terminate\""));
        let ag_s = format_steering_hook_stdout(AgentKind::Antigravity, "Stop", &turn_end).unwrap();
        assert!(ag_s.contains("\"decision\":\"continue\""));

        let gem_w = format_steering_hook_stdout(AgentKind::Gemini, "AfterTool", &whisper).unwrap();
        assert!(gem_w.contains("\"additionalContext\""));
        let gem_s = format_steering_hook_stdout(AgentKind::Gemini, "AfterAgent", &turn_end).unwrap();
        assert!(gem_s.contains("\"decision\":\"deny\""));

        let cline_w = format_steering_hook_stdout(AgentKind::Cline, "PreToolUse", &whisper).unwrap();
        assert!(cline_w.contains("\"contextModification\""));
        let cline_b = format_steering_hook_stdout(AgentKind::Cline, "PreToolUse", &brake).unwrap();
        assert!(cline_b.contains("\"cancel\":true"));

        let oc_w = format_steering_hook_stdout(AgentKind::Opencode, "SteeringPoll", &whisper).unwrap();
        assert!(oc_w.contains("\"prompt_async\""));
        let oc_b = format_steering_hook_stdout(AgentKind::Opencode, "SteeringPoll", &brake).unwrap();
        assert!(oc_b.contains("\"abort\""));
    }
}
