use crate::adapters::claude::approval_posture_for_permission_mode;
use crate::adapters::{
    drop_missing_session, drop_non_object, env_project_root_hint, extract_explicit_parent_key,
    extract_native_subagent_id, str_field, ParseOutcome,
};
use crate::protocol::{
    make_session_key, AgentKind, AgentSurface, ApprovalPosture, CanonicalEvent, EnvHints,
    EventKind, EventSource, RawHookEnvelope, TurnEndHint, WaitReason,
};
use crate::redact::{
    extract_plan_steps_update, extract_tool_human_summary, summarize_approval_target,
    summarize_error, summarize_outcome, summarize_prompt, summarize_tool_target,
};
use serde_json::Value;

fn detect_surface(obj: &serde_json::Map<String, Value>, hints: &EnvHints) -> AgentSurface {
    if let Some(ep) = hints.entrypoint.as_deref() {
        let lower = ep.to_ascii_lowercase();
        if lower.contains("desktop") || lower.contains("app") {
            return AgentSurface::Desktop;
        }
        if lower.contains("ide") || lower.contains("vscode") {
            return AgentSurface::Ide;
        }
    }
    if let Some(tp) = hints.term_program.as_deref() {
        let lower = tp.to_ascii_lowercase();
        if lower.contains("vscode") || lower.contains("cursor") || lower.contains("windsurf") {
            return AgentSurface::Ide;
        }
        return AgentSurface::Cli;
    }
    if obj
        .get("transcript_path")
        .and_then(Value::as_str)
        .is_some_and(|p| p.contains(".codex"))
    {
        return AgentSurface::Cli;
    }
    AgentSurface::Cli
}

fn duration_ms_field(obj: &serde_json::Map<String, Value>) -> Option<u64> {
    for key in ["duration_ms", "durationMs"] {
        if let Some(v) = obj.get(key) {
            if let Some(n) = v.as_u64() {
                return Some(n);
            }
            if let Some(f) = v.as_f64().filter(|f| f.is_finite() && *f >= 0.0) {
                return Some(f.round() as u64);
            }
        }
    }
    None
}

/// The session's approval posture from a Codex hook payload's `permission_mode`. Codex derives it
/// from the approval policy (`core/src/hook_runtime.rs` `hook_permission_mode`): `never` sends
/// `bypassPermissions` ("Approvals off"), every other policy `default` ("Approvals on"). It rides
/// SessionStart, UserPromptSubmit, PreToolUse, PermissionRequest, PostToolUse, Stop, Interrupt
/// and the Subagent events, never SessionEnd, compaction or the model-request events. A subagent
/// hook (`agent_id`, on the root's `session_id`) does not report the session's posture.
pub fn session_approval_posture(payload: &Value) -> Option<ApprovalPosture> {
    let obj = payload.as_object()?;
    if extract_native_subagent_id(obj).is_some() {
        return None;
    }
    str_field(obj, &["permission_mode"]).and_then(approval_posture_for_permission_mode)
}

/// The longest Codex `turn_id` the daemon tracks (Codex sends a UUID).
const MAX_TURN_ID_LEN: usize = 128;

/// A failed Codex `PostModelRequest` of a root thread, kept by the daemon until it has read the
/// rollout once (`crate::codex_turn_errors`). Codex sends `status: "failed"` with an `error`
/// string on every failed attempt, retries a retryable error up to 6 times in the same turn and
/// marks no attempt as the last, so this alone never ends the turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedModelRequest {
    pub session_id: String,
    pub turn_id: String,
    pub transcript_path: Option<String>,
    pub cwd: Option<String>,
    pub model: Option<String>,
}

/// What a Codex hook means for a pending rollout check after a failed model request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelRequestCheck {
    /// A failed `PostModelRequest` of a root thread: check the rollout for this turn.
    Arm(FailedModelRequest),
    /// The session moved on (a completed or cancelled `PostModelRequest`, `UserPromptSubmit`,
    /// `Stop`, `Interrupt`; also `PreModelRequest`, which Herdall does not install, so in practice
    /// a retry does not clear it) or ended (`SessionEnd`, `session_end: true`): the pending check
    /// is void.
    Clear { session_id: String, session_end: bool },
    None,
}

fn model_request_event_name<'a>(envelope: &'a RawHookEnvelope, obj: &'a serde_json::Map<String, Value>) -> &'a str {
    str_field(obj, &["hook_event_name", "hookEventName"]).unwrap_or(envelope.event_hint.as_str())
}

/// A root-thread hook only: a subagent's model requests (`agent_id`, or a `thread_id` that is not
/// the session's) and its turns never decide the root session's turn.
fn root_thread_session_id(obj: &serde_json::Map<String, Value>) -> Option<&str> {
    if extract_native_subagent_id(obj).is_some() {
        return None;
    }
    let session_id = str_field(obj, &["session_id", "sessionId"])?;
    match str_field(obj, &["thread_id"]) {
        Some(thread) if thread != session_id => None,
        _ => Some(session_id),
    }
}

fn valid_turn_id(obj: &serde_json::Map<String, Value>) -> Option<&str> {
    str_field(obj, &["turn_id"])
        .filter(|t| t.len() <= MAX_TURN_ID_LEN && !t.chars().any(char::is_control))
}

/// Classifies a Codex hook for the daemon's rollout check (K3). A daemon-made ending (it carries a
/// `turn_end_hint`) is never a signal.
pub fn model_request_check(envelope: &RawHookEnvelope) -> ModelRequestCheck {
    if envelope.agent != AgentKind::Codex || envelope.turn_end_hint.is_some() {
        return ModelRequestCheck::None;
    }
    let Some(obj) = envelope.payload.as_object() else {
        return ModelRequestCheck::None;
    };
    let Some(session_id) = root_thread_session_id(obj) else {
        return ModelRequestCheck::None;
    };
    let clear = |session_end| ModelRequestCheck::Clear {
        session_id: session_id.to_string(),
        session_end,
    };
    match model_request_event_name(envelope, obj) {
        "PostModelRequest" if str_field(obj, &["status"]) == Some("failed") => match valid_turn_id(obj) {
            Some(turn_id) => ModelRequestCheck::Arm(FailedModelRequest {
                session_id: session_id.to_string(),
                turn_id: turn_id.to_string(),
                transcript_path: str_field(obj, &["transcript_path"]).map(str::to_string),
                cwd: str_field(obj, &["cwd"]).map(str::to_string),
                model: str_field(obj, &["model"]).map(str::to_string),
            }),
            None => clear(false),
        },
        "PostModelRequest" | "PreModelRequest" | "UserPromptSubmit" | "Stop" | "Interrupt" => clear(false),
        "SessionEnd" => clear(true),
        _ => ModelRequestCheck::None,
    }
}

/// The session and turn of a daemon-made `PostModelRequest` ending, for the engine's check that
/// the turn is still the pending failed one.
pub fn model_request_turn(envelope: &RawHookEnvelope) -> Option<(&str, &str)> {
    let obj = envelope.payload.as_object()?;
    if model_request_event_name(envelope, obj) != "PostModelRequest" {
        return None;
    }
    Some((root_thread_session_id(obj)?, valid_turn_id(obj)?))
}

/// The `PostModelRequest` the daemon ingests once the rollout shows the turn ended on an API
/// error. It carries only identifiers and the already-redacted `hint`; the adapter turns it into
/// a `stop_failure`, and the engine applies it only while that turn is still the pending one.
pub fn model_request_turn_end_envelope(
    request: &FailedModelRequest,
    hint: TurnEndHint,
    received_at_ms: i64,
) -> RawHookEnvelope {
    let mut payload = serde_json::Map::new();
    payload.insert("session_id".into(), Value::String(request.session_id.clone()));
    payload.insert("turn_id".into(), Value::String(request.turn_id.clone()));
    payload.insert("hook_event_name".into(), Value::String("PostModelRequest".into()));
    payload.insert("status".into(), Value::String("failed".into()));
    if let Some(cwd) = &request.cwd {
        payload.insert("cwd".into(), Value::String(cwd.clone()));
    }
    if let Some(model) = &request.model {
        payload.insert("model".into(), Value::String(model.clone()));
    }
    RawHookEnvelope {
        agent: AgentKind::Codex,
        event_hint: "PostModelRequest".into(),
        received_at_ms,
        parent_pid: None,
        env_hints: EnvHints::default(),
        payload: Value::Object(payload),
        usage_hint: None,
        outcome_detail: None,
        turn_end_hint: Some(hint),
        gate_lease: false,
    }
}

pub fn parse(envelope: &RawHookEnvelope) -> ParseOutcome {
    let Some(obj) = envelope.payload.as_object() else {
        return drop_non_object(envelope);
    };

    let event_name =
        str_field(obj, &["hook_event_name", "hookEventName", "type"]).unwrap_or(envelope.event_hint.as_str());
    let Some(session_id) = str_field(obj, &["session_id", "sessionId", "thread_id", "thread-id"]) else {
        return drop_missing_session(envelope, event_name);
    };

    let cwd = str_field(obj, &["cwd"]).map(str::to_string);
    let project_root = str_field(obj, &["project_root", "workspace_root"])
        .map(str::to_string)
        .or_else(|| env_project_root_hint(&envelope.env_hints, cwd.as_deref()))
        .or_else(|| cwd.clone());
    let model = str_field(obj, &["model", "modelName"]).map(str::to_string);
    let surface = detect_surface(obj, &envelope.env_hints);
    let mut tool_human_summary = None;
    let mut plan_steps_update = None;

    let kind = match event_name {
        "SessionStart" => EventKind::SessionStarted,
        "UserPromptSubmit" => EventKind::TurnStarted {
            prompt_preview: str_field(obj, &["prompt", "user_prompt", "input"])
                .and_then(summarize_prompt),
            invocation_num: None,
        },
        "PreToolUse" => {
            let tool_name = str_field(obj, &["tool_name", "toolName"])
                .unwrap_or("unknown_tool")
                .to_string();
            let tool_call_id = str_field(obj, &["tool_use_id", "toolCallId"]).map(str::to_string);
            let tool_input = obj
                .get("tool_input")
                .or_else(|| obj.get("toolInput"))
                .or_else(|| obj.get("args"));
            tool_human_summary = extract_tool_human_summary(&tool_name, tool_input);
            plan_steps_update = extract_plan_steps_update(&tool_name, tool_input);
            let target_summary =
                summarize_tool_target(&tool_name, tool_input, project_root.as_deref());
            EventKind::ToolStarted {
                tool_call_id,
                tool_name,
                target_summary,
            }
        }
        "PostToolUse" => {
            let tool_name = str_field(obj, &["tool_name", "toolName"])
                .unwrap_or("unknown_tool")
                .to_string();
            let tool_call_id = str_field(obj, &["tool_use_id", "toolCallId"]).map(str::to_string);
            let tool_input = obj
                .get("tool_input")
                .or_else(|| obj.get("toolInput"))
                .or_else(|| obj.get("args"));
            tool_human_summary = extract_tool_human_summary(&tool_name, tool_input);
            let target_summary =
                summarize_tool_target(&tool_name, tool_input, project_root.as_deref());
            let error_summary = str_field(obj, &["error", "error_message"]).and_then(summarize_error);
            if error_summary.is_none() {
                plan_steps_update = extract_plan_steps_update(&tool_name, tool_input);
            }
            // Never inspect `tool_response` body (Principle #3).
            EventKind::ToolFinished {
                tool_call_id,
                tool_name,
                target_summary,
                ok: error_summary.is_none(),
                error_summary,
                duration_ms: duration_ms_field(obj),
            }
        }
        // Legacy: Codex has no `PostToolUseFailure` or `Notification` hook event (its 14 events,
        // `codex-rs/protocol/src/hooks.rs`); a failed tool arrives as `PostToolUse` with `error`.
        // These arms only serve hand-written or forked emitters and are never installed.
        "PostToolUseFailure" => {
            let tool_name = str_field(obj, &["tool_name", "toolName"])
                .unwrap_or("unknown_tool")
                .to_string();
            let tool_call_id = str_field(obj, &["tool_use_id", "toolCallId"]).map(str::to_string);
            let tool_input = obj.get("tool_input");
            tool_human_summary = extract_tool_human_summary(&tool_name, tool_input);
            let target_summary =
                summarize_tool_target(&tool_name, tool_input, project_root.as_deref());
            let error_summary = str_field(obj, &["error", "error_message", "message"])
                .and_then(summarize_error);
            EventKind::ToolFinished {
                tool_call_id,
                tool_name,
                target_summary,
                ok: false,
                error_summary,
                duration_ms: duration_ms_field(obj),
            }
        }
        "PermissionRequest" => {
            let tool_name = str_field(obj, &["tool_name", "toolName"]).map(str::to_string);
            let target_summary = tool_name.as_deref().and_then(|tn| {
                summarize_approval_target(tn, obj.get("tool_input"), project_root.as_deref())
            });
            let message_preview =
                str_field(obj, &["message", "reason"]).and_then(summarize_prompt);
            EventKind::WaitingForInput {
                reason: WaitReason::Permission,
                message_preview,
                tool_name,
                target_summary,
            }
        }
        // Legacy (see `PostToolUseFailure` above): never installed for Codex.
        "Notification" => {
            let ntype = str_field(obj, &["notification_type", "notificationType"]).unwrap_or("");
            let message_preview = str_field(obj, &["message", "title"]).and_then(summarize_prompt);
            let reason = match ntype {
                "permission_prompt" | "approval_requested" => WaitReason::Permission,
                "elicitation_dialog" | "input_required" => WaitReason::Question,
                _ => return ParseOutcome::Ignored,
            };
            EventKind::WaitingForInput {
                reason,
                message_preview,
                tool_name: None,
                target_summary: None,
            }
        }
        "SubagentStart" => EventKind::SubagentStarted {
            subagent_id: extract_native_subagent_id(obj),
            label: str_field(obj, &["description", "role", "agent_type"]).and_then(summarize_prompt),
        },
        "SubagentStop" => EventKind::SubagentFinished {
            subagent_id: extract_native_subagent_id(obj),
            ok: Some(true),
        },
        "Interrupt" => EventKind::TurnFinished {
            termination_reason: Some("user_canceled".into()),
            error_summary: None,
            outcome_preview: None,
            fully_idle: Some(true),
        },
        "Stop" | "agent-turn-complete" => {
            let outcome_preview = str_field(
                obj,
                &[
                    "last_assistant_message",
                    "last-assistant-message",
                    "lastAssistantMessage",
                    "summary",
                ],
            )
            .and_then(summarize_outcome);
            EventKind::TurnFinished {
                termination_reason: str_field(obj, &["stop_reason", "reason", "status"])
                    .map(str::to_string),
                error_summary: str_field(obj, &["error", "error_message"]).and_then(summarize_error),
                outcome_preview,
                fully_idle: None,
            }
        }
        "SessionEnd" => EventKind::SessionEnded {
            reason: str_field(obj, &["reason"]).map(str::to_string),
            error_summary: None,
        },
        // Stop does not fire on an API error. A failed request alone never ends the turn (Codex
        // may retry it); the daemon reads the rollout's final `task_complete.error` after the hook
        // returns and ingests this event again with a `turn_end_hint` (`codex_turn_errors`).
        "PostModelRequest" => {
            let Some(hint) = envelope
                .turn_end_hint
                .as_ref()
                .filter(|h| h.termination_reason == "stop_failure")
            else {
                return ParseOutcome::Ignored;
            };
            EventKind::TurnFinished {
                termination_reason: Some("stop_failure".into()),
                error_summary: Some(
                    hint.error_summary
                        .as_deref()
                        .and_then(summarize_error)
                        .unwrap_or_else(|| "Codex reported an API error".to_string()),
                ),
                outcome_preview: None,
                fully_idle: Some(true),
            }
        }
        _ => return ParseOutcome::Ignored,
    };

    let parent_session_key =
        extract_explicit_parent_key(AgentKind::Codex, session_id, obj, &envelope.env_hints);
    let subagent_id = if matches!(
        kind,
        EventKind::ToolStarted { .. }
            | EventKind::ToolFinished { .. }
            | EventKind::WaitingForInput { .. }
    ) {
        extract_native_subagent_id(obj)
    } else {
        None
    };

    ParseOutcome::Parsed(CanonicalEvent {
        id: None,
        seq: 0,
        source: EventSource::Hook,
        session_key: make_session_key(AgentKind::Codex, session_id),
        agent: AgentKind::Codex,
        surface,
        timestamp_ms: envelope.received_at_ms,
        cwd,
        project_root,
        model,
        kind,
        parent_session_key,
        subagent_label_hint: None,
        subagent_id,
        tool_human_summary,
        plan_steps_update,
    })
}
