//! `herdall cloud`: the link for sessions on cloud machines (`crate::cloud`). `on`, `show`, `add`
//! and `off` are for the user's own computer, `install` and `start` for the cloud machine.

use super::{api_base, local_http_client, resolve_port};
use crate::bridge::pairing::{render_qr_terminal, terminal_columns};
use crate::cloud::{self, CloudConfig, CloudLink, MachineLink, MACHINE_LINK_ENV};
use crate::emit::{run_emit, send_ping};
use crate::hooks::{install_cloud_start_hook, install_hooks, resolve_binary_path, HookActionOptions};
use crate::paths::HerdallPaths;
use crate::protocol::AgentKind;
use crate::relay::load_relay_config_raw;
use anyhow::{bail, Context, Result};
use clap::{Subcommand, ValueEnum};
use serde::Serialize;
use serde_json::{json, Value};
use std::io::{BufRead, IsTerminal};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long the first hook of a session waits for the daemon.
const START_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ShowOn {
    /// On this computer and the phones that are paired with it, while it is on
    Computer,
    /// On the phone itself, also while this computer is off
    Phone,
    Both,
}

impl ShowOn {
    fn of(cfg: &CloudConfig) -> Self {
        match (cfg.show_here, cfg.phone_has_link) {
            (true, true) => ShowOn::Both,
            (false, _) => ShowOn::Phone,
            (true, false) => ShowOn::Computer,
        }
    }

    fn apply(self, cfg: &mut CloudConfig) {
        cfg.show_here = self != ShowOn::Phone;
        cfg.phone_has_link = self != ShowOn::Computer;
    }

    fn sentence(self) -> &'static str {
        match self {
            ShowOn::Computer => "on this computer and the phones paired with it, while it is on",
            ShowOn::Phone => "on your phone only, also while this computer is off",
            ShowOn::Both => "on this computer and on your phone, also while this computer is off",
        }
    }
}

#[derive(Debug, Clone, Subcommand)]
pub enum CloudAction {
    /// Show whether cloud sessions are on and where they appear
    Status {
        /// Print one JSON object, for the Mac app
        #[arg(long)]
        json: bool,
    },
    /// Turn cloud sessions on and print what the cloud environment needs
    On {
        /// Where the sessions appear
        #[arg(long, value_enum)]
        show: Option<ShowOn>,
        /// Print one JSON object, for the Mac app
        #[arg(long)]
        json: bool,
    },
    /// Change where cloud sessions appear
    Show {
        #[arg(value_enum)]
        place: ShowOn,
        /// Print one JSON object, for the Mac app
        #[arg(long)]
        json: bool,
    },
    /// Use the cloud link that another of your devices made
    Add {
        /// Better left out: then it asks, and the link stays out of the shell history and the
        /// process list
        link: Option<String>,
    },
    /// Remove the link everywhere: cloud machines and phones lose access, the sessions are deleted
    Off,
    /// On a cloud machine: set up Claude Code there (for the environment's setup script)
    Install,
    /// On a cloud machine: start Herdall for this session (run by the hook that `install` adds)
    Start,
}

pub fn run(paths: &HerdallPaths, home: &Path, action: CloudAction) -> Result<()> {
    match action {
        CloudAction::Status { json: true } => print_json(cloud::load_config(paths)?.as_ref())?,
        CloudAction::Status { json: false } => match cloud::load_config(paths)? {
            None => println!("Cloud sessions are off. `herdall cloud on` turns them on."),
            Some(cfg) => println!("Cloud sessions appear {}.", ShowOn::of(&cfg).sentence()),
        },
        CloudAction::On { show, json } => {
            let mut cfg = match cloud::load_config(paths)? {
                Some(cfg) => cfg,
                None => new_config(paths)?,
            };
            if let Some(show) = show {
                show.apply(&mut cfg);
            }
            store(paths, Some(&cfg))?;
            if json {
                print_json(Some(&cfg))?;
            } else {
                print_setup(&cfg)?;
            }
        }
        CloudAction::Show { place, json } => {
            let mut cfg = existing(paths)?;
            let had_phone = cfg.phone_has_link;
            place.apply(&mut cfg);
            store(paths, Some(&cfg))?;
            if json {
                return print_json(Some(&cfg));
            }
            println!("[OK]   Cloud sessions appear {}.", place.sentence());
            if cfg.phone_has_link && !had_phone {
                print_phone_link(&cfg)?;
            }
            if had_phone && !cfg.phone_has_link {
                println!("A phone that has the link keeps it. Remove Cloud in its settings, or it is alerted twice.");
            }
        }
        CloudAction::Add { link } => {
            let link = CloudLink::from_phone_uri(&match link {
                Some(link) => link,
                None => ask_for_link(&mut std::io::stdin().lock())?,
            })?;
            if cloud::load_config(paths)?.is_some_and(|c| c.link != link) {
                bail!("this computer has another cloud link; remove it first with `herdall cloud off`");
            }
            // The link came from a phone, so the phone reads the board and is alerted already.
            store(paths, Some(&CloudConfig { link, show_here: true, phone_has_link: true }))?;
            println!("[OK]   Cloud sessions appear {}.", ShowOn::Both.sentence());
        }
        CloudAction::Off => {
            let cfg = existing(paths)?;
            let board = cfg.link.viewer()?;
            runtime()?
                .block_on(async { board.close_board(&cloud::http_client()?).await })
                .context("the link still works, because the relay could not be told; try again")?;
            store(paths, None)?;
            println!("[OK]   Cloud sessions are off everywhere, and the ones at the relay are deleted.");
        }
        CloudAction::Install => {
            let bin = resolve_binary_path(paths, None, false, false, false)?;
            crate::hooks::claude_version::detect_and_store(home, paths);
            install_hooks(&HookActionOptions {
                home_dir: home.to_path_buf(),
                herdall_paths: paths.clone(),
                binary_path: bin.clone(),
                agents: vec![AgentKind::Claude],
                dry_run: false,
                may_write_documents: false,
            })?;
            install_cloud_start_hook(home, paths, &bin)?;
            println!("[OK]   Claude Code sessions on this machine start Herdall.");
        }
        CloudAction::Start => start(paths),
    }
    Ok(())
}

/// Whoever has the link can read the cloud sessions, so it should not have to be an argument.
fn ask_for_link(input: &mut impl BufRead) -> Result<String> {
    if std::io::stdin().is_terminal() {
        eprint!("Paste the cloud link (herdall://cloud?...) and press Enter: ");
    }
    let mut line = String::new();
    input.read_line(&mut line).context("the cloud link could not be read")?;
    if line.trim().is_empty() {
        bail!("no cloud link was given");
    }
    Ok(line)
}

fn new_config(paths: &HerdallPaths) -> Result<CloudConfig> {
    let relay = load_relay_config_raw(paths)?.map(|c| c.normalized_url());
    Ok(CloudConfig {
        link: CloudLink::generate(relay.as_deref().unwrap_or(crate::relay::DEFAULT_RELAY_URL))?,
        show_here: true,
        phone_has_link: false,
    })
}

fn existing(paths: &HerdallPaths) -> Result<CloudConfig> {
    cloud::load_config(paths)?.context("cloud sessions are off; `herdall cloud on` turns them on")
}

/// What to paste into the settings of the cloud environment.
pub fn setup_script() -> &'static str {
    "curl -fsSL https://raw.githubusercontent.com/Herdall-Dev/herdall-releases/main/scripts/install-linux.sh | sh\n\
     \"$HOME/.herdall/bin/herdall\" cloud install || true"
}

fn allowed_domain(cfg: &CloudConfig) -> &str {
    cfg.link.relay_url.trim_start_matches("https://")
}

fn variable(cfg: &CloudConfig) -> Result<String> {
    Ok(format!("{MACHINE_LINK_ENV}={}", cfg.link.machine_link()?.encode()))
}

/// The state and everything the user has to paste, for the Mac app.
fn status_json(cfg: Option<&CloudConfig>) -> Result<Value> {
    let Some(cfg) = cfg else {
        return Ok(json!({ "on": false }));
    };
    let mut status = json!({
        "on": true,
        "show": ShowOn::of(cfg),
        "allowed_domain": allowed_domain(cfg),
        "variable": variable(cfg)?,
        "setup_script": setup_script(),
    });
    if cfg.phone_has_link {
        status["phone_link"] = cfg.link.phone_uri().into();
    }
    Ok(status)
}

fn print_json(cfg: Option<&CloudConfig>) -> Result<()> {
    println!("{}", status_json(cfg)?);
    Ok(())
}

fn print_setup(cfg: &CloudConfig) -> Result<()> {
    println!("[OK]   Cloud sessions appear {}.\n", ShowOn::of(cfg).sentence());
    println!("Open claude.ai/code, edit your cloud environment and fill in:\n");
    println!("1. Network access: Limited, with this allowed domain. Leave package managers allowed.\n\n   {}\n", allowed_domain(cfg));
    println!("2. Environment variables\n");
    println!("   {}\n", variable(cfg)?);
    println!("3. Setup script\n");
    for line in setup_script().lines() {
        println!("   {line}");
    }
    println!("\nNew sessions in that environment then appear by themselves.");
    println!("Whoever has the variable can add sessions to your list, but cannot read them.");
    if cfg.phone_has_link {
        print_phone_link(cfg)?;
    }
    Ok(())
}

fn print_phone_link(cfg: &CloudConfig) -> Result<()> {
    let uri = cfg.link.phone_uri();
    println!("\nScan this with Herdall on your phone. Whoever has it can read your cloud sessions.\n");
    println!("{}", render_qr_terminal(&uri, true, terminal_columns())?);
    println!("{uri}");
    Ok(())
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_current_thread().enable_all().build()?)
}

/// Through the daemon, so that it takes effect at once; without one, for its next start.
fn store(paths: &HerdallPaths, cfg: Option<&CloudConfig>) -> Result<()> {
    if send_ping(&paths.socket_path()).is_err() {
        return cloud::save_config(paths, cfg);
    }
    let token = paths.read_token()?;
    let url = format!("{}/v1/admin/cloud", api_base(resolve_port(paths, None)));
    let status = runtime()?.block_on(async {
        let resp = local_http_client()?.put(url).bearer_auth(token).json(&cfg).send().await?;
        anyhow::Ok(resp.status())
    })?;
    match status.as_u16() {
        200 => Ok(()),
        404 | 405 => bail!("the running daemon is older than this command; restart it first"),
        _ => bail!("the daemon answered {status}"),
    }
}

/// Runs inside a hook: silent, because Claude reads what a SessionStart hook prints, and never in
/// the way of the session.
fn start(paths: &HerdallPaths) {
    let Ok(raw) = std::env::var(MACHINE_LINK_ENV) else {
        return;
    };
    if send_ping(&paths.socket_path()).is_err() {
        if let Err(e) = MachineLink::decode(&raw).and_then(|_| spawn_daemon()) {
            eprintln!("herdall: {e:#}");
            return;
        }
        let deadline = Instant::now() + START_TIMEOUT;
        while send_ping(&paths.socket_path()).is_err() {
            if Instant::now() > deadline {
                eprintln!("herdall: the daemon did not start in time");
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    // The regular hook ran next to this one and may have found no daemon yet.
    let _ = run_emit(AgentKind::Claude, "SessionStart".to_string());
}

fn spawn_daemon() -> Result<()> {
    let mut command = Command::new(std::env::current_exe()?);
    command
        .args(["daemon", "--foreground", "--cloud", "--port", "0"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: `setsid` is async-signal-safe and touches no memory of this process.
    unsafe {
        command.pre_exec(|| {
            // The daemon must outlive the hook, whose whole process group may be killed.
            libc::setsid();
            Ok(())
        });
    }
    command.spawn().context("the daemon could not be started")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_says_what_to_paste_and_gives_the_phone_link_only_to_phones() {
        assert_eq!(status_json(None).unwrap(), json!({ "on": false }));

        let link = CloudLink::generate("https://relay.example.com").unwrap();
        let mut cfg = CloudConfig { link, show_here: true, phone_has_link: false };
        for (place, name) in [(ShowOn::Computer, "computer"), (ShowOn::Phone, "phone"), (ShowOn::Both, "both")] {
            place.apply(&mut cfg);
            let mut expected = json!({
                "on": true,
                "show": name,
                "allowed_domain": "relay.example.com",
                "variable": format!("HERDALL_CLOUD_LINK={}", cfg.link.machine_link().unwrap().encode()),
                "setup_script": setup_script(),
            });
            if place != ShowOn::Computer {
                expected["phone_link"] = cfg.link.phone_uri().into();
            }
            let status = status_json(Some(&cfg)).unwrap();
            assert_eq!(status, expected);
            assert_eq!(status.to_string().contains(&cfg.link.key), place != ShowOn::Computer);
        }
    }

    #[test]
    fn a_link_can_be_pasted_instead_of_given_as_an_argument() {
        let link = CloudLink::generate("https://relay.example.com").unwrap();
        let mut pasted = std::io::Cursor::new(format!("{}\n", link.phone_uri()));
        let read = CloudLink::from_phone_uri(&ask_for_link(&mut pasted).unwrap()).unwrap();
        assert!(read == link);
        assert!(ask_for_link(&mut std::io::Cursor::new("")).is_err());
    }
}
