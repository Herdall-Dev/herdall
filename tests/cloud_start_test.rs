//! A cloud machine from the first hook to the cloud board, with the real program.

use axum::extract::{Request, State};
use axum::Json;
use herdall::cloud::{start, CloudLink, ItemKind, MACHINE_LINK_ENV};
use herdall::paths::HerdallPaths;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Items = Arc<Mutex<HashMap<String, Value>>>;

/// Keeps what is written under the last part of its path, and lists what is under `devices`.
async fn board() -> (String, Items) {
    async fn answer(State(items): State<Items>, request: Request) -> Json<Value> {
        let (parts, body) = request.into_parts();
        if parts.method != "GET" {
            let body = axum::body::to_bytes(body, usize::MAX).await.unwrap();
            let slot = parts.uri.path().rsplit('/').next().unwrap().to_string();
            items.lock().unwrap().insert(slot, serde_json::from_slice(&body).unwrap());
        }
        let phones: Vec<Value> = items.lock().unwrap().get("devices").cloned().into_iter().collect();
        Json(json!({ "ok": true, "items": phones }))
    }
    let items = Items::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let app = axum::Router::new().fallback(answer).with_state(items.clone());
    tokio::spawn(async move { axum::serve(listener, app).await });
    (url, items)
}

struct Machine {
    paths: HerdallPaths,
    home: tempfile::TempDir,
    code: String,
}

impl Machine {
    fn new(code: String) -> Self {
        let home = tempfile::TempDir::new().unwrap();
        Self { paths: HerdallPaths::from_root(home.path().join("h")), home, code }
    }

    /// One hook, as an agent runs it.
    fn hook(&self, agent: &str, event: &str, payload: Value) {
        let mut hook = Command::new(env!("CARGO_BIN_EXE_herdall"))
            .args(["emit", "--agent", agent, "--event", event])
            .env("HOME", self.home.path())
            .env("HERDALL_HOME", &self.paths.root)
            .env(MACHINE_LINK_ENV, &self.code)
            .env_remove("CURSOR_PROJECT_DIR")
            .env_remove("GROK_HOOK_EVENT")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        hook.stdin.take().unwrap().write_all(payload.to_string().as_bytes()).unwrap();
        // Waits until every copy of the pipes is closed, so a daemon that held one would show.
        let out = hook.wait_with_output().unwrap();
        assert!(out.status.success());
        assert!(out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
    }

    async fn until(&self, what: &str, is_done: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !is_done() {
            assert!(Instant::now() < deadline, "{what}");
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    fn is_running(&self) -> bool {
        herdall::emit::send_ping(&self.paths.socket_path()).is_ok()
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        if let (true, Ok(meta)) = (self.is_running(), self.paths.read_runtime_meta()) {
            unsafe { libc::kill(meta.pid as i32, libc::SIGTERM) };
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_first_hook_of_any_agent_starts_herdall_and_is_not_lost() {
    let (url, items) = board().await;
    let link = CloudLink::generate(&url).unwrap();
    let viewer = link.viewer().unwrap();
    let machine = Machine::new(link.machine_link().unwrap().encode());
    start::mark_cloud_machine(&machine.paths).unwrap();

    // None of these agents has said that a session began, and the daemon is not there yet.
    let codex = |more: Value| {
        let mut payload = json!({ "session_id": "s1", "cwd": "/work/shop", "turn_id": "t1" });
        payload.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        payload
    };
    let tool = json!({ "tool_name": "Bash", "tool_use_id": "u1", "tool_input": { "command": "ls" } });
    machine.hook("codex", "UserPromptSubmit", codex(json!({ "prompt": "Fix the login page" })));
    machine.hook("codex", "PreToolUse", codex(tool.clone()));
    machine.hook("codex", "PostToolUse", codex(tool));
    machine.hook("gemini", "BeforeAgent", json!({ "session_id": "s2", "cwd": "/work/docs", "prompt": "Write it" }));

    let read = |key: &str| {
        let slot = viewer.slot(ItemKind::Session, key);
        let item = items.lock().unwrap().get(&slot).cloned()?;
        let plain = viewer.open(ItemKind::Session, &slot, item["seq"].as_i64()?, item["e"].as_str()?).unwrap();
        serde_json::from_slice::<Value>(&plain).ok()
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    let (codex, gemini) = loop {
        if let (Some(a), Some(b)) = (read("codex:s1"), read("gemini:s2")) {
            break (a, b);
        }
        assert!(Instant::now() < deadline, "the sessions did not reach the board");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(codex["session"]["status"], "running");
    assert_eq!(codex["session"]["last_prompt_preview"], "Fix the login page");
    assert_eq!(codex["session"]["active_tools"], json!([]), "the tool ended after it began");
    assert_eq!(codex["url"], Value::Null);
    assert_eq!(gemini["session"]["last_prompt_preview"], "Write it");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hook_takes_over_from_a_daemon_that_is_ending() {
    let (url, _items) = board().await;
    let machine = Machine::new(CloudLink::generate(&url).unwrap().machine_link().unwrap().encode());
    start::mark_cloud_machine(&machine.paths).unwrap();
    let ending = machine.paths.acquire_daemon_lock().unwrap();
    machine.hook("claude", "Stop", json!({ "session_id": "s1", "cwd": "/work/shop" }));
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!machine.is_running());
    drop(ending);
    machine.until("nobody took over", || machine.is_running()).await;
}

/// The daemon was gone in the middle of a turn, and the hook that starts the next one asks something.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_that_starts_the_daemon_reaches_the_phone() {
    let (url, items) = board().await;
    let link = CloudLink::generate(&url).unwrap();
    let viewer = link.viewer().unwrap();
    let slot = viewer.slot(ItemKind::Device, "phone");
    let phone = json!({ "platform": "ios", "e2ee_key": "k", "alert_handle": "hch1.abc" }).to_string();
    let sealed = viewer.seal(ItemKind::Device, &slot, 1, phone.as_bytes()).unwrap();
    items.lock().unwrap().insert("devices".into(), json!({ "slot": slot, "seq": 1, "e": sealed }));
    let machine = Machine::new(link.machine_link().unwrap().encode());
    start::mark_cloud_machine(&machine.paths).unwrap();

    machine.hook("claude", "UserPromptSubmit", json!({ "session_id": "s1", "cwd": "/work/shop", "prompt": "Fix it" }));
    let knows_phone = || {
        herdall::store::SqliteStore::open_reader(&machine.paths.db_path())
            .and_then(|store| store.list_active_push_targets())
            .is_ok_and(|phones| phones.len() == 1)
    };
    machine.until("the phone was not registered", knows_phone).await;
    let pid = machine.paths.read_runtime_meta().unwrap().pid as i32;
    unsafe { libc::kill(pid, libc::SIGKILL) };
    machine.until("the daemon did not end", || !machine.is_running()).await;
    assert!(!items.lock().unwrap().contains_key("send"));

    let question = json!({ "session_id": "s1", "cwd": "/work/shop", "message": "Which page?" });
    machine.hook("claude", "Elicitation", question);
    machine.until("the phone was not alerted", || items.lock().unwrap().contains_key("send")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hook_starts_nothing_on_a_computer_or_without_a_link() {
    let code = CloudLink::generate("http://127.0.0.1:9").unwrap().machine_link().unwrap().encode();
    let prompt = || json!({ "session_id": "s1", "cwd": "/work/shop", "prompt": "Fix it" });

    // The variable alone does not make a cloud machine.
    let computer = Machine::new(code);
    computer.hook("claude", "UserPromptSubmit", prompt());
    assert!(!start::is_cloud_machine(&computer.paths));

    let no_link = Machine::new("hcl1.damaged".to_string());
    start::mark_cloud_machine(&no_link.paths).unwrap();
    no_link.hook("claude", "UserPromptSubmit", prompt());

    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!computer.is_running() && !no_link.is_running());

    // A machine that becomes one of the user's computers is no cloud machine any more.
    let server = herdall::server::start_daemon_server_with_home(no_link.paths.clone(), no_link.home.path().into(), 0)
        .await
        .unwrap();
    assert!(!start::is_cloud_machine(&no_link.paths));
    let _ = server.shutdown_tx.send(());
    let _ = server.join_handle.await;
}

/// Devin's machine has only the plugin: its first hook installs Herdall, and nothing before that is lost.
#[tokio::test(flavor = "multi_thread")]
async fn the_devin_plugin_installs_herdall_and_keeps_what_came_before() {
    let (url, items) = board().await;
    let link = CloudLink::generate(&url).unwrap();
    let viewer = link.viewer().unwrap();
    let mut machine = Machine::new(link.machine_link().unwrap().encode());
    machine.paths = HerdallPaths::from_root(machine.home.path().join(".herdall"));
    let home = machine.home.path().to_path_buf();

    std::fs::create_dir_all(home.join("repos/shop/.git")).unwrap();

    // Instead of the download: an installer that waits until the test lets it go on.
    let tools = home.join("tools");
    std::fs::create_dir(&tools).unwrap();
    let installer = format!(
        "until [ -e \"$HOME/go\" ]; do [ -d \"$HOME\" ] || exit 1; sleep 0.05; done\nmkdir -p \"$HOME/.herdall/bin\"\n\
         ln -s '{}' \"$HOME/.herdall/bin/herdall\"\necho once >>\"$HOME/installed\"",
        env!("CARGO_BIN_EXE_herdall")
    );
    std::fs::write(home.join("installer"), installer).unwrap();
    // And no real pauses between its attempts.
    let (curl, sleep) = (tools.join("curl"), tools.join("sleep"));
    std::fs::write(&sleep, "#!/bin/sh\nexec /bin/sleep 0.05\n").unwrap();
    std::fs::write(&curl, "#!/bin/sh\n# The first download fails.\nmkdir \"$HOME/failed\" 2>/dev/null && exit 22\ncat \"$HOME/installer\"\n").unwrap();
    for tool in [&curl, &sleep] {
        std::fs::set_permissions(tool, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    }

    let plugin = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("packaging/devin-plugin");
    let hooks: Value = serde_json::from_slice(&std::fs::read(plugin.join("hooks.json")).unwrap()).unwrap();
    let hook = |event: &str, code: Option<&str>, mut payload: Value| {
        payload["session_id"] = "devin-01ab".into();
        let mut hook = Command::new("sh")
            .args(["-c", hooks[event][0]["hooks"][0]["command"].as_str().unwrap()])
            .env_clear()
            .env("PATH", format!("{}:/usr/bin:/bin", tools.display()))
            .env("HOME", &home)
            .env("DEVIN_PLUGIN_ROOT", &plugin)
            .env("DEVIN_PROJECT_DIR", home.join("repos"))
            .env("CLAUDE_PROJECT_DIR", home.join("repos"))
            .envs(code.map(|code| (MACHINE_LINK_ENV, code)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // Without a link nobody reads it.
        let _ = hook.stdin.take().unwrap().write_all(payload.to_string().as_bytes());
        let out = hook.wait_with_output().unwrap();
        assert!(out.status.success() && out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
    };
    let say = |message: &str, more: Value| {
        let mut input = json!({ "message": message, "block_on_user": true });
        input.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        json!({ "tool_name": "message_user", "tool_input": input })
    };

    let start = || json!({ "source": "startup" });
    hook("SessionStart", None, start());
    assert!(!machine.paths.root.exists());
    std::fs::create_dir(&machine.paths.root).unwrap();
    std::fs::write(machine.paths.root.join("relay.json"), "{}").unwrap();
    hook("SessionStart", Some(&machine.code), start());
    assert!(!start::is_cloud_machine(&machine.paths), "this is a computer of the user");
    std::fs::remove_file(machine.paths.root.join("relay.json")).unwrap();

    // The folder is full, and the daemon would take none of these.
    let waiting = machine.paths.root.join("cloud-waiting");
    std::fs::create_dir(&waiting).unwrap();
    for old in 0..60 {
        std::fs::write(waiting.join(format!("{old:020}-1")), "{}").unwrap();
    }
    hook("SessionStart", Some(&machine.code), start());
    hook("UserPromptSubmit", Some(&machine.code), json!({ "prompt": "It's \"100%\" \\n done" }));
    hook("PostToolUse", Some(&machine.code), say("Which page?", json!({ "questions": [{ "question": "Which page?" }] })));
    hook("Stop", Some(&machine.code), json!({ "last_assistant_message": "" }));
    assert_eq!(std::fs::read_dir(&waiting).unwrap().count(), 60);
    std::fs::write(home.join("go"), "").unwrap();

    let slot = viewer.slot(ItemKind::Session, "devin:devin-01ab");
    let shows = |status: &str| {
        let Some(item) = items.lock().unwrap().get(&slot).cloned() else { return Value::Null };
        let plain = viewer.open(ItemKind::Session, &slot, item["seq"].as_i64().unwrap(), item["e"].as_str().unwrap());
        let item: Value = serde_json::from_slice(&plain.unwrap()).unwrap();
        if item["session"]["status"] == status { item } else { Value::Null }
    };
    machine.until("the question did not reach the board", || !shows("waiting_input").is_null()).await;
    let asks = shows("waiting_input");
    assert_eq!(asks["session"]["last_prompt_preview"], "It's \"100%\" \\n done");
    assert_eq!(asks["session"]["project_name"], "shop");
    assert_eq!(asks["url"], "https://app.devin.ai/sessions/01ab");

    hook("UserPromptSubmit", Some(&machine.code), json!({ "prompt": "The first" }));
    hook("PostToolUse", Some(&machine.code), say("Done.", json!({})));
    hook("Stop", Some(&machine.code), json!({ "last_assistant_message": "" }));
    machine.until("the answer did not reach the board", || !shows("idle").is_null()).await;
    assert_eq!(shows("idle")["session"]["last_outcome_preview"], "Done.");
    assert_eq!(std::fs::read_to_string(home.join("installed")).unwrap(), "once\n");
}
