use crate::adapters::{
    drop_missing_session, drop_non_object, env_project_root_hint, extract_explicit_parent_key,
    str_field, ParseOutcome,
};
use crate::protocol::{
    make_session_key, AgentKind, AgentSurface, CanonicalEvent, EventKind, EventSource,
    RawHookEnvelope, WaitReason,
};
use crate::redact::{
    extract_plan_steps_update, extract_tool_human_summary, summarize_error, summarize_outcome,
    summarize_prompt, summarize_tool_target,
};
use serde_json::{Map, Value};

fn first_workspace_root(obj: &Map<String, Value>) -> Option<String> {
    obj.get("workspaceRoots")
        .or_else(|| obj.get("workspace_roots"))
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn duration_ms_field(sub: Option<&Map<String, Value>>, root: &Map<String, Value>) -> Option<u64> {
    for map in [sub, Some(root)].into_iter().flatten() {
        for key in ["executionTimeMs", "durationMs", "duration_ms"] {
            if let Some(v) = map.get(key) {
                if let Some(n) = v.as_u64() {
                    return Some(n);
                }
                if let Some(f) = v.as_f64().filter(|f| f.is_finite() && *f >= 0.0) {
                    return Some(f.round() as u64);
                }
            }
        }
    }
    None
}

/// Cline event names as Herdall's hook files are named (the VS Code `hookName` too).
const CLINE_FILE_EVENTS: &[&str] = &[
    "TaskStart",
    "TaskResume",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "TaskComplete",
    "TaskCancel",
    "TaskError",
    "SessionShutdown",
];

/// SDK/CLI `hookName` → file event name (`hook-file-config.ts` `HOOK_CONFIG_FILE_EVENT_MAP`).
fn sdk_hook_to_file_event(name: &str) -> Option<&'static str> {
    Some(match name {
        "agent_start" | "task_start" => "TaskStart",
        "agent_resume" | "task_resume" => "TaskResume",
        "prompt_submit" | "user_prompt_submit" => "UserPromptSubmit",
        "tool_call" => "PreToolUse",
        "tool_result" => "PostToolUse",
        "agent_end" | "task_complete" => "TaskComplete",
        "agent_abort" | "task_cancel" => "TaskCancel",
        "agent_error" => "TaskError",
        "session_shutdown" => "SessionShutdown",
        _ => return None,
    })
}

/// The `--event` hint first (Herdall's script always passes the PascalCase file name, in both
/// dialects), then the payload's `hookName` (VS Code: the file name; SDK: the SDK event name).
fn resolve_event_name<'a>(obj: &'a Map<String, Value>, hint: &'a str) -> &'a str {
    if let Some(known) = CLINE_FILE_EVENTS.iter().find(|e| **e == hint) {
        return known;
    }
    let named = str_field(obj, &["hookName", "hookEventName", "hook_event_name"]);
    if let Some(name) = named {
        if let Some(known) = CLINE_FILE_EVENTS.iter().find(|e| **e == name) {
            return known;
        }
        if let Some(mapped) = sdk_hook_to_file_event(name) {
            return mapped;
        }
        return name;
    }
    hint
}

/// Tool arguments: the SDK's structured `tool_call.input` / `tool_result.input` first (its
/// `preToolUse.parameters` values are JSON-stringified), then VS Code's `parameters` map.
fn tool_params<'a>(
    sub: Option<&'a Map<String, Value>>,
    call: Option<&'a Map<String, Value>>,
    obj: &'a Map<String, Value>,
) -> Option<&'a Value> {
    call.and_then(|c| c.get("input"))
        .or_else(|| sub.and_then(|m| m.get("parameters").or_else(|| m.get("args"))))
        .or_else(|| obj.get("parameters").or_else(|| obj.get("tool_input")))
}

/// The SDK carries the call id only at `tool_call.id` / `tool_result.id`.
fn tool_call_id(sub: Option<&Map<String, Value>>, call: Option<&Map<String, Value>>) -> Option<String> {
    sub.and_then(|m| str_field(m, &["toolUseId", "id"]))
        .or_else(|| call.and_then(|c| str_field(c, &["id"])))
        .map(str::to_string)
}

pub fn parse(envelope: &RawHookEnvelope) -> ParseOutcome {
    let Some(obj) = envelope.payload.as_object() else {
        return drop_non_object(envelope);
    };

    let event_name = resolve_event_name(obj, envelope.event_hint.as_str());
    let Some(session_id) = str_field(obj, &["taskId", "task_id", "sessionId", "session_id"]) else {
        return drop_missing_session(envelope, event_name);
    };

    let cwd = str_field(obj, &["cwd"]).map(str::to_string);
    let project_root = first_workspace_root(obj)
        .or_else(|| str_field(obj, &["workspaceRoot", "project_root"]).map(str::to_string))
        .or_else(|| env_project_root_hint(&envelope.env_hints, cwd.as_deref()))
        .or_else(|| cwd.clone());
    let cwd = cwd.or_else(|| project_root.clone());
    // Neither dialect carries a real model: VS Code always sends `{provider: "unknown", slug:
    // "unknown"}` and the SDK sends no model key (spike 0.5). A plain string is kept for
    // hand-written payloads.
    let model = str_field(obj, &["model", "modelName"])
        .filter(|m| !m.eq_ignore_ascii_case("unknown"))
        .map(str::to_string);
    let mut tool_human_summary = None;
    let mut plan_steps_update = None;

    let kind = match event_name {
        "TaskStart" | "TaskResume" => EventKind::SessionStarted,
        "UserPromptSubmit" => {
            let sub = obj.get("userPromptSubmit").and_then(Value::as_object);
            let prompt = sub
                .and_then(|m| str_field(m, &["prompt", "message"]))
                .or_else(|| str_field(obj, &["prompt", "userPrompt", "message"]))
                .and_then(summarize_prompt);
            EventKind::TurnStarted {
                prompt_preview: prompt,
                invocation_num: None,
            }
        }
        "PreToolUse" => {
            let sub = obj.get("preToolUse").and_then(Value::as_object);
            let call = obj.get("tool_call").and_then(Value::as_object);
            let tool_name = sub
                .and_then(|m| str_field(m, &["toolName", "tool_name", "name"]))
                .or_else(|| call.and_then(|c| str_field(c, &["name"])))
                .or_else(|| str_field(obj, &["toolName", "tool_name"]))
                .unwrap_or("unknown_tool")
                .to_string();
            let params = tool_params(sub, call, obj);

            // VS Code's question tool is `ask_followup_question`, the SDK's `ask_question`.
            if tool_name == "ask_followup_question" || tool_name == "ask_question" {
                let question = params
                    .and_then(Value::as_object)
                    .and_then(|p| str_field(p, &["question", "prompt", "message"]))
                    .and_then(summarize_prompt);
                EventKind::WaitingForInput {
                    reason: WaitReason::Question,
                    message_preview: question,
                    tool_name: Some(tool_name),
                    target_summary: None,
                }
            } else {
                tool_human_summary = extract_tool_human_summary(&tool_name, params);
                plan_steps_update = extract_plan_steps_update(&tool_name, params);
                let target_summary =
                    summarize_tool_target(&tool_name, params, project_root.as_deref());
                EventKind::ToolStarted {
                    tool_call_id: tool_call_id(sub, call),
                    tool_name,
                    target_summary,
                }
            }
        }
        "PostToolUse" => {
            let sub = obj.get("postToolUse").and_then(Value::as_object);
            let call = obj.get("tool_result").and_then(Value::as_object);
            let tool_name = sub
                .and_then(|m| str_field(m, &["toolName", "tool_name", "name"]))
                .or_else(|| call.and_then(|c| str_field(c, &["name"])))
                .or_else(|| str_field(obj, &["toolName", "tool_name"]))
                .unwrap_or("unknown_tool")
                .to_string();
            let params = tool_params(sub, call, obj);
            tool_human_summary = extract_tool_human_summary(&tool_name, params);
            let target_summary =
                summarize_tool_target(&tool_name, params, project_root.as_deref());
            let success = sub
                .and_then(|m| m.get("success"))
                .or_else(|| obj.get("success"))
                .and_then(Value::as_bool);
            // Never inspect `result` output body (Principle #3).
            let error_summary = sub
                .and_then(|m| str_field(m, &["errorMessage", "error"]))
                .or_else(|| str_field(obj, &["errorMessage", "error"]))
                .and_then(summarize_error)
                .or_else(|| (success == Some(false)).then(|| format!("{tool_name} failed")));
            if error_summary.is_none() {
                plan_steps_update = extract_plan_steps_update(&tool_name, params);
            }
            EventKind::ToolFinished {
                tool_call_id: tool_call_id(sub, call),
                tool_name,
                target_summary,
                ok: error_summary.is_none(),
                error_summary,
                duration_ms: duration_ms_field(sub, obj),
            }
        }
        "TaskComplete" => {
            // VS Code: `taskComplete.taskMetadata.result`; SDK `agent_end`: `turn.outputText`.
            let sub = obj.get("taskComplete").and_then(Value::as_object);
            let outcome_preview = sub
                .and_then(|m| m.get("taskMetadata"))
                .and_then(Value::as_object)
                .and_then(|m| str_field(m, &["result"]))
                .or_else(|| {
                    obj.get("turn")
                        .and_then(Value::as_object)
                        .and_then(|t| str_field(t, &["outputText"]))
                })
                .or_else(|| sub.and_then(|m| str_field(m, &["result", "summary", "message"])))
                .or_else(|| str_field(obj, &["summary", "message"]))
                .and_then(summarize_outcome);
            EventKind::TurnFinished {
                termination_reason: Some("completed".into()),
                error_summary: None,
                outcome_preview,
                fully_idle: Some(true),
            }
        }
        "TaskCancel" => EventKind::TurnFinished {
            termination_reason: Some("user_canceled".into()),
            error_summary: None,
            outcome_preview: None,
            fully_idle: Some(true),
        },
        // SDK `agent_error` (`error.name`/`message`/`stack`; never read the stack). A provider
        // error ends the run, so it is a `stop_failure` the one quota classifier reads.
        "TaskError" => {
            let error_summary = obj
                .get("error")
                .and_then(|e| {
                    e.as_str()
                        .or_else(|| e.as_object().and_then(|o| str_field(o, &["message"])))
                })
                .and_then(summarize_error)
                .or_else(|| Some("Cline task failed".to_string()));
            EventKind::TurnFinished {
                termination_reason: Some("stop_failure".into()),
                error_summary,
                outcome_preview: None,
                fully_idle: Some(true),
            }
        }
        "SessionShutdown" => EventKind::SessionEnded {
            reason: str_field(obj, &["reason"]).map(str::to_string),
            error_summary: None,
        },
        _ => return ParseOutcome::Ignored,
    };

    let parent_session_key =
        extract_explicit_parent_key(AgentKind::Cline, session_id, obj, &envelope.env_hints);

    ParseOutcome::Parsed(CanonicalEvent {
        id: None,
        seq: 0,
        source: EventSource::Hook,
        session_key: make_session_key(AgentKind::Cline, session_id),
        agent: AgentKind::Cline,
        surface: AgentSurface::Ide,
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
