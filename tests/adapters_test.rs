use herdall::adapters::{parse_envelope, ParseOutcome};
use herdall::protocol::{
    AgentKind, AgentSurface, EnvHints, EventKind, RawHookEnvelope, WaitReason,
};

fn make_env(agent: AgentKind, hint: &str, json: &str, hints: EnvHints) -> RawHookEnvelope {
    RawHookEnvelope {
        agent,
        event_hint: hint.into(),
        received_at_ms: 1_700_000_000_000,
        parent_pid: Some(1234),
        env_hints: hints,
        payload: serde_json::from_str(json).unwrap(),
        usage_hint: None,
        outcome_detail: None,
        turn_end_hint: None,
        gate_lease: false,
    }
}

#[test]
fn antigravity_parses_all_five_hook_events_and_surfaces() {
    let start = match parse_envelope(&make_env(
        AgentKind::Antigravity,
        "SessionStart",
        include_str!("fixtures/antigravity_session_start.json"),
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(
        start.session_key,
        "antigravity:f858eb5e-17e2-471c-8990-b31c6da0a3dd"
    );
    assert_eq!(start.surface, AgentSurface::Cli);
    assert_eq!(start.kind, EventKind::SessionStarted);

    let pre = match parse_envelope(&make_env(
        AgentKind::Antigravity,
        "PreInvocation",
        include_str!("fixtures/antigravity_pre_invocation.json"),
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    match pre.kind {
        EventKind::TurnStarted {
            prompt_preview,
            invocation_num,
        } => {
            assert_eq!(invocation_num, Some(0));
            let p = prompt_preview.unwrap();
            assert!(!p.contains("sk-proj-1234567890abcdef"));
            assert!(p.contains("OPENAI_API_KEY=[REDACTED]"));
        }
        other => panic!("unexpected kind: {other:?}"),
    }

    let post_ok = match parse_envelope(&make_env(
        AgentKind::Antigravity,
        "PostToolUse",
        include_str!("fixtures/antigravity_post_tool_use.json"),
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(post_ok.surface, AgentSurface::Desktop);
    match post_ok.kind {
        EventKind::ToolFinished {
            tool_name,
            target_summary,
            ok,
            error_summary,
            ..
        } => {
            assert_eq!(tool_name, "run_command");
            assert_eq!(target_summary.as_deref(), Some("cargo test --lib"));
            assert!(ok);
            assert!(error_summary.is_none());
        }
        other => panic!("unexpected kind: {other:?}"),
    }

    let post_err = match parse_envelope(&make_env(
        AgentKind::Antigravity,
        "PostToolUse",
        include_str!("fixtures/antigravity_post_tool_use_error.json"),
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(post_err.surface, AgentSurface::Ide);
    match post_err.kind {
        EventKind::ToolFinished {
            ok, error_summary, ..
        } => {
            assert!(!ok);
            assert_eq!(error_summary.as_deref(), Some("exit status 1"));
        }
        other => panic!("unexpected kind: {other:?}"),
    }

    let ping = match parse_envelope(&make_env(
        AgentKind::Antigravity,
        "PostInvocation",
        include_str!("fixtures/antigravity_post_invocation.json"),
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(ping.kind, EventKind::ActivityPing);

    let stop = match parse_envelope(&make_env(
        AgentKind::Antigravity,
        "Stop",
        include_str!("fixtures/antigravity_stop.json"),
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    match stop.kind {
        EventKind::TurnFinished {
            termination_reason,
            fully_idle,
            error_summary,
            ..
        } => {
            assert_eq!(termination_reason.as_deref(), Some("NO_TOOL_CALL"));
            assert_eq!(fully_idle, Some(true));
            assert!(error_summary.is_none());
        }
        other => panic!("unexpected kind: {other:?}"),
    }
}

#[test]
fn antigravity_pre_tool_use_handles_ask_question_and_ignores_other_tools() {
    let ask_payload = r#"{
        "conversationId": "conv-ask-1",
        "workspacePaths": ["/Users/dev/Desktop/Projects/herdall"],
        "transcriptPath": "/Users/dev/.gemini/antigravity-cli/brain/conv-ask-1/transcript.jsonl",
        "modelName": "gemini-pro",
        "hookEventName": "PreToolUse",
        "cwd": "/Users/dev/Desktop/Projects/herdall",
        "toolCall": {
            "id": "toolu_ask_1",
            "name": "ask_question",
            "args": {
                "questions": [
                    {
                        "question": "Deploy with token sk-proj-1234567890abcdef123456?",
                        "options": ["Staging", "Production"]
                    }
                ]
            }
        }
    }"#;
    let parsed = match parse_envelope(&make_env(
        AgentKind::Antigravity,
        "PreToolUse",
        ask_payload,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(parsed.session_key, "antigravity:conv-ask-1");
    assert_eq!(parsed.surface, AgentSurface::Cli);
    match parsed.kind {
        EventKind::WaitingForInput {
            reason,
            message_preview,
            tool_name,
            target_summary,
        } => {
            assert_eq!(reason, WaitReason::Question);
            assert_eq!(tool_name.as_deref(), Some("ask_question"));
            assert!(target_summary.is_none());
            let msg = message_preview.unwrap();
            assert!(msg.contains("Deploy with token"));
            assert!(!msg.contains("sk-proj-1234567890abcdef123456"));
            assert!(msg.contains("[REDACTED]"));
        }
        other => panic!("unexpected kind: {other:?}"),
    }

    // Other PreToolUse tools (e.g. run_command) parse into passive `ToolStarted` for live tracking
    // and native terminal approval enrichment.
    let run_cmd_payload = r#"{
        "conversationId": "conv-ask-1",
        "hookEventName": "PreToolUse",
        "cwd": "/Users/dev/Desktop/Projects/herdall",
        "toolCall": {
            "id": "toolu_cmd_1",
            "name": "run_command",
            "args": { "CommandLine": "cargo test" }
        }
    }"#;
    let parsed_cmd = match parse_envelope(&make_env(
        AgentKind::Antigravity,
        "PreToolUse",
        run_cmd_payload,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed ToolStarted, got {other:?}"),
    };
    match parsed_cmd.kind {
        EventKind::ToolStarted {
            tool_call_id,
            tool_name,
            target_summary,
        } => {
            assert_eq!(tool_call_id.as_deref(), Some("toolu_cmd_1"));
            assert_eq!(tool_name, "run_command");
            assert_eq!(target_summary.as_deref(), Some("cargo test"));
        }
        other => panic!("expected ToolStarted, got {other:?}"),
    }
}

#[test]
fn claude_desktop_parses_real_fixtures_and_filters_noisy_notifications() {
    let desktop_hints = EnvHints {
        term_program: None,
        entrypoint: Some("claude-desktop".into()),
        has_tmux: false,
        has_ssh_tty: false,
        git_branch: None,
        ..Default::default()
    };

    let pre = match parse_envelope(&make_env(
        AgentKind::Claude,
        "PreToolUse",
        include_str!("fixtures/claude_pre_tool_use.json"),
        desktop_hints.clone(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(pre.surface, AgentSurface::Desktop);
    match pre.kind {
        EventKind::ToolStarted {
            tool_name,
            target_summary,
            ..
        } => {
            assert_eq!(tool_name, "Edit");
            assert_eq!(target_summary.as_deref(), Some("src/server.rs"));
        }
        other => panic!("unexpected kind: {other:?}"),
    }

    let post = match parse_envelope(&make_env(
        AgentKind::Claude,
        "PostToolUse",
        include_str!("fixtures/claude_post_tool_use.json"),
        desktop_hints.clone(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    match post.kind {
        EventKind::ToolFinished {
            ok, duration_ms, ..
        } => {
            assert!(ok);
            assert_eq!(duration_ms, Some(139));
        }
        other => panic!("unexpected kind: {other:?}"),
    }

    let perm = match parse_envelope(&make_env(
        AgentKind::Claude,
        "PermissionRequest",
        include_str!("fixtures/claude_permission_request.json"),
        desktop_hints.clone(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    match perm.kind {
        EventKind::WaitingForInput {
            reason,
            tool_name,
            target_summary,
            ..
        } => {
            assert_eq!(reason, WaitReason::Permission);
            assert_eq!(tool_name.as_deref(), Some("Bash"));
            assert_eq!(target_summary.as_deref(), Some("rm -rf build"));
        }
        other => panic!("unexpected kind: {other:?}"),
    }

    let notif_perm = parse_envelope(&make_env(
        AgentKind::Claude,
        "Notification",
        include_str!("fixtures/claude_notification_permission.json"),
        desktop_hints.clone(),
    ));
    assert!(matches!(
        notif_perm,
        ParseOutcome::Parsed(ev) if matches!(ev.kind, EventKind::WaitingForInput { reason: WaitReason::Permission, .. })
    ));

    // idle_prompt and auth_success MUST NOT trigger WaitingInput
    assert_eq!(
        parse_envelope(&make_env(
            AgentKind::Claude,
            "Notification",
            include_str!("fixtures/claude_notification_idle.json"),
            desktop_hints.clone(),
        )),
        ParseOutcome::Ignored
    );
    assert_eq!(
        parse_envelope(&make_env(
            AgentKind::Claude,
            "Notification",
            include_str!("fixtures/claude_notification_auth.json"),
            desktop_hints.clone(),
        )),
        ParseOutcome::Ignored
    );

    let stop = match parse_envelope(&make_env(
        AgentKind::Claude,
        "Stop",
        include_str!("fixtures/claude_stop.json"),
        desktop_hints.clone(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    match stop.kind {
        EventKind::TurnFinished {
            outcome_preview,
            fully_idle,
            ..
        } => {
            assert_eq!(fully_idle, None);
            assert!(outcome_preview.unwrap().contains("18 tests pass"));
        }
        other => panic!("unexpected kind: {other:?}"),
    }

    // tmux without TERM_PROGRAM must be Cli, and empty hints must be Unknown (not Desktop)
    let tmux_ev = match parse_envelope(&make_env(
        AgentKind::Claude,
        "SessionStart",
        include_str!("fixtures/claude_session_start.json"),
        EnvHints {
            has_tmux: true,
            ..EnvHints::default()
        },
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(tmux_ev.surface, AgentSurface::Cli);

    let unknown_ev = match parse_envelope(&make_env(
        AgentKind::Claude,
        "SessionStart",
        include_str!("fixtures/claude_session_start.json"),
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(unknown_ev.surface, AgentSurface::Unknown);
}

fn grok_tui_parse(hint: &str, json: &str) -> ParseOutcome {
    parse_envelope(&make_env(AgentKind::Grok, hint, json, EnvHints::default()))
}

/// Grok Build TUI envelopes (`xai-grok-hooks/src/event.rs` `HookEventEnvelope::to_hook_json`):
/// `hookEventName` is grok snake_case and `hook_event_name` is Claude PascalCase. Every event in
/// `GROK_EVENTS` must parse from that real shape, whatever `--event` hint the hook passed.
#[test]
fn grok_tui_parses_every_installed_event_from_real_envelopes() {
    let table: &[(&str, &str)] = &[
        ("SessionStart", include_str!("fixtures/grok_session_start.json")),
        ("SessionEnd", include_str!("fixtures/grok_session_end.json")),
        ("UserPromptSubmit", include_str!("fixtures/grok_user_prompt_submit.json")),
        ("PreToolUse", include_str!("fixtures/grok_pre_tool_use.json")),
        ("PostToolUse", include_str!("fixtures/grok_post_tool_use.json")),
        ("PostToolUseFailure", include_str!("fixtures/grok_post_tool_use_failure.json")),
        ("PermissionDenied", include_str!("fixtures/grok_permission_denied.json")),
        ("Notification", include_str!("fixtures/grok_notification.json")),
        ("SubagentStart", include_str!("fixtures/grok_subagent_start.json")),
        ("SubagentStop", include_str!("fixtures/grok_subagent_stop.json")),
        ("Stop", include_str!("fixtures/grok_stop.json")),
        ("StopFailure", include_str!("fixtures/grok_stop_failure.json")),
        ("StopCancelled", include_str!("fixtures/grok_stop_cancelled.json")),
    ];
    for (event, json) in table {
        // A wrong or empty hint must not matter: the payload names the event.
        for hint in [*event, ""] {
            let ev = match grok_tui_parse(hint, json) {
                ParseOutcome::Parsed(ev) => ev,
                other => panic!("{event} (hint {hint:?}) did not parse: {other:?}"),
            };
            assert_eq!(ev.session_key, "grok:0199a7c2-5d1e-7f00-9c1a-3b2d4e5f6a7b");
            assert_eq!(ev.project_root.as_deref(), Some("/Users/dev/herdall"));
            let ok = match (*event, &ev.kind) {
                ("SessionStart", EventKind::SessionStarted) => true,
                ("SessionEnd", EventKind::SessionEnded { reason, .. }) => {
                    reason.as_deref() == Some("channel_closed")
                }
                ("UserPromptSubmit", EventKind::TurnStarted { prompt_preview, .. }) => {
                    prompt_preview.as_deref() == Some("Fix the flaky webhook test")
                }
                (
                    "PreToolUse",
                    EventKind::ToolStarted {
                        tool_call_id,
                        tool_name,
                        ..
                    },
                ) => tool_call_id.as_deref() == Some("call-1") && tool_name == "run_terminal_command",
                (
                    "PostToolUse",
                    EventKind::ToolFinished {
                        ok: true,
                        duration_ms,
                        ..
                    },
                ) => *duration_ms == Some(1834),
                (
                    "PostToolUseFailure",
                    EventKind::ToolFinished {
                        ok: false,
                        error_summary,
                        ..
                    },
                ) => error_summary.as_deref() == Some("command exited with status 1"),
                ("PermissionDenied", EventKind::ToolFinished { ok: false, .. }) => true,
                (
                    "Notification",
                    EventKind::WaitingForInput {
                        reason: WaitReason::Permission,
                        ..
                    },
                ) => true,
                ("SubagentStart", EventKind::SubagentStarted { subagent_id, .. }) => {
                    subagent_id.as_deref() == Some("sub-1")
                }
                ("SubagentStop", EventKind::SubagentFinished { subagent_id, .. }) => {
                    subagent_id.as_deref() == Some("sub-1")
                }
                (
                    "Stop",
                    EventKind::TurnFinished {
                        termination_reason,
                        error_summary: None,
                        ..
                    },
                ) => termination_reason.as_deref() == Some("end_turn"),
                (
                    "StopFailure",
                    EventKind::TurnFinished {
                        termination_reason,
                        error_summary: Some(err),
                        ..
                    },
                ) => {
                    termination_reason.as_deref() == Some("stop_failure")
                        && err.starts_with("rate_limit: 429 Too Many Requests")
                        && herdall::usage::is_quota_or_rate_limit_error(err)
                }
                (
                    "StopCancelled",
                    EventKind::TurnFinished {
                        termination_reason,
                        error_summary: None,
                        fully_idle: Some(true),
                        ..
                    },
                ) => termination_reason.as_deref() == Some("user_canceled"),
                _ => false,
            };
            assert!(ok, "{event} (hint {hint:?}) parsed as {:?}", ev.kind);
        }
    }
    let raw: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/grok_post_tool_use.json")).unwrap();
    assert_eq!(raw["hookEventName"], "post_tool_use");
    let post = format!("{:?}", grok_tui_parse("PostToolUse", include_str!("fixtures/grok_post_tool_use.json")));
    assert!(!post.contains("CANARY_SECRET_BODY_MUST_NEVER_LEAK"));
}

/// Every grok-build event name normalizes from its snake_case `hookEventName` alone
/// (no `hook_event_name`, no hint) by the generic split-on-`_` rule.
#[test]
fn grok_tui_snake_event_names_normalize_to_pascal_case() {
    let rows: &[(&str, Option<&str>)] = &[
        ("session_start", Some("SessionStarted")),
        ("session_end", Some("SessionEnded")),
        ("user_prompt_submit", Some("TurnStarted")),
        ("pre_tool_use", Some("ToolStarted")),
        ("post_tool_use", Some("ToolFinished")),
        ("post_tool_use_failure", Some("ToolFinished")),
        ("permission_denied", Some("ToolFinished")),
        ("notification", Some("WaitingForInput")),
        ("subagent_start", Some("SubagentStarted")),
        ("subagent_stop", Some("SubagentFinished")),
        ("subagent_end", Some("SubagentFinished")),
        ("stop", Some("TurnFinished")),
        ("post_compact", None),
    ];
    for (snake, expected) in rows {
        let json = serde_json::json!({
            "hookEventName": snake,
            "sessionId": "s-1",
            "cwd": "/r",
            "workspaceRoot": "/r",
            "reason": "end_turn",
            "toolName": "bash",
            "toolUseId": "t-1",
            "toolInput": {"command": "ls"},
            "notificationType": "permission_prompt",
            "subagentId": "sub-1",
            "subagentType": "explore",
            "source": "startup",
            "error": "boom",
        })
        .to_string();
        let got = match grok_tui_parse("", &json) {
            ParseOutcome::Parsed(ev) => {
                let dbg = format!("{:?}", ev.kind);
                Some(dbg.split([' ', '{', '(']).next().unwrap().to_string())
            }
            ParseOutcome::Ignored => None,
            other => panic!("{snake}: {other:?}"),
        };
        assert_eq!(got.as_deref(), *expected, "{snake}");
    }
}

/// Gemini `AfterAgent` is identical for a completed turn and a terminal API error; the emitter's
/// transcript `TurnEndHint` makes it a `stop_failure` (re-redacted here), and without one the turn
/// completes as before.
#[test]
fn gemini_after_agent_turn_end_hint_is_a_stop_failure() {
    let json = include_str!("fixtures/gemini_after_agent_error.json");
    let mut env = make_env(AgentKind::Gemini, "AfterAgent", json, EnvHints::default());
    env.turn_end_hint = Some(herdall::protocol::TurnEndHint {
        termination_reason: "stop_failure".into(),
        error_summary: Some(
            "[API Error: You have exhausted your daily quota on this model.] Please wait and try again later."
                .into(),
        ),
    });
    match parse_envelope(&env) {
        ParseOutcome::Parsed(ev) => match ev.kind {
            EventKind::TurnFinished { termination_reason, error_summary, outcome_preview, .. } => {
                assert_eq!(termination_reason.as_deref(), Some("stop_failure"));
                let err = error_summary.unwrap();
                assert!(herdall::usage::is_quota_or_rate_limit_error(&err), "{err}");
                assert_eq!(outcome_preview, None, "no '[no response text]' outcome");
            }
            other => panic!("unexpected kind: {other:?}"),
        },
        other => panic!("expected Parsed, got {other:?}"),
    }
    // An unknown hint reason is ignored.
    env.turn_end_hint.as_mut().unwrap().termination_reason = "user_canceled".into();
    let completed = |env: &RawHookEnvelope| match parse_envelope(env) {
        ParseOutcome::Parsed(ev) => ev.kind,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert!(matches!(completed(&env), EventKind::TurnFinished { error_summary: None, .. }));
    env.turn_end_hint = None;
    assert!(matches!(completed(&env), EventKind::TurnFinished { error_summary: None, .. }));
}

/// Grok TUI `StopFailure` / `StopCancelled` (`xai-grok-hooks/src/event.rs` `HookPayload`,
/// `10-hooks.md`): the failure text falls back to `lastAssistantMessage` when `errorDetails` is
/// absent (a refusal); a runtime or unclassified cancel is `system_canceled`; a subagent's report
/// (`subagentType`) is not the session's turn end.
#[test]
fn grok_tui_stop_failure_and_stop_cancelled_variants() {
    let kind = |json: &str| match grok_tui_parse("", json) {
        ParseOutcome::Parsed(ev) => Some(ev.kind),
        ParseOutcome::Ignored => None,
        other => panic!("unexpected: {other:?}"),
    };
    let failure: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/grok_stop_failure.json")).unwrap();
    let cancelled: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/grok_stop_cancelled.json")).unwrap();

    let mut refusal = failure.clone();
    refusal["error"] = "invalid_request".into();
    refusal.as_object_mut().unwrap().remove("errorDetails");
    refusal["lastAssistantMessage"] = "The request was refused.".into();
    match kind(&refusal.to_string()) {
        Some(EventKind::TurnFinished { termination_reason, error_summary, .. }) => {
            assert_eq!(termination_reason.as_deref(), Some("stop_failure"));
            let err = error_summary.unwrap();
            assert_eq!(err, "invalid_request: The request was refused.");
            assert!(!herdall::usage::is_quota_or_rate_limit_error(&err));
        }
        other => panic!("unexpected: {other:?}"),
    }
    let mut bare = failure.clone();
    bare["error"] = "server_error".into();
    for key in ["errorDetails", "lastAssistantMessage"] {
        bare.as_object_mut().unwrap().remove(key);
    }
    assert!(matches!(
        kind(&bare.to_string()),
        Some(EventKind::TurnFinished { error_summary: Some(ref e), .. }) if e == "server_error"
    ));

    for (reason, by, expected) in [
        ("max_turns", "runtime", "system_canceled"),
        ("no_progress", "runtime", "system_canceled"),
        ("unknown", "unknown", "system_canceled"),
        ("permission_rejected", "user", "user_canceled"),
    ] {
        let mut c = cancelled.clone();
        c["reason"] = reason.into();
        c["cancelledBy"] = by.into();
        c.as_object_mut().unwrap().remove("cancelTrigger");
        match kind(&c.to_string()) {
            Some(EventKind::TurnFinished { termination_reason, error_summary: None, .. }) => {
                assert_eq!(termination_reason.as_deref(), Some(expected), "{reason}");
            }
            other => panic!("{reason}: {other:?}"),
        }
    }

    for base in [&failure, &cancelled] {
        let mut sub = base.clone();
        sub["subagentType"] = "explore".into();
        assert_eq!(kind(&sub.to_string()), None);
    }
}

/// grok also fires an observe-only Stop at session end (`reason` `channel_closed` or `shutdown`,
/// `10-hooks.md:373`). That is not a turn end; `SessionEnd` ends the session.
#[test]
fn grok_tui_session_end_stop_is_not_a_turn_end() {
    assert!(matches!(
        grok_tui_parse("Stop", include_str!("fixtures/grok_stop_shutdown.json")),
        ParseOutcome::Ignored
    ));
    let closed = include_str!("fixtures/grok_stop_shutdown.json").replace("\"shutdown\"", "\"channel_closed\"");
    assert!(matches!(grok_tui_parse("Stop", &closed), ParseOutcome::Ignored));
    // Cursor's `stop` (status, no reason) is still a turn end.
    assert!(matches!(
        grok_tui_parse("stop", include_str!("fixtures/grok_desktop_stop.json")),
        ParseOutcome::Parsed(_)
    ));
}

#[test]
fn grok_parses_fixtures_and_decouples_surface_from_claude_env() {
    let pre = match parse_envelope(&make_env(
        AgentKind::Grok,
        "PreToolUse",
        include_str!("fixtures/grok_pre_tool_use.json"),
        EnvHints {
            entrypoint: Some("claude-cli".into()),
            ..EnvHints::default()
        },
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(pre.session_key, "grok:0199a7c2-5d1e-7f00-9c1a-3b2d4e5f6a7b");
    assert_eq!(pre.surface, AgentSurface::Desktop);

    let denied = match parse_envelope(&make_env(
        AgentKind::Grok,
        "PermissionDenied",
        include_str!("fixtures/grok_permission_denied.json"),
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    match denied.kind {
        EventKind::ToolFinished {
            ok, error_summary, ..
        } => {
            assert!(!ok);
            // The Grok TUI PermissionDenied payload carries no reason field.
            assert_eq!(error_summary.as_deref(), Some("permission denied"));
        }
        other => panic!("unexpected kind: {other:?}"),
    }

    let stop = match parse_envelope(&make_env(
        AgentKind::Grok,
        "Stop",
        include_str!("fixtures/grok_stop.json"),
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert!(matches!(
        stop.kind,
        EventKind::TurnFinished {
            fully_idle: None,
            ..
        }
    ));

    // Grok Build Desktop (= Cursor 3.33.23) payloads: workspace_roots[0], duration, cursor_version,
    // error_message, failure_type, status="error", and no canary output body leak.
    let desktop_post = match parse_envelope(&make_env(
        AgentKind::Grok,
        "postToolUse",
        include_str!("fixtures/grok_desktop_post_tool_use.json"),
        EnvHints {
            term_program: Some("Apple_Terminal".into()),
            ..EnvHints::default()
        },
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(
        desktop_post.session_key,
        "grok:17b81640-820b-4128-ab9d-4b61b1aa18ae"
    );
    assert_eq!(desktop_post.surface, AgentSurface::Desktop);
    assert_eq!(desktop_post.project_root.as_deref(), Some("/tmp/demo-repo"));
    assert_eq!(desktop_post.cwd.as_deref(), Some("/tmp/demo-repo"));
    assert_eq!(desktop_post.model.as_deref(), Some("grok-4.7"));
    let post_json = serde_json::to_string(&desktop_post).unwrap();
    assert!(!post_json.contains("CANARY_SECRET_BODY_MUST_NEVER_LEAK"));
    match desktop_post.kind {
        EventKind::ToolFinished {
            tool_name,
            target_summary,
            ok,
            duration_ms,
            ..
        } => {
            assert_eq!(tool_name, "Read");
            assert_eq!(target_summary.as_deref(), Some("src/webhook-scan.ts"));
            assert!(ok);
            assert_eq!(duration_ms, Some(42));
        }
        other => panic!("unexpected kind: {other:?}"),
    }

    let desktop_fail = match parse_envelope(&make_env(
        AgentKind::Grok,
        "postToolUseFailure",
        include_str!("fixtures/grok_desktop_post_tool_use_failure.json"),
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    match desktop_fail.kind {
        EventKind::ToolFinished {
            ok,
            error_summary,
            duration_ms,
            ..
        } => {
            assert!(!ok);
            assert_eq!(error_summary.as_deref(), Some("command timed out"));
            assert_eq!(duration_ms, Some(5000));
        }
        other => panic!("unexpected kind: {other:?}"),
    }

    let desktop_stop = match parse_envelope(&make_env(
        AgentKind::Grok,
        "stop",
        include_str!("fixtures/grok_desktop_stop.json"),
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    match desktop_stop.kind {
        EventKind::TurnFinished {
            termination_reason,
            error_summary,
            ..
        } => {
            assert_eq!(termination_reason.as_deref(), Some("stop_failure"));
            assert_eq!(error_summary.as_deref(), Some("Cursor reported an error"));
        }
        other => panic!("unexpected kind: {other:?}"),
    }
}

/// Cursor's `stop.status` (`completed` | `aborted` | `error`, no error text) and `sessionEnd`
/// (`reason`, `error_message` only when the reason is `error`), from the Cursor hooks reference
/// payload tables (common schema plus the hook's own fields).
#[test]
fn cursor_stop_status_and_session_end_error_message() {
    let turn_end = |json: &str| match grok_tui_parse("stop", json) {
        ParseOutcome::Parsed(ev) => match ev.kind {
            EventKind::TurnFinished {
                termination_reason,
                error_summary,
                ..
            } => (termination_reason, error_summary),
            other => panic!("unexpected kind: {other:?}"),
        },
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(
        turn_end(include_str!("fixtures/cursor_stop_completed.json")),
        (Some("completed".into()), None)
    );
    // An abort (the user stopped the agent) is a quiet idle, not an error.
    assert_eq!(
        turn_end(include_str!("fixtures/cursor_stop_aborted.json")),
        (Some("user_canceled".into()), None)
    );
    assert_eq!(
        turn_end(include_str!("fixtures/cursor_stop_error.json")),
        (Some("stop_failure".into()), Some("Cursor reported an error".into()))
    );
    // The camelCase event name alone marks the Cursor surface, even without `cursor_version`.
    let no_version = include_str!("fixtures/cursor_stop_aborted.json")
        .replace("\"cursor_version\": \"3.35.4\",", "");
    assert!(!no_version.contains("cursor_version"));
    assert_eq!(turn_end(&no_version), (Some("user_canceled".into()), None));
    // The Grok Build TUI's PascalCase Stop keeps its own reason.
    match grok_tui_parse("Stop", include_str!("fixtures/grok_stop.json")) {
        ParseOutcome::Parsed(ev) => assert!(matches!(
            ev.kind,
            EventKind::TurnFinished { termination_reason: Some(ref r), .. } if r != "user_canceled" && r != "stop_failure"
        )),
        other => panic!("expected Parsed, got {other:?}"),
    }

    let end = match grok_tui_parse("sessionEnd", include_str!("fixtures/cursor_session_end_error.json")) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(end.session_key, "grok:17b81640-820b-4128-ab9d-4b61b1aa18ae");
    match end.kind {
        EventKind::SessionEnded { reason, error_summary } => {
            assert_eq!(reason.as_deref(), Some("error"));
            let err = error_summary.expect("error_message is carried");
            assert!(err.contains("Rate limit exceeded (429)"), "{err}");
            assert!(herdall::usage::is_quota_or_rate_limit_error(&err));
        }
        other => panic!("unexpected kind: {other:?}"),
    }
    // `error_message` is read only when the reason is `error`.
    let closed = include_str!("fixtures/cursor_session_end_error.json")
        .replace("\"reason\": \"error\"", "\"reason\": \"window_close\"");
    match grok_tui_parse("sessionEnd", &closed) {
        ParseOutcome::Parsed(ev) => assert_eq!(
            ev.kind,
            EventKind::SessionEnded { reason: Some("window_close".into()), error_summary: None }
        ),
        other => panic!("expected Parsed, got {other:?}"),
    }
}

#[test]
fn drops_payload_missing_session_id_with_key_only_shape() {
    let outcome = parse_envelope(&make_env(
        AgentKind::Claude,
        "PreToolUse",
        r#"{"tool_name":"Bash","secret":"NEVER_IN_SHAPE"}"#,
        EnvHints::default(),
    ));
    match outcome {
        ParseOutcome::Dropped { reason, shape } => {
            assert!(reason.contains("session_id"));
            assert_eq!(shape, vec!["secret", "tool_name"]);
        }
        other => panic!("expected Dropped, got {other:?}"),
    }

    assert!(matches!(
        parse_envelope(&make_env(
            AgentKind::Antigravity,
            "Stop",
            "[1, 2, 3]",
            EnvHints::default(),
        )),
        ParseOutcome::Dropped { .. }
    ));
}

#[test]
fn no_canary_body_or_transcript_leaks_and_edge_branches_covered() {
    // 1. Canary absence on Antigravity PostToolUse + Claude PreToolUse + Claude PostToolUse
    let agy_post = match parse_envelope(&make_env(
        AgentKind::Antigravity,
        "PostToolUse",
        include_str!("fixtures/antigravity_post_tool_use.json"),
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    let agy_json = serde_json::to_string(&agy_post).unwrap();
    assert!(!agy_json.contains("HUGE_COMMAND_OUTPUT_BODY_NEVER_STORED"));
    assert!(!agy_json.contains("transcript.jsonl"));

    let claude_pre = match parse_envelope(&make_env(
        AgentKind::Claude,
        "PreToolUse",
        include_str!("fixtures/claude_pre_tool_use.json"),
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    let claude_pre_json = serde_json::to_string(&claude_pre).unwrap();
    assert!(!claude_pre_json.contains("SECRET_BODY"));
    assert!(!claude_pre_json.contains("transcript"));

    let claude_post = match parse_envelope(&make_env(
        AgentKind::Claude,
        "PostToolUse",
        include_str!("fixtures/claude_post_tool_use.json"),
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    let claude_post_json = serde_json::to_string(&claude_post).unwrap();
    assert!(!claude_post_json.contains("HUGE_STDOUT_NEVER_STORED"));
    assert!(claude_post_json.contains("cargo test --lib"));

    // 2. Claude IDE TERM_PROGRAM wins over CLAUDE_CODE_ENTRYPOINT=cli
    let ide_ev = match parse_envelope(&make_env(
        AgentKind::Claude,
        "UserPromptSubmit",
        include_str!("fixtures/claude_user_prompt.json"),
        EnvHints {
            term_program: Some("vscode".into()),
            entrypoint: Some("cli".into()),
            has_tmux: false,
            has_ssh_tty: false,
            git_branch: None,
            ..Default::default()
        },
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(ide_ev.surface, AgentSurface::Ide);
    assert!(matches!(ide_ev.kind, EventKind::TurnStarted { .. }));

    // 3. Claude Stop with non-empty background_tasks sets fully_idle: Some(false)
    let bg_stop = match parse_envelope(&make_env(
        AgentKind::Claude,
        "Stop",
        r#"{"session_id":"c1","hook_event_name":"Stop","background_tasks":["t1"]}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert!(matches!(
        bg_stop.kind,
        EventKind::TurnFinished {
            fully_idle: Some(false),
            ..
        }
    ));

    // 4. Claude PostToolUseFailure, SubagentStart, SubagentStop, SessionEnd, elicitation_dialog
    assert!(matches!(
        parse_envelope(&make_env(
            AgentKind::Claude,
            "PostToolUseFailure",
            include_str!("fixtures/claude_post_tool_use_failure.json"),
            EnvHints::default(),
        )),
        ParseOutcome::Parsed(ev) if matches!(ev.kind, EventKind::ToolFinished { ok: false, duration_ms: Some(220), .. })
    ));
    assert!(matches!(
        parse_envelope(&make_env(
            AgentKind::Claude,
            "SubagentStart",
            include_str!("fixtures/claude_subagent_start.json"),
            EnvHints::default(),
        )),
        ParseOutcome::Parsed(ev) if matches!(ev.kind, EventKind::SubagentStarted { label: Some(_), .. })
    ));
    assert!(matches!(
        parse_envelope(&make_env(
            AgentKind::Claude,
            "SubagentStop",
            include_str!("fixtures/claude_subagent_stop.json"),
            EnvHints::default(),
        )),
        ParseOutcome::Parsed(ev) if matches!(ev.kind, EventKind::SubagentFinished { .. })
    ));
    assert!(matches!(
        parse_envelope(&make_env(
            AgentKind::Claude,
            "SessionEnd",
            include_str!("fixtures/claude_session_end.json"),
            EnvHints::default(),
        )),
        ParseOutcome::Parsed(ev) if matches!(ev.kind, EventKind::SessionEnded { .. })
    ));
    assert!(matches!(
        parse_envelope(&make_env(
            AgentKind::Claude,
            "Notification",
            r#"{"session_id":"c1","hook_event_name":"Notification","notification_type":"elicitation_dialog","message":"Choose DB"}"#,
            EnvHints::default(),
        )),
        ParseOutcome::Parsed(ev) if matches!(ev.kind, EventKind::WaitingForInput { reason: WaitReason::Question, .. })
    ));

    // 5. Grok Notification filters idle_prompt/auth_success & extracts PostToolUseFailure durationMs
    assert_eq!(
        parse_envelope(&make_env(
            AgentKind::Grok,
            "Notification",
            r#"{"sessionId":"g1","hookEventName":"Notification","notificationType":"idle_prompt","message":"waiting for your input"}"#,
            EnvHints::default(),
        )),
        ParseOutcome::Ignored
    );
    assert!(matches!(
        parse_envelope(&make_env(
            AgentKind::Grok,
            "PostToolUseFailure",
            r#"{"sessionId":"g1","hookEventName":"PostToolUseFailure","toolName":"bash","durationMs":85,"error":"boom"}"#,
            EnvHints::default(),
        )),
        ParseOutcome::Parsed(ev) if matches!(ev.kind, EventKind::ToolFinished { ok: false, duration_ms: Some(85), .. })
    ));

    // 6. Antigravity toolSummary fallback & Unknown surface
    let fallback = match parse_envelope(&make_env(
        AgentKind::Antigravity,
        "PostToolUse",
        r#"{"conversationId":"a1","hookEventName":"PostToolUse","toolCall":{"id":"1","name":"custom_tool","args":{"toolSummary":"Inspect cluster"}}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(fallback.surface, AgentSurface::Unknown);
    assert!(matches!(
        fallback.kind,
        EventKind::ToolFinished {
            target_summary: Some(ref s),
            ..
        } if s == "Inspect cluster"
    ));
}

#[test]
fn codex_parses_hooks_permission_interrupt_and_legacy_notify() {
    let pre = match parse_envelope(&make_env(
        AgentKind::Codex,
        "PreToolUse",
        r#"{
            "session_id": "thr_12345",
            "cwd": "/tmp/herdall",
            "hook_event_name": "PreToolUse",
            "model": "gpt-5.4",
            "tool_name": "Bash",
            "tool_use_id": "call_1",
            "tool_input": { "command": "cargo test --lib" }
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(pre.session_key, "codex:thr_12345");
    assert_eq!(pre.agent, AgentKind::Codex);
    assert!(matches!(
        pre.kind,
        EventKind::ToolStarted {
            ref tool_name,
            target_summary: Some(ref tgt),
            ..
        } if tool_name == "Bash" && tgt == "cargo test --lib"
    ));

    let perm = match parse_envelope(&make_env(
        AgentKind::Codex,
        "PermissionRequest",
        r#"{
            "session_id": "thr_12345",
            "cwd": "/tmp/herdall",
            "hook_event_name": "PermissionRequest",
            "tool_name": "Bash",
            "tool_input": { "command": "git push origin main" },
            "message": "Allow git push?"
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert!(matches!(
        perm.kind,
        EventKind::WaitingForInput {
            reason: WaitReason::Permission,
            tool_name: Some(ref t),
            target_summary: Some(ref tgt),
            ..
        } if t == "Bash" && tgt == "git push origin main"
    ));

    // Interrupt maps to user_canceled so APNs suppresses long-turn push
    let intr = match parse_envelope(&make_env(
        AgentKind::Codex,
        "Interrupt",
        r#"{"session_id":"thr_12345","hook_event_name":"Interrupt","cwd":"/tmp/herdall"}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert!(matches!(
        intr.kind,
        EventKind::TurnFinished {
            termination_reason: Some(ref r),
            fully_idle: Some(true),
            ..
        } if r == "user_canceled"
    ));

    // Legacy config.toml notify payload
    let notify = match parse_envelope(&make_env(
        AgentKind::Codex,
        "Stop",
        r#"{"type":"agent-turn-complete","thread-id":"thr_legacy","cwd":"/tmp/herdall","last-assistant-message":"All migrations done"}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(notify.session_key, "codex:thr_legacy");
    assert!(matches!(
        notify.kind,
        EventKind::TurnFinished {
            outcome_preview: Some(ref out),
            fully_idle: None,
            ..
        } if out == "All migrations done"
    ));
}

#[test]
fn gemini_cli_parses_tools_tool_permission_notification_and_after_agent() {
    // Gemini 0.34 `ToolPermission` notification (`hooks/hookSystem.js` `toSerializableDetails`).
    let notif = match parse_envelope(&make_env(
        AgentKind::Gemini,
        "Notification",
        include_str!("fixtures/gemini_notification_exec.json"),
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(notif.session_key, "gemini:8f0c2b7e-3d41-4a9e-b6f5-2c1d9e7a4b30");
    assert!(matches!(
        notif.kind,
        EventKind::WaitingForInput {
            reason: WaitReason::Permission,
            tool_name: Some(ref t),
            target_summary: Some(ref tgt),
            ..
        } if t == "run_shell_command" && tgt.starts_with("npm run deploy") && !tgt.contains("CANARYSECRET")
    ));

    let after_tool = match parse_envelope(&make_env(
        AgentKind::Gemini,
        "AfterTool",
        r#"{
            "session_id": "gem-1",
            "cwd": "/tmp/herdall",
            "hook_event_name": "AfterTool",
            "tool_name": "replace",
            "tool_input": { "file_path": "/tmp/herdall/src/lib.rs", "new_string": "CANARY_SECRET_BODY" },
            "tool_response": { "content": "CANARY_RESPONSE_BODY" },
            "duration_ms": 44
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    let serialized = serde_json::to_string(&after_tool).unwrap();
    assert!(!serialized.contains("CANARY_SECRET_BODY"));
    assert!(!serialized.contains("CANARY_RESPONSE_BODY"));
    assert!(matches!(
        after_tool.kind,
        EventKind::ToolFinished {
            ref tool_name,
            target_summary: Some(ref tgt),
            ok: true,
            duration_ms: Some(44),
            ..
        } if tool_name == "replace" && tgt == "src/lib.rs"
    ));

    let after_agent = match parse_envelope(&make_env(
        AgentKind::Gemini,
        "AfterAgent",
        r#"{
            "session_id": "gem-1",
            "cwd": "/tmp/herdall",
            "hook_event_name": "AfterAgent",
            "prompt_response": "Finished refactoring the router."
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert!(matches!(
        after_agent.kind,
        EventKind::TurnFinished {
            outcome_preview: Some(ref out),
            fully_idle: Some(true),
            ..
        } if out == "Finished refactoring the router."
    ));
}

fn gemini_wait(json: &str) -> (WaitReason, Option<String>, Option<String>, String) {
    let ev = match parse_envelope(&make_env(AgentKind::Gemini, "Notification", json, EnvHints::default())) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    let dbg = format!("{ev:?}");
    match ev.kind {
        EventKind::WaitingForInput {
            reason,
            tool_name,
            target_summary,
            ..
        } => (reason, tool_name, target_summary, dbg),
        other => panic!("unexpected kind: {other:?}"),
    }
}

/// Pre-0.34 / hand-written notification shapes keep `legacy_notification_wait`: a
/// `ToolPermission` without `details.type` reads `details.tool_name` + `details.args`, and the
/// lowercase `question` type is a question wait.
#[test]
fn gemini_legacy_notification_shapes_keep_their_targets_and_reasons() {
    let (reason, tool, target, _) = gemini_wait(
        r#"{
            "session_id": "gem-1",
            "cwd": "/tmp/herdall",
            "hook_event_name": "Notification",
            "notification_type": "ToolPermission",
            "message": "Approve run_shell_command?",
            "details": {
                "tool_name": "run_shell_command",
                "args": { "command": "npm run deploy" }
            }
        }"#,
    );
    assert_eq!(reason, WaitReason::Permission);
    assert_eq!(tool.as_deref(), Some("run_shell_command"));
    assert_eq!(target.as_deref(), Some("npm run deploy"));

    let (reason, tool, target, _) = gemini_wait(
        r#"{
            "session_id": "gem-1",
            "cwd": "/tmp/herdall",
            "hook_event_name": "Notification",
            "notification_type": "question",
            "message": "Which environment should I deploy to?"
        }"#,
    );
    assert_eq!(reason, WaitReason::Question);
    assert_eq!(tool, None);
    assert_eq!(target, None);
}

/// Every Gemini 0.34 `details.type` (`hookSystem.js:17-54`) maps to the right wait and target.
/// File contents, diffs, info prompts and URLs are never read.
#[test]
fn gemini_tool_permission_notification_kinds_map_to_waits_and_targets() {
    let (reason, tool, target, dbg) = gemini_wait(include_str!("fixtures/gemini_notification_edit.json"));
    assert_eq!(reason, WaitReason::Permission);
    assert_eq!(tool, None);
    assert_eq!(target.as_deref(), Some("src/lib.rs"));
    for canary in ["CANARY_DIFF_BODY", "CANARY_ORIGINAL_CONTENT", "CANARY_NEW_CONTENT"] {
        assert!(!dbg.contains(canary), "{canary} leaked: {dbg}");
    }

    let (reason, tool, target, _) = gemini_wait(include_str!("fixtures/gemini_notification_mcp.json"));
    assert_eq!(reason, WaitReason::Permission);
    assert_eq!(tool.as_deref(), Some("create_pull_request"));
    assert_eq!(target.as_deref(), Some("github/create_pull_request"));

    let (reason, tool, target, dbg) = gemini_wait(include_str!("fixtures/gemini_notification_info.json"));
    assert_eq!(reason, WaitReason::Permission);
    assert_eq!(tool, None);
    assert_eq!(target.as_deref(), Some("WebFetch"));
    assert!(!dbg.contains("CANARY_INFO_PROMPT") && !dbg.contains("CANARY_URL"), "{dbg}");

    let (reason, tool, target, _) = gemini_wait(include_str!("fixtures/gemini_notification_ask_user.json"));
    assert_eq!(reason, WaitReason::Question);
    assert_eq!(tool, None);
    assert_eq!(target.as_deref(), Some("Ask User"));

    let (reason, tool, target, _) =
        gemini_wait(include_str!("fixtures/gemini_notification_exit_plan_mode.json"));
    assert_eq!(reason, WaitReason::Permission);
    assert_eq!(tool.as_deref(), Some("exit_plan_mode"));
    assert_eq!(target.as_deref(), Some("Ready to implement the router refactor?"));

    // An unknown future type gets only `{type, title}`: a permission wait titled by `title`.
    let unknown = include_str!("fixtures/gemini_notification_ask_user.json")
        .replace("\"ask_user\"", "\"some_future_kind\"");
    let (reason, _, target, _) = gemini_wait(&unknown);
    assert_eq!(reason, WaitReason::Permission);
    assert_eq!(target.as_deref(), Some("Ask User"));
}

/// AfterTool `tool_response.error` is an object `{message, type?}` (`tools.d.ts`); a failed tool
/// must report as failed, without reading `llmContent` or `returnDisplay`.
#[test]
fn gemini_after_tool_error_object_marks_the_tool_failed() {
    let ev = match parse_envelope(&make_env(
        AgentKind::Gemini,
        "AfterTool",
        include_str!("fixtures/gemini_after_tool_error.json"),
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    let dbg = format!("{ev:?}");
    assert!(!dbg.contains("CANARY_LLM_CONTENT") && !dbg.contains("CANARY_RETURN_DISPLAY"), "{dbg}");
    match ev.kind {
        EventKind::ToolFinished {
            ok, error_summary, ..
        } => {
            assert!(!ok);
            assert_eq!(error_summary.as_deref(), Some("Command exited with code 101"));
        }
        other => panic!("unexpected kind: {other:?}"),
    }

}

#[test]
fn opencode_parses_session_tool_permission_question_and_error() {
    let perm = match parse_envelope(&make_env(
        AgentKind::Opencode,
        "permission.asked",
        r#"{
            "event_type": "permission.asked",
            "cwd": "/tmp/herdall",
            "properties": {
                "sessionID": "oc-99",
                "permission": "bash",
                "title": "Run rm -rf dist?"
            }
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(perm.session_key, "opencode:oc-99");
    assert!(matches!(
        perm.kind,
        EventKind::WaitingForInput {
            reason: WaitReason::Permission,
            message_preview: Some(ref m),
            tool_name: Some(ref t),
            ..
        } if m == "Run rm -rf dist?" && t == "bash"
    ));

    let question = match parse_envelope(&make_env(
        AgentKind::Opencode,
        "question.asked",
        r#"{
            "event_type": "question.asked",
            "cwd": "/tmp/herdall",
            "properties": {
                "sessionID": "oc-99",
                "questions": [{ "question": "Use Postgres or SQLite?" }]
            }
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert!(matches!(
        question.kind,
        EventKind::WaitingForInput {
            reason: WaitReason::Question,
            message_preview: Some(ref m),
            ..
        } if m == "Use Postgres or SQLite?"
    ));

    let err = match parse_envelope(&make_env(
        AgentKind::Opencode,
        "session.error",
        r#"{
            "event_type": "session.error",
            "cwd": "/tmp/herdall",
            "properties": {
                "sessionID": "oc-99",
                "error": { "data": { "message": "Provider 429 rate limited" } }
            }
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert!(matches!(
        err.kind,
        EventKind::TurnFinished {
            error_summary: Some(ref e),
            ..
        } if e.contains("429")
    ));
}

/// OpenCode V1 `session.error` (`packages/schema/src/v1/session.ts` named errors): a user abort
/// is `MessageAbortedError`, an auto-compacting overflow is `ContextOverflowError` (OpenCode
/// continues), anything else is an error turn end.
#[test]
fn opencode_session_error_classifies_abort_overflow_and_api_errors() {
    let parse = |json: &str| parse_envelope(&make_env(AgentKind::Opencode, "session.error", json, EnvHints::default()));

    let aborted = match parse(include_str!("fixtures/opencode_session_error_aborted.json")) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(
        aborted.kind,
        EventKind::TurnFinished {
            termination_reason: Some("user_canceled".into()),
            error_summary: None,
            outcome_preview: None,
            fully_idle: Some(true),
        }
    );

    assert!(matches!(
        parse(include_str!("fixtures/opencode_session_error_context_overflow.json")),
        ParseOutcome::Ignored
    ));

    let api = match parse(include_str!("fixtures/opencode_session_error_api.json")) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    match &api.kind {
        EventKind::TurnFinished {
            termination_reason,
            error_summary: Some(summary),
            ..
        } => {
            assert_eq!(termination_reason.as_deref(), Some("error"));
            assert!(summary.contains("Too Many Requests"), "{summary}");
            assert!(summary.contains("429"), "{summary}");
            assert!(herdall::usage::is_quota_or_rate_limit_error(summary));
        }
        other => panic!("unexpected kind: {other:?}"),
    }
    let dbg = format!("{api:?}");
    assert!(!dbg.contains("CANARY"), "{dbg}");
}

#[test]
fn windsurf_parses_cascade_hooks_and_never_leaks_code_bodies() {
    let write_ev = match parse_envelope(&make_env(
        AgentKind::Windsurf,
        "post_write_code",
        r#"{
            "agent_action_name": "post_write_code",
            "trajectory_id": "traj-77",
            "execution_id": "exec-1",
            "tool_info": {
                "cwd": "/tmp/herdall",
                "file_path": "/tmp/herdall/src/main.rs",
                "edits": [{ "new_string": "CANARY_WINDSURF_BODY" }]
            }
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(write_ev.session_key, "windsurf:traj-77");
    assert_eq!(write_ev.surface, AgentSurface::Ide);
    let ser = serde_json::to_string(&write_ev).unwrap();
    assert!(!ser.contains("CANARY_WINDSURF_BODY"));
    assert!(matches!(
        write_ev.kind,
        EventKind::ToolFinished {
            ref tool_name,
            target_summary: Some(ref tgt),
            ok: true,
            ..
        } if tool_name == "write_code" && tgt == "src/main.rs"
    ));

    let cmd_fail = match parse_envelope(&make_env(
        AgentKind::Windsurf,
        "post_run_command",
        r#"{
            "agent_action_name": "post_run_command",
            "trajectory_id": "traj-77",
            "execution_id": "exec-2",
            "tool_info": {
                "cwd": "/tmp/herdall",
                "command_line": "cargo check",
                "exit_code": 101
            }
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert!(matches!(
        cmd_fail.kind,
        EventKind::ToolFinished {
            ok: false,
            error_summary: Some(ref e),
            ..
        } if e == "exit status 101"
    ));

    let done = match parse_envelope(&make_env(
        AgentKind::Windsurf,
        "post_cascade_response",
        r####"{
            "agent_action_name": "post_cascade_response",
            "trajectory_id": "traj-77",
            "tool_info": {
                "response": "### Planner Response\n\nUpdated auth middleware cleanly."
            }
        }"####,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert!(matches!(
        done.kind,
        EventKind::TurnFinished {
            outcome_preview: Some(ref out),
            fully_idle: Some(true),
            ..
        } if out == "Updated auth middleware cleanly."
    ));
}

#[test]
fn cline_parses_task_tools_followup_question_and_cancel() {
    let q = match parse_envelope(&make_env(
        AgentKind::Cline,
        "PreToolUse",
        r#"{
            "taskId": "task-42",
            "hookName": "PreToolUse",
            "workspaceRoots": ["/tmp/herdall"],
            "preToolUse": {
                "toolName": "ask_followup_question",
                "parameters": { "question": "Should I run the database migration?" }
            }
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(q.session_key, "cline:task-42");
    assert_eq!(q.surface, AgentSurface::Ide);
    assert!(matches!(
        q.kind,
        EventKind::WaitingForInput {
            reason: WaitReason::Question,
            message_preview: Some(ref m),
            tool_name: Some(ref t),
            ..
        } if m == "Should I run the database migration?" && t == "ask_followup_question"
    ));

    let post = match parse_envelope(&make_env(
        AgentKind::Cline,
        "PostToolUse",
        r#"{
            "taskId": "task-42",
            "hookName": "PostToolUse",
            "workspaceRoots": ["/tmp/herdall"],
            "postToolUse": {
                "toolName": "write_to_file",
                "parameters": { "path": "/tmp/herdall/src/app.ts", "content": "CANARY_CLINE_BODY" },
                "result": "CANARY_CLINE_RESULT",
                "success": true,
                "executionTimeMs": 92
            }
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    let ser = serde_json::to_string(&post).unwrap();
    assert!(!ser.contains("CANARY_CLINE_BODY"));
    assert!(!ser.contains("CANARY_CLINE_RESULT"));
    assert!(matches!(
        post.kind,
        EventKind::ToolFinished {
            ref tool_name,
            target_summary: Some(ref tgt),
            ok: true,
            duration_ms: Some(92),
            ..
        } if tool_name == "write_to_file" && tgt == "src/app.ts"
    ));

    let cancel = match parse_envelope(&make_env(
        AgentKind::Cline,
        "TaskCancel",
        r#"{"taskId":"task-42","hookName":"TaskCancel","workspaceRoots":["/tmp/herdall"]}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert!(matches!(
        cancel.kind,
        EventKind::TurnFinished {
            termination_reason: Some(ref r),
            fully_idle: Some(true),
            ..
        } if r == "user_canceled"
    ));
}

fn cline_kind(hint: &str, json: &str) -> EventKind {
    match parse_envelope(&make_env(AgentKind::Cline, hint, json, EnvHints::default())) {
        ParseOutcome::Parsed(ev) => {
            assert_eq!(ev.session_key, "cline:1766232000123");
            assert_eq!(ev.project_root.as_deref(), Some("/Users/dev/herdall"));
            assert_eq!(ev.model, None, "neither dialect carries a real model");
            let dbg = format!("{ev:?}");
            for canary in ["CANARY_USER_ID", "CANARY_TOOL_OUTPUT", "CANARY_TOOL_RESULT", "CANARY_STACK"] {
                assert!(!dbg.contains(canary), "{canary} leaked: {dbg}");
            }
            ev.kind
        }
        other => panic!("{hint}: expected Parsed, got {other:?}"),
    }
}

/// Cline sends two payload dialects: the VS Code proto JSON (`hookName` = the PascalCase file
/// name) and the SDK/CLI (`hookName` = the SDK event: `agent_start`, `tool_call`, …). Herdall's
/// script always passes the file name as `--event`, and both must yield the same events.
#[test]
fn cline_sdk_and_vscode_dialects_produce_the_same_canonical_events() {
    // (file name hint, SDK fixture, VS Code fixture or None when VS Code never fires it)
    let start = cline_kind("TaskStart", include_str!("fixtures/cline_sdk_agent_start.json"));
    assert_eq!(start, EventKind::SessionStarted);
    assert_eq!(start, cline_kind("TaskStart", include_str!("fixtures/cline_vscode_task_start.json")));
    assert_eq!(cline_kind("TaskResume", include_str!("fixtures/cline_sdk_agent_resume.json")), EventKind::SessionStarted);

    let prompt = cline_kind("UserPromptSubmit", include_str!("fixtures/cline_sdk_prompt_submit.json"));
    assert_eq!(
        prompt,
        EventKind::TurnStarted {
            prompt_preview: Some("Add retry logic to the webhook client".into()),
            invocation_num: None,
        }
    );
    assert_eq!(prompt, cline_kind("UserPromptSubmit", include_str!("fixtures/cline_vscode_user_prompt_submit.json")));

    match cline_kind("PreToolUse", include_str!("fixtures/cline_sdk_tool_call.json")) {
        EventKind::ToolStarted {
            tool_call_id,
            tool_name,
            target_summary,
        } => {
            assert_eq!(tool_call_id.as_deref(), Some("toolu_01A2b3C4d5E6f7G8"));
            assert_eq!(tool_name, "read_files");
            // SDK tools take arrays (`files`, `commands`) the shared target summarizer does not
            // read yet; the structured input must at least never leak as a raw JSON string.
            assert!(target_summary.as_deref().is_none_or(|t| !t.contains("[\\\"")), "{target_summary:?}");
        }
        other => panic!("unexpected: {other:?}"),
    }
    assert!(matches!(
        cline_kind("PreToolUse", include_str!("fixtures/cline_vscode_pre_tool_use.json")),
        EventKind::ToolStarted { ref tool_name, .. } if tool_name == "read_file"
    ));
    match cline_kind("PostToolUse", include_str!("fixtures/cline_sdk_tool_result.json")) {
        EventKind::ToolFinished {
            tool_call_id,
            ok,
            duration_ms,
            ..
        } => {
            assert_eq!(tool_call_id.as_deref(), Some("toolu_01A2b3C4d5E6f7G8"));
            assert!(ok);
            assert_eq!(duration_ms, Some(38));
        }
        other => panic!("unexpected: {other:?}"),
    }
    assert!(matches!(
        cline_kind("PostToolUse", include_str!("fixtures/cline_vscode_post_tool_use.json")),
        EventKind::ToolFinished { ok: true, duration_ms: Some(38), .. }
    ));

    // The SDK question tool is `ask_question`; VS Code's is `ask_followup_question`.
    for (json, tool) in [
        (include_str!("fixtures/cline_sdk_ask_question.json"), "ask_question"),
        (include_str!("fixtures/cline_vscode_ask_followup_question.json"), "ask_followup_question"),
    ] {
        assert_eq!(
            cline_kind("PreToolUse", json),
            EventKind::WaitingForInput {
                reason: WaitReason::Question,
                message_preview: Some("Should retries use exponential backoff?".into()),
                tool_name: Some(tool.into()),
                target_summary: None,
            }
        );
    }

    let done = EventKind::TurnFinished {
        termination_reason: Some("completed".into()),
        error_summary: None,
        outcome_preview: Some("Added exponential backoff retries to the webhook client.".into()),
        fully_idle: Some(true),
    };
    assert_eq!(cline_kind("TaskComplete", include_str!("fixtures/cline_sdk_agent_end.json")), done);
    assert_eq!(cline_kind("TaskComplete", include_str!("fixtures/cline_vscode_task_complete.json")), done);

    let canceled = EventKind::TurnFinished {
        termination_reason: Some("user_canceled".into()),
        error_summary: None,
        outcome_preview: None,
        fully_idle: Some(true),
    };
    assert_eq!(cline_kind("TaskCancel", include_str!("fixtures/cline_sdk_agent_abort.json")), canceled);
    assert_eq!(cline_kind("TaskCancel", include_str!("fixtures/cline_vscode_task_cancel.json")), canceled);

    match cline_kind("TaskError", include_str!("fixtures/cline_sdk_agent_error.json")) {
        EventKind::TurnFinished {
            termination_reason,
            error_summary: Some(err),
            fully_idle: Some(true),
            ..
        } => {
            // A CLI provider error is a stop_failure the quota classifier reads (Baton Pass).
            assert_eq!(termination_reason.as_deref(), Some("stop_failure"));
            assert_eq!(err, "429 Too Many Requests: rate limit exceeded");
            assert!(herdall::usage::is_quota_or_rate_limit_error(&err));
        }
        other => panic!("unexpected: {other:?}"),
    }

    // Without a usable `--event` hint, the SDK `hookName` alone still maps.
    for (json, expected_start) in [
        (include_str!("fixtures/cline_sdk_agent_start.json"), true),
        (include_str!("fixtures/cline_sdk_prompt_submit.json"), false),
    ] {
        let kind = cline_kind("", json);
        assert_eq!(matches!(kind, EventKind::SessionStarted), expected_start, "{kind:?}");
    }
    assert_eq!(cline_kind("", include_str!("fixtures/cline_sdk_agent_end.json")), done);
    assert_eq!(cline_kind("", include_str!("fixtures/cline_sdk_agent_abort.json")), canceled);
    let shutdown = include_str!("fixtures/cline_sdk_agent_abort.json")
        .replace("\"agent_abort\"", "\"session_shutdown\"");
    assert!(matches!(cline_kind("", &shutdown), EventKind::SessionEnded { .. }));
}

#[test]
fn claude_statusline_and_opencode_message_updated_parse_as_telemetry() {
    // Claude StatusLine with object model.id, current_usage (ignoring cumulative total_input_tokens),
    // rate_limits, and cost
    let cl_sl = parse_envelope(&make_env(
        AgentKind::Claude,
        "StatusLine",
        r#"{
            "hook_event_name": "StatusLine",
            "session_id": "cl-sl-1",
            "model": { "id": "claude-sonnet-4-5" },
            "context_window": {
                "total_input_tokens": 999999,
                "current_usage": {
                    "input_tokens": 12000,
                    "cache_creation_input_tokens": 8000,
                    "cache_read_input_tokens": 100000
                },
                "context_window_size": 200000,
                "used_percentage": 60.0
            },
            "rate_limits": {
                "five_hour": { "used_percentage": 24.0, "resets_at": 1800000000 },
                "seven_day": { "used_percentage": 42.0, "resets_at": "2026-12-16T00:00:00Z" }
            },
            "cost": { "total_cost_usd": 1.45 }
        }"#,
        EnvHints::default(),
    ));
    match cl_sl {
        ParseOutcome::Telemetry {
            session_key,
            agent,
            model,
            usage,
            quota,
            ..
        } => {
            assert_eq!(session_key.as_deref(), Some("claude:cl-sl-1"));
            assert_eq!(agent, AgentKind::Claude);
            assert_eq!(model.as_deref(), Some("claude-sonnet-4-5"));
            let u = usage.unwrap();
            assert_eq!(u.context_tokens, Some(120_000));
            assert_eq!(u.context_window_tokens, Some(200_000));
            assert_eq!(u.context_used_pct, Some(60));
            assert_eq!(u.cost_usd_micros, Some(1_450_000));
            let q = quota.unwrap();
            assert_eq!(q.agent, AgentKind::Claude);
            assert_eq!(q.windows.len(), 2);
            assert_eq!(q.windows[0].label, "5h");
            assert_eq!(q.windows[0].remaining_pct, 76);
            assert_eq!(q.windows[1].label, "7d");
            assert_eq!(q.windows[1].remaining_pct, 58);
        }
        other => panic!("expected Telemetry, got {other:?}"),
    }

    // Claude StatusLine without session_id still yields quota-only Telemetry (never Dropped)
    let cl_quota_only = parse_envelope(&make_env(
        AgentKind::Claude,
        "StatusLine",
        r#"{"hook_event_name":"StatusLine","rate_limits":{"five_hour":{"used_percentage":10.0}},"cost":{"total_cost_usd":0.0}}"#,
        EnvHints::default(),
    ));
    match cl_quota_only {
        ParseOutcome::Telemetry {
            session_key,
            usage,
            quota,
            ..
        } => {
            assert!(session_key.is_none());
            assert!(usage.is_none(), "zero cost must not produce Some(usage)");
            assert_eq!(quota.unwrap().windows[0].remaining_pct, 90);
        }
        other => panic!("expected quota-only Telemetry, got {other:?}"),
    }

    // OpenCode message.updated uses info.sessionID (NEVER info.id message ID!)
    let oc = parse_envelope(&make_env(
        AgentKind::Opencode,
        "message.updated",
        r#"{
            "event_type": "message.updated",
            "properties": {
                "info": {
                    "id": "msg_999_wrong",
                    "sessionID": "ses_real_42",
                    "role": "assistant",
                    "modelID": "claude-opus-4-6",
                    "tokens": {
                        "input": 40000,
                        "output": 1200,
                        "cache": { "read": 50000, "write": 10000 }
                    },
                    "cost": 0.85
                }
            }
        }"#,
        EnvHints::default(),
    ));
    match oc {
        ParseOutcome::Telemetry {
            session_key,
            agent,
            model,
            usage,
            quota,
            ..
        } => {
            assert_eq!(session_key.as_deref(), Some("opencode:ses_real_42"));
            assert_eq!(agent, AgentKind::Opencode);
            assert_eq!(model.as_deref(), Some("claude-opus-4-6"));
            let u = usage.unwrap();
            assert_eq!(u.context_tokens, Some(100_000));
            assert_eq!(u.context_window_tokens, Some(1_000_000));
            assert_eq!(u.context_used_pct, Some(10));
            assert_eq!(u.cost_usd_micros, Some(850_000));
            assert!(quota.is_none());
        }
        other => panic!("expected OpenCode Telemetry, got {other:?}"),
    }
}

#[test]
fn antigravity_and_opencode_extract_parent_session_keys_and_labels() {
    // Antigravity child extracts parent_session_key; root self-reference stays None
    let ag_child = match parse_envelope(&make_env(
        AgentKind::Antigravity,
        "SessionStart",
        r#"{"hookEventName":"SessionStart","conversationId":"child-7","rootConversationId":"root-1","cwd":"/tmp/herdall"}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(
        ag_child.parent_session_key.as_deref(),
        Some("antigravity:root-1")
    );

    let ag_root = match parse_envelope(&make_env(
        AgentKind::Antigravity,
        "SessionStart",
        r#"{"hookEventName":"SessionStart","conversationId":"root-1","rootConversationId":"root-1","cwd":"/tmp/herdall"}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert!(ag_root.parent_session_key.is_none());

    // OpenCode session.created extracts properties.info.{parentID, title}; session.idle emits fully_idle: None
    let oc_child = match parse_envelope(&make_env(
        AgentKind::Opencode,
        "session.created",
        r#"{"event":"session.created","properties":{"info":{"id":"oc-c","parentID":"oc-p","directory":"/tmp/herdall","title":"Security Auditor"}}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(oc_child.parent_session_key.as_deref(), Some("opencode:oc-p"));
    assert_eq!(oc_child.subagent_label_hint.as_deref(), Some("Security Auditor"));

    let oc_idle = match parse_envelope(&make_env(
        AgentKind::Opencode,
        "session.idle",
        r#"{"event":"session.idle","properties":{"sessionID":"oc-p"}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert!(matches!(
        oc_idle.kind,
        EventKind::TurnFinished { fully_idle: None, .. }
    ));
}

#[test]
fn parses_antigravity_statusline_quota_context_and_waiting_signals() {
    use herdall::adapters::TelemetryWaitingSignal;

    // 1. Live Antigravity CLI Gemini statusLine with quota, context window, and tool confirmation
    let ag_confirm = parse_envelope(&make_env(
        AgentKind::Antigravity,
        "StatusLine",
        r#"{
            "hookEventName": "StatusLine",
            "conversationId": "ag-conv-1",
            "model": {"id": "Gemini 4 Neon (XHigh)", "display_name": "Gemini 4 Neon (XHigh)"},
            "context_window": {
                "context_window_size": 1048576,
                "used_percentage": 14.24,
                "current_usage": {
                    "input_tokens": 63382,
                    "cache_creation_input_tokens": 0,
                    "cache_read_input_tokens": 20857
                }
            },
            "quota": {
                "gemini-5h": {"remaining_fraction": 0.54189485, "reset_time": "2026-12-11T22:26:24Z"},
                "gemini-weekly": {"remaining_fraction": 0.33008978, "reset_time": "2026-12-15T09:46:58Z"},
                "3p-5h": {"remaining_fraction": 1.0},
                "3p-weekly": {"remaining_fraction": 1.0, "reset_time": "2026-12-14T21:26:43Z"}
            },
            "agent_state": "working",
            "tool_confirmation_pending": true
        }"#,
        EnvHints::default(),
    ));
    match ag_confirm {
        ParseOutcome::Telemetry {
            session_key,
            agent,
            model,
            usage,
            quota,
            waiting_signal,
            ..
        } => {
            assert_eq!(session_key.as_deref(), Some("antigravity:ag-conv-1"));
            assert_eq!(agent, AgentKind::Antigravity);
            assert_eq!(model.as_deref(), Some("Gemini 4 Neon (XHigh)"));
            let u = usage.unwrap();
            assert_eq!(u.context_tokens, Some(84_239));
            assert_eq!(u.context_window_tokens, Some(1_048_576));
            assert_eq!(u.context_used_pct, Some(14));
            let q = quota.unwrap();
            assert_eq!(q.agent, AgentKind::Antigravity);
            assert_eq!(q.windows.len(), 2);
            assert_eq!(q.windows[0].label, "5h");
            assert_eq!(q.windows[0].remaining_pct, 54);
            assert!(q.windows[0].resets_at_ms.is_some());
            assert_eq!(q.windows[1].label, "7d");
            assert_eq!(q.windows[1].remaining_pct, 33);
            assert!(matches!(
                waiting_signal,
                Some(TelemetryWaitingSignal::Waiting {
                    reason: WaitReason::Permission,
                    ..
                })
            ));
        }
        other => panic!("expected Antigravity Telemetry, got {other:?}"),
    }

    // 2. 3P model selects 3p-* quota buckets, and `reviewing` emits Question waiting signal
    let ag_3p = parse_envelope(&make_env(
        AgentKind::Antigravity,
        "StatusLine",
        r#"{
            "hookEventName": "StatusLine",
            "conversationId": "ag-conv-2",
            "model": "Claude Opus 5.5",
            "quota": {
                "gemini-5h": {"remaining_fraction": 0.2},
                "3p-5h": {"remaining_fraction": 0.88, "reset_in_seconds": 3600},
                "3p-weekly": {"remaining_fraction": 0.91}
            },
            "agent_state": "reviewing"
        }"#,
        EnvHints::default(),
    ));
    match ag_3p {
        ParseOutcome::Telemetry {
            quota,
            waiting_signal,
            ..
        } => {
            let q = quota.unwrap();
            assert_eq!(q.windows[0].label, "5h");
            assert_eq!(q.windows[0].remaining_pct, 88);
            assert_eq!(q.windows[1].label, "7d");
            assert_eq!(q.windows[1].remaining_pct, 91);
            assert!(matches!(
                waiting_signal,
                Some(TelemetryWaitingSignal::Waiting {
                    reason: WaitReason::Question,
                    ..
                })
            ));
        }
        other => panic!("expected Antigravity 3P Telemetry, got {other:?}"),
    }

    // 3. Empty conversationId still yields global quota-only Telemetry (never Dropped)
    let ag_empty_conv = parse_envelope(&make_env(
        AgentKind::Antigravity,
        "StatusLine",
        r#"{
            "hookEventName": "StatusLine",
            "conversationId": "",
            "quota": {
                "gemini-5h": {"remaining_fraction": 0.6},
                "gemini-weekly": {"remaining_fraction": 0.4, "disabled": true}
            },
            "agent_state": "idle"
        }"#,
        EnvHints::default(),
    ));
    match ag_empty_conv {
        ParseOutcome::Telemetry {
            session_key,
            quota,
            waiting_signal,
            ..
        } => {
            assert!(session_key.is_none());
            let q = quota.unwrap();
            // Disabled bucket MUST be skipped
            assert_eq!(q.windows.len(), 1);
            assert_eq!(q.windows[0].label, "5h");
            assert_eq!(q.windows[0].remaining_pct, 60);
            assert_eq!(
                waiting_signal,
                Some(TelemetryWaitingSignal::ClearIfTelemetryWaitToIdle)
            );
        }
        other => panic!("expected global Antigravity Telemetry, got {other:?}"),
    }
}

#[test]
fn extract_explicit_parent_key_wired_across_all_nine_adapters_with_self_guard() {
    use herdall::adapters::extract_explicit_parent_key;
    use serde_json::json;

    // 1. Direct helper tests: nested OpenCode keys, top-level keys, env fallback, cross-agent, self-guard
    let oc_nested = json!({
        "properties": {
            "info": { "parentID": "oc-info-parent" },
            "parentId": "oc-prop-parent"
        },
        "parent_session_id": "oc-top-parent"
    });
    assert_eq!(
        extract_explicit_parent_key(
            AgentKind::Opencode,
            "oc-child",
            oc_nested.as_object().unwrap(),
            &EnvHints::default()
        )
        .as_deref(),
        Some("opencode:oc-info-parent")
    );

    let cross_agent_payload = json!({ "parentSessionId": "claude:root-99" });
    assert_eq!(
        extract_explicit_parent_key(
            AgentKind::Codex,
            "codex-child",
            cross_agent_payload.as_object().unwrap(),
            &EnvHints::default()
        )
        .as_deref(),
        Some("claude:root-99")
    );

    // Self-parent guard on Antigravity stop fixture where rootConversationId == conversationId
    let ag_stop_val: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/antigravity_stop.json")).unwrap();
    assert_eq!(
        extract_explicit_parent_key(
            AgentKind::Antigravity,
            "f858eb5e-17e2-471c-8990-b31c6da0a3dd",
            ag_stop_val.as_object().unwrap(),
            &EnvHints::default()
        ),
        None
    );

    // Self-parent in rootConversationId still allows cross-agent env_hints.parent_session_key fallback
    let env_parent = EnvHints {
        parent_session_key: Some("claude:orchestrator-1".into()),
        ..Default::default()
    };
    assert_eq!(
        extract_explicit_parent_key(
            AgentKind::Antigravity,
            "f858eb5e-17e2-471c-8990-b31c6da0a3dd",
            ag_stop_val.as_object().unwrap(),
            &env_parent
        )
        .as_deref(),
        Some("claude:orchestrator-1")
    );

    // 2. Wired across ALL 9 adapters
    let cases: &[(AgentKind, &str, &str, Option<&str>, &str)] = &[
        (
            AgentKind::Antigravity,
            "SessionStart",
            r#"{"hookEventName":"SessionStart","conversationId":"ag-c","rootConversationId":"ag-p","cwd":"/repo"}"#,
            None,
            "antigravity:ag-p",
        ),
        (
            AgentKind::Opencode,
            "session.created",
            r#"{"event_type":"session.created","properties":{"info":{"id":"oc-c","parentId":"oc-p","directory":"/repo"}}}"#,
            None,
            "opencode:oc-p",
        ),
        (
            AgentKind::Claude,
            "SessionStart",
            r#"{"hook_event_name":"SessionStart","session_id":"cl-c","cwd":"/repo"}"#,
            Some("antigravity:ag-root"),
            "antigravity:ag-root",
        ),
        (
            AgentKind::Codex,
            "SessionStart",
            r#"{"hook_event_name":"SessionStart","session_id":"cx-c","parent_session_id":"cx-p","cwd":"/repo"}"#,
            None,
            "codex:cx-p",
        ),
        (
            AgentKind::Grok,
            "SessionStart",
            r#"{"hookEventName":"SessionStart","sessionId":"gk-c","parentSessionId":"gk-p","cwd":"/repo"}"#,
            None,
            "grok:gk-p",
        ),
        (
            AgentKind::Gemini,
            "SessionStart",
            r#"{"hook_event_name":"SessionStart","session_id":"gm-c","parentId":"gm-p","cwd":"/repo"}"#,
            None,
            "gemini:gm-p",
        ),
        (
            AgentKind::Windsurf,
            "pre_run_command",
            r#"{"agent_action_name":"pre_run_command","trajectory_id":"ws-c","parent_session_id":"ws-p","tool_info":{"cwd":"/repo","command_line":"ls"}}"#,
            None,
            "windsurf:ws-p",
        ),
        (
            AgentKind::Cline,
            "TaskStart",
            r#"{"hookName":"TaskStart","taskId":"cn-c","parentConversationId":"cn-p","workspaceRoots":["/repo"]}"#,
            None,
            "cline:cn-p",
        ),
        (
            AgentKind::Custom,
            "session_started",
            r#"{"jsonrpc":"2.0","method":"session/new","params":{"sessionId":"zed-c","parentSessionId":"zed-p","cwd":"/repo"}}"#,
            None,
            "custom:acp-zed-p",
        ),
    ];

    for (agent, hint, payload, env_pk, expected_parent) in cases {
        let hints = EnvHints {
            parent_session_key: env_pk.map(str::to_string),
            ..Default::default()
        };
        let parsed = match parse_envelope(&make_env(*agent, hint, payload, hints)) {
            ParseOutcome::Parsed(ev) => ev,
            other => panic!("expected Parsed for {agent:?}, got {other:?}"),
        };
        assert_eq!(
            parsed.parent_session_key.as_deref(),
            Some(*expected_parent),
            "parent mismatch for {agent:?}"
        );
    }

    // ACP cross-agent env_hints parent & self-guard
    let acp_env_parsed = match parse_envelope(&make_env(
        AgentKind::Custom,
        "session_started",
        r#"{"jsonrpc":"2.0","method":"session/new","params":{"sessionId":"zed-1","parentSessionId":"zed-1","cwd":"/repo"}}"#,
        EnvHints {
            parent_session_key: Some("claude:root-acp".into()),
            ..Default::default()
        },
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed for ACP, got {other:?}"),
    };
    assert_eq!(
        acp_env_parsed.parent_session_key.as_deref(),
        Some("claude:root-acp")
    );

    // 3. project_root_hint fallback in claude, codex, gemini, windsurf (prefers hint over cwd, payload project_root wins)
    let root_hint = EnvHints {
        project_root_hint: Some("/Users/dev/monorepo".into()),
        ..Default::default()
    };
    let cl_sub = match parse_envelope(&make_env(
        AgentKind::Claude,
        "PreToolUse",
        r#"{"hook_event_name":"PreToolUse","session_id":"s1","cwd":"/Users/dev/monorepo/api","tool_name":"Read","tool_input":{"file_path":"/Users/dev/monorepo/api/src/lib.rs"}}"#,
        root_hint.clone(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(cl_sub.project_root.as_deref(), Some("/Users/dev/monorepo"));
    assert_eq!(cl_sub.cwd.as_deref(), Some("/Users/dev/monorepo/api"));

    let cl_explicit = match parse_envelope(&make_env(
        AgentKind::Claude,
        "SessionStart",
        r#"{"hook_event_name":"SessionStart","session_id":"s1","cwd":"/Users/dev/monorepo/api","project_root":"/Users/dev/explicit"}"#,
        root_hint.clone(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(cl_explicit.project_root.as_deref(), Some("/Users/dev/explicit"));

    for (agent, hint, payload) in [
        (
            AgentKind::Codex,
            "SessionStart",
            r#"{"hook_event_name":"SessionStart","session_id":"cx1","cwd":"/Users/dev/monorepo/api"}"#,
        ),
        (
            AgentKind::Gemini,
            "SessionStart",
            r#"{"hook_event_name":"SessionStart","session_id":"gm1","cwd":"/Users/dev/monorepo/api"}"#,
        ),
        (
            AgentKind::Windsurf,
            "pre_read_code",
            r#"{"agent_action_name":"pre_read_code","trajectory_id":"ws1","tool_info":{"file_path":"/Users/dev/monorepo/api/src/main.rs"}}"#,
        ),
    ] {
        let ev = match parse_envelope(&make_env(agent, hint, payload, root_hint.clone())) {
            ParseOutcome::Parsed(ev) => ev,
            other => panic!("unexpected for {agent:?}: {other:?}"),
        };
        assert_eq!(
            ev.project_root.as_deref(),
            Some("/Users/dev/monorepo"),
            "project_root_hint fallback failed for {agent:?}"
        );
    }

    // 4. Regression: unrelated cwd & root "/" must reject project_root_hint; BiDi in hint is stripped
    let unrelated_hint = EnvHints {
        project_root_hint: Some("/Users/dev/other-repo".into()),
        ..Default::default()
    };
    let cl_unrelated = match parse_envelope(&make_env(
        AgentKind::Claude,
        "SessionStart",
        r#"{"hook_event_name":"SessionStart","session_id":"s2","cwd":"/Users/dev/monorepo/api"}"#,
        unrelated_hint,
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(
        cl_unrelated.project_root.as_deref(),
        Some("/Users/dev/monorepo/api"),
        "unrelated project_root_hint must not hijack cwd"
    );

    let root_slash_hint = EnvHints {
        project_root_hint: Some("/".into()),
        ..Default::default()
    };
    let cl_root_slash = match parse_envelope(&make_env(
        AgentKind::Claude,
        "SessionStart",
        r#"{"hook_event_name":"SessionStart","session_id":"s3","cwd":"/Users/dev/monorepo/api"}"#,
        root_slash_hint,
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(
        cl_root_slash.project_root.as_deref(),
        Some("/Users/dev/monorepo/api"),
        "root '/' project_root_hint must be rejected"
    );

    let bidi_hint = EnvHints {
        project_root_hint: Some("\u{202E}/Users/dev/monorepo\n".into()),
        ..Default::default()
    };
    let cl_bidi_hint = match parse_envelope(&make_env(
        AgentKind::Claude,
        "SessionStart",
        r#"{"hook_event_name":"SessionStart","session_id":"s4","cwd":"/Users/dev/monorepo/api"}"#,
        bidi_hint,
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(
        cl_bidi_hint.project_root.as_deref(),
        Some("/Users/dev/monorepo")
    );

    // 5. Regression: malformed colon values, bare env_hints, BiDi, secrets & overlong parent keys
    for bad in [":", "claude:", ":abc", "https://example.com/foo", "unknown:123"] {
        let bad_payload = json!({ "parent_session_id": bad });
        assert_eq!(
            extract_explicit_parent_key(
                AgentKind::Claude,
                "s1",
                bad_payload.as_object().unwrap(),
                &EnvHints::default()
            ),
            None,
            "malformed payload parent_session_id={bad:?} must be rejected"
        );
        let bad_env = EnvHints {
            parent_session_key: Some(bad.into()),
            ..Default::default()
        };
        assert_eq!(
            extract_explicit_parent_key(
                AgentKind::Claude,
                "s1",
                json!({}).as_object().unwrap(),
                &bad_env
            ),
            None,
            "malformed env_hints.parent_session_key={bad:?} must be rejected"
        );
    }

    // Bare (unprefixed) env_hints.parent_session_key must NOT be silently re-prefixed
    let bare_env = EnvHints {
        parent_session_key: Some("unprefixed-bare-id".into()),
        ..Default::default()
    };
    assert_eq!(
        extract_explicit_parent_key(
            AgentKind::Claude,
            "s1",
            json!({}).as_object().unwrap(),
            &bare_env
        ),
        None
    );

    // BiDi stripped, secrets redacted, and length capped <= 128 chars on parent keys
    let secret_parent = json!({
        "parent_session_id": "\u{202E}claude:parent-sk-proj-1234567890abcdef"
    });
    let pk_sec = extract_explicit_parent_key(
        AgentKind::Codex,
        "cx-1",
        secret_parent.as_object().unwrap(),
        &EnvHints::default(),
    )
    .unwrap();
    assert!(!pk_sec.contains('\u{202E}'));
    assert!(!pk_sec.contains("sk-proj-1234567890abcdef"));
    assert_eq!(pk_sec, "claude:parent-[REDACTED]");

    let huge_parent = json!({ "parent_session_id": "p".repeat(200) });
    let pk_huge = extract_explicit_parent_key(
        AgentKind::Claude,
        "cl-1",
        huge_parent.as_object().unwrap(),
        &EnvHints::default(),
    )
    .unwrap();
    assert_eq!(pk_huge.chars().count(), 128);

    // ACP regression: BiDi stripped BEFORE ':' / 'acp-' check, and malformed 'claude:' rejected
    let acp_bidi_cross = match parse_envelope(&make_env(
        AgentKind::Custom,
        "session_started",
        r#"{"jsonrpc":"2.0","method":"session/new","params":{"sessionId":"zed-2","parentSessionId":"\u202Eclaude:root-7","cwd":"/repo"}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(
        acp_bidi_cross.parent_session_key.as_deref(),
        Some("claude:root-7")
    );

    let acp_bidi_acp = match parse_envelope(&make_env(
        AgentKind::Custom,
        "session_started",
        r#"{"jsonrpc":"2.0","method":"session/new","params":{"sessionId":"zed-2","parentSessionId":"\u202Eacp-zed-1","cwd":"/repo"}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(
        acp_bidi_acp.parent_session_key.as_deref(),
        Some("custom:acp-zed-1")
    );

    let acp_malformed = match parse_envelope(&make_env(
        AgentKind::Custom,
        "session_started",
        r#"{"jsonrpc":"2.0","method":"session/new","params":{"sessionId":"zed-2","parentSessionId":"claude:","cwd":"/repo"}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(acp_malformed.parent_session_key, None);
}

#[test]
fn subagent_start_labels_and_native_subagent_id_extraction() {
    // Reordered SubagentStart labels: semantic description/label/role win over generic agent_type/subagent_type
    let cl_sub = match parse_envelope(&make_env(
        AgentKind::Claude,
        "SubagentStart",
        r#"{"hook_event_name":"SubagentStart","session_id":"s1","agent_id":"a1","agent_type":"general-purpose","description":"Audit OAuth handlers"}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert!(matches!(
        cl_sub.kind,
        EventKind::SubagentStarted {
            subagent_id: Some(ref id),
            label: Some(ref lbl)
        } if id == "a1" && lbl == "Audit OAuth handlers"
    ));

    let cx_sub = match parse_envelope(&make_env(
        AgentKind::Codex,
        "SubagentStart",
        r#"{"hook_event_name":"SubagentStart","session_id":"s1","agent_id":"a2","agent_type":"workflow-subagent","role":"DB Reviewer","description":"Check SQL migrations"}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert!(matches!(
        cx_sub.kind,
        EventKind::SubagentStarted { label: Some(ref lbl), .. } if lbl == "Check SQL migrations"
    ));

    let gk_sub = match parse_envelope(&make_env(
        AgentKind::Grok,
        "SubagentStart",
        r#"{"hookEventName":"SubagentStart","sessionId":"s1","subagentId":"a3","subagent_type":"general-purpose","agent_type":"worker","description":"Fix flaky parser test","task":"Run suite"}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert!(matches!(
        gk_sub.kind,
        EventKind::SubagentStarted { label: Some(ref lbl), .. } if lbl == "Fix flaky parser test"
    ));

    // Native subagent_id on PreToolUse, PostToolUse, PostToolUseFailure, PermissionRequest, Notification, Elicitation
    let cl_pre = match parse_envelope(&make_env(
        AgentKind::Claude,
        "PreToolUse",
        r#"{"hook_event_name":"PreToolUse","session_id":"s1","agent_id":"  sub-cl-1\u202E  ","tool_name":"Bash","tool_input":{"command":"cargo test"}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(cl_pre.subagent_id.as_deref(), Some("sub-cl-1"));

    let cl_perm = match parse_envelope(&make_env(
        AgentKind::Claude,
        "PermissionRequest",
        r#"{"hook_event_name":"PermissionRequest","session_id":"s1","subagentId":"sub-perm-2","tool_name":"Bash","tool_input":{"command":"rm -rf dist"}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(cl_perm.subagent_id.as_deref(), Some("sub-perm-2"));

    let cl_elic = match parse_envelope(&make_env(
        AgentKind::Claude,
        "Elicitation",
        r#"{"hook_event_name":"Elicitation","session_id":"s1","agentId":"sub-el-3","message":"Choose region"}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(cl_elic.subagent_id.as_deref(), Some("sub-el-3"));

    let long_id = "x".repeat(200);
    let cx_post_fail = match parse_envelope(&make_env(
        AgentKind::Codex,
        "PostToolUseFailure",
        &format!(
            r#"{{"hook_event_name":"PostToolUseFailure","session_id":"s1","subagent_id":"{long_id}","tool_name":"Bash","error":"boom"}}"#
        ),
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(
        cx_post_fail.subagent_id.as_deref().map(|s| s.chars().count()),
        Some(128)
    );

    let gk_post = match parse_envelope(&make_env(
        AgentKind::Grok,
        "postToolUse",
        r#"{"hookEventName":"postToolUse","sessionId":"s1","agentId":"gk-sub-9","toolName":"Read","toolInput":{"file_path":"/repo/a.rs"}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(gk_post.subagent_id.as_deref(), Some("gk-sub-9"));

    // Stop must NOT attach subagent_id
    let cl_stop = match parse_envelope(&make_env(
        AgentKind::Claude,
        "Stop",
        r#"{"hook_event_name":"Stop","session_id":"s1","agent_id":"should-ignore"}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(cl_stop.subagent_id, None);
}

#[test]
fn tool_human_summary_populated_across_adapters_without_altering_approval_targets() {
    // 1. Antigravity PostToolUse: toolSummary populates tool_human_summary while target_summary keeps raw CommandLine
    let ag_post = match parse_envelope(&make_env(
        AgentKind::Antigravity,
        "PostToolUse",
        r#"{
            "conversationId": "ag-1",
            "hookEventName": "PostToolUse",
            "toolCall": {
                "id": "t1",
                "name": "run_command",
                "args": { "CommandLine": "cargo clippy --all-targets", "toolSummary": "Run clippy lints" }
            }
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(ag_post.tool_human_summary.as_deref(), Some("Run clippy lints"));
    assert!(matches!(
        ag_post.kind,
        EventKind::ToolFinished { target_summary: Some(ref t), .. } if t == "cargo clippy --all-targets"
    ));

    // 2. Claude PreToolUse populates tool_human_summary, while PermissionRequest keeps raw target_summary and None tool_human_summary
    let cl_pre = match parse_envelope(&make_env(
        AgentKind::Claude,
        "PreToolUse",
        r#"{"hook_event_name":"PreToolUse","session_id":"c1","tool_name":"Bash","tool_input":{"command":"rm -rf build","description":"Clean build dir"}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(cl_pre.tool_human_summary.as_deref(), Some("Clean build dir"));
    assert!(matches!(
        cl_pre.kind,
        EventKind::ToolStarted { target_summary: Some(ref t), .. } if t == "rm -rf build"
    ));

    let cl_perm = match parse_envelope(&make_env(
        AgentKind::Claude,
        "PermissionRequest",
        r#"{"hook_event_name":"PermissionRequest","session_id":"c1","tool_name":"Bash","tool_input":{"command":"rm -rf build","description":"Clean build dir"}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(cl_perm.tool_human_summary, None);
    assert!(matches!(
        cl_perm.kind,
        EventKind::WaitingForInput { target_summary: Some(ref t), .. } if t == "rm -rf build"
    ));

    // 3. Codex, Grok, Gemini, Windsurf, Cline
    let cx_pre = match parse_envelope(&make_env(
        AgentKind::Codex,
        "PreToolUse",
        r#"{"hook_event_name":"PreToolUse","session_id":"x1","tool_name":"Bash","tool_input":{"command":"cargo test","description":"Run Rust tests"}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(cx_pre.tool_human_summary.as_deref(), Some("Run Rust tests"));

    let gk_pre = match parse_envelope(&make_env(
        AgentKind::Grok,
        "PreToolUse",
        r#"{"hookEventName":"PreToolUse","sessionId":"g1","toolName":"Bash","toolInput":{"command":"npm test","description":"Run frontend tests"}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(gk_pre.tool_human_summary.as_deref(), Some("Run frontend tests"));

    let gm_pre = match parse_envelope(&make_env(
        AgentKind::Gemini,
        "BeforeTool",
        r#"{"hook_event_name":"BeforeTool","session_id":"gm1","tool_name":"run_shell_command","tool_input":{"command":"pytest","description":"Run Python tests"}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(gm_pre.tool_human_summary.as_deref(), Some("Run Python tests"));

    let ws_pre = match parse_envelope(&make_env(
        AgentKind::Windsurf,
        "pre_run_command",
        r#"{"agent_action_name":"pre_run_command","trajectory_id":"w1","tool_info":{"command_line":"cargo check","description":"Typecheck workspace"}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(ws_pre.tool_human_summary.as_deref(), Some("Typecheck workspace"));

    let cn_pre = match parse_envelope(&make_env(
        AgentKind::Cline,
        "PreToolUse",
        r#"{"hookName":"PreToolUse","taskId":"t1","preToolUse":{"toolName":"execute_command","parameters":{"command":"go test ./...","description":"Run Go tests"}}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(cn_pre.tool_human_summary.as_deref(), Some("Run Go tests"));

    // 4. OpenCode: tool.execute.before uses args.description, tool.execute.after uses top-level title
    let oc_before = match parse_envelope(&make_env(
        AgentKind::Opencode,
        "tool.execute.before",
        r#"{"event_type":"tool.execute.before","session_id":"oc1","tool":"bash","args":{"command":"cargo fmt --check","description":"Check Rust formatting"}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(
        oc_before.tool_human_summary.as_deref(),
        Some("Check Rust formatting")
    );

    let oc_after = match parse_envelope(&make_env(
        AgentKind::Opencode,
        "tool.execute.after",
        r#"{"event_type":"tool.execute.after","session_id":"oc1","tool":"bash","title":"Checked Rust formatting","args":{"command":"cargo fmt --check"}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(
        oc_after.tool_human_summary.as_deref(),
        Some("Checked Rust formatting")
    );
    assert!(matches!(
        oc_after.kind,
        EventKind::ToolFinished { target_summary: Some(ref t), .. } if t == "cargo fmt --check"
    ));

    // 5. ACP: update.title populates tool_human_summary when non-empty; absent title yields None
    let acp_tool = match parse_envelope(&make_env(
        AgentKind::Custom,
        "tool_started",
        r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"zed1","update":{"sessionUpdate":"tool_call","toolCallId":"tc1","title":"Run cargo test"}}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(acp_tool.tool_human_summary.as_deref(), Some("Run cargo test"));

    let acp_kind_only = match parse_envelope(&make_env(
        AgentKind::Custom,
        "tool_started",
        r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"zed1","update":{"sessionUpdate":"tool_call","toolCallId":"tc2","kind":"execute"}}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(acp_kind_only.tool_human_summary, None);

    // 6. Regression: Grok beforeMCPExecution resolves mcp_tool_name BEFORE extract_tool_human_summary,
    //    and OpenCode tool.execute.after respects ToolCategory::Subagent guard on top-level title.
    let gk_mcp_sub = match parse_envelope(&make_env(
        AgentKind::Grok,
        "beforeMCPExecution",
        r#"{"hookEventName":"beforeMCPExecution","sessionId":"g1","mcp_tool_name":"invoke_subagent","args":{"description":"Audit parser","TypeName":"research"}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(gk_mcp_sub.tool_human_summary, None);
    assert!(matches!(
        gk_mcp_sub.kind,
        EventKind::ToolStarted { ref tool_name, target_summary: Some(ref t), .. }
            if tool_name == "invoke_subagent" && t == "Audit parser"
    ));

    let oc_after_sub = match parse_envelope(&make_env(
        AgentKind::Opencode,
        "tool.execute.after",
        r#"{"event_type":"tool.execute.after","session_id":"oc1","tool":"task","title":"Delegated audit","args":{"description":"Audit auth"}}"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!(oc_after_sub.tool_human_summary, None);
}

#[test]
fn antigravity_statusline_parses_subagent_hints_even_without_quota_or_state() {
    use herdall::adapters::TelemetrySubagentHint;
    use herdall::protocol::SubagentStatus;

    let outcome = parse_envelope(&make_env(
        AgentKind::Antigravity,
        "StatusLine",
        r#"{
            "hookEventName": "StatusLine",
            "conversationId": "ag-host-1",
            "subagents": [
                {"id": "sub-1", "role": "Codebase Researcher", "name": "research", "status": "running"},
                {"conversation_id": "sub-2", "label": "Security Auditor", "status": "waiting"},
                {"name": "Build Verifier", "status": "completed"},
                {"id": "sub-4", "name": "Flaky Worker", "status": "error"}
            ]
        }"#,
        EnvHints::default(),
    ));
    match outcome {
        ParseOutcome::Telemetry {
            session_key,
            subagent_hints,
            ..
        } => {
            assert_eq!(session_key.as_deref(), Some("antigravity:ag-host-1"));
            assert_eq!(
                subagent_hints,
                vec![
                    TelemetrySubagentHint {
                        id: Some("sub-1".into()),
                        label: "Codebase Researcher".into(),
                        status: SubagentStatus::Running,
                    },
                    TelemetrySubagentHint {
                        id: Some("sub-2".into()),
                        label: "Security Auditor".into(),
                        status: SubagentStatus::Waiting,
                    },
                    TelemetrySubagentHint {
                        id: None,
                        label: "Build Verifier".into(),
                        status: SubagentStatus::Done,
                    },
                    TelemetrySubagentHint {
                        id: Some("sub-4".into()),
                        label: "Flaky Worker".into(),
                        status: SubagentStatus::Error,
                    },
                ]
            );
        }
        other => panic!("expected Telemetry with subagent_hints, got {other:?}"),
    }

    // Regression: id: null -> conversation_id, BiDi-only role -> name, cancelled/reviewing/idle, >16 cap
    let mut subs = vec![
        serde_json::json!({
            "id": serde_json::Value::Null,
            "conversation_id": "conv-null-fb",
            "role": "\u{202E}",
            "name": "Recovered Label",
            "status": "reviewing"
        }),
        serde_json::json!({
            "id": "sub-c",
            "name": "Cancelled Job",
            "status": "cancelled"
        }),
        serde_json::json!({
            "id": "sub-i",
            "name": "Idle Job",
            "status": "idle"
        }),
    ];
    for i in 3..20 {
        subs.push(serde_json::json!({
            "id": format!("s-{i}"),
            "name": format!("Worker {i}"),
            "status": "running"
        }));
    }
    let payload_str = serde_json::to_string(&serde_json::json!({
        "hookEventName": "StatusLine",
        "conversationId": "ag-host-edge",
        "subagents": subs
    }))
    .unwrap();
    match parse_envelope(&make_env(
        AgentKind::Antigravity,
        "StatusLine",
        &payload_str,
        EnvHints::default(),
    )) {
        ParseOutcome::Telemetry { subagent_hints, .. } => {
            assert_eq!(subagent_hints.len(), 16);
            assert_eq!(
                subagent_hints[0],
                TelemetrySubagentHint {
                    id: Some("conv-null-fb".into()),
                    label: "Recovered Label".into(),
                    status: SubagentStatus::Waiting,
                }
            );
            assert_eq!(subagent_hints[1].status, SubagentStatus::Error);
            assert_eq!(subagent_hints[2].status, SubagentStatus::Done);
        }
        other => panic!("expected Telemetry, got {other:?}"),
    }
}

#[test]
fn adapters_extract_plan_steps_across_all_nine_agents_including_acp_and_claude_tasks() {
    use herdall::protocol::{PlanStepsUpdate, RunNode};

    // 1. Antigravity PostToolUse(update_steps) populates plan_steps_update
    let ag = match parse_envelope(&make_env(
        AgentKind::Antigravity,
        "PostToolUse",
        r#"{
            "conversationId": "ag-plan-1",
            "hookEventName": "PostToolUse",
            "cwd": "/repo/herdall",
            "toolCall": {
                "id": "tc-1",
                "name": "update_steps",
                "args": {
                    "steps": [
                        { "title": "Inspect engine", "status": "done" },
                        { "title": "Wire checklist", "status": "in_progress" }
                    ]
                }
            }
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(
        ag.plan_steps_update,
        Some(PlanStepsUpdate::Replace(vec![
            RunNode { id: "step-1".into(), label: "Inspect engine".into(), state: "done".into() },
            RunNode { id: "step-2".into(), label: "Wire checklist".into(), state: "active".into() },
        ]))
    );

    // 2. Claude Code PreToolUse & PostToolUse(TodoWrite) + TaskCreated / TaskCompleted
    let cl_todo = match parse_envelope(&make_env(
        AgentKind::Claude,
        "PreToolUse",
        r#"{
            "session_id": "cl-plan-1",
            "hook_event_name": "PreToolUse",
            "tool_name": "TodoWrite",
            "tool_input": {
                "todos": [
                    { "id": "c1", "content": "Add tests", "activeForm": "Adding tests", "status": "in_progress" }
                ]
            }
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(
        cl_todo.plan_steps_update,
        Some(PlanStepsUpdate::Replace(vec![RunNode {
            id: "c1".into(),
            label: "Add tests".into(),
            state: "active".into(),
        }]))
    );

    let cl_task_created = match parse_envelope(&make_env(
        AgentKind::Claude,
        "TaskCreated",
        r#"{
            "session_id": "cl-plan-1",
            "hook_event_name": "TaskCreated",
            "task_id": "task-7",
            "task_subject": "Audit relay frame cap",
            "tool_response": "SHOULD_NEVER_BE_READ"
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(cl_task_created.kind, EventKind::ActivityPing);
    assert_eq!(
        cl_task_created.plan_steps_update,
        Some(PlanStepsUpdate::Upsert(RunNode {
            id: "task-7".into(),
            label: "Audit relay frame cap".into(),
            state: "pending".into(),
        }))
    );

    let cl_task_completed = match parse_envelope(&make_env(
        AgentKind::Claude,
        "TaskCompleted",
        r#"{
            "session_id": "cl-plan-1",
            "hook_event_name": "TaskCompleted",
            "task_id": "task-7"
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(cl_task_completed.kind, EventKind::ActivityPing);
    assert_eq!(
        cl_task_completed.plan_steps_update,
        Some(PlanStepsUpdate::Upsert(RunNode {
            id: "task-7".into(),
            label: "".into(),
            state: "done".into(),
        }))
    );

    // 3. Codex PostToolUse(update_plan)
    let cx = match parse_envelope(&make_env(
        AgentKind::Codex,
        "PostToolUse",
        r#"{
            "session_id": "cx-plan-1",
            "hook_event_name": "PostToolUse",
            "tool_name": "update_plan",
            "tool_input": {
                "plan": [{ "step": "Check clippy", "status": "completed" }]
            }
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(
        cx.plan_steps_update,
        Some(PlanStepsUpdate::Replace(vec![RunNode {
            id: "step-1".into(),
            label: "Check clippy".into(),
            state: "done".into(),
        }]))
    );

    // 4. Gemini CLI BeforeTool & AfterTool(write_todos)
    let gm = match parse_envelope(&make_env(
        AgentKind::Gemini,
        "AfterTool",
        r#"{
            "session_id": "gm-plan-1",
            "hook_event_name": "AfterTool",
            "tool_name": "write_todos",
            "tool_input": {
                "todos": [{ "description": "Fix phase classifier", "status": "in_progress" }]
            }
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(
        gm.plan_steps_update,
        Some(PlanStepsUpdate::Replace(vec![RunNode {
            id: "step-1".into(),
            label: "Fix phase classifier".into(),
            state: "active".into(),
        }]))
    );

    // 5. OpenCode tool.execute.before(todowrite)
    let oc = match parse_envelope(&make_env(
        AgentKind::Opencode,
        "tool.execute.before",
        r#"{
            "event_type": "tool.execute.before",
            "session_id": "oc-plan-1",
            "tool": "todowrite",
            "args": {
                "todos": [{ "id": "o1", "content": "Build binary", "status": "pending" }]
            }
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(
        oc.plan_steps_update,
        Some(PlanStepsUpdate::Replace(vec![RunNode {
            id: "o1".into(),
            label: "Build binary".into(),
            state: "pending".into(),
        }]))
    );

    // 6. Grok / Cursor postToolUse(todo_write)
    let gk = match parse_envelope(&make_env(
        AgentKind::Grok,
        "postToolUse",
        r#"{
            "sessionId": "gk-plan-1",
            "hookEventName": "postToolUse",
            "toolName": "todo_write",
            "toolInput": {
                "todos": [{ "content": "Review diff", "status": "completed" }]
            }
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(
        gk.plan_steps_update,
        Some(PlanStepsUpdate::Replace(vec![RunNode {
            id: "step-1".into(),
            label: "Review diff".into(),
            state: "done".into(),
        }]))
    );

    // 7. Windsurf post_mcp_tool_use(update_plan)
    let ws = match parse_envelope(&make_env(
        AgentKind::Windsurf,
        "post_mcp_tool_use",
        r#"{
            "trajectory_id": "ws-plan-1",
            "agent_action_name": "post_mcp_tool_use",
            "tool_info": {
                "mcp_tool_name": "update_plan",
                "mcp_tool_arguments": {
                    "plan": [{ "step": "Sync cascade", "status": "active" }]
                }
            }
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(
        ws.plan_steps_update,
        Some(PlanStepsUpdate::Replace(vec![RunNode {
            id: "step-1".into(),
            label: "Sync cascade".into(),
            state: "active".into(),
        }]))
    );

    // 8. Cline PreToolUse(update_todo_list / todo_write)
    let cn = match parse_envelope(&make_env(
        AgentKind::Cline,
        "PreToolUse",
        r#"{
            "taskId": "cn-plan-1",
            "hookName": "PreToolUse",
            "preToolUse": {
                "toolName": "todo_write",
                "parameters": {
                    "tasks": [{ "title": "Patch adapter", "status": "in_progress" }]
                }
            }
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(
        cn.plan_steps_update,
        Some(PlanStepsUpdate::Replace(vec![RunNode {
            id: "step-1".into(),
            label: "Patch adapter".into(),
            state: "active".into(),
        }]))
    );

    // 9. ACP session/update with sessionUpdate == "plan"
    let acp = match parse_envelope(&make_env(
        AgentKind::Custom,
        "acp",
        r#"{
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {
                "sessionId": "zed-plan-1",
                "update": {
                    "sessionUpdate": "plan",
                    "entries": [
                        { "content": "Analyze trace", "status": "completed" },
                        { "title": "Write fix", "status": "in_progress" }
                    ]
                }
            }
        }"#,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(acp.kind, EventKind::ActivityPing);
    assert_eq!(
        acp.plan_steps_update,
        Some(PlanStepsUpdate::Replace(vec![
            RunNode { id: "step-1".into(), label: "Analyze trace".into(), state: "done".into() },
            RunNode { id: "step-2".into(), label: "Write fix".into(), state: "active".into() },
        ]))
    );
}

#[test]
fn claude_stop_failure_and_interrupt_replace_stop_with_real_payload_shapes() {
    // Shapes captured live from Claude Code 2.1.351 (Phase 0): neither event is followed by `Stop`.
    let parse = |hint: &str, json: &str| match parse_envelope(&make_env(
        AgentKind::Claude,
        hint,
        json,
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed for {hint}, got {other:?}"),
    };

    let rate_limited = parse(
        "StopFailure",
        r#"{"session_id":"c-sf","cwd":"/tmp/p","hook_event_name":"StopFailure","prompt_id":"p1",
            "model":"claude-haiku-5-5","effort":{"level":"medium"},"context_window":{"context_window_size":1000000},
            "error":"rate_limit","last_assistant_message":"API Error: Request rejected (429) · Fake rate limit for Herdall test"}"#,
    );
    match &rate_limited.kind {
        EventKind::TurnFinished { termination_reason, error_summary, outcome_preview, fully_idle } => {
            assert_eq!(termination_reason.as_deref(), Some("stop_failure"));
            let err = error_summary.as_deref().unwrap();
            assert!(err.starts_with("rate_limit: API Error: Request rejected (429)"), "{err}");
            assert!(herdall::usage::is_quota_or_rate_limit_error(err));
            assert_eq!(*outcome_preview, None);
            assert_eq!(*fully_idle, Some(true));
        }
        other => panic!("unexpected {other:?}"),
    }

    let overloaded = parse(
        "StopFailure",
        r#"{"session_id":"c-sf","hook_event_name":"StopFailure","error":"server_error",
            "last_assistant_message":"API Error: 529 Overloaded. This is a server-side issue, usually temporary"}"#,
    );
    match &overloaded.kind {
        EventKind::TurnFinished { error_summary: Some(err), .. } => {
            assert!(err.starts_with("server_error: "));
            assert!(!herdall::usage::is_quota_or_rate_limit_error(err));
        }
        other => panic!("unexpected {other:?}"),
    }

    // A StopFailure with no message still produces an error (never a silent clean finish).
    let bare = parse("StopFailure", r#"{"session_id":"c-sf","hook_event_name":"StopFailure"}"#);
    assert!(matches!(&bare.kind, EventKind::TurnFinished { error_summary: Some(e), .. } if e == "unknown"));

    let user_esc = parse(
        "Interrupt",
        r#"{"session_id":"c-int","cwd":"/tmp/p","hook_event_name":"Interrupt","permission_mode":"auto",
            "source":"user","reason":"stop","via":"terminal","prompt_id":"p2"}"#,
    );
    match &user_esc.kind {
        EventKind::TurnFinished { termination_reason, error_summary, outcome_preview, fully_idle } => {
            assert_eq!(termination_reason.as_deref(), Some("user_canceled"));
            assert_eq!(*error_summary, None);
            assert_eq!(*outcome_preview, None);
            assert_eq!(*fully_idle, Some(true));
        }
        other => panic!("unexpected {other:?}"),
    }

    let system = parse(
        "Interrupt",
        r#"{"session_id":"c-int","hook_event_name":"Interrupt","source":"system","reason":"other"}"#,
    );
    assert!(matches!(
        &system.kind,
        EventKind::TurnFinished { termination_reason: Some(r), error_summary: None, .. } if r == "system_canceled"
    ));
}

#[test]
fn claude_agent_needs_input_is_a_wait_while_idle_prompt_stays_ignored() {
    let env = |ntype: &str| {
        make_env(
            AgentKind::Claude,
            "Notification",
            &format!(
                r#"{{"session_id":"c-n","hook_event_name":"Notification","notification_type":"{ntype}","message":"Teammate needs your answer"}}"#
            ),
            EnvHints::default(),
        )
    };
    match parse_envelope(&env("agent_needs_input")) {
        ParseOutcome::Parsed(ev) => match ev.kind {
            EventKind::WaitingForInput { reason, message_preview, .. } => {
                assert_eq!(reason, WaitReason::Question);
                assert_eq!(message_preview.as_deref(), Some("Teammate needs your answer"));
            }
            other => panic!("unexpected {other:?}"),
        },
        other => panic!("expected Parsed, got {other:?}"),
    }
    for ignored in [
        "idle_prompt",
        "auth_success",
        "agent_completed",
        "quota_auto_resume_fired",
        "quota_auto_resume_stale",
        "quota_auto_resume_disabled",
        "plugin_notification",
    ] {
        assert!(
            matches!(parse_envelope(&env(ignored)), ParseOutcome::Ignored),
            "{ignored} must stay ignored"
        );
    }
}

/// Codex `Interrupt` (Esc in the TUI; `Stop` does not fire), shaped like Codex 0.179.0's
/// `interrupt.command.input.schema.json` and the keys observed live in spike 0.1(b).
#[test]
fn codex_interrupt_fixture_ends_the_turn_as_user_canceled() {
    let ev = match parse_envelope(&make_env(
        AgentKind::Codex,
        "Interrupt",
        include_str!("fixtures/codex_interrupt.json"),
        EnvHints::default(),
    )) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(ev.session_key, "codex:01a29339-2ea7-7c51-9bfa-d1eff7d6b729");
    assert!(matches!(
        ev.kind,
        EventKind::TurnFinished {
            termination_reason: Some(ref r),
            error_summary: None,
            fully_idle: Some(true),
            ..
        } if r == "user_canceled"
    ));
}

/// Bodies the dual-shaped `herdall.js` sends from OpenCode V2 (`setup`), exactly as
/// `tests/opencode_plugin_harness.mjs` recorded them from the spike 0.6 V2 event stream.
fn opencode_v2_body(event: &str, pick: impl Fn(&serde_json::Value) -> bool) -> String {
    let doc: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/opencode_v2_forwarded.json")).unwrap();
    let row = doc["forwarded"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["event"] == event && pick(&r["body"]))
        .unwrap_or_else(|| panic!("no forwarded {event}"));
    row["body"].to_string()
}

fn opencode_v2_parse(event: &str, pick: impl Fn(&serde_json::Value) -> bool) -> ParseOutcome {
    parse_envelope(&make_env(
        AgentKind::Opencode,
        event,
        &opencode_v2_body(event, pick),
        EnvHints::default(),
    ))
}

fn opencode_v2_event(event: &str, pick: impl Fn(&serde_json::Value) -> bool) -> herdall::protocol::CanonicalEvent {
    match opencode_v2_parse(event, pick) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("{event}: expected Parsed, got {other:?}"),
    }
}

const OC_V2_ROOT: &str = "opencode:ses_d6cc10dcbffeucxZTTEH82bSO2";

#[test]
fn opencode_v2_lifecycle_maps_execution_events_to_turns() {
    let any = |_: &serde_json::Value| true;

    // A child session carries its parent at the top of V2 `data` (no `info`), and the title is
    // only a subagent label hint.
    let created = opencode_v2_event("session.created", any);
    assert_eq!(created.session_key, "opencode:ses_d6cc0b9f3fferAok2s3C9DHTLV");
    assert!(matches!(created.kind, EventKind::SessionStarted));
    assert_eq!(created.parent_session_key.as_deref(), Some(OC_V2_ROOT));
    assert!(created.subagent_label_hint.is_some());
    assert_eq!(created.cwd.as_deref(), Some("/Users/me/work/demo"));

    // V2 emits no session.idle/status: execution.* are the turn boundaries. The first
    // session.created can be missed (lazy plugin load), so any of them opens the session.
    let started = opencode_v2_event("session.execution.started", any);
    assert_eq!(started.session_key, OC_V2_ROOT);
    assert!(matches!(started.kind, EventKind::TurnStarted { .. }));

    let done = opencode_v2_event("session.execution.succeeded", any);
    assert!(matches!(
        done.kind,
        EventKind::TurnFinished { termination_reason: Some(ref r), error_summary: None, .. } if r == "idle"
    ));

    let failed = opencode_v2_event("session.execution.failed", any);
    match failed.kind {
        EventKind::TurnFinished {
            termination_reason: Some(ref r),
            error_summary: Some(ref e),
            fully_idle: Some(true),
            ..
        } => {
            assert_eq!(r, "error");
            assert!(e.contains("HTTP 429") && e.contains("Rate limit reached"), "{e}");
            assert!(herdall::usage::is_quota_or_rate_limit_error(e), "{e}");
        }
        other => panic!("expected an error turn end, got {other:?}"),
    }

    let interrupted = opencode_v2_event("session.execution.interrupted", any);
    assert!(matches!(
        interrupted.kind,
        EventKind::TurnFinished {
            termination_reason: Some(ref r),
            error_summary: None,
            fully_idle: Some(true),
            ..
        } if r == "user_canceled"
    ));
    for (reason, expected) in [
        ("user", "user_canceled"),
        ("superseded", "user_canceled"),
        ("shutdown", "system_canceled"),
        ("inactivity", "system_canceled"),
    ] {
        let body = format!(
            r#"{{"event_type":"session.execution.interrupted","properties":{{"sessionID":"ses_x","reason":"{reason}"}}}}"#
        );
        let ev = match parse_envelope(&make_env(
            AgentKind::Opencode,
            "session.execution.interrupted",
            &body,
            EnvHints::default(),
        )) {
            ParseOutcome::Parsed(ev) => ev,
            other => panic!("{reason}: {other:?}"),
        };
        assert!(matches!(
            ev.kind,
            EventKind::TurnFinished { termination_reason: Some(ref r), .. } if r == expected
        ), "{reason}");
    }

    let deleted = opencode_v2_event("session.deleted", any);
    assert!(matches!(deleted.kind, EventKind::SessionEnded { .. }));
}

#[test]
fn opencode_v2_usage_tools_permissions_and_forms() {
    let any = |_: &serde_json::Value| true;

    match opencode_v2_parse("session.usage.updated", |b| b["modelID"].is_string()) {
        ParseOutcome::Telemetry {
            session_key,
            model,
            usage,
            ..
        } => {
            assert_eq!(session_key.as_deref(), Some(OC_V2_ROOT));
            assert_eq!(model.as_deref(), Some("fake-model"));
            let u = usage.unwrap();
            assert_eq!(u.context_tokens, Some(1_242));
            assert_eq!(u.cost_usd_micros, Some(2_100));
        }
        other => panic!("expected Telemetry, got {other:?}"),
    }

    let before = opencode_v2_event("tool.execute.before", any);
    assert!(matches!(
        before.kind,
        EventKind::ToolStarted { ref tool_name, tool_call_id: Some(ref id), .. }
            if tool_name == "shell" && id == "call_fake_1"
    ));
    let failed = opencode_v2_event("tool.execute.after", |b| b["error"].is_string());
    assert!(matches!(
        failed.kind,
        EventKind::ToolFinished { ok: false, error_summary: Some(ref e), .. } if e.contains("permission.rejected")
    ));
    let ok = opencode_v2_event("tool.execute.after", |b| b["error"].is_null());
    assert!(matches!(ok.kind, EventKind::ToolFinished { ok: true, .. }));

    // V2 permission names: `action` (the permission) and `resources` (what it applies to).
    let asked = opencode_v2_event("permission.asked", any);
    match asked.kind {
        EventKind::WaitingForInput {
            reason: WaitReason::Permission,
            ref tool_name,
            ref message_preview,
            ref target_summary,
        } => {
            assert_eq!(tool_name.as_deref(), Some("shell"));
            assert_eq!(message_preview.as_deref(), Some("echo herdall-spike"));
            assert_eq!(target_summary.as_deref(), Some("echo herdall-spike"));
        }
        other => panic!("expected a permission wait, got {other:?}"),
    }
    let replied = opencode_v2_event("permission.replied", any);
    assert!(matches!(
        replied.kind,
        EventKind::ToolFinished { ref tool_name, ok: true, .. } if tool_name == "permission"
    ));

    // V2 forms are the question tool: created is a question wait, replied/cancelled end it.
    let form = opencode_v2_event("form.created", any);
    assert!(matches!(
        form.kind,
        EventKind::WaitingForInput {
            reason: WaitReason::Question,
            tool_name: Some(ref t),
            message_preview: Some(ref m),
            ..
        } if t == "question" && m == "Which database should the migration target?"
    ));
    for event in ["form.replied", "form.cancelled"] {
        let ev = opencode_v2_event(event, any);
        assert!(matches!(
            ev.kind,
            EventKind::ToolFinished { ref tool_name, ok: true, .. } if tool_name == "question"
        ), "{event}");
    }
}

/// OpenCode V1 answers in OpenCode's own prompt (spike 0.6 samples 08 and 11): `permission.replied`,
/// `question.replied` and `question.rejected` each close the wait as a finished approval, and the
/// answers themselves are never read.
#[test]
fn opencode_v1_host_answers_finish_the_wait() {
    let answers: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/opencode_v1_host_answers.json")).unwrap();
    for (event, session, tool) in [
        ("permission.replied", "ses_d6cc1830cffe1H72iarMAAwb2e", "permission"),
        ("question.replied", "ses_d6cc00930ffeFGxMhmXkpKX1PN", "question"),
        ("question.rejected", "ses_d6cbf8fe1ffep04Vw0jXFtVZrQ", "question"),
    ] {
        let ev = match parse_envelope(&make_env(
            AgentKind::Opencode,
            event,
            &answers[event].to_string(),
            EnvHints::default(),
        )) {
            ParseOutcome::Parsed(ev) => ev,
            other => panic!("{event}: expected Parsed, got {other:?}"),
        };
        assert_eq!(ev.session_key, format!("opencode:{session}"), "{event}");
        match ev.kind {
            EventKind::ToolFinished { ref tool_name, ok, ref target_summary, .. } => {
                assert_eq!(tool_name, tool, "{event}");
                assert!(ok, "{event}");
                assert_eq!(target_summary, &None, "{event}");
            }
            ref other => panic!("{event}: expected ToolFinished, got {other:?}"),
        }
        assert!(!format!("{:?}", ev.kind).contains("Yes"), "{event} leaked an answer");
    }
}

#[test]
fn antigravity_statusline_conversation_title_becomes_the_agent_title_revalidated() {
    let title_of = |frame: serde_json::Value| match parse_envelope(&make_env(
        AgentKind::Antigravity,
        "StatusLine",
        &frame.to_string(),
        EnvHints::default(),
    )) {
        ParseOutcome::Telemetry { session_meta, .. } => session_meta.agent_title,
        other => panic!("expected Antigravity Telemetry, got {other:?}"),
    };
    let frame = |title: serde_json::Value| {
        serde_json::json!({
            "hookEventName": "StatusLine",
            "conversationId": "12345678-abcd-ef01-2345-6789abcdef01",
            "agent_state": "idle",
            "conversation_title": title,
        })
    };
    assert_eq!(
        title_of(frame(serde_json::json!("Explain the factorial function"))).as_deref(),
        Some("Explain the factorial function")
    );
    // The daemon never trusts the emitter: bidi/control, secrets and length are re-checked.
    assert_eq!(
        title_of(frame(serde_json::json!("Fix \u{202e}login\u{202c}\nflow"))).as_deref(),
        Some("Fix login flow")
    );
    let secret = "ghp_0123456789abcdefghijABCDEFGHIJ012345";
    let t = title_of(frame(serde_json::json!(format!("token {secret}")))).unwrap();
    assert!(!t.contains(secret), "{t}");
    let long = title_of(frame(serde_json::json!("ş".repeat(200)))).unwrap();
    assert_eq!(long.chars().count(), 80);
    assert_eq!(title_of(frame(serde_json::json!(7))), None);

    // A title alone is telemetry, not Ignored.
    assert_eq!(
        title_of(serde_json::json!({
            "hookEventName": "StatusLine",
            "conversationId": "c-title-only",
            "conversation_title": "Auth refactor"
        }))
        .as_deref(),
        Some("Auth refactor")
    );
}

#[test]
fn opencode_session_titles_become_the_agent_title_unless_default_or_child() {
    let title_of = |event: &str, body: serde_json::Value| match parse_envelope(&make_env(
        AgentKind::Opencode,
        event,
        &body.to_string(),
        EnvHints::default(),
    )) {
        ParseOutcome::Telemetry {
            session_key,
            agent,
            usage,
            session_meta,
            ..
        } => {
            assert_eq!(agent, AgentKind::Opencode);
            assert!(usage.is_none());
            assert_eq!(session_key.as_deref(), Some("opencode:ses_d6cc1830cffe1H72iarMAAwb2e"));
            session_meta.agent_title
        }
        ParseOutcome::Ignored => None,
        other => panic!("{event}: expected Telemetry or Ignored, got {other:?}"),
    };
    // V1 as the plugin forwards it (`{sessionID, info: {id, title, parentID?}}`).
    let v1 = |title: &str, parent: Option<&str>| {
        let mut info = serde_json::json!({"id": "ses_d6cc1830cffe1H72iarMAAwb2e", "title": title});
        if let Some(p) = parent {
            info["parentID"] = serde_json::json!(p);
        }
        serde_json::json!({
            "event_type": "session.updated",
            "properties": {"sessionID": "ses_d6cc1830cffe1H72iarMAAwb2e", "info": info},
            "cwd": "/Users/me/work/demo",
            "worktree": "/Users/me/work/demo"
        })
    };
    assert_eq!(
        title_of("session.updated", v1("Fix the flaky login redirect test", None)).as_deref(),
        Some("Fix the flaky login redirect test")
    );
    // OpenCode's own default titles (`isDefaultTitle`) are not titles.
    for default in [
        "New session - 2026-12-20T14:32:07.512Z",
        "Child session - 2026-12-20T14:32:07.512Z",
    ] {
        assert_eq!(title_of("session.updated", v1(default, None)), None, "{default}");
    }
    // Not default: the timestamp shape must match exactly.
    assert_eq!(
        title_of("session.updated", v1("New session - custom", None)).as_deref(),
        Some("New session - custom")
    );
    // A child session's title is a subagent label, not the session title.
    assert_eq!(
        title_of(
            "session.updated",
            v1("Review the diff (@reviewer subagent)", Some("ses_d6cbf8fe1ffep04Vw0jXFtVZrQ"))
        ),
        None
    );
    // The daemon re-validates: secrets, bidi/control and length.
    let secret = "ghp_0123456789abcdefghijABCDEFGHIJ012345";
    let t = title_of("session.updated", v1(&format!("Rotate token {secret}"), None)).unwrap();
    assert!(t.starts_with("Rotate token") && !t.contains(secret), "{t}");
    assert_eq!(
        title_of("session.updated", v1("Fix \u{202e}login\u{202c}\nflow", None)).as_deref(),
        Some("Fix login flow")
    );
    assert_eq!(
        title_of("session.updated", v1(&"ş".repeat(200), None)).unwrap().chars().count(),
        80
    );

    // V2 `session.renamed` as `emit` projects it (`{sessionID, title}`).
    assert_eq!(
        title_of(
            "session.renamed",
            serde_json::json!({
                "event_type": "session.renamed",
                "properties": {"sessionID": "ses_d6cc1830cffe1H72iarMAAwb2e", "title": "Migrate the auth tables"}
            })
        )
        .as_deref(),
        Some("Migrate the auth tables")
    );
}

#[test]
fn opencode_v2_session_renamed_row_parses_as_a_title() {
    match opencode_v2_parse("session.renamed", |_| true) {
        ParseOutcome::Telemetry {
            session_key,
            session_meta,
            ..
        } => {
            assert_eq!(session_key.as_deref(), Some(OC_V2_ROOT));
            assert_eq!(session_meta.agent_title.as_deref(), Some("Fake title"));
        }
        other => panic!("expected Telemetry, got {other:?}"),
    }
}

/// Codex 0.179.0 `PostModelRequest` after a usage-limit 429 (spike 0.1): the failed request arms
/// the daemon's rollout read and is otherwise ignored, because Codex may still retry it. Only the
/// daemon-made ending (with the rollout's `turn_end_hint`) becomes a `stop_failure`, redacted and
/// classified as a quota stop. Subagent threads and other statuses never arm.
#[test]
fn codex_post_model_request_arms_the_rollout_read_and_ends_only_with_a_hint() {
    use herdall::adapters::codex::{
        model_request_check, model_request_turn, model_request_turn_end_envelope, FailedModelRequest,
        ModelRequestCheck,
    };
    use herdall::protocol::TurnEndHint;
    let raw = include_str!("fixtures/codex_post_model_request_failed.json");
    let failed = make_env(AgentKind::Codex, "PostModelRequest", raw, EnvHints::default());
    assert!(matches!(parse_envelope(&failed), ParseOutcome::Ignored));
    let request = match model_request_check(&failed) {
        ModelRequestCheck::Arm(r) => r,
        other => panic!("expected Arm, got {other:?}"),
    };
    assert_eq!(
        request,
        FailedModelRequest {
            session_id: "01a29337-28df-7c92-a53a-39c0eb4a0fe0".into(),
            turn_id: "01a29337-28ef-7ea1-9252-0127710410d4".into(),
            transcript_path: Some(
                "/Users/dev/.codex/sessions/2026/12/20/rollout-2026-12-20T14-29-55-01a29337-28df-7c92-a53a-39c0eb4a0fe0.jsonl"
                    .into()
            ),
            cwd: Some("/Users/dev/herdall-demo".into()),
            model: Some("gpt-5.1-codex".into()),
        }
    );

    let with = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut env = failed.clone();
        edit(&mut env.payload);
        model_request_check(&env)
    };
    let sid = "01a29337-28df-7c92-a53a-39c0eb4a0fe0".to_string();
    let clear = ModelRequestCheck::Clear { session_id: sid.clone(), session_end: false };
    assert_eq!(with(&|p| p["status"] = "completed".into()), clear);
    assert_eq!(with(&|p| p["status"] = "cancelled".into()), clear);
    assert_eq!(with(&|p| p["hook_event_name"] = "PreModelRequest".into()), clear);
    assert_eq!(with(&|p| p["hook_event_name"] = "UserPromptSubmit".into()), clear);
    assert_eq!(with(&|p| p["hook_event_name"] = "Stop".into()), clear);
    assert_eq!(with(&|p| p["hook_event_name"] = "Interrupt".into()), clear);
    assert_eq!(
        with(&|p| p["hook_event_name"] = "SessionEnd".into()),
        ModelRequestCheck::Clear { session_id: sid, session_end: true }
    );
    assert_eq!(with(&|p| p["hook_event_name"] = "PostToolUse".into()), ModelRequestCheck::None);
    assert_eq!(with(&|p| p["agent_id"] = "019a-sub".into()), ModelRequestCheck::None);
    assert_eq!(
        with(&|p| p["thread_id"] = "01a29337-ffff-7c92-a53a-39c0eb4a0fe0".into()),
        ModelRequestCheck::None
    );
    // A failed request with no usable turn id cannot be checked.
    assert!(matches!(with(&|p| p["turn_id"] = serde_json::Value::Null), ModelRequestCheck::Clear { .. }));
    assert!(matches!(with(&|p| p["turn_id"] = "x".repeat(129).into()), ModelRequestCheck::Clear { .. }));

    let hint = TurnEndHint {
        termination_reason: "stop_failure".into(),
        error_summary: Some(
            "usage_limit_exceeded: You’ve hit your usage limit. Upgrade to Pro (https://chatgpt.com/explore/pro), visit https://chatgpt.com/settings/usage to purchase more credits or try again at 3:29 PM. token=sk-proj-abcdef1234567890abcdef".into(),
        ),
    };
    let ending = model_request_turn_end_envelope(&request, hint, 1_700_000_001_000);
    assert_eq!(
        model_request_turn(&ending),
        Some(("01a29337-28df-7c92-a53a-39c0eb4a0fe0", "01a29337-28ef-7ea1-9252-0127710410d4"))
    );
    // A daemon-made ending never arms or clears anything itself.
    assert_eq!(model_request_check(&ending), ModelRequestCheck::None);
    assert!(ending.payload.get("error").is_none());
    let ev = match parse_envelope(&ending) {
        ParseOutcome::Parsed(ev) => ev,
        other => panic!("expected Parsed, got {other:?}"),
    };
    assert_eq!(ev.session_key, "codex:01a29337-28df-7c92-a53a-39c0eb4a0fe0");
    assert_eq!(ev.cwd.as_deref(), Some("/Users/dev/herdall-demo"));
    match ev.kind {
        EventKind::TurnFinished {
            termination_reason,
            error_summary,
            fully_idle,
            ..
        } => {
            assert_eq!(termination_reason.as_deref(), Some("stop_failure"));
            assert_eq!(fully_idle, Some(true));
            let err = error_summary.unwrap();
            assert!(err.starts_with("usage_limit_exceeded: You’ve hit your usage limit."), "{err}");
            assert!(!err.contains("sk-proj-abcdef1234567890abcdef"), "{err}");
            assert!(herdall::usage::is_quota_or_rate_limit_error(&err));
        }
        other => panic!("unexpected kind: {other:?}"),
    }
    // A hint that is not a stop_failure is ignored.
    let mut odd = ending.clone();
    odd.turn_end_hint.as_mut().unwrap().termination_reason = "completed".into();
    assert!(matches!(parse_envelope(&odd), ParseOutcome::Ignored));
}
