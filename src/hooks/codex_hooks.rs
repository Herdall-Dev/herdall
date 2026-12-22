//! Codex `~/.codex/hooks.json` facts the daemon and `doctor` read back.
//!
//! Every change to a Herdall entry needs a `/hooks` re-trust in Codex 0.129+ (trust is keyed by
//! `source:event:group_index:handler_index` plus a hash of the handler), so there is no automatic
//! Codex resync: hook changes ship batched and reach users through a reinstall.

use crate::gate::GateConfig;
use crate::hooks::claude_version::ClaudeVersion;
use crate::hooks::{codex_config_path, read_json_object_or_empty};
use crate::protocol::AgentKind;
use serde_json::Value;
use std::path::Path;

/// Shown in the Codex TUI status row while Herdall's `PermissionRequest` gate waits (only when it
/// is the sole `PermissionRequest` handler running; otherwise Codex shows "Running hooks").
pub const CODEX_GATE_STATUS_MESSAGE: &str = "Waiting for approval in Herdall";

/// Smallest `timeout` (seconds) among Herdall's Codex gate handlers (`herdall gate --agent codex`)
/// under `PermissionRequest` in `~/.codex/hooks.json`. `None` when no gate handler is installed or
/// the file cannot be read. A handler without a numeric timeout counts as 0: Herdall always writes
/// one, so a missing value means the entry is not ours to trust.
pub fn installed_codex_gate_timeout_sec(home: &Path) -> Option<u64> {
    let root = read_json_object_or_empty(&codex_config_path(home)).ok()?;
    let groups = root
        .get("hooks")
        .and_then(Value::as_object)?
        .get("PermissionRequest")
        .and_then(Value::as_array)?;
    let gate_needle = format!("gate --agent {}", AgentKind::Codex.as_str());
    groups
        .iter()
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

/// Whether Herdall's installed Codex gate outlives a fully extended lease. Codex kills a hook at
/// its timeout and falls back to its own prompt, so an older install (`clamped + 15`, 75 s by
/// default) keeps the fixed window. Never resynced automatically: that would need a re-trust.
pub fn codex_gate_lease_ready(home: &Path) -> bool {
    let required = GateConfig::default().lease_hook_timeout_sec();
    installed_codex_gate_timeout_sec(home).is_some_and(|t| t >= required)
}

/// Whether a Codex gate of session `session_id` may get the renewable lease: the installed gate
/// handler outlives a fully extended lease (`codex_gate_lease_ready`) AND that handler is the one
/// the session runs. Codex loads hooks once when a session starts (and again only on a config
/// refresh or a `/hooks` review; there is no file watcher), so a session started before the last
/// `hooks.json` write can still run an older handler, killed at its old timeout right after an
/// extend. Codex session ids are `Uuid::now_v7()` (the root thread's creation time), so the lease
/// is granted only when `hooks.json` was last written before the session was created. A resumed
/// session keeps its old id and gets the fixed window, as does an id that is not a UUID v7.
pub fn codex_session_gate_lease_ready(home: &Path, session_id: &str) -> bool {
    if !codex_gate_lease_ready(home) {
        return false;
    }
    let Some(created_ms) = uuid_v7_unix_ms(session_id) else {
        return false;
    };
    let written_ms = std::fs::metadata(codex_config_path(home))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_millis()).ok());
    written_ms.is_some_and(|w| w < created_ms)
}

/// The Unix-ms timestamp of a UUID v7 (its first 48 bits); `None` for any other string.
pub fn uuid_v7_unix_ms(id: &str) -> Option<i64> {
    let b = id.trim().as_bytes();
    let hyphens_ok = b.len() == 36 && [8, 13, 18, 23].iter().all(|&i| b[i] == b'-');
    let hex_ok = b
        .iter()
        .enumerate()
        .all(|(i, c)| [8, 13, 18, 23].contains(&i) || c.is_ascii_hexdigit());
    if !hyphens_ok || !hex_ok || b[14] != b'7' || !matches!(b[19], b'8' | b'9' | b'a' | b'b' | b'A' | b'B') {
        return None;
    }
    let ts = format!("{}{}", &id.trim()[0..8], &id.trim()[9..13]);
    i64::from_str_radix(&ts, 16).ok()
}

/// How far Herdall's Codex hooks are through the `/hooks` review. Codex records a reviewed
/// handler as `[hooks.state."<hooks.json path>:<event_label>:<group>:<handler>"]` with
/// `trusted_hash` in `~/.codex/config.toml`, and runs a handler only while that hash equals the
/// handler's current hash (`codex_handler_trust_hash`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodexTrustStatus {
    /// Herdall handlers in `~/.codex/hooks.json`.
    pub herdall_hooks: usize,
    /// Herdall handlers with no `trusted_hash` recorded for their own `~/.codex/hooks.json` key.
    pub never_reviewed: usize,
    /// Herdall handlers whose recorded `trusted_hash` is not their current hash: changed since
    /// the last review, so Codex skips them until the user trusts them again.
    pub changed_since_review: usize,
}

/// Codex's `hook_event_key_label`: `PermissionRequest` → `permission_request`.
fn codex_event_key_label(event: &str) -> String {
    let mut out = String::with_capacity(event.len() + 4);
    for (i, ch) in event.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

/// Codex's trust hash of one `hooks.json` command handler (`hook_hash` in codex-rs
/// `hooks/src/engine/discovery.rs`): `sha256:` + hex SHA-256 of the sorted-key compact JSON of
/// `{event_name: <label>, matcher, hooks: [<normalized handler>]}`. The handler is normalized as
/// Codex does: `timeout` defaulted and clamped (`SessionEnd` and `Interrupt` to 1-3 s, default
/// 1; others at least 1, default 600), `async` always present, `commandWindows` dropped, and
/// `matcher` kept only for the events that match on it. `None` for a handler this cannot
/// reproduce (not a command, or a key Herdall never writes), which then never counts as trusted.
/// Checked against Codex 0.179.0's own `hooks/list` `currentHash`
/// (`tests/fixtures/codex_hooks_list_current_hash.json`).
pub fn codex_handler_trust_hash(event: &str, matcher: Option<&str>, handler: &Value) -> Option<String> {
    use sha2::{Digest, Sha256};
    let obj = handler.as_object()?;
    if obj.get("type").and_then(Value::as_str) != Some("command") {
        return None;
    }
    let known = ["type", "command", "commandWindows", "timeout", "async", "statusMessage"];
    if obj.keys().any(|k| !known.contains(&k.as_str())) {
        return None;
    }
    let command = obj.get("command").and_then(Value::as_str).filter(|c| !c.trim().is_empty())?;
    let timeout = match obj.get("timeout") {
        None => None,
        Some(v) => Some(v.as_u64()?),
    };
    let timeout = match event {
        "SessionEnd" | "Interrupt" => timeout.unwrap_or(1).clamp(1, 3),
        _ => timeout.unwrap_or(600).max(1),
    };
    let is_async = match obj.get("async") {
        None => false,
        Some(v) => v.as_bool()?,
    };
    let mut h = serde_json::Map::new();
    h.insert("type".into(), Value::from("command"));
    h.insert("command".into(), Value::from(command));
    h.insert("timeout".into(), Value::from(timeout));
    h.insert("async".into(), Value::from(is_async));
    match obj.get("statusMessage") {
        None | Some(Value::Null) => {}
        Some(Value::String(m)) => {
            h.insert("statusMessage".into(), Value::from(m.as_str()));
        }
        Some(_) => return None,
    }
    let mut identity = serde_json::Map::new();
    identity.insert("event_name".into(), Value::from(codex_event_key_label(event)));
    identity.insert("hooks".into(), Value::Array(vec![Value::Object(h)]));
    let matches_on_matcher = matches!(
        event,
        "PreToolUse"
            | "PermissionRequest"
            | "PostToolUse"
            | "SessionStart"
            | "SessionEnd"
            | "SubagentStart"
            | "SubagentStop"
            | "PreCompact"
            | "PostCompact"
    );
    if let (true, Some(m)) = (matches_on_matcher, matcher) {
        identity.insert("matcher".into(), Value::from(m));
    }
    // serde_json's map is a BTreeMap here (no `preserve_order`), so keys serialize sorted.
    let bytes = serde_json::to_vec(&Value::Object(identity)).ok()?;
    let digest = Sha256::digest(&bytes);
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    Some(format!("sha256:{hex}"))
}

/// One TOML string at the start of `s` (basic `"…"` with `\"` and `\\` escapes, or literal
/// `'…'`) and the rest after it.
fn toml_leading_string(s: &str) -> Option<(String, &str)> {
    let mut chars = s.char_indices();
    let (_, quote) = chars.next()?;
    if quote == '\'' {
        let end = s[1..].find('\'')? + 1;
        return Some((s[1..end].to_string(), &s[end + 1..]));
    }
    if quote != '"' {
        return None;
    }
    let mut out = String::new();
    let mut escaped = false;
    for (i, ch) in chars {
        if escaped {
            out.push(match ch {
                'n' => '\n',
                't' => '\t',
                other => other,
            });
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some((out, &s[i + 1..]));
        } else {
            out.push(ch);
        }
    }
    None
}

/// `trusted_hash` per `hooks.state` key in Codex's `config.toml`: the `[hooks.state."<key>"]`
/// tables Codex writes, and `"<key>" = { trusted_hash = "…" }` lines under `[hooks.state]`.
/// Nothing else is read; nothing is printed or stored.
fn codex_trusted_hashes(config: &str) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    let trusted_value = |rest: &str| -> Option<String> {
        let at = rest.find("trusted_hash")?;
        let after = rest[at + "trusted_hash".len()..].trim_start().strip_prefix('=')?;
        toml_leading_string(after.trim_start()).map(|(v, _)| v)
    };
    // `Some(key)` inside a `[hooks.state."<key>"]` table, `None` inside `[hooks.state]`.
    let mut table: Option<Option<String>> = None;
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            table = if line == "[hooks.state]" {
                Some(None)
            } else {
                line.strip_prefix("[hooks.state.")
                    .and_then(toml_leading_string)
                    .filter(|(_, rest)| rest.trim() == "]")
                    .map(|(key, _)| Some(key))
            };
            continue;
        }
        match &table {
            Some(Some(key)) if line.starts_with("trusted_hash") => {
                if let Some(v) = trusted_value(line) {
                    out.insert(key.clone(), v);
                }
            }
            Some(None) => {
                if let Some((key, rest)) = toml_leading_string(line) {
                    if let Some(v) = trusted_value(rest) {
                        out.insert(key, v);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The first Codex release that knows each hook event Herdall installs after 0.129 (the trust
/// review's own release; every other installed event is older). Codex ignores an unknown
/// `hooks.json` event (`HookEventsToml` has no `deny_unknown_fields`), so `/hooks` never lists
/// that handler and never records a `trusted_hash` for it.
const CODEX_EVENT_FIRST_VERSION: &[(&str, ClaudeVersion)] = &[
    ("SubagentStart", ClaudeVersion(0, 133, 0)),
    ("SubagentStop", ClaudeVersion(0, 133, 0)),
    ("SessionEnd", ClaudeVersion(0, 145, 0)),
    ("Interrupt", ClaudeVersion(0, 150, 0)),
    ("PostModelRequest", ClaudeVersion(0, 164, 0)),
];

/// Whether Codex `codex` runs (and `/hooks` lists) a `hooks.json` handler for `event`. An unknown
/// version counts every event.
pub fn codex_knows_hook_event(event: &str, codex: Option<ClaudeVersion>) -> bool {
    let Some(v) = codex else { return true };
    CODEX_EVENT_FIRST_VERSION
        .iter()
        .find(|(e, _)| *e == event)
        .is_none_or(|(_, first)| v >= *first)
}

/// Read-only: `None` when no Herdall handler is installed. A handler counts as reviewed only
/// when the `trusted_hash` recorded under its own key (`<~/.codex/hooks.json>:<label>:<g>:<h>`,
/// as given or canonicalized; never another `hooks.json` such as a project's `.codex/hooks.json`)
/// equals its current hash. Handlers of events the installed Codex (`codex`, when known) does not
/// know are left out: `/hooks` never offers them for review (`codex_knows_hook_event`).
pub fn codex_hook_trust_status(home: &Path, codex: Option<ClaudeVersion>) -> Option<CodexTrustStatus> {
    let hooks_path = codex_config_path(home);
    let root = read_json_object_or_empty(&hooks_path).ok()?;
    let hooks = root.get("hooks").and_then(Value::as_object)?;
    let config = std::fs::read_to_string(home.join(".codex/config.toml")).unwrap_or_default();
    let trusted = codex_trusted_hashes(&config);
    let mut key_sources = vec![hooks_path.display().to_string()];
    if let Ok(dir) = std::fs::canonicalize(home.join(".codex")) {
        let canonical = dir.join("hooks.json").display().to_string();
        if !key_sources.contains(&canonical) {
            key_sources.push(canonical);
        }
    }
    let mut herdall_hooks = 0;
    let mut never_reviewed = 0;
    let mut changed_since_review = 0;
    for (event, groups) in hooks {
        if !codex_knows_hook_event(event, codex) {
            continue;
        }
        let label = codex_event_key_label(event);
        for (gi, group) in groups.as_array().into_iter().flatten().enumerate() {
            let matcher = group.get("matcher").and_then(Value::as_str);
            for (hi, handler) in group
                .get("hooks")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .enumerate()
            {
                if !crate::hooks::is_herdall_agent_handler(handler, AgentKind::Codex) {
                    continue;
                }
                herdall_hooks += 1;
                let recorded = key_sources
                    .iter()
                    .find_map(|src| trusted.get(&format!("{src}:{label}:{gi}:{hi}")));
                match recorded {
                    None => never_reviewed += 1,
                    Some(hash) => {
                        if codex_handler_trust_hash(event, matcher, handler).as_ref() != Some(hash) {
                            changed_since_review += 1;
                        }
                    }
                }
            }
        }
    }
    if herdall_hooks == 0 {
        return None;
    }
    Some(CodexTrustStatus {
        herdall_hooks,
        never_reviewed,
        changed_since_review,
    })
}

/// The `herdall doctor` line for Codex hook trust (the one-time re-trust notice).
pub fn codex_trust_doctor_line(st: &CodexTrustStatus) -> String {
    if st.never_reviewed > 0 {
        format!(
            "[WARN] Codex hooks: {} of {} Herdall hooks were never trusted; open /hooks in Codex and trust Herdall's hooks (Codex 0.129+ skips them until then)",
            st.never_reviewed, st.herdall_hooks
        )
    } else if st.changed_since_review > 0 {
        format!(
            "[WARN] Codex hooks: {} of {} Herdall hooks changed since the last /hooks review; open /hooks in Codex and trust Herdall's hooks again (a changed hook stays inactive until then)",
            st.changed_since_review, st.herdall_hooks
        )
    } else {
        format!(
            "[OK]   Codex hooks: {} Herdall hooks reviewed in /hooks (re-trust after any Herdall hook change)",
            st.herdall_hooks
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hash Herdall computes equals the `currentHash` Codex 0.179.0 itself reports from
    /// `hooks/list` for the same `hooks.json` (gate with `statusMessage`, a matcher event, a
    /// matcher-less event and both clamped events).
    #[test]
    fn trust_hash_matches_codex_hooks_list_current_hash() {
        let fixture: Value =
            serde_json::from_str(include_str!("../../tests/fixtures/codex_hooks_list_current_hash.json"))
                .unwrap();
        let expected = fixture["current_hash"].as_object().unwrap();
        let mut checked = 0;
        for (event, groups) in fixture["hooks_json"]["hooks"].as_object().unwrap() {
            for (gi, group) in groups.as_array().unwrap().iter().enumerate() {
                let matcher = group.get("matcher").and_then(Value::as_str);
                for (hi, handler) in group["hooks"].as_array().unwrap().iter().enumerate() {
                    let key = format!("{}:{gi}:{hi}", codex_event_key_label(event));
                    assert_eq!(
                        codex_handler_trust_hash(event, matcher, handler).as_deref(),
                        expected[&key].as_str(),
                        "{key}"
                    );
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, expected.len());
    }

    #[test]
    fn trust_hash_changes_with_the_gate_rewrite_and_ignores_unknown_shapes() {
        let pr = |timeout: u64, status: Option<&str>| {
            let mut h = serde_json::json!({
                "command": "'/Users/me/.herdall/bin/herdall' gate --agent codex --event PermissionRequest",
                "timeout": timeout,
                "type": "command"
            });
            if let Some(s) = status {
                h["statusMessage"] = serde_json::json!(s);
            }
            codex_handler_trust_hash("PermissionRequest", Some(""), &h).unwrap()
        };
        assert_ne!(pr(75, None), pr(555, Some(CODEX_GATE_STATUS_MESSAGE)));
        assert_ne!(pr(555, None), pr(555, Some(CODEX_GATE_STATUS_MESSAGE)));
        // Stop ignores its matcher; SessionEnd clamps its timeout to 3 s.
        let stop = serde_json::json!({"command": "x emit --agent codex --event Stop", "timeout": 5, "type": "command"});
        assert_eq!(
            codex_handler_trust_hash("Stop", Some("*"), &stop),
            codex_handler_trust_hash("Stop", None, &stop)
        );
        let end = |t: u64| {
            codex_handler_trust_hash(
                "SessionEnd",
                None,
                &serde_json::json!({"command": "x", "timeout": t, "type": "command"}),
            )
        };
        assert_eq!(end(3), end(30));
        // A shape Herdall never writes is never reported as trusted.
        let odd = serde_json::json!({"command": "x", "timeout": 5, "type": "command", "onFailure": "block"});
        assert_eq!(codex_handler_trust_hash("Stop", None, &odd), None);
        assert_eq!(
            codex_handler_trust_hash("Stop", None, &serde_json::json!({"type": "mcp_tool"})),
            None
        );
    }

    #[test]
    fn trusted_hashes_read_full_keys_from_tables_and_inline_entries() {
        let config = r#"
model = "gpt-5.1-codex"
[projects."/Users/me/work/herdall"]
trust_level = "trusted"

[hooks.state]
"/Users/me/.codex/hooks.json:stop:0:0" = { trusted_hash = "sha256:inline" }

[hooks.state."/Users/me/.codex/hooks.json:permission_request:0:0"]
trusted_hash = "sha256:table"

[hooks.state.'/Users/me/work/proj/.codex/hooks.json:pre_tool_use:0:0']
enabled = false
trusted_hash = "sha256:project"

[tui]
trusted_hash = "sha256:not-a-hook"
"#;
        let map = codex_trusted_hashes(config);
        assert_eq!(map.len(), 3);
        assert_eq!(map["/Users/me/.codex/hooks.json:stop:0:0"], "sha256:inline");
        assert_eq!(map["/Users/me/.codex/hooks.json:permission_request:0:0"], "sha256:table");
        assert_eq!(map["/Users/me/work/proj/.codex/hooks.json:pre_tool_use:0:0"], "sha256:project");
    }

    #[test]
    fn uuid_v7_timestamp_is_read_only_from_v7_ids() {
        // A recorded Codex 0.179.0 session id.
        assert_eq!(uuid_v7_unix_ms("01a29339-2ea7-7c51-9bfa-d1eff7d6b729"), Some(0x01a2_9339_2ea7));
        assert_eq!(uuid_v7_unix_ms("0b1c2d3e-4f50-4a61-8b72-9c83d94ea5fb"), None, "v4");
        assert_eq!(uuid_v7_unix_ms("cx-lease-a"), None);
        assert_eq!(uuid_v7_unix_ms(""), None);
        assert_eq!(uuid_v7_unix_ms("01a29339-2ea7-7c51-9bfa-d1eff7d6b72z"), None);
    }
}
