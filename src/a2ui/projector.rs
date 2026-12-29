use crate::a2ui::{
    escape_json_pointer_segment, session_detail_surface_id, A2uiMessage, CreateSurfacePayload,
    HERDALL_CATALOG_ID, MISSION_CONTROL_SURFACE_ID,
};
use crate::protocol::{
    AgentQuota, CanonicalEvent, DailyFlightLog, HostPowerState, SessionSnapshot, SessionStatus,
    StreamEvent,
};
use crate::summary::{classify_error_headline, group_milestones};
use crate::usage::quotas_changed_or_refreshed;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissionSummary {
    pub running: usize,
    pub waiting: usize,
    pub error: usize,
    pub idle: usize,
    pub stale: usize,
    pub ended: usize,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttentionItem {
    pub session_key: String,
    pub agent: String,
    pub project_name: String,
    pub status: SessionStatus,
    pub headline: String,
    pub detail: Option<String>,
    pub since_ms: i64,
    pub muted: bool,
}

fn status_priority(status: SessionStatus) -> u8 {
    match status {
        SessionStatus::WaitingInput => 0,
        SessionStatus::Error => 1,
        SessionStatus::Running => 2,
        SessionStatus::Idle => 3,
        SessionStatus::Stale => 4,
        SessionStatus::Ended => 5,
    }
}

pub fn sort_session_keys(sessions: &HashMap<String, SessionSnapshot>) -> Vec<String> {
    let mut items: Vec<&SessionSnapshot> = sessions.values().collect();
    items.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| a.kept_open.cmp(&b.kept_open))
            .then_with(|| status_priority(a.status).cmp(&status_priority(b.status)))
            .then_with(|| b.last_event_at_ms.cmp(&a.last_event_at_ms))
            .then_with(|| a.session_key.cmp(&b.session_key))
    });
    items.into_iter().map(|s| s.session_key.clone()).collect()
}

pub fn compute_summary(sessions: &HashMap<String, SessionSnapshot>) -> MissionSummary {
    let mut summary = MissionSummary {
        total: sessions.len(),
        ..MissionSummary::default()
    };
    for s in sessions.values() {
        match s.status {
            SessionStatus::Running => summary.running += 1,
            SessionStatus::WaitingInput => summary.waiting += 1,
            SessionStatus::Error if s.kept_open => summary.idle += 1,
            SessionStatus::Error => summary.error += 1,
            SessionStatus::Idle => summary.idle += 1,
            SessionStatus::Stale => summary.stale += 1,
            SessionStatus::Ended => summary.ended += 1,
        }
    }
    summary
}

pub fn compute_attention(sessions: &HashMap<String, SessionSnapshot>) -> Vec<AttentionItem> {
    let mut items: Vec<AttentionItem> = sessions
        .values()
        .filter(|s| {
            !s.kept_open && matches!(s.status, SessionStatus::WaitingInput | SessionStatus::Error)
        })
        .map(|s| {
            let (headline, detail, since_ms) = if let Some(w) = &s.waiting {
                let (head, det) = if let Some(ref d) = s.digest {
                    (d.headline.clone(), d.detail.clone())
                } else {
                    let h = match (&w.tool_name, &w.target_summary) {
                        (Some(tool), Some(target)) => format!("{tool} → {target}"),
                        (Some(tool), None) => format!("Waiting on {tool}"),
                        (None, _) => w
                            .message_preview
                            .clone()
                            .unwrap_or_else(|| "Waiting for input".into()),
                    };
                    (h, w.message_preview.clone())
                };
                (head, det, w.since_ms)
            } else {
                let (head, det) = if let Some(ref d) = s.digest {
                    (d.headline.clone(), d.detail.clone())
                } else {
                    let raw = s
                        .last_error
                        .as_deref()
                        .unwrap_or("Session encountered an error");
                    classify_error_headline(raw)
                };
                (head, det, s.status_changed_at_ms)
            };
            AttentionItem {
                session_key: s.session_key.clone(),
                agent: s.agent.as_str().to_string(),
                project_name: s.project_name.clone(),
                status: s.status,
                headline,
                detail,
                since_ms,
                muted: s.muted,
            }
        })
        .collect();
    items.sort_by(|a, b| {
        a.muted
            .cmp(&b.muted)
            .then_with(|| status_priority(a.status).cmp(&status_priority(b.status)))
            .then_with(|| b.since_ms.cmp(&a.since_ms))
            .then_with(|| a.session_key.cmp(&b.session_key))
    });
    items
}

fn build_mission_data_model(
    host_name: &str,
    daemon_epoch: &str,
    seq: u64,
    sessions: &HashMap<String, SessionSnapshot>,
    quotas: &[AgentQuota],
    flight_log: &DailyFlightLog,
    host_power: Option<&HostPowerState>,
) -> Value {
    let summary = compute_summary(sessions);
    let attention = compute_attention(sessions);
    let order = sort_session_keys(sessions);
    let mut sessions_map = Map::with_capacity(sessions.len());
    for (k, v) in sessions {
        sessions_map.insert(k.clone(), serde_json::to_value(v).unwrap_or(Value::Null));
    }
    let mut host_obj = Map::new();
    host_obj.insert("name".into(), Value::String(host_name.to_string()));
    host_obj.insert(
        "daemon_epoch".into(),
        Value::String(daemon_epoch.to_string()),
    );
    host_obj.insert("seq".into(), Value::from(seq));
    host_obj.insert(
        "version".into(),
        Value::String(env!("CARGO_PKG_VERSION").to_string()),
    );
    if let Some(power) = host_power {
        host_obj.insert(
            "power".into(),
            serde_json::to_value(power).unwrap_or(Value::Null),
        );
    }
    json!({
        "host": Value::Object(host_obj),
        "summary": summary,
        "attention": attention,
        "sessions": Value::Object(sessions_map),
        "order": order,
        "quotas": quotas,
        "flight_log": flight_log,
    })
}

/// Builds a single-message A2UI v1.0 `createSurface` snapshot for `mission_control`.
pub fn build_mission_control_create_surface(
    host_name: &str,
    daemon_epoch: &str,
    seq: u64,
    sessions: &[SessionSnapshot],
    quotas: &[AgentQuota],
    flight_log: &DailyFlightLog,
) -> A2uiMessage {
    build_mission_control_create_surface_full(
        host_name,
        daemon_epoch,
        seq,
        sessions,
        quotas,
        flight_log,
        None,
    )
}

pub fn build_mission_control_create_surface_full(
    host_name: &str,
    daemon_epoch: &str,
    seq: u64,
    sessions: &[SessionSnapshot],
    quotas: &[AgentQuota],
    flight_log: &DailyFlightLog,
    host_power: Option<&HostPowerState>,
) -> A2uiMessage {
    let map: HashMap<String, SessionSnapshot> = sessions
        .iter()
        .cloned()
        .map(|s| (s.session_key.clone(), s))
        .collect();
    A2uiMessage::create_surface(CreateSurfacePayload {
        surface_id: MISSION_CONTROL_SURFACE_ID.to_string(),
        catalog_id: HERDALL_CATALOG_ID.to_string(),
        components: Vec::new(),
        data_model: Some(build_mission_data_model(
            host_name,
            daemon_epoch,
            seq,
            &map,
            quotas,
            flight_log,
            host_power,
        )),
    })
}

/// Builds a single-message A2UI v1.0 `createSurface` snapshot for `session_detail:<session_key>`.
pub fn build_session_detail_create_surface(
    daemon_epoch: &str,
    session: &SessionSnapshot,
    events: &[CanonicalEvent],
) -> A2uiMessage {
    let milestones = group_milestones(events);
    A2uiMessage::create_surface(CreateSurfacePayload {
        surface_id: session_detail_surface_id(&session.session_key),
        catalog_id: HERDALL_CATALOG_ID.to_string(),
        components: Vec::new(),
        data_model: Some(json!({
            "daemon_epoch": daemon_epoch,
            "session": session,
            "events": events,
            "milestones": milestones,
        })),
    })
}

const MAX_DETAIL_EVENTS: usize = 50;

/// Stateful per-SSE-connection projector that converts canonical `StreamEvent`s into minimal
/// A2UI v1.0 `updateDataModel` (or full `createSurface` on resync) messages.
pub struct MissionControlProjector {
    host_name: String,
    daemon_epoch: String,
    detail_session: Option<String>,
    detail_created: bool,
    detail_events: Vec<CanonicalEvent>,
    sessions: HashMap<String, SessionSnapshot>,
    last_summary: MissionSummary,
    last_attention: Vec<AttentionItem>,
    last_order: Vec<String>,
    last_quotas: Vec<AgentQuota>,
    last_flight_log: DailyFlightLog,
    last_host_power: Option<HostPowerState>,
    last_seq: u64,
    knows_kept_open: bool,
}

impl MissionControlProjector {
    pub fn new(
        host_name: impl Into<String>,
        daemon_epoch: impl Into<String>,
        detail_session: Option<String>,
    ) -> Self {
        Self {
            host_name: host_name.into(),
            daemon_epoch: daemon_epoch.into(),
            detail_session,
            detail_created: false,
            detail_events: Vec::new(),
            sessions: HashMap::new(),
            last_summary: MissionSummary::default(),
            last_attention: Vec::new(),
            last_order: Vec::new(),
            last_quotas: Vec::new(),
            last_flight_log: DailyFlightLog::default(),
            last_host_power: None,
            last_seq: 0,
            knows_kept_open: false,
        }
    }

    /// Whether this app said that it files old news of open windows under "Earlier". Apps before
    /// 1.3 would show an old failure as a new one for days, so they do not get those sessions.
    pub fn set_knows_kept_open(&mut self, knows: bool) {
        self.knows_kept_open = knows;
    }

    pub fn watched_detail_session(&self) -> Option<&str> {
        self.detail_session.as_deref()
    }

    /// Dynamically switches (or clears) the watched session detail surface on a persistent stream.
    /// Returns `Some(deleteSurface(old_key))` iff a different detail surface had already been created.
    pub fn set_detail_session(&mut self, session_key: Option<String>) -> Option<A2uiMessage> {
        if self.detail_session == session_key {
            return None;
        }
        let delete_msg = if self.detail_created {
            self.detail_session
                .as_ref()
                .map(|old| A2uiMessage::delete_surface(session_detail_surface_id(old)))
        } else {
            None
        };
        self.detail_session = session_key;
        self.detail_created = false;
        self.detail_events.clear();
        delete_msg
    }

    /// Initializes (or resyncs) the watched `session_detail:<key>` surface and caches its events.
    pub fn init_detail_surface(
        &mut self,
        session: &SessionSnapshot,
        mut events: Vec<CanonicalEvent>,
    ) -> A2uiMessage {
        events.truncate(MAX_DETAIL_EVENTS);
        self.detail_created = true;
        self.detail_events = events;
        build_session_detail_create_surface(&self.daemon_epoch, session, &self.detail_events)
    }

    /// Initializes the projector from a full session + quota list and emits the initial `createSurface`.
    pub fn reset_with_snapshot(
        &mut self,
        seq: u64,
        sessions: Vec<SessionSnapshot>,
        quotas: Vec<AgentQuota>,
    ) -> A2uiMessage {
        self.reset_with_snapshot_and_flight_log(seq, sessions, quotas, DailyFlightLog::default())
    }

    pub fn reset_with_snapshot_and_flight_log(
        &mut self,
        seq: u64,
        sessions: Vec<SessionSnapshot>,
        quotas: Vec<AgentQuota>,
        flight_log: DailyFlightLog,
    ) -> A2uiMessage {
        self.reset_with_snapshot_full(seq, sessions, quotas, flight_log, None)
    }

    pub fn reset_with_snapshot_full(
        &mut self,
        seq: u64,
        sessions: Vec<SessionSnapshot>,
        quotas: Vec<AgentQuota>,
        flight_log: DailyFlightLog,
        host_power: Option<HostPowerState>,
    ) -> A2uiMessage {
        self.sessions.clear();
        for s in sessions {
            if self.knows_kept_open || !s.kept_open {
                self.sessions.insert(s.session_key.clone(), s);
            }
        }
        self.last_summary = compute_summary(&self.sessions);
        self.last_attention = compute_attention(&self.sessions);
        self.last_order = sort_session_keys(&self.sessions);
        self.last_quotas = quotas;
        self.last_flight_log = flight_log;
        self.last_host_power = host_power;
        self.last_seq = seq;

        A2uiMessage::create_surface(CreateSurfacePayload {
            surface_id: MISSION_CONTROL_SURFACE_ID.to_string(),
            catalog_id: HERDALL_CATALOG_ID.to_string(),
            components: Vec::new(),
            data_model: Some(build_mission_data_model(
                &self.host_name,
                &self.daemon_epoch,
                seq,
                &self.sessions,
                &self.last_quotas,
                &self.last_flight_log,
                self.last_host_power.as_ref(),
            )),
        })
    }

    /// Projects a canonical `StreamEvent` into zero or more minimal A2UI v1.0 messages.
    pub fn apply_stream_event(&mut self, ev: &StreamEvent) -> Vec<A2uiMessage> {
        match ev {
            StreamEvent::InitialSnapshot {
                seq,
                sessions,
                quotas,
                flight_log,
                host_power,
                ..
            } => {
                vec![self.reset_with_snapshot_full(
                    *seq,
                    sessions.clone(),
                    quotas.clone(),
                    flight_log.clone(),
                    host_power.clone(),
                )]
            }
            StreamEvent::SessionUpdated { daemon_epoch, seq, session, .. }
                if session.kept_open && !self.knows_kept_open =>
            {
                if !self.sessions.contains_key(&session.session_key) {
                    let mut msgs = Vec::new();
                    self.push_derived_deltas(*seq, &mut msgs);
                    // Not in the list, but its page can be open.
                    if self.detail_created && self.detail_session.as_deref() == Some(session.session_key.as_str()) {
                        msgs.push(A2uiMessage::update_data_model(
                            session_detail_surface_id(&session.session_key),
                            "/session",
                            serde_json::to_value(session).unwrap_or(Value::Null),
                        ));
                    }
                    return msgs;
                }
                self.apply_stream_event(&StreamEvent::SessionRemoved {
                    daemon_epoch: daemon_epoch.clone(),
                    seq: *seq,
                    session_key: session.session_key.clone(),
                    folded_into_parent: false,
                })
            }
            StreamEvent::SessionUpdated {
                seq,
                session,
                flight_log,
                ..
            } => {
                self.sessions
                    .insert(session.session_key.clone(), session.as_ref().clone());
                let mut msgs = Vec::new();
                let ptr = format!(
                    "/sessions/{}",
                    escape_json_pointer_segment(&session.session_key)
                );
                msgs.push(A2uiMessage::update_data_model(
                    MISSION_CONTROL_SURFACE_ID,
                    ptr,
                    serde_json::to_value(session).unwrap_or(Value::Null),
                ));
                if let Some(fl) = flight_log {
                    if fl != &self.last_flight_log {
                        self.last_flight_log = fl.clone();
                        msgs.push(A2uiMessage::update_data_model(
                            MISSION_CONTROL_SURFACE_ID,
                            "/flight_log",
                            serde_json::to_value(fl).unwrap_or(Value::Null),
                        ));
                    }
                }
                self.push_derived_deltas(*seq, &mut msgs);
                if self.detail_session.as_deref() == Some(session.session_key.as_str()) {
                    if !self.detail_created {
                        self.detail_created = true;
                        msgs.push(build_session_detail_create_surface(
                            &self.daemon_epoch,
                            session,
                            &self.detail_events,
                        ));
                    } else {
                        msgs.push(A2uiMessage::update_data_model(
                            session_detail_surface_id(&session.session_key),
                            "/session",
                            serde_json::to_value(session).unwrap_or(Value::Null),
                        ));
                    }
                }
                msgs
            }
            StreamEvent::SessionRemoved {
                seq, session_key, ..
            } => {
                self.sessions.remove(session_key);
                let mut msgs = Vec::new();
                let ptr = format!("/sessions/{}", escape_json_pointer_segment(session_key));
                // A2UI v1.0 explicit deletion uses `"value": null`.
                msgs.push(A2uiMessage::update_data_model(
                    MISSION_CONTROL_SURFACE_ID,
                    ptr,
                    Value::Null,
                ));
                self.push_derived_deltas(*seq, &mut msgs);
                if self.detail_session.as_deref() == Some(session_key.as_str()) {
                    let was_created = self.detail_created;
                    self.detail_created = false;
                    self.detail_events.clear();
                    if was_created {
                        msgs.push(A2uiMessage::delete_surface(session_detail_surface_id(
                            session_key,
                        )));
                    }
                }
                msgs
            }
            StreamEvent::EventAppended {
                session_key, event, ..
            } => {
                if self.detail_session.as_deref() == Some(session_key.as_str()) {
                    self.detail_events.insert(0, event.as_ref().clone());
                    self.detail_events.truncate(MAX_DETAIL_EVENTS);
                    if self.detail_created {
                        let surface_id = session_detail_surface_id(session_key);
                        let milestones = group_milestones(&self.detail_events);
                        vec![
                            A2uiMessage::update_data_model(
                                surface_id.clone(),
                                "/events",
                                serde_json::to_value(&self.detail_events).unwrap_or(Value::Null),
                            ),
                            A2uiMessage::update_data_model(
                                surface_id,
                                "/milestones",
                                serde_json::to_value(&milestones).unwrap_or(Value::Null),
                            ),
                        ]
                    } else {
                        Vec::new()
                    }
                } else {
                    Vec::new()
                }
            }
            StreamEvent::QuotasUpdated { seq, quotas, .. } => {
                let mut msgs = Vec::new();
                if quotas_changed_or_refreshed(&self.last_quotas, quotas) {
                    self.last_quotas = quotas.clone();
                    msgs.push(A2uiMessage::update_data_model(
                        MISSION_CONTROL_SURFACE_ID,
                        "/quotas",
                        serde_json::to_value(quotas).unwrap_or(Value::Null),
                    ));
                }
                if *seq != self.last_seq {
                    self.last_seq = *seq;
                    msgs.push(A2uiMessage::update_data_model(
                        MISSION_CONTROL_SURFACE_ID,
                        "/host/seq",
                        Value::from(*seq),
                    ));
                }
                msgs
            }
            StreamEvent::FlightLogUpdated {
                seq, flight_log, ..
            } => {
                let mut msgs = Vec::new();
                if &self.last_flight_log != flight_log {
                    self.last_flight_log = flight_log.clone();
                    msgs.push(A2uiMessage::update_data_model(
                        MISSION_CONTROL_SURFACE_ID,
                        "/flight_log",
                        serde_json::to_value(flight_log).unwrap_or(Value::Null),
                    ));
                }
                if *seq != self.last_seq {
                    self.last_seq = *seq;
                    msgs.push(A2uiMessage::update_data_model(
                        MISSION_CONTROL_SURFACE_ID,
                        "/host/seq",
                        Value::from(*seq),
                    ));
                }
                msgs
            }
            StreamEvent::HostPowerUpdated { seq, power, .. } => {
                let mut msgs = Vec::new();
                if self.last_host_power.as_ref() != Some(power) {
                    self.last_host_power = Some(power.clone());
                    msgs.push(A2uiMessage::update_data_model(
                        MISSION_CONTROL_SURFACE_ID,
                        "/host/power",
                        serde_json::to_value(power).unwrap_or(Value::Null),
                    ));
                }
                if *seq != self.last_seq {
                    self.last_seq = *seq;
                    msgs.push(A2uiMessage::update_data_model(
                        MISSION_CONTROL_SURFACE_ID,
                        "/host/seq",
                        Value::from(*seq),
                    ));
                }
                msgs
            }
        }
    }

    fn push_derived_deltas(&mut self, seq: u64, msgs: &mut Vec<A2uiMessage>) {
        if seq != self.last_seq {
            self.last_seq = seq;
            msgs.push(A2uiMessage::update_data_model(
                MISSION_CONTROL_SURFACE_ID,
                "/host/seq",
                Value::from(seq),
            ));
        }
        let summary = compute_summary(&self.sessions);
        if summary != self.last_summary {
            self.last_summary = summary.clone();
            msgs.push(A2uiMessage::update_data_model(
                MISSION_CONTROL_SURFACE_ID,
                "/summary",
                serde_json::to_value(&summary).unwrap_or(Value::Null),
            ));
        }
        let attention = compute_attention(&self.sessions);
        if attention != self.last_attention {
            self.last_attention = attention.clone();
            msgs.push(A2uiMessage::update_data_model(
                MISSION_CONTROL_SURFACE_ID,
                "/attention",
                serde_json::to_value(&attention).unwrap_or(Value::Null),
            ));
        }
        let order = sort_session_keys(&self.sessions);
        if order != self.last_order {
            self.last_order = order.clone();
            msgs.push(A2uiMessage::update_data_model(
                MISSION_CONTROL_SURFACE_ID,
                "/order",
                serde_json::to_value(&order).unwrap_or(Value::Null),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{
        AgentKind, AgentSurface, EventKind, EventSource, WaitReason, WaitingState,
    };

    fn make_session(
        key: &str,
        status: SessionStatus,
        ts: i64,
        pinned: bool,
    ) -> SessionSnapshot {
        SessionSnapshot {
            session_key: key.into(),
            agent: AgentKind::Claude,
            surface: AgentSurface::Desktop,
            project_name: "herdall".into(),
            project_root: Some("/tmp/herdall".into()),
            cwd: Some("/tmp/herdall".into()),
            git_branch: Some("main".into()),
            status,
            model: Some("claude-sonnet".into()),
            seq: 1,
            turn_seq: 1,
            active_tools: vec![],
            waiting: (status == SessionStatus::WaitingInput).then(|| WaitingState {
                reason: WaitReason::Permission,
                message_preview: Some("Approve Bash?".into()),
                tool_name: Some("Bash".into()),
                target_summary: Some("rm -rf build".into()),
                since_ms: ts,
                escalated_from_subagent_id: None,
                gate: None,
                questions: vec![],
            }),
            active_subagents: vec![],
            files_touched: vec!["src/lib.rs".into()],
            last_prompt_preview: None,
            last_tool_summary: Some("Edit → src/lib.rs".into()),
            last_tool_duration_ms: Some(42),
            last_outcome_preview: None,
            last_error: (status == SessionStatus::Error).then(|| "exit status 1".into()),
            started_at_ms: ts - 1000,
            status_changed_at_ms: ts,
            last_event_at_ms: ts,
            turn_started_at_ms: Some(ts - 1000),
            last_turn_duration_ms: None,
            last_termination_reason: None,
            pinned,
            muted: false,
            digest: None,
            run: None,
            usage: None,
            quota_observed: false,
            rhythm: vec![],
            active_ms: 0,
            file_deltas: std::collections::BTreeMap::new(),
            last_outcome_detail: None,
            advisories: vec![],
            pending_steering_count: 0,
            brake_pending: false,
            last_steering_delivered_at_ms: None,
            watched: false,
            plan_steps: vec![],
            initial_goal: None,
            active_plan_path: None,
            last_gate_fallback: None,
            approval_posture: None,
            quota_auto_resume: None,
            agent_title: None,
            pull_request: None,
            line_totals: None,
            repo_root: None,
            active_allow_rules: Vec::new(),
            reply_route: None,
            cloud: None,
            kept_open: false,
        }
    }

    #[test]
    fn emits_a2ui_v1_create_surface_and_minimal_deltas_with_null_deletion() {
        assert_eq!(escape_json_pointer_segment("a~b/c:d"), "a~0b~1c:d");

        let mut proj = MissionControlProjector::new(
            "Alex's Mac",
            "epoch-1",
            Some("claude:s1".into()),
        );
        let s1 = make_session("claude:s1", SessionStatus::Running, 1000, false);
        let init = proj.reset_with_snapshot(1, vec![s1.clone()], vec![]);
        let _ = proj.init_detail_surface(&s1, vec![]);
        let init_json = serde_json::to_value(&init).unwrap();
        assert_eq!(init_json["version"], "1.0");
        assert_eq!(init_json["createSurface"]["surfaceId"], "mission_control");
        assert_eq!(
            init_json["createSurface"]["catalogId"],
            HERDALL_CATALOG_ID
        );
        assert!(init_json["createSurface"].get("components").is_none());
        assert_eq!(init_json["createSurface"]["dataModel"]["summary"]["running"], 1);

        // Same status update with new tool summary: summary/attention/order stay unchanged -> only session + seq + detail!
        let mut s1_same_status = s1.clone();
        s1_same_status.last_tool_summary = Some("Bash → cargo test".into());
        s1_same_status.seq = 2;
        let deltas = proj.apply_stream_event(&StreamEvent::SessionUpdated {
            daemon_epoch: "epoch-1".into(),
            seq: 2,
            session: Box::new(s1_same_status),
            flight_log: None,
        });
        let paths: Vec<&str> = deltas
            .iter()
            .filter_map(|m| m.update_data_model.as_ref().map(|u| u.path.as_str()))
            .collect();
        assert_eq!(paths, vec!["/sessions/claude:s1", "/host/seq", "/session"]);

        // Add WaitingInput session -> updates summary, attention, and puts s2 ahead of s1 in /order
        let s2 = make_session("claude:s2", SessionStatus::WaitingInput, 1100, false);
        let deltas2 = proj.apply_stream_event(&StreamEvent::SessionUpdated {
            daemon_epoch: "epoch-1".into(),
            seq: 3,
            session: Box::new(s2),
            flight_log: None,
        });
        let order_msg = deltas2
            .iter()
            .find(|m| {
                m.update_data_model
                    .as_ref()
                    .is_some_and(|u| u.path == "/order")
            })
            .unwrap();
        assert_eq!(
            order_msg.update_data_model.as_ref().unwrap().value,
            json!(["claude:s2", "claude:s1"])
        );

        // Remove s1 -> explicit `"value": null` in updateDataModel + deleteSurface for watched detail!
        let rem = proj.apply_stream_event(&StreamEvent::SessionRemoved {
            daemon_epoch: "epoch-1".into(),
            seq: 4,
            session_key: "claude:s1".into(),
            folded_into_parent: false,
        });
        let del_session_msg = rem
            .iter()
            .find(|m| {
                m.update_data_model
                    .as_ref()
                    .is_some_and(|u| u.path == "/sessions/claude:s1")
            })
            .unwrap();
        let serialized = serde_json::to_string(del_session_msg).unwrap();
        assert!(serialized.contains("\"value\":null"));
        assert!(rem.iter().any(|m| {
            m.delete_surface
                .as_ref()
                .is_some_and(|d| d.surface_id == "session_detail:claude:s1")
        }));

        // Detail surface helper builds valid v1.0 createSurface
        let detail = build_session_detail_create_surface(
            "epoch-1",
            &s1,
            &[CanonicalEvent {
                id: Some(1),
                seq: 1,
                source: EventSource::Hook,
                session_key: "claude:s1".into(),
                agent: AgentKind::Claude,
                surface: AgentSurface::Desktop,
                timestamp_ms: 1000,
                cwd: Some("/tmp/herdall".into()),
                project_root: Some("/tmp/herdall".into()),
                model: None,
                kind: EventKind::SessionStarted,
                parent_session_key: None,
                subagent_label_hint: None,
                subagent_id: None,
                tool_human_summary: None,
                plan_steps_update: None,
            }],
        );
        let detail_json = serde_json::to_value(&detail).unwrap();
        assert_eq!(detail_json["version"], "1.0");
        assert_eq!(
            detail_json["createSurface"]["surfaceId"],
            "session_detail:claude:s1"
        );
        assert_eq!(detail_json["createSurface"]["dataModel"]["events"].as_array().unwrap().len(), 1);
        assert!(detail_json["createSurface"]["dataModel"]["milestones"].is_array());
    }

    #[test]
    fn an_old_error_of_an_open_window_asks_for_nothing() {
        let mut old = make_session("claude:old", SessionStatus::Error, 1000, false);
        old.kept_open = true;
        let idle = make_session("claude:idle", SessionStatus::Idle, 500, false);
        let map = HashMap::from([(old.session_key.clone(), old), (idle.session_key.clone(), idle)]);
        assert!(compute_attention(&map).is_empty());
        assert_eq!((compute_summary(&map).error, compute_summary(&map).idle), (0, 2));
        assert_eq!(sort_session_keys(&map), ["claude:idle", "claude:old"]);
    }

    #[test]
    fn projects_classified_error_attention_and_live_milestones() {
        let mut s_err = make_session("antigravity:e1", SessionStatus::Error, 2000, false);
        s_err.last_error = Some(
            "generating and executing: transport error (ResourceExhausted, HTTP 429): Individual quota reached"
                .into(),
        );
        let mut map = HashMap::new();
        map.insert(s_err.session_key.clone(), s_err.clone());
        let att = compute_attention(&map);
        assert_eq!(att.len(), 1);
        assert_eq!(att[0].headline, "Quota / rate limit reached");

        let mut proj = MissionControlProjector::new(
            "Mac",
            "epoch-1",
            Some("antigravity:e1".into()),
        );
        proj.init_detail_surface(&s_err, Vec::new());
        let deltas = proj.apply_stream_event(&StreamEvent::EventAppended {
            daemon_epoch: "epoch-1".into(),
            seq: 2,
            session_key: "antigravity:e1".into(),
            event: Box::new(CanonicalEvent {
                id: Some(10),
                seq: 2,
                source: EventSource::Hook,
                session_key: "antigravity:e1".into(),
                agent: AgentKind::Antigravity,
                surface: AgentSurface::Cli,
                timestamp_ms: 3000,
                cwd: None,
                project_root: None,
                model: None,
                kind: EventKind::ToolFinished {
                    tool_call_id: None,
                    tool_name: "run_command".into(),
                    target_summary: Some("cargo test".into()),
                    ok: true,
                    error_summary: None,
                    duration_ms: Some(1200),
                },
                parent_session_key: None,
                subagent_label_hint: None,
                subagent_id: None,
                tool_human_summary: None,
                plan_steps_update: None,
            }),
        });
        assert!(deltas.iter().any(|m| {
            m.update_data_model
                .as_ref()
                .is_some_and(|u| u.path == "/milestones")
        }));
    }

    #[test]
    fn an_older_app_never_gets_old_news_of_an_open_window() {
        let session = |key: &str, kept_open: bool| -> SessionSnapshot {
            serde_json::from_value(json!({
                "session_key": key, "agent": "claude", "surface": "cli", "project_name": "demo", "status": "error",
                "seq": 1, "turn_seq": 1, "started_at_ms": 1, "status_changed_at_ms": 1, "last_event_at_ms": 1,
                "kept_open": kept_open
            }))
            .unwrap()
        };
        let update = |seq: u64, key: &str| StreamEvent::SessionUpdated {
            daemon_epoch: "e".into(),
            seq,
            session: Box::new(session(key, true)),
            flight_log: None,
        };
        for knows in [false, true] {
            let mut proj = MissionControlProjector::new("Mac", "e", None);
            proj.set_knows_kept_open(knows);
            let first = proj.reset_with_snapshot(1, vec![session("a", false), session("b", true)], vec![]);
            let first = serde_json::to_value(&first).unwrap();
            let listed = first["createSurface"]["dataModel"]["sessions"].as_object().unwrap().len();
            assert_eq!(listed, if knows { 2 } else { 1 });
            // News that gets old leaves the list of an older app, once.
            let value_of = |msgs: Vec<A2uiMessage>, path: &str| {
                msgs.into_iter().filter_map(|m| m.update_data_model).find(|u| u.path == path).map(|u| u.value)
            };
            let left = value_of(proj.apply_stream_event(&update(2, "a")), "/sessions/a").unwrap();
            assert_eq!(serde_json::to_value(left).unwrap().is_null(), !knows);
            assert_eq!(value_of(proj.apply_stream_event(&update(3, "a")), "/sessions/a").is_some(), knows);
            // Its open page goes on.
            proj.set_detail_session(Some("a".into()));
            proj.init_detail_surface(&session("a", true), vec![]);
            assert!(value_of(proj.apply_stream_event(&update(4, "a")), "/session").is_some());
        }
    }

    #[test]
    fn projects_quotas_in_snapshot_and_minimal_delta_on_quotas_updated() {
        use crate::protocol::QuotaWindow;

        let mut proj = MissionControlProjector::new("Mac", "epoch-1", None);
        let init = proj.reset_with_snapshot(1, vec![], vec![]);
        let init_json = serde_json::to_value(&init).unwrap();
        assert_eq!(init_json["createSurface"]["dataModel"]["quotas"], json!([]));

        let q = vec![AgentQuota {
            agent: AgentKind::Claude,
            windows: vec![QuotaWindow {
                label: "5h".into(),
                remaining_pct: 76,
                resets_at_ms: Some(1_800_000_000_000),
                period: None,
            }],
            updated_at_ms: 1_799_990_000_000,
        }];
        let deltas = proj.apply_stream_event(&StreamEvent::QuotasUpdated {
            daemon_epoch: "epoch-1".into(),
            seq: 2,
            quotas: q.clone(),
        });
        let paths: Vec<&str> = deltas
            .iter()
            .filter_map(|m| m.update_data_model.as_ref().map(|u| u.path.as_str()))
            .collect();
        assert_eq!(paths, vec!["/quotas", "/host/seq"]);

        // Semantically identical quota update (only updated_at_ms bumped) does NOT re-emit /quotas
        let mut q2 = q;
        q2[0].updated_at_ms += 60_000;
        let deltas2 = proj.apply_stream_event(&StreamEvent::QuotasUpdated {
            daemon_epoch: "epoch-1".into(),
            seq: 3,
            quotas: q2.clone(),
        });
        let paths2: Vec<&str> = deltas2
            .iter()
            .filter_map(|m| m.update_data_model.as_ref().map(|u| u.path.as_str()))
            .collect();
        assert_eq!(paths2, vec!["/host/seq"]);

        // At >= 10 minutes unchanged heartbeat, freshness keepalive DOES re-emit /quotas
        let mut q3 = q2;
        q3[0].updated_at_ms += crate::usage::QUOTA_FRESHNESS_KEEPALIVE_MS;
        let deltas3 = proj.apply_stream_event(&StreamEvent::QuotasUpdated {
            daemon_epoch: "epoch-1".into(),
            seq: 4,
            quotas: q3,
        });
        let paths3: Vec<&str> = deltas3
            .iter()
            .filter_map(|m| m.update_data_model.as_ref().map(|u| u.path.as_str()))
            .collect();
        assert_eq!(paths3, vec!["/quotas", "/host/seq"]);

        // FlightLogUpdated emits minimal /flight_log + /host/seq delta
        let fl = crate::protocol::DailyFlightLog {
            today_missions: 3,
            today_active_ms: 900_000,
            today_edits: 5,
            today_commands: 12,
            today_repos: 2,
            last_7_days: vec![],
        };
        let fl_deltas = proj.apply_stream_event(&StreamEvent::FlightLogUpdated {
            daemon_epoch: "epoch-1".into(),
            seq: 5,
            flight_log: fl,
        });
        let fl_paths: Vec<&str> = fl_deltas
            .iter()
            .filter_map(|m| m.update_data_model.as_ref().map(|u| u.path.as_str()))
            .collect();
        assert_eq!(fl_paths, vec!["/flight_log", "/host/seq"]);
    }
}
