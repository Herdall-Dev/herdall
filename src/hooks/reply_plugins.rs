//! The parts that let an agent take a message in a session that is open (`crate::open_reply`):
//! a Claude Code plugin, a Cline plugin and a section of the OpenCode plugin. They are on this
//! computer only while the user has switched replies on. The daemon refuses by itself when they are
//! off, because an open session keeps a plugin it has loaded.

use crate::hooks::{detect_agent_statuses, install_hooks, HookActionOptions};
use crate::open_reply::codex;
use crate::open_reply::dispatch::{Installed, FIRST_CLAUDE};
use crate::paths::HerdallPaths;
use crate::protocol::AgentKind;
use anyhow::{bail, Context, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const CHANNEL_JS: &str = include_str!("assets/reply-channel.js");
const OPENCODE_JS: &str = include_str!("assets/opencode-reply.js");
const CLINE_JS: &str = include_str!("assets/cline-reply.js");
const CLAUDE_JS: &str = include_str!("assets/claude-reply.js");
const CLINE_MARKER: &str = "// Managed by Herdall";
const BIN_SLOT: &str = "\"@@HERDALL_BIN@@\"";

const MARKETPLACE: &str = "herdall-local";
const PLUGIN: &str = "herdall-reply";
const PLUGIN_ID: &str = "herdall-reply@herdall-local";
const DESCRIPTION: &str = "Send your Herdall messages to an open, waiting Claude Code session.";
const CLAUDE_COMMAND_TIMEOUT: Duration = Duration::from_secs(12);

/// The section of the OpenCode plugin, for both plugin hosts.
pub(super) fn opencode_section() -> String {
    format!("{CHANNEL_JS}{OPENCODE_JS}")
}

fn with_bin(source: &str, bin: &Path) -> Result<String> {
    Ok(source.replace(BIN_SLOT, &serde_json::to_string(&bin.to_string_lossy())?))
}

fn cline_plugin_path(home: &Path) -> PathBuf {
    home.join(".cline/plugins/herdall.js")
}

fn claude_marketplace_dir(paths: &HerdallPaths) -> PathBuf {
    paths.root.join("claude-plugin")
}

/// Brings the plugins of all agents that have Herdall's hooks in line with the switch.
/// Errors of one agent do not keep the others from working; `status` shows them.
pub fn sync(home: &Path, paths: &HerdallPaths, is_on: bool) {
    let bin = paths.installed_binary_path();
    if !bin.is_file() {
        return;
    }
    let hooked: Vec<AgentKind> = detect_agent_statuses(home)
        .into_iter()
        .filter(|s| s.hooks_installed)
        .map(|s| s.agent)
        .collect();
    let has = |agent| is_on && hooked.contains(&agent);
    let mut results = vec![
        if has(AgentKind::Claude) {
            install_claude(home, paths, &bin)
        } else {
            remove_claude(home, paths)
        },
        if has(AgentKind::Cline) {
            install_cline(home, &bin)
        } else {
            remove_cline(home)
        },
    ];
    if hooked.contains(&AgentKind::Opencode) {
        // Reads the switch from the saved config. Never `sync_agent_hooks` with one agent: it
        // removes all others.
        results.push(
            install_hooks(&HookActionOptions {
                home_dir: home.to_path_buf(),
                herdall_paths: paths.clone(),
                binary_path: bin.clone(),
                agents: vec![AgentKind::Opencode],
                dry_run: false,
                may_write_documents: false,
            })
            .map(|_| ()),
        );
    }
    for error in results.into_iter().filter_map(Result::err) {
        tracing::warn!("reply plugin: {error:#}");
    }
}

fn install_cline(home: &Path, bin: &Path) -> Result<()> {
    let path = cline_plugin_path(home);
    if path.exists() && !is_our_cline_plugin(&path) {
        bail!("{} belongs to somebody else", path.display());
    }
    let source = with_bin(&CLINE_JS.replace("//@@REPLY_CHANNEL@@\n", CHANNEL_JS), bin)?;
    write_changed(&path, &source)
}

fn remove_cline(home: &Path) -> Result<()> {
    let path = cline_plugin_path(home);
    if is_our_cline_plugin(&path) {
        fs::remove_file(&path)?;
    }
    Ok(())
}

fn is_our_cline_plugin(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|s| s.starts_with(CLINE_MARKER))
}

/// New sessions read the plugin from Herdall's folder, so writing it again updates it. Claude Code
/// is asked only when it does not know the plugin yet.
fn install_claude(home: &Path, paths: &HerdallPaths, bin: &Path) -> Result<()> {
    let dir = claude_marketplace_dir(paths);
    write_claude_files(&dir, bin)?;
    if knows_claude_plugin(home) {
        return Ok(());
    }
    let dir = dir.to_string_lossy();
    run_claude(home, &["marketplace", "add", &dir, "--json"])?;
    run_claude(home, &["install", PLUGIN_ID, "--json"])
}

fn write_claude_files(dir: &Path, bin: &Path) -> Result<()> {
    let marketplace = json!({
        "name": MARKETPLACE,
        "owner": {"name": "Herdall"},
        "description": "Plugins that the Herdall app installs on this computer.",
        "plugins": [{"name": PLUGIN, "source": format!("./{PLUGIN}"), "description": DESCRIPTION}]
    });
    let manifest = json!({
        "name": PLUGIN,
        "version": env!("CARGO_PKG_VERSION"),
        "description": DESCRIPTION,
        "author": {"name": "Herdall"},
        "homepage": "https://herdall.dev"
    });
    let pretty = |v: &Value| Ok::<_, serde_json::Error>(serde_json::to_string_pretty(v)? + "\n");
    write_changed(&dir.join(".claude-plugin/marketplace.json"), &pretty(&marketplace)?)?;
    let plugin = dir.join(PLUGIN);
    write_changed(&plugin.join(".claude-plugin/plugin.json"), &pretty(&manifest)?)?;
    write_changed(&plugin.join("hooks/hooks.json"), "{ \"modules\": [\"./register.js\"] }\n")?;
    write_changed(&plugin.join("hooks/register.js"), &with_bin(CLAUDE_JS, bin)?)
}

/// Our folder is the sign that we installed something; without it Claude Code is not touched.
pub(super) fn remove_claude(home: &Path, paths: &HerdallPaths) -> Result<()> {
    let dir = claude_marketplace_dir(paths);
    if !dir.exists() {
        return Ok(());
    }
    if knows_claude_plugin(home) {
        run_claude(home, &["uninstall", PLUGIN_ID, "--json"])?;
    }
    // Fails when it was never added, which is what we want anyway.
    let _ = run_claude(home, &["marketplace", "remove", MARKETPLACE, "--json"]);
    fs::remove_dir_all(&dir).with_context(|| format!("could not remove {}", dir.display()))
}

/// For `uninstall-hooks`.
pub(super) fn remove(home: &Path, paths: &HerdallPaths, agent: AgentKind) -> Result<()> {
    match agent {
        AgentKind::Claude => remove_claude(home, paths),
        AgentKind::Cline => remove_cline(home),
        _ => Ok(()),
    }
}

/// A plugin file of ours is there. Claude's folder goes only after Claude Code dropped the plugin.
pub fn is_left(home: &Path, paths: &HerdallPaths, agent: AgentKind) -> bool {
    match agent {
        AgentKind::Claude => claude_marketplace_dir(paths).exists(),
        AgentKind::Cline => is_our_cline_plugin(&cline_plugin_path(home)),
        _ => false,
    }
}

fn knows_claude_plugin(home: &Path) -> bool {
    fs::read(home.join(".claude/plugins/installed_plugins.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .is_some_and(|v| v["plugins"].get(PLUGIN_ID).is_some())
}

fn run_claude(home: &Path, args: &[&str]) -> Result<()> {
    let mut child = Command::new(crate::handoff::resolve_cli_program("claude"))
        .arg("plugin")
        .args(args)
        .env("HOME", home)
        // The command fires the user's hooks: Herdall would show it as a session that ended.
        .env("HERDALL_HOME", "/nonexistent")
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("could not start claude")?;
    let deadline = Instant::now() + CLAUDE_COMMAND_TIMEOUT;
    loop {
        match child.try_wait()? {
            Some(status) if status.success() => return Ok(()),
            Some(status) => bail!("claude plugin {} ended with {status}", args[0]),
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                bail!("claude plugin {} took too long", args[0]);
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

fn write_changed(path: &Path, text: &str) -> Result<()> {
    if fs::read_to_string(path).is_ok_and(|old| old == text) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    HerdallPaths::atomic_write(path, text.as_bytes(), Some(0o644))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AgentReplies {
    pub agent: AgentKind,
    /// `ready|restart|terminal|off|failed|too_old|not_installed`, open-ended on the wire.
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// `waiting` are the agents with an open session that has not loaded its plugin yet.
pub fn status(
    home: &Path,
    paths: &HerdallPaths,
    is_on: bool,
    installed: Installed,
    waiting: &[AgentKind],
) -> Vec<AgentReplies> {
    let hooked = detect_agent_statuses(home);
    let is_in_place = |agent| match agent {
        AgentKind::Claude => claude_marketplace_dir(paths).exists() && knows_claude_plugin(home),
        AgentKind::Cline => is_our_cline_plugin(&cline_plugin_path(home)),
        AgentKind::Opencode => fs::read_to_string(super::opencode_plugin_path(home))
            .is_ok_and(|s| s.contains("const HERDALL_REPLY_ACTIVE = true;")),
        _ => true,
    };
    let (major, minor, patch) = codex::FIRST_VERSION;
    [
        AgentKind::Claude,
        AgentKind::Codex,
        AgentKind::Opencode,
        AgentKind::Cline,
        AgentKind::Gemini,
        AgentKind::Antigravity,
        AgentKind::Grok,
    ]
    .into_iter()
    .map(|agent| {
        let needs = match agent {
            AgentKind::Claude if !installed.claude_can() => {
                Some(format!("{}.{}.{}", FIRST_CLAUDE.0, FIRST_CLAUDE.1, FIRST_CLAUDE.2))
            }
            AgentKind::Codex if !installed.codex_can() => Some(format!("{major}.{minor}.{patch}")),
            _ => None,
        };
        let state = if !hooked.iter().any(|s| s.agent == agent && s.hooks_installed) {
            "not_installed"
        } else if needs.is_some() {
            "too_old"
        } else if !is_on {
            "off"
        } else if !is_in_place(agent) {
            "failed"
        } else if waiting.contains(&agent) {
            "restart"
        } else if crate::open_reply::terminal::is_supported(agent) {
            "terminal"
        } else {
            "ready"
        };
        AgentReplies {
            agent,
            state,
            detail: needs.filter(|_| state == "too_old"),
        }
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_binary_path_cannot_break_out_of_the_script() {
        let bin = Path::new("/tmp/a\"b\\c/herdall");
        for source in [CLAUDE_JS, CLINE_JS] {
            let js = with_bin(source, bin).unwrap();
            assert!(js.contains(r#"const HERDALL_BIN = "/tmp/a\"b\\c/herdall""#));
            assert!(!js.contains("@@HERDALL_BIN@@"));
        }
    }

    #[test]
    fn a_cline_plugin_of_somebody_else_stays() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = cline_plugin_path(tmp.path());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "export default {}").unwrap();
        assert!(install_cline(tmp.path(), Path::new("/bin/herdall")).is_err());
        remove_cline(tmp.path()).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "export default {}");

        fs::remove_file(&path).unwrap();
        install_cline(tmp.path(), Path::new("/bin/herdall")).unwrap();
        let ours = fs::read_to_string(&path).unwrap();
        assert!(ours.contains("function openReplyChannel") && !ours.contains("@@"));
        remove_cline(tmp.path()).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn claude_is_not_run_when_nothing_of_ours_is_there() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        remove_claude(tmp.path(), &paths).unwrap();
        write_claude_files(&claude_marketplace_dir(&paths), Path::new("/bin/herdall")).unwrap();
        let manifest = claude_marketplace_dir(&paths).join("herdall-reply/.claude-plugin/plugin.json");
        assert!(fs::read_to_string(manifest).unwrap().contains(env!("CARGO_PKG_VERSION")));
    }
}
