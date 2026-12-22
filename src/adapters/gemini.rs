use crate::adapters::{
    drop_missing_session, drop_non_object, env_project_root_hint, extract_explicit_parent_key,
    str_field, ParseOutcome,
};
use crate::protocol::{
    make_session_key, AgentKind, AgentSurface, CanonicalEvent, EventKind, EventSource,
    RawHookEnvelope, WaitReason,
};
use crate::redact::{
    extract_plan_steps_update, extract_tool_human_summary, summarize_approval_target,
    summarize_error, summarize_outcome, summarize_prompt, summarize_tool_target,
};
use serde_json::{json, Value};

fn extract_tool_args(obj: &serde_json::Map<String, Value>) -> Option<&Value> {
    obj.get("tool_input")
        .or_else(|| obj.get("toolInput"))
        .or_else(|| obj.get("args"))
        .or_else(|| obj.get("parameters"))
}

fn duration_ms_field(obj: &serde_json::Map<String, Value>) -> Option<u64> {
    for key in ["duration_ms", "durationMs", "execution_time_ms"] {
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

/// Gemini `ToolPermission` notification `details` (`hooks/hookSystem.js` `toSerializableDetails`):
/// `edit` {fileName, filePath, …}, `exec` {command, rootCommand}, `mcp` {serverName, toolName,
/// toolDisplayName}, `info` {prompt, urls}; every other type (`ask_user`, `exit_plan_mode`, …)
/// carries only `{type, title}`. Never read `fileDiff`, `originalContent`, `newContent`,
/// `prompt` or `urls`. No new `WaitReason`: a plan approval is a permission wait on
/// `exit_plan_mode`.
fn gemini_tool_permission_wait(
    details: &serde_json::Map<String, Value>,
    project_root: Option<&str>,
) -> (WaitReason, Option<String>, Option<String>) {
    let title = || str_field(details, &["title"]).and_then(summarize_prompt);
    match details.get("type").and_then(Value::as_str).unwrap_or("") {
        "ask_user" => (WaitReason::Question, None, title()),
        "exit_plan_mode" => (WaitReason::Permission, Some("exit_plan_mode".to_string()), title()),
        "exec" => {
            let tool = "run_shell_command";
            let target = str_field(details, &["command", "rootCommand"]).and_then(|cmd| {
                summarize_approval_target(tool, Some(&json!({ "command": cmd })), project_root)
            });
            (WaitReason::Permission, Some(tool.to_string()), target)
        }
        "edit" => {
            let target = str_field(details, &["filePath", "fileName"]).and_then(|path| {
                summarize_approval_target("write_file", Some(&json!({ "file_path": path })), project_root)
            });
            (WaitReason::Permission, None, target)
        }
        "mcp" => {
            let server = str_field(details, &["serverName"]);
            let tool = str_field(details, &["toolName"]);
            let target = match (server, tool) {
                (Some(s), Some(t)) => summarize_prompt(&format!("{s}/{t}")),
                (Some(s), None) => summarize_prompt(s),
                (None, Some(t)) => summarize_prompt(t),
                (None, None) => title(),
            };
            (WaitReason::Permission, tool.map(str::to_string), target)
        }
        _ => (WaitReason::Permission, None, title()),
    }
}

/// Pre-0.34 / hand-written notification shapes (`details.tool_name` + `details.args`).
fn legacy_notification_wait(
    obj: &serde_json::Map<String, Value>,
    details: Option<&serde_json::Map<String, Value>>,
    project_root: Option<&str>,
    reason: WaitReason,
) -> EventKind {
    let tool_name = details
        .and_then(|d| str_field(d, &["tool_name", "toolName", "tool"]))
        .or_else(|| str_field(obj, &["tool_name", "toolName"]))
        .map(str::to_string);
    let target_summary = tool_name.as_deref().and_then(|tn| {
        let args_val = details
            .and_then(|d| d.get("args").or_else(|| d.get("tool_input")))
            .or_else(|| obj.get("details"));
        summarize_approval_target(tn, args_val, project_root)
    });
    let message_preview = str_field(obj, &["message", "title"])
        .or_else(|| details.and_then(|d| str_field(d, &["message", "title", "command"])))
        .and_then(summarize_prompt);
    EventKind::WaitingForInput {
        reason,
        message_preview,
        tool_name,
        target_summary,
    }
}

pub fn parse(envelope: &RawHookEnvelope) -> ParseOutcome {
    let Some(obj) = envelope.payload.as_object() else {
        return drop_non_object(envelope);
    };

    let event_name =
        str_field(obj, &["hook_event_name", "hookEventName"]).unwrap_or(envelope.event_hint.as_str());
    let Some(session_id) = str_field(obj, &["session_id", "sessionId"]) else {
        return drop_missing_session(envelope, event_name);
    };

    let cwd = str_field(obj, &["cwd"]).map(str::to_string);
    let project_root = str_field(obj, &["project_root", "workspace_root"])
        .map(str::to_string)
        .or_else(|| env_project_root_hint(&envelope.env_hints, cwd.as_deref()))
        .or_else(|| cwd.clone());
    let model = str_field(obj, &["model", "modelName"]).map(str::to_string);
    let mut tool_human_summary = None;
    let mut plan_steps_update = None;

    let kind = match event_name {
        "SessionStart" => EventKind::SessionStarted,
        "BeforeAgent" => EventKind::TurnStarted {
            prompt_preview: str_field(obj, &["prompt", "user_prompt", "input"])
                .and_then(summarize_prompt),
            invocation_num: None,
        },
        "BeforeTool" => {
            let tool_name = str_field(obj, &["tool_name", "toolName"])
                .unwrap_or("unknown_tool")
                .to_string();
            let tool_call_id = str_field(obj, &["tool_use_id", "toolCallId", "call_id"]).map(str::to_string);
            let args = extract_tool_args(obj);
            tool_human_summary = extract_tool_human_summary(&tool_name, args);
            plan_steps_update = extract_plan_steps_update(&tool_name, args);
            let target_summary =
                summarize_tool_target(&tool_name, args, project_root.as_deref());
            EventKind::ToolStarted {
                tool_call_id,
                tool_name,
                target_summary,
            }
        }
        "AfterTool" => {
            let tool_name = str_field(obj, &["tool_name", "toolName"])
                .unwrap_or("unknown_tool")
                .to_string();
            let tool_call_id = str_field(obj, &["tool_use_id", "toolCallId", "call_id"]).map(str::to_string);
            let args = extract_tool_args(obj);
            tool_human_summary = extract_tool_human_summary(&tool_name, args);
            let target_summary =
                summarize_tool_target(&tool_name, args, project_root.as_deref());
            // Never inspect `tool_response` content (`llmContent`, `returnDisplay`); only its
            // `error`, which Gemini sends as an object `{message, type?}` (`tools.d.ts`). Its
            // presence alone marks the call failed.
            let resp_err = obj
                .get("tool_response")
                .and_then(Value::as_object)
                .and_then(|r| r.get("error").or_else(|| r.get("error_message")))
                .filter(|e| !e.is_null());
            let nested_err = resp_err.and_then(|e| {
                e.as_str()
                    .or_else(|| e.as_object().and_then(|o| str_field(o, &["message"])))
            });
            let explicit_fail = obj.get("success").and_then(Value::as_bool) == Some(false)
                || resp_err.is_some();
            let error_summary = str_field(obj, &["error", "error_message"])
                .or(nested_err)
                .and_then(summarize_error)
                .or_else(|| explicit_fail.then(|| format!("{tool_name} failed")));
            if error_summary.is_none() {
                plan_steps_update = extract_plan_steps_update(&tool_name, args);
            }
            EventKind::ToolFinished {
                tool_call_id,
                tool_name,
                target_summary,
                ok: error_summary.is_none(),
                error_summary,
                duration_ms: duration_ms_field(obj),
            }
        }
        "Notification" => {
            let ntype = str_field(obj, &["notification_type", "notificationType"])
                .unwrap_or("")
                .to_ascii_lowercase();
            let details = obj.get("details").and_then(Value::as_object);
            let message_preview = str_field(obj, &["message"])
                .or_else(|| details.and_then(|d| str_field(d, &["title"])))
                .and_then(summarize_prompt);
            if ntype == "toolpermission" {
                if let Some(d) = details.filter(|d| d.get("type").and_then(Value::as_str).is_some()) {
                    let (reason, tool_name, target_summary) =
                        gemini_tool_permission_wait(d, project_root.as_deref());
                    EventKind::WaitingForInput {
                        reason,
                        message_preview,
                        tool_name,
                        target_summary,
                    }
                } else {
                    legacy_notification_wait(obj, details, project_root.as_deref(), WaitReason::Permission)
                }
            } else {
                let reason = match ntype.as_str() {
                    "tool_permission" | "permission_prompt" | "permission" => WaitReason::Permission,
                    "question" | "elicitation_dialog" | "input_required" | "user_input" => {
                        WaitReason::Question
                    }
                    _ => return ParseOutcome::Ignored,
                };
                legacy_notification_wait(obj, details, project_root.as_deref(), reason)
            }
        }
        "AfterAgent" => {
            // AfterAgent is identical for a completed turn and a terminal API error; the hook
            // reads the difference from the `.jsonl` transcript (`TurnEndHint`, Gemini 0.39+).
            if let Some(hint) = envelope
                .turn_end_hint
                .as_ref()
                .filter(|h| h.termination_reason == "stop_failure")
            {
                EventKind::TurnFinished {
                    termination_reason: Some("stop_failure".into()),
                    error_summary: Some(
                        hint.error_summary
                            .as_deref()
                            .and_then(summarize_error)
                            .unwrap_or_else(|| "Gemini reported an API error".to_string()),
                    ),
                    outcome_preview: None,
                    fully_idle: Some(true),
                }
            } else {
                let error_summary =
                    str_field(obj, &["error", "error_message"]).and_then(summarize_error);
                let outcome_preview = str_field(obj, &["prompt_response", "response", "summary"])
                    .and_then(summarize_outcome);
                EventKind::TurnFinished {
                    termination_reason: str_field(obj, &["reason", "stop_reason", "status"])
                        .map(str::to_string),
                    error_summary,
                    outcome_preview,
                    fully_idle: Some(true),
                }
            }
        }
        "SessionEnd" => EventKind::SessionEnded {
            reason: str_field(obj, &["reason"]).map(str::to_string),
            error_summary: None,
        },
        _ => return ParseOutcome::Ignored,
    };

    let parent_session_key =
        extract_explicit_parent_key(AgentKind::Gemini, session_id, obj, &envelope.env_hints);

    ParseOutcome::Parsed(CanonicalEvent {
        id: None,
        seq: 0,
        source: EventSource::Hook,
        session_key: make_session_key(AgentKind::Gemini, session_id),
        agent: AgentKind::Gemini,
        surface: AgentSurface::Cli,
        timestamp_ms: envelope.received_at_ms,
        cwd,
        project_root,
        model,
        kind,
        parent_session_key,
        subagent_label_hint: None,
        subagent_id: None,
        tool_human_summary,
        plan_steps_update,
    })
}
