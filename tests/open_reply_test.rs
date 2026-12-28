//! A message from Herdall into an open session, through the daemon and the real
//! `herdall reply-channel` command; this test plays the agent and its plugin.

use herdall::paths::HerdallPaths;
use herdall::server::start_daemon_server_with_home;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::Duration;

fn hook(paths: &HerdallPaths, event: &str, payload: Value) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_herdall"))
        .env("HERDALL_HOME", &paths.root)
        .args(["emit", "--agent", "claude", "--event", event])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(payload.to_string().as_bytes()).unwrap();
    assert!(child.wait().unwrap().success());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reply_becomes_the_next_turn_of_the_open_session() {
    let tmp = tempfile::Builder::new().prefix("hr").tempdir_in("/tmp").unwrap();
    let paths = HerdallPaths::from_root(tmp.path().join("h"));
    paths.ensure_dirs().unwrap();
    let home = tmp.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let server = start_daemon_server_with_home(paths.clone(), home, 0).await.unwrap();
    let base = format!("http://{}", server.http_addr);
    let token = paths.read_token().unwrap();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    let turn = json!({"session_id": "s1", "cwd": "/tmp", "prompt": "Plan it"});
    hook(&paths, "UserPromptSubmit", turn);
    hook(&paths, "Stop", json!({"session_id": "s1", "cwd": "/tmp", "last_assistant_message": "Shall I?"}));

    let mut plugin = Command::new(env!("CARGO_BIN_EXE_herdall"))
        .env("HERDALL_HOME", &paths.root)
        .args(["reply-channel", "--agent", "claude"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut to_daemon = plugin.stdin.take().unwrap();
    let mut from_daemon = BufReader::new(plugin.stdout.take().unwrap());
    writeln!(to_daemon, r#"{{"type":"state","session_id":"s1","status":"idle","last_turn_at":1}}"#).unwrap();

    let route_is = async |wanted: &str| {
        for _ in 0..100 {
            let sessions: Value = client
                .get(format!("{base}/v1/sessions"))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            if sessions["sessions"][0]["reply_route"] == wanted {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the route did not become {wanted}");
    };
    let reply = |text: &str| {
        client
            .post(format!("{base}/v1/session/reply"))
            .bearer_auth(&token)
            .json(&json!({"session_key": "claude:s1", "text": text}))
            .send()
    };
    let refused = async |text: &str, status: u16, code: &str| {
        let response = reply(text).await.unwrap();
        assert_eq!(response.status(), status, "{text}");
        assert_eq!(response.headers()["x-herdall-error-code"], code, "{text}");
    };

    // The plugin still listens in a window that was open when replies were switched off.
    route_is("setup").await;
    refused("Onaylıyorum", 400, "not_listening").await;

    let config: Value = client
        .post(format!("{base}/v1/admin/handoff-config"))
        .bearer_auth(&token)
        .json(&json!({"open_reply_enabled": true}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!((&config["open_reply_enabled"], &config["allow_remote_open_reply"]), (&json!(true), &json!(false)));
    route_is("open").await;
    refused(&"a".repeat(8_001), 400, "text_too_long").await;
    // Long letters count as one each: the text arrives, and only its length decides.
    refused(&"🎉".repeat(8_001), 400, "text_too_long").await;
    refused("/compact", 400, "text_is_command").await;

    // Delivered means: the agent said that the turn began. A second message does not get in beside it.
    let first = tokio::spawn(reply("Onaylıyorum\n\"devam\""));
    let mut line = String::new();
    from_daemon.read_line(&mut line).unwrap();
    let prompt: Value = serde_json::from_str(&line).unwrap();
    assert_eq!((&prompt["session_id"], &prompt["text"]), (&json!("s1"), &json!("Onaylıyorum\n\"devam\"")));
    refused("çift tık", 429, "too_busy").await;
    writeln!(to_daemon, r#"{{"type":"result","id":{},"outcome":"started"}}"#, prompt["id"]).unwrap();
    let answer: Value = first.await.unwrap().unwrap().json().await.unwrap();
    assert_eq!((&answer["ok"], &answer["delivery"]), (&json!(true), &json!("open_session")));

    writeln!(to_daemon, r#"{{"type":"state","session_id":"s1","status":"idle","stopped":true}}"#).unwrap();
    route_is("stopped").await;
    refused("Devam", 400, "reply_refused").await;

    // The window closes. The hook's process (this test) is alive, so the session is not "closed".
    drop(to_daemon);
    assert!(plugin.wait().unwrap().success());
    route_is("setup").await;
    refused("Devam", 400, "not_listening").await;
    drop(server);
}

/// Skipped when node is not installed.
#[test]
fn the_opencode_and_cline_plugins_say_started_only_for_their_own_message() {
    use std::os::unix::fs::PermissionsExt;
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipping: node is not installed");
        return;
    }
    let tmp = tempfile::TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let paths = HerdallPaths::from_root(home.join(".herdall"));
    paths.ensure_dirs().unwrap();
    let on = json!({"open_reply_enabled": true}).to_string();
    std::fs::write(paths.handoff_config_path(), on).unwrap();
    // The fake command: `emit` is swallowed, `reply-channel` is two files.
    let bin = paths.installed_binary_path();
    std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
    std::fs::write(
        &bin,
        "#!/bin/sh\n[ \"$1\" = reply-channel ] || { cat >/dev/null; exit 0; }\n: >> \"$FAKE_DIR/in\"\ntail -f \"$FAKE_DIR/in\" &\ncat >> \"$FAKE_DIR/out\"\nkill $!\n",
    )
    .unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

    herdall::hooks::install_hooks(&herdall::hooks::HookActionOptions {
        home_dir: home.clone(),
        herdall_paths: paths.clone(),
        binary_path: bin,
        agents: vec![herdall::protocol::AgentKind::Opencode, herdall::protocol::AgentKind::Cline],
        dry_run: false,
        may_write_documents: false,
    })
    .unwrap();
    herdall::hooks::reply_plugins::sync(&home, &paths, true);

    let opencode = home.join(".config/opencode/plugins/herdall.js");
    let cline = home.join(".cline/plugins/herdall.js");
    for (mode, plugin, expected) in [
        ("v1", &opencode, json!([{"path": {"id": "s"}, "body": {
            "parts": [{"type": "text", "text": "Onaylıyorum"}],
            "agent": "plan", "model": {"providerID": "p", "modelID": "m"}
        }}])),
        ("v2", &opencode, json!([{
            "sessionID": "here", "id": "msg_herdallm1", "text": "Onaylıyorum",
            "delivery": "queue", "metadata": {"source": "herdall"}
        }])),
        ("cline", &cline, json!([{"name": "queue_message", "prompt": "Onaylıyorum\n\"tırnak\""}])),
    ] {
        let dir = tmp.path().join(mode);
        std::fs::create_dir_all(&dir).unwrap();
        // Node reads `.js` as a module only by its content; `.mjs` works in every version.
        let module = dir.join("plugin.mjs");
        std::fs::copy(plugin, &module).unwrap();
        let out = Command::new("node")
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/reply_plugin_harness.mjs"))
            .args([module.as_path(), std::path::Path::new(mode), dir.as_path()])
            .env("FAKE_DIR", &dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "{mode}: {}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(serde_json::from_slice::<Value>(&out.stdout).unwrap(), expected, "{mode}");
    }

    herdall::hooks::reply_plugins::sync(&home, &paths, false);
    assert!(!cline.exists());
}

/// Without the Mac app: `herdall replies`, with the service running and without it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_command_line_gives_and_takes_only_the_right_to_reply() {
    use herdall::handoff::{load_handoff_config, save_handoff_config, HandoffConfig};
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::Builder::new().prefix("hr").tempdir_in("/tmp").unwrap();
    let home = tmp.path().join("home");
    let paths = HerdallPaths::from_root(home.join(".herdall"));
    paths.ensure_dirs().unwrap();
    let bin = paths.installed_binary_path();
    std::fs::write(&bin, "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o700)).unwrap();
    // An agent with a plugin of ours that needs no other program.
    herdall::hooks::sync_agent_hooks(&home, &paths, &bin, &[herdall::protocol::AgentKind::Cline], false).unwrap();
    let plugin = home.join(".cline/plugins/herdall.js");
    let old = HandoffConfig {
        allow_remote_idle_reply: true,
        allow_remote_open_reply: true, // left from another time
        approved_device_ids: ["tablet".to_string()].into(),
        allowed_repo_roots: ["/tmp".to_string()].into(),
        ..Default::default()
    };
    save_handoff_config(&paths, &old).unwrap();
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_herdall"))
            .env("HOME", &home)
            .env("HERDALL_HOME", &paths.root)
            .arg("replies")
            .args(args)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
        (out.status.success(), text)
    };

    for is_running in [true, false] {
        let server = if is_running {
            Some(start_daemon_server_with_home(paths.clone(), home.clone(), 0).await.unwrap())
        } else {
            None
        };
        if is_running {
            let db = herdall::store::SqliteStore::open_rw(&paths.db_path()).unwrap();
            for id in ["phone", "tablet"] {
                db.insert_paired_device(id, &format!("My {id}"), "ios", &format!("hash-{id}"), None, 1).unwrap();
            }
        }
        let rights = |id: &str| {
            let cfg = load_handoff_config(&paths);
            (cfg.can_device_open_reply(id), cfg.can_device_idle_reply(id))
        };

        let (ok, text) = run(&[]);
        assert!(ok && text.contains("Replies to open sessions: off"), "{text}");
        assert!(!run(&["allow-device", "phone"]).0, "the main switch is off");
        assert!(!plugin.exists());

        let (ok, text) = run(&["enable"]);
        assert!(ok, "{text}");
        assert!(plugin.exists());
        assert_eq!(rights("tablet"), (false, true), "an old right does not wake up");

        let (ok, text) = run(&["allow-device", "nobody"]);
        assert!(!ok && text.contains("no paired phone"), "{text}");
        assert!(run(&["allow-device", "phone"]).0);
        assert_eq!((rights("phone"), rights("tablet")), ((true, false), (false, true)));
        let (_, text) = run(&["status"]);
        assert!(text.contains("may reply      My phone") && text.contains("may not reply  My tablet"), "{text}");

        assert!(run(&["allow-device", "tablet"]).0 && run(&["revoke-device", "tablet"]).0);
        assert_eq!((rights("phone"), rights("tablet")), ((true, false), (false, true)));
        let (ok, text) = run(&["revoke-device", "phnoe"]);
        assert!(!ok && text.contains("no paired phone"), "a slip must not look like success: {text}");
        // A second `enable` takes nothing away.
        assert!(run(&["enable"]).0);
        assert_eq!(rights("phone"), (true, false));

        assert!(run(&["disable"]).0);
        assert!(!plugin.exists());
        assert_eq!((rights("phone"), rights("tablet")), ((false, false), (false, true)));

        if let Some(server) = server {
            // A daemon that runs but does not answer here: nothing is written behind its back.
            let (ok, text) = run(&["enable", "--port", "1"]);
            assert!(!ok && text.contains("did not answer"), "{text}");
            assert!(!load_handoff_config(&paths).open_reply_enabled);
            let _ = server.shutdown_tx.send(());
            server.join_handle.await.unwrap().unwrap();
        }
    }

    // A service from before replies existed takes any setting and says nothing about it.
    let _ = std::fs::remove_file(paths.socket_path());
    let _socket = std::os::unix::net::UnixListener::bind(paths.socket_path()).unwrap();
    let http = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = http.local_addr().unwrap().port().to_string();
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for mut stream in http.incoming().flatten() {
            let mut request = [0; 4096];
            let n = stream.read(&mut request).unwrap_or(0);
            let is_known = String::from_utf8_lossy(&request[..n]).contains("/v1/admin/handoff-config");
            let status = if is_known { "200 OK" } else { "404 Not Found" };
            let _ = write!(stream, "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{{}}");
        }
    });
    for command in ["enable", "status"] {
        let (ok, text) = run(&[command, "--port", &port]);
        assert!(!ok && text.contains("service restart") && !text.contains("[OK]"), "{command}: {text}");
    }
}
