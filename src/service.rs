use crate::emit::send_ping;
use crate::paths::HerdallPaths;
use anyhow::{bail, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

pub const SERVICE_LABEL: &str = "dev.herdall.daemon";
const LAUNCHD_THROTTLE_INTERVAL_SECS: u32 = 5;
const LAUNCHD_EXIT_TIMEOUT_SECS: u32 = 10;
const DEFAULT_SERVICE_PATH: &str =
    "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin";
/// Must exceed `ThrottleInterval` (5s) so a launchd retry after a lock race still counts as ready.
const READY_POLL_TIMEOUT: Duration = Duration::from_secs(15);
/// Must exceed `ExitTimeOut` (10s) so a gracefully draining old daemon can release daemon.lock.
const SHUTDOWN_POLL_TIMEOUT: Duration = Duration::from_secs(12);
const READY_POLL_STEP: Duration = Duration::from_millis(100);

#[derive(Debug, Clone)]
pub struct PlistSpec<'a> {
    pub binary_path: &'a Path,
    pub home_dir: &'a Path,
    pub herdall_paths: &'a HerdallPaths,
    pub port: u16,
}

#[derive(Debug, Clone)]
pub struct CmdOutput {
    pub success: bool,
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

pub trait LaunchctlRunner {
    fn run(&self, args: &[&str]) -> Result<CmdOutput>;
}

pub struct RealLaunchctl;

impl LaunchctlRunner for RealLaunchctl {
    fn run(&self, args: &[&str]) -> Result<CmdOutput> {
        #[cfg(not(target_os = "macos"))]
        {
            let _ = args;
            bail!("`herdall service` LaunchAgent management is only supported on macOS");
        }
        #[cfg(target_os = "macos")]
        {
            let out = Command::new("/bin/launchctl")
                .args(args)
                .output()
                .with_context(|| format!("failed to execute /bin/launchctl {}", args.join(" ")))?;
            Ok(CmdOutput {
                success: out.status.success(),
                code: out.status.code(),
                stdout: String::from_utf8_lossy(&out.stdout).to_string(),
                stderr: String::from_utf8_lossy(&out.stderr).to_string(),
            })
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaunchctlPrintInfo {
    pub state: Option<String>,
    pub pid: Option<u32>,
    pub last_exit_code: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ServiceInstallOptions {
    pub home_dir: PathBuf,
    pub herdall_paths: HerdallPaths,
    pub binary_path: PathBuf,
    pub port: u16,
    pub dry_run: bool,
}

#[derive(Debug, Clone)]
pub struct ServiceInstallReport {
    pub plist_path: PathBuf,
    pub binary_path: PathBuf,
    pub port: u16,
    pub plist_changed: bool,
    pub pid: Option<u32>,
    pub uds_ready: bool,
}

#[derive(Debug, Clone)]
pub struct ServiceUninstallReport {
    pub plist_path: PathBuf,
    pub unloaded: bool,
    pub removed_plist: bool,
}

#[derive(Debug, Clone)]
pub struct ServiceRestartReport {
    pub plist_path: PathBuf,
    pub pid: Option<u32>,
    pub uds_ready: bool,
}

#[derive(Debug, Clone)]
pub struct ServiceStatusReport {
    pub plist_path: PathBuf,
    pub plist_installed: bool,
    pub loaded: bool,
    pub running: bool,
    pub pid: Option<u32>,
    pub state: Option<String>,
    pub last_exit_code: Option<String>,
    pub uds_reachable: bool,
    pub launchd_error: Option<String>,
}

pub fn plist_path(home_dir: &Path) -> PathBuf {
    home_dir
        .join("Library")
        .join("LaunchAgents")
        .join(format!("{SERVICE_LABEL}.plist"))
}

pub const SYSTEMD_SERVICE_NAME: &str = "herdall.service";

pub fn systemd_unit_path(home_dir: &Path) -> PathBuf {
    home_dir
        .join(".config")
        .join("systemd")
        .join("user")
        .join(SYSTEMD_SERVICE_NAME)
}

pub fn build_systemd_unit(spec: &PlistSpec<'_>) -> String {
    let bin = spec.binary_path.to_string_lossy();
    let home = spec.home_dir.to_string_lossy();
    let root = spec.herdall_paths.root.to_string_lossy();
    let default_path = format!(
        "{home}/.local/bin:{home}/.cargo/bin:{home}/.bun/bin:/usr/local/bin:/usr/bin:/bin"
    );
    format!(
        "[Unit]\n\
Description=Herdall Coding Agent Mission Control Daemon\n\
After=network-online.target\n\
Wants=network-online.target\n\
\n\
[Service]\n\
Type=simple\n\
ExecStart=\"{bin}\" daemon --port {port}\n\
Restart=always\n\
RestartSec=5\n\
KillMode=process\n\
Environment=\"HOME={home}\"\n\
Environment=\"HERDALL_HOME={root}\"\n\
Environment=\"PATH={default_path}\"\n\
\n\
[Install]\n\
WantedBy=default.target\n",
        port = spec.port,
    )
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SystemdShowInfo {
    pub active_state: Option<String>,
    pub main_pid: Option<u32>,
    pub exec_main_status: Option<String>,
}

pub fn parse_systemd_show(stdout: &str) -> SystemdShowInfo {
    let mut info = SystemdShowInfo::default();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if let Some(val) = trimmed.strip_prefix("ActiveState=") {
            if !val.is_empty() {
                info.active_state = Some(val.to_string());
            }
        } else if let Some(val) = trimmed.strip_prefix("MainPID=") {
            if let Ok(pid) = val.parse::<u32>() {
                if pid > 0 {
                    info.main_pid = Some(pid);
                }
            }
        } else if let Some(val) = trimmed.strip_prefix("ExecMainStatus=") {
            if !val.is_empty() {
                info.exec_main_status = Some(val.to_string());
            }
        }
    }
    info
}

#[cfg(target_os = "linux")]
fn run_systemctl_user(args: &[&str]) -> Result<CmdOutput> {
    let out = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .output()
        .with_context(|| {
            format!(
                "failed to execute `systemctl --user {}` (in containers without systemd, run `herdall daemon --foreground`)",
                args.join(" ")
            )
        })?;
    Ok(CmdOutput {
        success: out.status.success(),
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).to_string(),
        stderr: String::from_utf8_lossy(&out.stderr).to_string(),
    })
}

#[cfg(target_os = "linux")]
fn check_linux_linger_enabled() -> Option<bool> {
    let user = std::env::var("USER").ok()?;
    let out = Command::new("loginctl")
        .args(["show-user", &user, "-p", "Linger", "--value"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let val = String::from_utf8_lossy(&out.stdout).trim().to_ascii_lowercase();
    match val.as_str() {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

pub fn current_uid() -> u32 {
    // SAFETY: `getuid` is an always-safe POSIX syscall with no pointer arguments.
    unsafe { libc::getuid() as u32 }
}

pub fn gui_domain(uid: u32) -> String {
    format!("gui/{uid}")
}

pub fn service_target(uid: u32) -> String {
    format!("gui/{uid}/{SERVICE_LABEL}")
}

pub fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

pub fn build_launchd_plist(spec: &PlistSpec<'_>) -> String {
    let bin = xml_escape(&spec.binary_path.to_string_lossy());
    let home = xml_escape(&spec.home_dir.to_string_lossy());
    let root = xml_escape(&spec.herdall_paths.root.to_string_lossy());
    let stdout_log = xml_escape(
        &spec
            .herdall_paths
            .logs_dir()
            .join("launchd.stdout.log")
            .to_string_lossy(),
    );
    let stderr_log = xml_escape(
        &spec
            .herdall_paths
            .logs_dir()
            .join("launchd.stderr.log")
            .to_string_lossy(),
    );
    let path_env = xml_escape(DEFAULT_SERVICE_PATH);
    let port = spec.port;

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{SERVICE_LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{bin}</string>
    <string>daemon</string>
    <string>--port</string>
    <string>{port}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <true/>
  <key>ThrottleInterval</key>
  <integer>{LAUNCHD_THROTTLE_INTERVAL_SECS}</integer>
  <key>ExitTimeOut</key>
  <integer>{LAUNCHD_EXIT_TIMEOUT_SECS}</integer>
  <key>WorkingDirectory</key>
  <string>{root}</string>
  <key>EnvironmentVariables</key>
  <dict>
    <key>HOME</key>
    <string>{home}</string>
    <key>HERDALL_HOME</key>
    <string>{root}</string>
    <key>PATH</key>
    <string>{path_env}</string>
    <key>RUST_LOG</key>
    <string>info</string>
  </dict>
  <key>StandardOutPath</key>
  <string>{stdout_log}</string>
  <key>StandardErrorPath</key>
  <string>{stderr_log}</string>
</dict>
</plist>
"#
    )
}

pub fn parse_launchctl_print(stdout: &str) -> LaunchctlPrintInfo {
    let mut info = LaunchctlPrintInfo::default();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if info.state.is_none() {
            if let Some(val) = trimmed.strip_prefix("state = ") {
                let v = val.trim();
                if !v.is_empty() {
                    info.state = Some(v.to_string());
                }
                continue;
            }
        }
        if info.pid.is_none() {
            if let Some(val) = trimmed.strip_prefix("pid = ") {
                if let Ok(pid) = val.trim().parse::<u32>() {
                    info.pid = Some(pid);
                }
                continue;
            }
        }
        if info.last_exit_code.is_none() {
            if let Some(val) = trimmed.strip_prefix("last exit code = ") {
                let v = val.trim();
                if !v.is_empty() {
                    info.last_exit_code = Some(v.to_string());
                }
            }
        }
    }
    info
}

fn is_not_loaded_error(out: &CmdOutput) -> bool {
    if matches!(out.code, Some(3 | 113)) {
        return true;
    }
    let combined = format!("{} {}", out.stderr, out.stdout).to_ascii_lowercase();
    combined.contains("could not find service")
        || combined.contains("could not find specified service")
        || combined.contains("no such process")
        || combined.contains("not find specified service")
}

fn cmd_detail(out: &CmdOutput) -> String {
    let err = out.stderr.trim();
    let stdout = out.stdout.trim();
    match (err.is_empty(), stdout.is_empty()) {
        (false, _) => err.to_string(),
        (true, false) => stdout.to_string(),
        (true, true) => format!("exit code {:?}", out.code),
    }
}

fn wait_until_unloaded(runner: &dyn LaunchctlRunner, target: &str) {
    let deadline = Instant::now() + SHUTDOWN_POLL_TIMEOUT;
    while Instant::now() < deadline {
        match runner.run(&["print", target]) {
            Ok(out) if !out.success => return,
            Err(_) => return,
            Ok(_) => thread::sleep(READY_POLL_STEP),
        }
    }
}

/// Polls `daemon.lock` until it can be acquired (then releases it) or `timeout` elapses.
/// `Duration::ZERO` performs exactly one attempt.
fn wait_for_lock_free(paths: &HerdallPaths, timeout: Duration) -> Result<()> {
    let deadline = Instant::now() + timeout;
    loop {
        match paths.acquire_daemon_lock() {
            Ok(lock) => {
                drop(lock);
                return Ok(());
            }
            Err(e) => {
                if Instant::now() >= deadline {
                    return Err(e);
                }
                thread::sleep(READY_POLL_STEP);
            }
        }
    }
}

fn print_pid(runner: &dyn LaunchctlRunner, target: &str) -> Option<u32> {
    runner
        .run(&["print", target])
        .ok()
        .filter(|o| o.success)
        .and_then(|o| parse_launchctl_print(&o.stdout).pid)
}

fn wait_for_uds_ready(paths: &HerdallPaths) -> bool {
    let sock = paths.socket_path();
    let deadline = Instant::now() + READY_POLL_TIMEOUT;
    while Instant::now() < deadline {
        if send_ping(&sock).is_ok() {
            return true;
        }
        thread::sleep(READY_POLL_STEP);
    }
    false
}

pub fn install_service(opts: &ServiceInstallOptions) -> Result<ServiceInstallReport> {
    #[cfg(target_os = "linux")]
    {
        install_systemd_service(opts)
    }
    #[cfg(not(target_os = "linux"))]
    {
        install_service_with(opts, &RealLaunchctl, current_uid(), true)
    }
}

#[cfg(target_os = "linux")]
fn install_systemd_service(opts: &ServiceInstallOptions) -> Result<ServiceInstallReport> {
    let unit_path = systemd_unit_path(&opts.home_dir);
    let unit_body = build_systemd_unit(&PlistSpec {
        binary_path: &opts.binary_path,
        home_dir: &opts.home_dir,
        herdall_paths: &opts.herdall_paths,
        port: opts.port,
    });
    let plist_changed = fs::read(&unit_path).ok().as_deref() != Some(unit_body.as_bytes());
    if opts.dry_run {
        return Ok(ServiceInstallReport {
            plist_path: unit_path,
            binary_path: opts.binary_path.clone(),
            port: opts.port,
            plist_changed,
            pid: None,
            uds_ready: false,
        });
    }
    opts.herdall_paths.ensure_dirs()?;
    if let Some(parent) = unit_path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    HerdallPaths::atomic_write(&unit_path, unit_body.as_bytes(), Some(0o644))?;

    let reload = run_systemctl_user(&["daemon-reload"])?;
    if !reload.success {
        bail!(
            "systemctl --user daemon-reload failed: {} (in containers without systemd, run `herdall daemon --foreground`)",
            cmd_detail(&reload)
        );
    }
    let enable = run_systemctl_user(&["enable", "--now", SYSTEMD_SERVICE_NAME])?;
    if !enable.success {
        bail!(
            "systemctl --user enable --now {SYSTEMD_SERVICE_NAME} failed: {}",
            cmd_detail(&enable)
        );
    }
    let restart = run_systemctl_user(&["restart", SYSTEMD_SERVICE_NAME])?;
    if !restart.success {
        bail!(
            "systemctl --user restart {SYSTEMD_SERVICE_NAME} failed: {}",
            cmd_detail(&restart)
        );
    }
    if check_linux_linger_enabled() == Some(false) {
        let user = std::env::var("USER").unwrap_or_else(|_| "$USER".to_string());
        eprintln!(
            "[WARN] systemd user linger is disabled for {user}; daemon will stop when SSH exits. Run: sudo loginctl enable-linger {user}"
        );
    }
    if ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"]
        .iter()
        .any(|k| std::env::var_os(k).is_some_and(|v| !v.is_empty()))
    {
        // Not copied into the unit: it is world-readable and proxy URLs can hold credentials.
        eprintln!(
            "[WARN] the systemd service does not see this shell's proxy variables. If the relay is only reachable through the proxy, add them with: systemctl --user edit {SYSTEMD_SERVICE_NAME}"
        );
    }

    let sock = opts.herdall_paths.socket_path();
    let deadline = Instant::now() + READY_POLL_TIMEOUT;
    let mut uds_ready = false;
    while Instant::now() < deadline {
        if send_ping(&sock).is_ok() {
            uds_ready = true;
            break;
        }
        thread::sleep(READY_POLL_STEP);
    }
    let show = run_systemctl_user(&[
        "show",
        SYSTEMD_SERVICE_NAME,
        "--property=ActiveState,MainPID,ExecMainStatus",
    ])
    .ok()
    .map(|o| parse_systemd_show(&o.stdout))
    .unwrap_or_default();
    if !uds_ready {
        bail!(
            "systemd unit started ({SYSTEMD_SERVICE_NAME}), but daemon did not answer UDS ping within {}s; check `journalctl --user -u {SYSTEMD_SERVICE_NAME}`",
            READY_POLL_TIMEOUT.as_secs()
        );
    }
    Ok(ServiceInstallReport {
        plist_path: unit_path,
        binary_path: opts.binary_path.clone(),
        port: opts.port,
        plist_changed,
        pid: show.main_pid,
        uds_ready,
    })
}

pub fn install_service_with(
    opts: &ServiceInstallOptions,
    runner: &dyn LaunchctlRunner,
    uid: u32,
    poll_ready: bool,
) -> Result<ServiceInstallReport> {
    let plist = plist_path(&opts.home_dir);
    let xml = build_launchd_plist(&PlistSpec {
        binary_path: &opts.binary_path,
        home_dir: &opts.home_dir,
        herdall_paths: &opts.herdall_paths,
        port: opts.port,
    });
    let plist_changed = fs::read(&plist).ok().as_deref() != Some(xml.as_bytes());

    if opts.dry_run {
        return Ok(ServiceInstallReport {
            plist_path: plist,
            binary_path: opts.binary_path.clone(),
            port: opts.port,
            plist_changed,
            pid: None,
            uds_ready: false,
        });
    }

    opts.herdall_paths.ensure_dirs()?;

    let domain = gui_domain(uid);
    let target = service_target(uid);

    // If an older LaunchAgent instance is loaded, boot it out cleanly before checking daemon.lock.
    let mut booted_out = false;
    if let Ok(print_out) = runner.run(&["print", &target]) {
        if print_out.success {
            booted_out = true;
            let bootout = runner.run(&["bootout", &target])?;
            if !bootout.success && !is_not_loaded_error(&bootout) {
                bail!(
                    "failed to bootout existing LaunchAgent {target}: {}",
                    cmd_detail(&bootout)
                );
            }
            wait_until_unloaded(runner, &target);
        }
    }

    // Ensure no external/manual herdall daemon holds daemon.lock before bootstrapping launchd.
    // After a bootout, give the old launchd daemon time to finish its graceful shutdown.
    let lock_wait = if booted_out {
        SHUTDOWN_POLL_TIMEOUT
    } else {
        Duration::ZERO
    };
    match wait_for_lock_free(&opts.herdall_paths, lock_wait) {
        Ok(()) => {}
        Err(err) => {
            let pid_hint = opts
                .herdall_paths
                .read_runtime_meta()
                .ok()
                .map(|m| format!(" (pid={})", m.pid))
                .unwrap_or_default();
            bail!(
                "another herdall daemon{pid_hint} is running outside launchd and holds {}: {err}; stop it first before running `herdall service install`",
                opts.herdall_paths.lock_path().display()
            );
        }
    }

    HerdallPaths::atomic_write(&plist, xml.as_bytes(), Some(0o644))?;

    // Best-effort re-enable in case the service was previously disabled.
    let _ = runner.run(&["enable", &target]);

    let plist_str = plist
        .to_str()
        .with_context(|| format!("plist path is not valid UTF-8: {}", plist.display()))?;
    let bootstrap = runner.run(&["bootstrap", &domain, plist_str])?;
    if !bootstrap.success {
        bail!(
            "launchctl bootstrap {domain} {} failed: {}",
            plist.display(),
            cmd_detail(&bootstrap)
        );
    }

    // Best-effort kickstart (RunAtLoad starts immediately; kickstart guarantees start on edge cases).
    let _ = runner.run(&["kickstart", &target]);

    let (uds_ready, pid) = if poll_ready {
        let ready = wait_for_uds_ready(&opts.herdall_paths);
        let pid = runner
            .run(&["print", &target])
            .ok()
            .filter(|o| o.success)
            .and_then(|o| parse_launchctl_print(&o.stdout).pid);
        if !ready {
            bail!(
                "LaunchAgent bootstrapped ({target}), but herdall daemon did not answer UDS ping within {}s; check {}",
                READY_POLL_TIMEOUT.as_secs(),
                opts.herdall_paths.logs_dir().join("launchd.stderr.log").display()
            );
        }
        (true, pid)
    } else {
        let pid = runner
            .run(&["print", &target])
            .ok()
            .filter(|o| o.success)
            .and_then(|o| parse_launchctl_print(&o.stdout).pid);
        (false, pid)
    };

    Ok(ServiceInstallReport {
        plist_path: plist,
        binary_path: opts.binary_path.clone(),
        port: opts.port,
        plist_changed,
        pid,
        uds_ready,
    })
}

pub fn uninstall_service(home_dir: &Path, dry_run: bool) -> Result<ServiceUninstallReport> {
    #[cfg(target_os = "linux")]
    {
        let unit_path = systemd_unit_path(home_dir);
        let existed = unit_path.exists();
        if dry_run {
            return Ok(ServiceUninstallReport {
                plist_path: unit_path,
                unloaded: false,
                removed_plist: existed,
            });
        }
        let unloaded = run_systemctl_user(&["disable", "--now", SYSTEMD_SERVICE_NAME])
            .map(|o| o.success)
            .unwrap_or(false);
        let removed_plist = match fs::remove_file(&unit_path) {
            Ok(()) => true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => {
                return Err(e).with_context(|| format!("failed to remove {}", unit_path.display()));
            }
        };
        let _ = run_systemctl_user(&["daemon-reload"]);
        Ok(ServiceUninstallReport {
            plist_path: unit_path,
            unloaded,
            removed_plist,
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        uninstall_service_with(home_dir, &RealLaunchctl, current_uid(), dry_run)
    }
}

pub fn uninstall_service_with(
    home_dir: &Path,
    runner: &dyn LaunchctlRunner,
    uid: u32,
    dry_run: bool,
) -> Result<ServiceUninstallReport> {
    let plist = plist_path(home_dir);
    let existed = plist.exists();
    if dry_run {
        return Ok(ServiceUninstallReport {
            plist_path: plist,
            unloaded: false,
            removed_plist: existed,
        });
    }

    let target = service_target(uid);
    let bootout = runner.run(&["bootout", &target])?;
    let unloaded = if bootout.success {
        true
    } else if is_not_loaded_error(&bootout) {
        false
    } else {
        bail!(
            "launchctl bootout {target} failed: {}",
            cmd_detail(&bootout)
        );
    };

    let removed_plist = match fs::remove_file(&plist) {
        Ok(()) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => {
            return Err(e).with_context(|| format!("failed to remove {}", plist.display()));
        }
    };

    Ok(ServiceUninstallReport {
        plist_path: plist,
        unloaded,
        removed_plist,
    })
}

pub fn restart_service(home_dir: &Path, herdall_paths: &HerdallPaths) -> Result<ServiceRestartReport> {
    #[cfg(target_os = "linux")]
    {
        let unit_path = systemd_unit_path(home_dir);
        if !unit_path.is_file() {
            bail!(
                "systemd user unit not found at {}; run `herdall service install` first",
                unit_path.display()
            );
        }
        let res = run_systemctl_user(&["restart", SYSTEMD_SERVICE_NAME])?;
        if !res.success {
            bail!(
                "systemctl --user restart {SYSTEMD_SERVICE_NAME} failed: {}",
                cmd_detail(&res)
            );
        }
        let sock = herdall_paths.socket_path();
        let deadline = Instant::now() + READY_POLL_TIMEOUT;
        let mut uds_ready = false;
        while Instant::now() < deadline {
            if send_ping(&sock).is_ok() {
                uds_ready = true;
                break;
            }
            thread::sleep(READY_POLL_STEP);
        }
        let pid = run_systemctl_user(&["show", SYSTEMD_SERVICE_NAME, "--property=MainPID"])
            .ok()
            .and_then(|o| parse_systemd_show(&o.stdout).main_pid);
        if !uds_ready {
            bail!(
                "systemd unit restarted ({SYSTEMD_SERVICE_NAME}), but daemon did not answer UDS ping within {}s",
                READY_POLL_TIMEOUT.as_secs()
            );
        }
        Ok(ServiceRestartReport {
            plist_path: unit_path,
            pid,
            uds_ready,
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        restart_service_with(home_dir, herdall_paths, &RealLaunchctl, current_uid(), true)
    }
}

pub fn restart_service_with(
    home_dir: &Path,
    herdall_paths: &HerdallPaths,
    runner: &dyn LaunchctlRunner,
    uid: u32,
    poll_ready: bool,
) -> Result<ServiceRestartReport> {
    let plist = plist_path(home_dir);
    if !plist.is_file() {
        bail!(
            "LaunchAgent plist not found at {}; run `herdall service install` first",
            plist.display()
        );
    }

    let domain = gui_domain(uid);
    let target = service_target(uid);
    let is_loaded = runner
        .run(&["print", &target])
        .map(|o| o.success)
        .unwrap_or(false);
    let old_pid = if is_loaded {
        print_pid(runner, &target)
    } else {
        None
    };

    if is_loaded {
        let kick = runner.run(&["kickstart", "-k", &target])?;
        if !kick.success {
            bail!(
                "launchctl kickstart -k {target} failed: {}",
                cmd_detail(&kick)
            );
        }
    } else {
        let _ = runner.run(&["enable", &target]);
        let plist_str = plist
            .to_str()
            .with_context(|| format!("plist path is not valid UTF-8: {}", plist.display()))?;
        let boot = runner.run(&["bootstrap", &domain, plist_str])?;
        if !boot.success {
            bail!(
                "launchctl bootstrap {domain} {} failed: {}",
                plist.display(),
                cmd_detail(&boot)
            );
        }
    }

    let (uds_ready, pid) = if poll_ready {
        // Require a NEW pid (never the pre-restart process) AND a successful UDS ping.
        let sock = herdall_paths.socket_path();
        let deadline = Instant::now() + READY_POLL_TIMEOUT;
        let mut ready_pid = None;
        while Instant::now() < deadline {
            if let Some(p) = print_pid(runner, &target) {
                if Some(p) != old_pid && send_ping(&sock).is_ok() {
                    ready_pid = Some(p);
                    break;
                }
            }
            thread::sleep(READY_POLL_STEP);
        }
        let ready = ready_pid.is_some();
        let pid = ready_pid;
        if !ready {
            bail!(
                "LaunchAgent restarted ({target}), but a new herdall daemon did not answer UDS ping within {}s; check {}",
                READY_POLL_TIMEOUT.as_secs(),
                herdall_paths.logs_dir().join("launchd.stderr.log").display()
            );
        }
        (true, pid)
    } else {
        let pid = runner
            .run(&["print", &target])
            .ok()
            .filter(|o| o.success)
            .and_then(|o| parse_launchctl_print(&o.stdout).pid);
        (false, pid)
    };

    Ok(ServiceRestartReport {
        plist_path: plist,
        pid,
        uds_ready,
    })
}

pub fn service_status(home_dir: &Path, herdall_paths: &HerdallPaths) -> ServiceStatusReport {
    #[cfg(target_os = "linux")]
    {
        let unit_path = systemd_unit_path(home_dir);
        let installed = unit_path.is_file();
        let uds_reachable = send_ping(&herdall_paths.socket_path()).is_ok();
        if !installed {
            return ServiceStatusReport {
                plist_path: unit_path,
                plist_installed: false,
                loaded: false,
                running: false,
                pid: None,
                state: None,
                last_exit_code: None,
                uds_reachable,
                launchd_error: None,
            };
        }
        match run_systemctl_user(&[
            "show",
            SYSTEMD_SERVICE_NAME,
            "--property=ActiveState,MainPID,ExecMainStatus",
        ]) {
            Ok(out) if out.success => {
                let info = parse_systemd_show(&out.stdout);
                let running = info.active_state.as_deref() == Some("active") || info.main_pid.is_some();
                ServiceStatusReport {
                    plist_path: unit_path,
                    plist_installed: true,
                    loaded: true,
                    running,
                    pid: info.main_pid,
                    state: info.active_state,
                    last_exit_code: info.exec_main_status,
                    uds_reachable,
                    launchd_error: None,
                }
            }
            Ok(out) => {
                ServiceStatusReport {
                    plist_path: unit_path,
                    plist_installed: true,
                    loaded: false,
                    running: false,
                    pid: None,
                    state: None,
                    last_exit_code: None,
                    uds_reachable,
                    launchd_error: Some(cmd_detail(&out)),
                }
            }
            Err(e) => {
                ServiceStatusReport {
                    plist_path: unit_path,
                    plist_installed: true,
                    loaded: false,
                    running: false,
                    pid: None,
                    state: None,
                    last_exit_code: None,
                    uds_reachable,
                    launchd_error: Some(e.to_string()),
                }
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        service_status_with(home_dir, herdall_paths, &RealLaunchctl, current_uid(), true)
    }
}

pub fn service_status_with(
    home_dir: &Path,
    herdall_paths: &HerdallPaths,
    runner: &dyn LaunchctlRunner,
    uid: u32,
    check_uds: bool,
) -> ServiceStatusReport {
    let plist = plist_path(home_dir);
    let plist_installed = plist.is_file();
    let uds_reachable = check_uds && send_ping(&herdall_paths.socket_path()).is_ok();

    if !plist_installed {
        return ServiceStatusReport {
            plist_path: plist,
            plist_installed: false,
            loaded: false,
            running: false,
            pid: None,
            state: None,
            last_exit_code: None,
            uds_reachable,
            launchd_error: None,
        };
    }

    let target = service_target(uid);
    match runner.run(&["print", &target]) {
        Ok(out) if out.success => {
            let parsed = parse_launchctl_print(&out.stdout);
            let running = parsed.state.as_deref() == Some("running") || parsed.pid.is_some();
            ServiceStatusReport {
                plist_path: plist,
                plist_installed: true,
                loaded: true,
                running,
                pid: parsed.pid,
                state: parsed.state,
                last_exit_code: parsed.last_exit_code,
                uds_reachable,
                launchd_error: None,
            }
        }
        Ok(out) if is_not_loaded_error(&out) => ServiceStatusReport {
            plist_path: plist,
            plist_installed: true,
            loaded: false,
            running: false,
            pid: None,
            state: Some("unloaded".into()),
            last_exit_code: None,
            uds_reachable,
            launchd_error: None,
        },
        Ok(out) => ServiceStatusReport {
            plist_path: plist,
            plist_installed: true,
            loaded: false,
            running: false,
            pid: None,
            state: None,
            last_exit_code: None,
            uds_reachable,
            launchd_error: Some(cmd_detail(&out)),
        },
        Err(e) => ServiceStatusReport {
            plist_path: plist,
            plist_installed: true,
            loaded: false,
            running: false,
            pid: None,
            state: None,
            last_exit_code: None,
            uds_reachable,
            launchd_error: Some(e.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::os::unix::fs::PermissionsExt;
    use tempfile::TempDir;

    struct MockLaunchctl {
        calls: RefCell<Vec<Vec<String>>>,
        loaded: RefCell<bool>,
        pid: u32,
    }

    impl MockLaunchctl {
        fn new(initially_loaded: bool, pid: u32) -> Self {
            Self {
                calls: RefCell::new(Vec::new()),
                loaded: RefCell::new(initially_loaded),
                pid,
            }
        }

        fn recorded(&self) -> Vec<Vec<String>> {
            self.calls.borrow().clone()
        }
    }

    impl LaunchctlRunner for MockLaunchctl {
        fn run(&self, args: &[&str]) -> Result<CmdOutput> {
            self.calls
                .borrow_mut()
                .push(args.iter().map(|s| (*s).to_string()).collect());
            match args.first().copied() {
                Some("print") => {
                    if *self.loaded.borrow() {
                        Ok(CmdOutput {
                            success: true,
                            code: Some(0),
                            stdout: format!(
                                "gui/501/dev.herdall.daemon = {{\n\tstate = running\n\tpid = {}\n\tlast exit code = 0\n}}\n",
                                self.pid
                            ),
                            stderr: String::new(),
                        })
                    } else {
                        Ok(CmdOutput {
                            success: false,
                            code: Some(113),
                            stdout: String::new(),
                            stderr: "Could not find service \"dev.herdall.daemon\" in domain for user gui: 501".into(),
                        })
                    }
                }
                Some("bootout") => {
                    let was = *self.loaded.borrow();
                    *self.loaded.borrow_mut() = false;
                    if was {
                        Ok(CmdOutput {
                            success: true,
                            code: Some(0),
                            stdout: String::new(),
                            stderr: String::new(),
                        })
                    } else {
                        Ok(CmdOutput {
                            success: false,
                            code: Some(3),
                            stdout: String::new(),
                            stderr: "Boot-out failed: 3: No such process".into(),
                        })
                    }
                }
                Some("bootstrap") => {
                    *self.loaded.borrow_mut() = true;
                    Ok(CmdOutput {
                        success: true,
                        code: Some(0),
                        stdout: String::new(),
                        stderr: String::new(),
                    })
                }
                Some("enable") | Some("kickstart") => Ok(CmdOutput {
                    success: true,
                    code: Some(0),
                    stdout: String::new(),
                    stderr: String::new(),
                }),
                _ => bail!("unexpected mock launchctl args: {args:?}"),
            }
        }
    }

    #[test]
    fn xml_escape_and_plist_generation_passes_plutil_lint() {
        assert_eq!(
            xml_escape(r#"a&b<c>"d"'e'"#),
            "a&amp;b&lt;c&gt;&quot;d&quot;&apos;e&apos;"
        );

        let tmp = TempDir::new().unwrap();
        let home = tmp.path().join("User & <One>");
        let paths = HerdallPaths::from_root(home.join(".herdall"));
        let bin = paths.installed_binary_path();
        let xml = build_launchd_plist(&PlistSpec {
            binary_path: &bin,
            home_dir: &home,
            herdall_paths: &paths,
            port: 7337,
        });

        assert!(xml.contains("<string>dev.herdall.daemon</string>"));
        assert!(xml.contains("<key>RunAtLoad</key>\n  <true/>"));
        assert!(xml.contains("<key>KeepAlive</key>\n  <true/>"));
        assert!(xml.contains("<key>ThrottleInterval</key>\n  <integer>5</integer>"));
        assert!(xml.contains("<key>ExitTimeOut</key>\n  <integer>10</integer>"));
        assert!(xml.contains("User &amp; &lt;One&gt;"));
        assert!(xml.contains("HERDALL_HOME"));

        let plist_file = tmp.path().join("test.plist");
        fs::write(&plist_file, &xml).unwrap();

        #[cfg(target_os = "macos")]
        {
            let status = Command::new("/usr/bin/plutil")
                .args(["-lint", plist_file.to_str().unwrap()])
                .status()
                .expect("run /usr/bin/plutil");
            assert!(status.success(), "plutil -lint rejected generated plist");
        }
    }

    #[test]
    fn parse_launchctl_print_extracts_state_pid_and_exit_code() {
        let sample = r#"
gui/501/dev.herdall.daemon = {
    active count = 1
    path = /Users/test/Library/LaunchAgents/dev.herdall.daemon.plist
    state = running
    program = /Users/test/.herdall/bin/herdall
    pid = 42424
    last exit code = (never exited)
}
"#;
        let info = parse_launchctl_print(sample);
        assert_eq!(info.state.as_deref(), Some("running"));
        assert_eq!(info.pid, Some(42424));
        assert_eq!(info.last_exit_code.as_deref(), Some("(never exited)"));
    }

    #[test]
    fn install_dry_run_reinstall_lock_conflict_restart_and_uninstall() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path().to_path_buf();
        let paths = HerdallPaths::from_root(home.join(".herdall"));
        let bin = paths.installed_binary_path();

        // 1. Dry-run writes nothing and invokes no launchctl commands
        let dry_runner = MockLaunchctl::new(false, 9001);
        let dry_opts = ServiceInstallOptions {
            home_dir: home.clone(),
            herdall_paths: paths.clone(),
            binary_path: bin.clone(),
            port: 7337,
            dry_run: true,
        };
        let dry_rep = install_service_with(&dry_opts, &dry_runner, 501, false).unwrap();
        assert!(dry_rep.plist_changed);
        assert!(!dry_rep.plist_path.exists());
        assert!(dry_runner.recorded().is_empty());

        // 2. Lock conflict (manual daemon holding daemon.lock) must reject BEFORE bootstrap
        let held_lock = paths.acquire_daemon_lock().unwrap();
        let conflict_runner = MockLaunchctl::new(false, 9002);
        let real_opts = ServiceInstallOptions {
            dry_run: false,
            ..dry_opts.clone()
        };
        let err = install_service_with(&real_opts, &conflict_runner, 501, false).unwrap_err();
        assert!(err.to_string().contains("outside launchd"));
        assert!(!plist_path(&home).exists());
        assert!(conflict_runner
            .recorded()
            .iter()
            .all(|cmd| cmd[0] != "bootstrap"));
        drop(held_lock);

        // 3. Clean first install writes 0644 plist and runs enable + bootstrap + kickstart
        let runner = MockLaunchctl::new(false, 9003);
        let rep = install_service_with(&real_opts, &runner, 501, false).unwrap();
        assert!(rep.plist_changed);
        assert_eq!(rep.pid, Some(9003));
        assert!(rep.plist_path.is_file());
        let mode = fs::metadata(&rep.plist_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o644);
        let calls1 = runner.recorded();
        let ops: Vec<&str> = calls1.iter().map(|c| c[0].as_str()).collect();
        assert!(ops.contains(&"enable"));
        assert!(ops.contains(&"bootstrap"));
        assert!(ops.contains(&"kickstart"));

        // 4. Reinstall while loaded runs bootout before bootstrap and sees plist_changed == false
        let rep2 = install_service_with(&real_opts, &runner, 501, false).unwrap();
        assert!(!rep2.plist_changed);
        let calls2 = runner.recorded();
        let ops2: Vec<&str> = calls2.iter().map(|c| c[0].as_str()).collect();
        assert!(ops2.contains(&"bootout"));

        // 5. Status reports loaded + running + pid
        let st = service_status_with(&home, &paths, &runner, 501, false);
        assert!(st.plist_installed);
        assert!(st.loaded);
        assert!(st.running);
        assert_eq!(st.pid, Some(9003));

        // 6. Restart uses `kickstart -k` when loaded, and `bootstrap` when unloaded
        let restart_loaded = restart_service_with(&home, &paths, &runner, 501, false).unwrap();
        assert_eq!(restart_loaded.pid, Some(9003));
        assert!(runner
            .recorded()
            .iter()
            .any(|c| c.len() >= 2 && c[0] == "kickstart" && c[1] == "-k"));

        let unloaded_runner = MockLaunchctl::new(false, 9004);
        let restart_unloaded =
            restart_service_with(&home, &paths, &unloaded_runner, 501, false).unwrap();
        assert_eq!(restart_unloaded.pid, Some(9004));
        assert!(unloaded_runner
            .recorded()
            .iter()
            .any(|c| c[0] == "bootstrap"));

        // 7. Uninstall boots out and removes plist cleanly (idempotent on second call)
        let u1 = uninstall_service_with(&home, &runner, 501, false).unwrap();
        assert!(u1.unloaded);
        assert!(u1.removed_plist);
        assert!(!plist_path(&home).exists());

        let u2 = uninstall_service_with(&home, &runner, 501, false).unwrap();
        assert!(!u2.unloaded);
        assert!(!u2.removed_plist);
    }

    #[test]
    fn systemd_unit_generation_and_show_parser() {
        let home = PathBuf::from("/home/ubuntu");
        let paths = HerdallPaths::from_root(home.join(".herdall"));
        let bin = home.join(".herdall/bin/herdall");
        let unit = build_systemd_unit(&PlistSpec {
            binary_path: &bin,
            home_dir: &home,
            herdall_paths: &paths,
            port: 7337,
        });
        assert!(unit.contains("After=network-online.target"));
        assert!(unit.contains("KillMode=process"));
        assert!(unit.contains("ExecStart=\"/home/ubuntu/.herdall/bin/herdall\" daemon --port 7337"));
        assert!(unit.contains("Environment=\"PATH="));
        assert!(unit.contains("WantedBy=default.target"));

        let parsed = parse_systemd_show(
            "LoadState=loaded\nActiveState=active\nMainPID=4242\nExecMainStatus=0\n",
        );
        assert_eq!(parsed.active_state.as_deref(), Some("active"));
        assert_eq!(parsed.main_pid, Some(4242));
        assert_eq!(parsed.exec_main_status.as_deref(), Some("0"));

        let stopped = parse_systemd_show(
            "LoadState=loaded\nActiveState=failed\nMainPID=0\nExecMainStatus=1\n",
        );
        assert_eq!(stopped.active_state.as_deref(), Some("failed"));
        assert_eq!(stopped.main_pid, None);
        assert_eq!(stopped.exec_main_status.as_deref(), Some("1"));
    }
}
