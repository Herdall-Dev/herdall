//! `herdall cloud`: the link for sessions on cloud machines (`crate::cloud`). `on`, `show`, `add`
//! and `off` are for the user's own computer, `install` for the cloud machine.

use super::{api_base, local_http_client, resolve_port};
use crate::bridge::pairing::{render_qr_terminal, terminal_columns};
use crate::cloud::{self, CloudConfig, CloudLink, MachineLink, MACHINE_LINK_ENV};
use crate::emit::{run_emit, send_ping};
use crate::hooks::{install_hooks, resolve_binary_path, HookActionOptions, ALL_HOOK_AGENTS, CODEX_RETRUST_NOTICE};
use crate::paths::HerdallPaths;
use crate::protocol::AgentKind;
use crate::relay::load_relay_config_raw;
use anyhow::{bail, Context, Result};
use clap::{Subcommand, ValueEnum};
use serde::Serialize;
use serde_json::{json, Value};
use std::io::{BufRead, IsTerminal};
use std::path::Path;
use std::time::{Duration, Instant};

/// How long a daemon may take to write its last states and end.
const STOP_TIMEOUT: Duration = Duration::from_secs(8);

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
    /// On a cloud machine: set up the coding agents there (for the environment's setup script)
    Install {
        /// Only these, for example claude,codex. Better left out: the script may run before the
        /// agents are installed
        #[arg(long, value_delimiter = ',')]
        agents: Option<Vec<AgentKind>>,
    },
    /// Machines that 1.4.0 set up run this in a hook of Claude Code
    #[command(hide = true)]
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
        CloudAction::Install { agents } => {
            let agents = agents.unwrap_or_else(|| ALL_HOOK_AGENTS.to_vec());
            install(paths, home, &resolve_binary_path(paths, None, false, false, false)?, &agents)?;
        }
        CloudAction::Start => {
            if cloud::start::has_link() && send_ping(&paths.socket_path()).is_err() {
                cloud::start::mark_cloud_machine(paths)?;
            }
            let _ = run_emit(AgentKind::Claude, "SessionStart".to_string());
        }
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

/// The entry of Herdall's plugin in Devin's plugin manifest. Only there a plugin can get a secret.
pub fn devin_plugin() -> &'static str {
    r#"{
  "source": "git-subdir",
  "url": "https://github.com/Herdall-Dev/herdall-releases.git",
  "path": "plugins/devin",
  "env": { "HERDALL_CLOUD_LINK": "secret:personal:HERDALL_CLOUD_LINK" }
}"#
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
        "devin_plugin": devin_plugin(),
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
    println!("Cloud machines need this variable and this script. Devin needs a plugin instead of the script.\n");
    println!("   {}\n", variable(cfg)?);
    for line in setup_script().lines() {
        println!("   {line}");
    }
    println!("\n{}", setup_steps(allowed_domain(cfg)));
    println!("Whoever has the variable can add sessions to your list, but cannot read them.");
    if cfg.phone_has_link {
        print_phone_link(cfg)?;
    }
    Ok(())
}

/// Where the variable and the script go.
fn setup_steps(domain: &str) -> String {
    format!(
        "\
Claude Code on the web: open claude.ai/code and edit your cloud environment.
  1. Network access: Limited, allowed domain {domain}. Leave package managers allowed.
  2. Environment variables: the variable.
  3. Setup script: the script.
  New sessions in that environment then appear by themselves.

Cursor and Grok Build: open grok.com/dashboard/cloud-agents and edit your environment.
  1. Platform: Ubuntu or macOS. Herdall does not run on Windows.
  2. Install script: the script, below what is there already.
  3. Network access: only if you limit it, choose Default + allowlist and add {domain}.
  4. On the Secrets page of the dashboard, not in the environment: a user secret of the type
     Runtime Secret. Its name is {MACHINE_LINK_ENV}, its value is what follows the = sign.
  Agents that you start after the next successful Build then appear by themselves.
  If you cannot edit the environment, .cursor/environment.json in your repository sets it up:
  add the script to \"install\" there.

Devin: open app.devin.ai.
  1. On app.devin.ai/secrets, add a secret: type Key-value, scope Only me. Leave Require approval
     off. Its name is {MACHINE_LINK_ENV}, its value is what follows the = sign.
  2. On app.devin.ai/customize: Myself, Plugins, gear, Edit manifest. Add this between the
     brackets of \"requiredPlugins\". If a plugin is there already, put a comma between the two.

{}

  3. Only if a security profile limits the network, an admin has to allow {domain},
     github.com, raw.githubusercontent.com and release-assets.githubusercontent.com in it.
  New cloud sessions then appear by themselves.

A server or codespace of your own: set the variable for your agents and run the script once.
",
        devin_plugin().lines().map(|line| format!("     {line}")).collect::<Vec<_>>().join("\n")
    )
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

/// Every agent on this machine reports to the cloud board from now on. The daemon starts with the
/// first hook (`cloud::start`).
fn install(paths: &HerdallPaths, home: &Path, bin: &Path, agents: &[AgentKind]) -> Result<()> {
    let is_running = send_ping(&paths.socket_path()).is_ok();
    // Only the daemon of a paired computer writes the relay settings. One that 1.4.0 started for the
    // cloud left no mark.
    if is_running && !cloud::start::is_cloud_machine(paths) && load_relay_config_raw(paths)?.is_some() {
        bail!("Herdall already runs here as one of your computers; pair your phone with it instead");
    }
    crate::hooks::claude_version::detect_and_store(home, paths);
    let mut failed = 0;
    for agent in agents {
        let done = install_hooks(&HookActionOptions {
            home_dir: home.to_path_buf(),
            herdall_paths: paths.clone(),
            binary_path: bin.to_path_buf(),
            agents: vec![*agent],
            dry_run: false,
            may_write_documents: false,
        });
        // A damaged file of one agent is no reason to leave out the others.
        if let Err(e) = done {
            failed += 1;
            eprintln!("[WARN] {agent} is not set up: {e:#}");
        }
    }
    if failed == agents.len() {
        bail!("no agent could be set up");
    }
    cloud::start::mark_cloud_machine(paths)?;
    if is_running {
        stop_daemon(paths)?;
    }
    println!("[OK]   Coding agents on this machine start Herdall.");
    if agents.contains(&AgentKind::Codex) {
        println!("       Codex: {CODEX_RETRUST_NOTICE}");
    }
    match std::env::var(MACHINE_LINK_ENV) {
        Ok(raw) => {
            if let Err(e) = MachineLink::decode(&raw) {
                println!("[WARN] {e:#}. Copy it again from `herdall cloud on`.");
            }
        }
        // Cursor gives a user's secrets to its agents, but not to the Build that runs this.
        Err(_) => println!("       They need {MACHINE_LINK_ENV} in their environment. It need not be set here."),
    }
    Ok(())
}

/// The daemon of an earlier setup has the old program and the old link. The next hook starts another.
fn stop_daemon(paths: &HerdallPaths) -> Result<()> {
    let old = paths.read_runtime_meta()?;
    let pid = i32::try_from(old.pid)?;
    // SAFETY: it only sends a signal. The daemon that wrote this number just answered.
    unsafe { libc::kill(pid, libc::SIGTERM) };
    let deadline = Instant::now() + STOP_TIMEOUT;
    // A hook can start the next daemon before the lock is seen free here.
    let has_next = || paths.read_runtime_meta().is_ok_and(|now| now.daemon_epoch != old.daemon_epoch);
    while !has_next() && paths.acquire_daemon_lock().is_err() {
        if Instant::now() > deadline {
            bail!("the daemon of the earlier setup does not end (process {pid})");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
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
                "devin_plugin": devin_plugin(),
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
    fn the_steps_name_what_to_fill_in_everywhere() {
        let steps = setup_steps("relay.example.com");
        assert_eq!(steps.matches("relay.example.com").count(), 3);
        let words = steps.split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(words.matches("name is HERDALL_CLOUD_LINK").count(), 2);
        let entry: Value = serde_json::from_str(devin_plugin()).unwrap();
        assert_eq!(entry["env"][MACHINE_LINK_ENV], format!("secret:personal:{MACHINE_LINK_ENV}"));
        assert!(devin_plugin().lines().all(|line| steps.contains(line)));
        assert!(steps.lines().all(|line| line.len() <= 100), "{steps}");
    }

    #[test]
    fn a_damaged_file_of_one_agent_does_not_leave_out_the_others() {
        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path();
        let paths = HerdallPaths::from_root(home.join(".herdall"));
        let codex = home.join(".codex/hooks.json");
        std::fs::create_dir_all(codex.parent().unwrap()).unwrap();
        std::fs::write(&codex, "{ damaged").unwrap();
        let bin = Path::new("/opt/herdall");

        assert!(install(&paths, home, bin, &[AgentKind::Codex]).is_err());
        assert!(!cloud::start::is_cloud_machine(&paths));
        install(&paths, home, bin, ALL_HOOK_AGENTS).unwrap();
        assert!(cloud::start::is_cloud_machine(&paths));
        assert_eq!(std::fs::read_to_string(&codex).unwrap(), "{ damaged");
        for status in crate::hooks::check_hooks(home) {
            assert!(status.installed || status.agent == AgentKind::Codex, "{:?}", status.agent);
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
