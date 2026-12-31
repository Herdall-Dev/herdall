pub mod acp;
pub mod antigravity;
pub mod claude;
pub mod cline;
pub mod codex;
pub mod devin;
pub mod gemini;
pub mod grok;
pub mod opencode;
pub mod windsurf;

use crate::protocol::{
    make_session_key, AgentKind, AgentQuota, ApprovalPosture, CanonicalEvent, EnvHints, LineTotals,
    PullRequestInfo, RawHookEnvelope, SessionUsage, SubagentStatus, WaitReason,
};
use crate::redact::{
    extract_shape, redact_secrets, sanitize_subagent_text, strip_bidi_and_control, truncate_utf8,
};
use serde_json::{Map, Value};
use std::path::{Component, Path};
use tracing::warn;

/// Session-level facts an agent's statusLine reports alongside usage. Daemon-internal: never on
/// the client wire.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TelemetrySessionMeta {
    /// The agent's own session title, already redacted. The engine decides whether it is
    /// substantive enough to keep.
    pub agent_title: Option<String>,
    /// `None`: no information. `Some(None)`: the agent reported no open PR, so clear it.
    pub pull_request: Option<Option<PullRequestInfo>>,
    pub line_totals: Option<LineTotals>,
    /// The session's approval posture from the statusLine's own mode field. `None` keeps the
    /// previous posture (no field, or a mode Herdall does not know).
    pub approval_posture: Option<ApprovalPosture>,
    /// For a mode field the agent omits in its default mode (Antigravity `cycle_mode`): whether
    /// this frame carried it. With `Absent`, `approval_posture` is the default mode's posture,
    /// which the engine applies only to a session that has carried the field before.
    pub mode_field: OptionalModeField,
}

/// Whether a statusLine frame carried an optional mode field (see
/// `TelemetrySessionMeta::mode_field`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OptionalModeField {
    /// The agent has no such field: `approval_posture` applies as it is.
    #[default]
    NotApplicable,
    Present,
    Absent,
}

impl TelemetrySessionMeta {
    pub fn is_empty(&self) -> bool {
        self.agent_title.is_none()
            && self.pull_request.is_none()
            && self.line_totals.is_none()
            && self.approval_posture.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelemetrySubagentHint {
    pub id: Option<String>,
    pub label: String,
    pub status: SubagentStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TelemetryWaitingSignal {
    /// Agent statusLine reports a live confirmation or review dialog awaiting user input.
    Waiting {
        reason: WaitReason,
        message_preview: Option<String>,
        tool_name: Option<String>,
        target_summary: Option<String>,
    },
    /// Agent statusLine reports active execution (`working` / `tool_use`) with no pending dialog.
    ClearIfTelemetryWait,
    /// Agent statusLine reports `idle` with no pending dialog.
    ClearIfTelemetryWaitToIdle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseOutcome {
    Parsed(CanonicalEvent),
    Telemetry {
        session_key: Option<String>,
        agent: AgentKind,
        model: Option<String>,
        usage: Option<SessionUsage>,
        quota: Option<AgentQuota>,
        timestamp_ms: i64,
        waiting_signal: Option<TelemetryWaitingSignal>,
        subagent_hints: Vec<TelemetrySubagentHint>,
        session_meta: TelemetrySessionMeta,
    },
    Ignored,
    Dropped { reason: String, shape: Vec<String> },
}

pub fn parse_envelope(envelope: &RawHookEnvelope) -> ParseOutcome {
    match envelope.agent {
        AgentKind::Antigravity => antigravity::parse(envelope),
        AgentKind::Claude => claude::parse(envelope),
        AgentKind::Grok => grok::parse(envelope),
        AgentKind::Codex => codex::parse(envelope),
        AgentKind::Gemini => gemini::parse(envelope),
        AgentKind::Opencode => opencode::parse(envelope),
        AgentKind::Windsurf => windsurf::parse(envelope),
        AgentKind::Cline => cline::parse(envelope),
        AgentKind::Devin => devin::parse(envelope),
        AgentKind::Custom => acp::parse_envelope(envelope),
    }
}

/// What a hook says about the answer of its turn, for agents whose turn ends without a text. The engine
/// keeps the last one until then.
#[derive(Debug, PartialEq, Eq)]
pub enum AnswerStep<'a> {
    TurnStarted,
    Text(&'a str),
    TurnEnded,
}

pub fn answer_step(envelope: &RawHookEnvelope) -> Option<(String, AnswerStep<'_>)> {
    match envelope.agent {
        AgentKind::Grok => grok::answer_step(envelope),
        AgentKind::Devin => devin::answer_step(envelope),
        _ => None,
    }
}

pub(crate) fn str_field<'a>(obj: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    for key in keys {
        if let Some(s) = obj.get(*key).and_then(Value::as_str) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

pub(crate) const PARENT_KEY_FIELDS: &[&str] = &[
    "parent_session_id",
    "parentSessionId",
    "rootConversationId",
    "parentConversationId",
    "parentID",
    "parentId",
    "parent_id",
];

const MAX_PARENT_KEY_CHARS: usize = 128;

pub(crate) fn normalize_parent_key_candidate(
    agent: AgentKind,
    self_key: &str,
    raw: &str,
    require_prefixed: bool,
    bare_prefix: Option<&str>,
) -> Option<String> {
    let stripped = strip_bidi_and_control(raw, false);
    let trimmed = stripped.trim();
    if trimmed.is_empty() {
        return None;
    }
    let redacted = redact_secrets(trimmed);
    let clean = redacted.trim();
    if clean.is_empty() {
        return None;
    }

    let normalized = if clean.contains(':') {
        let (prefix, suffix) = clean.split_once(':')?;
        let prefix_agent = prefix.trim().parse::<AgentKind>().ok()?;
        let suffix_trimmed = suffix.trim();
        if suffix_trimmed.is_empty() {
            return None;
        }
        make_session_key(prefix_agent, suffix_trimmed)
    } else if require_prefixed {
        return None;
    } else if let Some(bp) = bare_prefix {
        if clean.starts_with(bp) {
            make_session_key(agent, clean)
        } else {
            make_session_key(agent, &format!("{bp}{clean}"))
        }
    } else {
        make_session_key(agent, clean)
    };

    if normalized == self_key {
        return None;
    }
    let bounded = truncate_utf8(&normalized, MAX_PARENT_KEY_CHARS);
    if bounded == self_key {
        return None;
    }
    Some(bounded)
}

/// Extracts and normalizes an explicit parent session key from OpenCode nested properties,
/// top-level payload parent keys, or `env_hints.parent_session_key`.
///
/// Preserves valid cross-agent `<AgentKind>:<id>` prefixes, rejects malformed colon values,
/// enforces `<= 128` chars, and guards against self-parent links (such as Antigravity top-level
/// sessions where `rootConversationId == conversationId`).
pub fn extract_explicit_parent_key(
    agent: AgentKind,
    raw_session_id: &str,
    obj: &Map<String, Value>,
    env_hints: &EnvHints,
) -> Option<String> {
    let self_key = make_session_key(agent, raw_session_id);
    let props = obj.get("properties").and_then(Value::as_object);
    let info = props.and_then(|p| p.get("info")).and_then(Value::as_object);

    if let Some(i) = info {
        for key in ["parentID", "parentId", "parent_id"] {
            if let Some(raw) = i.get(key).and_then(Value::as_str) {
                if let Some(pk) = normalize_parent_key_candidate(agent, &self_key, raw, false, None)
                {
                    return Some(pk);
                }
            }
        }
    }
    if let Some(p) = props {
        for key in ["parentID", "parentId", "parent_id"] {
            if let Some(raw) = p.get(key).and_then(Value::as_str) {
                if let Some(pk) = normalize_parent_key_candidate(agent, &self_key, raw, false, None)
                {
                    return Some(pk);
                }
            }
        }
    }
    for key in PARENT_KEY_FIELDS {
        if let Some(raw) = obj.get(*key).and_then(Value::as_str) {
            if let Some(pk) = normalize_parent_key_candidate(agent, &self_key, raw, false, None) {
                return Some(pk);
            }
        }
    }
    if let Some(raw) = env_hints.parent_session_key.as_deref() {
        if let Some(pk) = normalize_parent_key_candidate(agent, &self_key, raw, true, None) {
            return Some(pk);
        }
    }
    None
}

pub(crate) fn env_project_root_hint(env_hints: &EnvHints, cwd: Option<&str>) -> Option<String> {
    let raw = env_hints.project_root_hint.as_deref()?;
    let stripped = strip_bidi_and_control(raw, false);
    let trimmed = stripped.trim();
    if trimmed.is_empty() {
        return None;
    }
    let hint_path = Path::new(trimmed);
    if hint_path
        .components()
        .all(|c| matches!(c, Component::RootDir | Component::CurDir))
    {
        return None;
    }
    if let Some(cwd_raw) = cwd.map(str::trim).filter(|s| !s.is_empty()) {
        if !Path::new(cwd_raw).starts_with(hint_path) {
            return None;
        }
    }
    Some(trimmed.to_string())
}

/// Longest `EnvHints.git_repo_root` the daemon accepts (the emitter's own forwarding limit).
const MAX_GIT_REPO_ROOT_HINT_CHARS: usize = 512;

/// Validates the emitter's `git_repo_root` hint before it reaches `SessionSnapshot.repo_root`.
/// The daemon never trusts the envelope's shape: bidi/control characters are stripped, and an
/// empty, root-only, relative or over-long value is dropped (never truncated into a wrong path),
/// so the caller falls back to its own resolution.
pub(crate) fn sanitize_git_repo_root_hint(raw: &str) -> Option<String> {
    let stripped = strip_bidi_and_control(raw, false);
    let trimmed = stripped.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_GIT_REPO_ROOT_HINT_CHARS {
        return None;
    }
    let path = Path::new(trimmed);
    if !path.is_absolute()
        || path
            .components()
            .all(|c| matches!(c, Component::RootDir | Component::CurDir | Component::Prefix(_)))
    {
        return None;
    }
    Some(trimmed.to_string())
}

pub(crate) fn extract_native_subagent_id(obj: &Map<String, Value>) -> Option<String> {
    ["agent_id", "subagent_id", "agentId", "subagentId"]
        .into_iter()
        .find_map(|k| {
            obj.get(k)
                .and_then(Value::as_str)
                .and_then(|raw| sanitize_subagent_text(raw, 128))
        })
}

pub(crate) fn drop_missing_session(envelope: &RawHookEnvelope, event_name: &str) -> ParseOutcome {
    let shape = extract_shape(&envelope.payload);
    warn!(
        agent = %envelope.agent,
        event = event_name,
        ?shape,
        "dropping hook payload with missing or empty session_id"
    );
    ParseOutcome::Dropped {
        reason: "missing session_id".to_string(),
        shape,
    }
}

pub(crate) fn drop_non_object(envelope: &RawHookEnvelope) -> ParseOutcome {
    warn!(
        agent = %envelope.agent,
        event_hint = %envelope.event_hint,
        "dropping non-object hook payload"
    );
    ParseOutcome::Dropped {
        reason: "payload is not a JSON object".to_string(),
        shape: Vec::new(),
    }
}
