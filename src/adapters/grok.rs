use crate::adapters::claude::approval_posture_for_permission_mode;
use crate::adapters::{
    drop_missing_session, drop_non_object, env_project_root_hint, extract_explicit_parent_key,
    extract_native_subagent_id, str_field, ParseOutcome, TelemetrySessionMeta,
};
use crate::protocol::{
    make_session_key, AgentKind, AgentSurface, ApprovalPosture, CanonicalEvent, EnvHints,
    EventKind, EventSource, RawHookEnvelope, WaitReason,
};
use crate::redact::{
    extract_plan_steps_update, extract_tool_human_summary, sanitize_agent_title, summarize_error, summarize_outcome,
    summarize_prompt, summarize_tool_target,
};
use serde_json::{Map, Value};
use std::borrow::Cow;

/// Surface detection for Grok Build is deliberately decoupled from `CLAUDE_CODE_ENTRYPOINT`.
/// Cursor / Grok Build Desktop payloads include `cursor_version`; treat those as Desktop unless
/// running inside tmux/SSH.
fn detect_surface(obj: &Map<String, Value>, hints: &EnvHints) -> AgentSurface {
    if obj.get("cursor_version").and_then(Value::as_str).is_some()
        && !hints.has_tmux
        && !hints.has_ssh_tty
    {
        return AgentSurface::Desktop;
    }
    if hints
        .term_program
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_some()
        || hints.has_tmux
        || hints.has_ssh_tty
    {
        return AgentSurface::Cli;
    }
    AgentSurface::Desktop
}

fn first_str_in_array(obj: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(arr) = obj.get(*key).and_then(Value::as_array) {
            for item in arr {
                if let Some(s) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    return Some(s.to_string());
                }
            }
        }
    }
    None
}

fn duration_ms_field(obj: &Map<String, Value>) -> Option<u64> {
    for key in ["durationMs", "duration_ms", "duration"] {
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

fn extract_tool_raw(obj: &Map<String, Value>) -> (Option<String>, String, Option<&Value>) {
    if let Some(tc) = obj.get("toolCall").and_then(Value::as_object) {
        let name = str_field(tc, &["name"])
            .unwrap_or("unknown_tool")
            .to_string();
        let id = str_field(tc, &["id"]).map(str::to_string);
        let args = tc.get("args").or_else(|| tc.get("input"));
        return (id, name, args);
    }
    let name = str_field(obj, &["toolName", "tool_name"])
        .unwrap_or("unknown_tool")
        .to_string();
    let id = str_field(obj, &["toolCallId", "tool_use_id", "toolUseId"]).map(str::to_string);
    let args = obj
        .get("toolInput")
        .or_else(|| obj.get("tool_input"))
        .or_else(|| obj.get("args"));
    (id, name, args)
}

fn extract_tool_info(
    obj: &Map<String, Value>,
    project_root: Option<&str>,
) -> (Option<String>, String, Option<String>, Option<String>) {
    let (id, name, args) = extract_tool_raw(obj);
    let target = summarize_tool_target(&name, args, project_root);
    let human = extract_tool_human_summary(&name, args);
    (id, name, target, human)
}

/// grok snake_case (`pre_tool_use`) → PascalCase (`PreToolUse`): split on `_`, capitalize each
/// part.
fn snake_to_pascal(name: &str) -> String {
    name.split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

/// Event name, in order: `hook_event_name` (the Grok TUI's Claude-compatible PascalCase copy, and
/// the Cursor family's camelCase name), then `hookEventName` (the Grok TUI's own snake_case name,
/// normalized), then the `--event` hint written by Herdall's installer.
fn resolve_event_name<'a>(obj: &'a Map<String, Value>, hint: &'a str) -> Cow<'a, str> {
    if let Some(name) = str_field(obj, &["hook_event_name"]) {
        return Cow::Borrowed(name);
    }
    if let Some(name) = str_field(obj, &["hookEventName"]) {
        // Only grok's snake_case needs normalizing; camelCase/PascalCase names match as-is.
        if name.contains('_') {
            return Cow::Owned(snake_to_pascal(name));
        }
        return Cow::Borrowed(name);
    }
    Cow::Borrowed(hint)
}

/// A Cursor-family payload (Cursor IDE, cursor-agent, Grok desktop): every one carries
/// `cursor_version`, and their event names are camelCase (`stop`), while the Grok Build TUI's
/// resolved names are PascalCase (`Stop`).
fn is_cursor_payload(obj: &Map<String, Value>, event_name: &str) -> bool {
    obj.get("cursor_version").and_then(Value::as_str).is_some()
        || event_name.starts_with(|c: char| c.is_ascii_lowercase())
}

/// The session's approval posture from a Grok Build TUI hook's `permissionMode` (or its
/// Claude-compatible `permission_mode` copy). Grok sends only `default`, `auto`, `plan` and
/// `bypassPermissions` (`hook_dispatch.rs` `permission_mode_label`), on every event. The Cursor
/// family carries no such field, and a subagent's hook (`subagentType`, `agent_id`) reports the
/// subagent's mode, not the session's: both yield `None`, which keeps the previous posture.
pub fn session_approval_posture(envelope: &RawHookEnvelope) -> Option<ApprovalPosture> {
    let obj = envelope.payload.as_object()?;
    let event_name = resolve_event_name(obj, envelope.event_hint.as_str());
    if is_cursor_payload(obj, event_name.as_ref())
        || extract_native_subagent_id(obj).is_some()
        || ["subagentType", "subagent_type"]
            .into_iter()
            .any(|k| obj.get(k).and_then(Value::as_str).is_some())
    {
        return None;
    }
    match str_field(obj, &["permissionMode", "permission_mode"])? {
        mode @ ("default" | "auto" | "plan" | "bypassPermissions") => {
            approval_posture_for_permission_mode(mode)
        }
        _ => None,
    }
}

/// What the hooks of one Cursor turn say about its answer. `stop` has no text, so the engine keeps
/// the one of `afterAgentResponse` until then.
#[derive(Debug, PartialEq, Eq)]
pub enum CursorAnswer<'a> {
    TurnStarted,
    Text(&'a str),
    TurnEnded,
}

pub fn cursor_answer(envelope: &RawHookEnvelope) -> Option<(String, CursorAnswer<'_>)> {
    if envelope.agent != AgentKind::Grok {
        return None;
    }
    let obj = envelope.payload.as_object()?;
    let step = match resolve_event_name(obj, &envelope.event_hint).as_ref() {
        "beforeSubmitPrompt" => CursorAnswer::TurnStarted,
        "afterAgentResponse" => CursorAnswer::Text(str_field(obj, &["text"])?),
        "stop" => CursorAnswer::TurnEnded,
        _ => return None,
    };
    Some((make_session_key(AgentKind::Grok, session_id(obj)?), step))
}

fn session_id(obj: &Map<String, Value>) -> Option<&str> {
    str_field(obj, &["sessionId", "session_id", "conversationId", "conversation_id"])
}

/// Not a hook: the daemon on a Cursor cloud machine reports the name of the agent with it.
pub const CLOUD_AGENT_NAME_EVENT: &str = "herdallCloudAgentName";

pub fn parse(envelope: &RawHookEnvelope) -> ParseOutcome {
    let Some(obj) = envelope.payload.as_object() else {
        return drop_non_object(envelope);
    };

    let event_name = resolve_event_name(obj, envelope.event_hint.as_str());
    let event_name = event_name.as_ref();
    let Some(session_id) = session_id(obj) else {
        return drop_missing_session(envelope, event_name);
    };
    if event_name == CLOUD_AGENT_NAME_EVENT {
        return ParseOutcome::Telemetry {
            session_key: Some(make_session_key(AgentKind::Grok, session_id)),
            agent: AgentKind::Grok,
            model: None,
            usage: None,
            quota: None,
            timestamp_ms: envelope.received_at_ms,
            waiting_signal: None,
            subagent_hints: Vec::new(),
            session_meta: TelemetrySessionMeta {
                agent_title: str_field(obj, &["title"]).and_then(sanitize_agent_title),
                ..Default::default()
            },
        };
    }

    let raw_cwd = str_field(obj, &["cwd"]).map(str::to_string);
    let project_root = str_field(obj, &["workspaceRoot", "workspace_root"])
        .map(str::to_string)
        .or_else(|| first_str_in_array(obj, &["workspace_roots", "workspacePaths"]))
        .or_else(|| env_project_root_hint(&envelope.env_hints, raw_cwd.as_deref()))
        .or_else(|| raw_cwd.clone());
    let cwd = raw_cwd.or_else(|| project_root.clone());
    let model = str_field(obj, &["model", "modelName", "modelId"]).map(str::to_string);
    let surface = detect_surface(obj, &envelope.env_hints);
    let mut tool_human_summary = None;
    let mut plan_steps_update = None;

    let kind = match event_name {
        "SessionStart" | "sessionStart" => EventKind::SessionStarted,
        "UserPromptSubmit" | "beforeSubmitPrompt" => EventKind::TurnStarted {
            prompt_preview: str_field(obj, &["prompt", "userPrompt", "input"])
                .and_then(summarize_prompt),
            invocation_num: None,
        },
        "PreToolUse" | "preToolUse" | "beforeShellExecution" | "beforeMCPExecution" => {
            let (tool_call_id, raw_name, args) = extract_tool_raw(obj);
            let tool_name = if event_name == "beforeShellExecution" && raw_name == "unknown_tool" {
                "Bash".to_string()
            } else if event_name == "beforeMCPExecution" && raw_name == "unknown_tool" {
                str_field(obj, &["mcp_tool_name", "toolName", "tool_name"])
                    .unwrap_or("MCP")
                    .to_string()
            } else {
                raw_name
            };
            let target_summary = summarize_tool_target(&tool_name, args, project_root.as_deref())
                .or_else(|| {
                    summarize_tool_target(&tool_name, Some(&envelope.payload), project_root.as_deref())
                });
            tool_human_summary = extract_tool_human_summary(&tool_name, args)
                .or_else(|| extract_tool_human_summary(&tool_name, Some(&envelope.payload)));
            plan_steps_update = extract_plan_steps_update(&tool_name, args)
                .or_else(|| extract_plan_steps_update(&tool_name, Some(&envelope.payload)));
            EventKind::ToolStarted {
                tool_call_id,
                tool_name,
                target_summary,
            }
        }
        "PostToolUse" | "postToolUse" => {
            let (tool_call_id, tool_name, args) = extract_tool_raw(obj);
            let target_summary = summarize_tool_target(&tool_name, args, project_root.as_deref());
            tool_human_summary = extract_tool_human_summary(&tool_name, args);
            let error_summary =
                str_field(obj, &["error_message", "error"]).and_then(summarize_error);
            if error_summary.is_none() {
                plan_steps_update = extract_plan_steps_update(&tool_name, args)
                    .or_else(|| extract_plan_steps_update(&tool_name, Some(&envelope.payload)));
            }
            let duration_ms = duration_ms_field(obj);
            EventKind::ToolFinished {
                tool_call_id,
                tool_name,
                target_summary,
                ok: error_summary.is_none(),
                error_summary,
                duration_ms,
            }
        }
        "PostToolUseFailure" | "postToolUseFailure" => {
            let (tool_call_id, tool_name, target_summary, human) =
                extract_tool_info(obj, project_root.as_deref());
            tool_human_summary = human;
            let error_summary = str_field(obj, &["error_message", "error", "message", "failure_type"])
                .and_then(summarize_error);
            let duration_ms = duration_ms_field(obj);
            EventKind::ToolFinished {
                tool_call_id,
                tool_name,
                target_summary,
                ok: false,
                error_summary,
                duration_ms,
            }
        }
        "PermissionDenied" | "permissionDenied" => {
            let (tool_call_id, tool_name, target_summary, human) =
                extract_tool_info(obj, project_root.as_deref());
            tool_human_summary = human;
            let error_summary = str_field(obj, &["reason", "message"])
                .and_then(summarize_error)
                .or_else(|| Some("permission denied".into()));
            EventKind::ToolFinished {
                tool_call_id,
                tool_name,
                target_summary,
                ok: false,
                error_summary,
                duration_ms: None,
            }
        }
        "Notification" | "notification" => {
            let ntype = str_field(obj, &["notificationType", "notification_type"]);
            let msg = str_field(obj, &["message", "title"]).and_then(summarize_prompt);
            let reason = match ntype {
                Some("permission_prompt") => WaitReason::Permission,
                Some("elicitation_dialog") => WaitReason::Question,
                Some(_) => return ParseOutcome::Ignored,
                None => {
                    let lower = msg.as_deref().unwrap_or("").to_ascii_lowercase();
                    if lower.contains("permission") || lower.contains("approv") {
                        WaitReason::Permission
                    } else if lower.contains("question") || lower.contains("input") {
                        WaitReason::Question
                    } else {
                        WaitReason::Unknown
                    }
                }
            };
            EventKind::WaitingForInput {
                reason,
                message_preview: msg,
                tool_name: None,
                target_summary: None,
            }
        }
        "SubagentStart" | "subagentStart" => EventKind::SubagentStarted {
            subagent_id: extract_native_subagent_id(obj),
            label: str_field(
                obj,
                &["label", "description", "task", "role", "subagent_type", "agent_type"],
            )
            .and_then(summarize_prompt),
        },
        // `SubagentEnd` is grok's legacy alias of `SubagentStop`.
        "SubagentStop" | "subagentStop" | "SubagentEnd" => EventKind::SubagentFinished {
            subagent_id: extract_native_subagent_id(obj),
            ok: match str_field(obj, &["status"]) {
                Some("error" | "aborted") => Some(false),
                _ => Some(true),
            },
        },
        "Stop" | "stop" if is_cursor_payload(obj, event_name) => {
            // Cursor's `stop.status` is `completed` | `aborted` | `error`, with no error text.
            let status = str_field(obj, &["status"]);
            let (termination_reason, error_summary) = match status {
                Some("aborted") => (Some("user_canceled".to_string()), None),
                Some("error") => (
                    Some("stop_failure".to_string()),
                    Some("Cursor reported an error".to_string()),
                ),
                other => (other.map(str::to_string), None),
            };
            EventKind::TurnFinished {
                termination_reason,
                error_summary,
                outcome_preview: None,
                fully_idle: None,
            }
        }
        "Stop" | "stop" => {
            // The Grok TUI also fires an observe-only Stop at session end (`channel_closed` /
            // `shutdown`); that is not a turn end, and SessionEnd ends the session.
            if matches!(str_field(obj, &["reason"]), Some("channel_closed" | "shutdown")) {
                return ParseOutcome::Ignored;
            }
            let termination_reason =
                str_field(obj, &["reason", "stopReason", "stop_reason", "status"])
                    .map(str::to_string);
            let error_summary = str_field(obj, &["error_message", "error"])
                .and_then(summarize_error)
                .or_else(|| {
                    (termination_reason.as_deref() == Some("error"))
                        .then(|| "turn ended with error".to_string())
                });
            EventKind::TurnFinished {
                termination_reason,
                error_summary,
                outcome_preview: str_field(
                    obj,
                    &["lastAssistantMessage", "last_assistant_message", "summary"],
                )
                .and_then(summarize_outcome),
                fully_idle: obj
                    .get("fullyIdle")
                    .or_else(|| obj.get("fully_idle"))
                    .and_then(Value::as_bool),
            }
        }
        // Grok TUI turn endings besides Stop (`xai-grok-hooks/src/event.rs`). A subagent's report
        // (`subagentType`) is not the session's turn end.
        "StopFailure" | "StopCancelled" if obj.contains_key("subagentType") => {
            return ParseOutcome::Ignored;
        }
        "StopFailure" => {
            // `error` is the classified kind (`rate_limit`, `authentication_failed`, …);
            // `errorDetails` the raw detail, absent for a refusal, whose text rides
            // `lastAssistantMessage` (the rendered error, not assistant output).
            let kind = str_field(obj, &["error"]).unwrap_or("unknown");
            let detail = str_field(obj, &["errorDetails"])
                .or_else(|| str_field(obj, &["lastAssistantMessage"]))
                .and_then(summarize_error);
            EventKind::TurnFinished {
                termination_reason: Some("stop_failure".into()),
                error_summary: Some(match detail {
                    Some(d) => format!("{kind}: {d}"),
                    None => kind.to_string(),
                }),
                outcome_preview: None,
                fully_idle: Some(true),
            }
        }
        "StopCancelled" => {
            // `cancelledBy` is `user` | `runtime` | `unknown`; anything but `user` is the runtime's.
            let by_user = str_field(obj, &["cancelledBy"]) == Some("user");
            EventKind::TurnFinished {
                termination_reason: Some(
                    if by_user { "user_canceled" } else { "system_canceled" }.into(),
                ),
                error_summary: None,
                outcome_preview: None,
                fully_idle: Some(true),
            }
        }
        "SessionEnd" | "sessionEnd" => {
            let reason = str_field(obj, &["reason"]);
            // Cursor sends `error_message` only with `reason: "error"`.
            let error_summary = (reason == Some("error"))
                .then(|| str_field(obj, &["error_message"]).and_then(summarize_error))
                .flatten();
            EventKind::SessionEnded {
                reason: reason.map(str::to_string),
                error_summary,
            }
        }
        _ => return ParseOutcome::Ignored,
    };

    let parent_session_key =
        extract_explicit_parent_key(AgentKind::Grok, session_id, obj, &envelope.env_hints);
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
        session_key: make_session_key(AgentKind::Grok, session_id),
        agent: AgentKind::Grok,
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
