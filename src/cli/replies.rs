//! `herdall replies`: the switches for replies into open sessions (`crate::open_reply`), for
//! computers without the Mac app. Both are off until the user turns them on, and a phone gets or
//! loses only this one right here.

use super::{api_base, resolve_port};
use crate::handoff::{load_handoff_config, save_handoff_config, HandoffConfig, HandoffConfigPatch};
use crate::hooks::reply_plugins;
use crate::paths::HerdallPaths;
use crate::protocol::PairedDeviceInfo;
use crate::store::SqliteStore;
use anyhow::{bail, Context, Result};
use clap::Subcommand;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

/// Every `claude plugin` command may take 12 seconds.
const DAEMON_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Subcommand)]
pub enum RepliesAction {
    /// Show whether replies are on, which phones may send them and which agents take them
    Status {
        #[arg(long)]
        port: Option<u16>,
    },
    /// Let messages from Herdall go into sessions that are open and waiting (this computer only)
    Enable {
        #[arg(long)]
        port: Option<u16>,
    },
    /// Turn replies off for this computer and every phone, and remove the agents' plugins
    Disable {
        #[arg(long)]
        port: Option<u16>,
    },
    /// Let one paired phone reply too; its other rights stay as they are
    AllowDevice {
        device_id: String,
        #[arg(long)]
        port: Option<u16>,
    },
    /// Take that right from one phone; its other rights stay as they are
    RevokeDevice {
        device_id: String,
        #[arg(long)]
        port: Option<u16>,
    },
}

pub fn run(paths: &HerdallPaths, home: &Path, action: RepliesAction) -> Result<()> {
    match action {
        RepliesAction::Status { port } => {
            let config = read_config(paths, port)?;
            print!("{}", status_text(&config, &paired_phones(paths)?, &agents(paths, port)?));
        }
        RepliesAction::Enable { port } => {
            let was_on = read_config(paths, port)?.open_reply_enabled;
            println!("Setting up your agents. This can take half a minute.");
            let patch = HandoffConfigPatch {
                open_reply_enabled: Some(true),
                // A phone's right from before must not wake up by itself.
                allow_remote_open_reply: (!was_on).then_some(false),
                ..Default::default()
            };
            if !change(paths, home, port, patch)?.open_reply_enabled {
                return old_daemon();
            }
            println!("[OK]   Replies to open sessions are on for this computer.");
            println!("       A reply counts as if you typed it in that window.");
            print!("{}", agents_text(&agents(paths, port)?));
            if !was_on {
                println!("Phones may not reply yet. `herdall replies` shows how to allow one.");
            }
        }
        RepliesAction::Disable { port } => {
            let patch = HandoffConfigPatch {
                open_reply_enabled: Some(false),
                ..Default::default()
            };
            change(paths, home, port, patch)?;
            println!("[OK]   Replies to open sessions are off for this computer and every phone.");
        }
        RepliesAction::AllowDevice { device_id, port } => {
            let id = device_id.trim().to_string();
            if !paired_phones(paths)?.iter().any(|d| d.device_id == id) {
                return no_such_phone(&id);
            }
            if !read_config(paths, port)?.open_reply_enabled {
                bail!("replies to open sessions are off; run `herdall replies enable` first");
            }
            let patch = HandoffConfigPatch {
                add_open_reply_device_id: Some(id.clone()),
                ..Default::default()
            };
            if !change(paths, home, port, patch)?.can_device_open_reply(&id) {
                return old_daemon();
            }
            println!("[OK]   Device {id} may reply to open sessions. Its other rights did not change.");
        }
        RepliesAction::RevokeDevice { device_id, port } => {
            let id = device_id.trim().to_string();
            let had_it = read_config(paths, port)?.is_open_reply_device(&id);
            if !had_it && !paired_phones(paths)?.iter().any(|d| d.device_id == id) {
                return no_such_phone(&id);
            }
            let patch = HandoffConfigPatch {
                remove_open_reply_device_id: Some(id.clone()),
                ..Default::default()
            };
            if change(paths, home, port, patch)?.is_open_reply_device(&id) {
                return old_daemon();
            }
            if had_it {
                println!("[OK]   Device {id} may no longer reply to open sessions. Its other rights did not change.");
            } else {
                println!("[OK]   Device {id} could not reply to open sessions anyway.");
            }
        }
    }
    Ok(())
}

fn no_such_phone(id: &str) -> Result<()> {
    bail!("no paired phone has the id {id}; `herdall devices list` shows them")
}

fn old_daemon<T>() -> Result<T> {
    bail!("the running Herdall service is older than this command; restart it with `herdall service restart`")
}

/// The daemon's answer, or `None` when no daemon runs. An error of a running daemon is an error:
/// it holds the settings in memory, so a change of the file behind its back would be lost.
fn ask_daemon<T: DeserializeOwned>(
    paths: &HerdallPaths,
    port: Option<u16>,
    path: &str,
    body: Option<&HandoffConfigPatch>,
) -> Result<Option<T>> {
    if UnixStream::connect(paths.socket_path()).is_err() {
        return Ok(None);
    }
    let url = format!("{}{path}", api_base(resolve_port(paths, port)));
    let token = paths.read_token()?;
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    runtime.block_on(async {
        let client = reqwest::Client::builder().no_proxy().timeout(DAEMON_TIMEOUT).build()?;
        let request = match body {
            Some(body) => client.post(&url).json(body),
            None => client.get(&url),
        };
        let response = request
            .bearer_auth(token)
            .send()
            .await
            .context("Herdall runs, but did not answer")?;
        let status = response.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return old_daemon();
        }
        if !status.is_success() {
            bail!("Herdall answered HTTP {status}: {}", response.text().await.unwrap_or_default());
        }
        Ok(Some(response.json().await?))
    })
}

fn read_config(paths: &HerdallPaths, port: Option<u16>) -> Result<HandoffConfig> {
    let live = ask_daemon(paths, port, "/v1/admin/handoff-config", None)?;
    Ok(live.unwrap_or_else(|| load_handoff_config(paths)))
}

fn change(
    paths: &HerdallPaths,
    home: &Path,
    port: Option<u16>,
    patch: HandoffConfigPatch,
) -> Result<HandoffConfig> {
    if let Some(live) = ask_daemon(paths, port, "/v1/admin/handoff-config", Some(&patch))? {
        return Ok(live);
    }
    let mut config = load_handoff_config(paths);
    let was_on = config.open_reply_enabled;
    config.apply(patch);
    save_handoff_config(paths, &config)?;
    if config.open_reply_enabled != was_on {
        reply_plugins::sync(home, paths, config.open_reply_enabled);
    }
    println!("Herdall is not running. The change is saved and counts from its next start.");
    Ok(config)
}

fn paired_phones(paths: &HerdallPaths) -> Result<Vec<PairedDeviceInfo>> {
    let db = paths.db_path();
    if !db.is_file() {
        return Ok(Vec::new());
    }
    let mut phones = SqliteStore::open_reader(&db)?.list_paired_devices()?;
    phones.retain(|d| d.revoked_at_ms.is_none());
    Ok(phones)
}

/// Name and state of every agent; empty when no daemon runs.
fn agents(paths: &HerdallPaths, port: Option<u16>) -> Result<Vec<(String, String)>> {
    let answer: Option<Value> = ask_daemon(paths, port, "/v1/admin/open-reply", None)?;
    let list = answer.as_ref().and_then(|a| a["agents"].as_array()).cloned().unwrap_or_default();
    let word = |v: &Value| v.as_str().unwrap_or_default().to_string();
    Ok(list
        .iter()
        .map(|a| (word(&a["agent"]), state_words(&word(&a["state"]), a["detail"].as_str())))
        .collect())
}

fn state_words(state: &str, detail: Option<&str>) -> String {
    match state {
        "ready" => "ready".into(),
        "restart" => "works in sessions you open from now on".into(),
        "terminal" => "works in tmux".into(),
        "off" => "off".into(),
        "failed" => "could not be set up".into(),
        "too_old" => format!("needs version {} or newer", detail.unwrap_or("?")),
        "not_installed" => "not set up in Herdall".into(),
        _ => "not ready".into(),
    }
}

fn agents_text(agents: &[(String, String)]) -> String {
    agents.iter().map(|(name, state)| format!("  {name:<12} {state}\n")).collect()
}

fn status_text(config: &HandoffConfig, phones: &[PairedDeviceInfo], agents: &[(String, String)]) -> String {
    let is_on = config.open_reply_enabled;
    let mut text = format!("Replies to open sessions: {}\n", if is_on { "on" } else { "off" });
    if !is_on {
        text += "Turn them on with: herdall replies enable\n";
        return text;
    }
    text += "\nPhones:\n";
    let mut is_missing = false;
    for phone in phones {
        let may = config.can_device_open_reply(&phone.device_id);
        is_missing |= !may;
        let word = if may { "may reply" } else { "may not reply" };
        text += &format!("  {:<22} {word:<14} {}\n", phone.device_id, phone.device_name);
    }
    if phones.is_empty() {
        text += "  none paired\n";
    } else if is_missing {
        text += "  Allow one with: herdall replies allow-device <DEVICE_ID>\n";
    }
    if !agents.is_empty() {
        text += &format!("\nAgents:\n{}", agents_text(agents));
    }
    text
}
