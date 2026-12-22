use crate::adapters::{
    env_project_root_hint, normalize_parent_key_candidate, str_field, PARENT_KEY_FIELDS,
};
use crate::gate::{GateDecision, GateWireReply};
use crate::protocol::{
    make_session_key, AgentKind, AgentSurface, CanonicalEvent, EnvHints, EventKind, EventSource,
};
use crate::redact::{
    extract_acp_plan_steps_update, extract_plan_steps_update, redact_secrets,
    sanitize_tool_human_summary, truncate_utf8,
};
use serde_json::{json, Map, Value};

fn extract_acp_parent_key(
    self_key: &str,
    obj: &Map<String, Value>,
    params: Option<&Map<String, Value>>,
    env_hints: &EnvHints,
) -> Option<String> {
    if let Some(p) = params {
        for key in PARENT_KEY_FIELDS {
            if let Some(raw) = p.get(*key).and_then(Value::as_str) {
                if let Some(pk) = normalize_parent_key_candidate(
                    AgentKind::Custom,
                    self_key,
                    raw,
                    false,
                    Some("acp-"),
                ) {
                    return Some(pk);
                }
            }
        }
    }
    for key in PARENT_KEY_FIELDS {
        if let Some(raw) = obj.get(*key).and_then(Value::as_str) {
            if let Some(pk) = normalize_parent_key_candidate(
                AgentKind::Custom,
                self_key,
                raw,
                false,
                Some("acp-"),
            ) {
                return Some(pk);
            }
        }
    }
    if let Some(raw) = env_hints.parent_session_key.as_deref() {
        if let Some(pk) =
            normalize_parent_key_candidate(AgentKind::Custom, self_key, raw, true, None)
        {
            return Some(pk);
        }
    }
    None
}

/// Parsed outcome of a single Agent Client Protocol (ACP) JSON-RPC 2.0 message.
#[derive(Debug, Clone, PartialEq)]
pub enum AcpParsedFrame {
    Telemetry(Box<CanonicalEvent>),
    PermissionRequest {
        rpc_id: Value,
        session_id: String,
        tool_name: String,
        tool_input: Value,
        cwd: Option<String>,
    },
    Ignored,
}

/// Parses an Agent Client Protocol (ACP) JSON-RPC 2.0 line into either a canonical Herdall
/// telemetry event or an interactive `session/request_permission` gate request.
pub fn parse_acp_jsonrpc_line(line: &str, now_ms: i64) -> AcpParsedFrame {
    let Ok(val) = serde_json::from_str::<Value>(line.trim()) else {
        return AcpParsedFrame::Ignored;
    };
    parse_acp_value(&val, now_ms, &EnvHints::default())
}

fn parse_acp_value(val: &Value, now_ms: i64, env_hints: &EnvHints) -> AcpParsedFrame {
    let Some(obj) = val.as_object() else {
        return AcpParsedFrame::Ignored;
    };
    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        return AcpParsedFrame::Ignored;
    };
    let params = obj.get("params").and_then(Value::as_object);
    let session_id = params
        .and_then(|p| p.get("sessionId").or_else(|| p.get("session_id")))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("acp-default")
        .to_string();
    let cwd = params
        .and_then(|p| p.get("cwd"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let project_root = params
        .and_then(|p| str_field(p, &["project_root", "workspace_root"]))
        .map(str::to_string)
        .or_else(|| env_project_root_hint(env_hints, cwd.as_deref()))
        .or_else(|| cwd.clone());

    if method == "session/request_permission" {
        let Some(rpc_id) = obj.get("id").cloned() else {
            return AcpParsedFrame::Ignored;
        };
        let tool_call = params
            .and_then(|p| p.get("toolCall").or_else(|| p.get("tool_call")))
            .and_then(Value::as_object);
        let tool_name = tool_call
            .and_then(|tc| tc.get("title").or_else(|| tc.get("kind")).or_else(|| tc.get("name")))
            .and_then(Value::as_str)
            .unwrap_or("ACP Tool")
            .to_string();
        let tool_input = tool_call
            .and_then(|tc| tc.get("rawInput").or_else(|| tc.get("input")))
            .cloned()
            .unwrap_or_else(|| {
                json!({
                    "command": tool_name,
                })
            });
        return AcpParsedFrame::PermissionRequest {
            rpc_id,
            session_id,
            tool_name,
            tool_input,
            cwd,
        };
    }

    let mut tool_human_summary = None;
    let mut plan_steps_update = None;
    let kind = match method {
        "session/new" => EventKind::SessionStarted,
        "session/prompt" => {
            let preview = params
                .and_then(|p| p.get("prompt"))
                .and_then(|v| {
                    v.as_str().or_else(|| {
                        v.as_array()
                            .and_then(|a| a.first())
                            .and_then(|item| item.get("text"))
                            .and_then(Value::as_str)
                    })
                })
                .map(|s| truncate_utf8(&redact_secrets(s.trim()), 160));
            EventKind::TurnStarted {
                prompt_preview: preview,
                invocation_num: None,
            }
        }
        "session/update" => {
            let update = params
                .and_then(|p| p.get("update"))
                .and_then(Value::as_object);
            let update_type = update
                .and_then(|u| u.get("sessionUpdate").or_else(|| u.get("type")))
                .and_then(Value::as_str)
                .unwrap_or("");
            match update_type {
                "tool_call" => {
                    let tool_call_id = update
                        .and_then(|u| u.get("toolCallId"))
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    let title = update
                        .and_then(|u| u.get("title"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    tool_human_summary = title.and_then(sanitize_tool_human_summary);
                    let tool_name = title
                        .or_else(|| update.and_then(|u| u.get("kind")).and_then(Value::as_str))
                        .unwrap_or("Tool")
                        .to_string();
                    let raw_input = update.and_then(|u| u.get("rawInput").or_else(|| u.get("input")));
                    plan_steps_update = extract_plan_steps_update(&tool_name, raw_input);
                    EventKind::ToolStarted {
                        tool_call_id,
                        tool_name,
                        target_summary: None,
                    }
                }
                "tool_call_update" => {
                    let status = update
                        .and_then(|u| u.get("status"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if matches!(status, "completed" | "failed") {
                        let tool_call_id = update
                            .and_then(|u| u.get("toolCallId"))
                            .and_then(Value::as_str)
                            .map(str::to_string);
                        let title = update
                            .and_then(|u| u.get("title"))
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty());
                        tool_human_summary = title.and_then(sanitize_tool_human_summary);
                        let tool_name = title.unwrap_or("Tool").to_string();
                        if status == "completed" {
                            let raw_input =
                                update.and_then(|u| u.get("rawInput").or_else(|| u.get("input")));
                            plan_steps_update = extract_plan_steps_update(&tool_name, raw_input);
                        }
                        EventKind::ToolFinished {
                            tool_call_id,
                            tool_name,
                            target_summary: None,
                            ok: status == "completed",
                            error_summary: if status == "failed" {
                                Some("ACP tool failed".to_string())
                            } else {
                                None
                            },
                            duration_ms: None,
                        }
                    } else {
                        return AcpParsedFrame::Ignored;
                    }
                }
                "plan" => {
                    plan_steps_update = update.and_then(extract_acp_plan_steps_update);
                    if plan_steps_update.is_none() {
                        return AcpParsedFrame::Ignored;
                    }
                    EventKind::ActivityPing
                }
                "agent_message_chunk" => {
                    // Streaming text chunks keep the session alive without prematurely ending the turn.
                    EventKind::ActivityPing
                }
                "turn_finished" | "turn_complete" | "prompt_complete" => {
                    let text = update
                        .and_then(|u| u.get("content"))
                        .and_then(|c| c.get("text"))
                        .or_else(|| update.and_then(|u| u.get("summary")))
                        .and_then(Value::as_str)
                        .map(|s| truncate_utf8(&redact_secrets(s.trim()), 200));
                    let stop_reason = update
                        .and_then(|u| u.get("stopReason").or_else(|| u.get("reason")))
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    EventKind::TurnFinished {
                        termination_reason: stop_reason,
                        error_summary: None,
                        outcome_preview: text,
                        fully_idle: Some(true),
                    }
                }
                _ => return AcpParsedFrame::Ignored,
            }
        }
        "session/end" | "session/cancel" => EventKind::SessionEnded {
            reason: Some(method.to_string()),
            error_summary: None,
        },
        _ => return AcpParsedFrame::Ignored,
    };

    let acp_sid = format!("acp-{session_id}");
    let session_key = make_session_key(AgentKind::Custom, &acp_sid);
    let parent_session_key = extract_acp_parent_key(&session_key, obj, params, env_hints);
    AcpParsedFrame::Telemetry(Box::new(CanonicalEvent {
        id: None,
        seq: 0,
        source: EventSource::Hook,
        session_key,
        agent: AgentKind::Custom,
        surface: AgentSurface::Ide,
        timestamp_ms: now_ms,
        cwd,
        project_root,
        model: None,
        kind,
        parent_session_key,
        subagent_label_hint: None,
        subagent_id: None,
        tool_human_summary,
        plan_steps_update,
    }))
}

/// Parses an ACP `RawHookEnvelope` sent over UDS by `herdall acp` (`agent: custom`).
/// Non-ACP custom payloads are ignored cleanly so custom `/v1/runs` behavior is unaffected.
pub fn parse_envelope(envelope: &crate::protocol::RawHookEnvelope) -> crate::adapters::ParseOutcome {
    let Some(obj) = envelope.payload.as_object() else {
        return crate::adapters::ParseOutcome::Ignored;
    };
    if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return crate::adapters::ParseOutcome::Ignored;
    }
    let params = obj.get("params").and_then(Value::as_object);
    match parse_acp_value(&envelope.payload, envelope.received_at_ms, &envelope.env_hints) {
        AcpParsedFrame::Telemetry(ev) => crate::adapters::ParseOutcome::Parsed(*ev),
        AcpParsedFrame::PermissionRequest {
            session_id,
            tool_name,
            tool_input,
            cwd,
            ..
        } => {
            let acp_sid = format!("acp-{session_id}");
            let session_key = make_session_key(AgentKind::Custom, &acp_sid);
            let project_root = params
                .and_then(|p| str_field(p, &["project_root", "workspace_root"]))
                .map(str::to_string)
                .or_else(|| env_project_root_hint(&envelope.env_hints, cwd.as_deref()))
                .or_else(|| cwd.clone());
            let target_summary = crate::redact::summarize_approval_target(
                &tool_name,
                Some(&tool_input),
                project_root.as_deref(),
            );
            let parent_session_key =
                extract_acp_parent_key(&session_key, obj, params, &envelope.env_hints);
            crate::adapters::ParseOutcome::Parsed(CanonicalEvent {
                id: None,
                seq: 0,
                source: EventSource::Hook,
                session_key,
                agent: AgentKind::Custom,
                surface: AgentSurface::Ide,
                timestamp_ms: envelope.received_at_ms,
                cwd,
                project_root,
                model: None,
                kind: EventKind::WaitingForInput {
                    reason: crate::protocol::WaitReason::Permission,
                    message_preview: Some(format!("Approve {tool_name}?")),
                    tool_name: Some(tool_name),
                    target_summary,
                },
                parent_session_key,
                subagent_label_hint: None,
                subagent_id: None,
                tool_human_summary: None,
                plan_steps_update: None,
            })
        }
        AcpParsedFrame::Ignored => crate::adapters::ParseOutcome::Ignored,
    }
}

/// Formats a Herdall `GateWireReply` back into an ACP JSON-RPC 2.0 `session/request_permission` response.
pub fn format_acp_permission_response(rpc_id: Value, reply: &GateWireReply) -> Value {
    let outcome = match reply.decision {
        GateDecision::Allow => json!({
            "outcome": "selected",
            "optionId": "allow_once",
        }),
        GateDecision::Deny => json!({
            "outcome": "selected",
            "optionId": "reject_once",
            "reason": reply.reason,
        }),
        GateDecision::Defer => json!({
            "outcome": "cancelled",
        }),
    };
    json!({
        "jsonrpc": "2.0",
        "id": rpc_id,
        "result": {
            "outcome": outcome,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_acp_session_updates_and_bridges_request_permission() {
        let now = 1_800_000_000_000i64;
        let line_new = r#"{"jsonrpc":"2.0","method":"session/new","params":{"sessionId":"zed-1","cwd":"/repo/app"}}"#;
        match parse_acp_jsonrpc_line(line_new, now) {
            AcpParsedFrame::Telemetry(ev) => {
                assert_eq!(ev.session_key, "custom:acp-zed-1");
                assert_eq!(ev.kind, EventKind::SessionStarted);
            }
            other => panic!("expected Telemetry, got {other:?}"),
        }

        let line_tool = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"zed-1","update":{"sessionUpdate":"tool_call","toolCallId":"tc-9","title":"cargo test"}}}"#;
        match parse_acp_jsonrpc_line(line_tool, now + 10) {
            AcpParsedFrame::Telemetry(ev) => match ev.kind {
                EventKind::ToolStarted { tool_name, .. } => assert_eq!(tool_name, "cargo test"),
                other => panic!("expected ToolStarted, got {other:?}"),
            },
            other => panic!("expected Telemetry, got {other:?}"),
        }

        let line_perm = r#"{"jsonrpc":"2.0","id":42,"method":"session/request_permission","params":{"sessionId":"zed-1","toolCall":{"title":"Bash","rawInput":{"command":"cargo clippy"}}}}"#;
        match parse_acp_jsonrpc_line(line_perm, now + 20) {
            AcpParsedFrame::PermissionRequest {
                rpc_id,
                session_id,
                tool_name,
                ..
            } => {
                assert_eq!(rpc_id, json!(42));
                assert_eq!(session_id, "zed-1");
                assert_eq!(tool_name, "Bash");
                let resp = format_acp_permission_response(rpc_id, &GateWireReply::allow());
                assert_eq!(resp["id"], json!(42));
                assert_eq!(resp["result"]["outcome"]["optionId"], "allow_once");
            }
            other => panic!("expected PermissionRequest, got {other:?}"),
        }
    }
}
