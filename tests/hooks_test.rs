use herdall::hooks::{
    check_hooks, install_hooks, quote_bin, resolve_binary_path, uninstall_hooks, HookActionOptions,
};
use herdall::paths::HerdallPaths;
use herdall::protocol::AgentKind;
use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use tempfile::TempDir;

#[test]
fn quote_bin_uses_posix_single_quotes_preventing_shell_injection() {
    let nasty = Path::new("/Users/my $USER/it's `rm -rf`; \"bad\"/herdall");
    assert_eq!(
        quote_bin(nasty),
        "'/Users/my $USER/it'\\''s `rm -rf`; \"bad\"/herdall'"
    );
}

#[test]
fn resolve_binary_path_rejects_relative_and_debug_without_override() {
    let tmp = TempDir::new().unwrap();
    let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));

    assert!(
        resolve_binary_path(&paths, Some(Path::new("relative/herdall")), false, true, false)
            .is_err()
    );

    // In `cargo test`, `cfg!(debug_assertions)` is true, so default without --allow-debug must fail
    if cfg!(debug_assertions) {
        assert!(resolve_binary_path(&paths, None, false, false, false).is_err());
    }

    // Valid absolute executable succeeds; --install-bin --dry-run returns target without copying
    let bin = tmp.path().join("herdall-bin");
    fs::write(&bin, b"#!/bin/sh\n").unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(resolve_binary_path(&paths, Some(&bin), false, false, false).is_ok());
    let dry_target = resolve_binary_path(&paths, Some(&bin), true, false, true).unwrap();
    assert_eq!(dry_target, paths.installed_binary_path());
    assert!(!paths.installed_binary_path().exists());
}

#[test]
fn install_is_idempotent_non_destructive_and_uses_nested_grok_schema() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().to_path_buf();
    let herdall_paths = HerdallPaths::from_root(home.join(".herdall"));
    let fake_bin = home.join(".herdall/bin/herdall");
    fs::create_dir_all(fake_bin.parent().unwrap()).unwrap();
    fs::write(&fake_bin, b"#!/bin/sh\n").unwrap();
    fs::set_permissions(&fake_bin, fs::Permissions::from_mode(0o755)).unwrap();

    // Pre-existing Antigravity hook
    let agy_path = home.join(".gemini/config/hooks.json");
    fs::create_dir_all(agy_path.parent().unwrap()).unwrap();
    fs::write(
        &agy_path,
        serde_json::to_string_pretty(&json!({
            "my-linter": {
                "PostToolUse": [{ "matcher": "run_command", "hooks": [{ "type": "command", "command": "./lint.sh" }] }]
            }
        }))
        .unwrap(),
    )
    .unwrap();

    // Pre-existing Claude config WITH a sibling user hook inside the SAME group as a stale herdall hook
    let claude_path = home.join(".claude/settings.json");
    fs::create_dir_all(claude_path.parent().unwrap()).unwrap();
    fs::write(
        &claude_path,
        serde_json::to_string_pretty(&json!({
            "theme": "dark",
            "hooks": {
                "Stop": [{
                    "hooks": [
                        { "type": "command", "command": "echo keep-me" },
                        { "type": "command", "command": "/old/herdall emit --agent claude --event Stop" }
                    ]
                }]
            }
        }))
        .unwrap(),
    )
    .unwrap();
    fs::set_permissions(&claude_path, fs::Permissions::from_mode(0o600)).unwrap();

    // Pre-existing Cursor / Grok Build Desktop config with 0600 perms, sibling user hook, and stale herdall hook
    let cursor_path = home.join(".cursor/hooks.json");
    fs::create_dir_all(cursor_path.parent().unwrap()).unwrap();
    fs::write(
        &cursor_path,
        serde_json::to_string_pretty(&json!({
            "version": 1,
            "hooks": {
                "stop": [
                    { "command": "echo cursor-keep-me", "timeout": 10 },
                    { "command": "/old/herdall emit --agent grok --event stop", "timeout": 5 }
                ]
            }
        }))
        .unwrap(),
    )
    .unwrap();
    fs::set_permissions(&cursor_path, fs::Permissions::from_mode(0o600)).unwrap();

    let opts = HookActionOptions {
        home_dir: home.clone(),
        herdall_paths: herdall_paths.clone(),
        binary_path: fake_bin.clone(),
        agents: vec![AgentKind::Antigravity, AgentKind::Claude, AgentKind::Grok],
        dry_run: false,
        may_write_documents: true,
    };
    // A Claude Code new enough for every versioned hook event (TaskCreated/TaskCompleted >= 2.1.84).
    herdall::hooks::claude_version::store_if_newer(
        &herdall_paths,
        herdall::hooks::claude_version::ClaudeVersion(2, 1, 351),
    )
    .unwrap();

    // First install writes all 4 hook files and backs up existing Antigravity + Claude + Cursor configs at 0600
    let r1 = install_hooks(&opts).unwrap();
    assert_eq!(r1.len(), 4);
    assert!(r1.iter().all(|r| r.changed));
    let backups1: Vec<_> = fs::read_dir(herdall_paths.backups_dir())
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert_eq!(backups1.len(), 3);
    for b in &backups1 {
        let mode = fs::metadata(b.path()).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    // Second install is byte-identical no-op (changed == false, zero extra backups)
    let r2 = install_hooks(&opts).unwrap();
    assert!(r2.iter().all(|r| !r.changed));
    let backups2: Vec<_> = fs::read_dir(herdall_paths.backups_dir())
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert_eq!(backups2.len(), 3);

    // Antigravity installs passive PreToolUse (`*`) and keeps user hook (never installs `herdall gate`)
    let agy_raw = fs::read_to_string(&agy_path).unwrap();
    assert!(!agy_raw.contains("gate --agent antigravity"));
    let agy_val: Value = serde_json::from_str(&agy_raw).unwrap();
    assert!(agy_val.get("my-linter").is_some());
    let agy_pre = agy_val["herdall"]["PreToolUse"].as_array().unwrap();
    assert_eq!(agy_pre.len(), 1);
    assert_eq!(agy_pre[0]["matcher"], "*");
    assert!(agy_pre[0]["hooks"][0]["command"]
        .as_str()
        .unwrap()
        .contains("emit --agent antigravity --event PreToolUse"));

    // Claude preserves 0600 permissions, has timeout: 5, and preserves sibling `echo keep-me`
    let claude_mode = fs::metadata(&claude_path).unwrap().permissions().mode() & 0o777;
    assert_eq!(claude_mode, 0o600);
    let claude_val: Value =
        serde_json::from_str(&fs::read_to_string(&claude_path).unwrap()).unwrap();
    assert_eq!(claude_val["theme"], "dark");
    let stop_groups = claude_val["hooks"]["Stop"].as_array().unwrap();
    assert_eq!(stop_groups.len(), 2);
    assert_eq!(stop_groups[0]["hooks"][0]["command"], "echo keep-me");
    assert_eq!(stop_groups[1]["hooks"][0]["timeout"], 5);
    assert!(claude_val["hooks"]["TaskCreated"].as_array().unwrap().len() == 1);
    assert!(claude_val["hooks"]["TaskCompleted"].as_array().unwrap().len() == 1);

    // Grok Build Desktop (~/.cursor/hooks.json) preserves 0600 perms, sibling user hook, failClosed: false
    let cursor_mode = fs::metadata(&cursor_path).unwrap().permissions().mode() & 0o777;
    assert_eq!(cursor_mode, 0o600);
    let cursor_val: Value =
        serde_json::from_str(&fs::read_to_string(&cursor_path).unwrap()).unwrap();
    assert_eq!(cursor_val["version"], 1);
    let cursor_stop = cursor_val["hooks"]["stop"].as_array().unwrap();
    assert_eq!(cursor_stop.len(), 2);
    assert_eq!(cursor_stop[0]["command"], "echo cursor-keep-me");
    assert_eq!(cursor_stop[1]["failClosed"], false);
    assert_eq!(cursor_stop[1]["timeout"], 5);
    assert!(cursor_val["hooks"]["postToolUse"].as_array().unwrap().len() == 1);

    // Grok CLI uses nested `{ "hooks": { "PreToolUse": [{ "hooks": [...] }] } }` with NO top-level "name"
    let grok_path = home.join(".grok/hooks/herdall.json");
    let grok_val: Value = serde_json::from_str(&fs::read_to_string(&grok_path).unwrap()).unwrap();
    assert!(grok_val.get("name").is_none());
    assert_eq!(
        grok_val["hooks"]["PreToolUse"][0]["hooks"][0]["type"],
        "command"
    );
    assert_eq!(
        grok_val["hooks"]["PreToolUse"][0]["hooks"][0]["timeout"],
        5
    );
    // The Grok TUI's turn endings besides Stop (unknown names are skipped, so these are safe).
    for event in ["StopFailure", "StopCancelled"] {
        assert_eq!(
            grok_val["hooks"][event][0]["hooks"][0]["command"]
                .as_str()
                .unwrap_or_default()
                .rsplit("--event ")
                .next(),
            Some(event),
            "{event}"
        );
    }

    let statuses = check_hooks(&home);
    assert_eq!(statuses.len(), 9);
    assert!(statuses
        .iter()
        .filter(|s| matches!(
            s.agent,
            AgentKind::Antigravity | AgentKind::Claude | AgentKind::Grok
        ))
        .all(|s| s.installed));
    assert!(statuses
        .iter()
        .filter(|s| !matches!(
            s.agent,
            AgentKind::Antigravity | AgentKind::Claude | AgentKind::Grok
        ))
        .all(|s| !s.installed));

    // Uninstall removes only herdall entries, keeps sibling hooks, and prunes empty event arrays
    uninstall_hooks(&opts).unwrap();
    let claude_after: Value =
        serde_json::from_str(&fs::read_to_string(&claude_path).unwrap()).unwrap();
    let hooks_after = claude_after["hooks"].as_object().unwrap();
    assert_eq!(hooks_after.len(), 1); // Only "Stop" remains; 10 empty event arrays were pruned!
    assert_eq!(hooks_after["Stop"][0]["hooks"][0]["command"], "echo keep-me");

    let cursor_after: Value =
        serde_json::from_str(&fs::read_to_string(&cursor_path).unwrap()).unwrap();
    assert_eq!(cursor_after["version"], 1);
    let cursor_hooks_after = cursor_after["hooks"].as_object().unwrap();
    assert_eq!(cursor_hooks_after.len(), 1);
    assert_eq!(cursor_hooks_after["stop"][0]["command"], "echo cursor-keep-me");
    assert!(!grok_path.exists());
}

#[test]
fn install_and_uninstall_codex_gemini_opencode_windsurf_and_cline_non_destructively() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().to_path_buf();
    let herdall_paths = HerdallPaths::from_root(home.join(".herdall"));
    let fake_bin = home.join(".herdall/bin/herdall");
    fs::create_dir_all(fake_bin.parent().unwrap()).unwrap();
    fs::write(&fake_bin, b"#!/bin/sh\n").unwrap();
    fs::set_permissions(&fake_bin, fs::Permissions::from_mode(0o755)).unwrap();

    // Pre-existing sibling hooks across Codex, Gemini CLI, Windsurf, and a custom user Cline script
    let codex_path = home.join(".codex/hooks.json");
    fs::create_dir_all(codex_path.parent().unwrap()).unwrap();
    fs::write(
        &codex_path,
        serde_json::to_string_pretty(&json!({
            "hooks": {
                "Stop": [{ "hooks": [{ "type": "command", "command": "echo keep-codex" }] }]
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let gemini_path = home.join(".gemini/settings.json");
    fs::create_dir_all(gemini_path.parent().unwrap()).unwrap();
    fs::write(
        &gemini_path,
        serde_json::to_string_pretty(&json!({
            "theme": "Default",
            "hooks": {
                "AfterAgent": [{ "hooks": [{ "type": "command", "command": "echo keep-gemini" }] }]
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let windsurf_path = home.join(".codeium/windsurf/hooks.json");
    fs::create_dir_all(windsurf_path.parent().unwrap()).unwrap();
    fs::write(
        &windsurf_path,
        serde_json::to_string_pretty(&json!({
            "hooks": {
                "post_run_command": [{ "command": "echo keep-windsurf", "show_output": true }]
            }
        }))
        .unwrap(),
    )
    .unwrap();

    // Custom non-herdall Cline hook in ~/.cline/hooks/PreToolUse MUST NOT be overwritten
    let cline_dir = home.join(".cline/hooks");
    fs::create_dir_all(&cline_dir).unwrap();
    let custom_cline_hook = cline_dir.join("PreToolUse");
    fs::write(&custom_cline_hook, "#!/bin/sh\necho user-custom-cline\n").unwrap();
    fs::set_permissions(&custom_cline_hook, fs::Permissions::from_mode(0o755)).unwrap();

    // Also create ~/Documents/Cline to test VS Code Cline mirror installation
    fs::create_dir_all(home.join("Documents/Cline")).unwrap();

    let opts = HookActionOptions {
        home_dir: home.clone(),
        herdall_paths: herdall_paths.clone(),
        binary_path: fake_bin.clone(),
        agents: vec![
            AgentKind::Codex,
            AgentKind::Gemini,
            AgentKind::Opencode,
            AgentKind::Windsurf,
            AgentKind::Cline,
        ],
        dry_run: false,
        may_write_documents: true,
    };

    let r1 = install_hooks(&opts).unwrap();
    // Codex, Gemini, OpenCode, Windsurf, Cline Documents (no managed ~/.cline/hooks set to remove)
    assert_eq!(r1.len(), 5);
    assert!(r1.iter().all(|r| r.changed));

    // Idempotent second install
    let r2 = install_hooks(&opts).unwrap();
    assert!(r2.iter().all(|r| !r.changed));

    // Verify Codex
    let codex_val: Value = serde_json::from_str(&fs::read_to_string(&codex_path).unwrap()).unwrap();
    assert_eq!(codex_val["hooks"]["Stop"].as_array().unwrap().len(), 2);
    assert!(codex_val["hooks"]["PermissionRequest"].as_array().unwrap().len() == 1);

    // Verify Gemini CLI preserves theme + sibling hook and uses ms timeout (5000)
    let gemini_val: Value = serde_json::from_str(&fs::read_to_string(&gemini_path).unwrap()).unwrap();
    assert_eq!(gemini_val["theme"], "Default");
    assert_eq!(
        gemini_val["hooks"]["BeforeTool"][0]["hooks"][0]["timeout"],
        5000
    );
    assert_eq!(gemini_val["hooks"]["AfterAgent"].as_array().unwrap().len(), 2);

    // Verify OpenCode zero-dependency ES module plugin
    let opencode_path = home.join(".config/opencode/plugins/herdall.js");
    let opencode_src = fs::read_to_string(&opencode_path).unwrap();
    assert!(opencode_src.contains("HerdallPlugin"));
    assert!(opencode_src.contains("permission.asked"));
    assert!(opencode_src.contains("tool.execute.before"));
    assert!(opencode_src.contains("message.updated"));
    assert!(opencode_src.contains("USAGE_THROTTLE_MS"));

    // Verify Windsurf preserves sibling hook and sets show_output: false
    let ws_val: Value = serde_json::from_str(&fs::read_to_string(&windsurf_path).unwrap()).unwrap();
    let ws_post = ws_val["hooks"]["post_run_command"].as_array().unwrap();
    assert_eq!(ws_post.len(), 2);
    assert_eq!(ws_post[0]["command"], "echo keep-windsurf");
    assert_eq!(ws_post[1]["show_output"], false);

    // Verify Cline preserved custom PreToolUse and installed the managed executable set once,
    // in ~/Documents/Cline/Hooks (the only folder VS Code reads; the CLI reads both).
    assert_eq!(
        fs::read_to_string(&custom_cline_hook).unwrap(),
        "#!/bin/sh\necho user-custom-cline\n"
    );
    let managed_post = home.join("Documents/Cline/Hooks/PostToolUse");
    assert!(fs::read_to_string(&managed_post).unwrap().contains("# herdall-managed-hook"));
    assert_eq!(fs::metadata(&managed_post).unwrap().permissions().mode() & 0o111, 0o111);
    assert!(home.join("Documents/Cline/Hooks/PreToolUse").is_file());
    assert!(!cline_dir.join("PostToolUse").exists());

    // Uninstall cleans ONLY herdall entries and preserves ALL user hooks & custom Cline script
    uninstall_hooks(&opts).unwrap();
    let codex_after: Value = serde_json::from_str(&fs::read_to_string(&codex_path).unwrap()).unwrap();
    assert_eq!(codex_after["hooks"].as_object().unwrap().len(), 1);
    assert_eq!(codex_after["hooks"]["Stop"][0]["hooks"][0]["command"], "echo keep-codex");

    let gemini_after: Value = serde_json::from_str(&fs::read_to_string(&gemini_path).unwrap()).unwrap();
    assert_eq!(gemini_after["theme"], "Default");
    assert_eq!(gemini_after["hooks"].as_object().unwrap().len(), 1);
    assert_eq!(gemini_after["hooks"]["AfterAgent"][0]["hooks"][0]["command"], "echo keep-gemini");

    assert!(!opencode_path.exists());

    let ws_after: Value = serde_json::from_str(&fs::read_to_string(&windsurf_path).unwrap()).unwrap();
    assert_eq!(ws_after["hooks"].as_object().unwrap().len(), 1);
    assert_eq!(ws_after["hooks"]["post_run_command"][0]["command"], "echo keep-windsurf");

    assert!(custom_cline_hook.exists());
    assert!(!managed_post.exists());
    assert!(!home.join("Documents/Cline/Hooks/PreToolUse").exists());
}

#[test]
fn claude_statusline_wrap_is_idempotent_dry_run_safe_and_restores_verbatim() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().to_path_buf();
    let paths = HerdallPaths::from_root(home.join(".herdall"));
    let fake_bin = home.join("bin/herdall");
    fs::create_dir_all(fake_bin.parent().unwrap()).unwrap();
    fs::write(&fake_bin, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&fake_bin, fs::Permissions::from_mode(0o755)).unwrap();

    let claude_path = home.join(".claude/settings.json");
    fs::create_dir_all(claude_path.parent().unwrap()).unwrap();
    fs::write(
        &claude_path,
        r#"{
  "statusLine": {
    "type": "command",
    "command": "node ~/my-custom-statusline.js",
    "padding": 2
  }
}
"#,
    )
    .unwrap();

    // 1. Dry-run must NOT mutate settings.json or create claude-statusline-original.json
    let dry_opts = HookActionOptions {
        home_dir: home.clone(),
        herdall_paths: paths.clone(),
        binary_path: fake_bin.clone(),
        agents: vec![AgentKind::Claude],
        dry_run: true,
        may_write_documents: true,
    };
    install_hooks(&dry_opts).unwrap();
    assert!(!paths.claude_statusline_backup_path().exists());

    // 2. Real install wraps command, preserves `padding: 2`, and backs up original outside backups/
    let opts = HookActionOptions {
        dry_run: false,
        ..dry_opts
    };
    install_hooks(&opts).unwrap();
    let wrapped: Value = serde_json::from_str(&fs::read_to_string(&claude_path).unwrap()).unwrap();
    assert_eq!(wrapped["statusLine"]["padding"], 2);
    assert!(wrapped["statusLine"]["command"]
        .as_str()
        .unwrap()
        .contains("statusline --agent claude"));
    let backup_val: Value =
        serde_json::from_str(&fs::read_to_string(paths.claude_statusline_backup_path()).unwrap())
            .unwrap();
    assert_eq!(backup_val["command"], "node ~/my-custom-statusline.js");
    assert_eq!(backup_val["padding"], 2);

    // 3. Second install is 100% idempotent — must NOT self-wrap or overwrite backup!
    let reports2 = install_hooks(&opts).unwrap();
    assert!(!reports2[0].changed);
    let backup_val2: Value =
        serde_json::from_str(&fs::read_to_string(paths.claude_statusline_backup_path()).unwrap())
            .unwrap();
    assert_eq!(backup_val2["command"], "node ~/my-custom-statusline.js");

    // 4. Uninstall restores original statusLine verbatim & removes backup even if hooks were removed first
    let mut manual_strip: Value =
        serde_json::from_str(&fs::read_to_string(&claude_path).unwrap()).unwrap();
    manual_strip.as_object_mut().unwrap().remove("hooks");
    fs::write(&claude_path, serde_json::to_vec_pretty(&manual_strip).unwrap()).unwrap();

    let u_reports = uninstall_hooks(&opts).unwrap();
    assert!(u_reports[0].changed);
    let restored: Value = serde_json::from_str(&fs::read_to_string(&claude_path).unwrap()).unwrap();
    assert_eq!(restored["statusLine"]["command"], "node ~/my-custom-statusline.js");
    assert_eq!(restored["statusLine"]["padding"], 2);
    assert!(!paths.claude_statusline_backup_path().exists());

    // 5. If user removes statusLine and a stale backup file exists, re-install cleans up the stale backup
    fs::write(&claude_path, "{}\n").unwrap();
    HerdallPaths::atomic_write(
        &paths.claude_statusline_backup_path(),
        br#"{"type":"command","command":"echo stale"}"#,
        Some(0o600),
    )
    .unwrap();
    install_hooks(&opts).unwrap();
    assert!(!paths.claude_statusline_backup_path().exists());
}

#[test]
fn antigravity_statusline_wraps_existing_and_stacks_with_default_cleanly() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().to_path_buf();
    let paths = HerdallPaths::from_root(home.join(".herdall"));
    let fake_bin = home.join("fake-herdall");
    fs::write(&fake_bin, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&fake_bin, fs::Permissions::from_mode(0o700)).unwrap();

    let opts = HookActionOptions {
        home_dir: home.clone(),
        herdall_paths: paths.clone(),
        binary_path: fake_bin.clone(),
        agents: vec![AgentKind::Antigravity],
        dry_run: false,
        may_write_documents: true,
    };

    // 1. Without ~/.gemini/antigravity-cli present, install only touches ~/.gemini/config/hooks.json
    let reports_no_cli = install_hooks(&opts).unwrap();
    assert_eq!(reports_no_cli.len(), 1);
    let agy_settings_path = home.join(".gemini/antigravity-cli/settings.json");
    assert!(!agy_settings_path.exists());

    // 2. With ~/.gemini/antigravity-cli/settings.json containing empty statusLine (real agy default),
    //    install writes stacked statusLine without creating a backup and preserves sibling keys.
    fs::create_dir_all(agy_settings_path.parent().unwrap()).unwrap();
    fs::write(
        &agy_settings_path,
        r#"{
  "agentMode": "auto",
  "usageIndicators": ["context", "quota", "reset"],
  "statusLine": {
    "type": "",
    "command": "",
    "enabled": true
  }
}
"#,
    )
    .unwrap();
    let reports_cli = install_hooks(&opts).unwrap();
    assert_eq!(reports_cli.len(), 2);
    assert!(reports_cli[1].changed);
    let installed: Value =
        serde_json::from_str(&fs::read_to_string(&agy_settings_path).unwrap()).unwrap();
    assert_eq!(installed["agentMode"], "auto");
    assert_eq!(installed["statusLine"]["type"], "command");
    assert_eq!(installed["statusLine"]["enabled"], true);
    assert_eq!(installed["statusLine"]["stack_with_default"], true);
    assert!(installed["statusLine"]["command"]
        .as_str()
        .unwrap()
        .contains("statusline --agent antigravity"));
    assert!(!paths.antigravity_statusline_backup_path().exists());

    // Idempotent second run
    let reports_cli_2 = install_hooks(&opts).unwrap();
    assert!(!reports_cli_2[1].changed);

    // Uninstall removes our stacked statusLine cleanly while preserving sibling keys
    let u_reports = uninstall_hooks(&opts).unwrap();
    assert!(u_reports.iter().any(|r| r.changed && r.config_path == agy_settings_path));
    let after_uninstall: Value =
        serde_json::from_str(&fs::read_to_string(&agy_settings_path).unwrap()).unwrap();
    assert_eq!(after_uninstall["agentMode"], "auto");
    assert!(after_uninstall.get("statusLine").is_none());

    // 3. With an existing custom user statusLine, install wraps it, preserves `padding: 1`,
    //    backs up verbatim to antigravity-statusline-original.json, and restores on uninstall.
    fs::write(
        &agy_settings_path,
        r#"{
  "statusLine": {
    "type": "command",
    "command": "~/.gemini/antigravity-cli/my-statusline.sh",
    "padding": 1,
    "stack_with_default": false
  }
}
"#,
    )
    .unwrap();
    install_hooks(&opts).unwrap();
    let wrapped: Value =
        serde_json::from_str(&fs::read_to_string(&agy_settings_path).unwrap()).unwrap();
    assert_eq!(wrapped["statusLine"]["padding"], 1);
    assert_eq!(wrapped["statusLine"]["stack_with_default"], false);
    assert!(wrapped["statusLine"]["command"]
        .as_str()
        .unwrap()
        .contains("statusline --agent antigravity"));
    let backup: Value = serde_json::from_str(
        &fs::read_to_string(paths.antigravity_statusline_backup_path()).unwrap(),
    )
    .unwrap();
    assert_eq!(
        backup["command"],
        "~/.gemini/antigravity-cli/my-statusline.sh"
    );

    uninstall_hooks(&opts).unwrap();
    let restored: Value =
        serde_json::from_str(&fs::read_to_string(&agy_settings_path).unwrap()).unwrap();
    assert_eq!(
        restored["statusLine"]["command"],
        "~/.gemini/antigravity-cli/my-statusline.sh"
    );
    assert_eq!(restored["statusLine"]["padding"], 1);
    assert!(!paths.antigravity_statusline_backup_path().exists());
}

#[test]
fn claude_versioned_events_are_only_written_for_a_claude_code_that_accepts_them() {
    use herdall::hooks::claude_version::{store_if_newer, ClaudeVersion};
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let herdall_paths = HerdallPaths::from_root(home.join(".herdall"));
    let fake_bin = tmp.path().join("herdall");
    fs::write(&fake_bin, b"#!/bin/sh\n").unwrap();
    fs::create_dir_all(home.join(".claude")).unwrap();
    let claude_path = home.join(".claude/settings.json");
    // A stale Herdall TaskCreated handler from an older install, next to the user's own handler.
    fs::write(
        &claude_path,
        serde_json::to_string_pretty(&json!({
            "hooks": {
                "TaskCompleted": [
                    { "hooks": [{ "type": "command", "command": "/old/herdall emit --agent claude --event TaskCompleted", "timeout": 5 }] }
                ],
                "TaskCreated": [
                    { "hooks": [{ "type": "command", "command": "echo user-task-hook" }] },
                    { "hooks": [{ "type": "command", "command": "/old/herdall emit --agent claude --event TaskCreated", "timeout": 5 }] }
                ]
            }
        }))
        .unwrap(),
    )
    .unwrap();
    let opts = HookActionOptions {
        home_dir: home.clone(),
        herdall_paths: herdall_paths.clone(),
        binary_path: fake_bin.clone(),
        agents: vec![AgentKind::Claude],
        dry_run: false,
        may_write_documents: true,
    };
    let read = || -> Value { serde_json::from_str(&fs::read_to_string(&claude_path).unwrap()).unwrap() };

    // Unknown Claude Code version: baseline only. Herdall's stale handlers are removed; the
    // TaskCompleted key disappears entirely, while the user's own TaskCreated handler survives.
    install_hooks(&opts).unwrap();
    let v = read();
    assert!(v["hooks"].get("TaskCompleted").is_none());
    let created = v["hooks"]["TaskCreated"].as_array().unwrap();
    assert_eq!(created.len(), 1);
    assert_eq!(created[0]["hooks"][0]["command"], "echo user-task-hook");
    assert!(v["hooks"]["Stop"].as_array().is_some_and(|a| a.len() == 1));
    assert!(v["hooks"]["PermissionRequest"].is_array());

    // 2.1.83 predates TaskCreated/TaskCompleted: still absent.
    store_if_newer(&herdall_paths, ClaudeVersion(2, 1, 83)).unwrap();
    install_hooks(&opts).unwrap();
    assert!(read()["hooks"].get("TaskCompleted").is_none());

    // 2.1.84 accepts both: Herdall handlers are added after the user's own.
    store_if_newer(&herdall_paths, ClaudeVersion(2, 1, 84)).unwrap();
    install_hooks(&opts).unwrap();
    let v = read();
    assert_eq!(v["hooks"]["TaskCompleted"].as_array().unwrap().len(), 1);
    let created = v["hooks"]["TaskCreated"].as_array().unwrap();
    assert_eq!(created.len(), 2);
    assert_eq!(created[0]["hooks"][0]["command"], "echo user-task-hook");
    assert!(created[1]["hooks"][0]["command"]
        .as_str()
        .unwrap()
        .contains("emit --agent claude --event TaskCreated"));

    // Re-running is a no-op.
    let r = install_hooks(&opts).unwrap();
    assert!(r.iter().all(|r| !r.changed));
}

#[test]
fn only_claude_and_codex_gate_hooks_get_the_renewable_lease_timeout() {
    use herdall::gate::{save_gate_config, GateConfig, MAX_GATE_LEASE_SEC};
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let herdall_paths = HerdallPaths::from_root(home.join(".herdall"));
    let fake_bin = tmp.path().join("herdall");
    fs::write(&fake_bin, b"#!/bin/sh\n").unwrap();
    for dir in [".claude", ".codex", ".gemini", ".grok", ".cursor"] {
        fs::create_dir_all(home.join(dir)).unwrap();
    }
    let cfg = GateConfig {
        enabled: true,
        allow_local_mac: true,
        timeout_sec: 60,
        enabled_agents: [
            AgentKind::Claude,
            AgentKind::Codex,
            AgentKind::Gemini,
            AgentKind::Grok,
        ]
        .into_iter()
        .collect(),
        ..GateConfig::default()
    };
    save_gate_config(&herdall_paths, &cfg).unwrap();
    assert_eq!(cfg.lease_hook_timeout_sec(), MAX_GATE_LEASE_SEC + 15);
    assert_eq!(cfg.lease_hook_timeout_sec(), 555);
    assert_eq!(cfg.hook_timeout_sec(), 75);

    install_hooks(&HookActionOptions {
        home_dir: home.clone(),
        herdall_paths: herdall_paths.clone(),
        binary_path: fake_bin.clone(),
        agents: vec![
            AgentKind::Claude,
            AgentKind::Codex,
            AgentKind::Gemini,
            AgentKind::Grok,
        ],
        dry_run: false,
        may_write_documents: true,
    })
    .unwrap();
    let read = |rel: &str| -> Value {
        serde_json::from_str(&fs::read_to_string(home.join(rel)).unwrap()).unwrap()
    };

    // Claude PermissionRequest and Elicitation gates ride the full lease.
    let claude = read(".claude/settings.json");
    for event in ["PermissionRequest", "Elicitation"] {
        let hook = &claude["hooks"][event][0]["hooks"][0];
        assert!(hook["command"]
            .as_str()
            .unwrap()
            .contains(&format!("gate --agent claude --event {event}")));
        assert_eq!(hook["timeout"], 555, "{event}");
    }
    // Non-gate Claude hooks keep the 5 s budget.
    assert_eq!(claude["hooks"]["Stop"][0]["hooks"][0]["timeout"], 5);

    // The Codex PermissionRequest gate rides the lease too (Codex has no clamp on it and Esc
    // kills the hook), and names Herdall in the TUI status row while it waits.
    let codex = read(".codex/hooks.json");
    let codex_hook = &codex["hooks"]["PermissionRequest"][0]["hooks"][0];
    assert!(codex_hook["command"].as_str().unwrap().contains("gate --agent codex"));
    assert_eq!(codex_hook["timeout"], 555);
    assert_eq!(codex_hook["statusMessage"], "Waiting for approval in Herdall");
    // Codex's passive entries keep their 5 s budget and carry no statusMessage.
    let codex_pre = &codex["hooks"]["PreToolUse"][0]["hooks"][0];
    assert_eq!(codex_pre["timeout"], 5);
    assert!(codex_pre.get("statusMessage").is_none());
    assert!(herdall::hooks::codex_hooks::codex_gate_lease_ready(&home));

    // Every other agent keeps the initial window + 15 s.

    let gemini = read(".gemini/settings.json");
    let gemini_gate = gemini["hooks"]["BeforeTool"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["hooks"][0]["name"] == "herdall-gate-beforetool")
        .expect("gemini gate hook");
    assert_eq!(gemini_gate["hooks"][0]["timeout"], 75_000);
    // Gemini tests the matcher with `new RegExp(matcher).test(toolName)` (`hookPlanner.js`), so it
    // must be anchored: only the three tools hit the gate.
    let matcher = gemini_gate["matcher"].as_str().unwrap();
    assert_eq!(matcher, "^(run_shell_command|write_file|replace)$");
    let re = regex::Regex::new(matcher).unwrap();
    for tool in ["run_shell_command", "write_file", "replace"] {
        assert!(re.is_match(tool), "{tool}");
    }
    for tool in ["run_shell_command_x", "my_write_file", "replace_all", "read_file", "mcp_replace"] {
        assert!(!re.is_match(tool), "{tool}");
    }

    let grok = read(".grok/hooks/herdall.json");
    let grok_hook = &grok["hooks"]["PreToolUse"][1]["hooks"][0];
    assert!(grok_hook["command"].as_str().unwrap().contains("gate --agent grok"));
    assert_eq!(grok_hook["timeout"], 75);

    let cursor = read(".cursor/hooks.json");
    for event in ["beforeShellExecution", "beforeMCPExecution"] {
        let hook = cursor["hooks"][event]
            .as_array()
            .unwrap()
            .iter()
            .find(|h| h["command"].as_str().is_some_and(|c| c.contains("gate --agent grok")))
            .expect("cursor gate hook");
        assert_eq!(hook["timeout"], 75, "{event}");
    }
}

const CLINE_EVENTS: &[&str] = &[
    "TaskStart",
    "TaskResume",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "TaskComplete",
    "TaskCancel",
    "TaskError",
];

fn cline_test_home() -> (TempDir, std::path::PathBuf, HerdallPaths, std::path::PathBuf) {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().to_path_buf();
    let herdall_paths = HerdallPaths::from_root(home.join(".herdall"));
    let fake_bin = home.join(".herdall/bin/herdall");
    fs::create_dir_all(fake_bin.parent().unwrap()).unwrap();
    fs::write(&fake_bin, b"#!/bin/sh\n").unwrap();
    fs::set_permissions(&fake_bin, fs::Permissions::from_mode(0o755)).unwrap();
    (tmp, home, herdall_paths, fake_bin)
}

fn cline_opts(home: &Path, paths: &HerdallPaths, bin: &Path, may_write_documents: bool) -> HookActionOptions {
    HookActionOptions {
        home_dir: home.to_path_buf(),
        herdall_paths: paths.clone(),
        binary_path: bin.to_path_buf(),
        agents: vec![AgentKind::Cline],
        dry_run: false,
        may_write_documents,
    }
}

fn managed_count(dir: &Path) -> usize {
    CLINE_EVENTS
        .iter()
        .filter(|ev| {
            fs::read_to_string(dir.join(ev))
                .map(|s| s.contains("# herdall-managed-hook"))
                .unwrap_or(false)
        })
        .count()
}

/// The Cline CLI scans ~/Documents/Cline/Hooks and ~/.cline/hooks and dedupes by path only, so a
/// managed script in both runs twice per event. Exactly one managed set must remain.
#[test]
fn cline_install_with_both_folders_ends_with_exactly_one_managed_set() {
    let (_tmp, home, paths, bin) = cline_test_home();
    let cli = home.join(".cline/hooks");
    let docs = home.join("Documents/Cline/Hooks");
    fs::create_dir_all(&cli).unwrap();
    fs::create_dir_all(home.join("Documents/Cline")).unwrap();

    install_hooks(&cline_opts(&home, &paths, &bin, true)).unwrap();
    assert_eq!(managed_count(&docs), CLINE_EVENTS.len());
    assert_eq!(managed_count(&cli), 0);
    let status = check_hooks(&home);
    assert!(status.iter().any(|s| s.agent == AgentKind::Cline && s.installed));

    // Idempotent.
    let again = install_hooks(&cline_opts(&home, &paths, &bin, true)).unwrap();
    assert!(again.iter().all(|r| !r.changed), "{again:?}");
    assert_eq!(managed_count(&docs) + managed_count(&cli), CLINE_EVENTS.len());

    // A daemon-internal refresh (no ~/Documents writes) must not recreate the ~/.cline/hooks set.
    install_hooks(&cline_opts(&home, &paths, &bin, false)).unwrap();
    assert_eq!(managed_count(&cli), 0);
    assert_eq!(managed_count(&docs), CLINE_EVENTS.len());

    // Uninstall cleans both folders.
    uninstall_hooks(&cline_opts(&home, &paths, &bin, true)).unwrap();
    assert_eq!(managed_count(&docs) + managed_count(&cli), 0);
    let status = check_hooks(&home);
    assert!(status.iter().any(|s| s.agent == AgentKind::Cline && !s.installed));
}

/// Upgrading a two-folder install (the old mirror) leaves one managed set; a user's own script in
/// ~/.cline/hooks is never touched.
#[test]
fn cline_install_migrates_a_two_folder_install_to_documents() {
    let (_tmp, home, paths, bin) = cline_test_home();
    let cli = home.join(".cline/hooks");
    let docs = home.join("Documents/Cline/Hooks");
    fs::create_dir_all(&cli).unwrap();
    fs::create_dir_all(&docs).unwrap();
    for ev in CLINE_EVENTS {
        let old = format!("#!/usr/bin/env sh\n# herdall-managed-hook\nexec '/old/herdall' emit --agent cline --event {ev}\n");
        fs::write(cli.join(ev), &old).unwrap();
        fs::write(docs.join(ev), &old).unwrap();
    }
    fs::write(cli.join("TaskError"), "#!/bin/sh\necho user-own\n").unwrap();
    fs::remove_file(docs.join("TaskError")).unwrap();

    let reports = install_hooks(&cline_opts(&home, &paths, &bin, true)).unwrap();
    assert_eq!(managed_count(&docs), CLINE_EVENTS.len());
    assert_eq!(managed_count(&cli), 0);
    assert!(reports
        .iter()
        .any(|r| r.config_path == cli && r.changed && r.note.contains("Documents")));
    assert_eq!(fs::read_to_string(cli.join("TaskError")).unwrap(), "#!/bin/sh\necho user-own\n");
    for ev in CLINE_EVENTS {
        assert!(!fs::read_to_string(docs.join(ev)).unwrap().contains("/old/herdall"));
    }
}

/// A user's own script for one event in ~/Documents/Cline/Hooks keeps Herdall's ~/.cline/hooks
/// script for that event (one Herdall script per event, never zero).
#[test]
fn cline_install_keeps_the_cli_script_for_an_event_a_user_owns_in_documents() {
    let (_tmp, home, paths, bin) = cline_test_home();
    let cli = home.join(".cline/hooks");
    let docs = home.join("Documents/Cline/Hooks");
    fs::create_dir_all(&docs).unwrap();
    fs::write(docs.join("PreToolUse"), "#!/bin/sh\necho user-docs\n").unwrap();

    install_hooks(&cline_opts(&home, &paths, &bin, true)).unwrap();
    assert_eq!(fs::read_to_string(docs.join("PreToolUse")).unwrap(), "#!/bin/sh\necho user-docs\n");
    assert_eq!(managed_count(&docs), CLINE_EVENTS.len() - 1);
    assert_eq!(managed_count(&cli), 1);
    assert!(fs::read_to_string(cli.join("PreToolUse")).unwrap().contains("# herdall-managed-hook"));
}

/// A failed ~/Documents write keeps (or installs) the full set in ~/.cline/hooks, with the reason
/// in the report, and leaves no partial Documents set behind.
#[test]
fn cline_install_falls_back_to_cline_hooks_when_documents_is_not_writable() {
    let (_tmp, home, paths, bin) = cline_test_home();
    let cli = home.join(".cline/hooks");
    let docs = home.join("Documents/Cline/Hooks");
    fs::create_dir_all(&docs).unwrap();
    fs::set_permissions(&docs, fs::Permissions::from_mode(0o555)).unwrap();
    if fs::write(docs.join(".probe"), b"x").is_ok() {
        // Running as root: permissions are not enforced, nothing to test.
        fs::set_permissions(&docs, fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }

    let reports = install_hooks(&cline_opts(&home, &paths, &bin, true)).unwrap();
    fs::set_permissions(&docs, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(managed_count(&cli), CLINE_EVENTS.len());
    assert_eq!(managed_count(&docs), 0);
    let cli_report = reports.iter().find(|r| r.config_path == cli).expect("cli report");
    assert!(cli_report.note.contains("Documents"), "{}", cli_report.note);
}

/// A Mac-app sync runs inside the launchd daemon, which may lack the Documents TCC grant: a stat
/// of ~/Documents/Cline then fails with a permission error instead of NotFound. With the marker
/// present that must not recreate the full ~/.cline/hooks set (the Cline CLI would run both), and
/// uninstall must keep the marker while the Documents scripts cannot be confirmed gone.
#[test]
fn cline_sync_without_documents_access_keeps_the_documents_install() {
    let (_tmp, home, paths, bin) = cline_test_home();
    let cli = home.join(".cline/hooks");
    let docs = home.join("Documents/Cline/Hooks");
    let marker = cli.join(".herdall-hooks-in-documents");
    fs::create_dir_all(home.join("Documents/Cline")).unwrap();
    install_hooks(&cline_opts(&home, &paths, &bin, true)).unwrap();
    assert_eq!(managed_count(&docs), CLINE_EVENTS.len());
    assert_eq!(managed_count(&cli), 0);
    assert!(marker.is_file());

    let documents = home.join("Documents");
    fs::set_permissions(&documents, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::metadata(home.join("Documents/Cline")).is_ok() {
        // Running as root: permissions are not enforced, nothing to test.
        fs::set_permissions(&documents, fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }
    let install = install_hooks(&cline_opts(&home, &paths, &bin, true));
    let cli_after = managed_count(&cli);
    let marker_after_install = marker.is_file();
    let uninstall = uninstall_hooks(&cline_opts(&home, &paths, &bin, true));
    let marker_after_uninstall = marker.is_file();
    fs::set_permissions(&documents, fs::Permissions::from_mode(0o755)).unwrap();

    let install = install.unwrap();
    assert_eq!(cli_after, 0, "the ~/.cline/hooks set must not be recreated");
    assert!(marker_after_install);
    let docs_report = install.iter().find(|r| r.config_path == docs).expect("documents report");
    assert!(docs_report.note.contains("could not be checked"), "{}", docs_report.note);
    let uninstall = uninstall.unwrap();
    assert!(marker_after_uninstall, "marker removed while Documents scripts remain");
    assert!(uninstall
        .iter()
        .any(|r| r.config_path == docs && r.note.contains("may still hold Herdall scripts")));
    assert_eq!(managed_count(&docs), CLINE_EVENTS.len());
    assert!(check_hooks(&home).iter().any(|s| s.agent == AgentKind::Cline && s.installed));

    // With access back, uninstall removes the Documents scripts and only then the marker.
    uninstall_hooks(&cline_opts(&home, &paths, &bin, true)).unwrap();
    assert_eq!(managed_count(&docs), 0);
    assert!(!marker.exists());
}

/// Without ~/Documents/Cline (no VS Code Cline) the set goes to ~/.cline/hooks, and an install
/// that may not write ~/Documents (daemon-internal) never creates it there.
#[test]
fn cline_install_uses_cline_hooks_without_documents_or_without_permission() {
    let (_tmp, home, paths, bin) = cline_test_home();
    let cli = home.join(".cline/hooks");
    install_hooks(&cline_opts(&home, &paths, &bin, true)).unwrap();
    assert_eq!(managed_count(&cli), CLINE_EVENTS.len());

    let (_tmp2, home2, paths2, bin2) = cline_test_home();
    fs::create_dir_all(home2.join("Documents/Cline")).unwrap();
    install_hooks(&cline_opts(&home2, &paths2, &bin2, false)).unwrap();
    assert!(!home2.join("Documents/Cline/Hooks").exists());
    assert_eq!(managed_count(&home2.join(".cline/hooks")), CLINE_EVENTS.len());
}

/// Gemini treats a non-JSON exit >= 2 as a deny (`hookRunner.js:383-405`), so a stale binary path
/// (exit 127) behind the `*` BeforeTool hook would block every tool. Every Gemini command ends
/// in `|| true`; Herdall itself always exits 0 and never uses exit 2, so nothing real is masked.
#[test]
fn gemini_hook_commands_never_exit_nonzero_and_stay_recognizable() {
    use herdall::gate::{save_gate_config, GateConfig};
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let herdall_paths = HerdallPaths::from_root(home.join(".herdall"));
    let fake_bin = tmp.path().join("herdall");
    fs::write(&fake_bin, b"#!/bin/sh\n").unwrap();
    let gemini_path = home.join(".gemini/settings.json");
    fs::create_dir_all(gemini_path.parent().unwrap()).unwrap();
    fs::write(
        &gemini_path,
        r#"{"hooks":{"AfterAgent":[{"hooks":[{"type":"command","command":"echo keep-gemini"}]}]}}"#,
    )
    .unwrap();
    let cfg = GateConfig {
        enabled: true,
        allow_local_mac: true,
        enabled_agents: [AgentKind::Gemini].into_iter().collect(),
        ..GateConfig::default()
    };
    save_gate_config(&herdall_paths, &cfg).unwrap();
    let opts = HookActionOptions {
        home_dir: home.clone(),
        herdall_paths: herdall_paths.clone(),
        binary_path: fake_bin.clone(),
        agents: vec![AgentKind::Gemini],
        dry_run: false,
        may_write_documents: false,
    };
    install_hooks(&opts).unwrap();
    let bin = quote_bin(&fake_bin);
    let read = || -> Value { serde_json::from_str(&fs::read_to_string(&gemini_path).unwrap()).unwrap() };
    let installed = read();
    let mut commands = Vec::new();
    for (event, groups) in installed["hooks"].as_object().unwrap() {
        for group in groups.as_array().unwrap() {
            for hook in group["hooks"].as_array().unwrap() {
                let cmd = hook["command"].as_str().unwrap().to_string();
                if cmd == "echo keep-gemini" {
                    continue;
                }
                commands.push((event.clone(), cmd));
            }
        }
    }
    assert!(commands
        .iter()
        .any(|(e, c)| e == "BeforeTool" && c == &format!("{bin} emit --agent gemini --event BeforeTool || true")));
    assert!(commands
        .iter()
        .any(|(e, c)| e == "BeforeTool" && c == &format!("{bin} gate --agent gemini --event BeforeTool || true")));
    assert!(commands
        .iter()
        .any(|(e, c)| e == "SessionStart" && c == &format!("{bin} emit --agent gemini --event SessionStart || true")));
    assert!(commands.iter().all(|(_, c)| c.ends_with(" || true")), "{commands:?}");

    // Re-install recognizes the wrapped form (no duplicates), and status sees it.
    install_hooks(&opts).unwrap();
    assert_eq!(read(), installed);
    assert!(check_hooks(&home).iter().any(|s| s.agent == AgentKind::Gemini && s.installed));

    // Uninstall strips the wrapped handlers and keeps the user's hook.
    uninstall_hooks(&opts).unwrap();
    let after = read();
    let raw = serde_json::to_string(&after).unwrap();
    assert!(!raw.contains("--agent gemini"), "{raw}");
    assert!(raw.contains("echo keep-gemini"));

    // The wrapped command really exits 0 when the binary is gone.
    let missing = format!("{} emit --agent gemini --event BeforeTool || true", quote_bin(&tmp.path().join("gone")));
    let status = std::process::Command::new("/bin/sh").arg("-c").arg(&missing).status().unwrap();
    assert!(status.success());
}

/// Codex clamps SessionEnd and Interrupt hook timeouts to 1-3 s and warns at every session start
/// when a config asks for more (`discovery.rs:768-777`). The trust hash uses the clamped value, so
/// 5 → 3 needs no `/hooks` re-trust. Every other Codex entry keeps 5 s (unchanged trust hashes).
/// `Interrupt` (Esc; `Stop` does not fire) is installed too: older Codex ignores unknown events.
/// `PostModelRequest` (a failed model request; Codex 0.164+) runs around every model request and
/// Codex waits for it, so it gets 1 s.
#[test]
fn codex_session_end_and_interrupt_timeouts_are_three_seconds_and_others_unchanged() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let herdall_paths = HerdallPaths::from_root(home.join(".herdall"));
    let fake_bin = tmp.path().join("herdall");
    fs::write(&fake_bin, b"#!/bin/sh\n").unwrap();
    fs::create_dir_all(home.join(".codex")).unwrap();
    install_hooks(&HookActionOptions {
        home_dir: home.clone(),
        herdall_paths,
        binary_path: fake_bin,
        agents: vec![AgentKind::Codex],
        dry_run: false,
        may_write_documents: false,
    })
    .unwrap();
    let codex: Value =
        serde_json::from_str(&fs::read_to_string(home.join(".codex/hooks.json")).unwrap()).unwrap();
    let mut seen = Vec::new();
    for (event, groups) in codex["hooks"].as_object().unwrap() {
        for group in groups.as_array().unwrap() {
            for hook in group["hooks"].as_array().unwrap() {
                let cmd = hook["command"].as_str().unwrap();
                if cmd.contains("emit --agent codex") {
                    let expected = match event.as_str() {
                        "SessionEnd" | "Interrupt" => 3,
                        "PostModelRequest" => 1,
                        _ => 5,
                    };
                    assert_eq!(hook["timeout"], expected, "{event}");
                    seen.push(event.clone());
                }
            }
        }
    }
    for event in [
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
        "PermissionRequest",
        "SubagentStart",
        "SubagentStop",
        "Stop",
        "SessionEnd",
        "Interrupt",
        "PostModelRequest",
    ] {
        assert!(seen.iter().any(|e| e == event), "missing {event}: {seen:?}");
    }
}

/// Cline is passive: even with Cline in the gate's `enabled_agents`, every managed script is an
/// `emit` (no `herdall gate --agent cline`), and a stale gate script is rewritten.
#[test]
fn cline_hooks_are_passive_even_when_the_gate_lists_cline() {
    use herdall::gate::{save_gate_config, GateConfig};
    let (_tmp, home, paths, bin) = cline_test_home();
    let cfg = GateConfig {
        enabled: true,
        allow_local_mac: true,
        enabled_agents: [AgentKind::Claude, AgentKind::Cline].into_iter().collect(),
        ..GateConfig::default()
    };
    save_gate_config(&paths, &cfg).unwrap();
    let cli = home.join(".cline/hooks");
    fs::create_dir_all(&cli).unwrap();
    fs::write(
        cli.join("PreToolUse"),
        format!("#!/usr/bin/env sh\n# herdall-managed-hook\nexec {} gate --agent cline --event PreToolUse\n", quote_bin(&bin)),
    )
    .unwrap();
    install_hooks(&cline_opts(&home, &paths, &bin, true)).unwrap();
    for ev in CLINE_EVENTS {
        let script = fs::read_to_string(cli.join(ev)).unwrap();
        assert!(script.contains(&format!("emit --agent cline --event {ev}")), "{script}");
        assert!(!script.contains("gate --agent"), "{script}");
    }
}

fn codex_test_home() -> (TempDir, std::path::PathBuf, HerdallPaths, std::path::PathBuf) {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let herdall_paths = HerdallPaths::from_root(home.join(".herdall"));
    let fake_bin = tmp.path().join("herdall");
    fs::write(&fake_bin, b"#!/bin/sh\n").unwrap();
    fs::create_dir_all(home.join(".codex")).unwrap();
    (tmp, home, herdall_paths, fake_bin)
}

fn codex_opts(home: &Path, paths: &HerdallPaths, bin: &Path) -> HookActionOptions {
    HookActionOptions {
        home_dir: home.to_path_buf(),
        herdall_paths: paths.clone(),
        binary_path: bin.to_path_buf(),
        agents: vec![AgentKind::Codex],
        dry_run: false,
        may_write_documents: false,
    }
}

fn is_codex_herdall(hook: &Value) -> bool {
    hook["command"].as_str().is_some_and(|c| {
        c.contains("emit --agent codex") || c.contains("gate --agent codex")
    })
}

/// Codex keys `/hooks` trust by position (`source:event:group_index:handler_index`), so a
/// reinstall must replace Herdall's handler where it sits and never renumber the user's groups.
#[test]
fn codex_reinstall_keeps_every_group_and_handler_index() {
    use herdall::gate::{save_gate_config, GateConfig};
    let (_tmp, home, paths, bin) = codex_test_home();
    let path = home.join(".codex/hooks.json");
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/codex_hooks_user_groups.json")).unwrap();
    fs::write(&path, include_str!("fixtures/codex_hooks_user_groups.json")).unwrap();

    let reports = install_hooks(&codex_opts(&home, &paths, &bin)).unwrap();
    assert!(reports[0].changed);
    let after: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let new_emit = |ev: &str| format!("{} emit --agent codex --event {ev}", quote_bin(&bin));

    // Herdall's handler is replaced in place; the user's groups around it keep their index.
    let pr = after["hooks"]["PermissionRequest"].as_array().unwrap();
    assert_eq!(pr.len(), 3);
    assert_eq!(pr[0], fixture["hooks"]["PermissionRequest"][0]);
    assert_eq!(pr[1]["hooks"][0]["command"], new_emit("PermissionRequest"));
    assert_eq!(pr[2], fixture["hooks"]["PermissionRequest"][2]);

    // A group shared with a user handler keeps both handler indexes.
    let pre = after["hooks"]["PreToolUse"].as_array().unwrap();
    assert_eq!(pre.len(), 1);
    assert_eq!(pre[0]["hooks"][0]["command"], new_emit("PreToolUse"));
    assert_eq!(pre[0]["hooks"][1], fixture["hooks"]["PreToolUse"][0]["hooks"][1]);

    // A duplicate Herdall group (older strip-and-append installs) collapses into the first one.
    let stop = after["hooks"]["Stop"].as_array().unwrap();
    assert_eq!(stop.len(), 2);
    assert_eq!(stop[0]["hooks"][0]["command"], new_emit("Stop"));
    assert_eq!(stop[1], fixture["hooks"]["Stop"][1]);

    // With no Herdall group yet, Herdall appends after the user's groups.
    let start = after["hooks"]["SessionStart"].as_array().unwrap();
    assert_eq!(start.len(), 2);
    assert_eq!(start[0], fixture["hooks"]["SessionStart"][0]);
    assert_eq!(start[1]["hooks"][0]["command"], new_emit("SessionStart"));

    // Turning the gate on rewrites only Herdall's PermissionRequest handler.
    let cfg = GateConfig {
        enabled: true,
        allow_local_mac: true,
        enabled_agents: [AgentKind::Claude, AgentKind::Codex].into_iter().collect(),
        ..GateConfig::default()
    };
    save_gate_config(&paths, &cfg).unwrap();
    assert!(install_hooks(&codex_opts(&home, &paths, &bin)).unwrap()[0].changed);
    let gated: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    for (event, groups) in gated["hooks"].as_object().unwrap() {
        let before = after["hooks"][event].as_array().unwrap();
        let groups = groups.as_array().unwrap();
        assert_eq!(groups.len(), before.len(), "{event}");
        for (gi, group) in groups.iter().enumerate() {
            let hooks = group["hooks"].as_array().unwrap();
            assert_eq!(hooks.len(), before[gi]["hooks"].as_array().unwrap().len());
            for (hi, hook) in hooks.iter().enumerate() {
                if event == "PermissionRequest" && is_codex_herdall(hook) {
                    assert_eq!((gi, hi), (1, 0));
                    assert!(hook["command"].as_str().unwrap().contains("gate --agent codex"));
                } else {
                    assert_eq!(hook, &before[gi]["hooks"][hi], "{event}[{gi}][{hi}]");
                }
            }
        }
    }
}

/// An unchanged reinstall writes nothing, adds no top-level key and never touches the Codex
/// `config.toml` (Herdall never writes `trusted_hash`).
#[test]
fn codex_reinstall_without_changes_is_byte_identical_and_never_writes_trust() {
    let (_tmp, home, paths, bin) = codex_test_home();
    let path = home.join(".codex/hooks.json");
    fs::write(&path, include_str!("fixtures/codex_hooks_user_groups.json")).unwrap();
    let first = install_hooks(&codex_opts(&home, &paths, &bin)).unwrap();
    assert!(first[0].changed);
    // The one-time re-trust notice rides the install report whenever hooks.json changed.
    assert!(first[0].note.contains("/hooks"), "{}", first[0].note);
    assert!(first[0].note.contains("trust"), "{}", first[0].note);

    let bytes = fs::read(&path).unwrap();
    let second = install_hooks(&codex_opts(&home, &paths, &bin)).unwrap();
    assert!(!second[0].changed);
    assert_eq!(second[0].note, "already up to date");
    assert_eq!(fs::read(&path).unwrap(), bytes);

    let root: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(root.as_object().unwrap().keys().collect::<Vec<_>>(), vec!["hooks"]);
    assert!(!String::from_utf8_lossy(&bytes).contains("trusted_hash"));
    assert!(!home.join(".codex/config.toml").exists());

    // Every Herdall event has exactly one Herdall handler.
    for (event, groups) in root["hooks"].as_object().unwrap() {
        let n = groups
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g["hooks"].as_array().unwrap())
            .filter(|h| is_codex_herdall(h))
            .count();
        assert_eq!(n, 1, "{event}");
    }
}

/// The Codex lease is granted only when the installed Herdall `PermissionRequest` gate handler
/// outlives a fully extended lease; a pre-lease install (or a hand-lowered timeout) keeps the
/// fixed window. A user's own handler never counts.
#[test]
fn codex_gate_lease_ready_reads_only_herdalls_installed_permission_request_gate() {
    use herdall::gate::{save_gate_config, GateConfig};
    use herdall::hooks::codex_hooks::{codex_gate_lease_ready, installed_codex_gate_timeout_sec};
    let (_tmp, home, paths, bin) = codex_test_home();
    let path = home.join(".codex/hooks.json");
    assert_eq!(installed_codex_gate_timeout_sec(&home), None);
    assert!(!codex_gate_lease_ready(&home));

    // Gate off: PermissionRequest is a passive emit, so there is no gate to lease.
    install_hooks(&codex_opts(&home, &paths, &bin)).unwrap();
    assert_eq!(installed_codex_gate_timeout_sec(&home), None);
    assert!(!codex_gate_lease_ready(&home));

    let cfg = GateConfig {
        enabled: true,
        allow_local_mac: true,
        enabled_agents: [AgentKind::Claude, AgentKind::Codex].into_iter().collect(),
        ..GateConfig::default()
    };
    save_gate_config(&paths, &cfg).unwrap();
    install_hooks(&codex_opts(&home, &paths, &bin)).unwrap();
    assert_eq!(installed_codex_gate_timeout_sec(&home), Some(555));
    assert!(codex_gate_lease_ready(&home));

    let edit = |f: &dyn Fn(&mut Value)| {
        let mut root: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        f(&mut root);
        fs::write(&path, serde_json::to_vec_pretty(&root).unwrap()).unwrap();
    };
    // A user's own long-running PermissionRequest handler does not make Herdall's gate ready.
    edit(&|root| {
        root["hooks"]["PermissionRequest"][0]["hooks"][0]["timeout"] = json!(75);
        root["hooks"]["PermissionRequest"]
            .as_array_mut()
            .unwrap()
            .insert(0, json!({"matcher": "", "hooks": [{"type": "command", "command": "/usr/local/bin/audit", "timeout": 900}]}));
    });
    assert_eq!(installed_codex_gate_timeout_sec(&home), Some(75));
    assert!(!codex_gate_lease_ready(&home));

    // A hand-edited Herdall gate with no timeout counts as 0 (not ours to trust).
    edit(&|root| {
        root["hooks"]["PermissionRequest"][1]["hooks"][0]
            .as_object_mut()
            .unwrap()
            .remove("timeout");
    });
    assert_eq!(installed_codex_gate_timeout_sec(&home), Some(0));
    assert!(!codex_gate_lease_ready(&home));

    // Malformed JSON fails closed.
    fs::write(&path, b"{not json").unwrap();
    assert_eq!(installed_codex_gate_timeout_sec(&home), None);
    assert!(!codex_gate_lease_ready(&home));
}

/// `herdall doctor` repeats the one-time Codex `/hooks` re-trust notice. Codex records a review
/// as `[hooks.state."<hooks.json>:<event>:<group>:<handler>"]` with `trusted_hash` in
/// `config.toml` (spike 0.1, Codex 0.179.0) and runs a handler only while that hash is its
/// current one, so doctor compares the hash itself: an unrelated `config.toml` write (a project
/// trust, `/model`) never turns a changed hook into "reviewed", and a trust entry of another
/// `hooks.json` (a project's `.codex/hooks.json`) at the same position never counts.
#[test]
fn codex_doctor_trust_status_reports_unreviewed_and_changed_hooks() {
    use herdall::gate::{save_gate_config, GateConfig};
    use herdall::hooks::codex_hooks::{
        codex_handler_trust_hash, codex_hook_trust_status, codex_trust_doctor_line,
    };
    use std::time::{Duration, SystemTime};
    let (_tmp, home, paths, bin) = codex_test_home();
    assert_eq!(codex_hook_trust_status(&home, None), None);
    install_hooks(&codex_opts(&home, &paths, &bin)).unwrap();
    let hooks_json = home.join(".codex/hooks.json");
    let config = home.join(".codex/config.toml");
    let set_mtime = |p: &Path, t: SystemTime| {
        fs::File::options().write(true).open(p).unwrap().set_modified(t).unwrap();
    };
    // What Codex's "Trust all" in /hooks writes for the current hooks.json, except `skip`.
    let trust_all = |skip: &str| -> String {
        let root: Value = serde_json::from_str(&fs::read_to_string(&hooks_json).unwrap()).unwrap();
        let mut out = String::from("model = \"gpt-5.1-codex\"\n\n[hooks.state]\n");
        for (event, groups) in root["hooks"].as_object().unwrap() {
            for (gi, group) in groups.as_array().unwrap().iter().enumerate() {
                for (hi, handler) in group["hooks"].as_array().unwrap().iter().enumerate() {
                    if event == skip {
                        continue;
                    }
                    let label = event_label(event);
                    let hash =
                        codex_handler_trust_hash(event, group["matcher"].as_str(), handler).unwrap();
                    out.push_str(&format!(
                        "\n[hooks.state.\"{}:{label}:{gi}:{hi}\"]\ntrusted_hash = \"{hash}\"\n",
                        hooks_json.display()
                    ));
                }
            }
        }
        out
    };

    // Never reviewed: no config.toml at all.
    let st = codex_hook_trust_status(&home, None).unwrap();
    assert_eq!((st.herdall_hooks, st.never_reviewed, st.changed_since_review), (11, 11, 0));
    let line = codex_trust_doctor_line(&st);
    assert!(line.starts_with("[WARN]") && line.contains("/hooks"), "{line}");

    // The spike's real "Trust all" state: written by Codex for an older Herdall install (other
    // binary path, 135 s gate, no Interrupt), so nine hashes are stale and Interrupt and
    // PostModelRequest are missing.
    let fixture = include_str!("fixtures/codex_config_hooks_state.toml")
        .replace("{HOOKS_JSON}", &hooks_json.display().to_string());
    fs::write(&config, &fixture).unwrap();
    let st = codex_hook_trust_status(&home, None).unwrap();
    assert_eq!((st.herdall_hooks, st.never_reviewed, st.changed_since_review), (11, 2, 9));
    assert!(codex_trust_doctor_line(&st).starts_with("[WARN]"));

    // Every Herdall hook trusted at its current hash: OK, whatever the mtimes say.
    let trusted = trust_all("");
    fs::write(&config, &trusted).unwrap();
    let now = SystemTime::now();
    set_mtime(&config, now - Duration::from_secs(60));
    set_mtime(&hooks_json, now);
    let st = codex_hook_trust_status(&home, None).unwrap();
    assert_eq!((st.never_reviewed, st.changed_since_review), (0, 0));
    let line = codex_trust_doctor_line(&st);
    assert!(line.starts_with("[OK]"), "{line}");

    // Turning the Codex gate on rewrites PermissionRequest (emit → gate, lease timeout, status
    // message): Codex marks it Modified and skips it until it is trusted again.
    let cfg = GateConfig {
        enabled: true,
        allow_local_mac: true,
        enabled_agents: [AgentKind::Codex].into_iter().collect(),
        ..GateConfig::default()
    };
    save_gate_config(&paths, &cfg).unwrap();
    install_hooks(&codex_opts(&home, &paths, &bin)).unwrap();
    let st = codex_hook_trust_status(&home, None).unwrap();
    assert_eq!((st.never_reviewed, st.changed_since_review), (0, 1));
    let line = codex_trust_doctor_line(&st);
    assert!(line.starts_with("[WARN]") && line.contains("1 of 11") && line.contains("/hooks"), "{line}");

    // Codex then rewrites config.toml for an unrelated reason (trusting a new project folder):
    // the changed gate is still untrusted, and doctor still says so.
    fs::write(
        &config,
        format!("{trusted}\n[projects.\"{}\"]\ntrust_level = \"trusted\"\n", home.join("work").display()),
    )
    .unwrap();
    set_mtime(&config, SystemTime::now() + Duration::from_secs(60));
    let st = codex_hook_trust_status(&home, None).unwrap();
    assert_eq!(st.changed_since_review, 1);
    assert!(codex_trust_doctor_line(&st).starts_with("[WARN]"));

    // The re-trust after the gate change: OK again.
    fs::write(&config, trust_all("")).unwrap();
    let st = codex_hook_trust_status(&home, None).unwrap();
    assert_eq!((st.never_reviewed, st.changed_since_review), (0, 0));

    // A project's .codex/hooks.json trusted at Herdall's Interrupt position does not review
    // Herdall's Interrupt hook.
    let interrupt = {
        let root: Value = serde_json::from_str(&fs::read_to_string(&hooks_json).unwrap()).unwrap();
        let h = &root["hooks"]["Interrupt"][0]["hooks"][0];
        codex_handler_trust_hash("Interrupt", None, h).unwrap()
    };
    fs::write(
        &config,
        format!(
            "{}\n[hooks.state.\"{}:interrupt:0:0\"]\ntrusted_hash = \"{interrupt}\"\n",
            trust_all("Interrupt"),
            home.join("work/proj/.codex/hooks.json").display()
        ),
    )
    .unwrap();
    let st = codex_hook_trust_status(&home, None).unwrap();
    assert_eq!((st.never_reviewed, st.changed_since_review), (1, 0));
    assert!(codex_trust_doctor_line(&st).starts_with("[WARN]"));

    // Herdall reads config.toml but never writes it.
    assert_eq!(fs::read_to_string(&config).unwrap().matches("trusted_hash").count(), 11);
}

/// Codex's `hook_event_key_label`: `PermissionRequest` → `permission_request`.
fn event_label(event: &str) -> String {
    let mut out = String::new();
    for (i, ch) in event.chars().enumerate() {
        if ch.is_ascii_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(ch.to_ascii_lowercase());
    }
    out
}

fn install_opencode_plugin(home: &Path, paths: &HerdallPaths, bin: &Path, gate: bool) -> String {
    use herdall::gate::{save_gate_config, GateConfig};
    if gate {
        let cfg = GateConfig {
            enabled: true,
            allow_local_mac: true,
            enabled_agents: [AgentKind::Claude, AgentKind::Opencode].into_iter().collect(),
            ..GateConfig::default()
        };
        save_gate_config(paths, &cfg).unwrap();
    }
    install_hooks(&HookActionOptions {
        home_dir: home.to_path_buf(),
        herdall_paths: paths.clone(),
        binary_path: bin.to_path_buf(),
        agents: vec![AgentKind::Opencode],
        dry_run: false,
        may_write_documents: false,
    })
    .unwrap();
    fs::read_to_string(home.join(".config/opencode/plugins/herdall.js")).unwrap()
}

/// OpenCode V2 rejects a default export that is not `{id, setup}`, V1 one without `server()`;
/// one default export carries both (spike 0.6, OpenCode 1.19.6 and 2.6.6). V1's embedded core
/// host also calls `setup()`, so `server()` sets a flag that turns `setup()` into a no-op.
#[test]
fn opencode_plugin_is_one_dual_shaped_file_for_v1_and_v2() {
    let (_tmp, home, paths, bin) = codex_test_home();
    let src = install_opencode_plugin(&home, &paths, &bin, false);
    assert!(src.ends_with(
        "export default { id: \"herdall\", server: HerdallPlugin, setup: herdallSetupV2 };\n"
    ));
    assert!(!src.contains("export default HerdallPlugin;"));
    assert_eq!(src.matches("export default").count(), 1);
    assert!(src.contains("export const HerdallPlugin = async"));
    assert!(src.contains("const HERDALL_V1_FLAG = Symbol.for(\"herdall.opencode.v1\");"));
    assert!(src.contains("globalThis[HERDALL_V1_FLAG] = true;"));
    for guard in [
        "globalThis[HERDALL_V1_FLAG] ||",
        "typeof ctx?.event?.subscribe !== \"function\"",
        "typeof ctx?.permission?.reply !== \"function\"",
    ] {
        assert!(src.contains(guard), "missing setup guard {guard}");
    }
    assert!(src.contains("void (async () => {\n    for await (const ev of ctx.event.subscribe({ signal: ac.signal }))"));
    assert!(src.contains("ac.abort();\n    replies?.dispose();"));
    assert!(src.contains("await ctx.permission.reply({"));

    // The V2 stream carries prompts, assistant text, tool input/output and shell commands: only
    // lifecycle, usage and approval-id events are forwarded.
    let start = src.find("const V2_FORWARDED_EVENTS = new Set([").unwrap();
    let end = start + src[start..].find("]);").unwrap();
    let mut allow: Vec<&str> = src[start..end]
        .lines()
        .skip(1)
        .map(|l| l.trim().trim_end_matches(',').trim_matches('"'))
        .filter(|l| !l.is_empty())
        .collect();
    allow.sort_unstable();
    assert_eq!(
        allow,
        vec![
            "form.cancelled",
            "form.created",
            "form.replied",
            "permission.asked",
            "permission.replied",
            "session.created",
            "session.deleted",
            "session.execution.failed",
            "session.execution.interrupted",
            "session.execution.started",
            "session.execution.succeeded",
            "session.renamed",
            "session.usage.updated",
        ]
    );
}

/// Drives the generated `herdall.js` with node through both plugin hosts' entry points and the
/// recorded OpenCode 2.6.6 event stream. Skipped when node is not installed.
#[test]
fn opencode_plugin_v2_setup_forwards_only_stripped_events_and_replies_through_ctx() {
    use std::process::Command;
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipping: node is not installed");
        return;
    }
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let paths = HerdallPaths::from_root(home.join(".herdall"));
    let rec_bin = tmp.path().join("rec.sh");
    fs::write(
        &rec_bin,
        "#!/bin/sh\npayload=$(cat)\nprintf '%s\\t%s\\t%s\\n' \"$1\" \"$5\" \"$payload\" >> \"$HERDALL_TEST_REC\"\nif [ \"$1\" = gate ]; then printf '%s\\n' \"$HERDALL_TEST_GATE_REPLY\"; fi\nexit 0\n",
    )
    .unwrap();
    fs::set_permissions(&rec_bin, fs::Permissions::from_mode(0o755)).unwrap();
    install_opencode_plugin(&home, &paths, &rec_bin, true);
    let plugin = home.join(".config/opencode/plugins/herdall.js");
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let run = |mode: &str, rec: &Path| -> Value {
        let out = Command::new("node")
            .arg(manifest.join("tests/opencode_plugin_harness.mjs"))
            .arg(&plugin)
            .arg(manifest.join("tests/fixtures/opencode_v2_event_stream.json"))
            .arg(mode)
            .env("HERDALL_TEST_REC", rec)
            .env("HERDALL_TEST_GATE_REPLY", r#"{"decision":"deny","reason":"Denied on phone"}"#)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let read_rec = |rec: &Path| -> Vec<Value> {
        let mut rows: Vec<Value> = fs::read_to_string(rec)
            .unwrap_or_default()
            .lines()
            .map(|l| {
                let mut it = l.splitn(3, '\t');
                let (cmd, event, body) = (it.next().unwrap(), it.next().unwrap(), it.next().unwrap());
                json!({"cmd": cmd, "event": event, "body": serde_json::from_str::<Value>(body).unwrap()})
            })
            .collect();
        rows.sort_by_key(|r| (r["event"].as_str().unwrap().to_string(), r["body"].to_string()));
        rows
    };

    // OpenCode V2: subscribe + tool hooks; only stripped allowlisted bodies leave the plugin,
    // and the phone's Deny goes back through ctx.permission.reply.
    let rec = tmp.path().join("v2.log");
    let v2 = run("v2", &rec);
    assert_eq!(v2["shape"], json!({"id": "herdall", "server": "function", "setup": "function", "named": "function"}));
    assert_eq!(v2["subscribed"], true);
    assert_eq!(v2["signal"], true);
    assert_eq!(v2["hooks"], json!(["execute.before", "execute.after"]));
    assert_eq!(v2["cleanup"], "function");
    assert_eq!(
        v2["replies"],
        json!([{
            "sessionID": "ses_d6cc10dcbffeucxZTTEH82bSO2",
            "requestID": "per_2933f02c8001hvlwl66jGom7Tq",
            "decision": "reject",
            "message": "Denied on phone"
        }])
    );
    let expected: Value =
        serde_json::from_str(include_str!("fixtures/opencode_v2_forwarded.json")).unwrap();
    let rows = read_rec(&rec);
    assert_eq!(Value::Array(rows.clone()), expected["forwarded"]);
    let all = Value::Array(rows).to_string();
    for secret in [
        "run the marker command",
        "Done.",
        "herdall-spike\\n",
        "hunter2",
        "org_secret",
        "MCP server asks",
    ] {
        assert!(!all.contains(secret), "forwarded content {secret:?}");
    }

    // OpenCode V1: server() runs first, then its embedded core host calls setup(): a no-op.
    let rec = tmp.path().join("v1.log");
    let v1 = run("v1-then-setup", &rec);
    assert_eq!(v1["subscribed"], false);
    assert_eq!(v1["hooks"], json!([]));
    assert_eq!(v1["cleanup"], "undefined");
    assert!(v1["v1_hooks"].as_array().unwrap().iter().any(|h| h == "event"));
    assert!(read_rec(&rec).is_empty());

    // A host without the V2 event/permission API (1.19.6's embedded core ctx) is a no-op too.
    let rec = tmp.path().join("embedded.log");
    let embedded = run("v1-embedded-ctx", &rec);
    assert_eq!(embedded["subscribed"], false);
    assert_eq!(embedded["cleanup"], "undefined");
    assert!(read_rec(&rec).is_empty());
}

/// OpenCode 1.19.6 hands the V1 `server()` the v1 SDK client, which has no `permission` or
/// `question` namespace (spike 0.6): the phone's answer must go through its generated permission
/// route and the raw client's question routes, and a client with the namespaces is preferred.
/// `question.rejected` is forwarded so a question dismissed in OpenCode clears its phone card.
#[test]
fn opencode_plugin_v1_gate_replies_through_the_v1_sdk_client() {
    use std::process::Command;
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipping: node is not installed");
        return;
    }
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let paths = HerdallPaths::from_root(home.join(".herdall"));
    let rec_bin = tmp.path().join("rec.sh");
    fs::write(
        &rec_bin,
        "#!/bin/sh\npayload=$(cat)\nprintf '%s\\t%s\\n' \"$1\" \"$5\" >> \"$HERDALL_TEST_REC\"\nif [ \"$1\" = gate ]; then printf '%s\\n' \"$HERDALL_TEST_GATE_REPLY\"; fi\nexit 0\n",
    )
    .unwrap();
    fs::set_permissions(&rec_bin, fs::Permissions::from_mode(0o755)).unwrap();
    install_opencode_plugin(&home, &paths, &rec_bin, true);
    let plugin = home.join(".config/opencode/plugins/herdall.js");
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let runs = std::cell::Cell::new(0);
    let run = |mode: &str, reply: &str| -> Vec<Value> {
        runs.set(runs.get() + 1);
        let rec = tmp.path().join(format!("{mode}-{}.log", runs.get()));
        let out = Command::new("node")
            .arg(manifest.join("tests/opencode_plugin_harness.mjs"))
            .arg(&plugin)
            .arg(manifest.join("tests/fixtures/opencode_v1_gate_events.json"))
            .arg(mode)
            .env("HERDALL_TEST_REC", &rec)
            .env("HERDALL_TEST_GATE_REPLY", reply)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let gates = fs::read_to_string(&rec).unwrap();
        assert_eq!(gates.matches("gate\t").count(), 2, "{gates}");
        // A question dismissed in OpenCode reaches the daemon (host-answer cancel, E2).
        assert!(gates.contains("emit\tquestion.rejected\n"), "{gates}");
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        let mut calls = v["calls"].as_array().unwrap().clone();
        calls.sort_by_key(|c| c["method"].as_str().unwrap().to_string());
        calls
    };
    let allow = r#"{"decision":"allow","answers":{"Proceed with the spike?":"Yes"}}"#;
    let deny = r#"{"decision":"deny","reason":"Denied on phone"}"#;

    assert_eq!(
        run("v1-gate-sdk", allow),
        vec![
            json!({"method": "_client.post", "args": {
                "url": "/question/{requestID}/reply",
                "path": {"requestID": "que_2933ff8700017SL75M7eDBdjoA"},
                "body": {"answers": [["Yes"]]},
                "headers": {"Content-Type": "application/json"}
            }}),
            json!({"method": "postSessionIdPermissionsPermissionId", "args": {
                "path": {"id": "ses_d6cc1830cffe1H72iarMAAwb2e", "permissionID": "per_2933e7eb2001lp4mHzznY4vuQO"},
                "body": {"response": "once"}
            }}),
        ]
    );
    assert_eq!(
        run("v1-gate-sdk", deny),
        vec![
            json!({"method": "_client.post", "args": {
                "url": "/question/{requestID}/reject",
                "path": {"requestID": "que_2933ff8700017SL75M7eDBdjoA"}
            }}),
            json!({"method": "postSessionIdPermissionsPermissionId", "args": {
                "path": {"id": "ses_d6cc1830cffe1H72iarMAAwb2e", "permissionID": "per_2933e7eb2001lp4mHzznY4vuQO"},
                "body": {"response": "reject"}
            }}),
        ]
    );
    assert_eq!(
        run("v1-gate-ns", deny),
        vec![
            json!({"method": "permission.reply", "args": {
                "requestID": "per_2933e7eb2001lp4mHzznY4vuQO",
                "reply": "reject",
                "message": "Denied on phone"
            }}),
            json!({"method": "question.reject", "args": {"requestID": "que_2933ff8700017SL75M7eDBdjoA"}}),
        ]
    );
    assert_eq!(
        run("v1-gate-ns", allow),
        vec![
            json!({"method": "permission.reply", "args": {
                "requestID": "per_2933e7eb2001lp4mHzznY4vuQO",
                "reply": "once"
            }}),
            json!({"method": "question.reply", "args": {
                "requestID": "que_2933ff8700017SL75M7eDBdjoA",
                "answers": [["Yes"]]
            }}),
        ]
    );
}

/// OpenCode V1 publishes `session.updated` with the whole session `info` on every touch: the
/// plugin forwards only a changed, non-default root title, as `{sessionID, info: {id, title}}`
/// (never slug, share, summary or the rest), and `herdall emit` redacts it before UDS.
#[test]
fn opencode_plugin_v1_forwards_only_changed_root_titles() {
    use std::process::Command;
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipping: node is not installed");
        return;
    }
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let paths = HerdallPaths::from_root(home.join(".herdall"));
    let rec_bin = tmp.path().join("rec.sh");
    fs::write(
        &rec_bin,
        "#!/bin/sh\npayload=$(cat)\nprintf '%s\\t%s\\t%s\\n' \"$1\" \"$5\" \"$payload\" >> \"$HERDALL_TEST_REC\"\nexit 0\n",
    )
    .unwrap();
    fs::set_permissions(&rec_bin, fs::Permissions::from_mode(0o755)).unwrap();
    install_opencode_plugin(&home, &paths, &rec_bin, false);
    let plugin = home.join(".config/opencode/plugins/herdall.js");
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let rec = tmp.path().join("titles.log");
    let out = Command::new("node")
        .arg(manifest.join("tests/opencode_plugin_harness.mjs"))
        .arg(&plugin)
        .arg(manifest.join("tests/fixtures/opencode_v1_session_updated.json"))
        .arg("v1-gate-sdk")
        .env("HERDALL_TEST_REC", &rec)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let mut rows: Vec<Value> = fs::read_to_string(&rec)
        .unwrap_or_default()
        .lines()
        .map(|l| {
            let mut it = l.splitn(3, '\t');
            let (cmd, event, body) = (it.next().unwrap(), it.next().unwrap(), it.next().unwrap());
            json!({"cmd": cmd, "event": event, "body": serde_json::from_str::<Value>(body).unwrap()})
        })
        .collect();
    // The emit children run concurrently, so the log order is not the event order.
    rows.sort_by_key(|r| r["body"].to_string());
    let row = |title: &str| {
        json!({"cmd": "emit", "event": "session.updated", "body": {
            "event_type": "session.updated",
            "properties": {
                "sessionID": "ses_d6cc1830cffe1H72iarMAAwb2e",
                "info": {"id": "ses_d6cc1830cffe1H72iarMAAwb2e", "title": title}
            },
            "cwd": "/Users/me/work/demo",
            "worktree": "/Users/me/work/demo"
        }})
    };
    // The default title, the repeated touch and the child session are not forwarded.
    assert_eq!(
        rows,
        vec![
            row("Fix the flaky login redirect test"),
            row("Rotate token ghp_0123456789abcdefghijABCDEFGHIJ012345"),
        ]
    );
}

/// OpenCode V1's `tool.execute.after` carries the call's args again (1.19.6), and the plugin
/// forwards them (never the tool's output or metadata), so the engine takes an edit's line delta
/// from the finished tool and a V1 session gets `line_totals`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn opencode_plugin_v1_tool_after_carries_args_and_yields_line_totals() {
    use herdall::engine::SessionEngine;
    use herdall::protocol::{EnvHints, RawHookEnvelope};
    use herdall::store::SqliteStore;
    use std::process::Command;
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipping: node is not installed");
        return;
    }
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let paths = HerdallPaths::from_root(home.join(".herdall"));
    let rec_bin = tmp.path().join("rec.sh");
    fs::write(
        &rec_bin,
        "#!/bin/sh\npayload=$(cat)\nprintf '%s\\t%s\\t%s\\n' \"$1\" \"$5\" \"$payload\" >> \"$HERDALL_TEST_REC\"\nexit 0\n",
    )
    .unwrap();
    fs::set_permissions(&rec_bin, fs::Permissions::from_mode(0o755)).unwrap();
    install_opencode_plugin(&home, &paths, &rec_bin, false);
    let plugin = home.join(".config/opencode/plugins/herdall.js");
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let rec = tmp.path().join("tools.log");
    let out = Command::new("node")
        .arg(manifest.join("tests/opencode_plugin_harness.mjs"))
        .arg(&plugin)
        .arg(manifest.join("tests/fixtures/opencode_v1_tool_edit.json"))
        .arg("v1-tools")
        .env("HERDALL_TEST_REC", &rec)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let log = fs::read_to_string(&rec).unwrap();
    assert!(!log.contains("SECRET_"), "tool output or metadata left the plugin: {log}");
    let mut rows: Vec<(String, Value)> = log
        .lines()
        .map(|l| {
            let mut it = l.splitn(3, '\t');
            let (cmd, event, body) = (it.next().unwrap(), it.next().unwrap(), it.next().unwrap());
            assert_eq!(cmd, "emit");
            (event.to_string(), serde_json::from_str::<Value>(body).unwrap())
        })
        .collect();
    // The emit children run concurrently: replay them in call order, `before` first.
    rows.sort_by_key(|(event, body)| {
        (body["call_id"].as_str().unwrap().to_string(), event != "tool.execute.before")
    });
    let after = rows
        .iter()
        .find(|(e, b)| e == "tool.execute.after" && b["call_id"] == "call_edit_1")
        .unwrap();
    assert_eq!(
        after.1,
        json!({
            "event_type": "tool.execute.after",
            "session_id": "ses_d6cc1830cffe1H72iarMAAwb2e",
            "call_id": "call_edit_1",
            "tool": "edit",
            "args": {
                "filePath": "/Users/me/work/demo/src/app.ts",
                "oldString": "const a = 1;\nconst b = 2;",
                "newString": "const a = 1;\nconst b = 3;\nconst c = 4;"
            },
            "title": "src/app.ts",
            "cwd": "/Users/me/work/demo",
            "worktree": "/Users/me/work/demo"
        })
    );

    let engine = SessionEngine::start(SqliteStore::open_writer(&tmp.path().join("h.db")).unwrap()).unwrap();
    let mut last = None;
    for (i, (event, body)) in rows.into_iter().enumerate() {
        let env = RawHookEnvelope {
            agent: AgentKind::Opencode,
            event_hint: event,
            received_at_ms: 2_000_000_000_000 + i as i64 * 10,
            env_hints: EnvHints::default(),
            parent_pid: None,
            usage_hint: None,
            outcome_detail: None,
            turn_end_hint: None,
            gate_lease: false,
            payload: body,
        };
        last = engine.ingest_and_wait(env).await.unwrap().or(last);
    }
    let s = last.unwrap();
    assert_eq!(s.session_key, "opencode:ses_d6cc1830cffe1H72iarMAAwb2e");
    // Two edits of one file: (+2 -1) and (+2 -1); the shell command is not an edit.
    assert_eq!(s.line_totals.map(|l| (l.added, l.removed)), Some((4, 2)));
    assert_eq!(s.files_touched, vec!["src/app.ts"]);
    let d = s.file_deltas.get("src/app.ts").unwrap();
    assert_eq!((d.added, d.removed), (4, 2));
    engine.shutdown_and_drain().await;
}

/// The Grok Build TUI gate has a matcher only when the gate is on, limited to its shell, edit and
/// MCP tools (spike 0.3): a read must not wait for the phone, and a Grok TUI timeout allows (its
/// `{}` falls back to exit code 0), so an unmatched tool is never held. Grok compiles a pattern
/// with `^`/`(`/`$` as an unanchored regex (`xai-grok-hooks/src/matcher.rs`), hence the anchors
/// around the name list; `__` is an MCP tool (`server__tool`).
#[test]
fn grok_tui_gate_matcher_snapshot() {
    use herdall::gate::{save_gate_config, GateConfig};
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let herdall_paths = HerdallPaths::from_root(home.join(".herdall"));
    let bin = tmp.path().join("herdall");
    fs::write(&bin, b"#!/bin/sh\n").unwrap();
    fs::create_dir_all(home.join(".grok")).unwrap();
    let install = || {
        install_hooks(&HookActionOptions {
            home_dir: home.clone(),
            herdall_paths: herdall_paths.clone(),
            binary_path: bin.clone(),
            agents: vec![AgentKind::Grok],
            dry_run: false,
            may_write_documents: false,
        })
        .unwrap();
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(home.join(".grok/hooks/herdall.json")).unwrap())
                .unwrap();
        doc
    };
    let bin_q = format!("'{}'", bin.display());

    // Gate off: the passive PreToolUse group has no matcher (every tool is observed).
    let passive = install();
    assert_eq!(
        passive["hooks"]["PreToolUse"],
        json!([{"hooks": [{
            "type": "command",
            "command": format!("{bin_q} emit --agent grok --event PreToolUse"),
            "timeout": 5
        }]}])
    );

    save_gate_config(
        &herdall_paths,
        &GateConfig {
            enabled: true,
            allow_local_mac: true,
            timeout_sec: 60,
            enabled_agents: [AgentKind::Claude, AgentKind::Grok].into_iter().collect(),
            ..GateConfig::default()
        },
    )
    .unwrap();
    let gated = install();
    // Gate on: the same unmatched passive group still observes every tool (Grok runs a group
    // only when its matcher matches), then the matched gate group. Grok runs the groups in order
    // and a deny wins, so the passive `{}` never weakens a phone Deny.
    assert_eq!(
        gated["hooks"]["PreToolUse"],
        json!([
            {"hooks": [{
                "type": "command",
                "command": format!("{bin_q} emit --agent grok --event PreToolUse"),
                "timeout": 5
            }]},
            {
                "matcher": "^(run_terminal_command|run_terminal_cmd|bash|write|search_replace|edit|hashline_edit|apply_patch|edit_notebook|delete_file|use_tool)$|__",
                "hooks": [{
                    "type": "command",
                    "command": format!("{bin_q} gate --agent grok --event PreToolUse"),
                    "timeout": 75
                }]
            }
        ])
    );
    // Only the PreToolUse gate group carries a matcher.
    for (event, groups) in gated["hooks"].as_object().unwrap() {
        for (i, group) in groups.as_array().unwrap().iter().enumerate() {
            if !(event == "PreToolUse" && i == 1) {
                assert!(group.get("matcher").is_none(), "{event}[{i}]");
            }
        }
    }
    let re = regex::Regex::new(gated["hooks"]["PreToolUse"][1]["matcher"].as_str().unwrap()).unwrap();
    // Spike 0.3 (`check3_matcher_tool_names.txt`): gated, Deny observed end to end.
    for tool in [
        "run_terminal_command",
        "run_terminal_cmd",
        "bash",
        "write",
        "search_replace",
        "edit",
        "hashline_edit",
        "apply_patch",
        "edit_notebook",
        "delete_file",
        "linear__save_issue",
        "github__create_pull_request",
        "use_tool",
    ] {
        assert!(re.is_match(tool), "{tool} must wait for the phone");
    }
    // Not gated: reads, search, planning and agent bookkeeping.
    for tool in [
        "read_file",
        "hashline_read",
        "grep",
        "hashline_grep",
        "list_dir",
        "glob",
        "lsp",
        "web_search",
        "web_fetch",
        "todo_write",
        "ask_user_question",
        "enter_plan_mode",
        "exit_plan_mode",
        "spawn_subagent",
        "get_command_or_subagent_output",
        "search_tool",
        "skill",
        "memory_search",
        "my_write",
        "write_v2",
    ] {
        assert!(!re.is_match(tool), "{tool} must not wait for the phone");
    }
}

/// Cascade was removed from Devin Desktop (formerly Windsurf) in 3.9.19, so the Windsurf hooks
/// reach only older Windsurf: the install report says so on every run.
#[test]
fn windsurf_install_report_carries_the_legacy_cascade_label() {
    let (_tmp, home, paths, bin) = codex_test_home();
    let install = || {
        install_hooks(&HookActionOptions {
            home_dir: home.clone(),
            herdall_paths: paths.clone(),
            binary_path: bin.clone(),
            agents: vec![AgentKind::Windsurf],
            dry_run: false,
            may_write_documents: false,
        })
        .unwrap()
    };
    let label = "Windsurf (legacy Cascade, before Devin Desktop 3.9.19)";
    let first = install();
    assert_eq!(first.len(), 1);
    assert!(first[0].changed);
    assert!(first[0].note.starts_with(label), "{}", first[0].note);
    assert!(first[0].note.contains("~/.codeium/windsurf/hooks.json"), "{}", first[0].note);
    let again = install();
    assert!(!again[0].changed);
    assert!(again[0].note.starts_with(label), "{}", again[0].note);
}

#[test]
fn the_cloud_start_hook_leaves_the_users_hooks_alone() {
    let tmp = tempfile::TempDir::new().unwrap();
    let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
    let config = tmp.path().join(".claude/settings.json");
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    let own = |command: &str| serde_json::json!({ "type": "command", "command": command });
    let ours = own("'/old/herdall' cloud start");
    let settings = serde_json::json!({ "hooks": { "SessionStart": [
        { "hooks": [own("echo Preparing cloud startup"), own("acme cloud start")] },
        { "hooks": [ours, own("./scripts/load-env.sh")] },
        { "hooks": [ours] },
    ]}});
    std::fs::write(&config, settings.to_string()).unwrap();

    let bin = std::path::Path::new("/new/herdall");
    for _ in 0..2 {
        herdall::hooks::install_cloud_start_hook(tmp.path(), &paths, bin).unwrap();
        let written: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&config).unwrap()).unwrap();
        let commands: Vec<&str> = written["hooks"]["SessionStart"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|group| group["hooks"].as_array().unwrap())
            .map(|handler| handler["command"].as_str().unwrap())
            .collect();
        let expected = [
            "echo Preparing cloud startup",
            "acme cloud start",
            "./scripts/load-env.sh",
            "'/new/herdall' cloud start",
        ];
        assert_eq!(commands, expected);
    }
}
