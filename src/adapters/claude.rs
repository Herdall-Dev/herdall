use crate::adapters::{
    drop_missing_session, drop_non_object, env_project_root_hint, extract_explicit_parent_key,
    extract_native_subagent_id, str_field, ParseOutcome, TelemetrySessionMeta,
};
use crate::protocol::{
    make_session_key, AgentKind, AgentQuota, ApprovalPosture, AgentSurface, CanonicalEvent, EnvHints, EventKind,
    EventSource, LineTotals, PlanStepsUpdate, PullRequestInfo, QuotaAutoResumeInfo, QuotaWindow,
    RawHookEnvelope, RunNode, WaitReason, QUOTA_WINDOW_SPEND, APPROVAL_POSTURE_EDITS_AUTO, APPROVAL_POSTURE_GATED, APPROVAL_POSTURE_PLAN_ONLY,
    APPROVAL_POSTURE_UNGATED, QUOTA_AUTO_RESUME_DISABLED, QUOTA_AUTO_RESUME_FIRED,
    QUOTA_AUTO_RESUME_STALE,
};
use crate::redact::{
    extract_plan_steps_update, extract_sanitized_step_id, extract_tool_human_summary,
    sanitize_plan_step_text, summarize_approval_target, summarize_error, summarize_outcome,
    summarize_prompt, summarize_tool_target,
};
use crate::usage::{
    build_session_usage, json_as_f64, parse_resets_at_ms, pct_used_to_remaining, usd_to_micros,
};
use serde_json::{Map, Value};

/// The tool that Claude asks the user with.
pub const ASK_TOOL: &str = "AskUserQuestion";

fn detect_surface(hints: &EnvHints) -> AgentSurface {
    let entry_low = hints
        .entrypoint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);
    if let Some(ref low) = entry_low {
        if low.contains("desktop") {
            return AgentSurface::Desktop;
        }
        if low.contains("ide")
            || low.contains("vscode")
            || low.contains("cursor")
            || low.contains("zed")
        {
            return AgentSurface::Ide;
        }
    }
    if let Some(tp) = hints
        .term_program
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let low = tp.to_ascii_lowercase();
        if low.contains("vscode") || low.contains("cursor") || low.contains("zed") {
            return AgentSurface::Ide;
        }
        return AgentSurface::Cli;
    }
    if hints.has_tmux || hints.has_ssh_tty {
        return AgentSurface::Cli;
    }
    if entry_low.as_deref().is_some_and(|low| low.contains("cli")) {
        return AgentSurface::Cli;
    }
    AgentSurface::Unknown
}

fn parse_statusline(obj: &Map<String, Value>, received_at_ms: i64) -> ParseOutcome {
    let session_key = str_field(obj, &["session_id", "sessionId"])
        .map(|id| make_session_key(AgentKind::Claude, id));

    let model = obj
        .get("model")
        .and_then(|m| {
            m.as_str()
                .or_else(|| m.as_object().and_then(|mo| str_field(mo, &["id"])))
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let cw = obj.get("context_window").and_then(Value::as_object);
    // Use ONLY `current_usage` (current prompt context), NEVER cumulative `total_input_tokens`.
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

    let cost_usd_micros = obj
        .get("cost")
        .and_then(Value::as_object)
        .and_then(|c| c.get("total_cost_usd"))
        .and_then(json_as_f64)
        .and_then(usd_to_micros);

    let usage = build_session_usage(
        context_tokens,
        explicit_window,
        explicit_pct,
        model.as_deref(),
        cost_usd_micros,
    );

    let quota = obj
        .get("rate_limits")
        .and_then(Value::as_object)
        .and_then(|rl| {
            let mut windows = Vec::new();
            for (key, label) in [("five_hour", "5h"), ("seven_day", "7d")] {
                if let Some(w) = rl.get(key).and_then(Value::as_object) {
                    if let Some(rem) = w
                        .get("used_percentage")
                        .or_else(|| w.get("used_percent"))
                        .and_then(json_as_f64)
                        .and_then(pct_used_to_remaining)
                    {
                        let resets_at_ms = w.get("resets_at").and_then(parse_resets_at_ms);
                        windows.push(QuotaWindow {
                            label: label.to_string(),
                            remaining_pct: rem,
                            resets_at_ms,
                            period: None,
                        });
                    }
                }
            }
            if let Some(w) = rl.get("spend_limit").and_then(Value::as_object) {
                // `used_percentage` may exceed 100 (overage); `pct_used_to_remaining` clamps.
                if let Some(rem) = w
                    .get("used_percentage")
                    .and_then(json_as_f64)
                    .and_then(pct_used_to_remaining)
                {
                    windows.push(QuotaWindow {
                        label: QUOTA_WINDOW_SPEND.to_string(),
                        remaining_pct: rem,
                        resets_at_ms: w.get("resets_at").and_then(parse_resets_at_ms),
                        period: w
                            .get("period")
                            .and_then(Value::as_str)
                            .filter(|p| matches!(*p, "daily" | "weekly" | "monthly"))
                            .map(str::to_string),
                    });
                }
            }
            (!windows.is_empty()).then_some(AgentQuota {
                agent: AgentKind::Claude,
                windows,
                updated_at_ms: received_at_ms,
            })
        });

    let session_meta = parse_statusline_session_meta(obj);

    if usage.is_none() && quota.is_none() && session_meta.is_empty() {
        return ParseOutcome::Ignored;
    }

    ParseOutcome::Telemetry {
        session_key,
        agent: AgentKind::Claude,
        model,
        usage,
        quota,
        timestamp_ms: received_at_ms,
        waiting_signal: None,
        subagent_hints: Vec::new(),
        session_meta,
    }
}

fn is_open_ended_token(s: &str) -> bool {
    (1..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

/// Re-validates the session facts `emit` projected from the statusLine (the socket is local but
/// the daemon never trusts a payload's shape): title, PR and line totals.
fn parse_statusline_session_meta(obj: &Map<String, Value>) -> TelemetrySessionMeta {
    let agent_title = obj
        .get("session_name")
        .and_then(Value::as_str)
        .and_then(crate::redact::sanitize_agent_title);

    // A missing `pr` key means an older emitter (no information); an explicit null clears.
    let pull_request = obj.get("pr").map(|pr| {
        let pr = pr.as_object()?;
        let number = pr.get("number").and_then(Value::as_u64).filter(|&n| n > 0)?;
        let url = pr
            .get("url")
            .and_then(Value::as_str)
            .filter(|u| {
                u.starts_with("https://")
                    && u.len() <= 512
                    && !u.chars().any(|c| c.is_whitespace() || c.is_control())
            })
            .map(str::to_string);
        let token = |key: &str| {
            pr.get(key)
                .and_then(Value::as_str)
                .filter(|v| is_open_ended_token(v))
                .map(str::to_string)
        };
        Some(PullRequestInfo {
            number,
            url,
            review_state: token("review_state"),
            kind: token("kind"),
        })
    });

    let line_totals = obj.get("cost").and_then(Value::as_object).and_then(|c| {
        let added = c.get("total_lines_added").and_then(Value::as_u64);
        let removed = c.get("total_lines_removed").and_then(Value::as_u64);
        (added.is_some() || removed.is_some()).then(|| LineTotals {
            added: added.unwrap_or(0),
            removed: removed.unwrap_or(0),
        })
    });

    // Claude's statusLine carries no permission mode; its hooks do (`session_approval_posture`).
    TelemetrySessionMeta {
        agent_title,
        pull_request,
        line_totals,
        approval_posture: None,
        mode_field: Default::default(),
    }
}

/// Maps a Claude Code `permission_mode` to the session's approval posture. `None` for a mode
/// Herdall does not know, so the caller keeps the previous posture instead of guessing.
pub fn approval_posture_for_permission_mode(mode: &str) -> Option<ApprovalPosture> {
    let (posture, label) = match mode.trim() {
        "default" => (APPROVAL_POSTURE_GATED, "Approvals on"),
        "acceptEdits" => (APPROVAL_POSTURE_EDITS_AUTO, "Edits auto-approved"),
        "plan" => (APPROVAL_POSTURE_PLAN_ONLY, "Plan mode"),
        // The classifier still sends tools it is unsure about to the permission prompt.
        "auto" => (APPROVAL_POSTURE_GATED, "Auto mode"),
        "dontAsk" | "bypassPermissions" => (APPROVAL_POSTURE_UNGATED, "Approvals off"),
        _ => return None,
    };
    Some(ApprovalPosture {
        posture: posture.to_string(),
        label: label.to_string(),
    })
}

/// The session's approval posture from a Claude hook payload's `permission_mode`. Only
/// main-thread hooks count: a subagent hook (`agent_id`) may run under the subagent's own
/// `permissionMode`, which is not the session's. `SessionStart` carries no `permission_mode`, so
/// the posture fills in from the first prompt or tool event.
pub fn session_approval_posture(payload: &Value) -> Option<ApprovalPosture> {
    let obj = payload.as_object()?;
    if extract_native_subagent_id(obj).is_some() {
        return None;
    }
    str_field(obj, &["permission_mode"]).and_then(approval_posture_for_permission_mode)
}

/// The usage-limit auto-resume notice a Claude `Notification` hook reports, if it is one of the
/// `quota_auto_resume_*` types. `parse` ignores these notifications (they are no wait), so the
/// engine reads them from the raw payload. The payload is undocumented beyond `message`, `title`
/// and `notification_type`, so the notice is stamped with the envelope's receive time.
pub fn quota_auto_resume_notice(envelope: &RawHookEnvelope) -> Option<QuotaAutoResumeInfo> {
    let obj = envelope.payload.as_object()?;
    let event_name =
        str_field(obj, &["hook_event_name", "hookEventName"]).unwrap_or(envelope.event_hint.as_str());
    if event_name != "Notification" {
        return None;
    }
    let state = match str_field(obj, &["notification_type"])? {
        "quota_auto_resume_fired" => QUOTA_AUTO_RESUME_FIRED,
        "quota_auto_resume_stale" => QUOTA_AUTO_RESUME_STALE,
        "quota_auto_resume_disabled" => QUOTA_AUTO_RESUME_DISABLED,
        _ => return None,
    };
    Some(QuotaAutoResumeInfo {
        state: state.to_string(),
        message: str_field(obj, &["message", "title"]).and_then(summarize_prompt),
        at_ms: envelope.received_at_ms,
    })
}

pub fn parse(envelope: &RawHookEnvelope) -> ParseOutcome {
    let Some(obj) = envelope.payload.as_object() else {
        return drop_non_object(envelope);
    };

    let event_name =
        str_field(obj, &["hook_event_name", "hookEventName"]).unwrap_or(envelope.event_hint.as_str());
    if event_name == "StatusLine" {
        return parse_statusline(obj, envelope.received_at_ms);
    }
    let Some(session_id) = str_field(obj, &["session_id", "sessionId"]) else {
        return drop_missing_session(envelope, event_name);
    };

    let cwd = str_field(obj, &["cwd"]).map(str::to_string);
    let project_root = str_field(obj, &["project_root", "workspace_root"])
        .map(str::to_string)
        .or_else(|| env_project_root_hint(&envelope.env_hints, cwd.as_deref()))
        .or_else(|| cwd.clone());
    let model = str_field(obj, &["model"]).map(str::to_string);
    let surface = detect_surface(&envelope.env_hints);
    let mut tool_human_summary = None;
    let mut plan_steps_update = None;

    let kind = match event_name {
        "SessionStart" => EventKind::SessionStarted,
        "UserPromptSubmit" => EventKind::TurnStarted {
            prompt_preview: str_field(obj, &["prompt", "user_prompt"]).and_then(summarize_prompt),
            invocation_num: None,
        },
        "PreToolUse" => {
            let tool_name = str_field(obj, &["tool_name", "toolName"])
                .unwrap_or("unknown_tool")
                .to_string();
            let tool_call_id = str_field(obj, &["tool_use_id", "toolCallId"]).map(str::to_string);
            let tool_input = obj.get("tool_input");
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
            let tool_input = obj.get("tool_input");
            tool_human_summary = extract_tool_human_summary(&tool_name, tool_input);
            plan_steps_update = extract_plan_steps_update(&tool_name, tool_input);
            let target_summary =
                summarize_tool_target(&tool_name, tool_input, project_root.as_deref());
            let duration_ms = obj.get("duration_ms").and_then(Value::as_u64);
            // Never inspect `tool_response` body (Principle #3).
            EventKind::ToolFinished {
                tool_call_id,
                tool_name,
                target_summary,
                ok: true,
                error_summary: None,
                duration_ms,
            }
        }
        "PostToolUseFailure" => {
            let tool_name = str_field(obj, &["tool_name", "toolName"])
                .unwrap_or("unknown_tool")
                .to_string();
            let tool_call_id = str_field(obj, &["tool_use_id", "toolCallId"]).map(str::to_string);
            let tool_input = obj.get("tool_input");
            tool_human_summary = extract_tool_human_summary(&tool_name, tool_input);
            let target_summary =
                summarize_tool_target(&tool_name, tool_input, project_root.as_deref());
            let duration_ms = obj.get("duration_ms").and_then(Value::as_u64);
            let error_summary = str_field(obj, &["error", "message"]).and_then(summarize_error);
            EventKind::ToolFinished {
                tool_call_id,
                tool_name,
                target_summary,
                ok: false,
                error_summary,
                duration_ms,
            }
        }
        "PermissionRequest" => {
            let tool_name = str_field(obj, &["tool_name", "toolName"]).map(str::to_string);
            let target_summary = tool_name.as_deref().and_then(|tn| {
                summarize_approval_target(tn, obj.get("tool_input"), project_root.as_deref())
            });
            // Claude's question to the user is a tool that asks for permission like any other.
            let asks = tool_name.as_deref() == Some(ASK_TOOL);
            let message_preview = if asks {
                let questions = crate::gate::extract_gate_questions(obj.get("tool_input"));
                questions.first().and_then(|first| summarize_prompt(&first.question))
            } else {
                str_field(obj, &["message", "reason"]).and_then(summarize_prompt)
            };
            EventKind::WaitingForInput {
                reason: if asks { WaitReason::Question } else { WaitReason::Permission },
                message_preview,
                tool_name,
                target_summary,
            }
        }
        "Elicitation" => {
            let message_preview =
                str_field(obj, &["message", "prompt", "title"]).and_then(summarize_prompt);
            EventKind::WaitingForInput {
                reason: WaitReason::Question,
                message_preview,
                tool_name: Some("Elicitation".to_string()),
                target_summary: None,
            }
        }
        "Notification" => {
            let ntype = str_field(obj, &["notification_type"]).unwrap_or("");
            let message_preview = str_field(obj, &["message", "title"]).and_then(summarize_prompt);
            let reason = match ntype {
                "permission_prompt" => WaitReason::Permission,
                "elicitation_dialog" => WaitReason::Question,
                // A background / teammate agent is blocked on the user (Claude Code >= 2.1.248).
                // Cleared by the session's next tool, prompt or stop event, or the stale-wait sweep.
                "agent_needs_input" => WaitReason::Question,
                // Never raise false WAIT alerts on idle_prompt, auth_success, or unknown notices.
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
            label: str_field(obj, &["description", "agent_type"]).and_then(summarize_prompt),
        },
        "SubagentStop" => EventKind::SubagentFinished {
            subagent_id: extract_native_subagent_id(obj),
            ok: Some(true),
        },
        "TaskCreated" => {
            // Read ONLY structural fields (`task_id`/`taskId` + `task_subject`/`subject`/`title`);
            // NEVER read free-form `tool_response`.
            if let (Some(id), Some(label)) = (
                extract_sanitized_step_id(obj, &["task_id", "taskId", "id"]),
                str_field(obj, &["task_subject", "subject", "title"])
                    .and_then(sanitize_plan_step_text),
            ) {
                plan_steps_update = Some(PlanStepsUpdate::Upsert(RunNode {
                    id,
                    label,
                    state: "pending".to_string(),
                }));
            }
            EventKind::ActivityPing
        }
        "TaskCompleted" => {
            if let Some(id) = extract_sanitized_step_id(obj, &["task_id", "taskId", "id"]) {
                let label = str_field(obj, &["task_subject", "subject", "title"])
                    .and_then(sanitize_plan_step_text)
                    .unwrap_or_default();
                plan_steps_update = Some(PlanStepsUpdate::Upsert(RunNode {
                    id,
                    label,
                    state: "done".to_string(),
                }));
            }
            EventKind::ActivityPing
        }
        "Stop" => {
            let has_bg_tasks = obj
                .get("background_tasks")
                .and_then(Value::as_array)
                .map(|arr| !arr.is_empty())
                .unwrap_or(false);
            let fully_idle = if has_bg_tasks { Some(false) } else { None };
            let outcome_preview =
                str_field(obj, &["last_assistant_message"]).and_then(summarize_outcome);
            EventKind::TurnFinished {
                termination_reason: str_field(obj, &["stop_reason", "reason"]).map(str::to_string),
                error_summary: str_field(obj, &["error"]).and_then(summarize_error),
                outcome_preview,
                fully_idle,
            }
        }
        // Claude Code >= 2.1.78 sends `StopFailure` INSTEAD of `Stop` when a turn ends on an API
        // error (verified live: a 429 gives `error: "rate_limit"`, a 529 gives `"server_error"`).
        // `last_assistant_message` carries the user-facing error text; it is collapsed,
        // secret-redacted and truncated like every other agent error (`summarize_error`). The normalized `"<error>: <summary>"` string feeds
        // the shared quota classifier, so `rate_limit` reaches Baton Pass like any other 429.
        "StopFailure" => {
            let kind = str_field(obj, &["error"])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("unknown");
            let detail = str_field(obj, &["last_assistant_message", "error_details"])
                .and_then(summarize_error);
            let error_summary = match detail {
                Some(d) => format!("{kind}: {d}"),
                None => kind.to_string(),
            };
            EventKind::TurnFinished {
                termination_reason: Some("stop_failure".to_string()),
                error_summary: Some(error_summary),
                outcome_preview: None,
                fully_idle: Some(true),
            }
        }
        // Claude Code >= 2.1.335 sends `Interrupt` INSTEAD of `Stop` when a turn is interrupted
        // (verified live: Esc gives `source: "user"`, `reason: "stop"`, `via: "terminal"`).
        // A user interrupt reuses the `user_canceled` contract: Idle, no fresh outcome, no push.
        "Interrupt" => {
            let source = str_field(obj, &["source"]).unwrap_or("user");
            EventKind::TurnFinished {
                termination_reason: Some(
                    if source.eq_ignore_ascii_case("user") {
                        "user_canceled"
                    } else {
                        "system_canceled"
                    }
                    .to_string(),
                ),
                error_summary: None,
                outcome_preview: None,
                fully_idle: Some(true),
            }
        }
        "SessionEnd" => EventKind::SessionEnded {
            reason: str_field(obj, &["reason"]).map(str::to_string),
            error_summary: None,
        },
        _ => return ParseOutcome::Ignored,
    };

    let parent_session_key =
        extract_explicit_parent_key(AgentKind::Claude, session_id, obj, &envelope.env_hints);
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
        session_key: make_session_key(AgentKind::Claude, session_id),
        agent: AgentKind::Claude,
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn posture(mode: &str) -> Option<(String, String)> {
        approval_posture_for_permission_mode(mode).map(|p| (p.posture, p.label))
    }

    #[test]
    fn maps_every_claude_permission_mode_to_a_posture() {
        let pair = |p: &str, l: &str| Some((p.to_string(), l.to_string()));
        assert_eq!(posture("default"), pair("gated", "Approvals on"));
        assert_eq!(posture("acceptEdits"), pair("edits_auto", "Edits auto-approved"));
        assert_eq!(posture("plan"), pair("plan_only", "Plan mode"));
        assert_eq!(posture("auto"), pair("gated", "Auto mode"));
        assert_eq!(posture("dontAsk"), pair("ungated", "Approvals off"));
        assert_eq!(posture("bypassPermissions"), pair("ungated", "Approvals off"));
        // Unknown or empty modes keep the previous posture.
        assert_eq!(posture("delegate"), None);
        assert_eq!(posture(""), None);
        assert_eq!(posture("BypassPermissions"), None);
    }

    fn notification_env(payload: Value) -> RawHookEnvelope {
        RawHookEnvelope {
            agent: AgentKind::Claude,
            event_hint: "Notification".into(),
            received_at_ms: 1_700_000_000_000,
            parent_pid: None,
            env_hints: EnvHints::default(),
            payload,
            usage_hint: None,
            outcome_detail: None,
            turn_end_hint: None,
            gate_lease: false,
        }
    }

    #[test]
    fn reads_each_quota_auto_resume_notification_state() {
        for (ntype, state) in [
            ("quota_auto_resume_fired", "fired"),
            ("quota_auto_resume_stale", "stale"),
            ("quota_auto_resume_disabled", "disabled"),
        ] {
            let env = notification_env(json!({
                "session_id": "s",
                "hook_event_name": "Notification",
                "notification_type": ntype,
                "message": "  Resumed   after the usage limit.  "
            }));
            let notice = quota_auto_resume_notice(&env).unwrap_or_else(|| panic!("{ntype}"));
            assert_eq!(notice.state, state, "{ntype}");
            assert_eq!(notice.message.as_deref(), Some("Resumed after the usage limit."));
            assert_eq!(notice.at_ms, 1_700_000_000_000);
            // The adapter itself still raises no event (no wait, no push).
            assert!(matches!(parse(&env), ParseOutcome::Ignored), "{ntype}");
        }
    }

    #[test]
    fn quota_auto_resume_message_is_redacted_and_optional() {
        let secret = "Bearer abcdefghijklmnopqrstuvwxyz0123456789";
        let env = notification_env(json!({
            "session_id": "s",
            "hook_event_name": "Notification",
            "notification_type": "quota_auto_resume_fired",
            "message": format!("Resumed with {secret}")
        }));
        let message = quota_auto_resume_notice(&env).unwrap().message.unwrap();
        assert!(!message.contains("abcdefghijklmnopqrstuvwxyz0123456789"), "{message}");
        assert!(message.contains("[REDACTED]"), "{message}");

        // `title` stands in for a missing message; a blank or absent text is no message.
        let titled = notification_env(json!({
            "session_id": "s", "hook_event_name": "Notification",
            "notification_type": "quota_auto_resume_stale", "title": "Auto-resume skipped"
        }));
        assert_eq!(
            quota_auto_resume_notice(&titled).unwrap().message.as_deref(),
            Some("Auto-resume skipped")
        );
        let bare = notification_env(json!({
            "session_id": "s", "hook_event_name": "Notification",
            "notification_type": "quota_auto_resume_disabled", "message": "   "
        }));
        let notice = quota_auto_resume_notice(&bare).unwrap();
        assert_eq!((notice.state.as_str(), notice.message), ("disabled", None));
    }

    #[test]
    fn other_notifications_and_events_are_no_quota_notice() {
        for ntype in [
            "idle_prompt",
            "permission_prompt",
            "agent_needs_input",
            "auth_success",
            "quota_auto_resume_armed",
            "",
        ] {
            let env = notification_env(json!({
                "session_id": "s", "hook_event_name": "Notification",
                "notification_type": ntype, "message": "hello"
            }));
            assert_eq!(quota_auto_resume_notice(&env), None, "{ntype:?}");
        }
        // The notification type only counts on a Notification hook.
        let mut stop = notification_env(json!({
            "session_id": "s", "hook_event_name": "Stop",
            "notification_type": "quota_auto_resume_fired"
        }));
        stop.event_hint = "Stop".into();
        assert_eq!(quota_auto_resume_notice(&stop), None);
        assert_eq!(quota_auto_resume_notice(&notification_env(json!("x"))), None);
    }

    #[test]
    fn session_posture_reads_only_main_thread_hooks() {
        let main = json!({"session_id":"s","hook_event_name":"PreToolUse","permission_mode":"acceptEdits"});
        assert_eq!(
            session_approval_posture(&main).map(|p| p.posture),
            Some("edits_auto".to_string())
        );
        let sub = json!({"session_id":"s","hook_event_name":"PreToolUse","agent_id":"a1","permission_mode":"bypassPermissions"});
        assert_eq!(session_approval_posture(&sub), None);
        let start = json!({"session_id":"s","hook_event_name":"SessionStart","source":"startup"});
        assert_eq!(session_approval_posture(&start), None);
        assert_eq!(session_approval_posture(&json!({"permission_mode": 3})), None);
        assert_eq!(session_approval_posture(&json!("default")), None);
    }
}
