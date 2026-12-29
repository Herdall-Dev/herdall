//! Where a reply goes, and sending it there. The one path for the computer, LAN and relay.

use super::host::{HostState, SessionHost};
use super::{clean_reply_text, codex, grok, not_listening, refused, route, terminal, unconfirmed, window};
use super::{ChannelStatus, OpenReplies};
use crate::engine::SessionEngine;
use crate::handoff::{self, HandoffConfig};
use crate::hooks::claude_version::ClaudeVersion;
use crate::hooks::reply_plugins;
use crate::paths::HerdallPaths;
use crate::phone_error;
use crate::protocol::{AgentKind, AgentSurface, SessionSnapshot, SessionStatus, StreamEvent};
use anyhow::{anyhow, Result};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, watch};

/// After Enter in a terminal the prompt hook follows at once.
const PASTE_CONFIRM_TIMEOUT: Duration = Duration::from_secs(8);
const LOOK_AGAIN_EVERY: Duration = Duration::from_secs(10);
const VERSIONS_FRESH_FOR: Duration = Duration::from_secs(3600);
/// While an agent is missing or too old, the user may be updating it right now.
const TOO_OLD_FRESH_FOR: Duration = Duration::from_secs(60);
/// The channel (`$.process.open`) exists from here on.
pub const FIRST_CLAUDE: ClaudeVersion = ClaudeVersion(2, 1, 336);

#[derive(Clone)]
pub struct ReplyDesk {
    pub engine: SessionEngine,
    pub replies: OpenReplies,
    pub handoff_cfg: Arc<Mutex<HandoffConfig>>,
    pub home_dir: PathBuf,
    pub paths: HerdallPaths,
    pub versions: Versions,
}

/// Installed versions that decide what a session can take.
#[derive(Clone, Default)]
pub struct Versions {
    cached: Arc<Mutex<Option<(Instant, Installed)>>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Installed {
    pub claude: Option<ClaudeVersion>,
    pub codex: Option<ClaudeVersion>,
}

impl Installed {
    pub fn claude_can(&self) -> bool {
        self.claude.is_none_or(|v| v >= FIRST_CLAUDE)
    }

    pub fn codex_can(&self) -> bool {
        let (major, minor, patch) = codex::FIRST_VERSION;
        self.codex.is_some_and(|v| v >= ClaudeVersion(major, minor, patch))
    }
}

impl Versions {
    /// Blocking: may run `codex --version`.
    pub fn get(&self, home: &Path, paths: &HerdallPaths) -> Installed {
        let mut cached = self.cached.lock().unwrap_or_else(|e| e.into_inner());
        let before = cached.map(|(_, installed)| installed).unwrap_or_default();
        let can_all = before.claude_can() && before.codex_can();
        let fresh_for = if can_all { VERSIONS_FRESH_FOR } else { TOO_OLD_FRESH_FOR };
        match *cached {
            Some((at, installed)) if at.elapsed() < fresh_for => installed,
            _ => {
                let installed = Installed {
                    claude: crate::hooks::claude_version::load_stored_version(paths),
                    // On a busy computer the command can take too long; that says nothing.
                    codex: crate::cli::doctor::probe_agent_versions(home).codex.or(before.codex),
                };
                *cached = Some((Instant::now(), installed));
                installed
            }
        }
    }

    pub fn forget(&self) {
        *self.cached.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Caller {
    Computer,
    Phone(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replied {
    pub agent: AgentKind,
    /// `pid:<n>` of a new run, empty for an open session.
    pub launched: String,
    /// `open_session` or `new_run`.
    pub delivery: &'static str,
}

/// What decides the route of one session.
struct Facts<'a> {
    session: &'a SessionSnapshot,
    channel: Option<ChannelStatus>,
    /// None when no hook ever told the session's process.
    process: Option<HostState>,
    has_pane: bool,
    /// The window shows another conversation (`window::shows`).
    is_behind: bool,
    /// `OpenReplies::mark_unloaded`
    is_unloaded: bool,
    is_on: bool,
    installed: Installed,
}

/// None when nobody can tell whether the session is open.
fn route_of(facts: &Facts) -> Option<&'static str> {
    let on_or_setup = |r: &'static str| if facts.is_on { r } else { route::SETUP };
    if let Some(status) = facts.channel {
        return Some(on_or_setup(match status {
            ChannelStatus::Idle => route::OPEN,
            ChannelStatus::Stopped => route::STOPPED,
            ChannelStatus::Occupied => route::TERMINAL,
        }));
    }
    let agent = facts.session.agent;
    if facts.session.status == SessionStatus::Ended {
        return Some(route::CLOSED);
    }
    let Some(process) = facts.process else {
        return match agent {
            AgentKind::Claude | AgentKind::Codex | AgentKind::Gemini | AgentKind::Custom => None,
            _ if facts.session.status == SessionStatus::Stale => Some(route::CLOSED),
            _ => Some(route::TERMINAL),
        };
    };
    if process == HostState::Gone {
        return Some(route::CLOSED);
    }
    if facts.is_unloaded {
        return Some(route::CLOSED);
    }
    let was_stopped = facts.session.last_termination_reason.as_deref() == Some("user_canceled");
    Some(match agent {
        AgentKind::Claude if facts.installed.claude_can() => route::SETUP,
        AgentKind::Opencode | AgentKind::Cline => route::SETUP,
        // Esc pauses Codex's queue until the user's next turn.
        AgentKind::Codex if facts.installed.codex_can() && was_stopped => on_or_setup(route::STOPPED),
        AgentKind::Codex if facts.installed.codex_can() => on_or_setup(route::OPEN),
        AgentKind::Grok if process == HostState::GrokLeader => on_or_setup(route::OPEN),
        agent
            if terminal::is_supported(agent)
                && process == HostState::Own
                && facts.has_pane
                && !facts.is_behind
                && !matches!(facts.session.surface, AgentSurface::Desktop | AgentSurface::Ide) =>
        {
            on_or_setup(route::OPEN)
        }
        _ => route::TERMINAL,
    })
}

impl ReplyDesk {
    pub fn new(
        engine: SessionEngine,
        handoff_cfg: Arc<Mutex<HandoffConfig>>,
        home_dir: PathBuf,
        paths: HerdallPaths,
    ) -> Self {
        Self {
            engine,
            replies: OpenReplies::new(),
            handoff_cfg,
            home_dir,
            paths,
            versions: Versions::default(),
        }
    }

    fn config(&self) -> HandoffConfig {
        self.handoff_cfg.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn is_on(&self) -> bool {
        self.config().open_reply_enabled
    }

    /// At start: an update brings new plugins, the binary may have moved, and a removal that
    /// failed is tried again.
    pub fn needs_sync(&self) -> bool {
        self.is_on()
            || [AgentKind::Claude, AgentKind::Cline]
                .into_iter()
                .any(|agent| reply_plugins::is_left(&self.home_dir, &self.paths, agent))
    }

    /// The session's hooks come from a server that several windows share.
    pub async fn is_shared_host(&self, session_key: &str) -> bool {
        let found = self.engine.list_reply_hosts(Some(session_key.to_string())).await;
        let process = found.ok().and_then(|f| f.first().and_then(|(_, host)| host.process));
        let (Some(process), hosts) = (process, self.replies.hosts.clone()) else {
            return false;
        };
        let state = tokio::task::spawn_blocking(move || hosts.state(process)).await;
        matches!(state, Ok(HostState::CodexServer | HostState::GrokLeader))
    }

    /// Installs or removes the agents' plugins to match the switch.
    pub async fn sync_plugins(&self) {
        let desk = self.clone();
        let _ = tokio::task::spawn_blocking(move || {
            // One at a time, and the last one sees the newest switch.
            static SYNCING: Mutex<()> = Mutex::new(());
            let _one = SYNCING.lock().unwrap_or_else(|e| e.into_inner());
            reply_plugins::sync(&desk.home_dir, &desk.paths, desk.is_on());
            desk.versions.forget();
        })
        .await;
        self.replies.poke();
    }

    /// The switch, and for each agent whether replies work (`reply_plugins::status`).
    pub async fn agents(&self) -> (bool, Vec<reply_plugins::AgentReplies>) {
        let sessions = self.engine.list_reply_hosts(None).await.unwrap_or_default();
        let waiting: Vec<AgentKind> = self
            .routes(sessions)
            .await
            .into_iter()
            .filter(|(.., route)| *route == Some(route::SETUP))
            .map(|(session, ..)| session.agent)
            .collect();
        let (desk, is_on) = (self.clone(), self.is_on());
        let agents = tokio::task::spawn_blocking(move || {
            let installed = desk.versions.get(&desk.home_dir, &desk.paths);
            reply_plugins::status(&desk.home_dir, &desk.paths, is_on, installed, &waiting)
        })
        .await
        .unwrap_or_default();
        (is_on, agents)
    }

    pub(crate) async fn routes(&self, sessions: Vec<(SessionSnapshot, SessionHost)>) -> Vec<(SessionSnapshot, SessionHost, Option<HostState>, Option<&'static str>)> {
        let desk = self.clone();
        let is_on = self.config().open_reply_enabled;
        tokio::task::spawn_blocking(move || {
            let installed = desk.versions.get(&desk.home_dir, &desk.paths);
            sessions
                .into_iter()
                .map(|(session, host)| {
                    let process = host.process.map(|p| desk.replies.hosts.state(p));
                    let has_pane = is_on && terminal::Pane::of(&host).is_some();
                    let is_behind = has_pane
                        && process == Some(HostState::Own)
                        && terminal::is_supported(session.agent)
                        && handoff::extract_native_session_id(session.agent, &session.session_key).map_or(true, |id| {
                            !window::shows(session.agent, &id, &host, |other| desk.replies.hosts.is_alive(other))
                        });
                    let route = route_of(&Facts {
                        channel: desk.replies.channel_status(&session.session_key),
                        process,
                        has_pane: terminal::Pane::of(&host).is_some(),
                        is_behind,
                        is_unloaded: desk.replies.is_unloaded(&session.session_key),
                        is_on,
                        installed,
                        session: &session,
                    });
                    (session, host, process, route)
                })
                .collect()
        })
        .await
        .unwrap_or_default()
    }

    /// Sends `raw_text` as the session's next turn: into the open session when it takes messages,
    /// as a new run when it is closed.
    ///
    /// Runs on its own task: a caller that hangs up must not leave a message half delivered, or
    /// let a second one in beside it.
    pub async fn reply(&self, caller: &Caller, session_key: &str, raw_text: &str) -> Result<Replied> {
        let (desk, caller) = (self.clone(), caller.clone());
        let (key, text) = (session_key.to_string(), raw_text.to_string());
        tokio::spawn(async move { desk.reply_now(&caller, &key, &text).await })
            .await
            .unwrap_or_else(|_| unconfirmed())
    }

    async fn reply_now(&self, caller: &Caller, session_key: &str, raw_text: &str) -> Result<Replied> {
        let cfg = self.config();
        let (may_open, may_run) = match caller {
            Caller::Computer => (cfg.open_reply_enabled, true),
            Caller::Phone(id) => (cfg.can_device_open_reply(id), cfg.can_device_idle_reply(id)),
        };
        if !may_open && !may_run {
            return phone_error::fail(
                phone_error::NOT_ALLOWED,
                "remote idle session reply is not enabled for this device",
            );
        }
        // Held for a new run as well: two quick taps must not start two.
        let _one_at_a_time = self.replies.begin(session_key)?;
        let found = self.engine.list_reply_hosts(Some(session_key.to_string())).await?;
        let Some((session, ..)) = found.first() else {
            return phone_error::fail(phone_error::SESSION_NOT_FOUND, "session not found");
        };
        if matches!(session.status, SessionStatus::Running | SessionStatus::WaitingInput) {
            return phone_error::fail(
                phone_error::SESSION_ACTIVE,
                "session is currently active; use Steering instead",
            );
        }
        let text = clean_reply_text(raw_text)?;
        let Some((session, host, process, route)) = self.routes(found).await.pop() else {
            return Err(anyhow!("could not look at the session"));
        };
        match route {
            Some(route::OPEN) if may_open => {
                self.send_by_route(&session, &host, process, &text).await?;
                Ok(Replied {
                    agent: session.agent,
                    launched: String::new(),
                    delivery: "open_session",
                })
            }
            Some(route::OPEN) => phone_error::fail(
                phone_error::NOT_ALLOWED,
                "replies to open sessions are not enabled for this device",
            ),
            Some(route::STOPPED) => refused("the user stopped it; type in its window"),
            Some(route::CLOSED) | None => {
                if !may_run {
                    return phone_error::fail(
                        phone_error::NOT_ALLOWED,
                        "remote idle session reply is not enabled for this device",
                    );
                }
                let failed = match self.start_new_run(caller, &cfg, &session, text.clone()).await {
                    Err(e) if phone_error::code_of(&e) == phone_error::START_FAILED => e,
                    done => return done,
                };
                // `codex resume` in a window tells nobody before its first turn, and a second run
                // of that session fails at once. Its queue finds the window.
                let is_codex = session.agent == AgentKind::Codex && self.codex_can().await;
                if !(is_codex && may_open && cfg.open_reply_enabled) {
                    return Err(failed);
                }
                let id = handoff::extract_native_session_id(session.agent, session_key)?;
                match codex::send(&self.replies, &host, &self.home_dir, session_key, &id, &text).await {
                    Ok(()) => Ok(Replied {
                        agent: session.agent,
                        launched: String::new(),
                        delivery: "open_session",
                    }),
                    Err(e) if phone_error::code_of(&e) == phone_error::REPLY_UNCONFIRMED => Err(e),
                    Err(_) => Err(failed),
                }
            }
            Some(_) => not_listening(),
        }
    }

    async fn codex_can(&self) -> bool {
        let desk = self.clone();
        tokio::task::spawn_blocking(move || desk.versions.get(&desk.home_dir, &desk.paths).codex_can())
            .await
            .unwrap_or(false)
    }

    async fn send_by_route(
        &self,
        session: &SessionSnapshot,
        host: &SessionHost,
        process: Option<HostState>,
        text: &str,
    ) -> Result<()> {
        let key = &session.session_key;
        if would_run_as_command(session.agent, process, text) {
            return phone_error::fail(
                phone_error::TEXT_IS_COMMAND,
                "a text that begins with this sign would run as a command; begin with a word",
            );
        }
        if self.replies.channel_status(key).is_some() {
            return self.replies.send_by_channel(key, text, super::START_TIMEOUT).await;
        }
        let id = handoff::extract_native_session_id(session.agent, key)?;
        match (session.agent, process) {
            (AgentKind::Codex, _) => {
                let result = codex::send(&self.replies, host, &self.home_dir, key, &id, text).await;
                let was_refused = result
                    .as_ref()
                    .is_err_and(|e| phone_error::code_of(e) == phone_error::REPLY_REFUSED);
                if was_refused && process == Some(HostState::CodexServer) {
                    self.replies.mark_unloaded(key);
                }
                result
            }
            (AgentKind::Grok, Some(HostState::GrokLeader)) => {
                let cwd = session.cwd.as_deref().or(session.project_root.as_deref());
                let Some(cwd) = cwd else { return not_listening() };
                grok::send(&self.replies, key, &id, cwd, text).await
            }
            _ => {
                let (Some(pane), Some(process)) = (terminal::Pane::of(host), host.process) else {
                    return not_listening();
                };
                let mut seen = self.replies.watch_prompt(key, text);
                let (home, sent) = (self.home_dir.clone(), text.to_string());
                let (engine, key) = (self.engine.clone(), session.session_key.clone());
                let (hosts, agent) = (self.replies.hosts.clone(), session.agent);
                let runtime = tokio::runtime::Handle::current();
                tokio::task::spawn_blocking(move || {
                    // Asked anew each time: the user may move on while the paste is under way.
                    let is_shown = || {
                        let found = runtime.block_on(engine.list_reply_hosts(Some(key.clone())));
                        found.ok().and_then(|mut f| f.pop()).is_some_and(|(_, now)| {
                            now.process == Some(process)
                                && window::shows(agent, &id, &now, |other| hosts.is_alive(other))
                        })
                    };
                    terminal::paste(&pane, process, &home, is_shown, &sent)
                })
                .await??;
                tokio::select! {
                    was_seen = seen.within(PASTE_CONFIRM_TIMEOUT) => {
                        if was_seen { Ok(()) } else { unconfirmed() }
                    }
                    _ = self.replies.closing() => unconfirmed(),
                }
            }
        }
    }

    async fn start_new_run(
        &self,
        caller: &Caller,
        cfg: &HandoffConfig,
        session: &SessionSnapshot,
        text: String,
    ) -> Result<Replied> {
        let agent = session.agent;
        if !handoff::supports_idle_cli_resume(agent) {
            return phone_error::fail(
                phone_error::AGENT_UNSUPPORTED,
                format!(
                    "idle session reply only supports Tier-1 CLI agents (claude, codex, gemini); got {}",
                    agent.as_str()
                ),
            );
        }
        let Some(folder) = session.project_root.as_deref().or(session.cwd.as_deref()) else {
            return phone_error::fail(phone_error::FOLDER_MISSING, "session has no workspace directory");
        };
        let folder = match caller {
            Caller::Phone(_) => handoff::validate_plan_handoff_repo(cfg, folder)?,
            Caller::Computer => std::fs::canonicalize(folder).map_err(|_| {
                phone_error::PhoneError::new(phone_error::FOLDER_MISSING, "workspace directory not found")
            })?,
        };
        let id = handoff::extract_native_session_id(agent, &session.session_key)?;
        let launched = tokio::task::spawn_blocking(move || {
            handoff::spawn_idle_session_reply(agent, &id, &folder, &text)
        })
        .await??;
        Ok(Replied {
            agent,
            launched,
            delivery: "new_run",
        })
    }

    /// Keeps `SessionSnapshot.reply_route` of the finished sessions true.
    pub async fn keep_routes(self, mut stop: watch::Receiver<bool>) {
        let mut events = self.engine.subscribe();
        let mut look = tokio::time::interval(LOOK_AGAIN_EVERY);
        look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let only = tokio::select! {
                biased;
                _ = stop.changed() => return,
                event = events.recv() => match event {
                    Ok(StreamEvent::SessionUpdated { session, .. }) if !is_working(&session) => {
                        Some(session.session_key.clone())
                    }
                    Err(broadcast::error::RecvError::Closed) => return,
                    Err(broadcast::error::RecvError::Lagged(_)) => None,
                    Ok(_) => continue,
                },
                _ = self.replies.changed() => None,
                _ = look.tick() => None,
            };
            let Ok(sessions) = self.engine.list_reply_hosts(only).await else {
                return;
            };
            let sessions = sessions.into_iter().filter(|(s, _)| !is_working(s)).collect();
            for (session, _, _, route) in self.routes(sessions).await {
                if session.status == SessionStatus::Ended && session.reply_route.is_none() {
                    continue;
                }
                if session.reply_route.as_deref() != route {
                    let _ = self
                        .engine
                        .set_reply_route(session.session_key, route.map(str::to_string))
                        .await;
                }
            }
        }
    }
}

/// Claude Code refuses a plugin's prompt that starts with a slash, and a pasted text is read like
/// a typed one.
fn would_run_as_command(agent: AgentKind, process: Option<HostState>, text: &str) -> bool {
    match agent {
        AgentKind::Claude => text.starts_with('/'),
        _ => {
            terminal::is_supported(agent)
                && process != Some(HostState::GrokLeader)
                && text.starts_with(['/', '!', '@', '?'])
        }
    }
}

fn is_working(session: &SessionSnapshot) -> bool {
    matches!(session.status, SessionStatus::Running | SessionStatus::WaitingInput)
}

/// An agent's program with a `PATH` a login shell would have: a LaunchAgent's is minimal, and an
/// npm installed agent is a script that needs `node`.
pub(crate) fn cli_command(program: &Path) -> tokio::process::Command {
    let mut dirs: Vec<PathBuf> = program.parent().map(Path::to_path_buf).into_iter().collect();
    dirs.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from));
    let mut command = tokio::process::Command::new(program);
    if let Ok(path) = std::env::join_paths(dirs) {
        command.env("PATH", path);
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::RawHookEnvelope;
    use crate::protocol::SessionStatus::{Ended, Idle, Stale};
    use route::*;

    fn route(agent: AgentKind, change: impl Fn(&mut SessionSnapshot, &mut Facts2)) -> Option<&'static str> {
        let mut session: SessionSnapshot = serde_json::from_value(serde_json::json!({
            "session_key": format!("{}:s", agent.as_str()), "agent": agent, "surface": "cli",
            "project_name": "p", "status": "idle", "seq": 1, "turn_seq": 1,
            "started_at_ms": 1, "status_changed_at_ms": 1, "last_event_at_ms": 1
        }))
        .unwrap();
        let mut f = Facts2 {
            channel: None,
            process: Some(HostState::Own),
            has_pane: false,
            is_behind: false,
            is_unloaded: false,
            is_on: true,
            installed: Installed {
                claude: Some(FIRST_CLAUDE),
                codex: Some(ClaudeVersion(0, 180, 0)),
            },
        };
        change(&mut session, &mut f);
        route_of(&Facts {
            session: &session,
            channel: f.channel,
            process: f.process,
            has_pane: f.has_pane,
            is_behind: f.is_behind,
            is_unloaded: f.is_unloaded,
            is_on: f.is_on,
            installed: f.installed,
        })
    }

    struct Facts2 {
        channel: Option<ChannelStatus>,
        process: Option<HostState>,
        has_pane: bool,
        is_behind: bool,
        is_unloaded: bool,
        is_on: bool,
        installed: Installed,
    }

    #[tokio::test]
    async fn a_phone_needs_its_own_right_for_an_open_session() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        paths.ensure_dirs().unwrap();
        let store = crate::store::SqliteStore::open_writer(&paths.db_path()).unwrap();
        let desk = ReplyDesk::new(
            SessionEngine::start(store).unwrap(),
            Default::default(),
            tmp.path().to_path_buf(),
            paths,
        );
        for (event, payload) in [
            ("UserPromptSubmit", serde_json::json!({"session_id": "s", "cwd": "/tmp", "prompt": "x"})),
            ("Stop", serde_json::json!({"session_id": "s", "cwd": "/tmp"})),
        ] {
            let hook: RawHookEnvelope = serde_json::from_value(serde_json::json!({
                "agent": "claude", "event_hint": event, "received_at_ms": 1, "payload": payload
            }))
            .unwrap();
            desk.engine.ingest(hook).await.unwrap();
        }
        let (channel, mut prompts) = desk.replies.open_channel(AgentKind::Claude).unwrap();
        desk.replies.set_channel_session(channel, "claude:s", "s", Some(ChannelStatus::Idle), 1);

        let phone = Caller::Phone("p".into());
        let code = async |caller: &Caller| match desk.reply(caller, "claude:s", "Onaylıyorum").await {
            Ok(done) => done.delivery,
            Err(e) => phone_error::code_of(&e),
        };
        let set = |change: &dyn Fn(&mut HandoffConfig)| change(&mut desk.handoff_cfg.lock().unwrap());
        // An unpaired right does not even tell whether the session exists.
        assert_eq!(code(&phone).await, phone_error::NOT_ALLOWED);
        set(&|c| {
            c.open_reply_enabled = true;
            c.allow_remote_idle_reply = true;
            c.allowed_repo_roots.insert("/tmp".into());
            c.approved_device_ids.insert("p".into());
        });
        // The right to start new runs does not open the door to the open session.
        assert_eq!(code(&phone).await, phone_error::NOT_ALLOWED);
        assert!(prompts.try_recv().is_err());

        set(&|c| c.allow_remote_open_reply = true);
        let replies = desk.replies.clone();
        tokio::spawn(async move {
            let prompt = prompts.recv().await.unwrap();
            replies.settle(channel, &prompt.id, super::super::Taken::Started);
        });
        assert_eq!(code(&phone).await, "open_session");
        // The computer needs no phone right, and the main switch stops everybody.
        set(&|c| c.open_reply_enabled = false);
        assert_eq!(code(&phone).await, phone_error::NOT_LISTENING);
        assert_eq!(code(&Caller::Computer).await, phone_error::NOT_LISTENING);
    }

    #[tokio::test]
    async fn sessions_that_left_the_apps_do_not_come_back_for_their_route() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        paths.ensure_dirs().unwrap();
        let store = crate::store::SqliteStore::open_writer(&paths.db_path()).unwrap();
        let engine = SessionEngine::start(store).unwrap();
        let now = chrono::Utc::now().timestamp_millis();
        for (id, at) in [("old", now - 3 * 86_400_000), ("new", now)] {
            for (event, prompt) in [("BeforeAgent", "x"), ("AfterAgent", "")] {
                let hook: RawHookEnvelope = serde_json::from_value(serde_json::json!({
                    "agent": "gemini", "event_hint": event, "received_at_ms": at,
                    "payload": {"session_id": id, "cwd": "/tmp", "prompt": prompt, "prompt_response": "Done"}
                }))
                .unwrap();
                engine.ingest(hook).await.unwrap();
            }
        }
        let listed = engine.list_reply_hosts(None).await.unwrap();
        let keys: Vec<&str> = listed.iter().map(|(s, _)| s.session_key.as_str()).collect();
        assert_eq!(keys, ["gemini:new"]);
        let mut events = engine.subscribe();
        for key in ["gemini:old", "gemini:new"] {
            engine.set_reply_route(key.into(), Some(TERMINAL.into())).await.unwrap();
        }
        let Ok(StreamEvent::SessionUpdated { session, .. }) = events.recv().await else {
            panic!("no update");
        };
        assert_eq!(session.session_key, "gemini:new");
    }

    /// `window` compares these with the lines Gemini writes for each opening.
    #[tokio::test]
    async fn the_engine_remembers_when_a_gemini_window_opened_a_conversation() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        paths.ensure_dirs().unwrap();
        let store = crate::store::SqliteStore::open_writer(&paths.db_path()).unwrap();
        let engine = SessionEngine::start(store).unwrap();
        let start = chrono::Utc::now().timestamp_millis() - 60_000;
        for (second, pid, id, event, source) in [
            (0, 100, "a", "SessionStart", "startup"),
            (1, 100, "a", "BeforeAgent", ""),
            (2, 100, "a", "AfterAgent", ""),
            (3, 200, "a", "SessionStart", "resume"), // `gemini --resume` in a second window
            (4, 200, "a", "BeforeAgent", ""),
            (5, 200, "a", "AfterAgent", ""),
            (6, 200, "b", "SessionStart", "clear"), // `/new`: a conversation that nobody opened before
            (6, 200, "a", "SessionEnd", ""), // arrives late: the window is in `b` already
            (7, 200, "b", "BeforeAgent", ""),
            (5, 200, "a", "BeforeAgent", ""), // so does this one
            (8, 200, "b", "AfterAgent", ""),
            (8, 200, "a", "AfterAgent", ""),
            (9, 200, "a", "BeforeAgent", ""), // `/resume` tells only with the next prompt
            (10, 200, "a", "AfterAgent", ""),
            (11, 300, "b", "BeforeAgent", ""), // a window Herdall knows nothing about yet
            (12, 300, "b", "AfterAgent", ""),
        ] {
            let mut payload = serde_json::json!({
                "session_id": id, "cwd": "/tmp", "prompt": "x", "prompt_response": "Done",
                "transcript_path": format!("/tmp/chats/session-1-{id}.jsonl"),
            });
            if !source.is_empty() {
                payload["source"] = source.into();
            }
            let hook: RawHookEnvelope = serde_json::from_value(serde_json::json!({
                "agent": "gemini", "event_hint": event, "received_at_ms": start + second * 1000,
                "env_hints": {"agent_proc": {"pid": pid, "start_time_usec": 1_700_000_000_000_000u64}},
                "payload": payload
            }))
            .unwrap();
            engine.ingest(hook).await.unwrap();
        }
        for (key, expected) in [("gemini:a", vec![3, 9]), ("gemini:b", vec![])] {
            let (_, host) = engine.list_reply_hosts(Some(key.into())).await.unwrap().pop().unwrap();
            let seconds: Vec<i64> = host.opened_at_ms.iter().map(|at| (at - start) / 1000).collect();
            assert_eq!(seconds, expected, "{key}");
        }
    }

    /// In a real pane of a private tmux server; skipped without tmux or python3.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_pasted_reply_ends_with_or_without_the_agents_hook() {
        const AGENT: &str = r#"
import os, sys, tty
tty.setraw(0)
os.write(1, "Shall I delete the three old files in docs?\r\n\x1b[?2004h> ".encode())
while True:
    data = os.read(0, 4096).replace(b"\x1b[200~", b"").replace(b"\x1b[201~", b"")
    os.write(1, b"\r\nEntered.\r\n> " if data == b"\r" else data)
"#;
        let tmp = tempfile::Builder::new().prefix("hr").tempdir_in("/tmp").unwrap();
        let socket = tmp.path().join("t").to_string_lossy().into_owned();
        let tmux = |args: &[&str]| {
            std::process::Command::new("tmux").args(["-f", "/dev/null", "-S", &socket]).args(args).output()
        };
        let script = tmp.path().join("agent.py");
        std::fs::write(&script, AGENT).unwrap();
        let run = format!("exec python3 {}", script.display());
        let python = std::process::Command::new("python3").arg("--version").output();
        let has_python = python.is_ok_and(|out| out.status.success());
        let started = tmux(&["new-session", "-d", "-P", "-F", "#{pane_pid} #{pane_id}", "-x", "80", "-y", "20", &run]);
        let Some(started) = started.ok().filter(|out| has_python && out.status.success()) else {
            eprintln!("skipping: tmux or python3 is not installed");
            return;
        };
        let started = String::from_utf8(started.stdout).unwrap();
        let (pid, pane) = started.trim().split_once(' ').unwrap();
        let screen = || String::from_utf8(tmux(&["capture-pane", "-p", "-t", pane]).unwrap().stdout).unwrap();
        for _ in 0..200 {
            if screen().contains("\n>") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(screen().contains("\n>"), "the agent did not start: {}", screen());
        let chat = tmp.path().join("session-1-s.jsonl");
        std::fs::write(&chat, "{}").unwrap();

        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        paths.ensure_dirs().unwrap();
        let store = crate::store::SqliteStore::open_writer(&paths.db_path()).unwrap();
        let desk = ReplyDesk::new(
            SessionEngine::start(store).unwrap(),
            Default::default(),
            tmp.path().to_path_buf(),
            paths,
        );
        desk.handoff_cfg.lock().unwrap().open_reply_enabled = true;
        let pid: u32 = pid.parse().unwrap();
        let start = crate::emit::process_start_time(pid).unwrap();
        let hook = |event: &str, mut payload: serde_json::Value| -> RawHookEnvelope {
            payload["transcript_path"] = chat.to_string_lossy().into();
            serde_json::from_value(serde_json::json!({
                "agent": "gemini", "event_hint": event, "received_at_ms": 1, "payload": payload,
                "env_hints": {"agent_proc": {"pid": pid, "start_time_usec": start}, "tmux_socket": socket, "tmux_pane": pane}
            }))
            .unwrap()
        };
        let question = "Shall I delete the three old files in docs?";
        let begin = |text: &str| hook("BeforeAgent", serde_json::json!({"session_id": "s", "cwd": "/tmp", "prompt": text}));
        desk.engine.ingest(begin("clean up")).await.unwrap();
        let end = hook("AfterAgent", serde_json::json!({"session_id": "s", "cwd": "/tmp", "prompt_response": question}));
        desk.engine.ingest(end).await.unwrap();

        // Entered, but the agent's hook never comes: that ends, and the session is free again.
        let limit = PASTE_CONFIRM_TIMEOUT + Duration::from_secs(10);
        let reply = |text: &'static str| tokio::time::timeout(limit, desk.reply(&Caller::Computer, "gemini:s", text));
        let silent = reply("Yes please").await.expect("does not hang").unwrap_err();
        assert_eq!(phone_error::code_of(&silent), phone_error::REPLY_UNCONFIRMED);
        assert!(screen().contains("> Yes please\nEntered."), "{}", screen());

        let (replies, seen) = (desk.replies.clone(), begin("Yes, all three"));
        let agent = tokio::spawn(async move {
            loop {
                replies.observe_hook(&seen);
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        });
        assert_eq!(reply("Yes, all three").await.unwrap().unwrap().delivery, "open_session");
        agent.abort();
        let _ = tmux(&["kill-server"]);
    }

    #[test]
    fn agents_with_a_plugin_are_open_only_while_it_listens() {
        for agent in [AgentKind::Claude, AgentKind::Opencode, AgentKind::Cline] {
            assert_eq!(route(agent, |_, _| ()), Some(SETUP));
            assert_eq!(route(agent, |_, f| f.channel = Some(ChannelStatus::Idle)), Some(OPEN));
            assert_eq!(route(agent, |_, f| f.channel = Some(ChannelStatus::Stopped)), Some(STOPPED));
            assert_eq!(route(agent, |_, f| f.channel = Some(ChannelStatus::Occupied)), Some(TERMINAL));
            assert_eq!(
                route(agent, |_, f| {
                    f.channel = Some(ChannelStatus::Idle);
                    f.is_on = false;
                }),
                Some(SETUP)
            );
            assert_eq!(route(agent, |_, f| f.process = Some(HostState::Gone)), Some(CLOSED));
        }
        // A separate run ended the session for Herdall, but its window still listens.
        assert_eq!(
            route(AgentKind::Claude, |s, f| {
                s.status = Ended;
                f.channel = Some(ChannelStatus::Idle);
            }),
            Some(OPEN)
        );
        let too_old = |_: &mut SessionSnapshot, f: &mut Facts2| f.installed.claude = Some(ClaudeVersion(2, 1, 300));
        assert_eq!(route(AgentKind::Claude, too_old), Some(TERMINAL));
    }

    #[test]
    fn codex_needs_its_queue_and_is_closed_to_us_after_esc() {
        assert_eq!(route(AgentKind::Codex, |_, _| ()), Some(OPEN));
        assert_eq!(route(AgentKind::Codex, |_, f| f.process = Some(HostState::CodexServer)), Some(OPEN));
        assert_eq!(route(AgentKind::Codex, |_, f| f.is_on = false), Some(SETUP));
        assert_eq!(route(AgentKind::Codex, |_, f| f.is_unloaded = true), Some(CLOSED));
        assert_eq!(route(AgentKind::Codex, |_, f| f.installed.codex = None), Some(TERMINAL));
        let stopped = |s: &mut SessionSnapshot, _: &mut Facts2| {
            s.last_termination_reason = Some("user_canceled".into());
        };
        assert_eq!(route(AgentKind::Codex, stopped), Some(STOPPED));
    }

    #[test]
    fn a_text_that_would_run_as_a_command_is_told_apart() {
        let own = Some(HostState::Own);
        assert!(would_run_as_command(AgentKind::Claude, own, "/compact"));
        assert!(!would_run_as_command(AgentKind::Claude, own, "@a.rs fix"));
        assert!(would_run_as_command(AgentKind::Gemini, own, "!ls"));
        assert!(would_run_as_command(AgentKind::Grok, own, "/new"));
        assert!(!would_run_as_command(AgentKind::Grok, Some(HostState::GrokLeader), "/new"));
        assert!(!would_run_as_command(AgentKind::Codex, own, "/new"));
        assert!(!would_run_as_command(AgentKind::Antigravity, own, "Onaylıyorum"));
    }

    #[test]
    fn a_paste_needs_the_agents_own_pane() {
        for agent in [AgentKind::Gemini, AgentKind::Antigravity, AgentKind::Grok] {
            assert_eq!(route(agent, |_, _| ()), Some(TERMINAL));
            assert_eq!(route(agent, |_, f| f.has_pane = true), Some(OPEN));
            // The window moved on to another conversation.
            let behind = |_: &mut SessionSnapshot, f: &mut Facts2| (f.has_pane, f.is_behind) = (true, true);
            assert_eq!(route(agent, behind), Some(TERMINAL));
        }
        assert_eq!(route(AgentKind::Grok, |_, f| f.process = Some(HostState::GrokLeader)), Some(OPEN));
        assert_eq!(
            route(AgentKind::Grok, |_, f| {
                f.process = Some(HostState::Cursor);
                f.has_pane = true;
            }),
            Some(TERMINAL)
        );
        // An app that was started from a terminal carries that terminal's pane.
        assert_eq!(
            route(AgentKind::Antigravity, |s, f| {
                s.surface = AgentSurface::Desktop;
                f.has_pane = true;
            }),
            Some(TERMINAL)
        );
    }

    #[test]
    fn an_unknown_process_is_not_called_open_or_closed() {
        let unknown = |_: &mut SessionSnapshot, f: &mut Facts2| f.process = None;
        assert_eq!(route(AgentKind::Claude, unknown), None);
        assert_eq!(route(AgentKind::Custom, unknown), None);
        assert_eq!(route(AgentKind::Windsurf, unknown), Some(TERMINAL));
        let stale = |s: &mut SessionSnapshot, f: &mut Facts2| {
            f.process = None;
            s.status = Stale;
        };
        assert_eq!(route(AgentKind::Windsurf, stale), Some(CLOSED));
        assert_eq!(route(AgentKind::Claude, |s, _| s.status = Ended), Some(CLOSED));
        assert_eq!(route(AgentKind::Gemini, |s, _| s.status = Idle), Some(TERMINAL));
    }
}
