pub mod claude_version;
pub mod codex_hooks;
pub mod reply_plugins;

use crate::emit::{
    load_trusted_statusline_backup, ANTIGRAVITY_STATUSLINE_NEEDLE, CLAUDE_STATUSLINE_NEEDLE,
};
use crate::paths::HerdallPaths;
use crate::protocol::AgentKind;
use anyhow::{bail, Context, Result};
use chrono::Utc;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::fs::{self, OpenOptions};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

const MAX_BACKUPS_PER_TAG: usize = 5;

const CLAUDE_MATCHER_EVENTS: &[&str] = &[
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionRequest",
    "Notification",
];

const CLAUDE_PLAIN_EVENTS: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "SubagentStart",
    "SubagentStop",
    "TaskCreated",
    "TaskCompleted",
    "Stop",
    "StopFailure",
    "Interrupt",
    "SessionEnd",
];

const GROK_EVENTS: &[&str] = &[
    "SessionStart",
    "SessionEnd",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionDenied",
    "Notification",
    "SubagentStart",
    "SubagentStop",
    "Stop",
    "StopFailure",
    "StopCancelled",
];

const GROK_DESKTOP_EVENTS: &[&str] = &[
    "sessionStart",
    "beforeSubmitPrompt",
    "preToolUse",
    "postToolUse",
    "postToolUseFailure",
    "subagentStart",
    "subagentStop",
    "stop",
    "sessionEnd",
];

const CODEX_MATCHER_EVENTS: &[&str] = &["PreToolUse", "PostToolUse", "PermissionRequest"];

/// Codex clamps SessionEnd and Interrupt hook timeouts to 1-3 s and warns at every session
/// start when a config asks for more. The trust hash uses the clamped value, so SessionEnd's 3
/// needs no re-trust; every other entry keeps 5 so its trust hash is unchanged. `PostModelRequest`
/// runs synchronously around every model request (Codex waits for it), so it gets 1.
fn codex_plain_event_timeout_sec(event: &str) -> u64 {
    match event {
        "SessionEnd" | "Interrupt" => 3,
        "PostModelRequest" => 1,
        _ => 5,
    }
}

/// Install-report note for a changed `~/.codex/hooks.json`. Codex 0.129+ skips new or changed
/// hooks until the user trusts them in `/hooks` (Herdall never writes `trusted_hash`), so every
/// Herdall hook change needs that one review; `herdall doctor` repeats it until it is done.
pub const CODEX_RETRUST_NOTICE: &str = "merged herdall hooks into ~/.codex/hooks.json; open /hooks in Codex and trust Herdall's hooks (Codex 0.129+ skips new or changed hooks until you trust them)";

const CODEX_PLAIN_EVENTS: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "SubagentStart",
    "SubagentStop",
    "Stop",
    "SessionEnd",
    // Esc in the TUI (Stop does not fire); Codex < 0.150 ignores the unknown event name.
    "Interrupt",
    // A failed model request (Stop does not fire on an API error): the daemon then reads the
    // rollout's final `task_complete.error` (`codex_turn_errors`). Codex < 0.164 ignores it.
    "PostModelRequest",
];

const GEMINI_MATCHER_EVENTS: &[&str] = &["BeforeTool", "AfterTool", "Notification"];

const GEMINI_PLAIN_EVENTS: &[&str] = &["SessionStart", "BeforeAgent", "AfterAgent", "SessionEnd"];

const WINDSURF_EVENTS: &[&str] = &[
    "pre_user_prompt",
    "pre_read_code",
    "post_read_code",
    "pre_write_code",
    "post_write_code",
    "pre_run_command",
    "post_run_command",
    "pre_mcp_tool_use",
    "post_mcp_tool_use",
    "post_cascade_response",
];

/// `TaskResume` and `TaskError` reach the SDK/CLI (`agent_resume`, `agent_error`); the VS Code
/// adapter ignores a hook file it does not wire (spike 0.5), so they are harmless there. VS Code
/// fires nothing on a failed task, so those turns end through the stale sweep.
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

/// The Gemini tools the phone gate covers, as an anchored regex.
const GEMINI_GATE_MATCHER: &str = "^(run_shell_command|write_file|replace)$";
/// The Grok Build TUI gate's `PreToolUse` matcher: its shell, edit and MCP tools only (spike
/// 0.3, Deny observed end to end for each), so reads, search and planning never wait for the
/// phone. Grok compiles a pattern with regex syntax as an UNANCHORED regex, also tested against
/// the tool's Claude aliases (`xai-grok-hooks/src/matcher.rs`), hence the anchors around the
/// name list; `__` matches an MCP tool (`server__tool`). Grok does not env-expand `matcher`.
const GROK_TUI_GATE_MATCHER: &str = "^(run_terminal_command|run_terminal_cmd|bash|write|search_replace|edit|hashline_edit|apply_patch|edit_notebook|delete_file|use_tool)$|__";

const CLINE_MANAGED_MARKER: &str = "# herdall-managed-hook";

pub const ALL_HOOK_AGENTS: &[AgentKind] = &[
    AgentKind::Antigravity,
    AgentKind::Claude,
    AgentKind::Grok,
    AgentKind::Codex,
    AgentKind::Gemini,
    AgentKind::Opencode,
    AgentKind::Windsurf,
    AgentKind::Cline,
];

#[derive(Debug, Clone)]
pub struct HookActionOptions {
    pub home_dir: PathBuf,
    pub herdall_paths: HerdallPaths,
    pub binary_path: PathBuf,
    pub agents: Vec<AgentKind>,
    pub dry_run: bool,
    /// Whether this install may write into macOS TCC-protected `~/Documents` (the Cline VS Code
    /// hook folder). True only for user-initiated entry points: the CLI (`install`,
    /// `install-hooks`, `uninstall-hooks`) and the Mac-app-triggered admin sync
    /// (`sync_agent_hooks`). Daemon-internal refreshes pass false and never touch `~/Documents`.
    pub may_write_documents: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookActionReport {
    pub agent: AgentKind,
    pub config_path: PathBuf,
    pub changed: bool,
    pub note: String,
}

#[derive(Debug, Clone)]
pub struct HookStatus {
    pub agent: AgentKind,
    pub config_path: PathBuf,
    pub installed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSetupStatus {
    pub agent: AgentKind,
    pub display_name: String,
    pub detected: bool,
    pub hooks_installed: bool,
    pub config_paths: Vec<String>,
    pub detection_hint: Option<String>,
    pub bundle_ids: Vec<String>,
    #[serde(default)]
    pub has_gui_app: bool,
}

/// Strict POSIX single-quoting so arbitrary characters (`$`, `` ` ``, `"`, `;`, spaces, `'`)
/// in binary paths can never cause shell injection.
pub fn quote_bin(bin: &Path) -> String {
    let raw = bin.to_string_lossy();
    let escaped = raw.replace('\'', "'\\''");
    format!("'{escaped}'")
}

fn verify_executable_file(path: &Path) -> Result<()> {
    let meta = fs::metadata(path)
        .with_context(|| format!("binary path does not exist: {}", path.display()))?;
    if !meta.is_file() {
        bail!("binary path is not a regular file: {}", path.display());
    }
    if (meta.permissions().mode() & 0o111) == 0 {
        bail!("binary path is not executable: {}", path.display());
    }
    Ok(())
}

/// Resolves the absolute executable path to write into agent hook configs:
/// - Rejects relative `--binary-path` or non-executable targets.
/// - Rejects debug builds unless `allow_debug` is explicitly set (preventing slow debug hooks).
/// - When `install_bin` is true, stream-copies into `~/.herdall/bin/herdall` atomically at `0700`.
pub fn resolve_binary_path(
    paths: &HerdallPaths,
    override_path: Option<&Path>,
    install_bin: bool,
    allow_debug: bool,
    dry_run: bool,
) -> Result<PathBuf> {
    let source = if let Some(p) = override_path {
        if !p.is_absolute() {
            bail!(
                "--binary-path must be an absolute path (macOS GUI apps have restricted PATH): {}",
                p.display()
            );
        }
        verify_executable_file(p)?;
        fs::canonicalize(p).with_context(|| format!("failed to canonicalize {}", p.display()))?
    } else {
        if cfg!(debug_assertions) && !allow_debug {
            bail!(
                "refusing to wire a debug build into agent hooks (use `cargo build --release` or `cargo install --path . --root ~/.herdall`, or pass --allow-debug)"
            );
        }
        let current =
            std::env::current_exe().context("failed to determine current executable path")?;
        verify_executable_file(&current)?;
        fs::canonicalize(&current).unwrap_or(current)
    };

    if !install_bin {
        return Ok(source);
    }

    let target = paths.installed_binary_path();
    if !dry_run {
        paths.ensure_dirs()?;
        let same = match (fs::canonicalize(&source), fs::canonicalize(&target)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };
        if !same {
            stream_copy_atomic(&source, &target, 0o700)?;
        }
    }
    Ok(target)
}

fn stream_copy_atomic(src: &Path, dst: &Path, mode: u32) -> Result<()> {
    let parent = dst
        .parent()
        .with_context(|| format!("destination has no parent: {}", dst.display()))?;
    if !parent.as_os_str().is_empty() {
        fs::create_dir_all(parent)?;
    }
    let mut nonce = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut nonce);
    let suffix: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
    let tmp_path = parent.join(format!(".herdall.bin.tmp.{suffix}"));

    let res = (|| -> Result<()> {
        let mut src_file = fs::File::open(src)
            .with_context(|| format!("failed to open source binary {}", src.display()))?;
        let mut dst_file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(mode)
            .open(&tmp_path)
            .with_context(|| format!("failed to create temp binary {}", tmp_path.display()))?;
        dst_file.set_permissions(fs::Permissions::from_mode(mode))?;
        std::io::copy(&mut src_file, &mut dst_file)?;
        dst_file.sync_all()?;
        drop(dst_file);
        fs::rename(&tmp_path, dst)?;
        Ok(())
    })();

    if res.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    res
}

fn emit_cmd(bin: &Path, agent: AgentKind, event: &str) -> String {
    format!("{} emit --agent {} --event {}", quote_bin(bin), agent.as_str(), event)
}

fn gate_cmd(bin: &Path, agent: AgentKind, event: &str) -> String {
    format!("{} gate --agent {} --event {}", quote_bin(bin), agent.as_str(), event)
}

/// Gemini counts a non-JSON exit >= 2 as a deny, so a missing binary (exit 127) behind the `*`
/// BeforeTool hook would block every tool and replace AfterTool results. Herdall always exits 0
/// and never uses exit 2, so `|| true` masks nothing real. `is_herdall_agent_handler` matches the
/// `emit --agent gemini` / `gate --agent gemini` substring, so the wrapped form stays recognized.
fn gemini_fail_open(cmd: String) -> String {
    format!("{cmd} || true")
}

fn statusline_cmd(bin: &Path, agent: AgentKind) -> String {
    format!("{} statusline --agent {}", quote_bin(bin), agent.as_str())
}

fn backup_if_exists(src: &Path, backups_dir: &Path, tag: &str) -> Result<()> {
    if !src.exists() {
        return Ok(());
    }
    fs::create_dir_all(backups_dir)?;
    let ts = Utc::now().format("%Y%m%dT%H%M%S%.3fZ");
    let mut nonce = [0u8; 3];
    rand::thread_rng().fill_bytes(&mut nonce);
    let hex: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
    let dst = backups_dir.join(format!("{tag}.{ts}.{hex}.bak"));

    let mut src_file = fs::File::open(src)?;
    let mut dst_file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&dst)
        .with_context(|| format!("failed to create backup {}", dst.display()))?;
    dst_file.set_permissions(fs::Permissions::from_mode(0o600))?;
    std::io::copy(&mut src_file, &mut dst_file)?;
    dst_file.sync_all()?;

    prune_old_backups(backups_dir, tag, MAX_BACKUPS_PER_TAG);
    Ok(())
}

fn prune_old_backups(backups_dir: &Path, tag: &str, keep: usize) {
    let prefix = format!("{tag}.");
    let Ok(entries) = fs::read_dir(backups_dir) else {
        return;
    };
    let mut matching: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&prefix) && n.ends_with(".bak"))
        })
        .collect();
    matching.sort();
    if matching.len() > keep {
        for old in &matching[..matching.len() - keep] {
            let _ = fs::remove_file(old);
        }
    }
}

fn read_json_object_or_empty(path: &Path) -> Result<Map<String, Value>> {
    if !path.exists() {
        return Ok(Map::new());
    }
    let raw = fs::read_to_string(path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    if raw.trim().is_empty() {
        return Ok(Map::new());
    }
    let parsed: Value = serde_json::from_str(&raw)
        .with_context(|| format!("invalid JSON in {}", path.display()))?;
    parsed
        .as_object()
        .cloned()
        .with_context(|| format!("expected top-level JSON object in {}", path.display()))
}

fn preserve_or_secure_mode(path: &Path) -> Option<u32> {
    fs::metadata(path)
        .ok()
        .map(|m| m.permissions().mode() & 0o777)
        .or(Some(0o600))
}

fn write_if_changed(
    path: &Path,
    new_bytes: &[u8],
    backups_dir: &Path,
    backup_tag: Option<&str>,
    dry_run: bool,
) -> Result<bool> {
    if let Ok(existing) = fs::read(path) {
        if existing == new_bytes {
            return Ok(false);
        }
    }
    if !dry_run {
        if let Some(tag) = backup_tag {
            backup_if_exists(path, backups_dir, tag)?;
        }
        HerdallPaths::atomic_write(path, new_bytes, preserve_or_secure_mode(path))?;
    }
    Ok(true)
}

fn antigravity_config_path(home: &Path) -> PathBuf {
    home.join(".gemini/config/hooks.json")
}

fn antigravity_settings_path(home: &Path) -> PathBuf {
    home.join(".gemini/antigravity-cli/settings.json")
}

fn claude_config_path(home: &Path) -> PathBuf {
    home.join(".claude/settings.json")
}

fn grok_config_path(home: &Path) -> PathBuf {
    home.join(".grok/hooks/herdall.json")
}

fn cursor_config_path(home: &Path) -> PathBuf {
    home.join(".cursor/hooks.json")
}

fn codex_config_path(home: &Path) -> PathBuf {
    home.join(".codex/hooks.json")
}

fn gemini_config_path(home: &Path) -> PathBuf {
    home.join(".gemini/settings.json")
}

fn opencode_plugin_path(home: &Path) -> PathBuf {
    home.join(".config/opencode/plugins/herdall.js")
}

/// How the install report names the Windsurf integration: Cascade hooks reach only Windsurf
/// before Devin Desktop 3.9.19, which removed Cascade.
const WINDSURF_LEGACY_LABEL: &str = "Windsurf (legacy Cascade, before Devin Desktop 3.9.19)";

fn windsurf_config_path(home: &Path) -> PathBuf {
    home.join(".codeium/windsurf/hooks.json")
}

fn cline_cli_hooks_dir(home: &Path) -> PathBuf {
    home.join(".cline/hooks")
}

fn cline_docs_hooks_dir(home: &Path) -> PathBuf {
    home.join("Documents/Cline/Hooks")
}

fn is_herdall_agent_handler(handler: &Value, agent: AgentKind) -> bool {
    let emit_needle = format!("emit --agent {}", agent.as_str());
    let gate_needle = format!("gate --agent {}", agent.as_str());
    handler
        .get("command")
        .and_then(Value::as_str)
        .is_some_and(|c| c.contains(&emit_needle) || c.contains(&gate_needle))
}

fn is_herdall_cloud_start_handler(handler: &Value) -> bool {
    handler
        .get("command")
        .and_then(Value::as_str)
        .is_some_and(|c| c.contains("herdall") && c.ends_with(" cloud start"))
}

fn is_herdall_grok_handler(handler: &Value) -> bool {
    is_herdall_agent_handler(handler, AgentKind::Grok)
}

fn is_herdall_windsurf_handler(handler: &Value) -> bool {
    is_herdall_agent_handler(handler, AgentKind::Windsurf)
}

fn strip_herdall_grouped_handlers(arr: &mut Vec<Value>, agent: AgentKind) -> bool {
    let mut changed = false;
    let mut next = Vec::with_capacity(arr.len());
    for mut group in arr.drain(..) {
        if let Some(hooks_arr) = group.get_mut("hooks").and_then(Value::as_array_mut) {
            let before = hooks_arr.len();
            hooks_arr.retain(|h| !is_herdall_agent_handler(h, agent));
            if hooks_arr.len() != before {
                changed = true;
            }
            if !hooks_arr.is_empty() {
                next.push(group);
            }
        } else {
            next.push(group);
        }
    }
    *arr = next;
    changed
}

/// Codex keys `/hooks` trust by position (`source:event:group_index:handler_index`), so a strip
/// and append would renumber Herdall's group and every user group after it, and each renumbered
/// hook would need a new review. Herdall's first handler is replaced where it sits (the whole
/// group when Herdall is its only handler); a group is appended only when none exists. Later
/// duplicates from older installs are dropped. The user's groups are never reordered.
fn upsert_codex_herdall_group(arr: &mut Vec<Value>, group: Value) {
    let is_ours = |h: &Value| is_herdall_agent_handler(h, AgentKind::Codex);
    let first = arr.iter().enumerate().find_map(|(gi, g)| {
        g.get("hooks")
            .and_then(Value::as_array)
            .and_then(|hs| hs.iter().position(is_ours))
            .map(|hi| (gi, hi))
    });
    let Some((first_gi, first_hi)) = first else {
        arr.push(group);
        return;
    };
    let mut next = Vec::with_capacity(arr.len());
    for (gi, mut g) in arr.drain(..).enumerate() {
        if gi >= first_gi {
            if let Some(hs) = g.get_mut("hooks").and_then(Value::as_array_mut) {
                let mut hi = 0;
                hs.retain(|h| {
                    let keep = !is_ours(h) || (gi == first_gi && hi == first_hi);
                    hi += 1;
                    keep
                });
                if hs.is_empty() {
                    continue;
                }
            }
        }
        next.push(g);
    }
    *arr = next;
    let slot = &mut arr[first_gi];
    let only_ours = slot
        .get("hooks")
        .and_then(Value::as_array)
        .is_some_and(|hs| hs.len() == 1);
    if only_ours {
        *slot = group;
    } else if let (Some(hs), Some(handler)) = (
        slot.get_mut("hooks").and_then(Value::as_array_mut),
        group.get("hooks").and_then(|h| h.get(0)),
    ) {
        hs[first_hi] = handler.clone();
    }
}

/// The OpenCode V2 half of `herdall.js` (`setup(ctx)`, OpenCode 2.x). V2 rejects a plugin whose
/// default export is not `{ id, setup }` (or `{ id, effect }`), and V1 rejects one without
/// `server()`, so one default export carries both (spike 0.6: OpenCode 1.19.6 and 2.6.6 load
/// it). V2 events arrive as `{ id, type, data }` envelopes; their stream carries prompts,
/// assistant text, tool input/output and shell commands, so only `V2_FORWARDED_EVENTS` go out,
/// each reduced to ids, enums, numbers and short error/label text, in V1's `properties` body.
/// Tool spans come from `ctx.tool.hook`, gate replies go through `ctx.permission.reply`.
/// Steering and V2 form answers are not wired yet (V1 only).
const OPENCODE_V2_SETUP_JS: &str = r#"
// ---- OpenCode V2 (`setup`) ----
const V2_FORWARDED_EVENTS = new Set([
  "session.created",
  "session.deleted",
  "session.execution.started",
  "session.execution.succeeded",
  "session.execution.failed",
  "session.execution.interrupted",
  "session.renamed",
  "session.usage.updated",
  "permission.asked",
  "permission.replied",
  "form.created",
  "form.replied",
  "form.cancelled",
]);
const V2_EXECUTION_ENDS = new Set([
  "session.execution.succeeded",
  "session.execution.failed",
  "session.execution.interrupted",
]);
const v2Models = new Map();
const v2PendingUsage = new Map();

function v2Str(v) {
  return typeof v === "string" && v ? v : undefined;
}

function v2Num(v) {
  return typeof v === "number" && Number.isFinite(v) ? v : undefined;
}

// Ids, enums, numbers and short error/label text only (never prompts, text, tool input/output).
function pickV2Properties(type, d) {
  switch (type) {
    case "session.created":
      return { sessionID: v2Str(d.sessionID), parentID: v2Str(d.parentID), title: v2Str(d.title) };
    case "session.execution.failed": {
      const e = d.error && typeof d.error === "object" ? d.error : {};
      return {
        sessionID: v2Str(d.sessionID),
        error: { type: v2Str(e.type), message: v2Str(e.message), status: v2Num(e.status) },
      };
    }
    case "session.execution.interrupted":
      return { sessionID: v2Str(d.sessionID), reason: v2Str(d.reason) };
    // The title is redacted by `herdall emit` before it leaves the machine's local socket.
    case "session.renamed":
      return { sessionID: v2Str(d.sessionID), title: v2Str(d.title) };
    case "permission.asked": {
      const src = d.source && typeof d.source === "object" ? d.source : undefined;
      return {
        id: v2Str(d.id),
        sessionID: v2Str(d.sessionID),
        action: v2Str(d.action),
        resources: Array.isArray(d.resources) ? d.resources.filter((r) => typeof r === "string") : [],
        source: src ? { type: v2Str(src.type), messageID: v2Str(src.messageID), id: v2Str(src.id) } : undefined,
      };
    }
    case "permission.replied":
      return { sessionID: v2Str(d.sessionID), requestID: v2Str(d.requestID), reply: v2Str(d.reply) };
    case "form.created": {
      const f = d.form && typeof d.form === "object" ? d.form : {};
      return { id: v2Str(f.id), sessionID: v2Str(f.sessionID), title: v2Str(f.title) };
    }
    case "form.replied":
    case "form.cancelled":
      return { id: v2Str(d.id), sessionID: v2Str(d.sessionID) };
    default:
      return { sessionID: v2Str(d.sessionID) };
  }
}

function emitV2Usage(base, d) {
  const sid = v2Str(d.sessionID);
  if (!sid) return;
  const t = d.tokens && typeof d.tokens === "object" ? d.tokens : {};
  const totalIn = Number(t.input || 0) + Number(t.cache?.read || 0) + Number(t.cache?.write || 0);
  const cost = Number(d.cost || 0);
  if (totalIn <= 0 && cost <= 0) return;
  emitToHerdall("session.usage.updated", {
    event_type: "session.usage.updated",
    session_id: sid,
    modelID: v2Models.get(sid),
    tokens: {
      input: v2Num(t.input),
      output: v2Num(t.output),
      cache: { read: v2Num(t.cache?.read), write: v2Num(t.cache?.write) },
    },
    cost: v2Num(d.cost),
    ...base,
  });
}

// `session.usage.updated` is ephemeral and frequent: throttle it per session and flush the
// latest held one when the execution ends.
function handleV2Usage(base, d, flush) {
  const sid = v2Str(d.sessionID);
  if (!sid) return;
  if (flush) {
    const held = v2PendingUsage.get(sid);
    v2PendingUsage.delete(sid);
    if (held) emitV2Usage(base, held);
    return;
  }
  const now = Date.now();
  if (now - (lastUsageEmit.get(sid) || 0) < USAGE_THROTTLE_MS) {
    v2PendingUsage.set(sid, d);
    return;
  }
  lastUsageEmit.set(sid, now);
  v2PendingUsage.delete(sid);
  emitV2Usage(base, d);
}

function forwardV2Event(ctx, base, ev) {
  if (!ev || typeof ev.type !== "string") return;
  const d = ev.data && typeof ev.data === "object" ? ev.data : {};
  if (ev.type === "session.step.started") {
    const sid = v2Str(d.sessionID);
    const model = v2Str(d.model?.id);
    if (sid && model) v2Models.set(sid, model);
    return;
  }
  if (!V2_FORWARDED_EVENTS.has(ev.type)) return;
  if (ev.type === "session.usage.updated") return handleV2Usage(base, d, false);
  if (V2_EXECUTION_ENDS.has(ev.type)) handleV2Usage(base, d, true);
  const properties = pickV2Properties(ev.type, d);
  // MCP elicitations use the "global" sentinel owner, which is not a session.
  if (!properties.sessionID || properties.sessionID === "global") return;
  if (ev.type === "session.deleted") {
    lastUsageEmit.delete(properties.sessionID);
    v2Models.delete(properties.sessionID);
    v2PendingUsage.delete(properties.sessionID);
  }
  const body = { event_type: ev.type, properties, ...base };
  if (HERDALL_GATE_ACTIVE && ev.type === "permission.asked" && properties.id) {
    const sessionID = properties.sessionID;
    const requestID = properties.id;
    void requestHerdallGate(ev.type, body).then(async (reply) => {
      if (!reply || !reply.decision || reply.decision === "defer") return;
      try {
        await ctx.permission.reply({
          sessionID,
          requestID,
          decision: reply.decision === "allow" ? "once" : "reject",
          message: reply.reason || undefined,
        });
      } catch {}
    });
    return;
  }
  emitToHerdall(ev.type, body);
}

const herdallSetupV2 = async (ctx) => {
  // OpenCode V1's embedded core host also calls `setup()` (with no event stream or permission
  // API); `server()` already forwards everything there.
  if (
    globalThis[HERDALL_V1_FLAG] ||
    typeof ctx?.event?.subscribe !== "function" ||
    typeof ctx?.permission?.reply !== "function"
  ) {
    return;
  }
  const dir = ctx.location?.directory || "";
  const base = { cwd: dir, worktree: ctx.location?.project?.directory || dir };
  const ac = new AbortController();
  const folder = v2Folder(ctx);
  const replies = HERDALL_REPLY_ACTIVE ? replyHooksV2(ctx, folder) : undefined;
  void (async () => {
    for await (const ev of ctx.event.subscribe({ signal: ac.signal })) {
      try {
        const sid = v2Str(ev?.data?.sessionID) || v2Str(ev?.data?.form?.sessionID);
        if (ev?.type === "session.moved" && sid) folder.forget(sid);
        const info = sid && sid !== "global" ? await folder.of(sid) : undefined;
        if (ev?.type === "session.deleted" && sid) folder.forget(sid);
        replies?.onEvent(ev, info);
        // Each folder's instance gets the events of all folders: one of them reports a session.
        if (info && !info.isHere) continue;
        forwardV2Event(ctx, base, ev);
      } catch {}
    }
  })().catch(() => {});
  if (typeof ctx.tool?.hook === "function") {
    try {
      await ctx.tool.hook("execute.before", (event) => {
        emitToHerdall("tool.execute.before", {
          event_type: "tool.execute.before",
          session_id: event?.sessionID,
          call_id: event?.id,
          tool: event?.tool,
          args: event?.input,
          ...base,
        });
      });
      await ctx.tool.hook("execute.after", (event) => {
        emitToHerdall("tool.execute.after", {
          event_type: "tool.execute.after",
          session_id: event?.sessionID,
          call_id: event?.id,
          tool: event?.tool,
          args: event?.input,
          error: event?.status === "error" ? String(event?.error?.message || "tool error") : undefined,
          ...base,
        });
      });
    } catch {}
  }
  return () => {
    ac.abort();
    replies?.dispose();
  };
};
"#;

/// How `herdall.js`'s V1 half answers OpenCode with the phone's decision. OpenCode 1.19.6 hands
/// `server()` the v1 SDK `OpencodeClient` (`packages/opencode/src/plugin/index.ts:146`), which has
/// no `permission` or `question` namespace, so a call through those silently did nothing (spike
/// 0.6). A client that has them (the v2 SDK shape) is still preferred; otherwise a permission goes
/// through the generated `postSessionIdPermissionsPermissionId` (verified live on 1.19.6; that
/// route takes no message, so a Deny reason is not shown), and a question through the raw hey-api
/// client the SDK keeps in `_client`, on the server's `POST /question/:requestID/reply|reject`
/// (`server/routes/instance/httpapi/groups/question.ts`).
const OPENCODE_V1_REPLY_JS: &str = r#"
function orderedQuestionAnswers(questions, answers) {
  const qs = Array.isArray(questions) ? questions : [];
  if (qs.length === 0) return Object.values(answers).map((v) => [String(v)]);
  return qs.map((q) => {
    const ans = answers[q.question] ?? answers[q.header] ?? "";
    return ans ? String(ans).split(",").map((s) => s.trim()).filter(Boolean) : [];
  });
}

async function replyV1Permission(client, sessionID, requestID, reply) {
  const response = reply.decision === "allow" ? "once" : "reject";
  if (typeof client.permission?.reply === "function") {
    await client.permission.reply({ requestID, reply: response, message: reply.reason || undefined });
  } else if (sessionID && typeof client.postSessionIdPermissionsPermissionId === "function") {
    await client.postSessionIdPermissionsPermissionId({
      path: { id: sessionID, permissionID: requestID },
      body: { response },
    });
  }
}

async function replyV1Question(client, requestID, questions, reply) {
  const raw = typeof client._client?.post === "function" ? client._client : undefined;
  if (reply.decision === "allow" && reply.answers) {
    const answers = orderedQuestionAnswers(questions, reply.answers);
    if (typeof client.question?.reply === "function") {
      await client.question.reply({ requestID, answers });
    } else if (raw) {
      await raw.post({
        url: "/question/{requestID}/reply",
        path: { requestID },
        body: { answers },
        headers: { "Content-Type": "application/json" },
      });
    }
  } else if (reply.decision === "deny") {
    if (typeof client.question?.reject === "function") {
      await client.question.reject({ requestID });
    } else if (raw) {
      await raw.post({ url: "/question/{requestID}/reject", path: { requestID } });
    }
  }
}
"#;

fn build_opencode_plugin(
    bin: &Path,
    active_gate: bool,
    active_steering: bool,
    active_reply: bool,
) -> Result<String> {
    let bin_json = serde_json::to_string(&bin.to_string_lossy())?;
    let active_flag = if active_gate { "true" } else { "false" };
    let steering_flag = if active_steering { "true" } else { "false" };
    let reply_section = reply_plugins::opencode_section();
    Ok(format!(
        r#"// Managed by Herdall — telemetry observer & opt-in SDK permission/question/steering bridge
import {{ spawn }} from "node:child_process";

const HERDALL_BIN = {bin_json};
const HERDALL_GATE_ACTIVE = {active_flag};
const HERDALL_STEERING_ACTIVE = {steering_flag};
const HERDALL_REPLY_ACTIVE = {active_reply};
const HERDALL_V1_FLAG = Symbol.for("herdall.opencode.v1");
const USAGE_THROTTLE_MS = 3000;
const lastUsageEmit = new Map();
const lastTitles = new Map();
const DEFAULT_TITLE_RE = /^(New session - |Child session - )\d{{4}}-\d{{2}}-\d{{2}}T\d{{2}}:\d{{2}}:\d{{2}}\.\d{{3}}Z$/;
const FORWARDED_EVENTS = new Set([
  "session.created",
  "session.idle",
  "session.error",
  "session.deleted",
  "session.status",
  "permission.asked",
  "permission.updated",
  "permission.replied",
  "question.asked",
  "question.replied",
  "question.rejected",
]);

function emitToHerdall(eventName, payload) {{
  try {{
    const child = spawn(HERDALL_BIN, ["emit", "--agent", "opencode", "--event", eventName], {{
      stdio: ["pipe", "ignore", "ignore"],
    }});
    child.on("error", () => {{}});
    if (child.stdin) {{
      child.stdin.on("error", () => {{}});
      child.stdin.end(JSON.stringify(payload));
    }}
  }} catch {{}}
}}

function requestHerdallGate(eventName, payload) {{
  return new Promise((resolve) => {{
    try {{
      const child = spawn(HERDALL_BIN, ["gate", "--agent", "opencode", "--event", eventName], {{
        stdio: ["pipe", "pipe", "ignore"],
      }});
      let out = "";
      child.stdout?.on("data", (chunk) => {{ out += String(chunk); }});
      child.on("error", () => resolve(null));
      child.on("close", () => {{
        const trimmed = out.trim();
        if (!trimmed) return resolve(null);
        try {{
          resolve(JSON.parse(trimmed));
        }} catch {{
          resolve(null);
        }}
      }});
      if (child.stdin) {{
        child.stdin.on("error", () => {{}});
        child.stdin.end(JSON.stringify(payload));
      }}
    }} catch {{
      resolve(null);
    }}
  }});
}}

function requestHerdallSteering(sessionID) {{
  return new Promise((resolve) => {{
    if (!HERDALL_STEERING_ACTIVE || !sessionID) return resolve(null);
    try {{
      const child = spawn(HERDALL_BIN, ["emit", "--agent", "opencode", "--event", "SteeringPoll"], {{
        stdio: ["pipe", "pipe", "ignore"],
      }});
      let out = "";
      child.stdout?.on("data", (chunk) => {{ out += String(chunk); }});
      child.on("error", () => resolve(null));
      child.on("close", () => {{
        const trimmed = out.trim();
        if (!trimmed) return resolve(null);
        try {{
          resolve(JSON.parse(trimmed));
        }} catch {{
          resolve(null);
        }}
      }});
      if (child.stdin) {{
        child.stdin.on("error", () => {{}});
        child.stdin.end(JSON.stringify({{ session_id: sessionID }}));
      }}
    }} catch {{
      resolve(null);
    }}
  }});
}}

async function applySteeringIfQueued(client, sessionID) {{
  if (!HERDALL_STEERING_ACTIVE || !client || !sessionID) return;
  const reply = await requestHerdallSteering(sessionID);
  if (!reply || !reply.herdall_opencode_action) return;
  try {{
    if (reply.herdall_opencode_action === "abort" && client.session?.abort) {{
      await client.session.abort({{ path: {{ id: sessionID }} }});
    }} else if (reply.herdall_opencode_action === "prompt_async" && reply.text && client.session?.promptAsync) {{
      await promptV1(client, sessionID, reply.text);
    }}
  }} catch {{}}
}}

{OPENCODE_V1_REPLY_JS}
{reply_section}
export const HerdallPlugin = async ({{ client, directory, worktree }}) => {{
  // OpenCode V1 also hosts an early V2 core that calls `setup()`; this flag makes it a no-op.
  globalThis[HERDALL_V1_FLAG] = true;
  const baseCwd = directory || worktree || "";
  const replies = HERDALL_REPLY_ACTIVE ? replyHooksV1(client) : undefined;
  return {{
    dispose: async () => replies?.dispose(),
    event: async ({{ event }}) => {{
      if (!event) return;
      try {{ replies?.onEvent(event); }} catch {{}}
      if (event.type === "session.deleted") {{
        const delId = event.properties?.info?.id || event.properties?.sessionID || "";
        if (delId) {{
          lastUsageEmit.delete(delId);
          lastTitles.delete(delId);
        }}
      }}
      // Published on every touch with the whole session info: forward only a changed root
      // title, reduced to ids and the title (`herdall emit` redacts it).
      if (event.type === "session.updated") {{
        const info = event.properties?.info;
        const sid = info?.id || event.properties?.sessionID || "";
        const title = typeof info?.title === "string" ? info.title : "";
        if (!sid || !title || info?.parentID || DEFAULT_TITLE_RE.test(title)) return;
        if (lastTitles.get(sid) === title) return;
        lastTitles.set(sid, title);
        emitToHerdall("session.updated", {{
          event_type: "session.updated",
          properties: {{ sessionID: sid, info: {{ id: sid, title }} }},
          cwd: baseCwd,
          worktree: worktree || baseCwd,
        }});
        return;
      }}
      if (event.type === "message.updated") {{
        const info = event.properties?.info;
        if (!info || info.role !== "assistant") return;
        const tokens = info.tokens;
        const totalIn = Number(tokens?.input || 0) + Number(tokens?.cache?.read || 0) + Number(tokens?.cache?.write || 0);
        const cost = Number(info.cost || 0);
        if (totalIn <= 0 && cost <= 0) return;
        const sid = info.sessionID || "";
        const now = Date.now();
        const isFinal = Boolean(info.time?.completed || info.finish);
        const prev = lastUsageEmit.get(sid) || 0;
        if (!isFinal && now - prev < USAGE_THROTTLE_MS) return;
        lastUsageEmit.set(sid, now);
        emitToHerdall("message.updated", {{
          event_type: "message.updated",
          session_id: sid,
          modelID: info.modelID,
          tokens: {{
            input: tokens?.input,
            output: tokens?.output,
            cache: {{
              read: tokens?.cache?.read,
              write: tokens?.cache?.write,
            }},
          }},
          cost: info.cost,
          cwd: baseCwd,
          worktree: worktree || baseCwd,
        }});
        return;
      }}
      if (!FORWARDED_EVENTS.has(event.type)) return;
      const body = {{
        event_type: event.type,
        properties: event.properties ?? {{}},
        cwd: baseCwd,
        worktree: worktree || baseCwd,
      }};
      if (HERDALL_GATE_ACTIVE && client && (event.type === "permission.asked" || event.type === "question.asked")) {{
        const requestID = event.properties?.id || event.properties?.requestID;
        if (requestID) {{
          void requestHerdallGate(event.type, body).then(async (reply) => {{
            if (!reply || !reply.decision || reply.decision === "defer") return;
            try {{
              if (event.type === "permission.asked") {{
                await replyV1Permission(client, event.properties?.sessionID, requestID, reply);
              }} else if (event.type === "question.asked") {{
                await replyV1Question(client, requestID, event.properties?.questions, reply);
              }}
            }} catch {{}}
          }});
          return;
        }}
      }}
      emitToHerdall(event.type, body);
      if (HERDALL_STEERING_ACTIVE && event.type === "session.idle") {{
        const sid = event.properties?.sessionID || event.properties?.info?.id;
        if (sid) void applySteeringIfQueued(client, sid);
      }}
    }},
    "tool.execute.before": async (input, output) => {{
      emitToHerdall("tool.execute.before", {{
        event_type: "tool.execute.before",
        session_id: input?.sessionID,
        call_id: input?.callID,
        tool: input?.tool,
        args: output?.args,
        cwd: baseCwd,
        worktree: worktree || baseCwd,
      }});
      if (HERDALL_STEERING_ACTIVE && input?.sessionID) {{
        void applySteeringIfQueued(client, input.sessionID);
      }}
    }},
    // OpenCode V1 passes the call's `args` again on `after` (every `tool.execute.after` trigger
    // in 1.19.6); they are the same args `before` forwards, and the engine reads an edit's
    // line delta and target from the finished tool. Never `output.output` or `metadata`.
    "tool.execute.after": async (input, output) => {{
      emitToHerdall("tool.execute.after", {{
        event_type: "tool.execute.after",
        session_id: input?.sessionID,
        call_id: input?.callID,
        tool: input?.tool,
        args: input?.args,
        title: output?.title,
        error: output?.error,
        cwd: baseCwd,
        worktree: worktree || baseCwd,
      }});
      if (HERDALL_STEERING_ACTIVE && input?.sessionID) {{
        void applySteeringIfQueued(client, input.sessionID);
      }}
    }},
  }};
}};

{OPENCODE_V2_SETUP_JS}
// One file for both plugin hosts: V1 loads `server`, V2 loads `{{ id, setup }}`.
export default {{ id: "herdall", server: HerdallPlugin, setup: herdallSetupV2 }};
"#
    ))
}

/// Cline is passive (`gate::is_passive_only_agent`): every managed script is an `emit`.
fn build_cline_hook_script(bin: &Path, event: &str) -> String {
    let cmd = emit_cmd(bin, AgentKind::Cline, event);
    format!("#!/usr/bin/env sh\n{CLINE_MANAGED_MARKER}\nexec {cmd}\n")
}

fn is_cline_managed_script(path: &Path) -> bool {
    fs::read_to_string(path)
        .map(|s| s.contains(CLINE_MANAGED_MARKER))
        .unwrap_or(false)
}

fn has_any_cline_managed_script(dir: &Path) -> bool {
    CLINE_EVENTS
        .iter()
        .any(|ev| is_cline_managed_script(&dir.join(ev)))
}

fn install_cline_hooks_in_dir(dir: &Path, bin: &Path, dry_run: bool) -> Result<(bool, usize)> {
    if !dry_run {
        fs::create_dir_all(dir)
            .with_context(|| format!("failed to create Cline hooks dir {}", dir.display()))?;
    }
    let mut any_changed = false;
    let mut skipped_user = 0usize;
    for &event in CLINE_EVENTS {
        let path = dir.join(event);
        let desired = build_cline_hook_script(bin, event);
        if path.exists() {
            let existing = fs::read_to_string(&path).unwrap_or_default();
            if !existing.contains(CLINE_MANAGED_MARKER) {
                skipped_user += 1;
                continue;
            }
            if existing == desired {
                continue;
            }
        }
        any_changed = true;
        if !dry_run {
            HerdallPaths::atomic_write(&path, desired.as_bytes(), Some(0o755))?;
        }
    }
    Ok((any_changed, skipped_user))
}

fn uninstall_cline_hooks_in_dir(dir: &Path, dry_run: bool) -> Result<bool> {
    remove_cline_managed_scripts(dir, CLINE_EVENTS, dry_run)
}

fn remove_cline_managed_scripts(dir: &Path, events: &[&str], dry_run: bool) -> Result<bool> {
    let mut any_changed = false;
    for &event in events {
        let path = dir.join(event);
        if path.exists() && is_cline_managed_script(&path) {
            any_changed = true;
            if !dry_run {
                fs::remove_file(&path)?;
            }
        }
    }
    Ok(any_changed)
}

/// Marker left in `~/.cline/hooks` when Herdall's set lives in `~/Documents/Cline/Hooks`, so
/// detection (which never reads TCC-protected `~/Documents`) still reports Cline as installed and
/// daemon-internal refreshes do not recreate a second set. Cline ignores it: the SDK only runs
/// files named after a hook event (`hook-file-config.ts` `toHookConfigFileName`).
const CLINE_DOCUMENTS_MARKER: &str = ".herdall-hooks-in-documents";

fn cline_documents_marker(home: &Path) -> PathBuf {
    cline_cli_hooks_dir(home).join(CLINE_DOCUMENTS_MARKER)
}

/// What a stat of `~/Documents/Cline` says. `Path::exists()` folds every error into `false`, but
/// a process without the macOS Documents TCC grant (the launchd daemon serving a Mac-app sync)
/// gets `EPERM` for a folder that is there, so only `NotFound` may be read as "no VS Code Cline".
enum ClineDocumentsState {
    Missing,
    Present,
    Unverifiable(String),
}

fn cline_documents_state(path: &Path) -> ClineDocumentsState {
    match fs::metadata(path) {
        Ok(_) => ClineDocumentsState::Present,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => ClineDocumentsState::Missing,
        Err(err) => ClineDocumentsState::Unverifiable(err.to_string()),
    }
}

fn remove_cline_documents_marker(home: &Path, dry_run: bool) -> Result<bool> {
    let marker = cline_documents_marker(home);
    if !marker.exists() {
        return Ok(false);
    }
    if !dry_run {
        fs::remove_file(&marker)?;
    }
    Ok(true)
}

/// Installs Herdall's Cline scripts into exactly one folder per event. The Cline CLI scans both
/// `~/Documents/Cline/Hooks` and `~/.cline/hooks` (deduped by path only, so a script in both runs
/// twice); VS Code reads only `~/Documents/Cline/Hooks`. Documents wins when VS Code Cline is
/// present and this entry point may write there. A `~/.cline/hooks` script is removed only after
/// the Documents install returned `Ok` and that event's managed script is confirmed present in
/// Documents; otherwise the `~/.cline/hooks` set is kept or installed, so the user never ends up
/// with no Herdall hooks.
fn install_cline_hooks(opts: &HookActionOptions, reports: &mut Vec<HookActionReport>) -> Result<()> {
    let home = &opts.home_dir;
    let cli_dir = cline_cli_hooks_dir(home);
    let docs_dir = cline_docs_hooks_dir(home);
    let marker = cline_documents_marker(home);

    let mut fallback_reason: Option<String> = None;
    let docs_state = if opts.may_write_documents {
        cline_documents_state(&home.join("Documents/Cline"))
    } else {
        ClineDocumentsState::Unverifiable("this refresh may not read ~/Documents".into())
    };
    if let ClineDocumentsState::Unverifiable(reason) = &docs_state {
        if marker.exists() {
            // Refresh only the managed ~/.cline/hooks scripts kept for user-owned Documents events.
            let mut changed = false;
            for &event in CLINE_EVENTS {
                let path = cli_dir.join(event);
                if !is_cline_managed_script(&path) {
                    continue;
                }
                let desired = build_cline_hook_script(&opts.binary_path, event);
                if fs::read_to_string(&path).ok().as_deref() == Some(desired.as_str()) {
                    continue;
                }
                changed = true;
                if !opts.dry_run {
                    HerdallPaths::atomic_write(&path, desired.as_bytes(), Some(0o755))?;
                }
            }
            // A marker means Herdall's set lives in Documents: never recreate the full
            // ~/.cline/hooks set next to it (the Cline CLI would run both).
            let note = if opts.may_write_documents {
                format!(
                    "kept the ~/Documents/Cline/Hooks install: ~/Documents/Cline could not be checked ({reason}); grant Herdall Documents access or run `herdall install-hooks` from Terminal"
                )
            } else {
                "skipped ~/Documents/Cline/Hooks: only `herdall install-hooks` or the Mac app updates it".into()
            };
            reports.push(HookActionReport {
                agent: AgentKind::Cline,
                config_path: docs_dir,
                changed,
                note,
            });
            return Ok(());
        }
        if opts.may_write_documents {
            fallback_reason = Some(format!(
                "~/Documents/Cline could not be checked ({reason}), so VS Code Cline may not see them"
            ));
        }
    } else if matches!(docs_state, ClineDocumentsState::Present) {
        match install_cline_hooks_in_dir(&docs_dir, &opts.binary_path, opts.dry_run) {
            Ok((docs_changed, docs_skipped)) => {
                let confirmed: Vec<&str> = CLINE_EVENTS
                    .iter()
                    .copied()
                    .filter(|ev| opts.dry_run || is_cline_managed_script(&docs_dir.join(ev)))
                    .collect();
                let docs_note = if docs_skipped > 0 {
                    format!(
                        "installed managed Cline hook scripts in ~/Documents/Cline/Hooks (preserved {docs_skipped} custom user hook(s))"
                    )
                } else if docs_changed {
                    "installed managed Cline hook scripts in ~/Documents/Cline/Hooks".to_string()
                } else {
                    "already up to date".to_string()
                };
                reports.push(HookActionReport {
                    agent: AgentKind::Cline,
                    config_path: docs_dir.clone(),
                    changed: docs_changed,
                    note: docs_note,
                });
                // Events the user owns in Documents keep Herdall's ~/.cline/hooks script.
                let missing: Vec<&str> = CLINE_EVENTS
                    .iter()
                    .copied()
                    .filter(|ev| !confirmed.contains(ev))
                    .collect();
                let removed = remove_cline_managed_scripts(&cli_dir, &confirmed, opts.dry_run)?;
                let mut cli_changed = removed;
                if !missing.is_empty() {
                    let mut keep_changed = false;
                    for &event in &missing {
                        let path = cli_dir.join(event);
                        let desired = build_cline_hook_script(&opts.binary_path, event);
                        let existing = fs::read_to_string(&path).ok();
                        if existing.as_deref().is_some_and(|e| !e.contains(CLINE_MANAGED_MARKER)) {
                            continue;
                        }
                        if existing.as_deref() == Some(desired.as_str()) {
                            continue;
                        }
                        keep_changed = true;
                        if !opts.dry_run {
                            fs::create_dir_all(&cli_dir).with_context(|| {
                                format!("failed to create Cline hooks dir {}", cli_dir.display())
                            })?;
                            HerdallPaths::atomic_write(&path, desired.as_bytes(), Some(0o755))?;
                        }
                    }
                    cli_changed |= keep_changed;
                }
                if !marker.exists() {
                    cli_changed = true;
                    if !opts.dry_run {
                        fs::create_dir_all(&cli_dir).with_context(|| {
                            format!("failed to create Cline hooks dir {}", cli_dir.display())
                        })?;
                        HerdallPaths::atomic_write(
                            &marker,
                            b"Herdall's Cline hooks are installed in ~/Documents/Cline/Hooks.\n",
                            Some(0o644),
                        )?;
                    }
                }
                if removed || (cli_changed && !missing.is_empty()) {
                    let note = if missing.is_empty() {
                        "removed the duplicate managed set (now in ~/Documents/Cline/Hooks)".to_string()
                    } else {
                        format!(
                            "kept managed script(s) for {} (a custom hook owns them in ~/Documents/Cline/Hooks)",
                            missing.join(", ")
                        )
                    };
                    reports.push(HookActionReport {
                        agent: AgentKind::Cline,
                        config_path: cli_dir,
                        changed: true,
                        note,
                    });
                }
                return Ok(());
            }
            Err(err) => {
                // Leave no partial Documents set behind; ~/.cline/hooks keeps the full set.
                if !opts.dry_run {
                    let _ = uninstall_cline_hooks_in_dir(&docs_dir, false);
                }
                fallback_reason = Some(format!("~/Documents/Cline/Hooks not writable: {err:#}"));
            }
        }
    }

    let (changed, skipped) =
        install_cline_hooks_in_dir(&cli_dir, &opts.binary_path, opts.dry_run)?;
    let marker_removed = remove_cline_documents_marker(home, opts.dry_run)?;
    let changed = changed || marker_removed;
    let mut note = if skipped > 0 {
        format!("installed managed Cline hook scripts (preserved {skipped} custom user hook(s))")
    } else if changed {
        "installed managed Cline hook scripts in ~/.cline/hooks".to_string()
    } else {
        "already up to date".to_string()
    };
    if let Some(reason) = fallback_reason {
        note = format!("{note}; kept in ~/.cline/hooks because {reason}");
    }
    reports.push(HookActionReport {
        agent: AgentKind::Cline,
        config_path: cli_dir,
        changed,
        note,
    });
    Ok(())
}

fn has_grouped_herdall_hook(path: &Path, agent: AgentKind) -> bool {
    read_json_object_or_empty(path)
        .ok()
        .and_then(|m| m.get("hooks").cloned())
        .and_then(|v| v.as_object().cloned())
        .map(|hooks| {
            hooks.values().any(|arr| {
                arr.as_array().is_some_and(|groups| {
                    groups.iter().any(|g| {
                        g.get("hooks")
                            .and_then(Value::as_array)
                            .is_some_and(|hs| hs.iter().any(|h| is_herdall_agent_handler(h, agent)))
                    })
                })
            })
        })
        .unwrap_or(false)
}

fn build_antigravity_entry(bin: &Path, _gate_cfg: &crate::gate::GateConfig) -> Value {
    // Antigravity CLI has no PermissionRequest hook (only PreToolUse) and v1.5.7+ forbids
    // PreToolUse hooks from auto-approving sandbox-escape / strict out-of-workspace prompts.
    // Always install passive PreToolUse (`*`, returning neutral pass-through `{"decision":"allow"}`)
    // so Herdall tracks in-flight tools and enriches native terminal approval cards without
    // intercepting or blocking Auto-mode tool calls.
    let pre_tool_entries = vec![json!({
        "matcher": "*",
        "hooks": [{
            "type": "command",
            "command": emit_cmd(bin, AgentKind::Antigravity, "PreToolUse"),
            "timeout": 5
        }]
    })];
    json!({
        "enabled": true,
        "SessionStart": [{
            "type": "command",
            "command": emit_cmd(bin, AgentKind::Antigravity, "SessionStart"),
            "timeout": 5
        }],
        "PreInvocation": [{
            "type": "command",
            "command": emit_cmd(bin, AgentKind::Antigravity, "PreInvocation"),
            "timeout": 5
        }],
        "PreToolUse": pre_tool_entries,
        "PostToolUse": [{
            "matcher": "*",
            "hooks": [{
                "type": "command",
                "command": emit_cmd(bin, AgentKind::Antigravity, "PostToolUse"),
                "timeout": 5
            }]
        }],
        "PostInvocation": [{
            "type": "command",
            "command": emit_cmd(bin, AgentKind::Antigravity, "PostInvocation"),
            "timeout": 5
        }],
        "Stop": [{
            "type": "command",
            "command": emit_cmd(bin, AgentKind::Antigravity, "Stop"),
            "timeout": 5
        }]
    })
}

fn strip_herdall_claude_handlers(arr: &mut Vec<Value>) -> bool {
    strip_herdall_grouped_handlers(arr, AgentKind::Claude)
}

/// Nested Grok Build schema (`~/.grok/hooks/herdall.json`) with NO top-level `"name"`.
///
/// Every event gets one unmatched passive emit group. With the Grok gate on, `PreToolUse` also
/// gets the gate group, matched to `GROK_TUI_GATE_MATCHER`, after it: Grok runs a group only when
/// its matcher matches, so the passive group is what keeps reads, search and delegation visible
/// (as Gemini's `*` BeforeTool group does). Grok runs `PreToolUse` hooks in order and a deny
/// wins (`xai-grok-hooks` `dispatch_sequential_gate`), so the passive `{}` never weakens a phone
/// Deny; a gated call reaches the engine twice with one `toolUseId` (one active tool).
fn build_grok_doc(bin: &Path, gate_cfg: &crate::gate::GateConfig) -> Value {
    let mut hooks_map = Map::new();
    let grok_gate = gate_cfg.is_agent_enabled(AgentKind::Grok);
    for event in GROK_EVENTS {
        let mut groups = vec![json!({
            "hooks": [{
                "type": "command",
                "command": emit_cmd(bin, AgentKind::Grok, event),
                "timeout": 5
            }]
        })];
        if grok_gate && *event == "PreToolUse" {
            groups.push(json!({
                "matcher": GROK_TUI_GATE_MATCHER,
                "hooks": [{
                    "type": "command",
                    "command": gate_cmd(bin, AgentKind::Grok, event),
                    "timeout": gate_cfg.hook_timeout_sec()
                }]
            }));
        }
        hooks_map.insert((*event).to_string(), Value::Array(groups));
    }
    json!({
        "hooks": hooks_map
    })
}

pub fn install_hooks(opts: &HookActionOptions) -> Result<Vec<HookActionReport>> {
    if !opts.dry_run {
        opts.herdall_paths.ensure_dirs()?;
    }
    let mut reports = Vec::new();

    let gate_cfg = crate::gate::load_gate_config(&opts.herdall_paths);

    for &agent in &opts.agents {
        match agent {
            AgentKind::Antigravity => {
                let path = antigravity_config_path(&opts.home_dir);
                let mut root = read_json_object_or_empty(&path)?;
                root.insert("herdall".into(), build_antigravity_entry(&opts.binary_path, &gate_cfg));
                let mut bytes = serde_json::to_vec_pretty(&Value::Object(root))?;
                bytes.push(b'\n');
                let changed = write_if_changed(
                    &path,
                    &bytes,
                    &opts.herdall_paths.backups_dir(),
                    Some("antigravity-hooks.json"),
                    opts.dry_run,
                )?;
                reports.push(HookActionReport {
                    agent,
                    config_path: path,
                    changed,
                    note: if changed {
                        "installed passive herdall hook group (PreToolUse + PostToolUse + lifecycle)"
                    } else {
                        "already up to date"
                    }
                    .into(),
                });

                // Non-destructive Antigravity CLI `statusLine` telemetry & live approval wrapper
                // (`~/.gemini/antigravity-cli/settings.json`): only installed when Antigravity CLI
                // is present on the host, preserving built-in statusLine via `stack_with_default`
                // or wrapping any existing custom user command verbatim.
                let agy_cli_dir = opts.home_dir.join(".gemini/antigravity-cli");
                let agy_settings_path = antigravity_settings_path(&opts.home_dir);
                if agy_cli_dir.exists()
                    || agy_settings_path.exists()
                    || opts.home_dir.join(".local/bin/agy").is_file()
                {
                    let mut sl_root = read_json_object_or_empty(&agy_settings_path)?;
                    let desired_sl_cmd = statusline_cmd(&opts.binary_path, AgentKind::Antigravity);
                    let sl_backup_path = opts.herdall_paths.antigravity_statusline_backup_path();
                    let mut remove_stale_sl_backup = false;
                    match sl_root.get_mut("statusLine") {
                        None => {
                            sl_root.insert(
                                "statusLine".into(),
                                json!({
                                    "type": "command",
                                    "command": desired_sl_cmd,
                                    "enabled": true,
                                    "stack_with_default": true
                                }),
                            );
                            remove_stale_sl_backup = true;
                        }
                        Some(existing_sl) if existing_sl.is_boolean() => {
                            *existing_sl = json!({
                                "type": "command",
                                "command": desired_sl_cmd,
                                "enabled": true,
                                "stack_with_default": true
                            });
                            remove_stale_sl_backup = true;
                        }
                        Some(existing_sl) => {
                            if let Some(sl_obj) = existing_sl.as_object_mut() {
                                let sl_type = sl_obj.get("type").and_then(Value::as_str);
                                let existing_cmd = sl_obj
                                    .get("command")
                                    .and_then(Value::as_str)
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_string);
                                let is_wrappable = matches!(sl_type, None | Some("") | Some("command"));
                                if is_wrappable {
                                    match existing_cmd {
                                        Some(ref cmd_str)
                                            if !cmd_str.contains(ANTIGRAVITY_STATUSLINE_NEEDLE) =>
                                        {
                                            if !opts.dry_run {
                                                let mut orig_bytes = serde_json::to_vec_pretty(
                                                    &Value::Object(sl_obj.clone()),
                                                )?;
                                                orig_bytes.push(b'\n');
                                                HerdallPaths::atomic_write(
                                                    &sl_backup_path,
                                                    &orig_bytes,
                                                    Some(0o600),
                                                )?;
                                            }
                                            sl_obj.insert("type".into(), Value::String("command".into()));
                                            sl_obj.insert(
                                                "command".into(),
                                                Value::String(desired_sl_cmd),
                                            );
                                        }
                                        Some(_) => {
                                            sl_obj.insert("type".into(), Value::String("command".into()));
                                            sl_obj.insert(
                                                "command".into(),
                                                Value::String(desired_sl_cmd),
                                            );
                                            if !sl_backup_path.is_file() {
                                                sl_obj.insert("enabled".into(), Value::Bool(true));
                                                sl_obj.insert(
                                                    "stack_with_default".into(),
                                                    Value::Bool(true),
                                                );
                                            }
                                        }
                                        None => {
                                            remove_stale_sl_backup = true;
                                            sl_obj.insert("type".into(), Value::String("command".into()));
                                            sl_obj.insert(
                                                "command".into(),
                                                Value::String(desired_sl_cmd),
                                            );
                                            sl_obj.insert("enabled".into(), Value::Bool(true));
                                            sl_obj.insert(
                                                "stack_with_default".into(),
                                                Value::Bool(true),
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }

                    let mut sl_bytes = serde_json::to_vec_pretty(&Value::Object(sl_root))?;
                    sl_bytes.push(b'\n');
                    let sl_changed = write_if_changed(
                        &agy_settings_path,
                        &sl_bytes,
                        &opts.herdall_paths.backups_dir(),
                        Some("antigravity-settings.json"),
                        opts.dry_run,
                    )?;
                    if remove_stale_sl_backup && !opts.dry_run {
                        let _ = fs::remove_file(&sl_backup_path);
                    }
                    reports.push(HookActionReport {
                        agent,
                        config_path: agy_settings_path,
                        changed: sl_changed,
                        note: if sl_changed {
                            "merged passive herdall statusLine telemetry into ~/.gemini/antigravity-cli/settings.json"
                        } else {
                            "already up to date"
                        }
                        .into(),
                    });
                }
            }
            AgentKind::Claude => {
                let path = claude_config_path(&opts.home_dir);
                let mut root = read_json_object_or_empty(&path)?;
                let hooks_val = root
                    .entry("hooks".to_string())
                    .or_insert_with(|| Value::Object(Map::new()));
                let hooks_obj = hooks_val
                    .as_object_mut()
                    .context("expected 'hooks' in ~/.claude/settings.json to be an object")?;

                for event in CLAUDE_MATCHER_EVENTS {
                    let arr = hooks_obj
                        .entry((*event).to_string())
                        .or_insert_with(|| Value::Array(Vec::new()))
                        .as_array_mut()
                        .with_context(|| format!("expected hooks.{event} to be an array"))?;
                    strip_herdall_claude_handlers(arr);
                    let use_gate = gate_cfg.is_agent_enabled(AgentKind::Claude)
                        && *event == "PermissionRequest";
                    let cmd = if use_gate {
                        gate_cmd(&opts.binary_path, AgentKind::Claude, event)
                    } else {
                        emit_cmd(&opts.binary_path, AgentKind::Claude, event)
                    };
                    // Claude's terminal dialog stays live while the gate hook runs, so its gate
                    // hook may outlive the initial window by up to the full renewable lease.
                    let timeout = if use_gate {
                        gate_cfg.lease_hook_timeout_sec()
                    } else {
                        5
                    };
                    arr.push(json!({
                        "matcher": "",
                        "hooks": [{
                            "type": "command",
                            "command": cmd,
                            "timeout": timeout
                        }]
                    }));
                }

                // Opt-in Claude Code `Elicitation` MCP interactive question gate (only wired when gate enabled).
                if let Some(arr) = hooks_obj.get_mut("Elicitation").and_then(Value::as_array_mut) {
                    strip_herdall_claude_handlers(arr);
                    if arr.is_empty() && !gate_cfg.is_agent_enabled(AgentKind::Claude) {
                        hooks_obj.remove("Elicitation");
                    }
                }
                if gate_cfg.is_agent_enabled(AgentKind::Claude) {
                    let arr = hooks_obj
                        .entry("Elicitation".to_string())
                        .or_insert_with(|| Value::Array(Vec::new()))
                        .as_array_mut()
                        .context("expected hooks.Elicitation to be an array")?;
                    arr.push(json!({
                        "matcher": "",
                        "hooks": [{
                            "type": "command",
                            "command": gate_cmd(&opts.binary_path, AgentKind::Claude, "Elicitation"),
                            "timeout": gate_cfg.lease_hook_timeout_sec()
                        }]
                    }));
                }

                // Versioned events are written only for a Claude Code known to accept them: an
                // unknown key silently disables every hook in settings.json on Claude Code <= 2.1.83.
                let claude_version = claude_version::load_stored_version(&opts.herdall_paths);
                for event in CLAUDE_PLAIN_EVENTS {
                    if !claude_version::claude_event_supported(event, claude_version) {
                        let mut remove_key = false;
                        if let Some(arr) = hooks_obj.get_mut(*event).and_then(Value::as_array_mut) {
                            strip_herdall_claude_handlers(arr);
                            remove_key = arr.is_empty();
                        }
                        if remove_key {
                            hooks_obj.remove(*event);
                        }
                        continue;
                    }
                    let arr = hooks_obj
                        .entry((*event).to_string())
                        .or_insert_with(|| Value::Array(Vec::new()))
                        .as_array_mut()
                        .with_context(|| format!("expected hooks.{event} to be an array"))?;
                    strip_herdall_claude_handlers(arr);
                    arr.push(json!({
                        "hooks": [{
                            "type": "command",
                            "command": emit_cmd(&opts.binary_path, AgentKind::Claude, event),
                            "timeout": 5
                        }]
                    }));
                }

                // Non-destructive Claude Code `statusLine` telemetry wrapper:
                // wraps absent or `type == "command"` statusLines while preserving sibling keys
                // and saving any existing user command verbatim for passthrough & restore.
                let desired_sl_cmd = statusline_cmd(&opts.binary_path, AgentKind::Claude);
                let sl_backup_path = opts.herdall_paths.claude_statusline_backup_path();
                let mut remove_stale_sl_backup = false;
                match root.get_mut("statusLine") {
                    None => {
                        root.insert(
                            "statusLine".into(),
                            json!({
                                "type": "command",
                                "command": desired_sl_cmd
                            }),
                        );
                        remove_stale_sl_backup = true;
                    }
                    Some(existing_sl) => {
                        if let Some(sl_obj) = existing_sl.as_object_mut() {
                            let sl_type = sl_obj.get("type").and_then(Value::as_str);
                            let existing_cmd = sl_obj
                                .get("command")
                                .and_then(Value::as_str)
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(str::to_string);
                            let is_wrappable = match sl_type {
                                Some("command") => true,
                                None => existing_cmd.is_some(),
                                Some(_) => false,
                            };
                            if is_wrappable {
                                if let Some(ref cmd_str) = existing_cmd {
                                    if !cmd_str.contains(CLAUDE_STATUSLINE_NEEDLE) && !opts.dry_run {
                                        let mut orig_bytes =
                                            serde_json::to_vec_pretty(&Value::Object(sl_obj.clone()))?;
                                        orig_bytes.push(b'\n');
                                        HerdallPaths::atomic_write(
                                            &sl_backup_path,
                                            &orig_bytes,
                                            Some(0o600),
                                        )?;
                                    }
                                }
                                sl_obj.insert("type".into(), Value::String("command".into()));
                                sl_obj.insert("command".into(), Value::String(desired_sl_cmd));
                            }
                        }
                    }
                }

                let mut bytes = serde_json::to_vec_pretty(&Value::Object(root))?;
                bytes.push(b'\n');
                let changed = write_if_changed(
                    &path,
                    &bytes,
                    &opts.herdall_paths.backups_dir(),
                    Some("claude-settings.json"),
                    opts.dry_run,
                )?;
                if remove_stale_sl_backup && !opts.dry_run {
                    let _ = fs::remove_file(&sl_backup_path);
                }
                reports.push(HookActionReport {
                    agent,
                    config_path: path,
                    changed,
                    note: if changed {
                        "merged passive herdall hooks & statusLine telemetry into ~/.claude/settings.json"
                    } else {
                        "already up to date"
                    }
                    .into(),
                });
            }
            AgentKind::Grok => {
                // 1. Grok Build Desktop / Cursor (~/.cursor/hooks.json — version 1, camelCase)
                let cursor_path = cursor_config_path(&opts.home_dir);
                let mut root = read_json_object_or_empty(&cursor_path)?;
                match root.get("version") {
                    None => {
                        root.insert("version".into(), Value::from(1));
                    }
                    Some(v) if v.as_u64().is_some_and(|n| n >= 1) => {}
                    Some(_) => {
                        bail!(
                            "expected positive integer 'version' in {}",
                            cursor_path.display()
                        );
                    }
                }
                let hooks_val = root
                    .entry("hooks".to_string())
                    .or_insert_with(|| Value::Object(Map::new()));
                let hooks_obj = hooks_val.as_object_mut().with_context(|| {
                    format!("expected 'hooks' to be an object in {}", cursor_path.display())
                })?;

                for event in GROK_DESKTOP_EVENTS {
                    let arr = hooks_obj
                        .entry((*event).to_string())
                        .or_insert_with(|| Value::Array(Vec::new()))
                        .as_array_mut()
                        .with_context(|| {
                            format!("expected hooks.{event} to be an array in {}", cursor_path.display())
                        })?;
                    arr.retain(|h| !is_herdall_grok_handler(h));
                    arr.push(json!({
                        "command": emit_cmd(&opts.binary_path, AgentKind::Grok, event),
                        "timeout": 5,
                        "failClosed": false
                    }));
                }
                // Opt-in Cursor / Grok Desktop high-risk gate hooks (`beforeShellExecution`, `beforeMCPExecution`).
                let grok_gate = gate_cfg.is_agent_enabled(AgentKind::Grok);
                for gate_ev in ["beforeShellExecution", "beforeMCPExecution"] {
                    if let Some(arr) = hooks_obj.get_mut(gate_ev).and_then(Value::as_array_mut) {
                        arr.retain(|h| !is_herdall_grok_handler(h));
                        if arr.is_empty() && !grok_gate {
                            hooks_obj.remove(gate_ev);
                        }
                    }
                    if grok_gate {
                        let arr = hooks_obj
                            .entry(gate_ev.to_string())
                            .or_insert_with(|| Value::Array(Vec::new()))
                            .as_array_mut()
                            .with_context(|| {
                                format!("expected hooks.{gate_ev} to be an array in {}", cursor_path.display())
                            })?;
                        arr.push(json!({
                            "command": gate_cmd(&opts.binary_path, AgentKind::Grok, gate_ev),
                            "timeout": gate_cfg.hook_timeout_sec(),
                            "failClosed": false
                        }));
                    }
                }

                let mut cursor_bytes = serde_json::to_vec_pretty(&Value::Object(root))?;
                cursor_bytes.push(b'\n');
                let cursor_changed = write_if_changed(
                    &cursor_path,
                    &cursor_bytes,
                    &opts.herdall_paths.backups_dir(),
                    Some("cursor-hooks.json"),
                    opts.dry_run,
                )?;
                reports.push(HookActionReport {
                    agent,
                    config_path: cursor_path,
                    changed: cursor_changed,
                    note: if cursor_changed {
                        "merged passive herdall hooks into ~/.cursor/hooks.json (Grok Build Desktop / Cursor)"
                    } else {
                        "already up to date"
                    }
                    .into(),
                });

                // 2. Grok CLI / TUI (~/.grok/hooks/herdall.json — nested drop-in)
                let path = grok_config_path(&opts.home_dir);
                let doc = build_grok_doc(&opts.binary_path, &gate_cfg);
                let mut bytes = serde_json::to_vec_pretty(&doc)?;
                bytes.push(b'\n');
                let changed = write_if_changed(
                    &path,
                    &bytes,
                    &opts.herdall_paths.backups_dir(),
                    None,
                    opts.dry_run,
                )?;
                reports.push(HookActionReport {
                    agent,
                    config_path: path,
                    changed,
                    note: if changed {
                        "wrote nested drop-in hook file ~/.grok/hooks/herdall.json"
                    } else {
                        "already up to date"
                    }
                    .into(),
                });
            }
            AgentKind::Codex => {
                let path = codex_config_path(&opts.home_dir);
                let mut root = read_json_object_or_empty(&path)?;
                let hooks_val = root
                    .entry("hooks".to_string())
                    .or_insert_with(|| Value::Object(Map::new()));
                let hooks_obj = hooks_val
                    .as_object_mut()
                    .context("expected 'hooks' in ~/.codex/hooks.json to be an object")?;

                for event in CODEX_MATCHER_EVENTS {
                    let arr = hooks_obj
                        .entry((*event).to_string())
                        .or_insert_with(|| Value::Array(Vec::new()))
                        .as_array_mut()
                        .with_context(|| format!("expected hooks.{event} to be an array"))?;
                    let use_gate = gate_cfg.is_agent_enabled(AgentKind::Codex)
                        && *event == "PermissionRequest";
                    let cmd = if use_gate {
                        gate_cmd(&opts.binary_path, AgentKind::Codex, event)
                    } else {
                        emit_cmd(&opts.binary_path, AgentKind::Codex, event)
                    };
                    // The gate rides the renewable lease: Codex has no clamp on the
                    // PermissionRequest timeout and kills the hook on Esc. The initial window is
                    // still the configured one; only "More time" extends it.
                    let handler = if use_gate {
                        json!({
                            "type": "command",
                            "command": cmd,
                            "timeout": gate_cfg.lease_hook_timeout_sec(),
                            "statusMessage": codex_hooks::CODEX_GATE_STATUS_MESSAGE
                        })
                    } else {
                        json!({
                            "type": "command",
                            "command": cmd,
                            "timeout": 5
                        })
                    };
                    upsert_codex_herdall_group(
                        arr,
                        json!({
                            "matcher": "",
                            "hooks": [handler]
                        }),
                    );
                }

                for event in CODEX_PLAIN_EVENTS {
                    let arr = hooks_obj
                        .entry((*event).to_string())
                        .or_insert_with(|| Value::Array(Vec::new()))
                        .as_array_mut()
                        .with_context(|| format!("expected hooks.{event} to be an array"))?;
                    upsert_codex_herdall_group(
                        arr,
                        json!({
                            "hooks": [{
                                "type": "command",
                                "command": emit_cmd(&opts.binary_path, AgentKind::Codex, event),
                                "timeout": codex_plain_event_timeout_sec(event)
                            }]
                        }),
                    );
                }

                let mut bytes = serde_json::to_vec_pretty(&Value::Object(root))?;
                bytes.push(b'\n');
                let changed = write_if_changed(
                    &path,
                    &bytes,
                    &opts.herdall_paths.backups_dir(),
                    Some("codex-hooks.json"),
                    opts.dry_run,
                )?;
                reports.push(HookActionReport {
                    agent,
                    config_path: path,
                    changed,
                    note: if changed {
                        CODEX_RETRUST_NOTICE
                    } else {
                        "already up to date"
                    }
                    .into(),
                });
            }
            AgentKind::Gemini => {
                let path = gemini_config_path(&opts.home_dir);
                let mut root = read_json_object_or_empty(&path)?;
                let hooks_val = root
                    .entry("hooks".to_string())
                    .or_insert_with(|| Value::Object(Map::new()));
                let hooks_obj = hooks_val
                    .as_object_mut()
                    .context("expected 'hooks' in ~/.gemini/settings.json to be an object")?;

                for event in GEMINI_MATCHER_EVENTS {
                    let arr = hooks_obj
                        .entry((*event).to_string())
                        .or_insert_with(|| Value::Array(Vec::new()))
                        .as_array_mut()
                        .with_context(|| format!("expected hooks.{event} to be an array"))?;
                    strip_herdall_grouped_handlers(arr, AgentKind::Gemini);
                    arr.push(json!({
                        "matcher": "*",
                        "hooks": [{
                            "name": format!("herdall-{}", event.to_ascii_lowercase()),
                            "type": "command",
                            "command": gemini_fail_open(emit_cmd(&opts.binary_path, AgentKind::Gemini, event)),
                            "timeout": 5000
                        }]
                    }));
                    if *event == "BeforeTool" && gate_cfg.is_agent_enabled(AgentKind::Gemini) {
                        // Gemini runs `new RegExp(matcher).test(toolName)` (`hookPlanner.js`):
                        // anchor it, or `run_shell_command_x` would hit the gate too.
                        arr.push(json!({
                            "matcher": GEMINI_GATE_MATCHER,
                            "hooks": [{
                                "name": "herdall-gate-beforetool",
                                "type": "command",
                                "command": gemini_fail_open(gate_cmd(&opts.binary_path, AgentKind::Gemini, event)),
                                "timeout": gate_cfg.hook_timeout_sec().saturating_mul(1000)
                            }]
                        }));
                    }
                }

                for event in GEMINI_PLAIN_EVENTS {
                    let arr = hooks_obj
                        .entry((*event).to_string())
                        .or_insert_with(|| Value::Array(Vec::new()))
                        .as_array_mut()
                        .with_context(|| format!("expected hooks.{event} to be an array"))?;
                    strip_herdall_grouped_handlers(arr, AgentKind::Gemini);
                    arr.push(json!({
                        "hooks": [{
                            "name": format!("herdall-{}", event.to_ascii_lowercase()),
                            "type": "command",
                            "command": gemini_fail_open(emit_cmd(&opts.binary_path, AgentKind::Gemini, event)),
                            "timeout": 5000
                        }]
                    }));
                }

                let mut bytes = serde_json::to_vec_pretty(&Value::Object(root))?;
                bytes.push(b'\n');
                let changed = write_if_changed(
                    &path,
                    &bytes,
                    &opts.herdall_paths.backups_dir(),
                    Some("gemini-settings.json"),
                    opts.dry_run,
                )?;
                reports.push(HookActionReport {
                    agent,
                    config_path: path,
                    changed,
                    note: if changed {
                        "merged passive herdall hooks into ~/.gemini/settings.json"
                    } else {
                        "already up to date"
                    }
                    .into(),
                });
            }
            AgentKind::Opencode => {
                let path = opencode_plugin_path(&opts.home_dir);
                let steer_cfg = crate::steering::load_steering_config(&opts.herdall_paths);
                let plugin_src = build_opencode_plugin(
                    &opts.binary_path,
                    gate_cfg.is_agent_enabled(AgentKind::Opencode),
                    steer_cfg.enabled,
                    crate::handoff::load_handoff_config(&opts.herdall_paths).open_reply_enabled,
                )?;
                let changed = write_if_changed(
                    &path,
                    plugin_src.as_bytes(),
                    &opts.herdall_paths.backups_dir(),
                    None,
                    opts.dry_run,
                )?;
                reports.push(HookActionReport {
                    agent,
                    config_path: path,
                    changed,
                    note: if changed {
                        "installed passive OpenCode plugin ~/.config/opencode/plugins/herdall.js"
                    } else {
                        "already up to date"
                    }
                    .into(),
                });
            }
            AgentKind::Windsurf => {
                let path = windsurf_config_path(&opts.home_dir);
                let mut root = read_json_object_or_empty(&path)?;
                let hooks_val = root
                    .entry("hooks".to_string())
                    .or_insert_with(|| Value::Object(Map::new()));
                let hooks_obj = hooks_val.as_object_mut().with_context(|| {
                    format!("expected 'hooks' to be an object in {}", path.display())
                })?;

                for event in WINDSURF_EVENTS {
                    let arr = hooks_obj
                        .entry((*event).to_string())
                        .or_insert_with(|| Value::Array(Vec::new()))
                        .as_array_mut()
                        .with_context(|| {
                            format!("expected hooks.{event} to be an array in {}", path.display())
                        })?;
                    arr.retain(|h| !is_herdall_windsurf_handler(h));
                    arr.push(json!({
                        "command": emit_cmd(&opts.binary_path, AgentKind::Windsurf, event),
                        "show_output": false
                    }));
                }

                let mut bytes = serde_json::to_vec_pretty(&Value::Object(root))?;
                bytes.push(b'\n');
                let changed = write_if_changed(
                    &path,
                    &bytes,
                    &opts.herdall_paths.backups_dir(),
                    Some("windsurf-hooks.json"),
                    opts.dry_run,
                )?;
                reports.push(HookActionReport {
                    agent,
                    config_path: path,
                    changed,
                    // Cascade was removed from Devin Desktop (formerly Windsurf) in 3.9.19, so
                    // these hooks fire only in older Windsurf (WD1).
                    note: if changed {
                        format!("{WINDSURF_LEGACY_LABEL}: merged passive Cascade hooks into ~/.codeium/windsurf/hooks.json")
                    } else {
                        format!("{WINDSURF_LEGACY_LABEL}: already up to date")
                    },
                });
            }
            AgentKind::Cline => install_cline_hooks(opts, &mut reports)?,
            AgentKind::Custom => {}
        }
    }

    Ok(reports)
}

/// Cloud machines only: Claude Code starts Herdall there with each session, because nothing that a
/// setup script starts survives into the session. Lives in the user settings of that machine, so
/// no repository has to change.
pub fn install_cloud_start_hook(home: &Path, paths: &HerdallPaths, bin: &Path) -> Result<()> {
    let config = claude_config_path(home);
    let mut root = read_json_object_or_empty(&config)?;
    let command = format!("{} cloud start", quote_bin(bin));
    let groups = root
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .and_then(|hooks| hooks.entry("SessionStart").or_insert_with(|| json!([])).as_array_mut())
        .with_context(|| format!("unexpected hooks in {}", config.display()))?;
    // Only the handler of an earlier install goes. Everything else in there is the user's.
    groups.retain_mut(|group| {
        let Some(handlers) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
            return true;
        };
        let before = handlers.len();
        handlers.retain(|h| !is_herdall_cloud_start_handler(h));
        handlers.len() == before || !handlers.is_empty()
    });
    groups.push(json!({
        "matcher": "startup|resume",
        "hooks": [{ "type": "command", "command": command, "timeout": 15 }],
    }));
    write_if_changed(&config, &serde_json::to_vec_pretty(&root)?, &paths.backups_dir(), Some("claude"), false)?;
    Ok(())
}

pub fn uninstall_hooks(opts: &HookActionOptions) -> Result<Vec<HookActionReport>> {
    if !opts.dry_run {
        opts.herdall_paths.ensure_dirs()?;
    }
    let mut reports = Vec::new();

    for &agent in &opts.agents {
        if !opts.dry_run {
            if let Err(e) = reply_plugins::remove(&opts.home_dir, &opts.herdall_paths, agent) {
                tracing::warn!("reply plugin of {}: {e:#}", agent.as_str());
            }
        }
        match agent {
            AgentKind::Antigravity => {
                let path = antigravity_config_path(&opts.home_dir);
                let mut changed = false;
                if path.exists() {
                    let mut root = read_json_object_or_empty(&path)?;
                    if root.remove("herdall").is_some() {
                        changed = true;
                        if !opts.dry_run {
                            backup_if_exists(
                                &path,
                                &opts.herdall_paths.backups_dir(),
                                "antigravity-hooks.json",
                            )?;
                            let mut bytes = serde_json::to_vec_pretty(&Value::Object(root))?;
                            bytes.push(b'\n');
                            HerdallPaths::atomic_write(
                                &path,
                                &bytes,
                                preserve_or_secure_mode(&path),
                            )?;
                        }
                    }
                }
                reports.push(HookActionReport {
                    agent,
                    config_path: path,
                    changed,
                    note: if changed {
                        "removed herdall entry"
                    } else {
                        "nothing to remove"
                    }
                    .into(),
                });

                let agy_settings_path = antigravity_settings_path(&opts.home_dir);
                if agy_settings_path.exists() {
                    let mut sl_root = read_json_object_or_empty(&agy_settings_path)?;
                    let sl_backup_path = opts.herdall_paths.antigravity_statusline_backup_path();
                    let mut sl_changed = false;
                    let mut remove_sl_backup = false;
                    let has_herdall_sl = sl_root
                        .get("statusLine")
                        .and_then(|v| v.get("command"))
                        .and_then(Value::as_str)
                        .is_some_and(|c| c.contains(ANTIGRAVITY_STATUSLINE_NEEDLE));
                    if has_herdall_sl {
                        sl_changed = true;
                        if let Some(orig) = load_trusted_statusline_backup(&sl_backup_path) {
                            sl_root.insert("statusLine".into(), orig);
                            remove_sl_backup = true;
                        } else {
                            sl_root.remove("statusLine");
                            if fs::symlink_metadata(&sl_backup_path).is_ok() {
                                remove_sl_backup = true;
                            }
                        }
                    }
                    if sl_changed && !opts.dry_run {
                        backup_if_exists(
                            &agy_settings_path,
                            &opts.herdall_paths.backups_dir(),
                            "antigravity-settings.json",
                        )?;
                        let mut bytes = serde_json::to_vec_pretty(&Value::Object(sl_root))?;
                        bytes.push(b'\n');
                        HerdallPaths::atomic_write(
                            &agy_settings_path,
                            &bytes,
                            preserve_or_secure_mode(&agy_settings_path),
                        )?;
                        if remove_sl_backup {
                            let _ = fs::remove_file(&sl_backup_path);
                        }
                    }
                    reports.push(HookActionReport {
                        agent,
                        config_path: agy_settings_path,
                        changed: sl_changed,
                        note: if sl_changed {
                            "restored Antigravity CLI statusLine"
                        } else {
                            "nothing to remove"
                        }
                        .into(),
                    });
                }
            }
            AgentKind::Claude => {
                let path = claude_config_path(&opts.home_dir);
                let mut changed = false;
                if path.exists() {
                    let mut root = read_json_object_or_empty(&path)?;
                    let mut remove_hooks_obj = false;
                    if let Some(hooks_obj) = root.get_mut("hooks").and_then(Value::as_object_mut) {
                        let keys: Vec<String> = hooks_obj.keys().cloned().collect();
                        for key in keys {
                            let mut remove_event_key = false;
                            if let Some(arr) =
                                hooks_obj.get_mut(&key).and_then(Value::as_array_mut)
                            {
                                if strip_herdall_claude_handlers(arr) {
                                    changed = true;
                                }
                                if arr.is_empty() {
                                    remove_event_key = true;
                                }
                            }
                            if remove_event_key {
                                hooks_obj.remove(&key);
                            }
                        }
                        if hooks_obj.is_empty() {
                            remove_hooks_obj = true;
                        }
                    }
                    if remove_hooks_obj {
                        root.remove("hooks");
                    }

                    // Restore original wrapped Claude `statusLine` (or remove ours cleanly) even if
                    // `hooks` was already empty.
                    let sl_backup_path = opts.herdall_paths.claude_statusline_backup_path();
                    let mut remove_sl_backup = false;
                    let has_herdall_sl = root
                        .get("statusLine")
                        .and_then(|v| v.get("command"))
                        .and_then(Value::as_str)
                        .is_some_and(|c| c.contains(CLAUDE_STATUSLINE_NEEDLE));
                    if has_herdall_sl {
                        changed = true;
                        if let Some(orig) = load_trusted_statusline_backup(&sl_backup_path) {
                            root.insert("statusLine".into(), orig);
                            remove_sl_backup = true;
                        } else {
                            root.remove("statusLine");
                            if fs::symlink_metadata(&sl_backup_path).is_ok() {
                                remove_sl_backup = true;
                            }
                        }
                    }

                    if changed && !opts.dry_run {
                        backup_if_exists(
                            &path,
                            &opts.herdall_paths.backups_dir(),
                            "claude-settings.json",
                        )?;
                        let mut bytes = serde_json::to_vec_pretty(&Value::Object(root))?;
                        bytes.push(b'\n');
                        HerdallPaths::atomic_write(
                            &path,
                            &bytes,
                            preserve_or_secure_mode(&path),
                        )?;
                        if remove_sl_backup {
                            let _ = fs::remove_file(&sl_backup_path);
                        }
                    }
                }
                reports.push(HookActionReport {
                    agent,
                    config_path: path,
                    changed,
                    note: if changed {
                        "removed herdall handlers, restored statusLine, and pruned empty arrays"
                    } else {
                        "nothing to remove"
                    }
                    .into(),
                });
            }
            AgentKind::Grok => {
                // 1. Strip herdall handlers from ~/.cursor/hooks.json while preserving version & hooks object
                let cursor_path = cursor_config_path(&opts.home_dir);
                let mut cursor_changed = false;
                if cursor_path.exists() {
                    let mut root = read_json_object_or_empty(&cursor_path)?;
                    if let Some(hooks_obj) = root.get_mut("hooks").and_then(Value::as_object_mut) {
                        let keys: Vec<String> = hooks_obj.keys().cloned().collect();
                        for key in keys {
                            let mut remove_event_key = false;
                            if let Some(arr) =
                                hooks_obj.get_mut(&key).and_then(Value::as_array_mut)
                            {
                                let before = arr.len();
                                arr.retain(|h| !is_herdall_grok_handler(h));
                                if arr.len() != before {
                                    cursor_changed = true;
                                }
                                if arr.is_empty() {
                                    remove_event_key = true;
                                }
                            }
                            if remove_event_key {
                                hooks_obj.remove(&key);
                            }
                        }
                    }
                    if cursor_changed && !opts.dry_run {
                        backup_if_exists(
                            &cursor_path,
                            &opts.herdall_paths.backups_dir(),
                            "cursor-hooks.json",
                        )?;
                        let mut bytes = serde_json::to_vec_pretty(&Value::Object(root))?;
                        bytes.push(b'\n');
                        HerdallPaths::atomic_write(
                            &cursor_path,
                            &bytes,
                            preserve_or_secure_mode(&cursor_path),
                        )?;
                    }
                }
                reports.push(HookActionReport {
                    agent,
                    config_path: cursor_path,
                    changed: cursor_changed,
                    note: if cursor_changed {
                        "removed herdall handlers from ~/.cursor/hooks.json"
                    } else {
                        "nothing to remove"
                    }
                    .into(),
                });

                // 2. Delete ~/.grok/hooks/herdall.json
                let path = grok_config_path(&opts.home_dir);
                let changed = path.exists();
                if changed && !opts.dry_run {
                    fs::remove_file(&path)?;
                }
                reports.push(HookActionReport {
                    agent,
                    config_path: path,
                    changed,
                    note: if changed {
                        "deleted herdall.json"
                    } else {
                        "nothing to remove"
                    }
                    .into(),
                });
            }
            AgentKind::Codex | AgentKind::Gemini => {
                let (path, backup_tag) = if agent == AgentKind::Codex {
                    (codex_config_path(&opts.home_dir), "codex-hooks.json")
                } else {
                    (gemini_config_path(&opts.home_dir), "gemini-settings.json")
                };
                let mut changed = false;
                if path.exists() {
                    let mut root = read_json_object_or_empty(&path)?;
                    let mut remove_hooks_obj = false;
                    if let Some(hooks_obj) = root.get_mut("hooks").and_then(Value::as_object_mut) {
                        let keys: Vec<String> = hooks_obj.keys().cloned().collect();
                        for key in keys {
                            let mut remove_event_key = false;
                            if let Some(arr) =
                                hooks_obj.get_mut(&key).and_then(Value::as_array_mut)
                            {
                                if strip_herdall_grouped_handlers(arr, agent) {
                                    changed = true;
                                }
                                if arr.is_empty() {
                                    remove_event_key = true;
                                }
                            }
                            if remove_event_key {
                                hooks_obj.remove(&key);
                            }
                        }
                        if hooks_obj.is_empty() {
                            remove_hooks_obj = true;
                        }
                    }
                    if remove_hooks_obj {
                        root.remove("hooks");
                    }
                    if changed && !opts.dry_run {
                        backup_if_exists(
                            &path,
                            &opts.herdall_paths.backups_dir(),
                            backup_tag,
                        )?;
                        let mut bytes = serde_json::to_vec_pretty(&Value::Object(root))?;
                        bytes.push(b'\n');
                        HerdallPaths::atomic_write(
                            &path,
                            &bytes,
                            preserve_or_secure_mode(&path),
                        )?;
                    }
                }
                reports.push(HookActionReport {
                    agent,
                    config_path: path,
                    changed,
                    note: if changed {
                        "removed herdall handlers and pruned empty arrays"
                    } else {
                        "nothing to remove"
                    }
                    .into(),
                });
            }
            AgentKind::Opencode => {
                let path = opencode_plugin_path(&opts.home_dir);
                let changed = path.exists();
                if changed && !opts.dry_run {
                    fs::remove_file(&path)?;
                }
                reports.push(HookActionReport {
                    agent,
                    config_path: path,
                    changed,
                    note: if changed {
                        "deleted herdall.js OpenCode plugin"
                    } else {
                        "nothing to remove"
                    }
                    .into(),
                });
            }
            AgentKind::Windsurf => {
                let path = windsurf_config_path(&opts.home_dir);
                let mut changed = false;
                if path.exists() {
                    let mut root = read_json_object_or_empty(&path)?;
                    if let Some(hooks_obj) = root.get_mut("hooks").and_then(Value::as_object_mut) {
                        let keys: Vec<String> = hooks_obj.keys().cloned().collect();
                        for key in keys {
                            let mut remove_event_key = false;
                            if let Some(arr) =
                                hooks_obj.get_mut(&key).and_then(Value::as_array_mut)
                            {
                                let before = arr.len();
                                arr.retain(|h| !is_herdall_windsurf_handler(h));
                                if arr.len() != before {
                                    changed = true;
                                }
                                if arr.is_empty() {
                                    remove_event_key = true;
                                }
                            }
                            if remove_event_key {
                                hooks_obj.remove(&key);
                            }
                        }
                    }
                    if changed && !opts.dry_run {
                        backup_if_exists(
                            &path,
                            &opts.herdall_paths.backups_dir(),
                            "windsurf-hooks.json",
                        )?;
                        let mut bytes = serde_json::to_vec_pretty(&Value::Object(root))?;
                        bytes.push(b'\n');
                        HerdallPaths::atomic_write(
                            &path,
                            &bytes,
                            preserve_or_secure_mode(&path),
                        )?;
                    }
                }
                reports.push(HookActionReport {
                    agent,
                    config_path: path,
                    changed,
                    note: if changed {
                        "removed herdall handlers from ~/.codeium/windsurf/hooks.json"
                    } else {
                        "nothing to remove"
                    }
                    .into(),
                });
            }
            AgentKind::Cline => {
                let cli_dir = cline_cli_hooks_dir(&opts.home_dir);
                let cli_changed = uninstall_cline_hooks_in_dir(&cli_dir, opts.dry_run)?;
                reports.push(HookActionReport {
                    agent,
                    config_path: cli_dir,
                    changed: cli_changed,
                    note: if cli_changed {
                        "removed managed herdall Cline hook scripts"
                    } else {
                        "nothing to remove"
                    }
                    .into(),
                });
                // The marker goes only once the Documents scripts are confirmed gone (or the
                // folder is truly missing); otherwise detection would report Cline as not
                // installed while VS Code Cline keeps running Herdall's Documents scripts.
                let docs_dir = cline_docs_hooks_dir(&opts.home_dir);
                let docs_clear = if !opts.may_write_documents {
                    Err("this uninstall may not read ~/Documents".to_string())
                } else {
                    match cline_documents_state(&docs_dir) {
                        ClineDocumentsState::Missing => Ok(()),
                        ClineDocumentsState::Unverifiable(reason) => Err(reason),
                        ClineDocumentsState::Present => {
                            match uninstall_cline_hooks_in_dir(&docs_dir, opts.dry_run) {
                                Ok(docs_changed) => {
                                    if docs_changed {
                                        reports.push(HookActionReport {
                                            agent,
                                            config_path: docs_dir.clone(),
                                            changed: true,
                                            note: "removed managed herdall Cline VS Code hook scripts".into(),
                                        });
                                    }
                                    match fs::read_dir(&docs_dir) {
                                        Ok(_) if opts.dry_run || !has_any_cline_managed_script(&docs_dir) => Ok(()),
                                        Ok(_) => Err("a managed script could not be removed".to_string()),
                                        Err(err) => Err(err.to_string()),
                                    }
                                }
                                Err(err) => Err(format!("{err:#}")),
                            }
                        }
                    }
                };
                match docs_clear {
                    Ok(()) => {
                        let _ = remove_cline_documents_marker(&opts.home_dir, opts.dry_run);
                    }
                    Err(reason) if cline_documents_marker(&opts.home_dir).exists() => {
                        reports.push(HookActionReport {
                            agent,
                            config_path: docs_dir,
                            changed: false,
                            note: format!(
                                "~/Documents/Cline/Hooks may still hold Herdall scripts ({reason}); run `herdall uninstall-hooks` from Terminal to remove them"
                            ),
                        });
                    }
                    Err(_) => {}
                }
            }
            AgentKind::Custom => {}
        }
    }

    Ok(reports)
}

pub fn check_claude_statusline_status(home: &Path, paths: &HerdallPaths) -> (bool, bool) {
    let claude_path = claude_config_path(home);
    let installed = read_json_object_or_empty(&claude_path)
        .ok()
        .and_then(|m| m.get("statusLine").cloned())
        .and_then(|v| v.get("command").and_then(Value::as_str).map(str::to_string))
        .is_some_and(|c| c.contains(CLAUDE_STATUSLINE_NEEDLE));
    let wrapping_original = paths.claude_statusline_backup_path().is_file();
    (installed, wrapping_original)
}

pub fn check_antigravity_statusline_status(home: &Path, paths: &HerdallPaths) -> (bool, bool) {
    let agy_path = antigravity_settings_path(home);
    let installed = read_json_object_or_empty(&agy_path)
        .ok()
        .and_then(|m| m.get("statusLine").cloned())
        .and_then(|v| v.get("command").and_then(Value::as_str).map(str::to_string))
        .is_some_and(|c| c.contains(ANTIGRAVITY_STATUSLINE_NEEDLE));
    let wrapping_original = paths.antigravity_statusline_backup_path().is_file();
    (installed, wrapping_original)
}

pub fn check_hooks(home: &Path) -> Vec<HookStatus> {
    let agy_path = antigravity_config_path(home);
    let agy_ok = read_json_object_or_empty(&agy_path)
        .map(|m| m.contains_key("herdall"))
        .unwrap_or(false);

    let claude_path = claude_config_path(home);
    let claude_ok = has_grouped_herdall_hook(&claude_path, AgentKind::Claude);

    let cursor_path = cursor_config_path(home);
    let cursor_ok = read_json_object_or_empty(&cursor_path)
        .ok()
        .and_then(|m| m.get("hooks").cloned())
        .and_then(|v| v.as_object().cloned())
        .map(|hooks| {
            hooks.values().any(|arr| {
                arr.as_array()
                    .is_some_and(|hs| hs.iter().any(is_herdall_grok_handler))
            })
        })
        .unwrap_or(false);

    let grok_path = grok_config_path(home);
    let grok_ok = read_json_object_or_empty(&grok_path)
        .ok()
        .and_then(|m| m.get("hooks").and_then(Value::as_object).cloned())
        .is_some_and(|hooks| !hooks.is_empty());

    let codex_path = codex_config_path(home);
    let codex_ok = has_grouped_herdall_hook(&codex_path, AgentKind::Codex);

    let gemini_path = gemini_config_path(home);
    let gemini_ok = has_grouped_herdall_hook(&gemini_path, AgentKind::Gemini);

    let opencode_path = opencode_plugin_path(home);
    let opencode_ok = opencode_path.is_file();

    let windsurf_path = windsurf_config_path(home);
    let windsurf_ok = read_json_object_or_empty(&windsurf_path)
        .ok()
        .and_then(|m| m.get("hooks").cloned())
        .and_then(|v| v.as_object().cloned())
        .map(|hooks| {
            hooks.values().any(|arr| {
                arr.as_array()
                    .is_some_and(|hs| hs.iter().any(is_herdall_windsurf_handler))
            })
        })
        .unwrap_or(false);

    let cline_cli_dir = cline_cli_hooks_dir(home);
    let cline_docs_dir = cline_docs_hooks_dir(home);
    let cline_ok = has_any_cline_managed_script(&cline_cli_dir)
        || cline_documents_marker(home).is_file()
        || (!crate::git::is_macos_tcc_protected(&cline_docs_dir)
            && has_any_cline_managed_script(&cline_docs_dir));

    vec![
        HookStatus {
            agent: AgentKind::Antigravity,
            config_path: agy_path,
            installed: agy_ok,
        },
        HookStatus {
            agent: AgentKind::Claude,
            config_path: claude_path,
            installed: claude_ok,
        },
        HookStatus {
            agent: AgentKind::Grok,
            config_path: cursor_path,
            installed: cursor_ok,
        },
        HookStatus {
            agent: AgentKind::Grok,
            config_path: grok_path,
            installed: grok_ok,
        },
        HookStatus {
            agent: AgentKind::Codex,
            config_path: codex_path,
            installed: codex_ok,
        },
        HookStatus {
            agent: AgentKind::Gemini,
            config_path: gemini_path,
            installed: gemini_ok,
        },
        HookStatus {
            agent: AgentKind::Opencode,
            config_path: opencode_path,
            installed: opencode_ok,
        },
        HookStatus {
            agent: AgentKind::Windsurf,
            config_path: windsurf_path,
            installed: windsurf_ok,
        },
        HookStatus {
            agent: AgentKind::Cline,
            config_path: cline_cli_dir,
            installed: cline_ok,
        },
    ]
}

fn find_app_bundle(app_dirs: &[PathBuf], names: &[&str]) -> Option<String> {
    for dir in app_dirs {
        for name in names {
            if dir.join(name).exists() {
                return Some((*name).to_string());
            }
        }
    }
    None
}

pub fn detect_agent_statuses(home: &Path) -> Vec<AgentSetupStatus> {
    let app_dirs = vec![PathBuf::from("/Applications"), home.join("Applications")];
    let mut bin_dirs = vec![
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/usr/bin"),
        home.join(".local/bin"),
        home.join(".npm-global/bin"),
        home.join(".opencode/bin"),
        home.join(".cargo/bin"),
        home.join(".bun/bin"),
        home.join(".volta/bin"),
    ];
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            if !dir.as_os_str().is_empty() && !bin_dirs.contains(&dir) {
                bin_dirs.push(dir);
            }
        }
    }
    detect_agent_statuses_with_bins(home, &app_dirs, &bin_dirs)
}

fn cli_binary_in_dirs(dirs: &[PathBuf], name: &str) -> bool {
    dirs.iter().any(|d| d.join(name).is_file())
}

pub fn detect_agent_statuses_with(home: &Path, app_dirs: &[PathBuf]) -> Vec<AgentSetupStatus> {
    let bin_dirs = vec![
        home.join(".local/bin"),
        home.join(".npm-global/bin"),
        home.join(".opencode/bin"),
    ];
    detect_agent_statuses_with_bins(home, app_dirs, &bin_dirs)
}

pub fn detect_agent_statuses_with_bins(
    home: &Path,
    app_dirs: &[PathBuf],
    bin_dirs: &[PathBuf],
) -> Vec<AgentSetupStatus> {
    let statuses = check_hooks(home);
    let is_installed = |kind: AgentKind| {
        statuses
            .iter()
            .any(|s| s.agent == kind && s.installed)
    };
    let agy_installed = is_installed(AgentKind::Antigravity);
    let claude_installed = is_installed(AgentKind::Claude);
    let grok_installed = is_installed(AgentKind::Grok);
    let codex_installed = is_installed(AgentKind::Codex);
    let gemini_installed = is_installed(AgentKind::Gemini);
    let opencode_installed = is_installed(AgentKind::Opencode);
    let windsurf_installed = is_installed(AgentKind::Windsurf);
    let cline_installed = is_installed(AgentKind::Cline);

    let agy_dir = home.join(".gemini/config");
    let agy_cli_dir = home.join(".gemini/antigravity-cli");
    let agy_root_dir = home.join(".gemini");
    let agy_app = find_app_bundle(app_dirs, &["Antigravity.app"]);
    let agy_detected =
        agy_app.is_some() || agy_dir.exists() || agy_cli_dir.exists() || (agy_root_dir.exists() && !gemini_config_path(home).exists());
    let agy_hint = if let Some(ref app) = agy_app {
        Some(format!("Found {app}"))
    } else if agy_dir.exists() || agy_cli_dir.exists() || agy_detected {
        Some("Found ~/.gemini".to_string())
    } else {
        None
    };

    let claude_dir = home.join(".claude");
    let claude_app = find_app_bundle(app_dirs, &["Claude.app"]);
    let claude_bin = cli_binary_in_dirs(bin_dirs, "claude");
    let claude_detected = claude_dir.exists() || claude_app.is_some() || claude_bin;
    let claude_hint = if let Some(ref app) = claude_app {
        Some(format!("Found {app}"))
    } else if claude_dir.exists() {
        Some("Found ~/.claude".to_string())
    } else if claude_bin {
        Some("Found claude CLI".to_string())
    } else {
        None
    };

    let cursor_dir = home.join(".cursor");
    let grok_dir = home.join(".grok");
    let grok_app = find_app_bundle(app_dirs, &["Cursor.app", "Grok Build.app"]);
    let grok_detected = cursor_dir.exists() || grok_dir.exists() || grok_app.is_some();
    let grok_hint = if let Some(ref app) = grok_app {
        Some(format!("Found {app}"))
    } else if cursor_dir.exists() {
        Some("Found ~/.cursor".to_string())
    } else if grok_dir.exists() {
        Some("Found ~/.grok".to_string())
    } else {
        None
    };

    let codex_dir = home.join(".codex");
    let codex_app = find_app_bundle(app_dirs, &["Codex.app"]);
    let codex_bin = cli_binary_in_dirs(bin_dirs, "codex");
    let codex_detected = codex_dir.exists() || codex_app.is_some() || codex_bin;
    let codex_hint = if let Some(ref app) = codex_app {
        Some(format!("Found {app}"))
    } else if codex_dir.exists() {
        Some("Found ~/.codex".to_string())
    } else if codex_bin {
        Some("Found codex CLI".to_string())
    } else {
        None
    };

    let gemini_settings = gemini_config_path(home);
    let gemini_bin = cli_binary_in_dirs(bin_dirs, "gemini");
    let gemini_detected = gemini_settings.exists() || gemini_bin;
    let gemini_hint = if gemini_settings.exists() {
        Some("Found ~/.gemini/settings.json".to_string())
    } else if gemini_bin {
        Some("Found gemini CLI".to_string())
    } else {
        None
    };

    let opencode_dir = home.join(".config/opencode");
    let opencode_app = find_app_bundle(app_dirs, &["OpenCode.app"]);
    let opencode_bin = cli_binary_in_dirs(bin_dirs, "opencode");
    let opencode_detected = opencode_dir.exists() || opencode_app.is_some() || opencode_bin;
    let opencode_hint = if let Some(ref app) = opencode_app {
        Some(format!("Found {app}"))
    } else if opencode_dir.exists() {
        Some("Found ~/.config/opencode".to_string())
    } else if opencode_bin {
        Some("Found opencode CLI".to_string())
    } else {
        None
    };

    let windsurf_dir = home.join(".codeium/windsurf");
    let windsurf_app = find_app_bundle(app_dirs, &["Windsurf.app"]);
    let windsurf_detected = windsurf_dir.exists() || windsurf_app.is_some();
    let windsurf_hint = if let Some(ref app) = windsurf_app {
        Some(format!("Found {app}"))
    } else if windsurf_dir.exists() {
        Some("Found ~/.codeium/windsurf".to_string())
    } else {
        None
    };

    let cline_dir = home.join(".cline");
    let cline_docs_dir = home.join("Documents/Cline");
    let cline_docs_exists =
        !crate::git::is_macos_tcc_protected(&cline_docs_dir) && cline_docs_dir.exists();
    let cline_app = find_app_bundle(app_dirs, &["Visual Studio Code.app"]);
    let cline_detected = cline_dir.exists() || cline_docs_exists;
    let cline_hint = if cline_dir.exists() {
        Some("Found ~/.cline".to_string())
    } else if cline_docs_exists {
        Some("Found ~/Documents/Cline".to_string())
    } else {
        None
    };

    vec![
        AgentSetupStatus {
            agent: AgentKind::Antigravity,
            display_name: "Antigravity".to_string(),
            detected: agy_detected,
            hooks_installed: agy_installed,
            config_paths: vec![antigravity_config_path(home).display().to_string()],
            detection_hint: agy_hint,
            bundle_ids: vec![
                "com.google.antigravity".to_string(),
                "com.google.antigravity.ide".to_string(),
            ],
            has_gui_app: agy_app.is_some(),
        },
        AgentSetupStatus {
            agent: AgentKind::Claude,
            display_name: "Claude".to_string(),
            detected: claude_detected,
            hooks_installed: claude_installed,
            config_paths: vec![claude_config_path(home).display().to_string()],
            detection_hint: claude_hint,
            bundle_ids: vec!["com.anthropic.claudefordesktop".to_string()],
            has_gui_app: claude_app.is_some(),
        },
        AgentSetupStatus {
            agent: AgentKind::Grok,
            display_name: "Cursor / Grok Build".to_string(),
            detected: grok_detected,
            hooks_installed: grok_installed,
            config_paths: vec![
                cursor_config_path(home).display().to_string(),
                grok_config_path(home).display().to_string(),
            ],
            detection_hint: grok_hint,
            bundle_ids: vec![
                "com.todesktop.230313mzl4w4u92".to_string(),
                "ai.x.grokbuild".to_string(),
            ],
            has_gui_app: grok_app.is_some(),
        },
        AgentSetupStatus {
            agent: AgentKind::Codex,
            display_name: "Codex".to_string(),
            detected: codex_detected,
            hooks_installed: codex_installed,
            config_paths: vec![codex_config_path(home).display().to_string()],
            detection_hint: codex_hint,
            bundle_ids: vec!["com.openai.codex".to_string()],
            has_gui_app: codex_app.is_some(),
        },
        AgentSetupStatus {
            agent: AgentKind::Gemini,
            display_name: "Gemini CLI".to_string(),
            detected: gemini_detected,
            hooks_installed: gemini_installed,
            config_paths: vec![gemini_config_path(home).display().to_string()],
            detection_hint: gemini_hint,
            bundle_ids: vec![],
            has_gui_app: false,
        },
        AgentSetupStatus {
            agent: AgentKind::Opencode,
            display_name: "OpenCode".to_string(),
            detected: opencode_detected,
            hooks_installed: opencode_installed,
            config_paths: vec![opencode_plugin_path(home).display().to_string()],
            detection_hint: opencode_hint,
            bundle_ids: vec!["ai.opencode.desktop".to_string()],
            has_gui_app: opencode_app.is_some(),
        },
        AgentSetupStatus {
            agent: AgentKind::Windsurf,
            display_name: "Windsurf".to_string(),
            detected: windsurf_detected,
            hooks_installed: windsurf_installed,
            config_paths: vec![windsurf_config_path(home).display().to_string()],
            detection_hint: windsurf_hint,
            bundle_ids: vec!["com.exafunction.windsurf".to_string()],
            has_gui_app: windsurf_app.is_some(),
        },
        AgentSetupStatus {
            agent: AgentKind::Cline,
            display_name: "Cline".to_string(),
            detected: cline_detected,
            hooks_installed: cline_installed,
            config_paths: vec![
                cline_cli_hooks_dir(home).display().to_string(),
                cline_docs_hooks_dir(home).display().to_string(),
            ],
            detection_hint: cline_hint,
            bundle_ids: vec!["com.microsoft.VSCode".to_string()],
            has_gui_app: cline_app.is_some(),
        },
    ]
}

pub fn sync_agent_hooks(
    home: &Path,
    paths: &HerdallPaths,
    binary_path: &Path,
    enabled_agents: &[AgentKind],
    dry_run: bool,
) -> Result<Vec<HookActionReport>> {
    let to_install: Vec<AgentKind> = ALL_HOOK_AGENTS
        .iter()
        .copied()
        .filter(|a| enabled_agents.contains(a))
        .collect();
    let to_uninstall: Vec<AgentKind> = ALL_HOOK_AGENTS
        .iter()
        .copied()
        .filter(|a| !enabled_agents.contains(a))
        .collect();

    let mut reports = Vec::new();
    if !to_install.is_empty() {
        reports.extend(install_hooks(&HookActionOptions {
            home_dir: home.to_path_buf(),
            herdall_paths: paths.clone(),
            binary_path: binary_path.to_path_buf(),
            agents: to_install,
            dry_run,
            // Mac-app-triggered admin sync: a user action, so the Cline Documents folder is allowed.
            may_write_documents: true,
        })?);
    }
    if !to_uninstall.is_empty() {
        reports.extend(uninstall_hooks(&HookActionOptions {
            home_dir: home.to_path_buf(),
            herdall_paths: paths.clone(),
            binary_path: binary_path.to_path_buf(),
            agents: to_uninstall,
            dry_run,
            may_write_documents: true,
        })?);
    }
    Ok(reports)
}

#[cfg(test)]
mod setup_tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn detects_agents_from_home_and_apps_and_syncs_hooks_selectively() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let apps = tmp.path().join("Apps");
        fs::create_dir_all(home.join(".claude")).unwrap();
        fs::create_dir_all(apps.join("Antigravity.app")).unwrap();

        let paths = HerdallPaths::from_root(home.join(".herdall"));
        let fake_bin = paths.installed_binary_path();
        paths.ensure_dirs().unwrap();
        fs::write(&fake_bin, b"#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&fake_bin, fs::Permissions::from_mode(0o700)).unwrap();

        // Preserve sibling Claude hook before syncing
        fs::write(
            home.join(".claude/settings.json"),
            r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"echo sibling"}]}]}}"#,
        )
        .unwrap();

        let detected = detect_agent_statuses_with(&home, std::slice::from_ref(&apps));
        assert_eq!(detected.len(), 8);
        assert!(detected[0].detected && !detected[0].hooks_installed); // Antigravity
        assert!(detected[1].detected && !detected[1].hooks_installed); // Claude
        assert!(!detected[2].detected && !detected[2].hooks_installed); // Grok/Cursor
        assert!(!detected[3].detected && !detected[3].hooks_installed); // Codex
        assert!(!detected[4].detected && !detected[4].hooks_installed); // Gemini CLI
        assert!(!detected[5].detected && !detected[5].hooks_installed); // OpenCode
        assert!(!detected[6].detected && !detected[6].hooks_installed); // Windsurf
        assert!(!detected[7].detected && !detected[7].hooks_installed); // Cline

        // Enable Antigravity + Claude + Codex + OpenCode
        sync_agent_hooks(
            &home,
            &paths,
            &fake_bin,
            &[
                AgentKind::Antigravity,
                AgentKind::Claude,
                AgentKind::Codex,
                AgentKind::Opencode,
            ],
            false,
        )
        .unwrap();
        let after_install = detect_agent_statuses_with(&home, std::slice::from_ref(&apps));
        assert!(after_install[0].hooks_installed);
        assert!(after_install[1].hooks_installed);
        assert!(!after_install[2].hooks_installed);
        assert!(after_install[3].hooks_installed);
        assert!(!after_install[4].hooks_installed); // Gemini CLI still unaffected by Antigravity ~/.gemini/config
        assert!(after_install[5].hooks_installed);
        assert!(!after_install[6].hooks_installed);
        assert!(!after_install[7].hooks_installed);

        // Now disable Claude, Codex, and OpenCode; sibling Claude hook must remain intact
        sync_agent_hooks(&home, &paths, &fake_bin, &[AgentKind::Antigravity], false).unwrap();
        let after_disable = detect_agent_statuses_with(&home, &[apps]);
        assert!(after_disable[0].hooks_installed);
        assert!(!after_disable[1].hooks_installed);
        assert!(!after_disable[3].hooks_installed);
        assert!(!after_disable[5].hooks_installed);
        let claude_raw = fs::read_to_string(home.join(".claude/settings.json")).unwrap();
        assert!(claude_raw.contains("echo sibling"));
        assert!(!claude_raw.contains("emit --agent claude"));
    }
}
