//! Claude Code version awareness for hook registration.
//!
//! A single hook event key that a Claude Code build does not know silently disables **every**
//! hook in that `settings.json` on Claude Code <= 2.1.83 (measured against 2.0.0, 2.1.0 and 2.1.83),
//! including the user's own hooks. Newer builds (>= 2.1.100) only skip the unknown key with a
//! stderr warning. Herdall therefore writes a versioned event only when the installed Claude Code
//! is known to accept it, and falls back to a baseline accepted by every supported build.
//!
//! The version comes from two sources, highest wins, persisted to `~/.herdall/claude_version`:
//! 1. `claude --version` probed at install/sync time and at daemon start (bounded, never on a hook path);
//! 2. the `version` field of Claude Code's `statusLine` JSON, observed by the daemon.

use crate::gate::GateConfig;
use crate::hooks::{
    claude_config_path, install_hooks, is_herdall_agent_handler, read_json_object_or_empty,
    HookActionOptions,
};
use crate::paths::HerdallPaths;
use crate::protocol::AgentKind;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClaudeVersion(pub u32, pub u32, pub u32);

impl ClaudeVersion {
    /// Parses `"2.1.351"`, `"2.1.351 (Claude Code)"` or `"v2.1.351"`; rejects anything else.
    pub fn parse(raw: &str) -> Option<Self> {
        let token = raw.split_whitespace().next()?.trim_start_matches('v');
        let mut parts = token.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch_raw = parts.next()?;
        let patch_digits: String = patch_raw.chars().take_while(|c| c.is_ascii_digit()).collect();
        let patch = patch_digits.parse().ok()?;
        Some(Self(major, minor, patch))
    }
}

impl std::fmt::Display for ClaudeVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Hook events Herdall registers only from a minimum Claude Code version (measured in Phase 0
/// by bisecting npm releases against a local fake API). Every other Herdall Claude event is
/// accepted by Claude Code 2.1.0 and forms the baseline.
pub const CLAUDE_VERSIONED_EVENTS: &[(&str, ClaudeVersion)] = &[
    ("TaskCreated", ClaudeVersion(2, 1, 84)),
    ("TaskCompleted", ClaudeVersion(2, 1, 84)),
    // Sent instead of `Stop` when a turn ends on an API error (429 -> `rate_limit`).
    ("StopFailure", ClaudeVersion(2, 1, 78)),
    // Sent instead of `Stop` when a turn is interrupted (Esc / Ctrl+C / stop request).
    ("Interrupt", ClaudeVersion(2, 1, 335)),
];

/// True when Herdall may write `event` for the given (possibly unknown) Claude Code version.
pub fn claude_event_supported(event: &str, version: Option<ClaudeVersion>) -> bool {
    match CLAUDE_VERSIONED_EVENTS.iter().find(|(e, _)| *e == event) {
        None => true,
        Some((_, min)) => version.is_some_and(|v| v >= *min),
    }
}

fn versioned_event_set(version: Option<ClaudeVersion>) -> Vec<&'static str> {
    CLAUDE_VERSIONED_EVENTS
        .iter()
        .filter(|(e, _)| claude_event_supported(e, version))
        .map(|(e, _)| *e)
        .collect()
}

pub fn stored_version_path(paths: &HerdallPaths) -> PathBuf {
    paths.root.join("claude_version")
}

pub fn load_stored_version(paths: &HerdallPaths) -> Option<ClaudeVersion> {
    let raw = fs::read_to_string(stored_version_path(paths)).ok()?;
    ClaudeVersion::parse(raw.trim())
}

/// Persists `version` when it is newer than the stored one. Returns the previous value and
/// whether anything was written.
pub fn store_if_newer(
    paths: &HerdallPaths,
    version: ClaudeVersion,
) -> anyhow::Result<(Option<ClaudeVersion>, bool)> {
    let previous = load_stored_version(paths);
    if previous.is_some_and(|p| p >= version) {
        return Ok((previous, false));
    }
    paths.ensure_dirs()?;
    HerdallPaths::atomic_write(
        &stored_version_path(paths),
        format!("{version}\n").as_bytes(),
        Some(0o600),
    )?;
    Ok((previous, true))
}

const PROBE_TIMEOUT: Duration = Duration::from_secs(2);

fn probe_candidates(home: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    // LaunchAgent / systemd daemons run with a minimal PATH, so the well-known install
    // locations come first; PATH entries follow for terminal-run CLI commands.
    for rel in [".local/bin/claude", ".claude/local/claude", ".npm-global/bin/claude", ".bun/bin/claude"] {
        out.push(home.join(rel));
    }
    for abs in ["/opt/homebrew/bin/claude", "/usr/local/bin/claude", "/usr/bin/claude"] {
        out.push(PathBuf::from(abs));
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            out.push(dir.join("claude"));
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| seen.insert(p.clone()) && p.is_file());
    out
}

/// Runs `<bin> --version` with a hard timeout. Never inherits stdin; the child is killed on timeout.
fn run_version(bin: &Path) -> Option<ClaudeVersion> {
    run_version_output(bin)?.lines().find_map(ClaudeVersion::parse)
}

/// The stdout of `<bin> --version`, bounded by `PROBE_TIMEOUT` (the child is killed on timeout;
/// stdin and stderr are closed). Shared with `herdall doctor`'s agent version probes.
pub(crate) fn run_version_output(bin: &Path) -> Option<String> {
    let mut child = Command::new(bin)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
        .env("DISABLE_AUTOUPDATER", "1")
        .spawn()
        .ok()?;
    let deadline = Instant::now() + PROBE_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(25)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let out = child.wait_with_output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Probes installed Claude Code binaries and returns the highest version found.
pub fn probe_installed_version(home: &Path) -> Option<ClaudeVersion> {
    probe_candidates(home).iter().filter_map(|b| run_version(b)).max()
}

/// Probes the CLI and persists the result. Safe to call from blocking contexts only.
pub fn detect_and_store(home: &Path, paths: &HerdallPaths) -> Option<ClaudeVersion> {
    if let Some(v) = probe_installed_version(home) {
        let _ = store_if_newer(paths, v);
    }
    load_stored_version(paths)
}

pub fn claude_hooks_installed(home: &Path) -> bool {
    let path = claude_config_path(home);
    let Ok(root) = read_json_object_or_empty(&path) else {
        return false;
    };
    let Some(hooks) = root.get("hooks").and_then(Value::as_object) else {
        return false;
    };
    hooks.values().filter_map(Value::as_array).any(|groups| {
        groups.iter().any(|g| {
            g.get("hooks")
                .and_then(Value::as_array)
                .is_some_and(|hs| hs.iter().any(|h| is_herdall_agent_handler(h, AgentKind::Claude)))
        })
    })
}

/// Smallest `timeout` (seconds) among Herdall's Claude gate handlers (`herdall gate --agent
/// claude`, i.e. `PermissionRequest`/`Elicitation`) in `~/.claude/settings.json`. `None` when no
/// gate handler is installed. A handler without a numeric timeout counts as 0: Herdall always
/// writes one, so a missing value means the entry is not ours to trust.
pub fn installed_claude_gate_timeout_sec(home: &Path) -> Option<u64> {
    let root = read_json_object_or_empty(&claude_config_path(home)).ok()?;
    let hooks = root.get("hooks").and_then(Value::as_object)?;
    let gate_needle = format!("gate --agent {}", AgentKind::Claude.as_str());
    hooks
        .values()
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(|g| g.get("hooks").and_then(Value::as_array))
        .flatten()
        .filter(|h| {
            h.get("command")
                .and_then(Value::as_str)
                .is_some_and(|c| c.contains(&gate_needle))
        })
        .map(|h| h.get("timeout").and_then(Value::as_u64).unwrap_or(0))
        .min()
}

/// Whether the installed Claude gate hooks outlive a fully extended lease. A renewable lease is
/// only granted when this holds: an older install (hook timeout `clamped + 15`, 75 s by default)
/// would be killed by Claude long before an extended deadline.
pub fn claude_gate_lease_ready(home: &Path) -> bool {
    let required = GateConfig::default().lease_hook_timeout_sec();
    installed_claude_gate_timeout_sec(home).is_some_and(|t| t >= required)
}

/// Re-writes the Claude hooks when a gate handler is installed with a timeout shorter than the
/// lease needs (an install from before the renewable lease; upgrades only swap the binary).
/// Returns true when hooks were re-synced.
pub fn resync_if_gate_lease_stale(home: &Path, paths: &HerdallPaths) -> bool {
    match installed_claude_gate_timeout_sec(home) {
        Some(t) if t < GateConfig::default().lease_hook_timeout_sec() => {
            reinstall_claude_hooks(home, paths)
        }
        _ => false,
    }
}

/// Records a newly observed version and, when it changes which versioned events Herdall may
/// register, re-writes the Claude hooks once. Returns true when hooks were re-synced.
pub fn observe_and_resync(home: &Path, paths: &HerdallPaths, observed: ClaudeVersion) -> bool {
    let Ok((previous, wrote)) = store_if_newer(paths, observed) else {
        return false;
    };
    if !wrote || versioned_event_set(previous) == versioned_event_set(Some(observed)) {
        return false;
    }
    reinstall_claude_hooks(home, paths)
}

/// Re-runs `install_hooks` for Claude only, and only when Herdall's Claude hooks are already
/// installed and the installed binary exists.
fn reinstall_claude_hooks(home: &Path, paths: &HerdallPaths) -> bool {
    if !claude_hooks_installed(home) {
        return false;
    }
    let bin = paths.installed_binary_path();
    if !bin.is_file() {
        return false;
    }
    install_hooks(&HookActionOptions {
        home_dir: home.to_path_buf(),
        herdall_paths: paths.clone(),
        binary_path: bin,
        agents: vec![AgentKind::Claude],
        dry_run: false,
        may_write_documents: false,
    })
    .is_ok()
}

/// In-memory de-duplication for statusLine-observed versions so the daemon only does
/// filesystem work when a new, higher version first appears.
#[derive(Default)]
pub struct ClaudeVersionWatcher {
    last_seen: Mutex<Option<ClaudeVersion>>,
}

impl ClaudeVersionWatcher {
    pub fn new(initial: Option<ClaudeVersion>) -> Self {
        Self {
            last_seen: Mutex::new(initial),
        }
    }

    /// Returns the parsed version when it is higher than anything seen before.
    pub fn note(&self, raw: &str) -> Option<ClaudeVersion> {
        let v = ClaudeVersion::parse(raw)?;
        let mut guard = self.last_seen.lock().ok()?;
        if guard.is_some_and(|seen| seen >= v) {
            return None;
        }
        *guard = Some(v);
        Some(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn parses_claude_version_strings() {
        assert_eq!(ClaudeVersion::parse("2.1.351 (Claude Code)"), Some(ClaudeVersion(2, 1, 351)));
        assert_eq!(ClaudeVersion::parse("2.1.84"), Some(ClaudeVersion(2, 1, 84)));
        assert_eq!(ClaudeVersion::parse("v2.0.0"), Some(ClaudeVersion(2, 0, 0)));
        assert_eq!(ClaudeVersion::parse("2.1.100-beta.1"), Some(ClaudeVersion(2, 1, 100)));
        assert_eq!(ClaudeVersion::parse("Claude Code"), None);
        assert_eq!(ClaudeVersion::parse(""), None);
        assert!(ClaudeVersion(2, 1, 84) > ClaudeVersion(2, 1, 83));
        assert!(ClaudeVersion(2, 1, 100) > ClaudeVersion(2, 1, 99));
    }

    #[test]
    fn versioned_events_require_a_known_new_enough_version() {
        assert!(!claude_event_supported("TaskCreated", None));
        assert!(!claude_event_supported("TaskCreated", Some(ClaudeVersion(2, 1, 83))));
        assert!(claude_event_supported("TaskCreated", Some(ClaudeVersion(2, 1, 84))));
        assert!(claude_event_supported("TaskCompleted", Some(ClaudeVersion(2, 1, 351))));
        // StopFailure (2.1.78) predates Interrupt (2.1.335): 2.1.334 gets one, not the other.
        assert!(!claude_event_supported("StopFailure", Some(ClaudeVersion(2, 1, 77))));
        assert!(claude_event_supported("StopFailure", Some(ClaudeVersion(2, 1, 78))));
        assert!(claude_event_supported("StopFailure", Some(ClaudeVersion(2, 1, 334))));
        assert!(!claude_event_supported("Interrupt", Some(ClaudeVersion(2, 1, 334))));
        assert!(claude_event_supported("Interrupt", Some(ClaudeVersion(2, 1, 335))));
        assert!(!claude_event_supported("Interrupt", None));
        // Baseline events are always allowed, even with an unknown version.
        assert!(claude_event_supported("Stop", None));
        assert!(claude_event_supported("PermissionRequest", None));
    }

    #[test]
    fn store_if_newer_only_moves_forward_with_owner_only_mode() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        assert_eq!(load_stored_version(&paths), None);
        assert_eq!(store_if_newer(&paths, ClaudeVersion(2, 1, 84)).unwrap(), (None, true));
        assert_eq!(
            store_if_newer(&paths, ClaudeVersion(2, 1, 50)).unwrap(),
            (Some(ClaudeVersion(2, 1, 84)), false)
        );
        assert_eq!(load_stored_version(&paths), Some(ClaudeVersion(2, 1, 84)));
        let mode = fs::metadata(stored_version_path(&paths)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn observing_a_newer_version_resyncs_installed_claude_hooks_once() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let paths = HerdallPaths::from_root(home.join(".herdall"));
        fs::create_dir_all(home.join(".claude")).unwrap();
        fs::create_dir_all(paths.bin_dir()).unwrap();
        fs::write(paths.installed_binary_path(), b"#!/bin/sh\n").unwrap();
        let settings = home.join(".claude/settings.json");
        let read = || -> Value { serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap() };

        // Not installed yet: observing a version stores it but never writes Claude settings.
        assert!(!observe_and_resync(&home, &paths, ClaudeVersion(2, 1, 50)));
        assert!(!settings.exists());

        // Install at the stored 2.1.50: baseline only.
        install_hooks(&HookActionOptions {
            home_dir: home.clone(),
            herdall_paths: paths.clone(),
            binary_path: paths.installed_binary_path(),
            agents: vec![AgentKind::Claude],
            dry_run: false,
            may_write_documents: false,
        })
        .unwrap();
        assert!(claude_hooks_installed(&home));
        assert!(read()["hooks"].get("TaskCreated").is_none());

        // Crossing 2.1.84 re-syncs once and adds the versioned events.
        assert!(observe_and_resync(&home, &paths, ClaudeVersion(2, 1, 351)));
        assert!(read()["hooks"]["TaskCreated"].is_array());
        // Same or older versions are no-ops.
        assert!(!observe_and_resync(&home, &paths, ClaudeVersion(2, 1, 351)));
        assert!(!observe_and_resync(&home, &paths, ClaudeVersion(2, 1, 90)));
    }

    #[test]
    fn startup_resync_lifts_a_pre_lease_gate_hook_timeout_and_only_then_grants_the_lease() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let paths = HerdallPaths::from_root(home.join(".herdall"));
        fs::create_dir_all(home.join(".claude")).unwrap();
        fs::create_dir_all(paths.bin_dir()).unwrap();
        fs::write(paths.installed_binary_path(), b"#!/bin/sh\n").unwrap();
        let settings = home.join(".claude/settings.json");
        let install = || {
            install_hooks(&HookActionOptions {
                home_dir: home.clone(),
                herdall_paths: paths.clone(),
                binary_path: paths.installed_binary_path(),
                agents: vec![AgentKind::Claude],
                dry_run: false,
                may_write_documents: false,
            })
            .unwrap();
        };

        // Gate disabled: no gate handler, so nothing to lease and nothing to re-sync.
        install();
        assert_eq!(installed_claude_gate_timeout_sec(&home), None);
        assert!(!claude_gate_lease_ready(&home));
        assert!(!resync_if_gate_lease_stale(&home, &paths));

        // Gate enabled, hooks written by the current installer: lease-ready, no re-sync.
        let cfg = GateConfig {
            enabled: true,
            ..GateConfig::default()
        };
        crate::gate::save_gate_config(&paths, &cfg).unwrap();
        install();
        assert_eq!(installed_claude_gate_timeout_sec(&home), Some(cfg.lease_hook_timeout_sec()));
        assert!(claude_gate_lease_ready(&home));
        assert!(!resync_if_gate_lease_stale(&home, &paths));

        // An upgraded install still carrying the pre-lease `clamped + 15` timeout on its gate
        // handlers (only the binary was swapped): not lease-ready until the startup re-sync.
        let stale = cfg.hook_timeout_sec();
        let text = fs::read_to_string(&settings).unwrap();
        let mut root: Value = serde_json::from_str(&text).unwrap();
        for event in ["PermissionRequest", "Elicitation"] {
            for group in root["hooks"][event].as_array_mut().unwrap() {
                for h in group["hooks"].as_array_mut().unwrap() {
                    if h["command"].as_str().unwrap().contains("gate --agent claude") {
                        h["timeout"] = Value::from(stale);
                    }
                }
            }
        }
        fs::write(&settings, serde_json::to_vec(&root).unwrap()).unwrap();
        assert_eq!(installed_claude_gate_timeout_sec(&home), Some(stale));
        assert!(!claude_gate_lease_ready(&home));
        assert!(resync_if_gate_lease_stale(&home, &paths));
        assert_eq!(installed_claude_gate_timeout_sec(&home), Some(cfg.lease_hook_timeout_sec()));
        assert!(claude_gate_lease_ready(&home));
        assert!(!resync_if_gate_lease_stale(&home, &paths));
    }

    #[test]
    fn watcher_reports_only_strictly_newer_versions() {
        let w = ClaudeVersionWatcher::new(Some(ClaudeVersion(2, 1, 300)));
        assert_eq!(w.note("2.1.299"), None);
        assert_eq!(w.note("2.1.300"), None);
        assert_eq!(w.note("garbage"), None);
        assert_eq!(w.note("2.1.351"), Some(ClaudeVersion(2, 1, 351)));
        assert_eq!(w.note("2.1.351"), None);
    }
}
