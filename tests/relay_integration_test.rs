use axum::routing::post;
use axum::{Json, Router};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use herdall::a2ui::projector::MissionControlProjector;
use herdall::apns::{ApnsDispatcher, RegisterPushTokensPayload, validate_and_store_push_tokens};
use herdall::bridge::pairing::PairingManager;
use herdall::bridge::tls::load_or_create_tls_identity;
use herdall::bridge::DetectedEndpoints;
use herdall::engine::SessionEngine;
use herdall::paths::HerdallPaths;
use herdall::protocol::{
    AgentKind, AgentQuota, EnvHints, QuotaWindow, RawHookEnvelope, UsageHint,
};
use herdall::relay::client::{run_relay_client, RelayClientContext};
use herdall::relay::crypto::{
    compute_c_mac, compute_h_mac, compute_revocation_proof, decode_b64url_12, decode_b64url_32,
    decode_b64url_65_p256_pub, decrypt_fcm_envelope, decrypt_pair_response, derive_session_keys,
    encrypt_pair_request, random_bytes, EphemeralP256, SessionCipher,
};
use herdall::relay::{save_relay_config, RelayConfig, RelayHandle};
use herdall::store::SqliteStore;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tempfile::TempDir;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::Message;

fn test_dispatcher(paths: &HerdallPaths, relay: &RelayHandle) -> Arc<ApnsDispatcher> {
    Arc::new(ApnsDispatcher::from_paths_with_relay(
        paths,
        paths.db_path(),
        "Test Mac".into(),
        relay.subscribe(),
    ))
}

#[test]
fn projector_set_detail_session_emits_delete_surface_and_resets() {
    let mut proj = MissionControlProjector::new("Mac", "epoch-1", None);
    assert!(proj.set_detail_session(Some("claude:s1".into())).is_none());
    assert_eq!(proj.watched_detail_session(), Some("claude:s1"));

    // Before detail_created is true, switching emits no deleteSurface
    assert!(proj.set_detail_session(Some("claude:s2".into())).is_none());
    assert_eq!(proj.watched_detail_session(), Some("claude:s2"));

    // Once created, switching to None emits deleteSurface for old key
    let snap = herdall::protocol::SessionSnapshot {
        session_key: "claude:s2".into(),
        agent: AgentKind::Claude,
        surface: herdall::protocol::AgentSurface::Desktop,
        project_name: "herdall".into(),
        project_root: Some("/tmp/herdall".into()),
        cwd: Some("/tmp/herdall".into()),
        git_branch: Some("main".into()),
        status: herdall::protocol::SessionStatus::Running,
        model: None,
        seq: 1,
        turn_seq: 1,
        active_tools: vec![],
        waiting: None,
        active_subagents: vec![],
        files_touched: vec![],
        last_prompt_preview: None,
        last_tool_summary: None,
        last_tool_duration_ms: None,
        last_outcome_preview: None,
        last_error: None,
        started_at_ms: 1000,
        status_changed_at_ms: 1000,
        last_event_at_ms: 1000,
        turn_started_at_ms: Some(1000),
        last_turn_duration_ms: None,
        last_termination_reason: None,
        pinned: false,
        muted: false,
        digest: None,
        run: None,
        usage: None,
        quota_observed: false,
        rhythm: vec![],
        active_ms: 0,
        file_deltas: std::collections::BTreeMap::new(),
        last_outcome_detail: None,
        advisories: vec![],
        pending_steering_count: 0,
        brake_pending: false,
        last_steering_delivered_at_ms: None,
        watched: false,
        plan_steps: vec![],
        initial_goal: None,
        active_plan_path: None,
        last_gate_fallback: None,
        approval_posture: None,
        quota_auto_resume: None,
        agent_title: None,
        pull_request: None,
        line_totals: None,
        repo_root: None,
        active_allow_rules: Vec::new(),
        reply_route: None,
        cloud: None,
        kept_open: false,
    };
    let _ = proj.init_detail_surface(&snap, vec![]);
    let del = proj.set_detail_session(None).expect("expected deleteSurface");
    assert_eq!(
        del.delete_surface.unwrap().surface_id,
        "session_detail:claude:s2"
    );
    assert_eq!(proj.watched_detail_session(), None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relay_client_e2ee_pairing_streaming_actions_push_tokens_and_revocation_kick() {
    let tmp = TempDir::new().unwrap();
    let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
    paths.ensure_dirs().unwrap();

    // 1. Bind a local loopback raw WS listener acting as mock RelayRoom
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let mut cfg = RelayConfig::generate_new(true).unwrap();
    cfg.url = format!("http://127.0.0.1:{}", addr.port());
    save_relay_config(&paths, &cfg).unwrap();
    let room_id = cfg.room_id();
    let expected_gate_b64 = cfg.room_gate_key_b64().unwrap();
    let expected_auth = format!("Bearer {}", cfg.host_secret);

    let endpoints = DetectedEndpoints {
        hostname: "test-mac.local".into(),
        local_mdns_host: Some("test-mac.local".into()),
        tailscale_ips: vec![],
        lan_ips: vec!["127.0.0.1".into()],
    };
    let tls_id = load_or_create_tls_identity(&paths, &endpoints).unwrap();
    let fp_b64 = tls_id.fingerprint_sha256_b64url.clone();
    let fp_bytes = decode_b64url_32(&fp_b64).unwrap();

    let db_path = paths.db_path();
    let store = SqliteStore::open_writer(&db_path).unwrap();
    let engine = SessionEngine::start(store).unwrap();
    let pairing = PairingManager::new();
    let relay = RelayHandle::new(paths.clone(), cfg.clone());
    let (stop_tx, stop_rx) = watch::channel(false);

    // Seed one running session in engine
    engine
        .ingest(RawHookEnvelope {
            agent: AgentKind::Claude,
            event_hint: "SessionStart".into(),
            received_at_ms: 2_000_000_000_000,
            parent_pid: None,
            env_hints: EnvHints::default(),
            payload: json!({
                "session_id": "relay-s1",
                "cwd": "/tmp/herdall",
                "hook_event_name": "SessionStart"
            }),
            usage_hint: None,
            outcome_detail: None,
            turn_end_hint: None,
            gate_lease: false,
        })
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Seed initial host power state BEFORE mobile Relay client connects to verify Bug #9 fix.
    engine
        .set_host_power(herdall::protocol::HostPowerState {
            on_ac: true,
            battery_pct: Some(88),
            awake_guard_active: true,
            updated_at_ms: 1_800_000_000_000,
        })
        .await
        .unwrap();

    let steering_broker = std::sync::Arc::new(herdall::steering::SteeringBroker::from_paths(
        paths.clone(),
    ));
    let handoff_cfg = std::sync::Arc::new(std::sync::Mutex::new(
        herdall::handoff::HandoffConfig::default(),
    ));
    let ctx = RelayClientContext {
        engine: engine.clone(),
        replies: herdall::open_reply::dispatch::ReplyDesk::new(
            engine.clone(),
            handoff_cfg.clone(),
            tmp.path().to_path_buf(),
            paths.clone(),
        ),
        pairing: pairing.clone(),
        relay: relay.clone(),
        gate: std::sync::Arc::new(herdall::gate::GateBroker::new(
            paths.clone(),
            engine.daemon_epoch().to_string(),
        )),
        apns: test_dispatcher(&paths, &relay),
        steering: steering_broker.clone(),
        inbox: std::sync::Arc::new(herdall::inbox::InboxManager::new(paths.clone())),
        handoff_cfg: handoff_cfg.clone(),
        file_preview_cfg: std::sync::Arc::new(std::sync::Mutex::new(
            herdall::file_preview::FilePreviewConfig::default(),
        )),
        file_preview_svc: std::sync::Arc::new(herdall::file_preview::FilePreviewService::new()),
        paths: paths.clone(),
        db_path: db_path.clone(),
        home_dir: tmp.path().to_path_buf(),
        host_name: "Test Mac".into(),
        tls_fingerprint: fp_b64.clone(),
    };
    let client_task = tokio::spawn(run_relay_client(ctx, stop_rx));

    // 2. Accept host WS connection and assert self-certifying headers
    let (tcp, _) = tokio::time::timeout(Duration::from_secs(3), listener.accept())
        .await
        .expect("timed out waiting for RelayClient WS connect")
        .unwrap();

    let seen_headers = Arc::new(Mutex::new((String::new(), String::new(), String::new())));
    let seen_clone = seen_headers.clone();
    let ws = tokio_tungstenite::accept_hdr_async(
        tcp,
        move |req: &tokio_tungstenite::tungstenite::handshake::server::Request,
              resp: tokio_tungstenite::tungstenite::handshake::server::Response| {
            let mut g = seen_clone.lock().unwrap();
            g.0 = req.uri().path().to_string();
            g.1 = req
                .headers()
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            g.2 = req
                .headers()
                .get("x-herdall-gate-key")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            Ok(resp)
        },
    )
    .await
    .unwrap();

    {
        let g = seen_headers.lock().unwrap();
        assert_eq!(g.0, format!("/v1/rooms/{room_id}/host"));
        assert_eq!(g.1, expected_auth);
        assert_eq!(g.2, expected_gate_b64);
    }

    let (mut mock_tx, mut mock_rx) = ws.split();

    // Helper to read next JSON frame from Host
    async fn read_json(
        rx: &mut futures_util::stream::SplitStream<
            tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>,
        >,
    ) -> Value {
        loop {
            let msg = tokio::time::timeout(Duration::from_secs(3), rx.next())
                .await
                .expect("timed out waiting for Host WS frame")
                .expect("WS closed")
                .unwrap();
            if let Message::Text(t) = msg {
                let s: &str = t.as_ref();
                if s == "ping" || s == "pong" {
                    continue;
                }
                return serde_json::from_str::<Value>(s).unwrap();
            }
        }
    }

    // 3. Test forward-secret remote pairing (`pair_c` -> `pair_h`) + GCM-failure lockout!
    let now_ms = chrono::Utc::now().timestamp_millis();
    let active_pair = pairing.start_pairing(now_ms);
    let c_pair_ephem = EphemeralP256::generate().unwrap();
    let c_pair_pub = c_pair_ephem.public_key_65;
    let bad_nonce = random_bytes::<12>().unwrap();
    let bad_ct = encrypt_pair_request(
        "wrong-code",
        &fp_bytes,
        &room_id,
        &c_pair_pub,
        &bad_nonce,
        br#"{"t":"pair_exchange","code":"wrong-code","device_name":"Bad","platform":"ios"}"#,
    )
    .unwrap();
    mock_tx
        .send(Message::Text(
            json!({
                "t": "pair_c",
                "conn_id": "pair-bad",
                "c_pub": URL_SAFE_NO_PAD.encode(c_pair_pub),
                "nonce": URL_SAFE_NO_PAD.encode(bad_nonce),
                "ct": URL_SAFE_NO_PAD.encode(bad_ct),
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    let close_bad = read_json(&mut mock_rx).await;
    assert_eq!(close_bad["t"], "close_conn");
    assert_eq!(close_bad["conn_id"], "pair-bad");

    // Valid remote pairing
    let req_nonce = random_bytes::<12>().unwrap();
    let req_plain = serde_json::to_vec(&json!({
        "t": "pair_exchange",
        "code": active_pair.code,
        "device_name": "Remote Pixel",
        "platform": "android"
    }))
    .unwrap();
    let req_ct = encrypt_pair_request(
        &active_pair.code,
        &fp_bytes,
        &room_id,
        &c_pair_pub,
        &req_nonce,
        &req_plain,
    )
    .unwrap();
    mock_tx
        .send(Message::Text(
            json!({
                "t": "pair_c",
                "conn_id": "pair-1",
                "c_pub": URL_SAFE_NO_PAD.encode(c_pair_pub),
                "nonce": URL_SAFE_NO_PAD.encode(req_nonce),
                "ct": URL_SAFE_NO_PAD.encode(req_ct),
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    let pair_h = read_json(&mut mock_rx).await;
    assert_eq!(pair_h["t"], "pair_h");
    assert_eq!(pair_h["conn_id"], "pair-1");

    let h_pair_pub = decode_b64url_65_p256_pub(pair_h["h_pub"].as_str().unwrap()).unwrap();
    let resp_nonce = decode_b64url_12(pair_h["nonce"].as_str().unwrap()).unwrap();
    let resp_ct = URL_SAFE_NO_PAD
        .decode(pair_h["ct"].as_str().unwrap())
        .unwrap();
    let pair_ss = c_pair_ephem.agree(&h_pair_pub).unwrap();
    let pair_resp_plain = decrypt_pair_response(
        &pair_ss,
        &active_pair.code,
        &fp_bytes,
        &room_id,
        &c_pair_pub,
        &h_pair_pub,
        &resp_nonce,
        &resp_ct,
    )
    .unwrap();
    let pair_resp: Value = serde_json::from_slice(&pair_resp_plain).unwrap();
    let device_id = pair_resp["device_id"].as_str().unwrap().to_string();
    let device_token = pair_resp["device_token"].as_str().unwrap().to_string();
    let e2ee_key_b64 = pair_resp["e2ee_key"].as_str().unwrap().to_string();
    let e2ee_key = decode_b64url_32(&e2ee_key_b64).unwrap();
    assert_eq!(pair_resp["device_name"], "Remote Pixel");
    assert_eq!(pair_resp["platform"], "android");
    assert!(pair_resp["daemon_epoch"].as_str().is_some());
    assert!(pair_resp["client_ticket"].as_str().unwrap().contains('.'));

    // 4. Wake + 1-RTT P-256 ECDH Handshake (`hs_c` -> `hs_h`)
    mock_tx
        .send(Message::Text(
            json!({
                "t": "wake",
                "clients": [{ "conn_id": "c-1", "device_id": device_id }]
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();

    let c_nonce = random_bytes::<32>().unwrap();
    let c_ephem = EphemeralP256::generate().unwrap();
    let c_pub = c_ephem.public_key_65;
    let c_mac = compute_c_mac(&e2ee_key, &room_id, &device_id, &c_nonce, &c_pub).unwrap();

    mock_tx
        .send(Message::Text(
            json!({
                "t": "hs_c",
                "conn_id": "c-1",
                "device_id": device_id,
                "c_nonce": URL_SAFE_NO_PAD.encode(c_nonce),
                "c_pub": URL_SAFE_NO_PAD.encode(c_pub),
                "mac": URL_SAFE_NO_PAD.encode(c_mac),
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();

    let hs_h = read_json(&mut mock_rx).await;
    assert_eq!(hs_h["t"], "hs_h");
    assert_eq!(hs_h["conn_id"], "c-1");
    let h_nonce = decode_b64url_32(hs_h["h_nonce"].as_str().unwrap()).unwrap();
    let h_pub = decode_b64url_65_p256_pub(hs_h["h_pub"].as_str().unwrap()).unwrap();
    let h_mac = decode_b64url_32(hs_h["mac"].as_str().unwrap()).unwrap();
    assert_eq!(
        h_mac,
        compute_h_mac(&e2ee_key, &room_id, &device_id, &c_nonce, &c_pub, &h_nonce, &h_pub).unwrap()
    );
    let sess_ss = c_ephem.agree(&h_pub).unwrap();
    let sess_keys = derive_session_keys(
        &e2ee_key, &sess_ss, &room_id, &device_id, &c_nonce, &h_nonce,
    )
    .unwrap();
    let mut client_cipher = SessionCipher::new_client(room_id.clone(), device_id.clone(), sess_keys);

    // 5. Send encrypted `hello` -> receive encrypted A2UI `createSurface`
    let hello_e = client_cipher
        .encrypt_frame_b64(
            &serde_json::to_vec(&json!({
                "t": "hello",
                "device_token": device_token,
                "include_ended": true,
                "detail_session": null
            }))
            .unwrap(),
        )
        .unwrap();
    mock_tx
        .send(Message::Text(
            json!({ "t": "c2h", "conn_id": "c-1", "device_id": device_id, "e": hello_e })
                .to_string()
                .into(),
        ))
        .await
        .unwrap();

    let h2c_init = read_json(&mut mock_rx).await;
    assert_eq!(h2c_init["t"], "h2c");
    let pt_init = client_cipher
        .decrypt_frame_b64(h2c_init["e"].as_str().unwrap())
        .unwrap();
    let init_val: Value = serde_json::from_slice(&pt_init).unwrap();
    assert_eq!(init_val["t"], "a2ui");
    assert_eq!(init_val["msg"]["createSurface"]["surfaceId"], "mission_control");
    // Verify initial Relay snapshot includes Mac HostPowerState (Bug #9 regression test).
    assert_eq!(
        init_val["msg"]["createSurface"]["dataModel"]["host"]["power"]["awake_guard_active"],
        true
    );
    assert_eq!(
        init_val["msg"]["createSurface"]["dataModel"]["host"]["power"]["battery_pct"],
        88
    );

    // 5b. Enable remote Relay steering for this paired device and verify multi-chunk E2EE
    // AirDrop to Agent (`inbox_chunk` < 32 KiB C2H cap + 0600 file + steering auto-whisper),
    // missing-session steering rejection, and `handoff_launch` auth + repo-whitelist guards!
    steering_broker
        .update_config(herdall::steering::SteeringConfigPatch {
            enabled: Some(true),
            allow_remote_relay: Some(true),
            add_device_id: Some(device_id.clone()),
            ..Default::default()
        })
        .unwrap();

    // Build a 32 KiB PNG (3 x 14 KiB chunks) and send each encrypted frame through Relay WS.
    let mut png_bytes = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    png_bytes.extend(vec![0x5Au8; 32 * 1024]);
    let raw_chunks: Vec<&[u8]> = png_bytes.chunks(14 * 1024).collect();
    assert_eq!(raw_chunks.len(), 3);
    let mut saved_inbox_path = String::new();
    for (idx, chunk) in raw_chunks.iter().enumerate() {
        let inner = json!({
            "t": "inbox_chunk",
            "call_id": format!("call-inbox-{idx}"),
            "transfer_id": "tr-relay-e2e",
            "session_key": "claude:relay-s1",
            "chunk_index": idx,
            "total_chunks": raw_chunks.len(),
            "data_b64": URL_SAFE_NO_PAD.encode(chunk),
            "caption": if idx == 0 { Value::String("UI glitch".into()) } else { Value::Null },
        });
        let enc = client_cipher
            .encrypt_frame_b64(&serde_json::to_vec(&inner).unwrap())
            .unwrap();
        let outer = json!({ "t": "c2h", "conn_id": "c-1", "device_id": device_id, "e": enc }).to_string();
        assert!(
            outer.len() < 32 * 1024,
            "C2H outer frame ({} bytes) MUST stay strictly under Relay 32 KiB limit",
            outer.len()
        );
        mock_tx.send(Message::Text(outer.into())).await.unwrap();
        loop {
            let f = read_json(&mut mock_rx).await;
            if f["t"] != "h2c" {
                continue;
            }
            let v: Value = serde_json::from_slice(
                &client_cipher
                    .decrypt_frame_b64(f["e"].as_str().unwrap())
                    .unwrap(),
            )
            .unwrap();
            if v["t"] == "inbox_res" {
                assert_eq!(v["call_id"], format!("call-inbox-{idx}"));
                assert_eq!(v["ok"], true);
                if idx < raw_chunks.len() - 1 {
                    assert_eq!(v["completed"], false);
                } else {
                    assert_eq!(v["completed"], true);
                    assert_eq!(v["whispered"], true);
                    saved_inbox_path = v["path"].as_str().unwrap().to_string();
                }
                break;
            }
        }
    }
    assert!(!saved_inbox_path.is_empty());
    assert_eq!(std::fs::read(&saved_inbox_path).unwrap(), png_bytes);
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&saved_inbox_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    let queued_notes = steering_broker.list_notes_for_session("claude:relay-s1", chrono::Utc::now().timestamp_millis());
    assert_eq!(queued_notes.len(), 1);
    assert!(queued_notes[0].text.contains("UI glitch"));

    // Steering enqueue for nonexistent session MUST fail cleanly over Relay.
    let bad_steer_e = client_cipher
        .encrypt_frame_b64(
            &serde_json::to_vec(&json!({
                "t": "steering_enqueue",
                "call_id": "call-steer-missing",
                "session_key": "claude:does-not-exist",
                "mode": "whisper",
                "text": "hello"
            }))
            .unwrap(),
        )
        .unwrap();
    mock_tx
        .send(Message::Text(
            json!({ "t": "c2h", "conn_id": "c-1", "device_id": device_id, "e": bad_steer_e })
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    loop {
        let f = read_json(&mut mock_rx).await;
        if f["t"] != "h2c" { continue; }
        let v: Value = serde_json::from_slice(&client_cipher.decrypt_frame_b64(f["e"].as_str().unwrap()).unwrap()).unwrap();
        if v["t"] == "steering_res" {
            assert_eq!(v["call_id"], "call-steer-missing");
            assert_eq!(v["ok"], false);
            break;
        }
    }

    // A session on a cloud machine takes no brake and no picture, and nobody is told otherwise.
    let cloud_session = json!({
        "session_key": "claude:cloud", "agent": "claude", "surface": "cli", "project_name": "app", "status": "running",
        "seq": 1, "turn_seq": 1, "started_at_ms": now_ms, "status_changed_at_ms": now_ms, "last_event_at_ms": now_ms
    });
    let item = serde_json::from_value(json!({ "v": 1, "session": cloud_session })).unwrap();
    let cloud_session = herdall::cloud::adopt_session(item, now_ms, now_ms, false).unwrap();
    engine.set_cloud_session(cloud_session, now_ms, now_ms).await.unwrap();
    for (request, reply, code) in [
        (json!({ "t": "steering_brake", "session_key": "claude:cloud" }), "steering_res", "session_not_found"),
        (json!({ "t": "inbox_chunk", "transfer_id": "t-cloud", "session_key": "claude:cloud", "chunk_index": 0, "total_chunks": 2, "data_b64": "aGVsbG8=" }), "inbox_res", "not_listening"),
    ] {
        let e = client_cipher.encrypt_frame_b64(&serde_json::to_vec(&request).unwrap()).unwrap();
        let frame = json!({ "t": "c2h", "conn_id": "c-1", "device_id": device_id, "e": e }).to_string();
        mock_tx.send(Message::Text(frame.into())).await.unwrap();
        let answer = loop {
            let f = read_json(&mut mock_rx).await;
            if f["t"] != "h2c" { continue; }
            let v: Value = serde_json::from_slice(&client_cipher.decrypt_frame_b64(f["e"].as_str().unwrap()).unwrap()).unwrap();
            if v["t"] == reply { break v; }
        };
        assert_eq!((&answer["ok"], &answer["error_code"]), (&json!(false), &json!(code)), "{answer}");
    }

    // Remote Plan-Mode `handoff_launch` rejected while disabled, and rejected for non-whitelisted repo!
    let hl_unauth_e = client_cipher
        .encrypt_frame_b64(
            &serde_json::to_vec(&json!({
                "t": "handoff_launch",
                "call_id": "call-hl-1",
                "session_key": "claude:relay-s1",
                "target_agent": "codex"
            }))
            .unwrap(),
        )
        .unwrap();
    mock_tx
        .send(Message::Text(
            json!({ "t": "c2h", "conn_id": "c-1", "device_id": device_id, "e": hl_unauth_e })
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    loop {
        let f = read_json(&mut mock_rx).await;
        if f["t"] != "h2c" { continue; }
        let v: Value = serde_json::from_slice(&client_cipher.decrypt_frame_b64(f["e"].as_str().unwrap()).unwrap()).unwrap();
        if v["t"] == "handoff_launch_res" {
            assert_eq!(v["call_id"], "call-hl-1");
            assert_eq!(v["ok"], false);
            assert!(v["error"].as_str().unwrap().contains("not enabled"));
            break;
        }
    }

    // Authorize device for remote handoff but do NOT whitelist `/tmp/herdall` -> MUST reject repo!
    {
        let mut g = handoff_cfg.lock().unwrap();
        g.allow_remote_plan_handoff = true;
        g.approved_device_ids.insert(device_id.clone());
    }
    let hl_repo_e = client_cipher
        .encrypt_frame_b64(
            &serde_json::to_vec(&json!({
                "t": "handoff_launch",
                "call_id": "call-hl-2",
                "session_key": "claude:relay-s1",
                "target_agent": "codex"
            }))
            .unwrap(),
        )
        .unwrap();
    mock_tx
        .send(Message::Text(
            json!({ "t": "c2h", "conn_id": "c-1", "device_id": device_id, "e": hl_repo_e })
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    loop {
        let f = read_json(&mut mock_rx).await;
        if f["t"] != "h2c" { continue; }
        let v: Value = serde_json::from_slice(&client_cipher.decrypt_frame_b64(f["e"].as_str().unwrap()).unwrap()).unwrap();
        if v["t"] == "handoff_launch_res" {
            assert_eq!(v["call_id"], "call-hl-2");
            assert_eq!(v["ok"], false);
            break;
        }
    }

    // 6. Send encrypted `detail_watch` + `action` (`pin_session`) + `push_tokens`
    let watch_e = client_cipher
        .encrypt_frame_b64(
            &serde_json::to_vec(&json!({ "t": "detail_watch", "session_key": "claude:relay-s1" }))
                .unwrap(),
        )
        .unwrap();
    mock_tx
        .send(Message::Text(
            json!({ "t": "c2h", "conn_id": "c-1", "device_id": device_id, "e": watch_e })
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    let h2c_detail = read_json(&mut mock_rx).await;
    let detail_val: Value = serde_json::from_slice(
        &client_cipher
            .decrypt_frame_b64(h2c_detail["e"].as_str().unwrap())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        detail_val["msg"]["createSurface"]["surfaceId"],
        "session_detail:claude:relay-s1"
    );

    let act_e = client_cipher
        .encrypt_frame_b64(
            &serde_json::to_vec(&json!({
                "t": "action",
                "call_id": "call-pin-1",
                "surface_id": "mission_control",
                "function": "pin_session",
                "session_key": "claude:relay-s1"
            }))
            .unwrap(),
        )
        .unwrap();
    mock_tx
        .send(Message::Text(
            json!({ "t": "c2h", "conn_id": "c-1", "device_id": device_id, "e": act_e })
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    // Drain any a2ui deltas until action_res arrives
    loop {
        let f = read_json(&mut mock_rx).await;
        assert_eq!(f["t"], "h2c");
        let v: Value = serde_json::from_slice(
            &client_cipher
                .decrypt_frame_b64(f["e"].as_str().unwrap())
                .unwrap(),
        )
        .unwrap();
        if v["t"] == "action_res" {
            assert_eq!(v["call_id"], "call-pin-1");
            assert_eq!(v["ok"], true);
            break;
        }
    }

    let fcm_tok = "fcm_remote_token_".to_string() + &"a".repeat(80);
    let pt_e = client_cipher
        .encrypt_frame_b64(
            &serde_json::to_vec(&json!({
                "t": "push_tokens",
                "call_id": "call-pt-1",
                "payload": {
                    "fcm_token": fcm_tok,
                    "fcm_grant": "grantPayloadB64.grantSigB64"
                }
            }))
            .unwrap(),
        )
        .unwrap();
    mock_tx
        .send(Message::Text(
            json!({ "t": "c2h", "conn_id": "c-1", "device_id": device_id, "e": pt_e })
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    loop {
        let f = read_json(&mut mock_rx).await;
        if f["t"] != "h2c" {
            continue;
        }
        let v: Value = serde_json::from_slice(
            &client_cipher
                .decrypt_frame_b64(f["e"].as_str().unwrap())
                .unwrap(),
        )
        .unwrap();
        if v["t"] == "push_tokens_res" {
            assert_eq!(v["call_id"], "call-pt-1");
            assert_eq!(v["ok"], true);
            break;
        }
    }

    // 6b. An unrevoked device presenting a bad device_token in `hello` MUST receive `close_conn 4002`
    // and NEVER trigger a permanent `kick`!
    let bad_c_eph = EphemeralP256::generate().unwrap();
    let bad_c_pub = bad_c_eph.public_key_65;
    let bad_c_nonce = [0x44u8; 32];
    let bad_c_mac =
        compute_c_mac(&e2ee_key, &room_id, &device_id, &bad_c_nonce, &bad_c_pub).unwrap();
    mock_tx
        .send(Message::Text(
            json!({
                "t": "hs_c",
                "conn_id": "c-badtok",
                "device_id": device_id,
                "c_nonce": URL_SAFE_NO_PAD.encode(bad_c_nonce),
                "c_pub": URL_SAFE_NO_PAD.encode(bad_c_pub),
                "mac": URL_SAFE_NO_PAD.encode(bad_c_mac),
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    let bad_hs_h = read_json(&mut mock_rx).await;
    assert_eq!(bad_hs_h["t"], "hs_h");
    let bad_h_nonce = decode_b64url_32(bad_hs_h["h_nonce"].as_str().unwrap()).unwrap();
    let bad_h_pub = decode_b64url_65_p256_pub(bad_hs_h["h_pub"].as_str().unwrap()).unwrap();
    let bad_ss = bad_c_eph.agree(&bad_h_pub).unwrap();
    let bad_keys = derive_session_keys(
        &e2ee_key,
        &bad_ss,
        &room_id,
        &device_id,
        &bad_c_nonce,
        &bad_h_nonce,
    )
    .unwrap();
    let mut bad_cipher = SessionCipher::new_client(room_id.clone(), device_id.clone(), bad_keys);
    let bad_hello_e = bad_cipher
        .encrypt_frame_b64(
            &serde_json::to_vec(&json!({
                "t": "hello",
                "device_token": "totally_wrong_token_not_revoked",
                "include_ended": false
            }))
            .unwrap(),
        )
        .unwrap();
    mock_tx
        .send(Message::Text(
            json!({ "t": "c2h", "conn_id": "c-badtok", "device_id": device_id, "e": bad_hello_e })
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    let close_bad = read_json(&mut mock_rx).await;
    assert_eq!(close_bad["t"], "close_conn");
    assert_eq!(close_bad["conn_id"], "c-badtok");
    assert_eq!(close_bad["code"], 4002);

    // 7. Revoke device -> Host sends encrypted `revoked` AND `kick` with verified `revocation_proof`!
    assert!(pairing.revoke_device(&db_path, &device_id, now_ms + 500).unwrap());
    let expected_proof = compute_revocation_proof(&e2ee_key, &room_id, &device_id);
    let mut saw_revoked = false;
    let mut saw_kick = false;
    for _ in 0..5 {
        let f = read_json(&mut mock_rx).await;
        if f["t"] == "h2c" {
            let v: Value = serde_json::from_slice(
                &client_cipher
                    .decrypt_frame_b64(f["e"].as_str().unwrap())
                    .unwrap(),
            )
            .unwrap();
            if v["t"] == "revoked" {
                saw_revoked = true;
            }
        } else if f["t"] == "kick" {
            assert_eq!(f["device_id"], device_id);
            assert_eq!(f["proof"], expected_proof);
            saw_kick = true;
        }
        if saw_revoked && saw_kick {
            break;
        }
    }
    assert!(saw_revoked && saw_kick);

    // 8. Offline-revoked device attempting new `hs_c` ALSO triggers `kick` with verified proof!
    mock_tx
        .send(Message::Text(
            json!({
                "t": "hs_c",
                "conn_id": "c-revoked-2",
                "device_id": device_id,
                "c_nonce": URL_SAFE_NO_PAD.encode(c_nonce),
                "c_pub": URL_SAFE_NO_PAD.encode(c_pub),
                "mac": URL_SAFE_NO_PAD.encode(c_mac),
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    let kick2 = read_json(&mut mock_rx).await;
    assert_eq!(kick2["t"], "kick");
    assert_eq!(kick2["device_id"], device_id);
    assert_eq!(kick2["proof"], expected_proof);

    // Shutdown cleanly
    let _ = stop_tx.send(true);
    tokio::time::timeout(Duration::from_secs(3), client_task)
        .await
        .expect("relay_task did not exit cleanly on shutdown")
        .unwrap();
    engine.shutdown_and_drain().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relay_push_engine_sends_ios_privacy_and_e2ee_android_fcm_and_handles_401_410() {
    let tmp = TempDir::new().unwrap();
    let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
    paths.ensure_dirs().unwrap();
    let db_path = paths.db_path();
    let store = SqliteStore::open_writer(&db_path).unwrap();

    // Register 1 iOS device + 1 Android device with E2EE key
    let ios_e2ee = [0x12u8; 32];
    let android_e2ee = [0x34u8; 32];
    store
        .insert_paired_device(
            "dev-ios",
            "Alex's iPhone",
            "ios",
            "hash-ios",
            Some(&URL_SAFE_NO_PAD.encode(ios_e2ee)),
            1000,
        )
        .unwrap();
    store
        .insert_paired_device(
            "dev-and",
            "Pixel 9",
            "android",
            "hash-and",
            Some(&URL_SAFE_NO_PAD.encode(android_e2ee)),
            1000,
        )
        .unwrap();

    let fcm_tok = "fcm_tok_".to_string() + &"z".repeat(80);
    validate_and_store_push_tokens(
        db_path.clone(),
        "dev-ios".into(),
        RegisterPushTokensPayload {
            apns_env: Some("production".into()),
            alert_token: Some("aa".repeat(32)),
            alert_grant: Some("iosAlertPayload.iosAlertSig".into()),
            live_activity_token: Some("bb".repeat(32)),
            live_activity_grant: Some("iosLaPayload.iosLaSig".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    validate_and_store_push_tokens(
        db_path.clone(),
        "dev-and".into(),
        RegisterPushTokensPayload {
            fcm_token: Some(fcm_tok.clone()),
            fcm_grant: Some("andFcmPayload.andFcmSig".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();

    // Start local mock HTTP push relay recording every request
    let recorded: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    let mode_status: Arc<Mutex<u16>> = Arc::new(Mutex::new(200));
    let rec_clone = recorded.clone();
    let st_clone = mode_status.clone();

    let app = Router::new().route(
        "/v1/push/send",
        post(move |Json(body): Json<Value>| {
            let rec = rec_clone.clone();
            let st = st_clone.clone();
            async move {
                rec.lock().unwrap().push(body);
                let code = *st.lock().unwrap();
                match code {
                    401 => (
                        axum::http::StatusCode::UNAUTHORIZED,
                        Json(json!({ "ok": false, "grant_expired": true })),
                    ),
                    410 => (
                        axum::http::StatusCode::GONE,
                        Json(json!({ "ok": false, "invalid_token": true, "status": 410 })),
                    ),
                    _ => (axum::http::StatusCode::OK, Json(json!({ "ok": true }))),
                }
            }
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server_task = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let mut relay_cfg = RelayConfig::generate_new(true).unwrap();
    relay_cfg.url = format!("http://127.0.0.1:{}", addr.port());
    relay_cfg.push_privacy_mode = true;
    let (relay_tx, relay_rx) = watch::channel(relay_cfg.clone());
    let (stop_tx, stop_rx) = watch::channel(false);

    let engine = SessionEngine::start(store).unwrap();
    let dispatcher = Arc::new(ApnsDispatcher::from_paths_with_relay(
        &paths,
        db_path.clone(),
        "Alex's Mac".into(),
        relay_rx,
    ));
    let disp_task = tokio::spawn(dispatcher.clone().run_loop(engine.clone(), stop_rx, tokio::sync::oneshot::channel().0));

    tokio::time::sleep(Duration::from_millis(50)).await;

    // Trigger a WaitingInput event -> should send:
    // 1) Privacy-redacted iOS alert ("Herdall" / "An agent needs your attention", NO session_key, NO Live Activity!)
    // 2) E2EE Android FCM alert (decryptable only with android_e2ee!)
    engine
        .ingest(RawHookEnvelope {
            agent: AgentKind::Claude,
            event_hint: "Notification".into(),
            received_at_ms: 2_000_000_000_500,
            parent_pid: None,
            env_hints: EnvHints::default(),
            payload: json!({
                "session_id": "push-s1",
                "cwd": "/tmp/secret-project",
                "hook_event_name": "Notification",
                "notification_type": "permission_prompt",
                "message": "Allow rm -rf?"
            }),
            usage_hint: None,
            outcome_detail: None,
            turn_end_hint: None,
            gate_lease: false,
        })
        .await
        .unwrap();

    // Wait for both iOS + Android relay pushes
    for _ in 0..40 {
        if recorded.lock().unwrap().len() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let posts = recorded.lock().unwrap().clone();
    assert_eq!(posts.len(), 2, "expected 1 iOS privacy alert + 1 Android E2EE FCM, NO Live Activity: {posts:?}");

    let ios_post = posts.iter().find(|p| p["platform"] == "ios").unwrap();
    assert_eq!(ios_post["kind"], "alert");
    assert_eq!(ios_post["alert"]["title"], "Herdall");
    assert_eq!(ios_post["alert"]["body"], "An agent needs your attention");
    assert!(ios_post["alert"].get("session_key").is_none());
    assert!(ios_post["alert"].get("subtitle").is_none());

    let and_post = posts.iter().find(|p| p["platform"] == "android").unwrap();
    assert_eq!(and_post["kind"], "fcm");
    let enc_e = and_post["fcm"]["e"].as_str().unwrap();
    let decrypted = decrypt_fcm_envelope(&android_e2ee, "dev-and", enc_e).unwrap();
    let fcm_json: Value = serde_json::from_slice(&decrypted).unwrap();
    assert_eq!(fcm_json["session_key"], "claude:push-s1");
    assert_eq!(fcm_json["status"], "waiting_input");
    assert_eq!(fcm_json["since_ms"], 2_000_000_000_500i64);
    assert!(fcm_json["body"].as_str().unwrap().contains("Allow rm -rf?"));

    // Verify 401 grant_expired clears ONLY grant (preserves raw token) via send_test_push
    *mode_status.lock().unwrap() = 401;
    let _ = dispatcher.send_test_push().await;
    let reader = SqliteStore::open_reader(&db_path).unwrap();
    let ios_after_401 = reader.get_device_push_tokens("dev-ios").unwrap().unwrap();
    assert!(ios_after_401.alert_token.is_some());
    assert!(ios_after_401.alert_grant.is_none());

    // Restore grant, then verify 410 invalid_token clears BOTH token & grant
    validate_and_store_push_tokens(
        db_path.clone(),
        "dev-and".into(),
        RegisterPushTokensPayload {
            fcm_token: Some(fcm_tok),
            fcm_grant: Some("andFcmPayload2.andFcmSig2".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    *mode_status.lock().unwrap() = 410;
    let _ = dispatcher.send_test_push().await;
    let and_after_410 = reader.get_device_push_tokens("dev-and").unwrap().unwrap();
    assert!(and_after_410.fcm_token.is_none());
    assert!(and_after_410.fcm_grant.is_none());

    let _ = relay_tx;
    let _ = stop_tx.send(true);
    let _ = tokio::time::timeout(Duration::from_secs(3), disp_task).await;
    server_task.abort();
    engine.shutdown_and_drain().await;
}

/// Two iPhones and two Android phones, one of each allowed to answer, get the same request.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_a_phone_that_may_answer_is_sent_the_request() {
    use herdall::gate::{GateBroker, GateConfigPatch, GateRegisterOutcome};

    let tmp = TempDir::new().unwrap();
    let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
    paths.ensure_dirs().unwrap();
    let db_path = paths.db_path();
    let store = SqliteStore::open_writer(&db_path).unwrap();
    let key = [0x51u8; 32];
    let devices = [
        ("ios-answers", "ios"),
        ("ios-watches", "ios"),
        ("and-answers", "android"),
        ("and-watches", "android"),
    ];
    for (id, platform) in devices {
        store
            .insert_paired_device(
                id,
                id,
                platform,
                &format!("hash-{id}"),
                Some(&URL_SAFE_NO_PAD.encode(key)),
                1000,
            )
            .unwrap();
    }
    for (n, (id, platform)) in devices.into_iter().enumerate() {
        let token = |kind: usize| format!("{:02x}", n * 16 + kind).repeat(32);
        let grant = || Some("payload.signature".to_string());
        let tokens = if platform == "ios" {
            RegisterPushTokensPayload {
                apns_env: Some("production".into()),
                alert_token: Some(token(1)),
                alert_grant: grant(),
                live_activity_token: Some(token(2)),
                live_activity_grant: grant(),
                ..Default::default()
            }
        } else {
            RegisterPushTokensPayload {
                fcm_token: Some(format!("fcm-{id}-{}", "x".repeat(60))),
                fcm_grant: grant(),
                ..Default::default()
            }
        };
        validate_and_store_push_tokens(db_path.clone(), id.into(), tokens)
            .await
            .unwrap();
    }

    let recorded: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    let rec = recorded.clone();
    let app = Router::new().route(
        "/v1/push/send",
        post(move |Json(body): Json<Value>| {
            rec.lock().unwrap().push(body);
            async { Json(json!({ "ok": true })) }
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server_task = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let mut relay_cfg = RelayConfig::generate_new(true).unwrap();
    relay_cfg.url = format!("http://127.0.0.1:{}", addr.port());
    let (_relay_tx, relay_rx) = watch::channel(relay_cfg);
    let (stop_tx, stop_rx) = watch::channel(false);

    let engine = SessionEngine::start(store).unwrap();
    let gate = Arc::new(GateBroker::new(paths.clone(), engine.daemon_epoch().to_string()));
    for id in ["ios-answers", "and-answers"] {
        gate.update_config(GateConfigPatch {
            enabled: Some(true),
            allow_remote_relay: Some(true),
            add_device_id: Some(id.into()),
            ..Default::default()
        })
        .unwrap();
    }
    let dispatcher = Arc::new(
        ApnsDispatcher::from_paths_with_relay(&paths, db_path.clone(), "Studio".into(), relay_rx)
            .with_gate(gate.clone()),
    );
    let task = tokio::spawn(dispatcher.run_loop(engine.clone(), stop_rx, tokio::sync::oneshot::channel().0));
    tokio::time::sleep(Duration::from_millis(100)).await;

    // The gate is registered first, as the hook does, and attached to the waiting session.
    let now_ms = chrono::Utc::now().timestamp_millis();
    let input = json!({ "command": "cargo test" });
    let info = match gate
        .register_or_auto_allow_with(
            "claude:both".into(),
            AgentKind::Claude,
            "Bash".into(),
            Some(&input),
            Some("/tmp/demo"),
            now_ms,
            Default::default(),
        )
        .unwrap()
    {
        GateRegisterOutcome::Pending(info, _rx, _deadline) => *info,
        GateRegisterOutcome::AutoAllowed { .. } => panic!("expected a pending gate"),
    };
    engine
        .ingest_and_wait(RawHookEnvelope {
            agent: AgentKind::Claude,
            event_hint: "UserPromptSubmit".into(),
            received_at_ms: now_ms,
            parent_pid: None,
            env_hints: EnvHints::default(),
            payload: json!({
                "session_id": "both", "cwd": "/tmp/demo",
                "hook_event_name": "UserPromptSubmit", "prompt": "run the tests"
            }),
            usage_hint: None,
            outcome_detail: None,
            turn_end_hint: None,
            gate_lease: false,
        })
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    recorded.lock().unwrap().clear();
    engine
        .set_waiting_gate("claude:both".into(), Some(info.clone()), None, false, now_ms + 1)
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(600)).await;
    let posts: Vec<Value> = std::mem::take(&mut *recorded.lock().unwrap());

    let by_token = |posts: &[Value], token: String| -> Vec<Value> {
        posts.iter().filter(|p| p["token"] == token.as_str()).cloned().collect()
    };
    for (n, may_answer) in [(0usize, true), (1, false)] {
        let alerts = by_token(&posts, format!("{:02x}", n * 16 + 1).repeat(32));
        assert_eq!(alerts.len(), 1, "{posts:?}");
        let alert = &alerts[0]["alert"];
        assert_eq!(alert["session_key"], "claude:both");
        assert_eq!(alert["priority"], 10);
        assert_eq!(alert.get("gate_id").is_some(), may_answer, "{alert}");
        assert_eq!(alert.get("payload_digest").is_some(), may_answer);
        assert_eq!(alert.get("category").is_some(), may_answer);
        let activity = by_token(&posts, format!("{:02x}", n * 16 + 2).repeat(32));
        assert_eq!(activity.len(), 1, "{posts:?}");
        let state = &activity[0]["live_activity"]["content_state"];
        assert_eq!(state["phase"], "waiting");
        assert_eq!(state.get("gateId").is_some(), may_answer, "{state}");
        assert_eq!(state.get("payloadDigest").is_some(), may_answer);
    }
    for (id, may_answer) in [("and-answers", true), ("and-watches", false)] {
        let sent = by_token(&posts, format!("fcm-{id}-{}", "x".repeat(60)));
        assert_eq!(sent.len(), 1, "{posts:?}");
        let plain = decrypt_fcm_envelope(&key, id, sent[0]["fcm"]["e"].as_str().unwrap()).unwrap();
        let fcm: Value = serde_json::from_slice(&plain).unwrap();
        assert_eq!(fcm["session_key"], "claude:both");
        assert_eq!(fcm.get("gate_id").is_some_and(|v| !v.is_null()), may_answer, "{fcm}");
        assert_eq!(fcm.get("payload_digest").is_some_and(|v| !v.is_null()), may_answer);
    }

    // Allowing the second iPhone updates its Live Activity only, and rings nobody again.
    gate.update_config(GateConfigPatch {
        add_device_id: Some("ios-watches".into()),
        ..Default::default()
    })
    .unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    let allowed: Vec<Value> = std::mem::take(&mut *recorded.lock().unwrap());
    assert_eq!(allowed.len(), 1, "{allowed:?}");
    assert_eq!(allowed[0]["token"], "12".repeat(32).as_str());
    let state = &allowed[0]["live_activity"]["content_state"];
    assert_eq!(state["gateId"], info.gate_id.as_str());

    // Taking it away does the reverse, also for a device that is removed.
    gate.remove_approved_device("ios-answers");
    tokio::time::sleep(Duration::from_millis(400)).await;
    let removed: Vec<Value> = std::mem::take(&mut *recorded.lock().unwrap());
    assert_eq!(removed.len(), 1, "{removed:?}");
    assert_eq!(removed[0]["token"], "02".repeat(32).as_str());
    assert!(removed[0]["live_activity"]["content_state"].get("gateId").is_none());

    let _ = stop_tx.send(true);
    let _ = tokio::time::timeout(Duration::from_secs(3), task).await;
    server_task.abort();
    engine.shutdown_and_drain().await;
}

/// Runs the daemon's engine and push loop on `paths`, feeds it one quota report after the other,
/// and returns the pushes the relay received for them.
async fn pushes_for_quotas(
    paths: &HerdallPaths,
    relay_cfg: &RelayConfig,
    recorded: &Arc<Mutex<Vec<Value>>>,
    reports: Vec<AgentQuota>,
) -> Vec<Value> {
    recorded.lock().unwrap().clear();
    let store = SqliteStore::open_writer(&paths.db_path()).unwrap();
    let engine = SessionEngine::start_with_quotas_path(store, Some(paths.quotas_path())).unwrap();
    let (_relay_tx, relay_rx) = watch::channel(relay_cfg.clone());
    let (stop_tx, stop_rx) = watch::channel(false);
    let dispatcher = Arc::new(ApnsDispatcher::from_paths_with_relay(
        paths,
        paths.db_path(),
        "Studio".into(),
        relay_rx,
    ));
    let task = tokio::spawn(dispatcher.run_loop(engine.clone(), stop_rx, tokio::sync::oneshot::channel().0));
    tokio::time::sleep(Duration::from_millis(100)).await;
    for quota in reports {
        engine
            .ingest_and_wait(RawHookEnvelope {
                agent: quota.agent,
                event_hint: "UserPromptSubmit".into(),
                received_at_ms: chrono::Utc::now().timestamp_millis(),
                parent_pid: None,
                env_hints: EnvHints::default(),
                payload: json!({
                    "session_id": format!("quota-{}", quota.agent.as_str()),
                    "cwd": "/tmp/demo-repo",
                    "hook_event_name": "UserPromptSubmit",
                    "prompt": "go"
                }),
                usage_hint: Some(UsageHint {
                    quota: Some(quota),
                    ..UsageHint::default()
                }),
                outcome_detail: None,
                turn_end_hint: None,
                gate_lease: false,
            })
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let _ = stop_tx.send(true);
    let _ = tokio::time::timeout(Duration::from_secs(3), task).await;
    engine.shutdown_and_drain().await;
    recorded.lock().unwrap().clone()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn low_limit_push_is_sent_once_per_reset_period_across_restarts() {
    const HOUR: i64 = 3_600_000;
    let tmp = TempDir::new().unwrap();
    let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
    paths.ensure_dirs().unwrap();
    let db_path = paths.db_path();
    let android_e2ee = [0x34u8; 32];

    let recorded: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    let rec = recorded.clone();
    let app = Router::new().route(
        "/v1/push/send",
        post(move |Json(body): Json<Value>| {
            rec.lock().unwrap().push(body);
            async { Json(json!({ "ok": true })) }
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server_task = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let mut relay_cfg = RelayConfig::generate_new(true).unwrap();
    relay_cfg.url = format!("http://127.0.0.1:{}", addr.port());

    let now = chrono::Utc::now().timestamp_millis();
    let quota = |agent: AgentKind, windows: &[(&str, u8, i64)]| AgentQuota {
        agent,
        windows: windows
            .iter()
            .map(|(label, pct, reset)| QuotaWindow {
                label: label.to_string(),
                remaining_pct: *pct,
                resets_at_ms: Some(*reset),
                period: None,
            })
            .collect(),
        updated_at_ms: chrono::Utc::now().timestamp_millis(),
    };
    let claude = |five: u8, week: u8| {
        quota(
            AgentKind::Claude,
            &[("5h", five, now + 2 * HOUR), ("7d", week, now + 50 * HOUR)],
        )
    };

    // No paired phone: nothing is sent and the period stays open for one that pairs later.
    let none = pushes_for_quotas(&paths, &relay_cfg, &recorded, vec![claude(22, 80)]).await;
    assert!(none.is_empty(), "{none:?}");

    let store = SqliteStore::open_writer(&db_path).unwrap();
    store
        .insert_paired_device("dev-ios", "Phone A", "ios", "hash-ios", None, 1000)
        .unwrap();
    store
        .insert_paired_device(
            "dev-and",
            "Phone B",
            "android",
            "hash-and",
            Some(&URL_SAFE_NO_PAD.encode(android_e2ee)),
            1000,
        )
        .unwrap();
    drop(store);
    for (device, tokens) in [
        (
            "dev-ios",
            RegisterPushTokensPayload {
                apns_env: Some("production".into()),
                alert_token: Some("aa".repeat(32)),
                alert_grant: Some("iosPayload.iosSig".into()),
                ..Default::default()
            },
        ),
        (
            "dev-and",
            RegisterPushTokensPayload {
                fcm_token: Some("f".repeat(80)),
                fcm_grant: Some("andPayload.andSig".into()),
                ..Default::default()
            },
        ),
    ] {
        validate_and_store_push_tokens(db_path.clone(), device.into(), tokens)
            .await
            .unwrap();
    }

    // 30% is quiet, 24% alerts each phone once, lower values of the same period stay quiet.
    let pushes = pushes_for_quotas(
        &paths,
        &relay_cfg,
        &recorded,
        vec![claude(30, 80), claude(24, 80), claude(12, 80), claude(0, 80)],
    )
    .await;
    assert_eq!(pushes.len(), 2, "{pushes:?}");
    let ios = pushes.iter().find(|p| p["platform"] == "ios").unwrap();
    assert_eq!(ios["kind"], "alert");
    assert_eq!(ios["alert"]["title"], "Claude: 24% left");
    assert!(ios["alert"]["body"].as_str().unwrap().starts_with("5-hour limit. Resets at "));
    assert_eq!(ios["alert"]["priority"], 5);
    assert!(ios["alert"].get("session_key").is_none());
    let android = pushes.iter().find(|p| p["platform"] == "android").unwrap();
    assert_eq!(android["fcm"]["priority"], "normal");
    assert!(android.to_string().find("Claude").is_none());
    let plain =
        decrypt_fcm_envelope(&android_e2ee, "dev-and", android["fcm"]["e"].as_str().unwrap()).unwrap();
    let fcm: Value = serde_json::from_slice(&plain).unwrap();
    assert_eq!(fcm["title"], "Claude: 24% left");
    assert_eq!(fcm["kind"], "quota_low");
    assert_eq!(fcm["is_completion"], true);

    // After a restart the same period stays quiet, while the weekly window has its own alert.
    let weekly = pushes_for_quotas(
        &paths,
        &relay_cfg,
        &recorded,
        vec![claude(3, 80), claude(2, 80), claude(2, 0)],
    )
    .await;
    assert_eq!(weekly.len(), 2, "{weekly:?}");
    let ios = weekly.iter().find(|p| p["platform"] == "ios").unwrap();
    assert_eq!(ios["alert"]["title"], "Claude hit its limit");
    assert!(ios["alert"]["body"].as_str().unwrap().starts_with("Weekly limit. Resets "));

    // First round of an agent after start: both Codex windows are low, only the lower one is
    // sent and the other is not made up for later. Stale reports and privacy mode follow.
    relay_cfg.push_privacy_mode = true;
    let codex = |five: u8, week: u8| {
        quota(
            AgentKind::Codex,
            &[("5h", five, now + 2 * HOUR), ("7d", week, now + 50 * HOUR)],
        )
    };
    let mut stale = quota(AgentKind::Antigravity, &[("5h", 5, now + 2 * HOUR)]);
    stale.updated_at_ms = now - 30 * 60_000;
    let first = pushes_for_quotas(
        &paths,
        &relay_cfg,
        &recorded,
        vec![stale, codex(20, 9), codex(19, 8)],
    )
    .await;
    assert_eq!(first.len(), 2, "{first:?}");
    let ios = first.iter().find(|p| p["platform"] == "ios").unwrap();
    assert_eq!(ios["alert"]["title"], "Herdall");
    assert_eq!(ios["alert"]["body"], "An agent limit is running low");
    assert!(!ios["alert"].to_string().to_lowercase().contains("codex"));
    let android = first.iter().find(|p| p["platform"] == "android").unwrap();
    let plain =
        decrypt_fcm_envelope(&android_e2ee, "dev-and", android["fcm"]["e"].as_str().unwrap()).unwrap();
    let fcm: Value = serde_json::from_slice(&plain).unwrap();
    assert_eq!(fcm["title"], "Codex: 9% left");

    server_task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relay_file_preview_caps_rpc_revocation_and_nonblocking_ping_pong() {
    use herdall::file_preview::{FilePreviewConfig, FilePreviewMode, FilePreviewService};

    let tmp = TempDir::new().unwrap();
    let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
    paths.ensure_dirs().unwrap();

    let project_dir = tmp.path().join("repo");
    std::fs::create_dir_all(&project_dir).unwrap();
    let preview_file = project_dir.join("notes.md");
    std::fs::write(&preview_file, "# Preview Plan\nRelay content works!\n").unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let mut cfg = RelayConfig::generate_new(true).unwrap();
    cfg.url = format!("http://127.0.0.1:{}", addr.port());
    save_relay_config(&paths, &cfg).unwrap();
    let room_id = cfg.room_id();

    let endpoints = DetectedEndpoints {
        hostname: "test-mac.local".into(),
        local_mdns_host: Some("test-mac.local".into()),
        tailscale_ips: vec![],
        lan_ips: vec!["127.0.0.1".into()],
    };
    let tls_id = load_or_create_tls_identity(&paths, &endpoints).unwrap();
    let fp_b64 = tls_id.fingerprint_sha256_b64url.clone();

    let db_path = paths.db_path();
    let store = SqliteStore::open_writer(&db_path).unwrap();
    let engine = SessionEngine::start(store).unwrap();
    let pairing = PairingManager::new();
    let relay = RelayHandle::new(paths.clone(), cfg.clone());
    let (stop_tx, stop_rx) = watch::channel(false);

    // Seed session with touched file
    engine
        .ingest_and_wait(RawHookEnvelope {
            agent: AgentKind::Claude,
            event_hint: "PostToolUse".into(),
            received_at_ms: 2_000_000_000_000,
            parent_pid: None,
            env_hints: EnvHints::default(),
            payload: json!({
                "session_id": "relay-fp-1",
                "cwd": project_dir.to_string_lossy(),
                "hook_event_name": "PostToolUse",
                "tool_name": "Edit",
                "tool_input": {
                    "file_path": preview_file.to_string_lossy()
                }
            }),
            usage_hint: None,
            outcome_detail: None,
            turn_end_hint: None,
            gate_lease: false,
        })
        .await
        .unwrap();

    // Mint paired device directly
    let now_ms = chrono::Utc::now().timestamp_millis();
    let active_pair = pairing.start_pairing(now_ms);
    let minted = pairing
        .exchange_code(&db_path, &active_pair.code, "iPhone Test", "ios", now_ms)
        .unwrap();
    let e2ee_key = decode_b64url_32(&minted.e2ee_key).unwrap();

    let fp_cfg = Arc::new(Mutex::new(FilePreviewConfig {
        mode: FilePreviewMode::AllTouched,
        allow_remote: true,
    }));
    let fp_svc = Arc::new(FilePreviewService::with_home_dir(Some(
        tmp.path().to_path_buf(),
    )));

    let ctx = RelayClientContext {
        engine: engine.clone(),
        replies: herdall::open_reply::dispatch::ReplyDesk::new(
            engine.clone(),
            Default::default(),
            tmp.path().to_path_buf(),
            paths.clone(),
        ),
        pairing: pairing.clone(),
        relay: relay.clone(),
        gate: Arc::new(herdall::gate::GateBroker::new(
            paths.clone(),
            engine.daemon_epoch().to_string(),
        )),
        apns: test_dispatcher(&paths, &relay),
        steering: Arc::new(herdall::steering::SteeringBroker::from_paths(paths.clone())),
        inbox: Arc::new(herdall::inbox::InboxManager::new(paths.clone())),
        handoff_cfg: Arc::new(Mutex::new(herdall::handoff::HandoffConfig::default())),
        file_preview_cfg: fp_cfg.clone(),
        file_preview_svc: fp_svc.clone(),
        paths: paths.clone(),
        db_path: db_path.clone(),
        home_dir: tmp.path().to_path_buf(),
        host_name: "Test Mac".into(),
        tls_fingerprint: fp_b64,
    };
    let client_task = tokio::spawn(run_relay_client(ctx, stop_rx));

    let (tcp, _) = tokio::time::timeout(Duration::from_secs(3), listener.accept())
        .await
        .unwrap()
        .unwrap();
    let ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
    let (mut mock_tx, mut mock_rx) = ws.split();

    // Perform E2EE handshake (hs_c -> hs_h)
    let conn_id = "conn-fp-1";
    let c_ephem = EphemeralP256::generate().unwrap();
    let c_nonce = random_bytes::<32>().unwrap();
    let c_mac = compute_c_mac(&e2ee_key, &room_id, &minted.device_id, &c_nonce, &c_ephem.public_key_65).unwrap();
    let hs_c = json!({
        "t": "hs_c",
        "conn_id": conn_id,
        "device_id": minted.device_id,
        "c_nonce": URL_SAFE_NO_PAD.encode(c_nonce),
        "c_pub": URL_SAFE_NO_PAD.encode(c_ephem.public_key_65),
        "mac": URL_SAFE_NO_PAD.encode(c_mac),
    });
    mock_tx.send(Message::Text(hs_c.to_string().into())).await.unwrap();

    let hs_h_msg = tokio::time::timeout(Duration::from_secs(3), mock_rx.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let hs_h: Value = serde_json::from_str(hs_h_msg.to_text().unwrap()).unwrap();
    assert_eq!(hs_h["t"], "hs_h");
    let h_nonce_b = decode_b64url_32(hs_h["h_nonce"].as_str().unwrap()).unwrap();
    let h_pub = decode_b64url_65_p256_pub(hs_h["h_pub"].as_str().unwrap()).unwrap();
    let ss = c_ephem.agree(&h_pub).unwrap();
    let keys = derive_session_keys(
        &e2ee_key,
        &ss,
        &room_id,
        &minted.device_id,
        &c_nonce,
        &h_nonce_b,
    )
    .unwrap();
    let mut client_cipher = SessionCipher::new_client(room_id.clone(), minted.device_id.clone(), keys);

    // Send hello -> verify caps.file_preview_mode == "all_touched"
    let hello_e = client_cipher
        .encrypt_frame_b64(&serde_json::to_vec(&json!({
            "t": "hello",
            "device_token": minted.device_token,
            "include_ended": true,
        })).unwrap())
        .unwrap();
    mock_tx
        .send(Message::Text(
            json!({
                "t": "c2h",
                "conn_id": conn_id,
                "device_id": minted.device_id,
                "e": hello_e,
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();

    let hello_reply_msg = tokio::time::timeout(Duration::from_secs(3), mock_rx.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let hello_outer: Value = serde_json::from_str(hello_reply_msg.to_text().unwrap()).unwrap();
    assert_eq!(hello_outer["t"], "h2c");
    let hello_inner: Value = serde_json::from_slice(
        &client_cipher
            .decrypt_frame_b64(hello_outer["e"].as_str().unwrap())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(hello_inner["caps"]["file_preview_mode"], "all_touched");
    assert_eq!(hello_inner["caps"]["long_turn_notify_secs"], 60);
    assert_eq!(hello_inner["caps"]["host_os"], std::env::consts::OS);
    let host_tag = hello_inner["caps"]["alert_host_tag"].as_str().unwrap();
    assert_eq!(host_tag.len(), 16);

    // Send file_preview_req + immediate WS "ping" to confirm non-blocking WS loop
    let req_e = client_cipher
        .encrypt_frame_b64(&serde_json::to_vec(&json!({
            "t": "file_preview_req",
            "call_id": "fp-call-1",
            "session_key": "claude:relay-fp-1",
            "path": "notes.md",
            "mode": "content",
        })).unwrap())
        .unwrap();
    mock_tx
        .send(Message::Text(
            json!({
                "t": "c2h",
                "conn_id": conn_id,
                "device_id": minted.device_id,
                "e": req_e,
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    mock_tx.send(Message::Text("ping".into())).await.unwrap();

    let mut saw_pong = false;
    let mut fp_res: Option<Value> = None;
    for _ in 0..10 {
        if saw_pong && fp_res.is_some() {
            break;
        }
        let msg = tokio::time::timeout(Duration::from_secs(3), mock_rx.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let text = msg.to_text().unwrap();
        if text == "pong" {
            saw_pong = true;
            continue;
        }
        let outer: Value = serde_json::from_str(text).unwrap();
        if outer["t"] == "h2c" {
            let inner: Value = serde_json::from_slice(
                &client_cipher
                    .decrypt_frame_b64(outer["e"].as_str().unwrap())
                    .unwrap(),
            )
            .unwrap();
            if inner["t"] == "file_preview_res" {
                fp_res = Some(inner);
            }
        }
    }
    assert!(saw_pong, "expected WS pong while file_preview_req was in flight");
    let fp_res = fp_res.expect("expected file_preview_res");
    assert_eq!(fp_res["call_id"], "fp-call-1");
    assert_eq!(fp_res["ok"], true);
    assert_eq!(fp_res["preview"]["ok"], true);
    assert!(fp_res["preview"]["content"]
        .as_str()
        .unwrap()
        .contains("Relay content works!"));

    // An image travels in parts, each in one frame below the relay's 512 KiB limit.
    let mut picture = b"\x89PNG\r\n\x1a\n".to_vec();
    picture.extend((0..600_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8));
    std::fs::write(&preview_file, &picture).unwrap();
    let mut received: Vec<u8> = Vec::new();
    let mut tag: Option<String> = None;
    let mut parts = 0;
    while received.len() < picture.len() {
        send_c2h_inner(
            &mut mock_tx,
            &mut client_cipher,
            conn_id,
            &minted.device_id,
            json!({
                "t": "file_preview_req",
                "call_id": format!("img-{parts}"),
                "session_key": "claude:relay-fp-1",
                "path": "notes.md",
                "mode": "auto",
                "accept_images": true,
                "image_offset": received.len(),
                "image_tag": tag,
            }),
        )
        .await;
        let msg = tokio::time::timeout(Duration::from_secs(3), mock_rx.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let text = msg.to_text().unwrap();
        assert!(text.len() < 512 * 1024, "frame of {} bytes", text.len());
        let outer: Value = serde_json::from_str(text).unwrap();
        let inner: Value = serde_json::from_slice(
            &client_cipher
                .decrypt_frame_b64(outer["e"].as_str().unwrap())
                .unwrap(),
        )
        .unwrap();
        assert_eq!(inner["call_id"], format!("img-{parts}"));
        let image = &inner["preview"]["image"];
        assert_eq!(image["media_type"], "image/png");
        assert_eq!(image["total_bytes"], picture.len());
        assert_eq!(image["offset"], received.len());
        tag = Some(image["tag"].as_str().unwrap().to_string());
        received.extend(
            base64::engine::general_purpose::STANDARD
                .decode(image["data"].as_str().unwrap())
                .unwrap(),
        );
        parts += 1;
    }
    assert_eq!(parts, 3);
    assert_eq!(received, picture);

    // A phone that does not ask for images gets the reply it always got.
    send_c2h_inner(
        &mut mock_tx,
        &mut client_cipher,
        conn_id,
        &minted.device_id,
        json!({
            "t": "file_preview_req",
            "call_id": "old-app",
            "session_key": "claude:relay-fp-1",
            "path": "notes.md",
            "mode": "auto",
        }),
    )
    .await;
    let old_app = read_h2c_inner(&mut mock_rx, &mut client_cipher, "file_preview_res").await;
    assert_eq!(old_app["preview"]["error_code"], "binary_file");
    assert!(old_app["preview"].get("image").is_none());

    send_c2h_inner(&mut mock_tx, &mut client_cipher, conn_id, &minted.device_id, json!({ "t": "history_req" })).await;
    let history = read_h2c_inner(&mut mock_rx, &mut client_cipher, "history_res").await;
    assert_eq!((&history["ok"], &history["history"]["has_more"]), (&json!(true), &json!(false)), "{history}");
    assert!(history["history"]["sessions"].is_array());

    // Errors carry a stable code next to the old text.
    for (request, reply, code) in [
        (json!({ "t": "steering_enqueue", "session_key": "claude:relay-fp-1", "text": "x" }), "steering_res", "not_allowed"),
        (json!({ "t": "handoff_launch", "session_key": "claude:relay-fp-1", "target_agent": "codex" }), "handoff_launch_res", "not_allowed"),
        (json!({ "t": "session_reply", "session_key": "claude:relay-fp-1", "text": "x" }), "session_reply_res", "not_allowed"),
        (json!({ "t": "gate_decide", "gate_id": "x", "payload_digest": "y", "decision": "allow" }), "gate_res", "not_allowed"),
        (json!({ "t": "gate_rules_revoke", "session_key": "claude:relay-fp-1" }), "gate_rules_revoke_res", "not_allowed"),
        (json!({ "t": "action", "function": "pin_session", "session_key": "claude:gone" }), "action_res", "session_not_found"),
        (json!({ "t": "inbox_chunk", "transfer_id": "t1", "session_key": "claude:relay-fp-1", "chunk_index": 0, "total_chunks": 1, "data_b64": "aGVsbG8=" }), "inbox_res", "image_unsupported"),
        (json!({ "t": "handoff_req", "session_key": "claude:gone" }), "handoff_res", "session_not_found"),
        (json!({ "t": "file_preview_req", "session_key": "claude:gone", "path": "a" }), "file_preview_res", "session_not_found"),
        (json!({ "t": "push_tokens" }), "push_tokens_res", "bad_request"),
    ] {
        send_c2h_inner(&mut mock_tx, &mut client_cipher, conn_id, &minted.device_id, request).await;
        let answer = read_h2c_inner(&mut mock_rx, &mut client_cipher, reply).await;
        assert_eq!(answer["ok"], false, "{answer}");
        assert_eq!(answer["error_code"], code, "{answer}");
        assert!(!answer["error"].as_str().unwrap().is_empty());
    }

    // Revoke device directly in SQLite (without triggering broadcast) to test per-request revocation check!
    {
        let writer = SqliteStore::open_writer(&db_path).unwrap();
        writer
            .revoke_device(&minted.device_id, now_ms + 1000)
            .unwrap();
    }
    let req2_e = client_cipher
        .encrypt_frame_b64(&serde_json::to_vec(&json!({
            "t": "file_preview_req",
            "call_id": "fp-call-revoked",
            "session_key": "claude:relay-fp-1",
            "path": "notes.md",
            "mode": "content",
        })).unwrap())
        .unwrap();
    mock_tx
        .send(Message::Text(
            json!({
                "t": "c2h",
                "conn_id": conn_id,
                "device_id": minted.device_id,
                "e": req2_e,
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();

    let rev_msg = tokio::time::timeout(Duration::from_secs(3), mock_rx.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let rev_outer: Value = serde_json::from_str(rev_msg.to_text().unwrap()).unwrap();
    assert_eq!(rev_outer["t"], "h2c");
    let rev_inner: Value = serde_json::from_slice(
        &client_cipher
            .decrypt_frame_b64(rev_outer["e"].as_str().unwrap())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(rev_inner["t"], "file_preview_res");
    assert_eq!(rev_inner["call_id"], "fp-call-revoked");
    assert_eq!(rev_inner["ok"], false);
    assert_eq!(rev_inner["error"], "device_revoked");

    let _ = stop_tx.send(true);
    let _ = tokio::time::timeout(Duration::from_secs(3), client_task).await;
    engine.shutdown_and_drain().await;
}

type MockWsTx = futures_util::stream::SplitSink<
    tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>,
    Message,
>;
type MockWsRx = futures_util::stream::SplitStream<
    tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>,
>;

async fn send_c2h_inner(
    tx: &mut MockWsTx,
    cipher: &mut SessionCipher,
    conn_id: &str,
    device_id: &str,
    inner: Value,
) {
    let e = cipher
        .encrypt_frame_b64(&serde_json::to_vec(&inner).unwrap())
        .unwrap();
    tx.send(Message::Text(
        json!({ "t": "c2h", "conn_id": conn_id, "device_id": device_id, "e": e })
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
}

/// Read frames until an encrypted inner frame of type `want` arrives, skipping stream updates.
async fn read_h2c_inner(rx: &mut MockWsRx, cipher: &mut SessionCipher, want: &str) -> Value {
    for _ in 0..20 {
        let msg = tokio::time::timeout(Duration::from_secs(3), rx.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let Ok(text) = msg.to_text() else { continue };
        let Ok(outer) = serde_json::from_str::<Value>(text) else { continue };
        if outer["t"] != "h2c" {
            continue;
        }
        let inner: Value =
            serde_json::from_slice(&cipher.decrypt_frame_b64(outer["e"].as_str().unwrap()).unwrap())
                .unwrap();
        if inner["t"] == want {
            return inner;
        }
    }
    panic!("no `{want}` frame arrived");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relay_gate_extend_requires_relay_approval_and_kicks_a_revoked_device() {
    use herdall::gate::{GateConfigPatch, GateRegisterContext, GateRegisterOutcome};

    let tmp = TempDir::new().unwrap();
    let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
    paths.ensure_dirs().unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mut cfg = RelayConfig::generate_new(true).unwrap();
    cfg.url = format!("http://127.0.0.1:{}", addr.port());
    save_relay_config(&paths, &cfg).unwrap();
    let room_id = cfg.room_id();

    let endpoints = DetectedEndpoints {
        hostname: "test-mac.local".into(),
        local_mdns_host: Some("test-mac.local".into()),
        tailscale_ips: vec![],
        lan_ips: vec!["127.0.0.1".into()],
    };
    let tls_id = load_or_create_tls_identity(&paths, &endpoints).unwrap();

    let db_path = paths.db_path();
    let engine = SessionEngine::start(SqliteStore::open_writer(&db_path).unwrap()).unwrap();
    let pairing = PairingManager::new();
    let relay = RelayHandle::new(paths.clone(), cfg.clone());
    let (stop_tx, stop_rx) = watch::channel(false);

    let now_ms = chrono::Utc::now().timestamp_millis();
    let active_pair = pairing.start_pairing(now_ms);
    let minted = pairing
        .exchange_code(&db_path, &active_pair.code, "iPhone Test", "ios", now_ms)
        .unwrap();
    let e2ee_key = decode_b64url_32(&minted.e2ee_key).unwrap();

    // Gates are on, but this device may not decide over the relay yet.
    let gate = Arc::new(herdall::gate::GateBroker::new(
        paths.clone(),
        engine.daemon_epoch().to_string(),
    ));
    gate.update_config(GateConfigPatch {
        enabled: Some(true),
        allow_remote_relay: Some(true),
        ..Default::default()
    })
    .unwrap();
    let input = json!({ "command": "cargo build" });
    let (info, mut deadline) = match gate
        .register_or_auto_allow_with(
            "claude:relay-gate-1".into(),
            AgentKind::Claude,
            "Bash".into(),
            Some(&input),
            Some("/tmp/repo"),
            now_ms,
            GateRegisterContext {
                lease_capable: true,
                ..Default::default()
            },
        )
        .unwrap()
    {
        GateRegisterOutcome::Pending(info, _rx, deadline) => (*info, deadline),
        GateRegisterOutcome::AutoAllowed { .. } => panic!("expected a pending gate"),
    };
    let initial_deadline = *deadline.borrow_and_update();

    let ctx = RelayClientContext {
        engine: engine.clone(),
        replies: herdall::open_reply::dispatch::ReplyDesk::new(
            engine.clone(),
            Default::default(),
            tmp.path().to_path_buf(),
            paths.clone(),
        ),
        pairing: pairing.clone(),
        relay: relay.clone(),
        gate: gate.clone(),
        apns: test_dispatcher(&paths, &relay),
        steering: Arc::new(herdall::steering::SteeringBroker::from_paths(paths.clone())),
        inbox: Arc::new(herdall::inbox::InboxManager::new(paths.clone())),
        handoff_cfg: Arc::new(Mutex::new(herdall::handoff::HandoffConfig::default())),
        file_preview_cfg: Arc::new(Mutex::new(herdall::file_preview::FilePreviewConfig::default())),
        file_preview_svc: Arc::new(herdall::file_preview::FilePreviewService::new()),
        paths: paths.clone(),
        db_path: db_path.clone(),
        home_dir: tmp.path().to_path_buf(),
        host_name: "Test Mac".into(),
        tls_fingerprint: tls_id.fingerprint_sha256_b64url.clone(),
    };
    let client_task = tokio::spawn(run_relay_client(ctx, stop_rx));

    let (tcp, _) = tokio::time::timeout(Duration::from_secs(3), listener.accept())
        .await
        .unwrap()
        .unwrap();
    let ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
    let (mut mock_tx, mut mock_rx) = ws.split();

    let conn_id = "conn-gate-ext-1";
    let device_id = minted.device_id.clone();
    let c_ephem = EphemeralP256::generate().unwrap();
    let c_nonce = random_bytes::<32>().unwrap();
    let c_mac =
        compute_c_mac(&e2ee_key, &room_id, &device_id, &c_nonce, &c_ephem.public_key_65).unwrap();
    mock_tx
        .send(Message::Text(
            json!({
                "t": "hs_c",
                "conn_id": conn_id,
                "device_id": device_id,
                "c_nonce": URL_SAFE_NO_PAD.encode(c_nonce),
                "c_pub": URL_SAFE_NO_PAD.encode(c_ephem.public_key_65),
                "mac": URL_SAFE_NO_PAD.encode(c_mac),
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    let hs_h_msg = tokio::time::timeout(Duration::from_secs(3), mock_rx.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let hs_h: Value = serde_json::from_str(hs_h_msg.to_text().unwrap()).unwrap();
    assert_eq!(hs_h["t"], "hs_h");
    let h_nonce = decode_b64url_32(hs_h["h_nonce"].as_str().unwrap()).unwrap();
    let h_pub = decode_b64url_65_p256_pub(hs_h["h_pub"].as_str().unwrap()).unwrap();
    let ss = c_ephem.agree(&h_pub).unwrap();
    let keys =
        derive_session_keys(&e2ee_key, &ss, &room_id, &device_id, &c_nonce, &h_nonce).unwrap();
    let mut cipher = SessionCipher::new_client(room_id.clone(), device_id.clone(), keys);

    send_c2h_inner(
        &mut mock_tx,
        &mut cipher,
        conn_id,
        &device_id,
        json!({ "t": "hello", "device_token": minted.device_token, "include_ended": true }),
    )
    .await;
    read_h2c_inner(&mut mock_rx, &mut cipher, "a2ui").await;

    let extend_req = |call_id: &str| {
        json!({
            "t": "gate_extend",
            "call_id": call_id,
            "gate_id": info.gate_id,
            "payload_digest": info.payload_digest,
        })
    };

    // 1. A device not approved for relay decisions is refused, and the deadline stays put.
    send_c2h_inner(&mut mock_tx, &mut cipher, conn_id, &device_id, extend_req("ext-1")).await;
    let refused = read_h2c_inner(&mut mock_rx, &mut cipher, "gate_extend_res").await;
    assert_eq!(refused["call_id"], "ext-1");
    assert_eq!(refused["ok"], false);
    assert_eq!(
        refused["error"],
        "remote relay approval is not enabled for this device"
    );
    assert_eq!(refused["error_code"], "not_allowed");
    assert!(!deadline.has_changed().unwrap());

    // 2. Once approved, the extend goes through and the reply carries both expiries.
    gate.update_config(GateConfigPatch {
        add_device_id: Some(device_id.clone()),
        ..Default::default()
    })
    .unwrap();
    send_c2h_inner(&mut mock_tx, &mut cipher, conn_id, &device_id, extend_req("ext-2")).await;
    let ok = read_h2c_inner(&mut mock_rx, &mut cipher, "gate_extend_res").await;
    assert_eq!(ok["call_id"], "ext-2");
    assert_eq!(ok["ok"], true);
    let step_ms = (herdall::gate::GATE_EXTEND_STEP_SEC as i64) * 1000;
    let extended_to = ok["expires_at_ms"].as_i64().unwrap();
    assert_eq!(extended_to, initial_deadline + step_ms);
    assert_eq!(ok["max_expires_at_ms"].as_i64(), info.max_expires_at_ms);
    assert_eq!(*deadline.borrow_and_update(), extended_to);
    let audit = std::fs::read_to_string(paths.gate_audit_log_path()).unwrap();
    assert!(audit.contains(&format!("relay:{device_id}")));

    // A changed and an unknown request are told apart.
    for (gate_id, digest, code) in [
        (info.gate_id.clone(), "0".repeat(64), "request_changed"),
        ("f".repeat(32), info.payload_digest.clone(), "request_closed"),
    ] {
        for (op, reply) in [("gate_extend", "gate_extend_res"), ("gate_decide", "gate_res")] {
            send_c2h_inner(
                &mut mock_tx,
                &mut cipher,
                conn_id,
                &device_id,
                json!({
                    "t": op, "call_id": "x", "gate_id": gate_id, "payload_digest": digest,
                    "decision": "allow",
                }),
            )
            .await;
            let answer = read_h2c_inner(&mut mock_rx, &mut cipher, reply).await;
            assert_eq!(answer["ok"], false);
            assert_eq!(answer["error_code"], code);
        }
    }
    assert_eq!(gate.pending_count(), 1);

    // 3. A device revoked in SQLite (no live broadcast) is kicked on its next extend, which
    //    leaves the gate untouched.
    SqliteStore::open_writer(&db_path)
        .unwrap()
        .revoke_device(&device_id, now_ms + 1_000)
        .unwrap();
    send_c2h_inner(&mut mock_tx, &mut cipher, conn_id, &device_id, extend_req("ext-3")).await;
    let expected_proof = compute_revocation_proof(&e2ee_key, &room_id, &device_id);
    let mut saw_revoked = false;
    let mut saw_kick = false;
    for _ in 0..10 {
        let msg = tokio::time::timeout(Duration::from_secs(3), mock_rx.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let Ok(text) = msg.to_text() else { continue };
        let Ok(outer) = serde_json::from_str::<Value>(text) else { continue };
        if outer["t"] == "h2c" {
            let inner: Value = serde_json::from_slice(
                &cipher.decrypt_frame_b64(outer["e"].as_str().unwrap()).unwrap(),
            )
            .unwrap();
            assert_ne!(inner["t"], "gate_extend_res", "a revoked device gets no extend reply");
            if inner["t"] == "revoked" {
                saw_revoked = true;
            }
        } else if outer["t"] == "kick" {
            assert_eq!(outer["device_id"], device_id.as_str());
            assert_eq!(outer["proof"], expected_proof);
            saw_kick = true;
        }
        if saw_revoked && saw_kick {
            break;
        }
    }
    assert!(saw_revoked && saw_kick);
    assert!(!deadline.has_changed().unwrap());
    assert_eq!(gate.pending_count(), 1);

    let _ = stop_tx.send(true);
    let _ = tokio::time::timeout(Duration::from_secs(3), client_task).await;
    engine.shutdown_and_drain().await;
}
