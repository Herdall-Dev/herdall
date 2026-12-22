use crate::adapters::{
    drop_missing_session, drop_non_object, env_project_root_hint, extract_explicit_parent_key,
    str_field, ParseOutcome,
};
use crate::protocol::{
    make_session_key, AgentKind, AgentSurface, CanonicalEvent, EventKind, EventSource,
    RawHookEnvelope,
};
use crate::redact::{
    extract_plan_steps_update, extract_tool_human_summary, summarize_error, summarize_outcome,
    summarize_prompt, summarize_tool_target,
};
use serde_json::{Map, Value};
use std::path::Path;

fn derive_dir_from_file(file_path: Option<&str>) -> Option<String> {
    let raw = file_path?.trim();
    if raw.is_empty() {
        return None;
    }
    Path::new(raw)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty() && s != "/")
}

fn first_line_outcome(raw: &str) -> Option<String> {
    for line in raw.lines() {
        let trimmed = line.trim().trim_start_matches('#').trim();
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("planner response")
            || trimmed.starts_with("```")
        {
            continue;
        }
        return summarize_outcome(trimmed);
    }
    summarize_outcome(raw)
}

fn tool_info_obj(obj: &Map<String, Value>) -> Option<&Map<String, Value>> {
    obj.get("tool_info").and_then(Value::as_object)
}

pub fn parse(envelope: &RawHookEnvelope) -> ParseOutcome {
    let Some(obj) = envelope.payload.as_object() else {
        return drop_non_object(envelope);
    };

    let event_name =
        str_field(obj, &["agent_action_name", "hook_event_name"]).unwrap_or(envelope.event_hint.as_str());
    let Some(session_id) = str_field(obj, &["trajectory_id", "session_id", "conversation_id"]) else {
        return drop_missing_session(envelope, event_name);
    };

    let ti = tool_info_obj(obj);
    let ti_val = obj.get("tool_info");
    let cwd = ti
        .and_then(|m| str_field(m, &["cwd", "working_directory", "workspace_root"]))
        .or_else(|| str_field(obj, &["cwd", "workspace_root"]))
        .map(str::to_string);
    let explicit_root = ti
        .and_then(|m| str_field(m, &["workspace_root", "project_root"]))
        .or_else(|| str_field(obj, &["workspace_root", "project_root"]))
        .map(str::to_string);
    let derived_dir = derive_dir_from_file(ti.and_then(|m| str_field(m, &["file_path", "path"])));
    let project_root = explicit_root
        .or_else(|| {
            env_project_root_hint(
                &envelope.env_hints,
                cwd.as_deref().or(derived_dir.as_deref()),
            )
        })
        .or_else(|| cwd.clone())
        .or(derived_dir);
    let model = str_field(obj, &["model", "model_name"]).map(str::to_string);
    let execution_id = str_field(obj, &["execution_id"]).map(str::to_string);
    let mut tool_human_summary = None;
    let mut plan_steps_update = None;

    let kind = match event_name {
        "pre_user_prompt" => EventKind::TurnStarted {
            prompt_preview: ti
                .and_then(|m| str_field(m, &["user_prompt", "prompt", "message"]))
                .or_else(|| str_field(obj, &["user_prompt", "prompt"]))
                .and_then(summarize_prompt),
            invocation_num: None,
        },
        "pre_read_code" => {
            tool_human_summary = extract_tool_human_summary("read_code", ti_val);
            EventKind::ToolStarted {
                tool_call_id: execution_id,
                tool_name: "read_code".to_string(),
                target_summary: summarize_tool_target("read_code", ti_val, project_root.as_deref()),
            }
        }
        "post_read_code" => {
            tool_human_summary = extract_tool_human_summary("read_code", ti_val);
            EventKind::ToolFinished {
                tool_call_id: execution_id,
                tool_name: "read_code".to_string(),
                target_summary: summarize_tool_target("read_code", ti_val, project_root.as_deref()),
                ok: true,
                error_summary: None,
                duration_ms: None,
            }
        }
        "pre_write_code" => {
            tool_human_summary = extract_tool_human_summary("write_code", ti_val);
            EventKind::ToolStarted {
                tool_call_id: execution_id,
                tool_name: "write_code".to_string(),
                target_summary: summarize_tool_target("write_code", ti_val, project_root.as_deref()),
            }
        }
        "post_write_code" => {
            tool_human_summary = extract_tool_human_summary("write_code", ti_val);
            EventKind::ToolFinished {
                tool_call_id: execution_id,
                tool_name: "write_code".to_string(),
                target_summary: summarize_tool_target("write_code", ti_val, project_root.as_deref()),
                ok: true,
                error_summary: None,
                duration_ms: None,
            }
        }
        "pre_run_command" => {
            tool_human_summary = extract_tool_human_summary("run_command", ti_val);
            EventKind::ToolStarted {
                tool_call_id: execution_id,
                tool_name: "run_command".to_string(),
                target_summary: summarize_tool_target("run_command", ti_val, project_root.as_deref()),
            }
        }
        "post_run_command" => {
            tool_human_summary = extract_tool_human_summary("run_command", ti_val);
            let exit_code = ti
                .and_then(|m| m.get("exit_code").or_else(|| m.get("exitCode")))
                .and_then(Value::as_i64);
            let error_summary = ti
                .and_then(|m| str_field(m, &["error", "error_message"]))
                .and_then(summarize_error)
                .or_else(|| {
                    exit_code
                        .filter(|&c| c != 0)
                        .map(|c| format!("exit status {c}"))
                });
            EventKind::ToolFinished {
                tool_call_id: execution_id,
                tool_name: "run_command".to_string(),
                target_summary: summarize_tool_target("run_command", ti_val, project_root.as_deref()),
                ok: error_summary.is_none(),
                error_summary,
                duration_ms: None,
            }
        }
        "pre_mcp_tool_use" => {
            let tool_name = ti
                .and_then(|m| str_field(m, &["mcp_tool_name", "tool_name"]))
                .unwrap_or("mcp_tool")
                .to_string();
            let mcp_args = ti.and_then(|m| m.get("mcp_tool_arguments"));
            tool_human_summary = extract_tool_human_summary(&tool_name, ti_val)
                .or_else(|| extract_tool_human_summary(&tool_name, mcp_args));
            plan_steps_update = extract_plan_steps_update(&tool_name, mcp_args)
                .or_else(|| extract_plan_steps_update(&tool_name, ti_val));
            let target_summary = ti
                .and_then(|m| str_field(m, &["mcp_server_name", "server_name"]))
                .and_then(summarize_prompt)
                .or_else(|| {
                    summarize_tool_target(&tool_name, mcp_args, project_root.as_deref())
                });
            EventKind::ToolStarted {
                tool_call_id: execution_id,
                tool_name,
                target_summary,
            }
        }
        "post_mcp_tool_use" => {
            let tool_name = ti
                .and_then(|m| str_field(m, &["mcp_tool_name", "tool_name"]))
                .unwrap_or("mcp_tool")
                .to_string();
            let mcp_args = ti.and_then(|m| m.get("mcp_tool_arguments"));
            tool_human_summary = extract_tool_human_summary(&tool_name, ti_val)
                .or_else(|| extract_tool_human_summary(&tool_name, mcp_args));
            let target_summary = ti
                .and_then(|m| str_field(m, &["mcp_server_name", "server_name"]))
                .and_then(summarize_prompt);
            let error_summary = ti
                .and_then(|m| str_field(m, &["error", "error_message"]))
                .and_then(summarize_error);
            if error_summary.is_none() {
                plan_steps_update = extract_plan_steps_update(&tool_name, mcp_args)
                    .or_else(|| extract_plan_steps_update(&tool_name, ti_val));
            }
            EventKind::ToolFinished {
                tool_call_id: execution_id,
                tool_name,
                target_summary,
                ok: error_summary.is_none(),
                error_summary,
                duration_ms: None,
            }
        }
        // Legacy (WD1): Cascade was removed from Devin Desktop (formerly Windsurf) in 3.9.19, so
        // these hooks fire only in older Windsurf. `post_cascade_response` carries only
        // `tool_info.response` (markdown of the whole response), so Herdall cannot tell an
        // error or cancel ending from a completed one: every turn ends as `completed`. The
        // response is never run through the quota/error classifier (false Baton Pass prompts).
        "post_cascade_response" | "post_cascade_response_with_transcript" => {
            let outcome_preview = ti
                .and_then(|m| str_field(m, &["response"]))
                .and_then(first_line_outcome);
            EventKind::TurnFinished {
                termination_reason: Some("completed".into()),
                error_summary: None,
                outcome_preview,
                fully_idle: Some(true),
            }
        }
        _ => return ParseOutcome::Ignored,
    };

    let parent_session_key =
        extract_explicit_parent_key(AgentKind::Windsurf, session_id, obj, &envelope.env_hints);

    ParseOutcome::Parsed(CanonicalEvent {
        id: None,
        seq: 0,
        source: EventSource::Hook,
        session_key: make_session_key(AgentKind::Windsurf, session_id),
        agent: AgentKind::Windsurf,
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
