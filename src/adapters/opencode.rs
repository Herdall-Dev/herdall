use crate::adapters::{
    drop_missing_session, drop_non_object, env_project_root_hint, extract_explicit_parent_key,
    str_field, ParseOutcome, TelemetrySessionMeta,
};
use crate::protocol::{
    make_session_key, AgentKind, AgentSurface, CanonicalEvent, EventKind, EventSource,
    RawHookEnvelope, WaitReason,
};
use crate::redact::{
    extract_plan_steps_update, extract_tool_human_summary, is_subagent_tool,
    sanitize_subagent_text, sanitize_tool_human_summary, summarize_approval_target,
    summarize_error, summarize_prompt, summarize_tool_target,
};
use crate::usage::{build_session_usage, json_as_f64, usd_to_micros};
use serde_json::{Map, Value};

fn extract_session_id<'a>(obj: &'a Map<String, Value>, props: Option<&'a Map<String, Value>>) -> Option<&'a str> {
    if let Some(s) = str_field(obj, &["session_id", "sessionID", "sessionId"]) {
        return Some(s);
    }
    let p = props?;
    if let Some(s) = str_field(p, &["sessionID", "session_id", "sessionId"]) {
        return Some(s);
    }
    if let Some(info) = p.get("info").and_then(Value::as_object) {
        if let Some(s) = str_field(info, &["id", "sessionID", "session_id"]) {
            return Some(s);
        }
    }
    str_field(p, &["id"])
}

fn extract_error_text(obj: &Map<String, Value>, props: Option<&Map<String, Value>>) -> Option<String> {
    if let Some(s) = str_field(obj, &["error", "error_message"]) {
        return summarize_error(s);
    }
    let p = props?;
    if let Some(s) = str_field(p, &["error", "message"]) {
        return summarize_error(s);
    }
    if let Some(err_obj) = p.get("error").and_then(Value::as_object) {
        // Named errors keep the text in `data.message` (and `APIError.data.statusCode`); never
        // read `responseBody`/`responseHeaders`.
        if let Some(data) = err_obj.get("data").and_then(Value::as_object) {
            if let Some(s) = str_field(data, &["message"]) {
                return match data.get("statusCode").and_then(Value::as_u64) {
                    Some(code) => summarize_error(&format!("HTTP {code}: {s}")),
                    None => summarize_error(s),
                };
            }
        }
        // V2 `Session.StructuredError` (`session.execution.failed`): `{type, message, status?}`;
        // the plugin never forwards `response.body`.
        if let Some(s) = str_field(err_obj, &["message", "name"]) {
            return match err_obj.get("status").and_then(Value::as_u64) {
                Some(code) => summarize_error(&format!("HTTP {code}: {s}")),
                None => summarize_error(s),
            };
        }
    }
    None
}

fn extract_question_preview(props: Option<&Map<String, Value>>) -> Option<String> {
    let p = props?;
    if let Some(q) = p
        .get("questions")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(Value::as_object)
        .and_then(|item| str_field(item, &["question", "header", "prompt"]))
    {
        return summarize_prompt(q);
    }
    str_field(p, &["question", "message", "title"]).and_then(summarize_prompt)
}

fn parse_message_updated(
    obj: &Map<String, Value>,
    props: Option<&Map<String, Value>>,
    received_at_ms: i64,
) -> ParseOutcome {
    let info = props.and_then(|p| p.get("info")).and_then(Value::as_object);
    if let Some(role) = info.and_then(|i| str_field(i, &["role"])) {
        if role != "assistant" {
            return ParseOutcome::Ignored;
        }
    }

    // NEVER read `info.id` on `message.updated` (that is the message ID, not the session ID).
    let session_id = str_field(obj, &["session_id", "sessionID", "sessionId"])
        .or_else(|| props.and_then(|p| str_field(p, &["sessionID", "session_id", "sessionId"])))
        .or_else(|| info.and_then(|i| str_field(i, &["sessionID", "session_id", "sessionId"])));
    let session_key = session_id.map(|id| make_session_key(AgentKind::Opencode, id));

    let model = str_field(obj, &["modelID", "model"])
        .or_else(|| info.and_then(|i| str_field(i, &["modelID", "model"])))
        .or_else(|| props.and_then(|p| str_field(p, &["modelID", "model"])))
        .map(str::to_string);

    let tokens_obj = obj
        .get("tokens")
        .and_then(Value::as_object)
        .or_else(|| info.and_then(|i| i.get("tokens")).and_then(Value::as_object));
    let context_tokens = tokens_obj.and_then(|t| {
        let input = t.get("input").and_then(Value::as_u64).unwrap_or(0);
        let cache = t.get("cache").and_then(Value::as_object);
        let cache_read = cache
            .and_then(|c| c.get("read"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let cache_write = cache
            .and_then(|c| c.get("write"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let total = input.saturating_add(cache_read).saturating_add(cache_write);
        (total > 0).then_some(total)
    });

    let cost_usd_micros = obj
        .get("cost")
        .or_else(|| info.and_then(|i| i.get("cost")))
        .and_then(json_as_f64)
        .and_then(usd_to_micros);

    let usage = build_session_usage(context_tokens, None, None, model.as_deref(), cost_usd_micros);
    if usage.is_none() {
        return ParseOutcome::Ignored;
    }

    ParseOutcome::Telemetry {
        session_key,
        agent: AgentKind::Opencode,
        model,
        usage,
        quota: None,
        timestamp_ms: received_at_ms,
        waiting_signal: None,
        subagent_hints: Vec::new(),
        session_meta: Default::default(),
    }
}

/// OpenCode's own placeholder title (`isDefaultTitle`, packages/opencode/src/session/session.ts:
/// `^(New session - |Child session - )\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z$`; V2's
/// `SessionTitleFallback` uses the same shape). It is not a title.
pub fn is_default_title(title: &str) -> bool {
    let Some(stamp) = title
        .strip_prefix("New session - ")
        .or_else(|| title.strip_prefix("Child session - "))
    else {
        return false;
    };
    // `2026-12-20T14:32:07.512Z`
    const SHAPE: &[u8] = b"dddd-dd-ddTdd:dd:dd.dddZ";
    stamp.len() == SHAPE.len()
        && stamp.bytes().zip(SHAPE).all(|(b, &want)| match want {
            b'd' => b.is_ascii_digit(),
            _ => b == want,
        })
}

/// The root session's title from V1 `session.updated` (`{sessionID, info: {id, title, parentID?}}`)
/// or V2 `session.renamed` (`{sessionID, title}`). The emitter already redacted it; the daemon
/// re-validates it. A default title, a blank one, or a child session's (a subagent label) is not
/// the session title.
fn parse_session_title(
    props: Option<&Map<String, Value>>,
    session_id: &str,
    received_at_ms: i64,
) -> ParseOutcome {
    let info = props.and_then(|p| p.get("info")).and_then(Value::as_object);
    let has_parent = info
        .and_then(|i| str_field(i, &["parentID"]))
        .or_else(|| props.and_then(|p| str_field(p, &["parentID"])))
        .is_some();
    let agent_title = info
        .and_then(|i| str_field(i, &["title"]))
        .or_else(|| props.and_then(|p| str_field(p, &["title"])))
        .and_then(crate::redact::sanitize_agent_title)
        .filter(|t| !is_default_title(t));
    let Some(agent_title) = agent_title.filter(|_| !has_parent) else {
        return ParseOutcome::Ignored;
    };
    ParseOutcome::Telemetry {
        session_key: Some(make_session_key(AgentKind::Opencode, session_id)),
        agent: AgentKind::Opencode,
        model: None,
        usage: None,
        quota: None,
        timestamp_ms: received_at_ms,
        waiting_signal: None,
        subagent_hints: Vec::new(),
        session_meta: TelemetrySessionMeta {
            agent_title: Some(agent_title),
            ..Default::default()
        },
    }
}

/// The session key of an OpenCode `session.error` whose error is `ContextOverflowError` (which
/// `parse` ignores), so the engine can tell a compaction-off overflow stop from a normal idle.
pub fn context_overflow_session_key(envelope: &RawHookEnvelope) -> Option<String> {
    if envelope.agent != AgentKind::Opencode {
        return None;
    }
    let obj = envelope.payload.as_object()?;
    let event_name =
        str_field(obj, &["event_type", "type", "hookEventName"]).unwrap_or(envelope.event_hint.as_str());
    if event_name != "session.error" {
        return None;
    }
    let props = obj.get("properties").and_then(Value::as_object);
    let name = props
        .and_then(|p| p.get("error"))
        .and_then(Value::as_object)
        .and_then(|e| str_field(e, &["name"]))?;
    if name != "ContextOverflowError" {
        return None;
    }
    extract_session_id(obj, props).map(|id| make_session_key(AgentKind::Opencode, id))
}

pub fn parse(envelope: &RawHookEnvelope) -> ParseOutcome {
    let Some(obj) = envelope.payload.as_object() else {
        return drop_non_object(envelope);
    };

    let props = obj.get("properties").and_then(Value::as_object);
    let event_name =
        str_field(obj, &["event_type", "type", "hookEventName"]).unwrap_or(envelope.event_hint.as_str());
    // V2 `session.usage.updated` is sent in V1's flattened `message.updated` usage shape.
    if event_name == "message.updated" || event_name == "session.usage.updated" {
        return parse_message_updated(obj, props, envelope.received_at_ms);
    }
    let Some(session_id) = extract_session_id(obj, props) else {
        return drop_missing_session(envelope, event_name);
    };
    if matches!(event_name, "session.updated" | "session.renamed") {
        return parse_session_title(props, session_id, envelope.received_at_ms);
    }

    let cwd = str_field(obj, &["cwd", "directory"])
        .or_else(|| props.and_then(|p| str_field(p, &["directory", "cwd"])))
        .or_else(|| {
            props
                .and_then(|p| p.get("info"))
                .and_then(Value::as_object)
                .and_then(|i| str_field(i, &["directory"]))
        })
        .map(str::to_string);
    let project_root = str_field(obj, &["worktree", "project_root"])
        .map(str::to_string)
        .or_else(|| env_project_root_hint(&envelope.env_hints, cwd.as_deref()))
        .or_else(|| cwd.clone());
    let model = str_field(obj, &["model", "modelID"])
        .or_else(|| props.and_then(|p| str_field(p, &["modelID", "model"])))
        .map(str::to_string);
    let mut tool_human_summary = None;
    let mut plan_steps_update = None;

    let kind = match event_name {
        "session.created" => EventKind::SessionStarted,
        "session.status" => {
            let status_type = props
                .and_then(|p| p.get("status"))
                .and_then(|s| s.as_str().or_else(|| s.as_object().and_then(|o| str_field(o, &["type"]))))
                .unwrap_or("");
            match status_type {
                "busy" | "running" => EventKind::TurnStarted {
                    prompt_preview: None,
                    invocation_num: None,
                },
                "idle" => EventKind::TurnFinished {
                    termination_reason: Some("idle".into()),
                    error_summary: None,
                    outcome_preview: None,
                    fully_idle: None,
                },
                _ => return ParseOutcome::Ignored,
            }
        }
        "tool.execute.before" => {
            let tool_name = str_field(obj, &["tool", "tool_name", "toolName"])
                .unwrap_or("unknown_tool")
                .to_string();
            let tool_call_id = str_field(obj, &["call_id", "callID", "tool_use_id"]).map(str::to_string);
            let args = obj.get("args");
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
        "tool.execute.after" => {
            let tool_name = str_field(obj, &["tool", "tool_name", "toolName"])
                .unwrap_or("unknown_tool")
                .to_string();
            let tool_call_id = str_field(obj, &["call_id", "callID", "tool_use_id"]).map(str::to_string);
            let args = obj.get("args");
            tool_human_summary = if is_subagent_tool(&tool_name) {
                None
            } else {
                str_field(obj, &["title"])
                    .and_then(sanitize_tool_human_summary)
                    .or_else(|| extract_tool_human_summary(&tool_name, args))
            };
            let target_summary = summarize_tool_target(&tool_name, args, project_root.as_deref())
                .or_else(|| str_field(obj, &["title"]).and_then(summarize_prompt));
            let error_summary = extract_error_text(obj, props);
            if error_summary.is_none() {
                plan_steps_update = extract_plan_steps_update(&tool_name, args);
            }
            EventKind::ToolFinished {
                tool_call_id,
                tool_name,
                target_summary,
                ok: error_summary.is_none(),
                error_summary,
                duration_ms: None,
            }
        }
        // V1: `permission`/`patterns`/`metadata`; V2: `action`/`resources` (no metadata forwarded).
        "permission.asked" | "permission.updated" => {
            let tool_name = props
                .and_then(|p| str_field(p, &["permission", "tool", "type", "toolName", "action"]))
                .map(str::to_string);
            let first_of = |key: &str| {
                props
                    .and_then(|p| p.get(key))
                    .and_then(Value::as_array)
                    .and_then(|a| a.iter().filter_map(Value::as_str).find(|s| !s.trim().is_empty()))
            };
            let message_preview = props
                .and_then(|p| str_field(p, &["title", "message", "pattern"]))
                .or_else(|| first_of("patterns"))
                .or_else(|| first_of("resources").filter(|r| *r != "*"))
                .and_then(summarize_prompt);
            let target_summary = props
                .and_then(|p| p.get("metadata"))
                .and_then(|m| {
                    summarize_approval_target(
                        tool_name.as_deref().unwrap_or("permission"),
                        Some(m),
                        project_root.as_deref(),
                    )
                })
                .or_else(|| first_of("resources").filter(|r| *r != "*").and_then(summarize_prompt));
            EventKind::WaitingForInput {
                reason: WaitReason::Permission,
                message_preview,
                tool_name,
                target_summary,
            }
        }
        "question.asked" => EventKind::WaitingForInput {
            reason: WaitReason::Question,
            message_preview: extract_question_preview(props),
            tool_name: Some("question".to_string()),
            target_summary: None,
        },
        // V2 forms are the question tool (`form.created {form: {id, sessionID, title}}`, sent
        // flattened as `{id, sessionID, title}`); answers are never forwarded.
        "form.created" => EventKind::WaitingForInput {
            reason: WaitReason::Question,
            message_preview: props.and_then(|p| str_field(p, &["title"])).and_then(summarize_prompt),
            tool_name: Some("question".to_string()),
            target_summary: None,
        },
        "permission.replied"
        | "question.replied"
        | "question.rejected"
        | "form.replied"
        | "form.cancelled" => {
            let tool_name = if event_name != "permission.replied" {
                "question"
            } else {
                "permission"
            };
            EventKind::ToolFinished {
                tool_call_id: None,
                tool_name: tool_name.to_string(),
                target_summary: None,
                ok: true,
                error_summary: None,
                duration_ms: None,
            }
        }
        "session.idle" => EventKind::TurnFinished {
            termination_reason: Some("idle".into()),
            error_summary: None,
            outcome_preview: None,
            fully_idle: None,
        },
        // V1 named errors (`packages/schema/src/v1/session.ts`): `{name, data: {message, …}}`.
        "session.error" => {
            let err_obj = props.and_then(|p| p.get("error")).and_then(Value::as_object);
            match err_obj.and_then(|e| str_field(e, &["name"])) {
                // Esc in OpenCode: `halt(AbortError)` → `MessageAbortedError`. A cancel, no alert.
                Some("MessageAbortedError") => EventKind::TurnFinished {
                    termination_reason: Some("user_canceled".into()),
                    error_summary: None,
                    outcome_preview: None,
                    fully_idle: Some(true),
                },
                // V1 `processor.ts` `halt`: with auto-compaction the overflow is published and the
                // turn compacts and goes on; with `compaction.auto === false` the message finishes
                // as an error and the session goes idle at once. Ignored here; the engine turns the
                // idle that follows straight away into an error (`context_overflow_session_key`).
                Some("ContextOverflowError") => return ParseOutcome::Ignored,
                _ => EventKind::TurnFinished {
                    termination_reason: Some("error".into()),
                    error_summary: extract_error_text(obj, props)
                        .or_else(|| Some("OpenCode session error".to_string())),
                    outcome_preview: None,
                    fully_idle: Some(true),
                },
            }
        }
        "session.deleted" => EventKind::SessionEnded {
            reason: Some("deleted".into()),
            error_summary: None,
        },
        // OpenCode V2 (`packages/schema/src/session-event.ts` `Execution`): it emits no
        // `session.idle`/`session.status`, so these are the turn boundaries. Any of them opens the
        // session (the first `session.created` after a location boots can be missed).
        "session.execution.started" => EventKind::TurnStarted {
            prompt_preview: None,
            invocation_num: None,
        },
        "session.execution.succeeded" => EventKind::TurnFinished {
            termination_reason: Some("idle".into()),
            error_summary: None,
            outcome_preview: None,
            fully_idle: None,
        },
        "session.execution.failed" => EventKind::TurnFinished {
            termination_reason: Some("error".into()),
            error_summary: extract_error_text(obj, props)
                .or_else(|| Some("OpenCode session error".to_string())),
            outcome_preview: None,
            fully_idle: Some(true),
        },
        // `reason`: user | superseded (a new prompt replaced the run) | shutdown | inactivity.
        "session.execution.interrupted" => {
            let reason = props.and_then(|p| str_field(p, &["reason"])).unwrap_or("user");
            EventKind::TurnFinished {
                termination_reason: Some(
                    if matches!(reason, "user" | "superseded") {
                        "user_canceled"
                    } else {
                        "system_canceled"
                    }
                    .into(),
                ),
                error_summary: None,
                outcome_preview: None,
                fully_idle: Some(true),
            }
        }
        _ => return ParseOutcome::Ignored,
    };

    let session_key = make_session_key(AgentKind::Opencode, session_id);
    let parent_session_key =
        extract_explicit_parent_key(AgentKind::Opencode, session_id, obj, &envelope.env_hints);
    let subagent_label_hint = if event_name == "session.created" {
        props
            .and_then(|p| p.get("info"))
            .and_then(Value::as_object)
            .and_then(|i| str_field(i, &["title"]))
            // V2 puts the session fields at the top of `data`.
            .or_else(|| props.and_then(|p| str_field(p, &["title"])))
            .and_then(|t| sanitize_subagent_text(t, 48))
    } else {
        None
    };

    ParseOutcome::Parsed(CanonicalEvent {
        id: None,
        seq: 0,
        source: EventSource::Hook,
        session_key,
        agent: AgentKind::Opencode,
        surface: AgentSurface::Cli,
        timestamp_ms: envelope.received_at_ms,
        cwd,
        project_root,
        model,
        kind,
        parent_session_key,
        subagent_label_hint,
        subagent_id: None,
        tool_human_summary,
        plan_steps_update,
    })
}
