use crate::apns::load_apns_config;
use crate::bridge::load_bridge_config;
use crate::cli::{api_base, local_http_client};
use crate::emit::send_ping;
use crate::hooks::claude_version::ClaudeVersion;
use crate::hooks::{
    check_antigravity_statusline_status, check_claude_statusline_status, check_hooks, HookStatus,
};
use crate::paths::HerdallPaths;
use crate::protocol::{AgentKind, HealthResponse};
use crate::relay::{load_relay_config_raw, RelayStatusResponse};
use crate::service::service_status;
use crate::store::SqliteStore;
use anyhow::Result;
use serde_json::Value;
use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub async fn run_doctor(home_dir: &Path, paths: &HerdallPaths, port: u16) -> Result<i32> {
    let mut failures = 0;
    let cli_version = env!("CARGO_PKG_VERSION");

    let bin = paths.installed_binary_path();
    if bin.is_file() {
        println!("[OK]   stable binary: {}", bin.display());
    } else {
        println!(
            "[INFO] stable binary not copied to {} (using current exe or `cargo install`)",
            bin.display()
        );
    }

    let token_res = paths.read_token();
    match &token_res {
        Ok(_) => println!("[OK]   auth token: {}", paths.token_path().display()),
        Err(e) => {
            println!("[FAIL] auth token missing: {e}");
            failures += 1;
        }
    }

    let sock = paths.socket_path();
    let ping_res = tokio::task::spawn_blocking(move || send_ping(&sock)).await?;
    match ping_res {
        Ok(()) => println!("[OK]   UDS ping: {}", paths.socket_path().display()),
        Err(e) => {
            println!(
                "[FAIL] UDS ping failed ({}): {e}",
                paths.socket_path().display()
            );
            failures += 1;
        }
    }

    if let Ok(token) = token_res {
        let base = api_base(port);
        let url = format!("{base}/v1/health");
        let client = local_http_client()?;
        match client.get(&url).bearer_auth(&token).send().await {
            Ok(resp) if resp.status().is_success() => match resp.json::<HealthResponse>().await {
                Ok(h) => {
                    println!(
                        "[OK]   HTTP health: v{} epoch={} uptime={}s active_sessions={} sse_clients={}",
                        h.version, h.daemon_epoch, h.uptime_sec, h.active_sessions, h.sse_clients
                    );
                    if h.version != cli_version {
                        println!(
                            "[WARN] version mismatch: CLI v{cli_version} vs daemon v{}",
                            h.version
                        );
                    }
                    if h.ingest_diagnostics.is_empty() {
                        println!("[INFO] ingest diagnostics: no hooks observed yet since daemon start");
                    } else {
                        for (agent, diag) in &h.ingest_diagnostics {
                            let status_tag = if diag.dropped_count > 0 {
                                "[WARN]"
                            } else {
                                "[OK]  "
                            };
                            println!(
                                "{status_tag} ingest ({:<11}): accepted={} dropped={}{}{}",
                                agent.as_str(),
                                diag.accepted_count,
                                diag.dropped_count,
                                diag.last_drop_reason
                                    .as_deref()
                                    .map(|r| format!(" last_drop=\"{r}\""))
                                    .unwrap_or_default(),
                                diag.last_dropped_shape
                                    .as_ref()
                                    .map(|s| format!(" shape={s:?}"))
                                    .unwrap_or_default(),
                            );
                        }
                    }
                }
                Err(e) => {
                    println!("[FAIL] HTTP health returned invalid JSON ({url}): {e}");
                    failures += 1;
                }
            },
            Ok(resp) => {
                println!("[FAIL] HTTP health returned status {}", resp.status());
                failures += 1;
            }
            Err(e) => {
                println!("[FAIL] HTTP health unreachable ({base}): {e}");
                failures += 1;
            }
        }
    }

    let svc = service_status(home_dir, paths);
    #[cfg(target_os = "linux")]
    let svc_mgr = "systemd";
    #[cfg(not(target_os = "linux"))]
    let svc_mgr = "launchd";
    if !svc.plist_installed {
        println!(
            "[INFO] service ({svc_mgr}): not installed ({})",
            svc.plist_path.display()
        );
    } else if svc.running {
        let pid_str = svc
            .pid
            .map(|p| p.to_string())
            .unwrap_or_else(|| "unknown".into());
        println!(
            "[OK]   service ({svc_mgr}): loaded pid={pid_str} ({})",
            svc.plist_path.display()
        );
    } else {
        let state = svc.state.as_deref().unwrap_or("unknown");
        let detail = svc
            .launchd_error
            .as_deref()
            .or(svc.last_exit_code.as_deref())
            .unwrap_or("not running");
        println!(
            "[WARN] service ({svc_mgr}): unit exists but job is not running (state={state} detail={detail})"
        );
    }

    match load_bridge_config(paths) {
        Ok(cfg) if cfg.enabled => {
            let meta = paths.read_runtime_meta().ok();
            let active_devices = SqliteStore::open_reader(&paths.db_path())
                .ok()
                .and_then(|r| r.list_paired_devices().ok())
                .map(|list| list.into_iter().filter(|d| d.revoked_at_ms.is_none()).count())
                .unwrap_or(0);
            if let Some(m) = meta.filter(|m| m.tls_port.is_some()) {
                let fp = m.tls_fingerprint.as_deref().unwrap_or("?");
                let short_fp = &fp[..fp.len().min(12)];
                println!(
                    "[OK]   bridge (TLS)   : listening on :{} fp={short_fp}… active_devices={active_devices}",
                    m.tls_port.unwrap()
                );
            } else {
                println!(
                    "[WARN] bridge (TLS)   : enabled in bridge.json (:{}) but daemon is not listening (restart daemon)",
                    cfg.tls_port
                );
            }
        }
        Ok(_) => {
            println!("[INFO] bridge (TLS)   : disabled (loopback-only; run `herdall bridge enable`)");
        }
        Err(e) => {
            println!("[WARN] bridge (TLS)   : invalid bridge.json ({e})");
        }
    }

    match load_apns_config(paths) {
        Ok(Some(cfg)) if cfg.enabled => {
            let key_ok = cfg.key_path.is_file();
            let reg_devices = SqliteStore::open_reader(&paths.db_path())
                .ok()
                .and_then(|r| r.list_active_ios_push_tokens().ok())
                .map(|v| v.len())
                .unwrap_or(0);
            if key_ok {
                println!(
                    "[OK]   APNs push      : enabled team={} key={} bundle={} registered_ios={}",
                    cfg.team_id, cfg.key_id, cfg.bundle_id, reg_devices
                );
            } else {
                println!(
                    "[WARN] APNs push      : configured (key={}) but .p8 file missing at {}",
                    cfg.key_id,
                    cfg.key_path.display()
                );
            }
        }
        Ok(Some(_)) => {
            println!("[INFO] APNs push      : disabled in apns/config.json");
        }
        Ok(None) => {
            println!("[INFO] APNs push      : not configured (optional; run `herdall apns configure`)");
        }
        Err(e) => {
            println!("[WARN] APNs push      : invalid apns/config.json ({e})");
        }
    }

    let relay_live = if let Ok(token) = paths.read_token() {
        let base = api_base(port);
        if let Ok(client) = local_http_client() {
            match client
                .get(format!("{base}/v1/admin/relay"))
                .bearer_auth(&token)
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    resp.json::<RelayStatusResponse>().await.ok()
                }
                _ => None,
            }
        } else {
            None
        }
    } else {
        None
    };

    if let Some(st) = relay_live {
        if !st.enabled {
            println!("[INFO] E2EE relay     : disabled (LAN / Tailscale only)");
        } else if st.connected {
            println!(
                "[OK]   E2EE relay     : connected url={} clients={} privacy={}",
                st.url, st.remote_clients, st.push_privacy_mode
            );
        } else {
            println!(
                "[WARN] E2EE relay     : enabled ({}) but currently disconnected",
                st.url
            );
        }
    } else {
        match load_relay_config_raw(paths) {
            Ok(Some(cfg)) if cfg.enabled => {
                println!(
                    "[INFO] E2EE relay     : enabled in relay.json ({}, daemon offline)",
                    cfg.normalized_url()
                );
            }
            Ok(Some(_)) => {
                println!("[INFO] E2EE relay     : disabled in relay.json");
            }
            Ok(None) => {
                println!("[INFO] E2EE relay     : will initialize on first daemon start");
            }
            Err(e) => {
                println!("[WARN] E2EE relay     : invalid relay.json ({e})");
            }
        }
    }

    agent_section(home_dir, paths, &mut std::io::stdout().lock())?;

    Ok(if failures == 0 { 0 } else { 1 })
}

/// Agent versions `doctor` compares against, probed only inside `doctor` (bounded, never stored,
/// never a resync trigger: there is no persisted agent version store beyond Claude's).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AgentVersions {
    pub codex: Option<ClaudeVersion>,
    pub gemini: Option<ClaudeVersion>,
}

/// Codex hooks were behind `[features] codex_hooks` (default off) through 0.123.
const CODEX_HOOKS_DEFAULT_ON: ClaudeVersion = ClaudeVersion(0, 124, 0);
/// Codex 0.129+ runs a new or changed hook only after the user trusts it in `/hooks`.
const CODEX_HOOK_TRUST: ClaudeVersion = ClaudeVersion(0, 129, 0);
/// Gemini hooks are off by default before 0.24 (`tools.enableHooks`).
const GEMINI_HOOKS_DEFAULT_ON: ClaudeVersion = ClaudeVersion(0, 24, 0);
/// Up to 0.35 Gemini's BeforeTool fires after its own terminal confirmation.
const GEMINI_GATE_BEFORE_PROMPT: ClaudeVersion = ClaudeVersion(0, 36, 0);
/// Gemini writes `.jsonl` transcripts (which Herdall reads for API-error turn endings) from 0.39.
const GEMINI_JSONL_TRANSCRIPTS: ClaudeVersion = ClaudeVersion(0, 39, 0);

/// The first `x.y.z` token of a version string (`codex-cli 0.179.0` → 0.179.0).
fn semver_token(text: &str) -> Option<ClaudeVersion> {
    text.split_whitespace().find_map(ClaudeVersion::parse)
}

fn agent_bin_candidates(home: &Path, name: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = [".local/bin", ".npm-global/bin", ".bun/bin", ".volta/bin"]
        .iter()
        .map(|rel| home.join(rel).join(name))
        .chain(
            ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"]
                .iter()
                .map(|abs| Path::new(abs).join(name)),
        )
        .collect();
    if let Some(path_var) = std::env::var_os("PATH") {
        out.extend(std::env::split_paths(&path_var).map(|dir| dir.join(name)));
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| seen.insert(p.clone()) && p.is_file());
    out
}

/// The `version` of the `@google/gemini-cli` package a `gemini` launcher resolves to (the npm
/// symlink points into the package), without starting Node.
fn gemini_package_version(launcher: &Path) -> Option<ClaudeVersion> {
    let target = std::fs::canonicalize(launcher).ok()?;
    target.ancestors().skip(1).take(6).find_map(|dir| {
        let text = std::fs::read_to_string(dir.join("package.json")).ok()?;
        let pkg: Value = serde_json::from_str(&text).ok()?;
        (pkg.get("name").and_then(Value::as_str) == Some("@google/gemini-cli"))
            .then(|| pkg.get("version").and_then(Value::as_str).and_then(ClaudeVersion::parse))
            .flatten()
    })
}

/// Bounded probes: `codex --version` (2 s per candidate) and the Gemini package's `version`.
pub fn probe_agent_versions(home: &Path) -> AgentVersions {
    AgentVersions {
        codex: agent_bin_candidates(home, "codex")
            .iter()
            .filter_map(|bin| {
                crate::hooks::claude_version::run_version_output(bin).and_then(|t| semver_token(&t))
            })
            .max(),
        gemini: agent_bin_candidates(home, "gemini")
            .iter()
            .filter_map(|bin| gemini_package_version(bin))
            .max(),
    }
}

/// The binary a Herdall hook command runs: `'<bin>' emit|gate|statusline --agent …` (the
/// installer's `quote_bin` form, `'\''` escapes included) or an unquoted path.
fn herdall_command_binary(cmd: &str) -> Option<String> {
    let cmd = cmd.trim_start();
    let cmd = cmd.strip_prefix("exec ").unwrap_or(cmd);
    let (bin, rest) = if let Some(mut rest) = cmd.strip_prefix('\'') {
        let mut bin = String::new();
        loop {
            let end = rest.find('\'')?;
            bin.push_str(&rest[..end]);
            rest = &rest[end + 1..];
            match rest.strip_prefix("\\''") {
                Some(after) => {
                    bin.push('\'');
                    rest = after;
                }
                None => break,
            }
        }
        (bin, rest)
    } else {
        let end = cmd.find(char::is_whitespace)?;
        (cmd[..end].to_string(), &cmd[end..])
    };
    let rest = rest.trim_start();
    ["emit --agent ", "gate --agent ", "statusline --agent "]
        .iter()
        .any(|p| rest.starts_with(p))
        .then_some(bin)
}

fn collect_json_commands(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(map) => {
            for (k, child) in map {
                match (k.as_str(), child) {
                    ("command", Value::String(cmd)) => {
                        out.extend(herdall_command_binary(cmd));
                    }
                    _ => collect_json_commands(child, out),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|i| collect_json_commands(i, out)),
        _ => {}
    }
}

/// What one agent's hook file says about Herdall's entries.
enum HookFileCheck {
    /// The file is missing (nothing to check).
    Absent,
    /// JSON that does not parse: the agent may ignore every hook in it.
    InvalidJson(String),
    /// The binaries Herdall's entries run.
    Binaries(BTreeSet<String>),
}

fn check_hook_file(st: &HookStatus) -> HookFileCheck {
    let path = &st.config_path;
    let mut bins = BTreeSet::new();
    match st.agent {
        // `~/.cline/hooks/<Event>` scripts: `exec '<bin>' emit --agent cline --event <Event>`.
        // `~/Documents/Cline/Hooks` is TCC-protected and never read here.
        AgentKind::Cline => {
            let Ok(entries) = std::fs::read_dir(path) else {
                return HookFileCheck::Absent;
            };
            for entry in entries.flatten() {
                let Ok(text) = std::fs::read_to_string(entry.path()) else {
                    continue;
                };
                if text.contains("# herdall-managed-hook") {
                    bins.extend(text.lines().filter_map(herdall_command_binary));
                }
            }
        }
        // `herdall.js` embeds `const HERDALL_BIN = "<json string>";`.
        AgentKind::Opencode => {
            let Ok(text) = std::fs::read_to_string(path) else {
                return HookFileCheck::Absent;
            };
            bins.extend(text.lines().find_map(|l| {
                let raw = l.trim().strip_prefix("const HERDALL_BIN = ")?.strip_suffix(';')?;
                serde_json::from_str::<String>(raw).ok()
            }));
        }
        _ => {
            let Ok(text) = std::fs::read_to_string(path) else {
                return HookFileCheck::Absent;
            };
            match serde_json::from_str::<Value>(&text) {
                Ok(v) => collect_json_commands(&v, &mut bins),
                Err(e) => return HookFileCheck::InvalidJson(e.to_string()),
            }
        }
    }
    HookFileCheck::Binaries(bins)
}

fn status_label(st: &HookStatus) -> &'static str {
    match st.agent {
        AgentKind::Grok if st.config_path.ends_with(".cursor/hooks.json") => "cursor",
        AgentKind::Grok => "grok tui",
        other => other.as_str(),
    }
}

/// Every agent integration: hook install, file validity, the binary the entries run, versions
/// and the known per-agent limits.
pub fn agent_section(home: &Path, paths: &HerdallPaths, out: &mut impl Write) -> io::Result<()> {
    let versions = probe_agent_versions(home);
    agent_section_with(home, paths, &versions, out)
}

/// `agent_section` with the agent versions given (tests pass fixed ones).
pub fn agent_section_with(
    home: &Path,
    paths: &HerdallPaths,
    versions: &AgentVersions,
    out: &mut impl Write,
) -> io::Result<()> {
    let stable = paths.installed_binary_path();
    let statuses = check_hooks(home);
    for st in &statuses {
        let label = status_label(st);
        if st.installed {
            writeln!(out, "[OK]   hook ({label:<11}): {}", st.config_path.display())?;
        } else {
            writeln!(out, "[INFO] hook ({label:<11}): not installed ({})", st.config_path.display())?;
        }
        match check_hook_file(st) {
            HookFileCheck::Absent => {}
            HookFileCheck::InvalidJson(e) => writeln!(
                out,
                "[WARN] hook ({label:<11}): {} is not valid JSON ({e}); the agent may skip every hook in it",
                st.config_path.display()
            )?,
            HookFileCheck::Binaries(bins) => {
                for bin in bins.iter().filter(|b| Path::new(b.as_str()) != stable) {
                    writeln!(
                        out,
                        "[WARN] hook ({label:<11}): runs {bin}, not the stable binary {}; run `herdall install-hooks`",
                        stable.display()
                    )?;
                }
            }
        }
    }
    let installed = |agent: AgentKind| statuses.iter().any(|s| s.agent == agent && s.installed);

    // Codex: hooks are default-on from 0.124 and need a /hooks review from 0.129.
    if installed(AgentKind::Codex) || versions.codex.is_some() {
        match versions.codex {
            Some(v) => writeln!(out, "[OK]   Codex version: {v}")?,
            None => writeln!(out, "[INFO] Codex version: unknown (`codex --version` not found)")?,
        }
        if versions.codex.is_some_and(|v| v < CODEX_HOOKS_DEFAULT_ON) {
            writeln!(
                out,
                "[WARN] Codex before {CODEX_HOOKS_DEFAULT_ON} runs no hooks unless `[features] codex_hooks = true` is set in ~/.codex/config.toml; enable it or update Codex"
            )?;
        }
        if versions.codex.is_none_or(|v| v >= CODEX_HOOK_TRUST) {
            if let Some(st) = crate::hooks::codex_hooks::codex_hook_trust_status(home, versions.codex) {
                writeln!(out, "{}", crate::hooks::codex_hooks::codex_trust_doctor_line(&st))?;
            }
        }
    }

    // Gemini: version gates, and settings that silence Herdall's hooks (key names only).
    if installed(AgentKind::Gemini) || versions.gemini.is_some() {
        match versions.gemini {
            Some(v) => writeln!(out, "[OK]   Gemini CLI version: {v}")?,
            None => writeln!(out, "[INFO] Gemini CLI version: unknown (no `gemini` package found)")?,
        }
        if let Some(v) = versions.gemini {
            if v < GEMINI_HOOKS_DEFAULT_ON {
                writeln!(
                    out,
                    "[WARN] Gemini CLI before {GEMINI_HOOKS_DEFAULT_ON} runs no hooks unless `tools.enableHooks` is on; update Gemini CLI"
                )?;
            }
            if v < GEMINI_GATE_BEFORE_PROMPT
                && crate::gate::load_gate_config(paths).is_agent_enabled(AgentKind::Gemini)
            {
                writeln!(
                    out,
                    "[WARN] Gemini CLI before {GEMINI_GATE_BEFORE_PROMPT}: the phone gate asks after the terminal has already asked; update Gemini CLI for one prompt"
                )?;
            }
            if v < GEMINI_JSONL_TRANSCRIPTS {
                writeln!(
                    out,
                    "[INFO] Gemini CLI before {GEMINI_JSONL_TRANSCRIPTS}: API-error turns show as completed (Herdall reads only .jsonl transcripts)"
                )?;
            }
        }
        if let Some(settings) = statuses
            .iter()
            .find(|s| s.agent == AgentKind::Gemini)
            .and_then(|s| std::fs::read_to_string(&s.config_path).ok())
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        {
            let hooks_config = settings.get("hooksConfig");
            if hooks_config.and_then(|h| h.get("enabled")).and_then(Value::as_bool) == Some(false) {
                writeln!(out, "[WARN] Gemini hooks: `hooksConfig.enabled` is false, so Gemini runs no hooks")?;
            }
            let disabled: Vec<&str> = hooks_config
                .and_then(|h| h.get("disabled"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|n| n.starts_with("herdall-"))
                .collect();
            if !disabled.is_empty() {
                writeln!(
                    out,
                    "[WARN] Gemini hooks: `hooksConfig.disabled` turns off {}",
                    disabled.join(", ")
                )?;
            }
        }
        if installed(AgentKind::Gemini) {
            writeln!(
                out,
                "[INFO] Gemini hooks: untrusted folders silence Herdall in interactive runs (headless runs always count as trusted)"
            )?;
        }
    }

    // OpenCode 2.x rejects a plugin whose default export is not `{id, setup}`.
    if let Some(plugin) = statuses
        .iter()
        .find(|s| s.agent == AgentKind::Opencode && s.installed)
        .and_then(|s| std::fs::read_to_string(&s.config_path).ok())
    {
        if !plugin.contains("setup: herdallSetupV2") {
            writeln!(
                out,
                "[WARN] OpenCode plugin: herdall.js predates the OpenCode 2.x plugin format (OpenCode 2.x rejects it); run `herdall install-hooks --agents opencode`"
            )?;
        }
    }

    if installed(AgentKind::Windsurf) {
        writeln!(
            out,
            "[INFO] Windsurf hooks: reach only legacy Cascade (Windsurf before Devin Desktop 3.9.19)"
        )?;
    }

    {
        use crate::hooks::claude_version::{
            claude_event_supported, load_stored_version, CLAUDE_VERSIONED_EVENTS,
        };
        let version = load_stored_version(paths);
        let active: Vec<&str> = CLAUDE_VERSIONED_EVENTS
            .iter()
            .filter(|(e, _)| claude_event_supported(e, version))
            .map(|(e, _)| *e)
            .collect();
        let skipped: Vec<String> = CLAUDE_VERSIONED_EVENTS
            .iter()
            .filter(|(e, _)| !claude_event_supported(e, version))
            .map(|(e, min)| format!("{e} (needs {min})"))
            .collect();
        match version {
            Some(v) => writeln!(out, "[OK]   Claude Code version: {v}")?,
            None => writeln!(
                out,
                "[INFO] Claude Code version: unknown — versioned hook events stay off until detected"
            )?,
        }
        if !active.is_empty() {
            writeln!(out, "[OK]   Claude versioned hooks: {}", active.join(", "))?;
        }
        if !skipped.is_empty() {
            writeln!(out, "[INFO] Claude versioned hooks off: {}", skipped.join(", "))?;
        }
    }

    let (sl_installed, sl_wrapping) = check_claude_statusline_status(home, paths);
    if sl_installed {
        let detail = if sl_wrapping {
            "installed (wrapping existing user statusLine)"
        } else {
            "installed"
        };
        writeln!(out, "[OK]   statusLine (claude): {detail}")?;
    } else {
        writeln!(
            out,
            "[INFO] statusLine (claude): not installed (run `herdall install-hooks --agents claude`)"
        )?;
    }

    let (agy_sl_installed, agy_sl_wrapping) = check_antigravity_statusline_status(home, paths);
    if agy_sl_installed {
        let detail = if agy_sl_wrapping {
            "installed (wrapping existing user statusLine)"
        } else {
            "installed (stacked with built-in statusLine)"
        };
        writeln!(out, "[OK]   statusLine (antigravity): {detail}")?;
    } else if home.join(".gemini/antigravity-cli").exists() {
        writeln!(
            out,
            "[INFO] statusLine (antigravity): not installed (run `herdall install-hooks --agents antigravity`)"
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::{save_gate_config, GateConfig};
    use crate::hooks::{install_hooks, HookActionOptions};
    use std::fs;

    #[test]
    fn herdall_command_binary_reads_quoted_bare_and_exec_forms() {
        assert_eq!(
            herdall_command_binary("'/Users/me/.herdall/bin/herdall' emit --agent codex --event Stop").as_deref(),
            Some("/Users/me/.herdall/bin/herdall")
        );
        assert_eq!(
            herdall_command_binary("'/Users/o'\\''neil/herdall' gate --agent gemini --event BeforeTool || true")
                .as_deref(),
            Some("/Users/o'neil/herdall")
        );
        assert_eq!(
            herdall_command_binary("exec '/opt/herdall' emit --agent cline --event TaskError").as_deref(),
            Some("/opt/herdall")
        );
        assert_eq!(
            herdall_command_binary("/usr/local/bin/herdall statusline --agent claude").as_deref(),
            Some("/usr/local/bin/herdall")
        );
        assert_eq!(herdall_command_binary("echo keep-me"), None);
        assert_eq!(herdall_command_binary("'/bin/sh' -c 'herdall emit'"), None);
        assert_eq!(semver_token("codex-cli 0.179.0\n"), Some(ClaudeVersion(0, 179, 0)));
    }

    #[test]
    fn gemini_version_comes_from_the_package_the_launcher_resolves_to() {
        let tmp = tempfile::TempDir::new().unwrap();
        let pkg = tmp.path().join("lib/node_modules/@google/gemini-cli");
        fs::create_dir_all(pkg.join("bundle")).unwrap();
        fs::write(pkg.join("bundle/gemini.js"), "#!/usr/bin/env node\n").unwrap();
        fs::write(
            pkg.join("package.json"),
            r#"{"name":"@google/gemini-cli","version":"0.74.1","bin":{"gemini":"bundle/gemini.js"}}"#,
        )
        .unwrap();
        fs::create_dir_all(tmp.path().join("bin")).unwrap();
        let launcher = tmp.path().join("bin/gemini");
        std::os::unix::fs::symlink("../lib/node_modules/@google/gemini-cli/bundle/gemini.js", &launcher)
            .unwrap();
        assert_eq!(gemini_package_version(&launcher), Some(ClaudeVersion(0, 74, 1)));
        // Another package's package.json on the way up is not Gemini's version.
        let other = tmp.path().join("other/dist");
        fs::create_dir_all(&other).unwrap();
        fs::write(tmp.path().join("other/package.json"), r#"{"name":"x","version":"9.9.9"}"#).unwrap();
        fs::write(other.join("gemini"), "").unwrap();
        assert_eq!(gemini_package_version(&other.join("gemini")), None);
    }

    /// One `doctor` run lists every integration and explains why a session would not appear: a
    /// stale binary path, an invalid hook file, a disabled Gemini hook, an old Gemini, an
    /// untrusted Codex install and a pre-V2 OpenCode plugin.
    #[test]
    fn agent_section_reports_every_agent_with_stale_invalid_and_disabled_hooks() {
        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let paths = HerdallPaths::from_root(home.join(".herdall"));
        fs::create_dir_all(paths.bin_dir()).unwrap();
        let stable = paths.installed_binary_path();
        fs::write(&stable, b"#!/bin/sh\n").unwrap();
        for dir in [".claude", ".codex", ".gemini", ".codeium/windsurf", ".config/opencode", ".cursor"] {
            fs::create_dir_all(home.join(dir)).unwrap();
        }
        let gate = GateConfig {
            enabled: true,
            enabled_agents: [AgentKind::Claude, AgentKind::Gemini].into_iter().collect(),
            ..GateConfig::default()
        };
        save_gate_config(&paths, &gate).unwrap();
        install_hooks(&HookActionOptions {
            home_dir: home.clone(),
            herdall_paths: paths.clone(),
            binary_path: stable.clone(),
            agents: vec![
                AgentKind::Claude,
                AgentKind::Codex,
                AgentKind::Gemini,
                AgentKind::Windsurf,
                AgentKind::Opencode,
            ],
            dry_run: false,
            may_write_documents: false,
        })
        .unwrap();

        // Codex: one Herdall entry left behind by an older install path.
        let codex_path = home.join(".codex/hooks.json");
        let mut codex: Value = serde_json::from_str(&fs::read_to_string(&codex_path).unwrap()).unwrap();
        codex["hooks"]["Stop"][0]["hooks"][0]["command"] =
            "'/old/herdall' emit --agent codex --event Stop".into();
        fs::write(&codex_path, serde_json::to_vec_pretty(&codex).unwrap()).unwrap();
        // Gemini: hooks switched off, one Herdall hook disabled by name.
        let gemini_path = home.join(".gemini/settings.json");
        let mut gemini: Value = serde_json::from_str(&fs::read_to_string(&gemini_path).unwrap()).unwrap();
        gemini["hooksConfig"] = serde_json::json!({
            "enabled": false,
            "disabled": ["herdall-beforetool", "my-own-hook"]
        });
        fs::write(&gemini_path, serde_json::to_vec_pretty(&gemini).unwrap()).unwrap();
        // OpenCode: a plugin from before the dual V1/V2 shape.
        fs::write(
            home.join(".config/opencode/plugins/herdall.js"),
            format!(
                "const HERDALL_BIN = {};\nexport const HerdallPlugin = async () => ({{}});\nexport default HerdallPlugin;\n",
                serde_json::to_string(&stable.display().to_string()).unwrap()
            ),
        )
        .unwrap();
        // Cursor: a hand-edited hooks.json that no longer parses.
        fs::write(home.join(".cursor/hooks.json"), "{ \"hooks\": { \"stop\": [ }").unwrap();

        let versions = AgentVersions {
            codex: Some(ClaudeVersion(0, 179, 0)),
            gemini: Some(ClaudeVersion(0, 34, 0)),
        };
        let mut buf = Vec::new();
        agent_section_with(&home, &paths, &versions, &mut buf).unwrap();
        let text = String::from_utf8(buf).unwrap().replace(&home.display().to_string(), "~");
        let expected = [
            "[INFO] hook (antigravity): not installed (~/.gemini/config/hooks.json)",
            "[OK]   hook (claude     ): ~/.claude/settings.json",
            "[INFO] hook (cursor     ): not installed (~/.cursor/hooks.json)",
            "[WARN] hook (cursor     ): ~/.cursor/hooks.json is not valid JSON (expected value at line 1 column 24); the agent may skip every hook in it",
            "[INFO] hook (grok tui   ): not installed (~/.grok/hooks/herdall.json)",
            "[OK]   hook (codex      ): ~/.codex/hooks.json",
            "[WARN] hook (codex      ): runs /old/herdall, not the stable binary ~/.herdall/bin/herdall; run `herdall install-hooks`",
            "[OK]   hook (gemini     ): ~/.gemini/settings.json",
            "[OK]   hook (opencode   ): ~/.config/opencode/plugins/herdall.js",
            "[OK]   hook (windsurf   ): ~/.codeium/windsurf/hooks.json",
            "[INFO] hook (cline      ): not installed (~/.cline/hooks)",
            "[OK]   Codex version: 0.179.0",
            "[WARN] Codex hooks: 11 of 11 Herdall hooks were never trusted; open /hooks in Codex and trust Herdall's hooks (Codex 0.129+ skips them until then)",
            "[OK]   Gemini CLI version: 0.34.0",
            "[WARN] Gemini CLI before 0.36.0: the phone gate asks after the terminal has already asked; update Gemini CLI for one prompt",
            "[INFO] Gemini CLI before 0.39.0: API-error turns show as completed (Herdall reads only .jsonl transcripts)",
            "[WARN] Gemini hooks: `hooksConfig.enabled` is false, so Gemini runs no hooks",
            "[WARN] Gemini hooks: `hooksConfig.disabled` turns off herdall-beforetool",
            "[INFO] Gemini hooks: untrusted folders silence Herdall in interactive runs (headless runs always count as trusted)",
            "[WARN] OpenCode plugin: herdall.js predates the OpenCode 2.x plugin format (OpenCode 2.x rejects it); run `herdall install-hooks --agents opencode`",
            "[INFO] Windsurf hooks: reach only legacy Cascade (Windsurf before Devin Desktop 3.9.19)",
            "[INFO] Claude Code version: unknown — versioned hook events stay off until detected",
            "[INFO] Claude versioned hooks off: TaskCreated (needs 2.1.84), TaskCompleted (needs 2.1.84), StopFailure (needs 2.1.78), Interrupt (needs 2.1.335)",
            "[OK]   statusLine (claude): installed",
        ];
        assert_eq!(text.lines().collect::<Vec<_>>(), expected);

        // An old Codex: the feature-flag warning, and no /hooks trust line (that review needs 0.129).
        let old = AgentVersions {
            codex: Some(ClaudeVersion(0, 123, 0)),
            gemini: Some(ClaudeVersion(0, 74, 1)),
        };
        let mut buf = Vec::new();
        agent_section_with(&home, &paths, &old, &mut buf).unwrap();
        let text = String::from_utf8(buf).unwrap();
        assert!(text.contains("[WARN] Codex before 0.124.0 runs no hooks unless `[features] codex_hooks = true`"));
        assert!(!text.contains("Codex hooks:"));
        assert!(!text.contains("Gemini CLI before"));
    }

    /// Codex ignores a `hooks.json` event it does not know (no `deny_unknown_fields`), so `/hooks`
    /// never lists that handler and never records a `trusted_hash` for it. On Codex 0.150 (it
    /// knows `Interrupt`, not `PostModelRequest`) a "Trust all" of everything `/hooks` shows is
    /// `[OK]`, not a warning that never clears; an unknown version still counts every handler.
    #[test]
    fn codex_trust_line_skips_events_the_installed_codex_does_not_know() {
        use crate::hooks::codex_hooks::codex_handler_trust_hash;
        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let paths = HerdallPaths::from_root(home.join(".herdall"));
        fs::create_dir_all(paths.bin_dir()).unwrap();
        let stable = paths.installed_binary_path();
        fs::write(&stable, b"#!/bin/sh\n").unwrap();
        fs::create_dir_all(home.join(".codex")).unwrap();
        install_hooks(&HookActionOptions {
            home_dir: home.clone(),
            herdall_paths: paths.clone(),
            binary_path: stable,
            agents: vec![AgentKind::Codex],
            dry_run: false,
            may_write_documents: false,
        })
        .unwrap();
        let hooks_json = home.join(".codex/hooks.json");
        let root: Value = serde_json::from_str(&fs::read_to_string(&hooks_json).unwrap()).unwrap();
        // What Codex 0.150's "Trust all" writes: every handler it lists, so not PostModelRequest.
        let mut config = String::from("[hooks.state]\n");
        for (event, groups) in root["hooks"].as_object().unwrap() {
            if event == "PostModelRequest" {
                continue;
            }
            let label: String = event
                .chars()
                .enumerate()
                .flat_map(|(i, c)| {
                    let sep = (i > 0 && c.is_ascii_uppercase()).then_some('_');
                    sep.into_iter().chain(std::iter::once(c.to_ascii_lowercase()))
                })
                .collect();
            for (gi, group) in groups.as_array().unwrap().iter().enumerate() {
                for (hi, handler) in group["hooks"].as_array().unwrap().iter().enumerate() {
                    let hash = codex_handler_trust_hash(event, group["matcher"].as_str(), handler).unwrap();
                    config.push_str(&format!(
                        "\n[hooks.state.\"{}:{label}:{gi}:{hi}\"]\ntrusted_hash = \"{hash}\"\n",
                        hooks_json.display()
                    ));
                }
            }
        }
        fs::write(home.join(".codex/config.toml"), config).unwrap();
        let trust_line = |codex: Option<ClaudeVersion>| {
            let versions = AgentVersions { codex, gemini: None };
            let mut buf = Vec::new();
            agent_section_with(&home, &paths, &versions, &mut buf).unwrap();
            String::from_utf8(buf)
                .unwrap()
                .lines()
                .find(|l| l.contains("Codex hooks:"))
                .map(str::to_string)
        };
        assert_eq!(
            trust_line(Some(ClaudeVersion(0, 150, 0))).as_deref(),
            Some("[OK]   Codex hooks: 10 Herdall hooks reviewed in /hooks (re-trust after any Herdall hook change)")
        );
        // Codex 0.164+ lists PostModelRequest, so it does need the review.
        let line = trust_line(Some(ClaudeVersion(0, 179, 0))).unwrap();
        assert!(line.starts_with("[WARN]") && line.contains("1 of 11"), "{line}");
        let line = trust_line(None).unwrap();
        assert!(line.starts_with("[WARN]") && line.contains("1 of 11"), "{line}");
        // Codex 0.140 knows neither Interrupt nor SessionEnd (0.145) either.
        let line = trust_line(Some(ClaudeVersion(0, 140, 0))).unwrap();
        assert!(line.starts_with("[OK]") && line.contains(" 8 Herdall hooks"), "{line}");
    }
}
