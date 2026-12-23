use crate::a2ui::{
    AgentFunctionResponseEnvelope, CallAgentFunctionEnvelope, A2UI_VERSION,
};
use crate::engine::SessionEngine;
use crate::phone_error;
use chrono::Utc;
use serde_json::json;

/// Executes an allowlisted, strictly passive/observational A2UI v1.0 `callAgentFunction`.
/// Never mutates agent permissions or execution decisions.
pub async fn dispatch_a2ui_action(
    engine: &SessionEngine,
    req: CallAgentFunctionEnvelope,
) -> (bool, AgentFunctionResponseEnvelope) {
    let call = req.call_agent_function;
    if req.version != A2UI_VERSION {
        return (
            false,
            AgentFunctionResponseEnvelope::err(
                call.call_id,
                phone_error::BAD_REQUEST,
                format!("unsupported A2UI version '{}'; expected '{A2UI_VERSION}'", req.version),
            ),
        );
    }

    let Some(session_key) = call
        .arguments
        .get("session_key")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
    else {
        return (
            false,
            AgentFunctionResponseEnvelope::err(
                call.call_id,
                phone_error::BAD_REQUEST,
                "missing required argument 'session_key'",
            ),
        );
    };

    let now_ms = Utc::now().timestamp_millis();
    if matches!(call.function.as_str(), "watch_turn" | "unwatch_turn") {
        let watched = call.function == "watch_turn";
        return match engine.set_session_watched(session_key.clone(), watched, now_ms).await {
            Ok(Some(updated)) => (
                true,
                AgentFunctionResponseEnvelope::ok(
                    call.call_id,
                    json!({
                        "session_key": updated.session_key,
                        "watched": updated.watched,
                        "seq": updated.seq,
                    }),
                ),
            ),
            Ok(None) => (
                false,
                AgentFunctionResponseEnvelope::err(
                    call.call_id,
                    phone_error::SESSION_NOT_FOUND,
                    format!("session not found: {session_key}"),
                ),
            ),
            Err(e) => (
                false,
                AgentFunctionResponseEnvelope::err(
                    call.call_id,
                    phone_error::FAILED,
                    format!("action failed: {e}"),
                ),
            ),
        };
    }

    let (pinned, muted, dismiss) = match call.function.as_str() {
        "pin_session" => (Some(true), None, false),
        "unpin_session" => (Some(false), None, false),
        "mute_session" => (None, Some(true), false),
        "unmute_session" => (None, Some(false), false),
        "dismiss_ended" => (None, None, true),
        other => {
            return (
                false,
                AgentFunctionResponseEnvelope::err(
                    call.call_id,
                    phone_error::BAD_REQUEST,
                    format!("unsupported or disallowed action '{other}'"),
                ),
            );
        }
    };

    match engine
        .set_session_pref(session_key.clone(), pinned, muted, dismiss, now_ms)
        .await
    {
        Ok(Some(updated)) => (
            true,
            AgentFunctionResponseEnvelope::ok(
                call.call_id,
                json!({
                    "session_key": updated.session_key,
                    "pinned": updated.pinned,
                    "muted": updated.muted,
                    "dismissed": dismiss,
                    "seq": updated.seq,
                }),
            ),
        ),
        Ok(None) => (
            false,
            AgentFunctionResponseEnvelope::err(
                call.call_id,
                phone_error::SESSION_NOT_FOUND,
                format!("session not found: {session_key}"),
            ),
        ),
        Err(e) => (
            false,
            AgentFunctionResponseEnvelope::err(
                call.call_id,
                phone_error::FAILED,
                format!("action failed: {e}"),
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::a2ui::CallAgentFunctionPayload;
    use crate::protocol::{AgentKind, EnvHints, RawHookEnvelope};
    use crate::store::SqliteStore;
    use tempfile::TempDir;

    #[tokio::test]
    async fn allowlists_only_safe_actions_and_persists_pin_mute() {
        let tmp = TempDir::new().unwrap();
        let db = tmp.path().join("actions.db");
        let engine = SessionEngine::start(SqliteStore::open_writer(&db).unwrap()).unwrap();

        engine
            .ingest_and_wait(RawHookEnvelope {
                agent: AgentKind::Claude,
                event_hint: "SessionStart".into(),
                received_at_ms: 2_000_000_000_000,
                parent_pid: None,
                env_hints: EnvHints::default(),
                payload: json!({"session_id":"act1","cwd":"/tmp/demo","hook_event_name":"SessionStart"}),
                usage_hint: None,
                outcome_detail: None,
                turn_end_hint: None,
                gate_lease: false,
            })
            .await
            .unwrap();

        // Disallowed arbitrary function is rejected
        let (ok_bad, resp_bad) = dispatch_a2ui_action(
            &engine,
            CallAgentFunctionEnvelope {
                version: "1.0".into(),
                call_agent_function: CallAgentFunctionPayload {
                    call_id: "c1".into(),
                    surface_id: Some("mission_control".into()),
                    function: "approve_tool_permission".into(),
                    arguments: json!({"session_key": "claude:act1"}),
                },
            },
        )
        .await;
        assert!(!ok_bad);
        assert!(!resp_bad.agent_function_response.ok);

        // Allowed pin_session succeeds
        let (ok_pin, resp_pin) = dispatch_a2ui_action(
            &engine,
            CallAgentFunctionEnvelope {
                version: "1.0".into(),
                call_agent_function: CallAgentFunctionPayload {
                    call_id: "c2".into(),
                    surface_id: Some("mission_control".into()),
                    function: "pin_session".into(),
                    arguments: json!({"session_key": "claude:act1"}),
                },
            },
        )
        .await;
        assert!(ok_pin);
        assert!(resp_pin.agent_function_response.ok);
        assert_eq!(
            resp_pin.agent_function_response.result.unwrap()["pinned"],
            json!(true)
        );

        engine.shutdown_and_drain().await;
    }
}
