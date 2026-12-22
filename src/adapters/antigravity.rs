use crate::adapters::claude::approval_posture_for_permission_mode;
use crate::adapters::{
    drop_missing_session, drop_non_object, env_project_root_hint, extract_explicit_parent_key,
    str_field, OptionalModeField, ParseOutcome, TelemetrySessionMeta, TelemetrySubagentHint,
    TelemetryWaitingSignal,
};
use crate::protocol::{
    make_session_key, AgentKind, AgentQuota, AgentSurface, ApprovalPosture, CanonicalEvent,
    EventKind, EventSource, QuotaWindow, RawHookEnvelope, SubagentStatus, WaitReason,
};
use crate::redact::{
    extract_plan_steps_update, extract_tool_human_summary, redact_secrets, sanitize_subagent_text,
    summarize_error, summarize_prompt, summarize_tool_target, truncate_utf8, MAX_TARGET_CHARS,
};
use crate::usage::{build_session_usage, json_as_f64, parse_resets_at_ms};
use serde_json::{Map, Value};

fn detect_surface(transcript_path: Option<&str>) -> AgentSurface {
    match transcript_path {
        Some(p) if p.contains("/antigravity-cli/") => AgentSurface::Cli,
        Some(p) if p.contains("/antigravity-ide/") => AgentSurface::Ide,
        Some(p) if p.contains("/antigravity/") => AgentSurface::Desktop,
        _ => AgentSurface::Unknown,
    }
}

fn extract_ask_question_preview(args: Option<&Value>) -> Option<String> {
    let obj = args?.as_object()?;
    if let Some(q) = obj
        .get("questions")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(Value::as_object)
        .and_then(|item| str_field(item, &["question", "prompt", "text"]))
    {
        return summarize_prompt(q);
    }
    str_field(obj, &["question", "prompt", "message"]).and_then(summarize_prompt)
}

fn prefers_3p_quota_group(model: Option<&str>) -> bool {
    let Some(m) = model else {
        return false;
    };
    let low = m.to_ascii_lowercase();
    low.contains("claude")
        || low.contains("gpt")
        || low.contains("sonnet")
        || low.contains("opus")
        || low.contains("haiku")
        || low.starts_with("o1")
        || low.starts_with("o3")
        || low.starts_with("o4")
}

fn extract_antigravity_quota_window(
    b_obj: &Map<String, Value>,
    label: &str,
    received_at_ms: i64,
) -> Option<QuotaWindow> {
    if b_obj.get("disabled").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let frac = b_obj
        .get("remaining_fraction")
        .and_then(json_as_f64)
        .filter(|f| (0.0..=1.0).contains(f))?;
    let remaining_pct = (frac * 100.0).round().clamp(0.0, 100.0) as u8;
    let resets_at_ms = b_obj
        .get("reset_time_ms")
        .or_else(|| b_obj.get("reset_time"))
        .and_then(parse_resets_at_ms)
        .or_else(|| {
            b_obj
                .get("reset_in_seconds")
                .and_then(|v| {
                    v.as_i64()
                        .or_else(|| v.as_u64().and_then(|u| i64::try_from(u).ok()))
                })
                .filter(|&s| s > 0)
                .and_then(|s| received_at_ms.checked_add(s.saturating_mul(1_000)))
        });
    Some(QuotaWindow {
        label: label.to_string(),
        remaining_pct,
        resets_at_ms,
        period: None,
    })
}

fn parse_antigravity_quota(
    quota_obj: &Map<String, Value>,
    model: Option<&str>,
    received_at_ms: i64,
) -> Option<AgentQuota> {
    let preferred_prefix = if prefers_3p_quota_group(model) {
        "3p-"
    } else {
        "gemini-"
    };

    let pick_window = |exact_suffix: &str, fallback_pred: fn(&str) -> bool, label: &str| {
        let preferred_key = format!("{preferred_prefix}{exact_suffix}");
        if let Some(win) = quota_obj
            .get(&preferred_key)
            .and_then(Value::as_object)
            .and_then(|b| extract_antigravity_quota_window(b, label, received_at_ms))
        {
            return Some(win);
        }
        quota_obj
            .iter()
            .filter(|(k, _)| fallback_pred(&k.to_ascii_lowercase()))
            .filter_map(|(_, v)| {
                v.as_object()
                    .and_then(|b| extract_antigravity_quota_window(b, label, received_at_ms))
            })
            .min_by_key(|w| w.remaining_pct)
    };

    let mut windows = Vec::new();
    if let Some(w5) = pick_window("5h", |k| k == "5h" || k.ends_with("-5h") || k.ends_with("_5h"), "5h") {
        windows.push(w5);
    }
    if let Some(w7) = pick_window(
        "weekly",
        |k| k.contains("week") || k.ends_with("-7d") || k == "7d",
        "7d",
    ) {
        windows.push(w7);
    }

    (!windows.is_empty()).then_some(AgentQuota {
        agent: AgentKind::Antigravity,
        windows,
        updated_at_ms: received_at_ms,
    })
}

/// The approval posture of an Antigravity `cycle_mode` token, as `emit` forwards it
/// (`accept-edits` | `auto` | `plan`, or `other` for a mode Herdall does not know, which maps to
/// `None` and keeps the previous posture).
fn cycle_mode_posture(token: &str) -> Option<ApprovalPosture> {
    match token {
        "accept-edits" => approval_posture_for_permission_mode("acceptEdits"),
        // Antigravity's auto mode still asks before the tools its policy does not allow.
        "auto" => approval_posture_for_permission_mode("auto"),
        "plan" => approval_posture_for_permission_mode("plan"),
        _ => None,
    }
}

/// The statusLine's `cycle_mode` (the Shift+Tab mode, omitted in the default mode) as session
/// meta. An absent key means the default mode only for a session that has sent the key before
/// (older Antigravity builds never send it); the engine applies that rule.
fn cycle_mode_session_meta(obj: &Map<String, Value>) -> TelemetrySessionMeta {
    let (approval_posture, mode_field) = match obj.get("cycle_mode") {
        Some(v) => (
            v.as_str().and_then(cycle_mode_posture),
            OptionalModeField::Present,
        ),
        None => (
            approval_posture_for_permission_mode("default"),
            OptionalModeField::Absent,
        ),
    };
    TelemetrySessionMeta {
        approval_posture,
        mode_field,
        ..Default::default()
    }
}

fn parse_statusline(obj: &Map<String, Value>, received_at_ms: i64) -> ParseOutcome {
    let session_key = str_field(obj, &["conversationId", "conversation_id", "sessionId", "session_id"])
        .map(|id| make_session_key(AgentKind::Antigravity, id));

    let model = obj
        .get("model")
        .and_then(|m| {
            m.as_str().or_else(|| {
                m.as_object()
                    .and_then(|mo| str_field(mo, &["id", "display_name"]))
            })
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let cw = obj.get("context_window").and_then(Value::as_object);
    let context_tokens = cw
        .and_then(|c| c.get("current_usage"))
        .and_then(Value::as_object)
        .and_then(|cu| {
            let input = cu.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
            let cache_create = cu
                .get("cache_creation_input_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let cache_read = cu
                .get("cache_read_input_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let total = input.saturating_add(cache_create).saturating_add(cache_read);
            (total > 0).then_some(total)
        });
    let explicit_window = cw
        .and_then(|c| c.get("context_window_size"))
        .and_then(Value::as_u64)
        .filter(|&w| w > 0);
    let explicit_pct = cw
        .and_then(|c| c.get("used_percentage"))
        .and_then(json_as_f64)
        .map(|f| f.clamp(0.0, 100.0).round() as u8);

    let usage = build_session_usage(
        context_tokens,
        explicit_window,
        explicit_pct,
        model.as_deref(),
        None,
    );

    let quota = obj
        .get("quota")
        .and_then(Value::as_object)
        .and_then(|q| parse_antigravity_quota(q, model.as_deref(), received_at_ms));

    let tool_confirm = obj
        .get("tool_confirmation_pending")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let agent_state = str_field(obj, &["agent_state"]).map(str::to_ascii_lowercase);
    let waiting_signal = if tool_confirm {
        Some(TelemetryWaitingSignal::Waiting {
            reason: WaitReason::Permission,
            message_preview: Some("Tool approval needed in Antigravity CLI".to_string()),
            tool_name: None,
            target_summary: None,
        })
    } else if agent_state.as_deref() == Some("reviewing") {
        Some(TelemetryWaitingSignal::Waiting {
            reason: WaitReason::Question,
            message_preview: Some("Waiting for your review".to_string()),
            tool_name: None,
            target_summary: None,
        })
    } else if matches!(agent_state.as_deref(), Some("working" | "tool_use")) {
        Some(TelemetryWaitingSignal::ClearIfTelemetryWait)
    } else if agent_state.as_deref() == Some("idle") {
        Some(TelemetryWaitingSignal::ClearIfTelemetryWaitToIdle)
    } else {
        None
    };

    let mut subagent_hints = Vec::new();
    if let Some(subs) = obj.get("subagents").and_then(Value::as_array) {
        for s in subs.iter().take(16) {
            let Some(so) = s.as_object() else {
                continue;
            };
            let id = ["id", "conversation_id", "conversationId"]
                .into_iter()
                .find_map(|k| {
                    so.get(k)
                        .and_then(Value::as_str)
                        .and_then(|raw| sanitize_subagent_text(raw, 128))
                });
            let label = ["role", "label", "name"]
                .into_iter()
                .find_map(|k| {
                    so.get(k)
                        .and_then(Value::as_str)
                        .and_then(|raw| sanitize_subagent_text(raw, 64))
                })
                .or_else(|| id.is_some().then(|| "Subagent".to_string()));
            let Some(label) = label else {
                continue;
            };
            let status = match str_field(so, &["status"])
                .map(str::to_ascii_lowercase)
                .as_deref()
            {
                Some("completed" | "done" | "finished" | "stopped" | "idle") => {
                    SubagentStatus::Done
                }
                Some("waiting" | "waiting_input" | "blocked" | "reviewing") => {
                    SubagentStatus::Waiting
                }
                Some("error" | "failed" | "aborted" | "cancelled" | "canceled") => {
                    SubagentStatus::Error
                }
                _ => SubagentStatus::Running,
            };
            subagent_hints.push(TelemetrySubagentHint { id, label, status });
        }
    }

    let mut session_meta = cycle_mode_session_meta(obj);
    // The agent's own title; `emit` already redacted it, and the daemon re-validates it.
    session_meta.agent_title = obj
        .get("conversation_title")
        .and_then(Value::as_str)
        .and_then(crate::redact::sanitize_agent_title);
    if usage.is_none()
        && quota.is_none()
        && waiting_signal.is_none()
        && subagent_hints.is_empty()
        && session_meta.mode_field != OptionalModeField::Present
        && session_meta.agent_title.is_none()
    {
        return ParseOutcome::Ignored;
    }

    ParseOutcome::Telemetry {
        session_key,
        agent: AgentKind::Antigravity,
        model,
        usage,
        quota,
        timestamp_ms: received_at_ms,
        waiting_signal,
        subagent_hints,
        session_meta,
    }
}

pub fn parse(envelope: &RawHookEnvelope) -> ParseOutcome {
    let Some(obj) = envelope.payload.as_object() else {
        return drop_non_object(envelope);
    };

    let event_name =
        str_field(obj, &["hookEventName", "hook_event_name"]).unwrap_or(envelope.event_hint.as_str());
    if event_name == "StatusLine" {
        return parse_statusline(obj, envelope.received_at_ms);
    }
    let Some(session_id) = str_field(obj, &["conversationId", "sessionId"]) else {
        return drop_missing_session(envelope, event_name);
    };

    let cwd = str_field(obj, &["cwd"]).map(str::to_string);
    let project_root = obj
        .get("workspacePaths")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| env_project_root_hint(&envelope.env_hints, cwd.as_deref()))
        .or_else(|| cwd.clone());

    // Used transiently for surface detection only; never stored or exposed over HTTP/SSE.
    let surface = detect_surface(str_field(obj, &["transcriptPath"]));
    let model = str_field(obj, &["modelName", "model"]).map(str::to_string);
    let mut tool_human_summary = None;
    let mut plan_steps_update = None;

    let kind = match event_name {
        "SessionStart" => EventKind::SessionStarted,
        "PreInvocation" => {
            let prompt_preview = str_field(obj, &["lastUserInput"]).and_then(summarize_prompt);
            let invocation_num = obj
                .get("invocationNum")
                .and_then(Value::as_u64)
                .map(|n| n as u32);
            EventKind::TurnStarted {
                prompt_preview,
                invocation_num,
            }
        }
        "PreToolUse" => {
            let tc = obj.get("toolCall").and_then(Value::as_object);
            let tool_name = tc
                .and_then(|t| str_field(t, &["name"]))
                .unwrap_or("");
            if tool_name.is_empty() {
                return ParseOutcome::Ignored;
            }
            let args = tc.and_then(|t| {
                t.get("args")
                    .or_else(|| t.get("arguments"))
                    .or_else(|| t.get("input"))
            });
            if tool_name == "ask_question" {
                let message_preview = extract_ask_question_preview(args);
                EventKind::WaitingForInput {
                    reason: WaitReason::Question,
                    message_preview,
                    tool_name: Some("ask_question".to_string()),
                    target_summary: None,
                }
            } else {
                let tool_call_id = tc.and_then(|t| str_field(t, &["id"])).map(str::to_string);
                tool_human_summary = extract_tool_human_summary(tool_name, args);
                let target_summary =
                    summarize_tool_target(tool_name, args, project_root.as_deref()).or_else(|| {
                        args.and_then(Value::as_object)
                            .and_then(|m| str_field(m, &["toolSummary"]))
                            .map(|s| truncate_utf8(&redact_secrets(s), MAX_TARGET_CHARS))
                    });
                EventKind::ToolStarted {
                    tool_call_id,
                    tool_name: tool_name.to_string(),
                    target_summary,
                }
            }
        }
        "PostToolUse" => {
            let tc = obj.get("toolCall").and_then(Value::as_object);
            let tool_name = tc
                .and_then(|t| str_field(t, &["name"]))
                .unwrap_or("unknown_tool")
                .to_string();
            let tool_call_id = tc.and_then(|t| str_field(t, &["id"])).map(str::to_string);
            let args = tc.and_then(|t| t.get("args").or_else(|| t.get("arguments")));
            tool_human_summary = extract_tool_human_summary(&tool_name, args);
            let target_summary = summarize_tool_target(&tool_name, args, project_root.as_deref())
                .or_else(|| {
                    args.and_then(Value::as_object)
                        .and_then(|m| str_field(m, &["toolSummary"]))
                        .map(|s| truncate_utf8(&redact_secrets(s), MAX_TARGET_CHARS))
                });
            // Never inspect `result` body (Principle #3).
            let error_summary = str_field(obj, &["error"]).and_then(summarize_error);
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
        "PostInvocation" => EventKind::ActivityPing,
        "Stop" => {
            let termination_reason = str_field(obj, &["terminationReason"]).map(str::to_string);
            let error_summary = str_field(obj, &["error"]).and_then(summarize_error);
            let fully_idle = obj.get("fullyIdle").and_then(Value::as_bool);
            EventKind::TurnFinished {
                termination_reason,
                error_summary,
                outcome_preview: None,
                fully_idle,
            }
        }
        _ => return ParseOutcome::Ignored,
    };

    let session_key = make_session_key(AgentKind::Antigravity, session_id);
    let parent_session_key =
        extract_explicit_parent_key(AgentKind::Antigravity, session_id, obj, &envelope.env_hints);

    ParseOutcome::Parsed(CanonicalEvent {
        id: None,
        seq: 0,
        source: EventSource::Hook,
        session_key,
        agent: AgentKind::Antigravity,
        surface,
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
