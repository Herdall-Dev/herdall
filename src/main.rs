use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use herdall::apns::{
    load_apns_config, save_apns_config, validate_non_empty_id, validate_p8_key_file, ApnsConfig,
    ApnsStatusSnapshot, ApnsTestResponse, DEFAULT_IOS_BUNDLE_ID, DEFAULT_LONG_TURN_NOTIFY_SECS,
};
use herdall::bridge::pairing::{render_qr_terminal, terminal_columns};
use herdall::bridge::tls::load_or_create_tls_identity;
use herdall::bridge::{
    detect_host_endpoints, has_public_ipv4, load_bridge_config, save_bridge_config, BridgeConfig,
    DEFAULT_BRIDGE_BIND, DEFAULT_BRIDGE_PORT,
};
use herdall::cli::cloud::{self as cloud_cli, CloudAction};
use herdall::cli::replies::{self, RepliesAction};
use herdall::cli::{self, api_base, local_http_client, resolve_port, DEFAULT_PORT};
use herdall::cloud::MachineLink;
use herdall::emit::{run_emit, run_statusline};
use herdall::gate::{load_gate_config, run_gate, save_gate_config, GateConfig, GateConfigPatch};
use herdall::handoff::HandoffResponse;
use herdall::hooks::{
    detect_agent_statuses, install_hooks, resolve_binary_path, uninstall_hooks, HookActionOptions,
    ALL_HOOK_AGENTS,
};
use herdall::paths::HerdallPaths;
use herdall::protocol::{AgentKind, PulseOutcome, RunEventRequest, RunKind};
use herdall::relay::{
    load_or_init_relay_config, rotate_host_secret, save_relay_config, validate_relay_url,
    RelayStatusResponse,
};
use herdall::server::{
    start_daemon_server, DevicesListResponse, PairStartResponse, RevokeDeviceResponse,
    RunEventResponse,
};
use std::collections::BTreeMap;
use herdall::service::{
    install_service, restart_service, service_status, uninstall_service, ServiceInstallOptions,
};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(name = "herdall", version, about = "Passive local collector for coding agents")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// One-command guided setup: install binary, detect & wire hooks, enable TLS bridge, start LaunchAgent, and verify
    Setup {
        #[arg(long, value_delimiter = ',')]
        agents: Option<Vec<AgentKind>>,
        #[arg(long, default_value_t = DEFAULT_PORT)]
        port: u16,
        #[arg(long, default_value_t = DEFAULT_BRIDGE_PORT)]
        bridge_port: u16,
        #[arg(long)]
        bridge_bind: Option<String>,
        /// Setup profile: `local` (LAN TLS + Relay) or `vps` (Relay-only, no public port 7338)
        #[arg(long)]
        profile: Option<String>,
        #[arg(long)]
        no_bridge: bool,
        #[arg(long)]
        no_service: bool,
        #[arg(long)]
        pair: bool,
        #[arg(long)]
        show_uri: bool,
        #[arg(long)]
        allow_debug: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Emit a raw hook event to the running local daemon (pure-std synchronous hot-path)
    Emit {
        #[arg(long)]
        agent: AgentKind,
        #[arg(long, default_value = "")]
        event: String,
    },
    /// Passive synchronous wrapper for agent statusLine telemetry (e.g. Claude Code)
    Statusline {
        #[arg(long)]
        agent: AgentKind,
    },
    /// Line channel between an agent's Herdall plugin and the daemon (started by the plugin)
    #[command(hide = true)]
    ReplyChannel {
        #[arg(long)]
        agent: AgentKind,
    },
    /// Run the local collector daemon (UDS + loopback HTTP/SSE + SQLite WAL)
    Daemon {
        #[arg(long, default_value_t = DEFAULT_PORT)]
        port: u16,
        /// Explicit foreground flag for container/systemd supervisors (daemon always runs in foreground)
        #[arg(long)]
        foreground: bool,
        /// Run on a cloud machine: write the sessions to the board in HERDALL_CLOUD_LINK
        #[arg(long, hide = true)]
        cloud: bool,
    },
    /// Install global passive hooks (defaults to all detected installed agents; or pass --agents)
    InstallHooks {
        #[arg(long, value_delimiter = ',')]
        agents: Option<Vec<AgentKind>>,
        #[arg(long)]
        binary_path: Option<PathBuf>,
        #[arg(long)]
        install_bin: bool,
        #[arg(long)]
        allow_debug: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Remove herdall entries from agent hook configs
    UninstallHooks {
        #[arg(long, value_delimiter = ',')]
        agents: Option<Vec<AgentKind>>,
        #[arg(long)]
        dry_run: bool,
    },
    /// Print current snapshot of active agent sessions
    Status {
        #[arg(long)]
        port: Option<u16>,
        #[arg(long)]
        all: bool,
        #[arg(long)]
        json: bool,
    },
    /// Live-updating terminal dashboard over HTTP SSE
    Watch {
        #[arg(long)]
        port: Option<u16>,
        #[arg(long)]
        all: bool,
    },
    /// Verify binary, daemon, UDS ping, HTTP health, ingest diagnostics, and installed hooks
    Doctor {
        #[arg(long)]
        port: Option<u16>,
    },
    /// Manage the persistent macOS LaunchAgent service (launchctl bootstrap/bootout)
    Service {
        #[command(subcommand)]
        action: ServiceAction,
    },
    /// Manage the LAN/Tailscale TLS remote bridge for mobile clients
    Bridge {
        #[command(subcommand)]
        action: BridgeAction,
    },
    /// Generate a 5-minute single-use QR pairing code for a mobile device
    Pair {
        #[arg(long)]
        port: Option<u16>,
        #[arg(long)]
        no_qr: bool,
        /// Print raw single-use pairing URI & code to stdout (omitted by default to avoid scrollback leakage)
        #[arg(long)]
        show_uri: bool,
        /// Disable ANSI black-on-white framing around the terminal QR code
        #[arg(long)]
        no_ansi: bool,
    },
    /// Manage paired mobile devices
    Devices {
        #[command(subcommand)]
        action: DevicesAction,
    },
    /// Report progress for custom long-running loops, graphs, harnesses, or webhooks
    Run {
        #[command(subcommand)]
        action: RunAction,
    },
    /// Configure direct Mac-to-APNs push notifications for iOS Live Activities & background alerts
    Apns {
        #[command(subcommand)]
        action: ApnsAction,
    },
    /// Manage the E2EE remote relay (`relay.herdall.dev`)
    Relay {
        #[command(subcommand)]
        action: RelayAction,
    },
    /// Generate a secret-redacted Baton Pass handoff brief for another installed coding agent
    Handoff {
        /// Optional session key (defaults to the most urgent low-quota or active session)
        session_key: Option<String>,
        /// Target coding agent to hand off to (e.g. codex, antigravity, gemini, claude)
        #[arg(long)]
        to: Option<AgentKind>,
        /// Copy the handoff brief straight to the macOS clipboard (/usr/bin/pbcopy)
        #[arg(long)]
        copy: bool,
        #[arg(long)]
        port: Option<u16>,
    },
    /// Opt-in permission approval gate (hook runner when --agent is given, or config subcommands)
    Gate {
        /// Agent hook runner mode (invoked by Claude Code PermissionRequest hook)
        #[arg(long)]
        agent: Option<AgentKind>,
        #[arg(long, default_value = "")]
        event: String,
        #[command(subcommand)]
        action: Option<GateAction>,
    },
    /// Replies from Herdall into agent sessions that are open and waiting (off by default)
    Replies {
        /// Without one, `status`
        #[command(subcommand)]
        action: Option<RepliesAction>,
    },
    /// Sessions on cloud machines: Claude Code on the web, Cursor, Devin, your own servers (off by default)
    Cloud {
        /// Without one, `status`
        #[command(subcommand)]
        action: Option<CloudAction>,
    },
    /// Opt-in stdio MCP server exposing local Herdall tools (herdall_check_notes, herdall_fleet_status, herdall_request_review)
    Mcp {
        #[arg(long)]
        session_key: Option<String>,
        #[arg(long)]
        port: Option<u16>,
    },
    /// Opt-in Claude Code Channels stdio bridge pushing queued mobile/Mac notes into idle Claude sessions
    Channel {
        #[arg(long)]
        session_key: Option<String>,
        #[arg(long)]
        port: Option<u16>,
    },
    /// Opt-in Agent Client Protocol (ACP) JSON-RPC 2.0 stdio observer & permission gate bridge
    Acp,
}

#[derive(Subcommand)]
enum GateAction {
    /// Show current opt-in permission gate configuration
    Status {
        #[arg(long)]
        port: Option<u16>,
    },
    /// Enable opt-in Claude Code permission approvals (local Mac by default)
    Enable {
        #[arg(long)]
        lan: bool,
        #[arg(long)]
        relay: bool,
        #[arg(long)]
        timeout: Option<u64>,
        #[arg(long)]
        port: Option<u16>,
    },
    /// Disable permission approvals and restore passive PermissionRequest hook
    Disable {
        #[arg(long)]
        port: Option<u16>,
    },
    /// Grant remote approval permission to a paired device ID
    AllowDevice {
        device_id: String,
        #[arg(long)]
        port: Option<u16>,
    },
    /// Revoke remote approval permission from a paired device ID
    RevokeDevice {
        device_id: String,
        #[arg(long)]
        port: Option<u16>,
    },
}

#[derive(Subcommand)]
enum RelayAction {
    /// Show E2EE remote relay status, connection state, and room ID
    Status {
        #[arg(long)]
        port: Option<u16>,
    },
    /// Enable the remote E2EE relay (hot-reloads running daemon)
    Enable {
        #[arg(long)]
        port: Option<u16>,
    },
    /// Disable the remote E2EE relay (LAN / Tailscale only)
    Disable {
        #[arg(long)]
        port: Option<u16>,
    },
    /// Set a custom self-hosted relay URL (must start with https://)
    Url {
        url: String,
        #[arg(long)]
        port: Option<u16>,
    },
    /// Toggle Lock-Screen Privacy Mode (hides project/prompt details on iOS lock screen & disables Live Activity over relay)
    Privacy {
        /// `on` or `off`
        mode: String,
        #[arg(long)]
        port: Option<u16>,
    },
    /// Rotate the room identity (`host_secret`); requires re-pairing remote mobile devices
    Rotate {
        #[arg(long)]
        port: Option<u16>,
    },
}

#[derive(Subcommand)]
enum ApnsAction {
    /// Validate and configure an Apple APNs .p8 Auth Key for direct zero-cloud iOS pushes
    Configure {
        #[arg(long)]
        team_id: String,
        #[arg(long)]
        key_id: String,
        #[arg(long)]
        key_path: PathBuf,
        #[arg(long, default_value = DEFAULT_IOS_BUNDLE_ID)]
        bundle_id: String,
        /// Reference --key-path in place instead of copying to ~/.herdall/apns/
        #[arg(long)]
        no_copy: bool,
        /// Notify when an unattended turn finishes after at least this many seconds (0 disables)
        #[arg(long)]
        long_turn_secs: Option<u64>,
    },
    /// Show APNs configuration, registered iOS device token counts, and delivery status
    Status {
        #[arg(long)]
        port: Option<u16>,
    },
    /// Send a test APNs push notification directly to all paired iOS devices
    Test {
        #[arg(long)]
        port: Option<u16>,
    },
    /// Disable APNs pushes without deleting the stored .p8 key
    Disable,
}

#[derive(Subcommand)]
enum RunAction {
    /// Start or initialize a custom long-running mission/loop/graph
    Start {
        id: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        harness: Option<String>,
        #[arg(long)]
        badge: Option<String>,
        #[arg(long)]
        accent: Option<String>,
        #[arg(long)]
        kind: Option<RunKind>,
        #[arg(long)]
        total: Option<u32>,
        #[arg(long, value_delimiter = ',')]
        stages: Option<Vec<String>>,
        #[arg(long)]
        node: Option<String>,
        #[arg(long)]
        pulse: Option<String>,
        #[arg(long)]
        goal: Option<String>,
        #[arg(long)]
        heartbeat_ttl: Option<u64>,
        #[arg(long = "metric")]
        metrics: Vec<String>,
        #[arg(long)]
        port: Option<u16>,
    },
    /// Update progress, current node, iteration, metrics, or pulse on a running mission
    Update {
        id: String,
        #[arg(long)]
        iter: Option<u32>,
        #[arg(long)]
        total: Option<u32>,
        #[arg(long)]
        progress: Option<f32>,
        #[arg(long)]
        node: Option<String>,
        #[arg(long, value_delimiter = ',')]
        stages: Option<Vec<String>>,
        #[arg(long)]
        pulse: Option<String>,
        #[arg(long)]
        outcome: Option<PulseOutcome>,
        #[arg(long)]
        status: Option<String>,
        #[arg(long)]
        heartbeat_ttl: Option<u64>,
        #[arg(long = "metric")]
        metrics: Vec<String>,
        #[arg(long)]
        port: Option<u16>,
    },
    /// Send a lightweight heartbeat pulse for a long-running job
    Beat {
        id: String,
        #[arg(long)]
        pulse: Option<String>,
        #[arg(long)]
        outcome: Option<PulseOutcome>,
        #[arg(long)]
        port: Option<u16>,
    },
    /// Mark a run as waiting for human approval or input
    Wait {
        id: String,
        #[arg(long)]
        message: String,
        #[arg(long)]
        node: Option<String>,
        #[arg(long)]
        port: Option<u16>,
    },
    /// Mark a run as completed (100%, stays visible for 24h until cleared)
    Done {
        id: String,
        #[arg(long)]
        pulse: Option<String>,
        #[arg(long = "metric")]
        metrics: Vec<String>,
        #[arg(long)]
        port: Option<u16>,
    },
    /// Mark a run as failed with an error headline
    Fail {
        id: String,
        #[arg(long)]
        error: String,
        #[arg(long)]
        port: Option<u16>,
    },
}

#[derive(Subcommand)]
enum BridgeAction {
    /// Enable the remote TLS 1.3 bridge (generates local ECDSA P-256 cert if missing)
    Enable {
        #[arg(long, default_value_t = DEFAULT_BRIDGE_PORT)]
        port: u16,
        #[arg(long, default_value = DEFAULT_BRIDGE_BIND)]
        bind: String,
        #[arg(long)]
        no_mdns: bool,
    },
    /// Disable the remote TLS bridge (loopback-only)
    Disable,
    /// Show remote bridge configuration, TLS fingerprint, and detected LAN/Tailscale endpoints
    Status,
}

#[derive(Subcommand)]
enum DevicesAction {
    /// List paired mobile devices
    List {
        #[arg(long)]
        port: Option<u16>,
    },
    /// Revoke a paired mobile device immediately
    Revoke {
        device_id: String,
        #[arg(long)]
        port: Option<u16>,
    },
}

#[derive(Subcommand)]
enum ServiceAction {
    /// Install and start the macOS LaunchAgent (dev.herdall.daemon)
    Install {
        #[arg(long, default_value_t = DEFAULT_PORT)]
        port: u16,
        #[arg(long)]
        binary_path: Option<PathBuf>,
        #[arg(long)]
        install_bin: bool,
        #[arg(long)]
        allow_debug: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Stop and remove the macOS LaunchAgent
    Uninstall {
        #[arg(long)]
        dry_run: bool,
    },
    /// Restart the installed macOS LaunchAgent
    Restart,
    /// Show macOS LaunchAgent status and daemon reachability
    Status,
}

fn home_dir() -> Result<PathBuf> {
    let raw = std::env::var("HOME").context("HOME environment variable is not set")?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        anyhow::bail!("HOME environment variable is empty");
    }
    Ok(PathBuf::from(trimmed))
}

fn default_install_agents(home: &Path, override_agents: Option<Vec<AgentKind>>) -> Vec<AgentKind> {
    if let Some(explicit) = override_agents {
        return explicit;
    }
    let found: Vec<AgentKind> = detect_agent_statuses(home)
        .into_iter()
        .filter(|a| a.detected)
        .map(|a| a.agent)
        .collect();
    if found.is_empty() {
        vec![AgentKind::Antigravity, AgentKind::Claude, AgentKind::Grok]
    } else {
        found
    }
}

fn default_uninstall_agents(override_agents: Option<Vec<AgentKind>>) -> Vec<AgentKind> {
    override_agents.unwrap_or_else(|| ALL_HOOK_AGENTS.to_vec())
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    // Hot-path: NEVER construct a tokio runtime for synchronous hook/statusline emissions.
    if let Commands::Emit { agent, event } = cli.command {
        return run_emit(agent, event);
    }
    if let Commands::Statusline { agent } = cli.command {
        return run_statusline(agent);
    }

    match run_non_emit(cli.command) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(code) => ExitCode::from(code.clamp(1, 255) as u8),
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run_non_emit(command: Commands) -> Result<i32> {
    let paths = HerdallPaths::resolve()?;

    match command {
        Commands::Emit { .. } | Commands::Statusline { .. } => unreachable!(),
        Commands::Setup {
            agents,
            port,
            bridge_port,
            bridge_bind,
            profile,
            no_bridge,
            no_service,
            pair,
            show_uri,
            allow_debug,
            dry_run,
        } => {
            let home = home_dir()?;
            let prefix = if dry_run { "[DRY] " } else { "[OK]  " };

            // 1. Install stable binary (~/.herdall/bin/herdall)
            let bin = resolve_binary_path(&paths, None, true, allow_debug, dry_run)?;
            println!("{prefix} binary      : {}", bin.display());

            // 2. Auto-detect installed agents and wire passive hooks (Claude Code version first, so
            //    versioned hook events are only written for a Claude Code that accepts them).
            if !dry_run {
                herdall::hooks::claude_version::detect_and_store(&home, &paths);
            }
            let detected = detect_agent_statuses(&home);
            let target_agents = agents.unwrap_or_else(|| {
                let found: Vec<AgentKind> = detected
                    .iter()
                    .filter(|a| a.detected)
                    .map(|a| a.agent)
                    .collect();
                if found.is_empty() {
                    vec![AgentKind::Antigravity, AgentKind::Claude, AgentKind::Grok]
                } else {
                    found
                }
            });
            let hook_reports = install_hooks(&HookActionOptions {
                home_dir: home.clone(),
                herdall_paths: paths.clone(),
                binary_path: bin.clone(),
                agents: target_agents,
                dry_run,
                may_write_documents: true,
            })?;
            for r in hook_reports {
                println!(
                    "{} hook ({:<11}): {} ({})",
                    if dry_run {
                        "[DRY] "
                    } else if r.changed {
                        "[OK]  "
                    } else {
                        "[SKIP]"
                    },
                    r.agent.as_str(),
                    r.config_path.display(),
                    r.note
                );
            }

            // 3. Configure TLS bridge vs Relay-only VPS profile
            let endpoints = detect_host_endpoints();
            let is_vps_profile = match profile.as_deref().map(str::trim) {
                Some("vps") => true,
                Some("local") => false,
                Some(other) => {
                    anyhow::bail!("invalid --profile '{other}' (expected 'local' or 'vps')")
                }
                None => cfg!(target_os = "linux") && has_public_ipv4() && bridge_bind.is_none(),
            };
            let enable_bridge = !no_bridge && (!is_vps_profile || bridge_bind.is_some());
            if enable_bridge {
                let bind = bridge_bind
                    .clone()
                    .unwrap_or_else(|| DEFAULT_BRIDGE_BIND.to_string());
                let cfg = BridgeConfig {
                    enabled: true,
                    bind_addr: bind,
                    tls_port: bridge_port,
                    advertise_mdns: !is_vps_profile,
                };
                if dry_run {
                    println!(
                        "[DRY]  bridge (TLS): would enable {}:{} (mdns={}, hosts={})",
                        cfg.bind_addr,
                        cfg.tls_port,
                        cfg.advertise_mdns,
                        endpoints.ordered_pair_hosts().join(", ")
                    );
                } else {
                    let identity = load_or_create_tls_identity(&paths, &endpoints)?;
                    save_bridge_config(&paths, &cfg)?;
                    println!(
                        "[OK]   bridge (TLS): {}:{} fp={}… (mdns={})",
                        cfg.bind_addr,
                        cfg.tls_port,
                        &identity.fingerprint_sha256_b64url[..12],
                        cfg.advertise_mdns
                    );
                }
            } else {
                if !dry_run {
                    let mut rcfg = load_or_init_relay_config(&paths)?;
                    rcfg.enabled = true;
                    save_relay_config(&paths, &rcfg)?;
                    let _ = load_or_create_tls_identity(&paths, &endpoints)?;
                    let bcfg = BridgeConfig {
                        enabled: false,
                        bind_addr: DEFAULT_BRIDGE_BIND.to_string(),
                        tls_port: bridge_port,
                        advertise_mdns: false,
                    };
                    save_bridge_config(&paths, &bcfg)?;
                }
                println!(
                    "[OK]   bridge (TLS): disabled (Relay-only VPS profile — zero public ports exposed)"
                );
            }

            // 4. Install & start persistent service (macOS LaunchAgent / Linux systemd --user)
            if !no_service {
                #[cfg(any(target_os = "macos", target_os = "linux"))]
                {
                    let rep = install_service(&ServiceInstallOptions {
                        home_dir: home.clone(),
                        herdall_paths: paths.clone(),
                        binary_path: bin,
                        port,
                        dry_run,
                    })?;
                    if dry_run {
                        println!(
                            "[DRY]  service     : would install {} (port={})",
                            rep.plist_path.display(),
                            rep.port
                        );
                    } else {
                        println!(
                            "[OK]   service     : running (pid={}, port={})",
                            rep.pid
                                .map(|p| p.to_string())
                                .unwrap_or_else(|| "unknown".into()),
                            rep.port
                        );
                    }
                }
                #[cfg(not(any(target_os = "macos", target_os = "linux")))]
                {
                    println!("[INFO] service     : background service skipped on this OS; run `herdall daemon`");
                }
            } else {
                println!("[SKIP] service     : skipped (--no-service)");
            }

            // 5. Network readiness summary + doctor check + optional QR pairing
            if !enable_bridge {
                println!("[OK]   network     : Remote E2EE Relay ready (5G/VPS mode)");
            } else if endpoints.tailscale_ips.is_empty() {
                println!(
                    "[INFO] network     : LAN Wi-Fi ready ({}) — install Tailscale or enable Relay for away-from-home access",
                    endpoints.ordered_pair_hosts().join(", ")
                );
            } else {
                println!(
                    "[OK]   network     : LAN + Tailscale ready ({})",
                    endpoints.ordered_pair_hosts().join(", ")
                );
            }

            if dry_run {
                return Ok(0);
            }

            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            let doctor_rc = rt.block_on(cli::doctor::run_doctor(&home, &paths, port))?;

            if pair && doctor_rc == 0 {
                let token = paths.read_token()?;
                let base = api_base(port);
                rt.block_on(async move {
                    let client = local_http_client()?;
                    let resp = client
                        .post(format!("{base}/v1/admin/pair/start"))
                        .bearer_auth(&token)
                        .send()
                        .await
                        .context("failed to start pairing against local daemon")?;
                    if !resp.status().is_success() {
                        anyhow::bail!("pair start failed ({})", resp.status());
                    }
                    let data: PairStartResponse = resp.json().await?;
                    match render_qr_terminal(&data.pairing_uri, true, terminal_columns()) {
                        Ok(qr) => println!("\n{qr}"),
                        Err(e) => eprintln!("[WARN] {e}"),
                    }
                    println!("Scan with Herdall Mobile (expires in 5 minutes, single-use):\n");
                    if show_uri {
                        println!("  URI: {}", data.pairing_uri);
                    } else {
                        println!("  (Pairing URI hidden from scrollback; pass `--show-uri` to print it.)");
                    }
                    Ok::<(), anyhow::Error>(())
                })?;
            } else {
                println!("\nNext: run `herdall pair` to scan the QR code from your phone.");
            }
            Ok(doctor_rc)
        }
        Commands::InstallHooks {
            agents,
            binary_path,
            install_bin,
            allow_debug,
            dry_run,
        } => {
            let bin = resolve_binary_path(
                &paths,
                binary_path.as_deref(),
                install_bin,
                allow_debug,
                dry_run,
            )?;
            let home = home_dir()?;
            if !dry_run {
                herdall::hooks::claude_version::detect_and_store(&home, &paths);
            }
            let opts = HookActionOptions {
                home_dir: home.clone(),
                herdall_paths: paths,
                binary_path: bin,
                agents: default_install_agents(&home, agents),
                dry_run,
                may_write_documents: true,
            };
            let reports = install_hooks(&opts)?;
            for r in reports {
                println!(
                    "{} {:<11} {} ({})",
                    if dry_run {
                        "[DRY] "
                    } else if r.changed {
                        "[OK]  "
                    } else {
                        "[SKIP]"
                    },
                    r.agent.as_str(),
                    r.config_path.display(),
                    r.note
                );
            }
            Ok(0)
        }
        Commands::UninstallHooks { agents, dry_run } => {
            let opts = HookActionOptions {
                home_dir: home_dir()?,
                herdall_paths: paths.clone(),
                binary_path: paths.installed_binary_path(),
                agents: default_uninstall_agents(agents),
                dry_run,
                may_write_documents: true,
            };
            let reports = uninstall_hooks(&opts)?;
            for r in reports {
                println!(
                    "{} {:<11} {} ({})",
                    if dry_run { "[DRY] " } else { "[OK]  " },
                    r.agent.as_str(),
                    r.config_path.display(),
                    r.note
                );
            }
            let mut code = 0;
            for &agent in opts.agents.iter().filter(|_| !dry_run) {
                if herdall::hooks::reply_plugins::is_left(&opts.home_dir, &opts.herdall_paths, agent) {
                    code = 1;
                    eprintln!("[WARN] the Herdall reply plugin of {} could not be removed completely", agent.as_str());
                    if agent == AgentKind::Claude {
                        eprintln!(
                            "       Before you delete ~/.herdall, run: claude plugin uninstall herdall-reply@herdall-local; claude plugin marketplace remove herdall-local"
                        );
                    }
                }
            }
            Ok(code)
        }
        Commands::ReplyChannel { agent } => {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
            let socket = paths.socket_path();
            let done = rt.block_on(herdall::open_reply::channel::run_client(
                &socket,
                agent,
                tokio::io::stdin(),
                tokio::io::stdout(),
            ));
            // Not a normal return: the runtime would wait for the read of stdin to end.
            std::process::exit(i32::from(done.is_err()))
        }
        Commands::Daemon {
            port,
            foreground: _,
            cloud,
        } => {
            let machine = cloud.then(MachineLink::from_env).transpose()?;
            paths.ensure_dirs()?;
            let file_appender = RollingFileAppender::builder()
                .rotation(Rotation::DAILY)
                .filename_prefix("herdall.log")
                .max_log_files(7)
                .build(paths.logs_dir())
                .context("failed to initialize daily rotating daemon log")?;
            let (non_blocking, _log_guard) = tracing_appender::non_blocking(file_appender);
            let _ = tracing_subscriber::fmt()
                .with_env_filter(
                    EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
                )
                .with_writer(non_blocking)
                .with_ansi(false)
                .try_init();

            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()?;
            rt.block_on(async move {
                let running = start_daemon_server(paths, port, machine).await?;
                println!(
                    "herdall daemon listening on http://{} (epoch={})",
                    running.http_addr, running.daemon_epoch
                );
                if let (Some(tls_addr), Some(fp)) = (&running.tls_addr, &running.tls_fingerprint) {
                    println!(
                        "herdall TLS bridge listening on https://{tls_addr} (fp={fp})"
                    );
                }
                let mut sigterm =
                    tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
                let mut join_handle = running.join_handle;
                tokio::select! {
                    res = &mut join_handle => {
                        res??;
                        return Ok(());
                    }
                    _ = tokio::signal::ctrl_c() => {}
                    _ = sigterm.recv() => {}
                }
                let _ = running.shutdown_tx.send(());
                join_handle.await??;
                Ok::<(), anyhow::Error>(())
            })?;
            Ok(0)
        }
        Commands::Status { port, all, json } => {
            let port = resolve_port(&paths, port);
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            rt.block_on(cli::status::run_status(&paths, port, all, json))?;
            Ok(0)
        }
        Commands::Watch { port, all } => {
            let port = resolve_port(&paths, port);
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            rt.block_on(cli::watch::run_watch(&paths, port, all))?;
            Ok(0)
        }
        Commands::Doctor { port } => {
            let port = resolve_port(&paths, port);
            let home = home_dir()?;
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            rt.block_on(cli::doctor::run_doctor(&home, &paths, port))
        }
        Commands::Service { action } => match action {
            ServiceAction::Install {
                port,
                binary_path,
                install_bin,
                allow_debug,
                dry_run,
            } => {
                let bin = resolve_binary_path(
                    &paths,
                    binary_path.as_deref(),
                    install_bin,
                    allow_debug,
                    dry_run,
                )?;
                let opts = ServiceInstallOptions {
                    home_dir: home_dir()?,
                    herdall_paths: paths,
                    binary_path: bin,
                    port,
                    dry_run,
                };
                let rep = install_service(&opts)?;
                if dry_run {
                    println!(
                        "[DRY]  service (launchd): would write {} (binary={}, port={})",
                        rep.plist_path.display(),
                        rep.binary_path.display(),
                        rep.port
                    );
                } else {
                    let pid_str = rep
                        .pid
                        .map(|p| format!("pid={p}"))
                        .unwrap_or_else(|| "pid=unknown".into());
                    println!(
                        "[OK]   service (launchd): installed & running ({pid_str}, port={}, plist={})",
                        rep.port,
                        rep.plist_path.display()
                    );
                }
                Ok(0)
            }
            ServiceAction::Uninstall { dry_run } => {
                let rep = uninstall_service(&home_dir()?, dry_run)?;
                if dry_run {
                    println!(
                        "[DRY]  service (launchd): would bootout and remove {}",
                        rep.plist_path.display()
                    );
                } else if rep.unloaded || rep.removed_plist {
                    println!(
                        "[OK]   service (launchd): unloaded={} removed_plist={} ({})",
                        rep.unloaded,
                        rep.removed_plist,
                        rep.plist_path.display()
                    );
                } else {
                    println!(
                        "[SKIP] service (launchd): not installed ({})",
                        rep.plist_path.display()
                    );
                }
                Ok(0)
            }
            ServiceAction::Restart => {
                let rep = restart_service(&home_dir()?, &paths)?;
                let pid_str = rep
                    .pid
                    .map(|p| format!("pid={p}"))
                    .unwrap_or_else(|| "pid=unknown".into());
                println!(
                    "[OK]   service (launchd): restarted ({pid_str}, plist={})",
                    rep.plist_path.display()
                );
                Ok(0)
            }
            ServiceAction::Status => {
                let st = service_status(&home_dir()?, &paths);
                if !st.plist_installed {
                    println!(
                        "[INFO] service (launchd): not installed ({})",
                        st.plist_path.display()
                    );
                    return Ok(1);
                }
                let state = st.state.as_deref().unwrap_or("unknown");
                let pid_str = st
                    .pid
                    .map(|p| format!(" pid={p}"))
                    .unwrap_or_default();
                let exit_str = st
                    .last_exit_code
                    .as_deref()
                    .map(|c| format!(" last_exit={c}"))
                    .unwrap_or_default();
                let err_str = st
                    .launchd_error
                    .as_deref()
                    .map(|e| format!(" error=\"{e}\""))
                    .unwrap_or_default();
                let tag = if st.running && st.uds_reachable {
                    "[OK]  "
                } else {
                    "[WARN]"
                };
                println!(
                    "{tag} service (launchd): state={state}{pid_str}{exit_str} uds_ok={}{err_str} ({})",
                    st.uds_reachable,
                    st.plist_path.display()
                );
                Ok(if st.running && st.uds_reachable { 0 } else { 1 })
            }
        },
        Commands::Bridge { action } => match action {
            BridgeAction::Enable {
                port,
                bind,
                no_mdns,
            } => {
                let endpoints = detect_host_endpoints();
                let identity = load_or_create_tls_identity(&paths, &endpoints)?;
                let cfg = BridgeConfig {
                    enabled: true,
                    bind_addr: bind,
                    tls_port: port,
                    advertise_mdns: !no_mdns,
                };
                save_bridge_config(&paths, &cfg)?;
                println!(
                    "[OK]   bridge enabled: {}:{} (mdns={})",
                    cfg.bind_addr, cfg.tls_port, cfg.advertise_mdns
                );
                println!("       TLS SHA-256 (b64url): {}", identity.fingerprint_sha256_b64url);
                println!("       TLS SHA-256 (hex)   : {}", identity.fingerprint_sha256_hex);
                println!(
                    "       host candidates     : {}",
                    endpoints.ordered_pair_hosts().join(", ")
                );
                println!(
                    "       next step           : restart daemon (`herdall service restart` or `herdall daemon`) then run `herdall pair`"
                );
                Ok(0)
            }
            BridgeAction::Disable => {
                let mut cfg = load_bridge_config(&paths)?;
                cfg.enabled = false;
                save_bridge_config(&paths, &cfg)?;
                println!("[OK]   bridge disabled (loopback-only); restart daemon to apply");
                Ok(0)
            }
            BridgeAction::Status => {
                let cfg = load_bridge_config(&paths)?;
                let endpoints = detect_host_endpoints();
                let meta = paths.read_runtime_meta().ok();
                println!("enabled       : {}", cfg.enabled);
                println!("bind          : {}:{}", cfg.bind_addr, cfg.tls_port);
                println!("advertise_mdns: {}", cfg.advertise_mdns);
                println!("hostname      : {}", endpoints.hostname);
                println!(
                    "lan_ips       : {}",
                    if endpoints.lan_ips.is_empty() {
                        "(none)".into()
                    } else {
                        endpoints.lan_ips.join(", ")
                    }
                );
                println!(
                    "tailscale_ips : {}",
                    if endpoints.tailscale_ips.is_empty() {
                        "(none)".into()
                    } else {
                        endpoints.tailscale_ips.join(", ")
                    }
                );
                if let Some(m) = meta {
                    println!(
                        "live_tls      : {}",
                        m.tls_port
                            .map(|p| format!("listening on :{p} fp={}", m.tls_fingerprint.as_deref().unwrap_or("?")))
                            .unwrap_or_else(|| "not listening (restart daemon if just enabled)".into())
                    );
                } else {
                    println!("live_tls      : daemon not running");
                }
                Ok(0)
            }
        },
        Commands::Pair {
            port,
            no_qr,
            show_uri,
            no_ansi,
        } => {
            let port = resolve_port(&paths, port);
            let token = paths.read_token()?;
            let base = api_base(port);
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            rt.block_on(async move {
                let client = local_http_client()?;
                let resp = client
                    .post(format!("{base}/v1/admin/pair/start"))
                    .bearer_auth(&token)
                    .send()
                    .await
                    .context("failed to reach local herdall daemon (is `herdall daemon` or service running?)")?;
                if !resp.status().is_success() {
                    let status = resp.status();
                    let body = resp.text().await.unwrap_or_default();
                    anyhow::bail!("pair start failed ({status}): {body}");
                }
                let data: PairStartResponse = resp.json().await?;
                if !no_qr {
                    match render_qr_terminal(&data.pairing_uri, !no_ansi, terminal_columns()) {
                        Ok(qr) => println!("\n{qr}"),
                        Err(e) => eprintln!("[WARN] {e}"),
                    }
                }
                println!("Scan with Herdall Mobile (expires in 5 minutes, single-use):\n");
                if show_uri || no_qr {
                    println!("  URI        : {}", data.pairing_uri);
                    println!("  Code       : {}", data.code);
                } else {
                    println!("  URI        : <hidden from scrollback; pass --show-uri to print>");
                }
                if !data.hosts.is_empty() {
                    println!("  Hosts      : {}", data.hosts.join(", "));
                    println!("  TLS Port   : {}", data.tls_port);
                } else {
                    println!("  Transport  : Remote E2EE Relay (Relay-only)");
                }
                println!("  Fingerprint: {}", data.fingerprint_b64url);
                Ok::<(), anyhow::Error>(())
            })?;
            Ok(0)
        }
        Commands::Devices { action } => match action {
            DevicesAction::List { port } => {
                let port = resolve_port(&paths, port);
                let token = paths.read_token()?;
                let base = api_base(port);
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()?;
                rt.block_on(async move {
                    let client = local_http_client()?;
                    let resp = client
                        .get(format!("{base}/v1/admin/devices"))
                        .bearer_auth(&token)
                        .send()
                        .await?;
                    if !resp.status().is_success() {
                        anyhow::bail!("failed to list devices: HTTP {}", resp.status());
                    }
                    let list: DevicesListResponse = resp.json().await?;
                    if list.devices.is_empty() {
                        println!("No paired mobile devices. Run `herdall pair` to pair one.");
                    } else {
                        println!(
                            "{:<22} {:<10} {:<10} NAME",
                            "DEVICE_ID", "PLATFORM", "STATUS"
                        );
                        println!("{}", "-".repeat(68));
                        for d in list.devices {
                            let st = if d.revoked_at_ms.is_some() {
                                "revoked"
                            } else {
                                "active"
                            };
                            println!("{:<22} {:<10} {:<10} {}", d.device_id, d.platform, st, d.device_name);
                        }
                    }
                    Ok::<(), anyhow::Error>(())
                })?;
                Ok(0)
            }
            DevicesAction::Revoke { device_id, port } => {
                let port = resolve_port(&paths, port);
                let token = paths.read_token()?;
                let base = api_base(port);
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()?;
                rt.block_on(async move {
                    let client = local_http_client()?;
                    let resp = client
                        .post(format!("{base}/v1/admin/devices/{device_id}/revoke"))
                        .bearer_auth(&token)
                        .send()
                        .await?;
                    if !resp.status().is_success() {
                        anyhow::bail!("failed to revoke device: HTTP {}", resp.status());
                    }
                    let res: RevokeDeviceResponse = resp.json().await?;
                    if res.revoked {
                        println!("[OK]   revoked device {device_id}");
                    } else {
                        println!("[SKIP] device {device_id} not found or already revoked");
                    }
                    Ok::<(), anyhow::Error>(())
                })?;
                Ok(0)
            }
        },
        Commands::Run { action } => {
            fn parse_metrics(pairs: Vec<String>) -> BTreeMap<String, String> {
                let mut out = BTreeMap::new();
                for item in pairs {
                    if let Some((k, v)) = item.split_once('=') {
                        let kk = k.trim();
                        let vv = v.trim();
                        if !kk.is_empty() && !vv.is_empty() {
                            out.insert(kk.to_string(), vv.to_string());
                        }
                    }
                }
                out
            }

            let (run_id, port_opt, req) = match action {
                RunAction::Start {
                    id,
                    title,
                    harness,
                    badge,
                    accent,
                    kind,
                    total,
                    stages,
                    node,
                    pulse,
                    goal,
                    heartbeat_ttl,
                    metrics,
                    port,
                } => (
                    id,
                    port,
                    RunEventRequest {
                        status: Some("running".into()),
                        title,
                        harness,
                        badge,
                        accent,
                        kind,
                        iteration_current: total.map(|_| 0),
                        iteration_total: total,
                        stages,
                        current_node: node,
                        pulse,
                        goal,
                        cwd: std::env::current_dir()
                            .ok()
                            .map(|p| p.to_string_lossy().into_owned()),
                        git_branch: std::env::current_dir()
                            .ok()
                            .and_then(|p| herdall::git::read_git_branch(&p)),
                        heartbeat_ttl_sec: heartbeat_ttl,
                        metrics: parse_metrics(metrics),
                        ..RunEventRequest::default()
                    },
                ),
                RunAction::Update {
                    id,
                    iter,
                    total,
                    progress,
                    node,
                    stages,
                    pulse,
                    outcome,
                    status,
                    heartbeat_ttl,
                    metrics,
                    port,
                } => (
                    id,
                    port,
                    RunEventRequest {
                        status: status.or_else(|| Some("running".into())),
                        progress,
                        iteration_current: iter,
                        iteration_total: total,
                        stages,
                        current_node: node,
                        pulse,
                        outcome,
                        heartbeat_ttl_sec: heartbeat_ttl,
                        metrics: parse_metrics(metrics),
                        ..RunEventRequest::default()
                    },
                ),
                RunAction::Beat {
                    id,
                    pulse,
                    outcome,
                    port,
                } => (
                    id,
                    port,
                    RunEventRequest {
                        status: Some("running".into()),
                        pulse,
                        outcome,
                        ..RunEventRequest::default()
                    },
                ),
                RunAction::Wait {
                    id,
                    message,
                    node,
                    port,
                } => (
                    id,
                    port,
                    RunEventRequest {
                        status: Some("waiting_input".into()),
                        current_node: node,
                        waiting_message: Some(message.clone()),
                        pulse: Some(message),
                        outcome: Some(PulseOutcome::Warn),
                        ..RunEventRequest::default()
                    },
                ),
                RunAction::Done {
                    id,
                    pulse,
                    metrics,
                    port,
                } => (
                    id,
                    port,
                    RunEventRequest {
                        status: Some("done".into()),
                        pulse,
                        outcome: Some(PulseOutcome::Ok),
                        metrics: parse_metrics(metrics),
                        ..RunEventRequest::default()
                    },
                ),
                RunAction::Fail { id, error, port } => (
                    id,
                    port,
                    RunEventRequest {
                        status: Some("error".into()),
                        error: Some(error.clone()),
                        pulse: Some(error),
                        outcome: Some(PulseOutcome::Error),
                        ..RunEventRequest::default()
                    },
                ),
            };

            let port = resolve_port(&paths, port_opt);
            let token = paths.read_token()?;
            let base = api_base(port);
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            rt.block_on(async move {
                let client = local_http_client()?;
                let resp = client
                    .post(format!("{base}/v1/runs/{run_id}/event"))
                    .bearer_auth(&token)
                    .json(&req)
                    .send()
                    .await
                    .context("failed to contact local Herdall daemon (is it running?)")?;
                if !resp.status().is_success() {
                    let status = resp.status();
                    let body = resp.text().await.unwrap_or_default();
                    anyhow::bail!("run update failed: HTTP {status} {body}");
                }
                let res: RunEventResponse = resp.json().await?;
                let pct = res
                    .session
                    .run
                    .as_ref()
                    .and_then(|r| r.progress_pct)
                    .map(|p| format!(" ({p}%)"))
                    .unwrap_or_default();
                println!(
                    "[OK]   {} [{}]{}",
                    res.session.session_key,
                    res.session.status.as_str(),
                    pct
                );
                Ok::<(), anyhow::Error>(())
            })?;
            Ok(0)
        }
        Commands::Apns { action } => match action {
            ApnsAction::Configure {
                team_id,
                key_id,
                key_path,
                bundle_id,
                no_copy,
                long_turn_secs,
            } => {
                let team_id = validate_non_empty_id("team_id", &team_id)?;
                let key_id = validate_non_empty_id("key_id", &key_id)?;
                let bundle_id = validate_non_empty_id("bundle_id", &bundle_id)?;
                if !key_path.is_file() {
                    anyhow::bail!("APNs key file not found: {}", key_path.display());
                }
                let _ = validate_p8_key_file(&key_path)?;
                paths.ensure_dirs()?;

                let final_key_path = if no_copy {
                    std::fs::canonicalize(&key_path).unwrap_or(key_path)
                } else {
                    let dest = paths.apns_dir().join(format!("AuthKey_{key_id}.p8"));
                    let bytes = std::fs::read(&key_path).with_context(|| {
                        format!("failed to read APNs key from {}", key_path.display())
                    })?;
                    HerdallPaths::atomic_write(&dest, &bytes, Some(0o600))?;
                    dest
                };

                let resolved_long_turn_secs = long_turn_secs.unwrap_or_else(|| {
                    load_apns_config(&paths)
                        .ok()
                        .flatten()
                        .map(|c| c.long_turn_notify_secs)
                        .unwrap_or(DEFAULT_LONG_TURN_NOTIFY_SECS)
                });
                let cfg = ApnsConfig {
                    enabled: true,
                    team_id: team_id.clone(),
                    key_id: key_id.clone(),
                    bundle_id: bundle_id.clone(),
                    key_path: final_key_path.clone(),
                    long_turn_notify_secs: resolved_long_turn_secs,
                };
                save_apns_config(&paths, &cfg)?;

                println!("[OK]   APNs direct push configured:");
                println!("       team_id          : {team_id}");
                println!("       key_id           : {key_id}");
                println!("       bundle_id        : {bundle_id}");
                println!("       key_path         : {} (0600)", final_key_path.display());
                println!(
                    "       long_turn_notify : {}",
                    if resolved_long_turn_secs == 0 {
                        "disabled".to_string()
                    } else {
                        format!(">={resolved_long_turn_secs}s")
                    }
                );

                let home = home_dir()?;
                let svc = service_status(&home, &paths);
                if svc.plist_installed {
                    if let Err(e) = restart_service(&home, &paths) {
                        println!("[WARN] could not auto-restart LaunchAgent: {e:#}");
                        println!("       Run `herdall service restart` to apply.");
                    } else {
                        println!("[OK]   LaunchAgent restarted (APNs dispatcher active)");
                    }
                } else {
                    println!("       Restart `herdall daemon` to activate APNs push delivery.");
                }
                Ok(0)
            }
            ApnsAction::Status { port } => {
                let resolved_port = resolve_port(&paths, port);
                let token_res = paths.read_token();
                if let Ok(token) = token_res {
                    let base = api_base(resolved_port);
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()?;
                    let live = rt.block_on(async move {
                        let client = local_http_client()?;
                        let resp = client
                            .get(format!("{base}/v1/admin/apns/status"))
                            .bearer_auth(&token)
                            .send()
                            .await?;
                        if !resp.status().is_success() {
                            anyhow::bail!("HTTP {}", resp.status());
                        }
                        Ok::<ApnsStatusSnapshot, anyhow::Error>(resp.json().await?)
                    });
                    if let Ok(st) = live {
                        println!(
                            "APNs status: {}",
                            if st.enabled {
                                "enabled"
                            } else if st.configured {
                                "configured (inactive — restart daemon or enable)"
                            } else {
                                "not configured"
                            }
                        );
                        if let Some(t) = st.team_id {
                            println!("  team_id            : {t}");
                        }
                        if let Some(k) = st.key_id {
                            println!("  key_id             : {k}");
                        }
                        println!("  bundle_id          : {}", st.bundle_id);
                        println!(
                            "  long_turn_notify   : {}",
                            if st.long_turn_notify_secs == 0 {
                                "disabled".to_string()
                            } else {
                                format!(">={}s", st.long_turn_notify_secs)
                            }
                        );
                        println!("  key_file_present   : {}", st.key_exists);
                        println!("  registered_devices : {}", st.registered_devices);
                        println!(
                            "  tokens             : alert={} live_activity={} push_to_start={}",
                            st.alert_tokens_count,
                            st.live_activity_tokens_count,
                            st.push_to_start_tokens_count
                        );
                        if let Some(err) = st.last_error {
                            println!("  last_error         : {err}");
                        }
                        return Ok(0);
                    }
                }

                match load_apns_config(&paths)? {
                    Some(cfg) => {
                        println!(
                            "APNs config (daemon offline): enabled={} team={} key={} bundle={} key_exists={}",
                            cfg.enabled,
                            cfg.team_id,
                            cfg.key_id,
                            cfg.bundle_id,
                            cfg.key_path.is_file()
                        );
                    }
                    None => {
                        println!("APNs not configured. Run `herdall apns configure --team-id <TEAM> --key-id <KEY> --key-path <P8>`.");
                    }
                }
                Ok(0)
            }
            ApnsAction::Test { port } => {
                let resolved_port = resolve_port(&paths, port);
                let token = paths.read_token()?;
                let base = api_base(resolved_port);
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()?;
                let res = rt.block_on(async move {
                    let client = local_http_client()?;
                    let resp = client
                        .post(format!("{base}/v1/admin/apns/test"))
                        .bearer_auth(&token)
                        .send()
                        .await
                        .context("failed to contact local Herdall daemon")?;
                    if !resp.status().is_success() {
                        anyhow::bail!("HTTP {}", resp.status());
                    }
                    Ok::<ApnsTestResponse, anyhow::Error>(resp.json().await?)
                })?;

                if let Some(err) = res.error {
                    println!("[FAIL] {err}");
                    return Ok(1);
                }
                for r in &res.results {
                    let tag = if r.ok { "[OK]  " } else { "[FAIL]" };
                    println!(
                        "{tag} device={} env={} type={} http={} {}",
                        r.device_id,
                        r.apns_env,
                        r.kind,
                        r.status,
                        r.reason.as_deref().unwrap_or("")
                    );
                }
                Ok(if res.ok { 0 } else { 1 })
            }
            ApnsAction::Disable => {
                if let Some(mut cfg) = load_apns_config(&paths)? {
                    cfg.enabled = false;
                    save_apns_config(&paths, &cfg)?;
                    println!("[OK]   APNs direct push disabled.");
                    let home = home_dir()?;
                    let svc = service_status(&home, &paths);
                    if svc.plist_installed {
                        let _ = restart_service(&home, &paths);
                    }
                } else {
                    println!("[INFO] APNs was not configured.");
                }
                Ok(0)
            }
        },
        Commands::Relay { action } => match action {
            RelayAction::Status { port } => {
                let resolved_port = resolve_port(&paths, port);
                if let Ok(token) = paths.read_token() {
                    let base = api_base(resolved_port);
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()?;
                    let live = rt.block_on(async move {
                        let client = local_http_client()?;
                        let resp = client
                            .get(format!("{base}/v1/admin/relay"))
                            .bearer_auth(&token)
                            .send()
                            .await?;
                        if !resp.status().is_success() {
                            anyhow::bail!("HTTP {}", resp.status());
                        }
                        Ok::<RelayStatusResponse, anyhow::Error>(resp.json().await?)
                    });
                    if let Ok(st) = live {
                        println!(
                            "Relay status: {} ({})",
                            if st.enabled { "enabled" } else { "disabled" },
                            if st.connected { "connected" } else { "disconnected" }
                        );
                        println!(
                            "  url            : {}{}",
                            st.url,
                            if st.using_custom_url { " (custom)" } else { "" }
                        );
                        println!("  room_id        : {}", st.room_id);
                        println!("  remote_clients : {}", st.remote_clients);
                        println!("  privacy_mode   : {}", st.push_privacy_mode);
                        return Ok(0);
                    }
                }
                let cfg = load_or_init_relay_config(&paths)?;
                println!(
                    "Relay config (daemon offline): enabled={} url={} room_id={} privacy_mode={}",
                    cfg.enabled,
                    cfg.normalized_url(),
                    cfg.room_id(),
                    cfg.push_privacy_mode
                );
                Ok(0)
            }
            RelayAction::Enable { port } => {
                apply_relay_cli_patch(
                    &paths,
                    port,
                    serde_json::json!({ "enabled": true }),
                    |cfg| {
                        cfg.enabled = true;
                        Ok(())
                    },
                    "Remote E2EE relay enabled.",
                )
            }
            RelayAction::Disable { port } => {
                apply_relay_cli_patch(
                    &paths,
                    port,
                    serde_json::json!({ "enabled": false }),
                    |cfg| {
                        cfg.enabled = false;
                        Ok(())
                    },
                    "Remote E2EE relay disabled (LAN / Tailscale only).",
                )
            }
            RelayAction::Url { url, port } => {
                let normalized = validate_relay_url(&url, false)?;
                let n2 = normalized.clone();
                apply_relay_cli_patch(
                    &paths,
                    port,
                    serde_json::json!({ "url": normalized }),
                    move |cfg| {
                        cfg.url = n2;
                        Ok(())
                    },
                    "Remote E2EE relay URL updated.",
                )
            }
            RelayAction::Privacy { mode, port } => {
                let on = match mode.trim().to_ascii_lowercase().as_str() {
                    "on" | "true" | "1" | "enable" => true,
                    "off" | "false" | "0" | "disable" => false,
                    other => anyhow::bail!("expected 'on' or 'off', got '{other}'"),
                };
                apply_relay_cli_patch(
                    &paths,
                    port,
                    serde_json::json!({ "push_privacy_mode": on }),
                    move |cfg| {
                        cfg.push_privacy_mode = on;
                        Ok(())
                    },
                    if on {
                        "Lock-Screen Privacy Mode enabled."
                    } else {
                        "Lock-Screen Privacy Mode disabled."
                    },
                )
            }
            RelayAction::Rotate { port } => {
                let resolved_port = resolve_port(&paths, port);
                if let Ok(token) = paths.read_token() {
                    let base = api_base(resolved_port);
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()?;
                    let live = rt.block_on(async move {
                        let client = local_http_client()?;
                        let resp = client
                            .post(format!("{base}/v1/admin/relay/rotate"))
                            .bearer_auth(&token)
                            .send()
                            .await?;
                        if !resp.status().is_success() {
                            anyhow::bail!("HTTP {}", resp.status());
                        }
                        Ok::<RelayStatusResponse, anyhow::Error>(resp.json().await?)
                    });
                    if let Ok(st) = live {
                        println!(
                            "[OK]   Rotated relay room identity (room_id={}). Re-pair remote devices to resume 5G access.",
                            st.room_id
                        );
                        return Ok(0);
                    }
                }
                let mut cfg = load_or_init_relay_config(&paths)?;
                rotate_host_secret(&mut cfg)?;
                save_relay_config(&paths, &cfg)?;
                println!(
                    "[OK]   Rotated relay room identity offline (room_id={}). Re-pair remote devices after restarting daemon.",
                    cfg.room_id()
                );
                Ok(0)
            }
        },
        Commands::Gate {
            agent,
            event,
            action,
        } => {
            if let Some(a) = agent {
                let code = run_gate(a, event);
                return Ok(if code == ExitCode::SUCCESS { 0 } else { 1 });
            }
            let paths = HerdallPaths::resolve()?;
            let Some(act) = action else {
                let cfg = load_gate_config(&paths);
                println!("{}", serde_json::to_string_pretty(&cfg)?);
                // The phones name this command. Not on stdout, which stays plain JSON.
                eprintln!(
                    "\nTo answer Claude Code from a phone:\n  herdall gate enable --lan --relay\n  \
                     herdall devices list\n  herdall gate allow-device <DEVICE_ID>"
                );
                return Ok(0);
            };
            match act {
                GateAction::Status { port } => {
                    let cfg = fetch_or_load_gate(&paths, port);
                    let agents_list: Vec<&str> =
                        cfg.enabled_agents.iter().map(|a| a.as_str()).collect();
                    println!(
                        "gate: enabled={} local_mac={} lan={} relay={} timeout={}s approved_devices={} agents=[{}]",
                        cfg.enabled,
                        cfg.allow_local_mac,
                        cfg.allow_remote_lan,
                        cfg.allow_remote_relay,
                        cfg.timeout_sec,
                        cfg.approved_device_ids.len(),
                        agents_list.join(",")
                    );
                    Ok(0)
                }
                GateAction::Enable {
                    lan,
                    relay,
                    timeout,
                    port,
                } => {
                    let patch = GateConfigPatch {
                        enabled: Some(true),
                        allow_local_mac: Some(true),
                        allow_remote_lan: if lan { Some(true) } else { None },
                        allow_remote_relay: if relay { Some(true) } else { None },
                        timeout_sec: timeout,
                        ..Default::default()
                    };
                    let cfg = apply_gate_cli_patch(&paths, port, patch)?;
                    println!(
                        "[OK]   Permission gate enabled (local_mac={} lan={} relay={} timeout={}s).",
                        cfg.allow_local_mac, cfg.allow_remote_lan, cfg.allow_remote_relay, cfg.timeout_sec
                    );
                    Ok(0)
                }
                GateAction::Disable { port } => {
                    let patch = GateConfigPatch {
                        enabled: Some(false),
                        ..Default::default()
                    };
                    let _ = apply_gate_cli_patch(&paths, port, patch)?;
                    println!("[OK]   Permission gate disabled (restored passive hooks).");
                    Ok(0)
                }
                GateAction::AllowDevice { device_id, port } => {
                    let patch = GateConfigPatch {
                        add_device_id: Some(device_id.clone()),
                        ..Default::default()
                    };
                    let _ = apply_gate_cli_patch(&paths, port, patch)?;
                    println!("[OK]   Device {device_id} authorized for remote permission approvals.");
                    Ok(0)
                }
                GateAction::RevokeDevice { device_id, port } => {
                    let patch = GateConfigPatch {
                        remove_device_id: Some(device_id.clone()),
                        ..Default::default()
                    };
                    let _ = apply_gate_cli_patch(&paths, port, patch)?;
                    println!("[OK]   Removed approval permission for device {device_id}.");
                    Ok(0)
                }
            }
        }
        Commands::Replies { action } => {
            let action = action.unwrap_or(RepliesAction::Status { port: None });
            replies::run(&HerdallPaths::resolve()?, &home_dir()?, action)?;
            Ok(0)
        }
        Commands::Cloud { action } => {
            cloud_cli::run(&HerdallPaths::resolve()?, &home_dir()?, action.unwrap_or(CloudAction::Status { json: false }))?;
            Ok(0)
        }
        Commands::Mcp { session_key, port } => {
            let paths = HerdallPaths::resolve()?;
            let resolved_port = resolve_port(&paths, port);
            herdall::mcp::run_mcp_stdio(&paths, resolved_port, false, session_key)?;
            Ok(0)
        }
        Commands::Channel { session_key, port } => {
            let paths = HerdallPaths::resolve()?;
            let resolved_port = resolve_port(&paths, port);
            herdall::mcp::run_mcp_stdio(&paths, resolved_port, true, session_key)?;
            Ok(0)
        }
        Commands::Acp => {
            use herdall::adapters::acp::{
                format_acp_permission_response, parse_acp_jsonrpc_line, AcpParsedFrame,
            };
            use std::io::{BufRead, Write};
            let paths = HerdallPaths::resolve()?;
            let stdin = std::io::stdin();
            let mut stdout = std::io::stdout();
            for line_res in stdin.lock().lines() {
                let Ok(line) = line_res else { break };
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let Ok(raw_frame) = serde_json::from_str::<serde_json::Value>(trimmed) else {
                    continue;
                };
                let now_ms = chrono::Utc::now().timestamp_millis();
                match parse_acp_jsonrpc_line(trimmed, now_ms) {
                    AcpParsedFrame::Telemetry(ev) => {
                        let env_hints = herdall::emit::collect_env_hints_for_payload(
                            trimmed.as_bytes(),
                            Some(&raw_frame),
                        );
                        let req = serde_json::json!({
                            "op": "hook",
                            "agent": "custom",
                            "event_hint": ev.kind.kind_name(),
                            "received_at_ms": now_ms,
                            "env_hints": env_hints,
                            "payload": raw_frame,
                        });
                        if let Ok(mut sock) = std::os::unix::net::UnixStream::connect(paths.socket_path()) {
                            let _ = sock.set_write_timeout(Some(std::time::Duration::from_millis(50)));
                            if let Ok(mut bytes) = serde_json::to_vec(&req) {
                                bytes.push(b'\n');
                                let _ = sock.write_all(&bytes);
                                let _ = sock.flush();
                            }
                        }
                    }
                    AcpParsedFrame::PermissionRequest { rpc_id, .. } => {
                        let mut reply = herdall::gate::GateWireReply::defer();
                        let env_hints = herdall::emit::collect_env_hints_for_payload(
                            trimmed.as_bytes(),
                            Some(&raw_frame),
                        );
                        let req = serde_json::json!({
                            "op": "gate",
                            "agent": "custom",
                            "event_hint": "session/request_permission",
                            "received_at_ms": now_ms,
                            "env_hints": env_hints,
                            "payload": raw_frame,
                        });
                        if let Ok(mut sock) = std::os::unix::net::UnixStream::connect(paths.socket_path()) {
                            let _ = sock.set_read_timeout(Some(std::time::Duration::from_secs(185)));
                            if let Ok(mut bytes) = serde_json::to_vec(&req) {
                                bytes.push(b'\n');
                                if sock.write_all(&bytes).is_ok() && sock.flush().is_ok() {
                                    let mut rdr = std::io::BufReader::new(sock);
                                    let mut resp_line = String::new();
                                    if rdr.read_line(&mut resp_line).is_ok() {
                                        if let Ok(parsed) = serde_json::from_str::<herdall::gate::GateWireReply>(resp_line.trim()) {
                                            reply = parsed;
                                        }
                                    }
                                }
                            }
                        }
                        let acp_resp = format_acp_permission_response(rpc_id, &reply);
                        if let Ok(encoded) = serde_json::to_string(&acp_resp) {
                            let _ = writeln!(stdout, "{encoded}");
                            let _ = stdout.flush();
                        }
                    }
                    AcpParsedFrame::Ignored => {}
                }
            }
            Ok(0)
        }
        Commands::Handoff {
            session_key,
            to,
            copy,
            port,
        } => {
            let paths = HerdallPaths::resolve()?;
            let resolved_port = resolve_port(&paths, port);
            let token = paths.read_token().context("Herdall daemon is not running (missing auth.token)")?;
            let base = api_base(resolved_port);
            let mut query: Vec<(&str, String)> = Vec::new();
            if let Some(sk) = session_key {
                query.push(("session_key", sk));
            }
            if let Some(t) = to {
                query.push(("target_agent", t.as_str().to_string()));
            }
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            let resp: HandoffResponse = rt.block_on(async move {
                let client = local_http_client()?;
                let r = client
                    .get(format!("{base}/v1/admin/handoff"))
                    .query(&query)
                    .bearer_auth(&token)
                    .send()
                    .await?;
                if !r.status().is_success() {
                    let st = r.status();
                    let body = r.text().await.unwrap_or_default();
                    anyhow::bail!("handoff failed (HTTP {st}): {body}");
                }
                Ok::<HandoffResponse, anyhow::Error>(r.json().await?)
            })?;

            if resp.source_still_running {
                eprintln!(
                    "[WARN] {} is still working. Stop it before the next agent starts, or both change the same files.",
                    resp.session_key
                );
            }
            if copy {
                copy_text_to_clipboard(&resp.brief_markdown)?;
                eprintln!(
                    "[OK]   Copied handoff brief for {} to clipboard (paste in {}).",
                    resp.session_key,
                    to.or(resp.recommended_target)
                        .map(|a| a.as_str())
                        .unwrap_or("your backup agent")
                );
            } else {
                print!("{}", resp.brief_markdown);
            }
            Ok(0)
        }
    }
}

fn apply_relay_cli_patch<F>(
    paths: &HerdallPaths,
    port: Option<u16>,
    body: serde_json::Value,
    offline_mutate: F,
    ok_msg: &str,
) -> Result<i32>
where
    F: FnOnce(&mut herdall::relay::RelayConfig) -> Result<()>,
{
    let resolved_port = resolve_port(paths, port);
    if let Ok(token) = paths.read_token() {
        let base = api_base(resolved_port);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let live = rt.block_on(async move {
            let client = local_http_client()?;
            let resp = client
                .post(format!("{base}/v1/admin/relay"))
                .bearer_auth(&token)
                .json(&body)
                .send()
                .await?;
            if !resp.status().is_success() {
                let status = resp.status();
                let txt = resp.text().await.unwrap_or_default();
                anyhow::bail!("HTTP {status}: {txt}");
            }
            Ok::<RelayStatusResponse, anyhow::Error>(resp.json().await?)
        });
        if let Ok(st) = live {
            println!("[OK]   {ok_msg} (url={} room_id={})", st.url, st.room_id);
            return Ok(0);
        }
    }
    let mut cfg = load_or_init_relay_config(paths)?;
    offline_mutate(&mut cfg)?;
    save_relay_config(paths, &cfg)?;
    println!(
        "[OK]   {ok_msg} (saved offline; will apply when daemon starts)"
    );
    Ok(0)
}

fn fetch_or_load_gate(paths: &HerdallPaths, port: Option<u16>) -> GateConfig {
    let resolved_port = resolve_port(paths, port);
    if let Ok(token) = paths.read_token() {
        let base = api_base(resolved_port);
        if let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() {
            if let Ok(cfg) = rt.block_on(async move {
                let client = local_http_client()?;
                let r = client
                    .get(format!("{base}/v1/admin/gate"))
                    .bearer_auth(&token)
                    .send()
                    .await?
                    .error_for_status()?;
                Ok::<GateConfig, anyhow::Error>(r.json().await?)
            }) {
                return cfg;
            }
        }
    }
    load_gate_config(paths)
}

fn apply_gate_cli_patch(
    paths: &HerdallPaths,
    port: Option<u16>,
    patch: GateConfigPatch,
) -> Result<GateConfig> {
    let resolved_port = resolve_port(paths, port);
    if let Ok(token) = paths.read_token() {
        let base = api_base(resolved_port);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let patch_clone = patch.clone();
        let live = rt.block_on(async move {
            let client = local_http_client()?;
            let r = client
                .post(format!("{base}/v1/admin/gate"))
                .bearer_auth(&token)
                .json(&patch_clone)
                .send()
                .await?;
            if !r.status().is_success() {
                let st = r.status();
                let body = r.text().await.unwrap_or_default();
                anyhow::bail!("HTTP {st}: {body}");
            }
            Ok::<GateConfig, anyhow::Error>(r.json().await?)
        });
        if let Ok(cfg) = live {
            return Ok(cfg);
        }
    }
    let mut cfg = load_gate_config(paths);
    if let Some(v) = patch.enabled {
        cfg.enabled = v;
        if v && !cfg.allow_local_mac && !cfg.allow_remote_lan && !cfg.allow_remote_relay {
            cfg.allow_local_mac = true;
        }
    }
    if let Some(v) = patch.allow_local_mac {
        cfg.allow_local_mac = v;
    }
    if let Some(v) = patch.allow_remote_lan {
        cfg.allow_remote_lan = v;
    }
    if let Some(v) = patch.allow_remote_relay {
        cfg.allow_remote_relay = v;
    }
    if let Some(t) = patch.timeout_sec {
        cfg.timeout_sec = t;
    }
    if let Some(dev) = patch.add_device_id {
        cfg.approved_device_ids.insert(dev);
    }
    if let Some(dev) = patch.remove_device_id {
        cfg.approved_device_ids.remove(&dev);
    }
    if let Some(agents) = patch.enabled_agents {
        cfg.enabled_agents = agents;
    }
    if let Some(agent) = patch.add_agent {
        cfg.enabled_agents.insert(agent);
    }
    if let Some(agent) = patch.remove_agent {
        cfg.enabled_agents.remove(&agent);
    }
    save_gate_config(paths, &cfg)?;
    Ok(cfg)
}

fn copy_text_to_clipboard(text: &str) -> Result<()> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    #[cfg(target_os = "macos")]
    {
        let mut child = Command::new("/usr/bin/pbcopy")
            .stdin(Stdio::piped())
            .spawn()
            .context("failed to spawn /usr/bin/pbcopy")?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(text.as_bytes())?;
        }
        let status = child.wait()?;
        if !status.success() {
            anyhow::bail!("pbcopy exited with {status}");
        }
        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    {
        let candidates: &[(&str, &[&str])] = &[
            ("wl-copy", &[]),
            ("xclip", &["-selection", "clipboard"]),
            ("xsel", &["--clipboard", "--input"]),
        ];
        for (bin, args) in candidates {
            match Command::new(bin)
                .args(*args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(mut child) => {
                    if let Some(mut stdin) = child.stdin.take() {
                        stdin.write_all(text.as_bytes())?;
                    }
                    if child.wait().map(|s| s.success()).unwrap_or(false) {
                        return Ok(());
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => continue,
            }
        }
        anyhow::bail!(
            "no clipboard utility found (tried wl-copy, xclip, xsel); re-run without --copy to print to stdout"
        );
    }
}
