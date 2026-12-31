use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    Antigravity,
    Claude,
    Grok,
    Codex,
    Gemini,
    Opencode,
    Windsurf,
    Cline,
    /// Only its cloud sessions, see `adapters::devin`.
    Devin,
    Custom,
}

impl AgentKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            AgentKind::Antigravity => "antigravity",
            AgentKind::Claude => "claude",
            AgentKind::Grok => "grok",
            AgentKind::Codex => "codex",
            AgentKind::Gemini => "gemini",
            AgentKind::Opencode => "opencode",
            AgentKind::Windsurf => "windsurf",
            AgentKind::Cline => "cline",
            AgentKind::Devin => "devin",
            AgentKind::Custom => "custom",
        }
    }
}

impl fmt::Display for AgentKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for AgentKind {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "antigravity" | "agy" => Ok(AgentKind::Antigravity),
            "claude" | "claude-code" | "claude_code" => Ok(AgentKind::Claude),
            "grok" | "grok-build" | "grok_build" | "cursor" => Ok(AgentKind::Grok),
            "codex" | "codex-cli" | "codex_cli" | "openai-codex" => Ok(AgentKind::Codex),
            "gemini" | "gemini-cli" | "gemini_cli" => Ok(AgentKind::Gemini),
            "opencode" | "open-code" | "open_code" => Ok(AgentKind::Opencode),
            "windsurf" | "cascade" => Ok(AgentKind::Windsurf),
            "cline" | "roo" | "roo-code" | "roo_code" => Ok(AgentKind::Cline),
            "devin" => Ok(AgentKind::Devin),
            "custom" | "run" | "harness" | "webhook" | "workflow" => Ok(AgentKind::Custom),
            other => Err(format!("unknown agent kind: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSurface {
    Cli,
    Desktop,
    Ide,
    Unknown,
}

impl AgentSurface {
    pub fn as_str(&self) -> &'static str {
        match self {
            AgentSurface::Cli => "cli",
            AgentSurface::Desktop => "desktop",
            AgentSurface::Ide => "ide",
            AgentSurface::Unknown => "unknown",
        }
    }
}

impl FromStr for AgentSurface {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "cli" => Ok(AgentSurface::Cli),
            "desktop" => Ok(AgentSurface::Desktop),
            "ide" => Ok(AgentSurface::Ide),
            _ => Ok(AgentSurface::Unknown),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProcessIdentity {
    pub pid: u32,
    pub start_time_usec: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvHints {
    #[serde(default)]
    pub term_program: Option<String>,
    #[serde(default)]
    pub entrypoint: Option<String>,
    #[serde(default)]
    pub has_tmux: bool,
    #[serde(default)]
    pub has_ssh_tty: bool,
    #[serde(default)]
    pub git_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_root_hint: Option<String>,
    /// Main repository root the emitter's existing `read_git_info` walk already found (a linked
    /// worktree resolves to its main checkout). Read in the TCC-authorized hook process, so the
    /// daemon can group sessions in protected folders without touching them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_repo_root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_session_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tmux_pane: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tmux_socket: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iterm_session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub term_session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kitty_window_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wezterm_pane: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zellij_session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rex_block: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_proc: Option<ProcessIdentity>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ancestor_procs: Vec<ProcessIdentity>,
}

/// Strictly loopback-only local terminal / IDE teleportation metadata.
/// NEVER embedded in `SessionSnapshot`, SQLite, LAN TLS, E2EE Relay, or APNs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalTeleportHints {
    pub session_key: String,
    pub agent: AgentKind,
    pub surface: AgentSurface,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub term_program: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tmux_pane: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tmux_socket: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iterm_session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub term_session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kitty_window_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wezterm_pane: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zellij_session: Option<String>,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileLineDelta {
    #[serde(default)]
    pub added: u32,
    #[serde(default)]
    pub removed: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdvisoryKind {
    FileCollision,
    RepoConcurrentEdit,
    FixLoop,
    ToolStall,
    ContextRot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdvisorySeverity {
    Info,
    Warning,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionAdvisory {
    pub id: String,
    pub kind: AdvisoryKind,
    pub severity: AdvisorySeverity,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related_sessions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_path: Option<String>,
    pub since_ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostPowerState {
    #[serde(default)]
    pub on_ac: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battery_pct: Option<u8>,
    #[serde(default)]
    pub awake_guard_active: bool,
    #[serde(default)]
    pub updated_at_ms: i64,
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero_u64(v: &u64) -> bool {
    *v == 0
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyFlightDay {
    pub day_label: String,
    pub missions: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyFlightLog {
    #[serde(default)]
    pub today_missions: u32,
    #[serde(default)]
    pub today_active_ms: u64,
    #[serde(default)]
    pub today_edits: u32,
    #[serde(default)]
    pub today_commands: u32,
    #[serde(default)]
    pub today_repos: u32,
    #[serde(default)]
    pub last_7_days: Vec<DailyFlightDay>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionUsage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_used_pct: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_usd_micros: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuotaWindow {
    pub label: String,
    pub remaining_pct: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at_ms: Option<i64>,
    /// Billing period of a spend window (`daily`, `weekly`, `monthly`). Only set on the Claude
    /// `spend` window; open-ended on the wire.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<String>,
}

/// Label of the Claude spend-limit window inside its `AgentQuota`.
pub const QUOTA_WINDOW_SPEND: &str = "spend";

/// The open pull request (or GitLab merge request) for the session's branch, as the agent
/// reports it. Cleared when the agent stops reporting it (merged or closed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestInfo {
    pub number: u64,
    /// `https://` link to the PR. Present on LAN and loopback only: the relay client strips it
    /// before anything leaves the machine (`relay::client::relay_view`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// `approved`, `pending`, `changes_requested`, `draft`. Open-ended on the wire.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_state: Option<String>,
    /// `mr` for a GitLab merge request, absent for GitHub. Open-ended on the wire.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

/// Agent-reported line totals for the whole session.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineTotals {
    #[serde(default)]
    pub added: u64,
    #[serde(default)]
    pub removed: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentQuota {
    pub agent: AgentKind,
    #[serde(default)]
    pub windows: Vec<QuotaWindow>,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageHint {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<SessionUsage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota: Option<AgentQuota>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// True when the local transcript verified first-party OAuth subscription auth
    /// (e.g. Claude Desktop `oauth-*` / `credential: "login"`), allowing the session to
    /// display the account's live quota without falsely tagging API-key/Bedrock/Vertex runs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub subscription_auth: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuotasFile {
    #[serde(default)]
    pub max_seq: u64,
    #[serde(default)]
    pub quotas: Vec<AgentQuota>,
}

/// How an agent turn ended, read by `herdall emit` from the agent's own transcript when the hook
/// payload does not say (Gemini `AfterAgent` fires identically for a completed turn and a terminal
/// API error). Emit→daemon UDS only: never stored, never on the client wire. `error_summary` is
/// already redacted (`summarize_error`) in the hook process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnEndHint {
    /// `stop_failure` today; the adapter ignores any other value.
    pub termination_reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_summary: Option<String>,
}

/// Zero-DOM serialize-only wire envelope used by `herdall emit` so valid hook JSON
/// is forwarded straight over UDS without parsing into a `serde_json::Value` DOM tree.
#[derive(Debug, Serialize)]
pub struct UdsHookWire<'a> {
    pub op: &'static str,
    pub agent: AgentKind,
    pub event_hint: &'a str,
    pub received_at_ms: i64,
    pub parent_pid: Option<u32>,
    pub env_hints: &'a EnvHints,
    pub payload: &'a RawValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage_hint: Option<&'a UsageHint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome_detail: Option<&'a str>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_end_hint: Option<&'a TurnEndHint>,
    /// Gate requests only: the hook client understands `GateLeaseLine` keepalives.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gate_lease: bool,
}

impl<'a> UdsHookWire<'a> {
    pub fn new(
        agent: AgentKind,
        event_hint: &'a str,
        received_at_ms: i64,
        parent_pid: Option<u32>,
        env_hints: &'a EnvHints,
        payload: &'a RawValue,
    ) -> Self {
        Self {
            op: "hook",
            agent,
            event_hint,
            received_at_ms,
            parent_pid,
            env_hints,
            payload,
            usage_hint: None,
            outcome_detail: None,
            turn_end_hint: None,
            gate_lease: false,
        }
    }

    pub fn with_usage_hint(mut self, hint: Option<&'a UsageHint>) -> Self {
        self.usage_hint = hint;
        self
    }

    pub fn with_outcome_detail(mut self, detail: Option<&'a str>) -> Self {
        self.outcome_detail = detail;
        self
    }

    pub fn with_turn_end_hint(mut self, hint: Option<&'a TurnEndHint>) -> Self {
        self.turn_end_hint = hint;
        self
    }

    pub fn with_gate_lease(mut self, lease: bool) -> Self {
        self.gate_lease = lease;
        self
    }

    pub fn new_gate(
        agent: AgentKind,
        event_hint: &'a str,
        received_at_ms: i64,
        parent_pid: Option<u32>,
        env_hints: &'a EnvHints,
        payload: &'a RawValue,
    ) -> Self {
        Self {
            op: "gate",
            agent,
            event_hint,
            received_at_ms,
            parent_pid,
            env_hints,
            payload,
            usage_hint: None,
            outcome_detail: None,
            turn_end_hint: None,
            gate_lease: false,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct UdsPingWire {
    pub op: &'static str,
}

impl Default for UdsPingWire {
    fn default() -> Self {
        Self { op: "ping" }
    }
}

/// Daemon-side deserialized hook envelope. Uses `serde_json::Value` because internally-tagged
/// serde enums (`#[serde(tag = "op")]`) do not support deserializing `Box<RawValue>`, and the
/// daemon immediately inspects fields in `adapters/*`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RawHookEnvelope {
    pub agent: AgentKind,
    pub event_hint: String,
    pub received_at_ms: i64,
    #[serde(default)]
    pub parent_pid: Option<u32>,
    #[serde(default)]
    pub env_hints: EnvHints,
    #[serde(default)]
    pub payload: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage_hint: Option<UsageHint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome_detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_end_hint: Option<TurnEndHint>,
    /// Gate requests only: the hook client understands `GateLeaseLine` keepalives, so the gate
    /// may be extended. Must arrive in the initial request line.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gate_lease: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UdsPollSteeringPayload {
    pub agent: AgentKind,
    pub event_hint: String,
    pub session_id: String,
    #[serde(default)]
    pub continuation_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UdsSteeringReply {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdout: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_kind: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatchUpDigest {
    pub since_ms: i64,
    pub generated_at_ms: i64,
    pub completed_turns: u32,
    pub files_touched_count: u32,
    pub waiting_count: u32,
    pub error_count: u32,
    pub quota_exhausted_count: u32,
    #[serde(default)]
    pub highlights: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum UdsRequest {
    Hook(RawHookEnvelope),
    Gate(RawHookEnvelope),
    PollSteering(UdsPollSteeringPayload),
    /// Opens a long-lived channel of JSON lines in both directions (`open_reply::channel`).
    ReplyChannel { agent: AgentKind },
    Ping,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventSource {
    Hook,
    Transcript,
    Reconciler,
    RunApi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitReason {
    Permission,
    Question,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EventKind {
    SessionStarted,
    TurnStarted {
        prompt_preview: Option<String>,
        invocation_num: Option<u32>,
    },
    ToolStarted {
        tool_call_id: Option<String>,
        tool_name: String,
        target_summary: Option<String>,
    },
    ToolFinished {
        tool_call_id: Option<String>,
        tool_name: String,
        target_summary: Option<String>,
        ok: bool,
        error_summary: Option<String>,
        duration_ms: Option<u64>,
    },
    WaitingForInput {
        reason: WaitReason,
        message_preview: Option<String>,
        tool_name: Option<String>,
        target_summary: Option<String>,
    },
    SubagentStarted {
        subagent_id: Option<String>,
        label: Option<String>,
    },
    SubagentFinished {
        subagent_id: Option<String>,
        ok: Option<bool>,
    },
    ActivityPing,
    TurnFinished {
        termination_reason: Option<String>,
        error_summary: Option<String>,
        outcome_preview: Option<String>,
        fully_idle: Option<bool>,
    },
    SessionEnded {
        reason: Option<String>,
        /// Why the session ended in an error, already redacted (`summarize_error`). Only Cursor's
        /// `sessionEnd.error_message` carries one today; the engine uses it as the last turn's
        /// error when the session is already in Error.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error_summary: Option<String>,
    },
}

impl EventKind {
    pub fn kind_name(&self) -> &'static str {
        match self {
            EventKind::SessionStarted => "session_started",
            EventKind::TurnStarted { .. } => "turn_started",
            EventKind::ToolStarted { .. } => "tool_started",
            EventKind::ToolFinished { .. } => "tool_finished",
            EventKind::WaitingForInput { .. } => "waiting_for_input",
            EventKind::SubagentStarted { .. } => "subagent_started",
            EventKind::SubagentFinished { .. } => "subagent_finished",
            EventKind::ActivityPing => "activity_ping",
            EventKind::TurnFinished { .. } => "turn_finished",
            EventKind::SessionEnded { .. } => "session_ended",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanStepsUpdate {
    Replace(Vec<RunNode>),
    Upsert(RunNode),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalEvent {
    #[serde(default)]
    pub id: Option<i64>,
    #[serde(default)]
    pub seq: u64,
    pub source: EventSource,
    pub session_key: String,
    pub agent: AgentKind,
    pub surface: AgentSurface,
    pub timestamp_ms: i64,
    pub cwd: Option<String>,
    pub project_root: Option<String>,
    pub model: Option<String>,
    pub kind: EventKind,
    #[serde(skip)]
    pub parent_session_key: Option<String>,
    #[serde(skip)]
    pub subagent_label_hint: Option<String>,
    #[serde(skip)]
    pub subagent_id: Option<String>,
    #[serde(skip)]
    pub tool_human_summary: Option<String>,
    #[serde(skip)]
    pub plan_steps_update: Option<PlanStepsUpdate>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Running,
    WaitingInput,
    Idle,
    Error,
    Stale,
    Ended,
}

impl SessionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            SessionStatus::Running => "running",
            SessionStatus::WaitingInput => "waiting_input",
            SessionStatus::Idle => "idle",
            SessionStatus::Error => "error",
            SessionStatus::Stale => "stale",
            SessionStatus::Ended => "ended",
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(self, SessionStatus::Running | SessionStatus::WaitingInput)
    }

    pub fn badge(&self) -> &'static str {
        match self {
            SessionStatus::Running => "RUN",
            SessionStatus::WaitingInput => "WAIT",
            SessionStatus::Idle => "IDLE",
            SessionStatus::Error => "ERR",
            SessionStatus::Stale => "STALE",
            SessionStatus::Ended => "END",
        }
    }
}

impl FromStr for SessionStatus {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "running" => Ok(SessionStatus::Running),
            "waiting_input" => Ok(SessionStatus::WaitingInput),
            "idle" => Ok(SessionStatus::Idle),
            "error" => Ok(SessionStatus::Error),
            "stale" => Ok(SessionStatus::Stale),
            "ended" => Ok(SessionStatus::Ended),
            other => Err(format!("unknown session status: {other}")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveTool {
    pub tool_call_id: Option<String>,
    pub name: String,
    pub target_summary: Option<String>,
    pub started_at_ms: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GatePromptKind {
    #[default]
    Command,
    FileEdit,
    PlanApproval,
    Question,
    Generic,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateRiskLevel {
    Low,
    #[default]
    Medium,
    High,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateQuestionOption {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateQuestionItem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    pub question: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<GateQuestionOption>,
    #[serde(default)]
    pub multi_select: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingGateInfo {
    pub gate_id: String,
    pub payload_digest: String,
    pub tool_name: String,
    pub command_preview: String,
    pub expires_at_ms: i64,
    /// Latest deadline "More time" can reach. Present only for lease-capable gates; clients
    /// offer "More time" only while it is greater than `expires_at_ms`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_expires_at_ms: Option<i64>,
    #[serde(default)]
    pub remote_allowed: bool,
    #[serde(default)]
    pub kind: GatePromptKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_preview: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_preview: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines_added: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines_removed: Option<u32>,
    #[serde(default)]
    pub risk_level: GateRiskLevel,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub risk_reasons: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_rule_suggestion: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub questions: Vec<GateQuestionItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitingState {
    pub reason: WaitReason,
    pub message_preview: Option<String>,
    pub tool_name: Option<String>,
    pub target_summary: Option<String>,
    pub since_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escalated_from_subagent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<PendingGateInfo>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub questions: Vec<GateQuestionItem>,
}

/// `GateFallbackInfo.reason`: the gate's window ran out with no remote decision.
pub const GATE_FALLBACK_TIMEOUT: &str = "timeout";
/// `GateFallbackInfo.reason`: the approval was answered on the computer (the agent's own dialog,
/// or the hook went away).
pub const GATE_FALLBACK_ANSWERED_ON_HOST: &str = "answered_on_host";
/// `GateFallbackInfo.reason`: the daemon (or the gate feature) stopped while the gate was open.
pub const GATE_FALLBACK_SHUTDOWN: &str = "shutdown";

/// Why the session's last remote approval ended without a remote decision and fell back to the
/// computer. Cleared on the next prompt, the next gate and session end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateFallbackInfo {
    pub gate_id: String,
    /// One of `timeout`, `answered_on_host`, `shutdown`. Open-ended on the wire: clients must
    /// tolerate unknown values.
    pub reason: String,
    pub at_ms: i64,
}

/// `ApprovalPosture.posture`: the agent asks before risky tools, so approvals can reach the phone.
pub const APPROVAL_POSTURE_GATED: &str = "gated";
/// `ApprovalPosture.posture`: file edits are approved automatically; other tools still ask.
pub const APPROVAL_POSTURE_EDITS_AUTO: &str = "edits_auto";
/// `ApprovalPosture.posture`: the agent only plans and does not run tools that need approval.
pub const APPROVAL_POSTURE_PLAN_ONLY: &str = "plan_only";
/// `ApprovalPosture.posture`: the agent never asks, so no approval will reach the phone.
pub const APPROVAL_POSTURE_UNGATED: &str = "ungated";

/// Whether the session's tool approvals can reach the phone, from the agent's own permission
/// mode. Agent-neutral: Claude Code fills it from `permission_mode`; other adapters may fill it
/// from their own mode. `None` until the agent reports a mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalPosture {
    /// One of `gated`, `edits_auto`, `plan_only`, `ungated`. Open-ended on the wire: clients must
    /// tolerate unknown values.
    pub posture: String,
    /// Short human label for the mode (for example "Approvals off").
    pub label: String,
}

/// `QuotaAutoResumeInfo.state`: Claude Code resumed the session on its own after a usage limit
/// reset.
pub const QUOTA_AUTO_RESUME_FIRED: &str = "fired";
/// `QuotaAutoResumeInfo.state`: an armed auto-resume did not run (it went stale).
pub const QUOTA_AUTO_RESUME_STALE: &str = "stale";
/// `QuotaAutoResumeInfo.state`: auto-resume is off for this usage limit.
pub const QUOTA_AUTO_RESUME_DISABLED: &str = "disabled";
/// How long clients show a `QuotaAutoResumeInfo` after `at_ms`. The daemon only clears the notice
/// on the session's next prompt; clients hide older entries themselves. For this long the daemon
/// also keeps a non-ended session visible (un-retiring or un-dismissing it), since the notice
/// usually arrives hours after the usage-limit stop, past the Error/Idle visibility windows.
pub const QUOTA_AUTO_RESUME_VISIBLE_MS: i64 = 30 * 60 * 1000;

/// The last usage-limit auto-resume notice the agent reported for this session (Claude Code's
/// `quota_auto_resume_*` notifications). Informational only: it never raises a push. Cleared on
/// the session's next prompt; clients hide it once it is older than
/// `QUOTA_AUTO_RESUME_VISIBLE_MS`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuotaAutoResumeInfo {
    /// One of `fired`, `stale`, `disabled`. Open-ended on the wire: clients must tolerate unknown
    /// values.
    pub state: String,
    /// The agent's own notice text, redacted and truncated like a prompt preview.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    pub at_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubagentStatus {
    Running,
    Waiting,
    Done,
    Error,
}

fn default_subagent_status() -> SubagentStatus {
    SubagentStatus::Running
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveSubagent {
    pub id: Option<String>,
    pub label: Option<String>,
    pub started_at_ms: i64,
    #[serde(default = "default_subagent_status")]
    pub status: SubagentStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at_ms: Option<i64>,
}

impl ActiveSubagent {
    pub fn is_active(&self) -> bool {
        matches!(self.status, SubagentStatus::Running | SubagentStatus::Waiting)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityPhase {
    Planning,
    Exploring,
    Editing,
    BuildingTesting,
    Delegating,
    WaitingApproval,
    WaitingAnswer,
    Error,
    Idle,
    Stale,
    Ended,
}

impl ActivityPhase {
    pub fn badge(&self) -> &'static str {
        match self {
            ActivityPhase::Planning => "PLAN",
            ActivityPhase::Exploring => "READ",
            ActivityPhase::Editing => "EDIT",
            ActivityPhase::BuildingTesting => "BUILD",
            ActivityPhase::Delegating => "SUB",
            ActivityPhase::WaitingApproval | ActivityPhase::WaitingAnswer => "WAIT",
            ActivityPhase::Error => "ERR",
            ActivityPhase::Idle => "IDLE",
            ActivityPhase::Stale => "STALE",
            ActivityPhase::Ended => "END",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            ActivityPhase::Planning => "Planning",
            ActivityPhase::Exploring => "Exploring code",
            ActivityPhase::Editing => "Editing code",
            ActivityPhase::BuildingTesting => "Building & testing",
            ActivityPhase::Delegating => "Running subagents",
            ActivityPhase::WaitingApproval => "Waiting for approval",
            ActivityPhase::WaitingAnswer => "Waiting for answer",
            ActivityPhase::Error => "Blocked by error",
            ActivityPhase::Idle => "Idle",
            ActivityPhase::Stale => "Stale",
            ActivityPhase::Ended => "Ended",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionDigestStats {
    #[serde(default)]
    pub reads: u32,
    #[serde(default)]
    pub edits: u32,
    #[serde(default)]
    pub commands: u32,
    #[serde(default)]
    pub files_edited: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionDigest {
    pub phase: ActivityPhase,
    pub headline: String,
    #[serde(default)]
    pub goal: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub stats: SessionDigestStats,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Milestone {
    pub id: String,
    pub phase: ActivityPhase,
    pub title: String,
    #[serde(default)]
    pub detail: Option<String>,
    pub count: u32,
    pub started_at_ms: i64,
    pub ended_at_ms: i64,
    #[serde(default)]
    pub ok: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunKind {
    Agent,
    Loop,
    Graph,
    Workflow,
}

impl FromStr for RunKind {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "agent" => Ok(RunKind::Agent),
            "loop" => Ok(RunKind::Loop),
            "graph" | "dag" => Ok(RunKind::Graph),
            "workflow" | "pipeline" | "webhook" | "cron" => Ok(RunKind::Workflow),
            other => Err(format!("unknown run kind: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PulseOutcome {
    Ok,
    Warn,
    Error,
}

impl FromStr for PulseOutcome {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "ok" | "pass" | "success" => Ok(PulseOutcome::Ok),
            "warn" | "warning" | "retry" | "wait" => Ok(PulseOutcome::Warn),
            "error" | "err" | "fail" | "failed" => Ok(PulseOutcome::Error),
            other => Err(format!("unknown pulse outcome: {other}")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunNode {
    pub id: String,
    pub label: String,
    /// "pending" | "active" | "done" | "error" | "skipped"
    pub state: String,
}

/// Optional long-running mission / harness metadata for autonomous loops, graphs, workflows,
/// webhooks, or custom agent runs. Strictly optional so existing IDE hook snapshots are unchanged.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunMetadata {
    #[serde(default)]
    pub kind: Option<RunKind>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub harness: Option<String>,
    #[serde(default)]
    pub badge: Option<String>,
    #[serde(default)]
    pub accent: Option<String>,
    #[serde(default)]
    pub progress_pct: Option<u8>,
    #[serde(default)]
    pub iteration_current: Option<u32>,
    #[serde(default)]
    pub iteration_total: Option<u32>,
    #[serde(default)]
    pub nodes: Vec<RunNode>,
    #[serde(default)]
    pub current_node: Option<String>,
    #[serde(default)]
    pub pulse: Option<String>,
    #[serde(default)]
    pub heartbeat_ttl_sec: Option<u64>,
    #[serde(default)]
    pub metrics: BTreeMap<String, String>,
    #[serde(default)]
    pub rhythm: Vec<PulseOutcome>,
}

/// Ergonomic HTTP / CLI payload accepted by `POST /v1/runs/{run_id}/event` and `herdall run ...`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RunEventRequest {
    #[serde(default)]
    pub run_id: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub harness: Option<String>,
    #[serde(default)]
    pub badge: Option<String>,
    #[serde(default)]
    pub accent: Option<String>,
    #[serde(default)]
    pub kind: Option<RunKind>,
    #[serde(default)]
    pub progress: Option<f32>,
    #[serde(default)]
    pub progress_pct: Option<u8>,
    #[serde(default, alias = "iteration")]
    pub iteration_current: Option<u32>,
    #[serde(default, alias = "total")]
    pub iteration_total: Option<u32>,
    #[serde(default)]
    pub nodes: Option<Vec<RunNode>>,
    #[serde(default)]
    pub stages: Option<Vec<String>>,
    #[serde(default, alias = "node")]
    pub current_node: Option<String>,
    #[serde(default, alias = "message")]
    pub pulse: Option<String>,
    #[serde(default)]
    pub goal: Option<String>,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub git_branch: Option<String>,
    #[serde(default)]
    pub outcome: Option<PulseOutcome>,
    #[serde(default)]
    pub waiting_message: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub heartbeat_ttl_sec: Option<u64>,
    #[serde(default)]
    pub metrics: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSnapshot {
    pub session_key: String,
    pub agent: AgentKind,
    pub surface: AgentSurface,
    pub project_name: String,
    pub project_root: Option<String>,
    pub cwd: Option<String>,
    pub git_branch: Option<String>,
    pub status: SessionStatus,
    pub model: Option<String>,
    pub seq: u64,
    pub turn_seq: u32,
    #[serde(default)]
    pub active_tools: Vec<ActiveTool>,
    #[serde(default)]
    pub waiting: Option<WaitingState>,
    #[serde(default)]
    pub active_subagents: Vec<ActiveSubagent>,
    #[serde(default)]
    pub files_touched: Vec<String>,
    pub last_prompt_preview: Option<String>,
    pub last_tool_summary: Option<String>,
    pub last_tool_duration_ms: Option<u64>,
    pub last_outcome_preview: Option<String>,
    pub last_error: Option<String>,
    pub started_at_ms: i64,
    pub status_changed_at_ms: i64,
    pub last_event_at_ms: i64,
    #[serde(default)]
    pub turn_started_at_ms: Option<i64>,
    #[serde(default)]
    pub last_turn_duration_ms: Option<u64>,
    #[serde(default)]
    pub last_termination_reason: Option<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub digest: Option<SessionDigest>,
    #[serde(default)]
    pub run: Option<RunMetadata>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<SessionUsage>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub quota_observed: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rhythm: Vec<PulseOutcome>,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub active_ms: u64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub file_deltas: BTreeMap<String, FileLineDelta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_outcome_detail: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub advisories: Vec<SessionAdvisory>,
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub pending_steering_count: u8,
    #[serde(default, skip_serializing_if = "is_false")]
    pub brake_pending: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_steering_delivered_at_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub watched: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plan_steps: Vec<RunNode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_goal: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_plan_path: Option<String>,
    /// Why the last remote approval fell back to the computer, while that is still news.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_gate_fallback: Option<GateFallbackInfo>,
    /// Whether this session's approvals can reach the phone (the agent's permission mode).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_posture: Option<ApprovalPosture>,
    /// The last usage-limit auto-resume notice for this session, until the next prompt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_auto_resume: Option<QuotaAutoResumeInfo>,
    /// The agent's own session title (Claude `session_name`), redacted, at most 80 characters,
    /// never a trivial label. Agent-neutral.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_title: Option<String>,
    /// The open pull request for the session's branch. Its `url` never crosses the relay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<PullRequestInfo>,
    /// Agent-reported lines added and removed in this session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_totals: Option<LineTotals>,
    /// Main repository root: resolves a linked worktree to its main checkout (via `commondir`),
    /// equal to the repository root for a normal checkout. Used by clients to group sessions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_root: Option<String>,
    /// Active RAM-only low-risk session allow rules (never persisted; never High risk).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub active_allow_rules: Vec<ActiveAllowRuleInfo>,
    /// Where a message to this finished session goes: `open_reply::route`, open-ended. Kept as it
    /// is while the agent works. Not restored from SQLite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_route: Option<String>,
    /// Set for a session on a cloud machine, which this device only watches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud: Option<CloudOrigin>,
    /// Old news that is only still listed because the session is open on the computer. Clients
    /// file it under "earlier" and never count or announce it. Set on the way out, never stored.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kept_open: bool,
}

/// Where a cloud session runs (`crate::cloud`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudOrigin {
    /// The session's page at its own service, where the user can answer it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The machine itself alerts the phones, so this device must not do it again.
    #[serde(default, skip)]
    pub alerts_elsewhere: bool,
    /// It was on the board before this device looked, so it is no news to anybody.
    #[serde(default, skip)]
    pub already_told: bool,
}

/// Active RAM-only low-risk session allow rule exposed for mobile/desktop audit and 1-tap revoke.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveAllowRuleInfo {
    /// "shell" | "edit" | "plan_approval" | "question" | "tool"
    pub tool_kind: String,
    pub pattern: String,
    pub expires_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedDeviceInfo {
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub created_at_ms: i64,
    pub last_seen_ms: i64,
    pub revoked_at_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionPref {
    pub session_key: String,
    pub pinned: bool,
    pub muted: bool,
    pub dismissed_at_ms: Option<i64>,
    pub updated_at_ms: i64,
}

impl SessionSnapshot {
    pub fn display_badge(&self) -> &'static str {
        if self.status == SessionStatus::Running {
            if let Some(ref d) = self.digest {
                return d.phase.badge();
            }
            if !self.active_tools.is_empty() {
                return "TOOL";
            }
        }
        self.status.badge()
    }

    pub fn has_running_subagents(&self) -> bool {
        self.active_subagents.iter().any(ActiveSubagent::is_active)
    }

    pub fn running_subagents_count(&self) -> usize {
        self.active_subagents
            .iter()
            .filter(|s| s.is_active())
            .count()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StreamEvent {
    InitialSnapshot {
        daemon_epoch: String,
        seq: u64,
        resync_required: bool,
        sessions: Vec<SessionSnapshot>,
        #[serde(default)]
        quotas: Vec<AgentQuota>,
        #[serde(default)]
        flight_log: DailyFlightLog,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host_power: Option<HostPowerState>,
    },
    SessionUpdated {
        daemon_epoch: String,
        seq: u64,
        session: Box<SessionSnapshot>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        flight_log: Option<DailyFlightLog>,
    },
    SessionRemoved {
        daemon_epoch: String,
        seq: u64,
        session_key: String,
        /// Daemon-internal, never on the wire: the removed session was never one of its own but a
        /// subagent ghost folded into its parent, or upkeep that Devin does by itself. So the agent
        /// behind it is still running, and the cloud board drops it too. Consumers that release
        /// per-session resources on removal (pending gates) must leave it alone.
        #[serde(skip)]
        taken_back: bool,
    },
    EventAppended {
        daemon_epoch: String,
        seq: u64,
        session_key: String,
        event: Box<CanonicalEvent>,
    },
    QuotasUpdated {
        daemon_epoch: String,
        seq: u64,
        quotas: Vec<AgentQuota>,
    },
    FlightLogUpdated {
        daemon_epoch: String,
        seq: u64,
        flight_log: DailyFlightLog,
    },
    HostPowerUpdated {
        daemon_epoch: String,
        seq: u64,
        power: HostPowerState,
    },
}

impl StreamEvent {
    pub fn seq(&self) -> u64 {
        match self {
            StreamEvent::InitialSnapshot { seq, .. }
            | StreamEvent::SessionUpdated { seq, .. }
            | StreamEvent::SessionRemoved { seq, .. }
            | StreamEvent::EventAppended { seq, .. }
            | StreamEvent::QuotasUpdated { seq, .. }
            | StreamEvent::FlightLogUpdated { seq, .. }
            | StreamEvent::HostPowerUpdated { seq, .. } => *seq,
        }
    }

    pub fn event_name(&self) -> &'static str {
        match self {
            StreamEvent::InitialSnapshot { .. } => "initial_snapshot",
            StreamEvent::SessionUpdated { .. } => "session_updated",
            StreamEvent::SessionRemoved { .. } => "session_removed",
            StreamEvent::EventAppended { .. } => "event_appended",
            StreamEvent::QuotasUpdated { .. } => "quotas_updated",
            StreamEvent::FlightLogUpdated { .. } => "flight_log_updated",
            StreamEvent::HostPowerUpdated { .. } => "host_power_updated",
        }
    }

    /// Distinguishes `EventAppended` (order 0) from terminal `SessionUpdated`/`SessionRemoved`/`InitialSnapshot`/`QuotasUpdated`/`FlightLogUpdated`/`HostPowerUpdated` (order 1)
    /// when both share the same monotonic `seq`.
    pub fn dedup_key(&self) -> (u64, u8) {
        match self {
            StreamEvent::EventAppended { seq, .. } => (*seq, 0),
            StreamEvent::InitialSnapshot { seq, .. }
            | StreamEvent::SessionUpdated { seq, .. }
            | StreamEvent::SessionRemoved { seq, .. }
            | StreamEvent::QuotasUpdated { seq, .. }
            | StreamEvent::FlightLogUpdated { seq, .. }
            | StreamEvent::HostPowerUpdated { seq, .. } => (*seq, 1),
        }
    }

    pub fn is_terminal_for_seq(&self) -> bool {
        !matches!(self, StreamEvent::EventAppended { .. })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentDiagnostics {
    pub last_raw_at_ms: Option<i64>,
    pub last_parsed_at_ms: Option<i64>,
    pub accepted_count: u64,
    pub dropped_count: u64,
    pub last_drop_reason: Option<String>,
    #[serde(default)]
    pub last_dropped_shape: Option<Vec<String>>,
}

pub type IngestDiagnostics = BTreeMap<AgentKind, AgentDiagnostics>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthResponse {
    pub ok: bool,
    pub version: String,
    pub daemon_epoch: String,
    pub uptime_sec: u64,
    pub active_sessions: usize,
    pub sse_clients: usize,
    pub ingest_diagnostics: IngestDiagnostics,
    #[serde(default)]
    pub gate_enabled: bool,
    #[serde(default)]
    pub can_approve: bool,
    #[serde(default)]
    pub steering_enabled: bool,
    #[serde(default)]
    pub can_steer: bool,
    #[serde(default)]
    pub inbox_enabled: bool,
    #[serde(default)]
    pub remote_handoff_enabled: bool,
    #[serde(default)]
    pub remote_idle_reply_enabled: bool,
    /// Replies go into open sessions (`HandoffConfig.open_reply_enabled`).
    #[serde(default)]
    pub open_reply_enabled: bool,
    /// The caller may use that; for the computer itself the same as `open_reply_enabled`.
    #[serde(default)]
    pub remote_open_reply_enabled: bool,
    /// `GET /v1/history` exists here.
    #[serde(default)]
    pub history_enabled: bool,
    #[serde(default)]
    pub file_preview_mode: String,
    #[serde(default)]
    pub file_preview_remote_enabled: bool,
    /// How long a turn has to take for a "finished" alert, `0` = never. Absent from older daemons.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_turn_notify_secs: Option<u64>,
    /// Names this computer in the id of a low-limit alert (`ApnsDispatcher::alert_host_tag`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert_host_tag: Option<String>,
    /// `macos|linux`: without the Mac app, a phone names a command instead of a switch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_os: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionsResponse {
    pub daemon_epoch: String,
    pub seq: u64,
    pub sessions: Vec<SessionSnapshot>,
    #[serde(default)]
    pub quotas: Vec<AgentQuota>,
    #[serde(default)]
    pub flight_log: DailyFlightLog,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionResponse {
    pub daemon_epoch: String,
    pub session: SessionSnapshot,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventsResponse {
    pub events: Vec<CanonicalEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobalEventsResponse {
    pub daemon_epoch: String,
    pub events: Vec<CanonicalEvent>,
}

/// Builds a URL-safe composite session key `"{agent}:{sanitized_native_id}"` by replacing
/// path/query/fragment delimiters (`/`, `?`, `#`, whitespace) with `_`.
pub fn make_session_key(agent: AgentKind, native_session_id: &str) -> String {
    let sanitized: String = native_session_id
        .trim()
        .chars()
        .map(|c| {
            if matches!(c, '/' | '?' | '#') || c.is_whitespace() {
                '_'
            } else {
                c
            }
        })
        .collect();
    format!("{}:{}", agent.as_str(), sanitized)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn uds_hook_wire_raw_value_roundtrips_into_uds_request() {
        let raw_payload = RawValue::from_string(
            r#"{"conversationId":"conv-1","toolCall":{"name":"run_command"}}"#.into(),
        )
        .unwrap();
        let hints = EnvHints {
            term_program: Some("iTerm.app".into()),
            entrypoint: None,
            has_tmux: true,
            has_ssh_tty: false,
            git_branch: None,
            ..Default::default()
        };
        let wire = UdsHookWire::new(
            AgentKind::Antigravity,
            "PostToolUse",
            1_700_000_000_000,
            Some(4242),
            &hints,
            &raw_payload,
        );
        let serialized = serde_json::to_string(&wire).unwrap();
        assert!(serialized.contains("\"op\":\"hook\""));

        let decoded: UdsRequest = serde_json::from_str(&serialized).unwrap();
        match decoded {
            UdsRequest::Hook(env) => {
                assert_eq!(env.agent, AgentKind::Antigravity);
                assert_eq!(env.event_hint, "PostToolUse");
                assert_eq!(env.parent_pid, Some(4242));
                assert!(env.env_hints.has_tmux);
                assert_eq!(env.payload["conversationId"], json!("conv-1"));
            }
            _ => panic!("expected Hook variant"),
        }

        let ping_json = serde_json::to_string(&UdsPingWire::default()).unwrap();
        assert_eq!(ping_json, "{\"op\":\"ping\"}");
        assert_eq!(
            serde_json::from_str::<UdsRequest>(&ping_json).unwrap(),
            UdsRequest::Ping
        );
    }

    #[test]
    fn session_key_sanitizes_url_delimiters() {
        assert_eq!(
            make_session_key(AgentKind::Claude, "  proj/sub?a=1#frag two "),
            "claude:proj_sub_a=1_frag_two"
        );
    }

    #[test]
    fn display_badge_and_stream_event_roundtrip() {
        let mut snap = SessionSnapshot {
            session_key: make_session_key(AgentKind::Claude, "s1"),
            agent: AgentKind::Claude,
            surface: AgentSurface::Desktop,
            project_name: "herdall".into(),
            project_root: Some("/tmp/herdall".into()),
            cwd: Some("/tmp/herdall".into()),
            git_branch: Some("main".into()),
            status: SessionStatus::Running,
            model: Some("claude-sonnet".into()),
            seq: 7,
            turn_seq: 1,
            active_tools: vec![],
            waiting: None,
            active_subagents: vec![],
            files_touched: vec!["src/protocol.rs".into()],
            last_prompt_preview: Some("implement protocol".into()),
            last_tool_summary: Some("Edit → src/protocol.rs".into()),
            last_tool_duration_ms: Some(120),
            last_outcome_preview: None,
            last_error: None,
            started_at_ms: 1000,
            status_changed_at_ms: 1000,
            last_event_at_ms: 2000,
            turn_started_at_ms: Some(1000),
            last_turn_duration_ms: None,
            last_termination_reason: None,
            pinned: false,
            muted: false,
            digest: None,
            run: None,
            usage: Some(SessionUsage {
                context_tokens: Some(128_000),
                context_window_tokens: Some(200_000),
                context_used_pct: Some(64),
                cost_usd_micros: Some(1_450_000),
            }),
            quota_observed: true,
            rhythm: vec![PulseOutcome::Ok],
            active_ms: 120_000,
            file_deltas: BTreeMap::new(),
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
        };
        assert_eq!(snap.display_badge(), "RUN");

        snap.active_tools.push(ActiveTool {
            tool_call_id: Some("t1".into()),
            name: "Bash".into(),
            target_summary: Some("cargo test".into()),
            started_at_ms: 2000,
        });
        assert_eq!(snap.display_badge(), "TOOL");

        let ev = StreamEvent::SessionUpdated {
            daemon_epoch: "ep-1".into(),
            seq: 7,
            session: Box::new(snap),
            flight_log: None,
        };
        assert_eq!(ev.seq(), 7);
        assert_eq!(ev.event_name(), "session_updated");
        let encoded = serde_json::to_string(&ev).unwrap();
        assert!(
            !encoded.contains("plan_steps"),
            "empty plan_steps must be omitted on the wire"
        );
        let decoded: StreamEvent = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, ev);

        let mut diag = BTreeMap::new();
        diag.insert(
            AgentKind::Grok,
            AgentDiagnostics {
                last_raw_at_ms: Some(2000),
                last_parsed_at_ms: None,
                accepted_count: 0,
                dropped_count: 1,
                last_drop_reason: Some("missing session_id".into()),
                last_dropped_shape: Some(vec!["hookEventName".into()]),
            },
        );
        let health = HealthResponse {
            ok: true,
            version: "0.1.0".into(),
            daemon_epoch: "ep-1".into(),
            uptime_sec: 12,
            active_sessions: 1,
            sse_clients: 0,
            ingest_diagnostics: diag,
            gate_enabled: false,
            can_approve: false,
            steering_enabled: false,
            can_steer: false,
            inbox_enabled: false,
            remote_handoff_enabled: false,
            remote_idle_reply_enabled: false,
            open_reply_enabled: false,
            remote_open_reply_enabled: false,
            history_enabled: true,
            file_preview_mode: "off".into(),
            file_preview_remote_enabled: false,
            long_turn_notify_secs: None,
            alert_host_tag: None,
            host_os: None,
        };
        let health_json = serde_json::to_string(&health).unwrap();
        assert!(!health_json.contains("long_turn_notify_secs"));
        let health_back: HealthResponse = serde_json::from_str(&health_json).unwrap();
        assert_eq!(health_back, health);

        let q_ev = StreamEvent::QuotasUpdated {
            daemon_epoch: "ep-1".into(),
            seq: 8,
            quotas: vec![AgentQuota {
                agent: AgentKind::Claude,
                windows: vec![QuotaWindow {
                    label: "5h".into(),
                    remaining_pct: 76,
                    resets_at_ms: Some(1_800_000_000_000),
                    period: None,
                }],
                updated_at_ms: 1_799_990_000_000,
            }],
        };
        assert_eq!(q_ev.seq(), 8);
        assert_eq!(q_ev.event_name(), "quotas_updated");
        assert_eq!(q_ev.dedup_key(), (8, 1));
        assert!(q_ev.is_terminal_for_seq());
        let q_round: StreamEvent =
            serde_json::from_str(&serde_json::to_string(&q_ev).unwrap()).unwrap();
        assert_eq!(q_round, q_ev);
    }

    #[test]
    fn usage_hint_wire_roundtrip_and_backward_compat_defaults() {
        let raw_payload = RawValue::from_string(r#"{"session_id":"c1"}"#.into()).unwrap();
        let hints = EnvHints::default();
        let usage_hint = UsageHint {
            usage: Some(SessionUsage {
                context_tokens: Some(50_000),
                context_window_tokens: Some(200_000),
                context_used_pct: Some(25),
                cost_usd_micros: None,
            }),
            quota: None,
            model: Some("claude-sonnet-4-5".into()),
            subscription_auth: false,
        };
        let wire = UdsHookWire::new(
            AgentKind::Claude,
            "PostToolUse",
            1_700_000_000_000,
            None,
            &hints,
            &raw_payload,
        )
        .with_usage_hint(Some(&usage_hint))
        .with_outcome_detail(Some("## Summary\n- All checks passed"));
        let serialized = serde_json::to_string(&wire).unwrap();
        let decoded: UdsRequest = serde_json::from_str(&serialized).unwrap();
        match decoded {
            UdsRequest::Hook(env) => {
                assert_eq!(env.usage_hint, Some(usage_hint));
                assert_eq!(
                    env.outcome_detail.as_deref(),
                    Some("## Summary\n- All checks passed")
                );
            }
            _ => {
                panic!("expected Hook")
            }
        }

        // Legacy hook frame without `outcome_detail` defaults cleanly to None
        let legacy_wire = UdsHookWire::new(
            AgentKind::Claude,
            "PostToolUse",
            1_700_000_000_000,
            None,
            &hints,
            &raw_payload,
        );
        let legacy_json = serde_json::to_string(&legacy_wire).unwrap();
        assert!(!legacy_json.contains("outcome_detail"));
        match serde_json::from_str::<UdsRequest>(&legacy_json).unwrap() {
            UdsRequest::Hook(env) => {
                assert_eq!(env.usage_hint, None);
                assert_eq!(env.outcome_detail, None);
            }
            _ => panic!("expected Hook"),
        }

        // Legacy JSON without `quotas` field still deserializes cleanly
        let legacy_resp: SessionsResponse = serde_json::from_str(
            r#"{"daemon_epoch":"ep","seq":1,"sessions":[]}"#,
        )
        .unwrap();
        assert!(legacy_resp.quotas.is_empty());
    }

    #[test]
    fn env_hints_optional_fields_and_canonical_event_internal_skips() {
        let legacy: EnvHints = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy, EnvHints::default());
        assert_eq!(legacy.project_root_hint, None);
        assert_eq!(legacy.parent_session_key, None);

        let empty = EnvHints::default();
        let empty_json = serde_json::to_string(&empty).unwrap();
        assert!(!empty_json.contains("project_root_hint"));
        assert!(!empty_json.contains("parent_session_key"));
        assert!(!empty_json.contains("agent_proc"));
        assert!(!empty_json.contains("ancestor_procs"));

        let populated = EnvHints {
            git_branch: Some("main".into()),
            project_root_hint: Some("/Users/dev/storefront".into()),
            parent_session_key: Some("claude:root-1".into()),
            agent_proc: Some(ProcessIdentity {
                pid: 4242,
                start_time_usec: 1_700_000_000_000_123,
            }),
            ancestor_procs: vec![ProcessIdentity {
                pid: 4100,
                start_time_usec: 1_700_000_000_000_000,
            }],
            ..EnvHints::default()
        };
        let pop_json = serde_json::to_string(&populated).unwrap();
        let decoded: EnvHints = serde_json::from_str(&pop_json).unwrap();
        assert_eq!(decoded, populated);

        let ev = CanonicalEvent {
            id: Some(1),
            seq: 2,
            source: EventSource::Hook,
            session_key: "claude:s1".into(),
            agent: AgentKind::Claude,
            surface: AgentSurface::Cli,
            timestamp_ms: 1000,
            cwd: None,
            project_root: None,
            model: None,
            kind: EventKind::SessionStarted,
            parent_session_key: Some("claude:parent".into()),
            subagent_label_hint: Some("Explore".into()),
            subagent_id: Some("sub-1".into()),
            tool_human_summary: Some("Reading config".into()),
            plan_steps_update: Some(PlanStepsUpdate::Replace(vec![RunNode {
                id: "step-1".into(),
                label: "Audit config".into(),
                state: "active".into(),
            }])),
        };
        let ev_json = serde_json::to_string(&ev).unwrap();
        assert!(!ev_json.contains("subagent_id"));
        assert!(!ev_json.contains("tool_human_summary"));
        assert!(!ev_json.contains("parent_session_key"));
        assert!(!ev_json.contains("subagent_label_hint"));
        assert!(!ev_json.contains("plan_steps_update"));
        let ev_back: CanonicalEvent = serde_json::from_str(&ev_json).unwrap();
        assert_eq!(ev_back.subagent_id, None);
        assert_eq!(ev_back.tool_human_summary, None);
        assert_eq!(ev_back.plan_steps_update, None);
    }
}
