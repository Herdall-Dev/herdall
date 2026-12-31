use crate::paths::HerdallPaths;
use crate::protocol::{
    make_session_key, AgentKind, EnvHints, ProcessIdentity, UdsHookWire, UdsPingWire,
    TurnEndHint, UdsPollSteeringPayload, UdsRequest, UdsSteeringReply, UsageHint,
};
use crate::redact::{
    redact_secrets, sanitize_plan_step_id, sanitize_plan_step_text, sanitize_subagent_text,
    strip_bidi_and_control, truncate_utf8, MAX_PLAN_STEPS,
};
use anyhow::{bail, Result};
use rand::RngCore;
use regex::Regex;
use serde_json::value::RawValue;
use serde_json::{Map, Value};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const MAX_STDIN_BYTES: usize = 1024 * 1024;
pub const STATUSLINE_MAX_STDIN_BYTES: usize = 256 * 1024;
pub const COMPACT_THRESHOLD_BYTES: usize = 64 * 1024;
/// Top-level key (`true`) on every hook payload the emitter compacted for being over
/// `COMPACT_THRESHOLD_BYTES`. Its `tool_input` may be a truncated summary of the real input.
pub const COMPACTED_MARKER_KEY: &str = "_herdall_compacted";
pub const STDIN_READ_TIMEOUT: Duration = Duration::from_millis(25);
pub const EMIT_IO_TIMEOUT: Duration = Duration::from_millis(50);
pub const PING_IO_TIMEOUT: Duration = Duration::from_millis(200);
pub const STATUSLINE_CHILD_TIMEOUT: Duration = Duration::from_millis(4_000);
pub const CLAUDE_STATUSLINE_NEEDLE: &str = "statusline --agent claude";
pub const ANTIGRAVITY_STATUSLINE_NEEDLE: &str = "statusline --agent antigravity";
const STATUSLINE_ACTIVE_ENV: &str = "HERDALL_STATUSLINE_ACTIVE";
const STATUSLINE_CHANGED_MIN_MS: i64 = 1_000;
const STATUSLINE_HEARTBEAT_MS: i64 = 60_000;
const STATUSLINE_INLINE_STDIN_CAP: usize = 16 * 1024;

const SMALL_STRING_CAP: usize = 256;
const OUTCOME_COMPACT_CAP: usize = 1600;
const MAX_COMPACT_JSON_BYTES: usize = 7 * 1024;
const CHECKLIST_ARRAY_KEYS: &[&str] = &["steps", "Steps", "todos", "plan", "tasks", "entries"];

pub fn passive_stdout(agent: AgentKind, event_hint: &str) -> &'static str {
    match agent {
        AgentKind::Antigravity => {
            if event_hint.eq_ignore_ascii_case("Stop")
                || event_hint.eq_ignore_ascii_case("PreToolUse")
            {
                // On Antigravity `PreToolUse`, `"allow"` is the explicit neutral pass-through
                // delegating to Antigravity's own permission policy (never `"auto_approve"` or `"ask"`).
                "{\"decision\":\"allow\"}\n"
            } else {
                "{}\n"
            }
        }
        AgentKind::Grok | AgentKind::Codex | AgentKind::Gemini | AgentKind::Opencode | AgentKind::Custom => "{}\n",
        AgentKind::Cline => "{\"cancel\":false}\n",
        AgentKind::Claude | AgentKind::Windsurf | AgentKind::Devin => "",
    }
}

pub fn passive_stdout_for_payload(
    agent: AgentKind,
    event_hint: &str,
    _raw_bytes: &[u8],
) -> &'static str {
    passive_stdout(agent, event_hint)
}

pub fn should_suppress_for_grok_compat(agent: AgentKind) -> bool {
    agent == AgentKind::Claude
        && (std::env::var_os("GROK_HOOK_EVENT").is_some()
            || std::env::var_os("CURSOR_PROJECT_DIR").is_some())
}

fn env_var_trimmed_from(
    get_env: &impl Fn(&str) -> Option<String>,
    key: &str,
    max_chars: usize,
) -> Option<String> {
    get_env(key)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|s| truncate_utf8(&s, max_chars))
}

fn non_empty_trimmed_str(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn extract_payload_dir_from_value(val: &Value) -> Option<String> {
    let obj = val.as_object()?;
    for arr_key in ["workspacePaths", "workspace_roots", "workspaceRoots"] {
        if let Some(first) = obj
            .get(arr_key)
            .and_then(Value::as_array)
            .and_then(|arr| arr.iter().find_map(non_empty_trimmed_str))
        {
            return Some(first);
        }
    }
    if let Some(workspace) = obj.get("workspace").and_then(Value::as_object) {
        for key in ["project_dir", "current_dir"] {
            if let Some(s) = workspace.get(key).and_then(non_empty_trimmed_str) {
                return Some(s);
            }
        }
    }
    for key in [
        "project_root",
        "workspace_root",
        "workspaceRoot",
        "worktree",
        "cwd",
        "directory",
    ] {
        if let Some(s) = obj.get(key).and_then(non_empty_trimmed_str) {
            return Some(s);
        }
    }
    if let Some(props) = obj.get("properties").and_then(Value::as_object) {
        for key in ["directory", "cwd"] {
            if let Some(s) = props.get(key).and_then(non_empty_trimmed_str) {
                return Some(s);
            }
        }
        if let Some(info) = props.get("info").and_then(Value::as_object) {
            if let Some(s) = info.get("directory").and_then(non_empty_trimmed_str) {
                return Some(s);
            }
        }
    }
    if let Some(ti) = obj.get("tool_info").and_then(Value::as_object) {
        for key in ["workspace_root", "cwd", "working_directory"] {
            if let Some(s) = ti.get(key).and_then(non_empty_trimmed_str) {
                return Some(s);
            }
        }
    }
    if let Some(params) = obj.get("params").and_then(Value::as_object) {
        for key in ["project_root", "workspace_root", "cwd"] {
            if let Some(s) = params.get(key).and_then(non_empty_trimmed_str) {
                return Some(s);
            }
        }
    }
    None
}

fn unescape_json_str_capture(raw: &str) -> String {
    serde_json::from_str::<String>(&format!("\"{raw}\"")).unwrap_or_else(|_| raw.to_string())
}

fn extract_payload_dir_raw_scan(raw_json: &[u8]) -> Option<String> {
    static DIR_SCAN_RE: OnceLock<Regex> = OnceLock::new();

    let text = String::from_utf8_lossy(raw_json);
    let re = DIR_SCAN_RE.get_or_init(|| {
        Regex::new(
            r#""(?:(workspacePaths|workspace_roots|workspaceRoots)"\s*:\s*\[\s*(?:"\s*"\s*,\s*)*"((?:[^"\\]|\\.)*)"|(project_dir|current_dir|project_root|workspace_root|workspaceRoot|worktree|cwd|directory|working_directory)"\s*:\s*"((?:[^"\\]|\\.)*)")"#,
        )
        .expect("valid payload dir scan regex")
    });

    let mut best: [Option<String>; 12] = Default::default();
    for cap in re.captures_iter(&text) {
        let (idx, raw_match) = if let (Some(k), Some(v)) = (cap.get(1), cap.get(2)) {
            let idx = match k.as_str() {
                "workspacePaths" => 0,
                "workspace_roots" => 1,
                "workspaceRoots" => 2,
                _ => continue,
            };
            (idx, v.as_str())
        } else if let (Some(k), Some(v)) = (cap.get(3), cap.get(4)) {
            let idx = match k.as_str() {
                "project_dir" => 3,
                "current_dir" => 4,
                "project_root" => 5,
                "workspace_root" => 6,
                "workspaceRoot" => 7,
                "worktree" => 8,
                "cwd" => 9,
                "directory" => 10,
                "working_directory" => 11,
                _ => continue,
            };
            (idx, v.as_str())
        } else {
            continue;
        };

        if best[idx].is_some() {
            continue;
        }
        let val = unescape_json_str_capture(raw_match);
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            if idx == 0 {
                return Some(trimmed.to_string());
            }
            best[idx] = Some(trimmed.to_string());
        }
    }
    best.into_iter().flatten().next()
}

fn extract_payload_dir(raw_json: &[u8], parsed: Option<&Value>) -> Option<String> {
    if let Some(val) = parsed {
        return extract_payload_dir_from_value(val);
    }
    if raw_json.is_empty() {
        return None;
    }
    if raw_json.len() <= COMPACT_THRESHOLD_BYTES {
        if let Ok(val) = serde_json::from_slice::<Value>(raw_json) {
            return extract_payload_dir_from_value(&val);
        }
    }
    extract_payload_dir_raw_scan(raw_json)
}

fn clean_parent_session_raw(raw: &str) -> Option<String> {
    let stripped = strip_bidi_and_control(raw, false);
    let trimmed = stripped.trim();
    if trimmed.is_empty() {
        return None;
    }
    let redacted = redact_secrets(trimmed);
    let clean = redacted.trim();
    (!clean.is_empty()).then(|| clean.to_string())
}

fn normalize_prefixed_session_key(raw: &str) -> Option<String> {
    let (prefix, suffix) = raw.split_once(':')?;
    let agent: AgentKind = prefix.trim().parse().ok()?;
    let suffix_trimmed = suffix.trim();
    if suffix_trimmed.is_empty() {
        return None;
    }
    Some(truncate_utf8(&make_session_key(agent, suffix_trimmed), 160))
}

fn resolve_parent_session_key(
    herdall_parent: Option<&str>,
    claude_parent: Option<&str>,
) -> Option<String> {
    if let Some(clean) = herdall_parent.and_then(clean_parent_session_raw) {
        if let Some(valid) = normalize_prefixed_session_key(&clean) {
            return Some(valid);
        }
    }
    let clean = claude_parent.and_then(clean_parent_session_raw)?;
    if clean.contains(':') {
        normalize_prefixed_session_key(&clean)
    } else {
        Some(truncate_utf8(&make_session_key(AgentKind::Claude, &clean), 160))
    }
}

fn collect_env_hints_with_env<E, F>(
    raw_json: &[u8],
    parsed: Option<&Value>,
    get_env: E,
    fallback_cwd: F,
) -> EnvHints
where
    E: Fn(&str) -> Option<String>,
    F: FnOnce() -> Option<PathBuf>,
{
    let tmux_raw = env_var_trimmed_from(&get_env, "TMUX", 256);
    let tmux_socket = tmux_raw
        .as_deref()
        .and_then(|raw| raw.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    // Keep full untruncated `CLAUDE_PROJECT_DIR` for `read_git_info`, stripping BiDi/control chars,
    // rejecting root-only paths, and ignoring it when an explicit payload dir lies outside it.
    let claude_project_dir_raw = get_env("CLAUDE_PROJECT_DIR")
        .map(|s| strip_bidi_and_control(&s, false).trim().to_string())
        .filter(|s| {
            !s.is_empty()
                && !Path::new(s)
                    .components()
                    .all(|c| matches!(c, std::path::Component::RootDir | std::path::Component::CurDir))
        });

    let payload_dir = extract_payload_dir(raw_json, parsed).map(PathBuf::from);
    let effective_claude_dir = match (claude_project_dir_raw, payload_dir.as_deref()) {
        (Some(cdir), Some(pdir)) if !pdir.starts_with(Path::new(&cdir)) => None,
        (cdir, _) => cdir,
    };

    let candidate_dir = effective_claude_dir
        .as_deref()
        .map(PathBuf::from)
        .or(payload_dir)
        .or_else(fallback_cwd);

    let (git_root, git_branch) = candidate_dir
        .as_deref()
        .map(crate::git::read_git_info)
        .unwrap_or((None, None));

    // Already found by the walk above: no extra filesystem work in the hook process. A path too
    // long to forward whole is dropped rather than truncated into a wrong path.
    let git_repo_root = git_root
        .as_deref()
        .map(|p| strip_bidi_and_control(&p.to_string_lossy(), false).trim().to_string())
        .filter(|p| !p.is_empty() && p.chars().count() <= 512);

    let project_root_hint = effective_claude_dir
        .map(|p| truncate_utf8(&p, 512))
        .or_else(|| {
            git_root.map(|p| {
                let cleaned = strip_bidi_and_control(&p.to_string_lossy(), false);
                truncate_utf8(cleaned.trim(), 512)
            })
        });

    let herdall_parent = get_env("HERDALL_PARENT_SESSION_KEY");
    let claude_parent = get_env("CLAUDE_PARENT_SESSION_ID");
    let parent_session_key =
        resolve_parent_session_key(herdall_parent.as_deref(), claude_parent.as_deref());

    EnvHints {
        term_program: env_var_trimmed_from(&get_env, "TERM_PROGRAM", 64),
        entrypoint: env_var_trimmed_from(&get_env, "CLAUDE_CODE_ENTRYPOINT", 64),
        has_tmux: tmux_raw.is_some(),
        has_ssh_tty: get_env("SSH_TTY").is_some_and(|v| !v.is_empty()),
        git_branch,
        project_root_hint,
        git_repo_root,
        parent_session_key,
        tmux_pane: env_var_trimmed_from(&get_env, "TMUX_PANE", 32),
        tmux_socket,
        iterm_session_id: env_var_trimmed_from(&get_env, "ITERM_SESSION_ID", 128),
        term_session_id: env_var_trimmed_from(&get_env, "TERM_SESSION_ID", 128),
        kitty_window_id: env_var_trimmed_from(&get_env, "KITTY_WINDOW_ID", 32),
        wezterm_pane: env_var_trimmed_from(&get_env, "WEZTERM_PANE", 32),
        zellij_session: env_var_trimmed_from(&get_env, "ZELLIJ_SESSION_NAME", 128),
        rex_block: env_var_trimmed_from(&get_env, "REX_BLOCK", 128),
        agent_proc: None,
        ancestor_procs: Vec::new(),
    }
}

const MAX_ANCESTOR_PROCS: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProcInfo {
    pid: u32,
    ppid: u32,
    start_time_usec: u64,
    comm: String,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_linux_proc_stat(content: &str) -> Option<(String, u32, u64)> {
    let open = content.find('(')?;
    let close = content.rfind(')')?;
    if close <= open {
        return None;
    }
    let comm = content[open + 1..close].to_string();
    let rest = content.get(close + 1..)?.trim_start();
    let mut fields = rest.split_ascii_whitespace();
    let _state = fields.next()?; // field 3 (index 0): state
    let ppid: u32 = fields.next()?.parse().ok()?; // field 4 (index 1): ppid
    // Fields 5..=21 are indices 2..=18 (17 fields); field 22 (index 19) is starttime.
    let starttime: u64 = fields.nth(17)?.parse().ok()?;
    Some((comm, ppid, starttime))
}

fn normalize_proc_comm(comm: &str) -> String {
    let trimmed = comm.trim();
    let base = trimmed.rsplit('/').next().unwrap_or(trimmed);
    base.trim_start_matches('-').to_ascii_lowercase()
}

fn is_hook_shell_wrapper(comm: &str) -> bool {
    matches!(
        normalize_proc_comm(comm).as_str(),
        "sh" | "bash" | "zsh" | "dash" | "fish" | "env" | "herdall"
    )
}

fn is_host_denylisted(comm: &str) -> bool {
    let name = normalize_proc_comm(comm);
    if matches!(
        name.as_str(),
        "launchd"
            | "init"
            | "systemd"
            | "login"
            | "sshd"
            | "tmux"
            | "screen"
            | "zellij"
            | "terminal"
            | "iterm2"
            | "ghostty"
            | "kitty"
            | "alacritty"
            | "warp"
            | "electron"
    ) {
        return true;
    }
    name.starts_with("wezterm")
        || (name.starts_with("code") && !name.starts_with("codex"))
        || name.starts_with("cursor")
        || name.starts_with("windsurf")
}

#[cfg(target_os = "macos")]
fn read_proc_info(pid: u32) -> Option<ProcInfo> {
    if pid == 0 {
        return None;
    }
    // SAFETY: `libc::proc_bsdinfo` is a plain C struct where zero-initialization is valid.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let expected = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    // SAFETY: `info` points to valid writable storage of `expected` bytes for `PROC_PIDTBSDINFO`.
    let ret = unsafe {
        libc::proc_pidinfo(
            pid as libc::c_int,
            libc::PROC_PIDTBSDINFO,
            0,
            &mut info as *mut libc::proc_bsdinfo as *mut libc::c_void,
            expected,
        )
    };
    if ret != expected {
        return None;
    }
    let start_time_usec = info
        .pbi_start_tvsec
        .saturating_mul(1_000_000)
        .saturating_add(info.pbi_start_tvusec);
    let nul_pos = info
        .pbi_comm
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(info.pbi_comm.len());
    let comm_bytes: Vec<u8> = info.pbi_comm[..nul_pos]
        .iter()
        .map(|&b| b as u8)
        .collect();
    let comm = String::from_utf8_lossy(&comm_bytes).trim().to_string();
    Some(ProcInfo {
        pid,
        ppid: info.pbi_ppid,
        start_time_usec,
        comm,
    })
}

#[cfg(target_os = "linux")]
fn read_proc_info(pid: u32) -> Option<ProcInfo> {
    if pid == 0 {
        return None;
    }
    let content = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (comm, ppid, start_time_usec) = parse_linux_proc_stat(&content)?;
    Some(ProcInfo {
        pid,
        ppid,
        start_time_usec,
        comm,
    })
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn read_proc_info(_pid: u32) -> Option<ProcInfo> {
    None
}

/// When a process began, in the units of `ProcessIdentity`; None when there is no such process.
pub(crate) fn process_start_time(pid: u32) -> Option<u64> {
    read_proc_info(pid).map(|p| p.start_time_usec)
}

fn walk_process_lineage<F>(
    start_ppid: u32,
    mut read_proc: F,
) -> (Option<ProcessIdentity>, Vec<ProcessIdentity>)
where
    F: FnMut(u32) -> Option<ProcInfo>,
{
    if start_ppid <= 1 {
        return (None, Vec::new());
    }
    let mut visited = std::collections::HashSet::new();
    visited.insert(start_ppid);
    let Some(first) = read_proc(start_ppid) else {
        return (None, Vec::new());
    };

    // Skip at most 1 hook shell wrapper (`sh`/`bash`/`zsh`/etc.) to find the candidate agent proc.
    let candidate = if is_hook_shell_wrapper(&first.comm) {
        if first.ppid <= 1 || !visited.insert(first.ppid) {
            return (None, Vec::new());
        }
        match read_proc(first.ppid) {
            Some(next) => next,
            None => return (None, Vec::new()),
        }
    } else {
        first
    };

    // Stop immediately at any terminal, IDE, or multiplexer host boundary.
    if is_host_denylisted(&candidate.comm) {
        return (None, Vec::new());
    }

    // Never assign a second nested shell wrapper or invalid process as `agent_proc`.
    let agent_proc = if is_hook_shell_wrapper(&candidate.comm)
        || candidate.pid <= 1
        || candidate.start_time_usec == 0
    {
        None
    } else {
        Some(ProcessIdentity {
            pid: candidate.pid,
            start_time_usec: candidate.start_time_usec,
        })
    };

    let mut ancestor_procs = Vec::new();
    let mut next_pid = candidate.ppid;
    for _ in 0..MAX_ANCESTOR_PROCS {
        if next_pid <= 1 || !visited.insert(next_pid) {
            break;
        }
        let Some(info) = read_proc(next_pid) else {
            break;
        };
        if is_host_denylisted(&info.comm) {
            break;
        }
        if info.pid > 1 && info.start_time_usec > 0 {
            ancestor_procs.push(ProcessIdentity {
                pid: info.pid,
                start_time_usec: info.start_time_usec,
            });
        }
        next_pid = info.ppid;
    }

    (agent_proc, ancestor_procs)
}

pub fn collect_process_lineage() -> (Option<ProcessIdentity>, Vec<ProcessIdentity>) {
    let Some(ppid) = current_parent_pid() else {
        return (None, Vec::new());
    };
    walk_process_lineage(ppid, read_proc_info)
}

pub fn collect_env_hints_for_payload(raw_json: &[u8], parsed: Option<&Value>) -> EnvHints {
    let mut hints = collect_env_hints_with_env(
        raw_json,
        parsed,
        |k| std::env::var(k).ok(),
        || std::env::current_dir().ok(),
    );
    let (agent_proc, ancestor_procs) = collect_process_lineage();
    hints.agent_proc = agent_proc;
    hints.ancestor_procs = ancestor_procs;
    hints
}

pub fn collect_env_hints() -> EnvHints {
    collect_env_hints_for_payload(&[], None)
}

fn current_parent_pid() -> Option<u32> {
    // SAFETY: `getppid` is an always-safe POSIX syscall with no pointer arguments.
    let ppid = unsafe { libc::getppid() };
    (ppid > 0).then_some(ppid as u32)
}

fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Reads stdin (fd 0) up to `max_bytes` using a deadline-bounded `libc::poll` + `libc::read`
/// loop without setting `O_NONBLOCK` on fd 0 so parent pipes are never mutated.
fn read_stdin_bounded(timeout: Duration, max_bytes: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut chunk = [0u8; 8192];
    let deadline = Instant::now() + timeout;

    while out.len() < max_bytes {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        let timeout_ms = remaining.as_millis().clamp(1, i32::MAX as u128) as libc::c_int;
        let mut pfd = libc::pollfd {
            fd: 0,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: `pfd` is a valid stack pointer to 1 `pollfd` struct.
        let rc = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
        if rc < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        if rc == 0 {
            break;
        }
        if (pfd.revents & (libc::POLLIN | libc::POLLHUP)) != 0 {
            let to_read = chunk.len().min(max_bytes - out.len());
            // SAFETY: `chunk` has capacity >= `to_read`, reading from fd 0 after POLLIN.
            let n = unsafe { libc::read(0, chunk.as_mut_ptr() as *mut libc::c_void, to_read) };
            if n < 0 {
                let err = std::io::Error::last_os_error();
                if err.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                break;
            }
            if n == 0 {
                break;
            }
            out.extend_from_slice(&chunk[..n as usize]);
        } else {
            break;
        }
    }
    out
}

pub(crate) fn clean_compact_str(s: &str) -> String {
    truncate_utf8(&redact_secrets(s), SMALL_STRING_CAP)
}

fn clean_compact_outcome_str(s: &str, max_chars: usize) -> Option<String> {
    crate::redact::summarize_outcome_detail(s).map(|detail| truncate_utf8(&detail, max_chars))
}

fn compact_checklist_array(arr: &[Value]) -> Option<Value> {
    if arr.is_empty() {
        return Some(Value::Array(Vec::new()));
    }
    let mut kept_items = Vec::new();
    for item in arr.iter().take(64) {
        if kept_items.len() >= MAX_PLAN_STEPS {
            break;
        }
        let Some(item_obj) = item.as_object() else {
            continue;
        };
        let mut kept = Map::new();
        for id_key in ["id", "taskId", "task_id"] {
            if let Some(raw) = item_obj.get(id_key).and_then(|v| {
                v.as_str()
                    .map(str::to_string)
                    .or_else(|| v.as_u64().map(|n| n.to_string()))
                    .or_else(|| v.as_i64().map(|n| n.to_string()))
            }) {
                if let Some(clean_id) = sanitize_plan_step_id(&raw) {
                    kept.insert(id_key.into(), Value::String(clean_id));
                }
            }
        }
        for text_key in [
            "title",
            "content",
            "step",
            "description",
            "subject",
            "activeForm",
        ] {
            if let Some(s) = item_obj.get(text_key).and_then(Value::as_str) {
                if let Some(clean_text) = sanitize_plan_step_text(s) {
                    kept.insert(text_key.into(), Value::String(clean_text));
                }
            }
        }
        for status_key in ["status", "state"] {
            if let Some(s) = item_obj.get(status_key).and_then(Value::as_str) {
                let cleaned = strip_bidi_and_control(s, false);
                let trimmed = cleaned.trim();
                if !trimmed.is_empty() {
                    kept.insert(
                        status_key.into(),
                        Value::String(truncate_utf8_bytes_plain(&redact_secrets(trimmed), 24)),
                    );
                }
            }
        }
        if !kept.is_empty() {
            kept_items.push(Value::Object(kept));
        }
    }
    if kept_items.is_empty() {
        None
    } else {
        Some(Value::Array(kept_items))
    }
}

fn compact_small_args(args: &Value) -> Value {
    let Some(obj) = args.as_object() else {
        return Value::Null;
    };
    let mut keep = Map::new();
    for key in [
        "Path",
        "file_path",
        "path",
        "TargetFile",
        "AbsolutePath",
        "filePath",
        "SearchPath",
        "SearchDirectory",
        "dir",
        "CommandLine",
        "command_line",
        "command",
        "cmd",
        "pattern",
        "Pattern",
        "query",
        "Query",
        "url",
        "Url",
        "ServerName",
        "server_name",
        "ToolName",
        "tool_name",
        "Uri",
        "uri",
        "Role",
        "TypeName",
        "role",
        "subagent_type",
        "Description",
        "description",
        "task",
        "Task",
        "toolSummary",
        "question",
        "subject",
        "title",
        "activeForm",
        "status",
        "state",
    ] {
        if let Some(s) = obj.get(key).and_then(Value::as_str) {
            keep.insert(key.into(), Value::String(clean_compact_str(s)));
        }
    }
    for id_key in ["taskId", "task_id", "id"] {
        if let Some(v) = obj.get(id_key) {
            if let Some(s) = v.as_str() {
                keep.insert(id_key.into(), Value::String(clean_compact_str(s)));
            } else if let Some(n) = v.as_u64() {
                keep.insert(id_key.into(), Value::from(n));
            } else if let Some(n) = v.as_i64() {
                keep.insert(id_key.into(), Value::from(n));
            }
        }
    }
    let is_task_update_like = (obj.contains_key("taskId")
        || obj.contains_key("task_id")
        || obj.contains_key("id"))
        && (obj.contains_key("status") || obj.contains_key("state"))
        && ![
            "file_path",
            "path",
            "Path",
            "TargetFile",
            "AbsolutePath",
            "filePath",
        ]
        .iter()
        .any(|k| obj.contains_key(*k));
    if is_task_update_like {
        if let Some(s) = obj.get("content").and_then(Value::as_str) {
            if let Some(clean_text) = sanitize_plan_step_text(s) {
                keep.insert("content".into(), Value::String(clean_text));
            }
        }
    }
    for arr_key in CHECKLIST_ARRAY_KEYS {
        if let Some(arr) = obj.get(*arr_key).and_then(Value::as_array) {
            if let Some(compacted) = compact_checklist_array(arr) {
                keep.insert((*arr_key).into(), compacted);
            }
        }
    }
    if let Some(q_arr) = obj.get("questions").and_then(Value::as_array) {
        let mut kept_questions = Vec::new();
        for q_val in q_arr.iter().take(4) {
            let Some(q) = q_val.as_object() else {
                continue;
            };
            let Some(q_text) = q.get("question").and_then(Value::as_str) else {
                continue;
            };
            let mut q_obj = Map::new();
            q_obj.insert("question".into(), Value::String(clean_compact_str(q_text)));
            if let Some(header) = q.get("header").and_then(Value::as_str) {
                q_obj.insert("header".into(), Value::String(clean_compact_str(header)));
            }
            if let Some(multi) = q
                .get("multiSelect")
                .or_else(|| q.get("multi_select"))
                .or_else(|| q.get("is_multi_select"))
                .and_then(Value::as_bool)
            {
                q_obj.insert("multiSelect".into(), Value::Bool(multi));
            }
            if let Some(opts) = q.get("options").and_then(Value::as_array) {
                let mut kept_opts = Vec::new();
                for opt in opts.iter().take(6) {
                    if let Some(s) = opt.as_str() {
                        kept_opts.push(Value::String(clean_compact_str(s)));
                    } else if let Some(oo) = opt.as_object() {
                        if let Some(lbl) = oo.get("label").and_then(Value::as_str) {
                            let mut o_map = Map::new();
                            o_map.insert("label".into(), Value::String(clean_compact_str(lbl)));
                            if let Some(desc) = oo.get("description").and_then(Value::as_str) {
                                o_map.insert(
                                    "description".into(),
                                    Value::String(clean_compact_str(desc)),
                                );
                            }
                            kept_opts.push(Value::Object(o_map));
                        }
                    }
                }
                if !kept_opts.is_empty() {
                    q_obj.insert("options".into(), Value::Array(kept_opts));
                }
            }
            kept_questions.push(Value::Object(q_obj));
        }
        if !kept_questions.is_empty() {
            keep.insert("questions".into(), Value::Array(kept_questions));
        }
    }
    if let Some((added, removed)) = crate::redact::compute_tool_input_line_delta(Some(args)) {
        let mut delta = Map::new();
        delta.insert("added".into(), Value::from(added));
        delta.insert("removed".into(), Value::from(removed));
        keep.insert("_herdall_delta".into(), Value::Object(delta));
    }
    Value::Object(keep)
}

fn compact_parsed_payload(val: &Value) -> Value {
    let Some(obj) = val.as_object() else {
        return Value::Null;
    };
    let mut out = Map::new();
    for key in [
        "conversationId",
        "conversation_id",
        "rootConversationId",
        "parentConversationId",
        "parentID",
        "parentId",
        "parent_id",
        "parent_session_id",
        "parentSessionId",
        "sessionId",
        "session_id",
        "sessionID",
        "thread_id",
        "thread-id",
        "trajectory_id",
        "hookEventName",
        "hook_event_name",
        "hookName",
        "agent_action_name",
        "event_type",
        "type",
        "cursor_version",
        "clineVersion",
        "cwd",
        "worktree",
        "directory",
        "workspaceRoot",
        "workspace_root",
        "project_root",
        "transcriptPath",
        "transcript_path",
        "modelName",
        "model",
        "tool_name",
        "toolName",
        "tool",
        "tool_use_id",
        "toolCallId",
        "toolUseId",
        "call_id",
        "terminationReason",
        "stop_reason",
        "stopReason",
        "reason",
        // Claude Code `Interrupt.source` (`user` | `session` | `system`) and `SessionStart.source`.
        "source",
        "status",
        "task_status",
        "jsonrpc",
        "method",
        "failure_type",
        "notification_type",
        "notificationType",
        // The agent's permission mode: the session's approval posture (Claude, Codex; the Grok
        // TUI sends both spellings).
        "permission_mode",
        "permissionMode",
        "agent_id",
        "subagent_id",
        "subagentId",
        "agentId",
    ] {
        if let Some(s) = obj.get(key).and_then(Value::as_str) {
            out.insert(key.into(), Value::String(truncate_utf8(s, SMALL_STRING_CAP)));
        }
    }
    for id_key in ["taskId", "task_id", "id"] {
        if let Some(v) = obj.get(id_key) {
            if let Some(s) = v.as_str() {
                out.insert(id_key.into(), Value::String(truncate_utf8(s, SMALL_STRING_CAP)));
            } else if let Some(n) = v.as_u64() {
                out.insert(id_key.into(), Value::from(n));
            } else if let Some(n) = v.as_i64() {
                out.insert(id_key.into(), Value::from(n));
            }
        }
    }
    for key in [
        "agent_type",
        "subagent_type",
        "label",
        "role",
        "description",
        "task",
        "task_subject",
        "task_description",
        "subject",
        "title",
        "lastUserInput",
        "prompt",
        "user_prompt",
        "userPrompt",
        "error",
        "error_message",
        "message",
        "summary",
    ] {
        if let Some(s) = obj.get(key).and_then(Value::as_str) {
            out.insert(key.into(), Value::String(clean_compact_str(s)));
        }
    }
    for arr_key in CHECKLIST_ARRAY_KEYS {
        if let Some(arr) = obj.get(*arr_key).and_then(Value::as_array) {
            if let Some(compacted) = compact_checklist_array(arr) {
                out.insert((*arr_key).into(), compacted);
            }
        }
    }
    for key in [
        "prompt_response",
        "last_assistant_message",
        "lastAssistantMessage",
        "last-assistant-message",
    ] {
        if let Some(s) = obj.get(key).and_then(Value::as_str) {
            if let Some(detail) = crate::redact::summarize_outcome_detail(s) {
                out.insert(key.into(), Value::String(detail));
            }
        }
    }
    if let Some(s) = obj.get("response").and_then(Value::as_str) {
        if let Some(detail) = clean_compact_outcome_str(s, OUTCOME_COMPACT_CAP) {
            out.insert("response".into(), Value::String(detail));
        }
    }
    // Cursor's `afterAgentResponse`.
    if obj.contains_key("cursor_version") {
        if let Some(detail) = obj.get("text").and_then(Value::as_str).and_then(crate::redact::summarize_outcome_detail) {
            out.insert("text".into(), Value::String(detail));
        }
    }
    for key in ["invocationNum", "duration_ms", "durationMs", "duration"] {
        if let Some(n) = obj.get(key).and_then(|v| {
            v.as_u64().or_else(|| {
                v.as_f64()
                    .filter(|f| f.is_finite() && *f >= 0.0)
                    .map(|f| f.round() as u64)
            })
        }) {
            out.insert(key.into(), Value::from(n));
        }
    }
    for key in ["fullyIdle", "fully_idle"] {
        if let Some(b) = obj.get(key).and_then(Value::as_bool) {
            out.insert(key.into(), Value::Bool(b));
        }
    }
    for arr_key in ["workspacePaths", "workspace_roots", "workspaceRoots"] {
        if let Some(arr) = obj.get(arr_key).and_then(Value::as_array) {
            if let Some(first) = arr.first().and_then(Value::as_str) {
                out.insert(
                    arr_key.into(),
                    Value::Array(vec![Value::String(truncate_utf8(first, SMALL_STRING_CAP))]),
                );
            }
        }
    }
    if let Some(arr) = obj.get("background_tasks").and_then(Value::as_array) {
        if !arr.is_empty() {
            out.insert(
                "background_tasks".into(),
                Value::Array(vec![Value::String("active".into())]),
            );
        }
    }
    if let Some(tc) = obj.get("toolCall").and_then(Value::as_object) {
        let mut small_tc = Map::new();
        for k in ["id", "name"] {
            if let Some(s) = tc.get(k).and_then(Value::as_str) {
                small_tc.insert(k.into(), Value::String(truncate_utf8(s, SMALL_STRING_CAP)));
            }
        }
        if let Some(args) = tc
            .get("args")
            .or_else(|| tc.get("arguments"))
            .or_else(|| tc.get("input"))
        {
            small_tc.insert("args".into(), compact_small_args(args));
        }
        out.insert("toolCall".into(), Value::Object(small_tc));
    }
    if let Some(ti) = obj.get("tool_input").or_else(|| obj.get("toolInput")) {
        out.insert("tool_input".into(), compact_small_args(ti));
    }
    // Gemini AfterTool `tool_response.error` (`{message, type?}` or a string): keep only the
    // error message, never `llmContent`/`returnDisplay`.
    if let Some(err) = obj
        .get("tool_response")
        .and_then(Value::as_object)
        .and_then(|r| r.get("error"))
    {
        let message = err
            .as_str()
            .or_else(|| err.get("message").and_then(Value::as_str));
        let mut small_err = Map::new();
        small_err.insert(
            "message".into(),
            Value::String(clean_compact_str(message.unwrap_or(""))),
        );
        let mut small_resp = Map::new();
        small_resp.insert("error".into(), Value::Object(small_err));
        out.insert("tool_response".into(), Value::Object(small_resp));
    }
    // Gemini `ToolPermission` notification `details`: only the type and target fields the adapter
    // reads; never `fileDiff`, `originalContent`, `newContent`, `prompt` or `urls`.
    if let Some(details) = obj.get("details").and_then(Value::as_object) {
        let mut small = Map::new();
        for k in [
            "type",
            "title",
            "command",
            "rootCommand",
            "filePath",
            "fileName",
            "serverName",
            "toolName",
        ] {
            if let Some(s) = details.get(k).and_then(Value::as_str) {
                // Redact before truncating: a cut can leave a secret shorter than its pattern.
                small.insert(k.into(), Value::String(clean_compact_str(s)));
            }
        }
        if !small.is_empty() {
            out.insert("details".into(), Value::Object(small));
        }
    }
    if let Some(ti) = obj.get("tool_info").and_then(Value::as_object) {
        let mut small_ti = compact_small_args(&Value::Object(ti.clone()))
            .as_object()
            .cloned()
            .unwrap_or_default();
        for k in [
            "workspace_root",
            "cwd",
            "working_directory",
            "mcp_tool_name",
            "mcp_server_name",
            "error",
        ] {
            if let Some(s) = ti.get(k).and_then(Value::as_str) {
                small_ti.insert(k.into(), Value::String(clean_compact_str(s)));
            }
        }
        if let Some(prompt) = ti.get("user_prompt").or_else(|| ti.get("prompt")).and_then(Value::as_str) {
            small_ti.insert("user_prompt".into(), Value::String(clean_compact_str(prompt)));
        }
        if let Some(resp) = ti.get("response").and_then(Value::as_str) {
            if let Some(detail) = clean_compact_outcome_str(resp, OUTCOME_COMPACT_CAP) {
                small_ti.insert("response".into(), Value::String(detail));
            }
        }
        if let Some(code) = ti.get("exit_code").and_then(Value::as_i64) {
            small_ti.insert("exit_code".into(), Value::from(code));
        }
        if let Some(mcp_args) = ti.get("mcp_tool_arguments") {
            small_ti.insert("mcp_tool_arguments".into(), compact_small_args(mcp_args));
        }
        out.insert("tool_info".into(), Value::Object(small_ti));
    }
    for cline_key in ["preToolUse", "postToolUse"] {
        if let Some(sub) = obj.get(cline_key).and_then(Value::as_object) {
            let mut small_sub = Map::new();
            for k in ["toolName", "toolUseId", "errorMessage", "error"] {
                if let Some(s) = sub.get(k).and_then(Value::as_str) {
                    small_sub.insert(k.into(), Value::String(clean_compact_str(s)));
                }
            }
            if let Some(b) = sub.get("success").and_then(Value::as_bool) {
                small_sub.insert("success".into(), Value::Bool(b));
            }
            if let Some(ms) = sub.get("executionTimeMs").and_then(Value::as_u64) {
                small_sub.insert("executionTimeMs".into(), Value::from(ms));
            }
            if let Some(params) = sub.get("parameters") {
                small_sub.insert("parameters".into(), compact_small_args(params));
            }
            out.insert(cline_key.into(), Value::Object(small_sub));
        }
    }
    if let Some(tc) = obj.get("taskComplete").and_then(Value::as_object) {
        let mut small_tc = Map::new();
        for k in ["result", "summary", "message"] {
            if let Some(s) = tc.get(k).and_then(Value::as_str) {
                if let Some(detail) = clean_compact_outcome_str(s, OUTCOME_COMPACT_CAP) {
                    small_tc.insert(k.into(), Value::String(detail));
                }
            }
        }
        if !small_tc.is_empty() {
            out.insert("taskComplete".into(), Value::Object(small_tc));
        }
    }
    if let Some(args) = obj.get("args") {
        out.insert("args".into(), compact_small_args(args));
    }
    if let Some(params_args) = obj.get("parameters") {
        out.insert("parameters".into(), compact_small_args(params_args));
    }
    if let Some(props) = obj.get("properties").and_then(Value::as_object) {
        let mut small_props = Map::new();
        for k in [
            "sessionID",
            "session_id",
            "id",
            // OpenCode reply events name the prompt they answered (host-answer gate cancel).
            "requestID",
            "parentID",
            "parentId",
            "parent_id",
            "directory",
            "cwd",
            "permission",
            "tool",
            "title",
            "message",
            "pattern",
        ] {
            if let Some(s) = props.get(k).and_then(Value::as_str) {
                small_props.insert(k.into(), Value::String(clean_compact_str(s)));
            }
        }
        if let Some(info) = props.get("info").and_then(Value::as_object) {
            let mut small_info = Map::new();
            for k in [
                "id",
                "sessionID",
                "session_id",
                "parentID",
                "parentId",
                "parent_id",
                "directory",
            ] {
                if let Some(s) = info.get(k).and_then(Value::as_str) {
                    small_info.insert(k.into(), Value::String(truncate_utf8(s, SMALL_STRING_CAP)));
                }
            }
            if let Some(title) = info.get("title").and_then(Value::as_str) {
                let clean = truncate_utf8(&redact_secrets(title), 80);
                if !clean.is_empty() {
                    small_info.insert("title".into(), Value::String(clean));
                }
            }
            if !small_info.is_empty() {
                small_props.insert("info".into(), Value::Object(small_info));
            }
        }
        if let Some(status) = props.get("status") {
            small_props.insert("status".into(), status.clone());
        }
        out.insert("properties".into(), Value::Object(small_props));
    }
    if let Some(params) = obj.get("params").and_then(Value::as_object) {
        let mut small_params = Map::new();
        for k in [
            "sessionId",
            "session_id",
            "cwd",
            "project_root",
            "workspace_root",
        ] {
            if let Some(s) = params.get(k).and_then(Value::as_str) {
                small_params.insert(k.into(), Value::String(truncate_utf8(s, SMALL_STRING_CAP)));
            }
        }
        if let Some(upd) = params.get("update").and_then(Value::as_object) {
            let mut small_upd = Map::new();
            for k in [
                "sessionUpdate",
                "type",
                "toolCallId",
                "title",
                "kind",
                "status",
                "stopReason",
                "reason",
            ] {
                if let Some(s) = upd.get(k).and_then(Value::as_str) {
                    small_upd.insert(k.into(), Value::String(clean_compact_str(s)));
                }
            }
            if let Some(entries) = upd.get("entries").and_then(Value::as_array) {
                if let Some(compacted) = compact_checklist_array(entries) {
                    small_upd.insert("entries".into(), compacted);
                }
            }
            if let Some(raw_in) = upd.get("rawInput").or_else(|| upd.get("input")) {
                small_upd.insert("rawInput".into(), compact_small_args(raw_in));
            }
            if !small_upd.is_empty() {
                small_params.insert("update".into(), Value::Object(small_upd));
            }
        }
        if !small_params.is_empty() {
            out.insert("params".into(), Value::Object(small_params));
        }
    }
    Value::Object(out)
}

fn salvage_truncated_json(raw: &str) -> Option<Value> {
    static FIELD_RE: OnceLock<Regex> = OnceLock::new();
    let re = FIELD_RE.get_or_init(|| {
        Regex::new(
            r#""(conversationId|conversation_id|rootConversationId|parentConversationId|parentID|parentId|parent_id|parent_session_id|parentSessionId|sessionId|session_id|sessionID|hookEventName|hook_event_name|cwd|workspaceRoot|transcriptPath|transcript_path|modelName|model|tool_name|toolName|tool_use_id|toolCallId|file_path|Path|CommandLine|command)"\s*:\s*"((?:[^"\\]|\\.)*)""#,
        )
        .expect("valid salvage regex")
    });
    let mut out = Map::new();
    let mut tool_input = Map::new();
    for cap in re.captures_iter(raw) {
        let key = &cap[1];
        let val = serde_json::from_str::<String>(&format!("\"{}\"", &cap[2]))
            .unwrap_or_else(|_| cap[2].to_string());
        let val = clean_compact_str(&val);
        if matches!(key, "file_path" | "Path" | "CommandLine" | "command") {
            tool_input.entry(key.to_string()).or_insert(Value::String(val));
        } else {
            out.entry(key.to_string()).or_insert(Value::String(val));
        }
    }
    if !tool_input.is_empty() {
        out.insert("tool_input".into(), Value::Object(tool_input));
    }
    if out.is_empty() {
        None
    } else {
        Some(Value::Object(out))
    }
}

/// Converts raw stdin bytes into a single-line `Box<RawValue>` ready for `UdsHookWire`:
/// - `<= 64 KiB` single-line valid JSON: zero-DOM pass-through via `RawValue::from_string`.
/// - `<= 64 KiB` pretty-printed/multi-line JSON: minified to single-line so NDJSON framing stays intact.
/// - `> 64 KiB` (or truncated at 1 MiB): builds a `< 7 KiB` compact metadata envelope so
///   large file edits/tool responses never stall macOS's 8 KiB `SO_SNDBUF` or get dropped.
pub fn prepare_wire_payload(raw_bytes: &[u8]) -> Option<Box<RawValue>> {
    prepare_wire_payload_with_cache(raw_bytes, &mut None)
}

fn truncate_utf8_bytes_plain(input: &str, max_bytes: usize) -> String {
    if input.len() <= max_bytes {
        return input.to_string();
    }
    let mut end = 0;
    for (idx, ch) in input.char_indices() {
        if idx + ch.len_utf8() > max_bytes {
            break;
        }
        end = idx + ch.len_utf8();
    }
    input[..end].to_string()
}

const COMPACT_SESSION_KEYS: &[&str] = &[
    "conversationId",
    "conversation_id",
    "sessionId",
    "session_id",
    "sessionID",
    "thread_id",
    "thread-id",
    "trajectory_id",
    "taskId",
    "task_id",
];

const COMPACT_PARENT_KEYS: &[&str] = &[
    "rootConversationId",
    "parentConversationId",
    "parentID",
    "parentId",
    "parent_id",
    "parent_session_id",
    "parentSessionId",
];

const COMPACT_EVENT_KEYS: &[&str] = &[
    "hookEventName",
    "hook_event_name",
    "hookName",
    "agent_action_name",
    "event_type",
    "type",
];

fn is_compact_identity_key(k: &str) -> bool {
    COMPACT_SESSION_KEYS.contains(&k)
        || COMPACT_PARENT_KEYS.contains(&k)
        || COMPACT_EVENT_KEYS.contains(&k)
}

fn shrink_outcome_fields(obj: &mut Map<String, Value>, max_chars: usize) {
    for key in [
        "prompt_response",
        "last_assistant_message",
        "lastAssistantMessage",
        "last-assistant-message",
        "response",
        "description",
        "task",
        "task_description",
    ] {
        if let Some(Value::String(s)) = obj.get_mut(key) {
            *s = truncate_utf8(s, max_chars);
        }
    }
    if let Some(ti) = obj.get_mut("tool_info").and_then(Value::as_object_mut) {
        if let Some(Value::String(s)) = ti.get_mut("response") {
            *s = truncate_utf8(s, max_chars);
        }
    }
    if let Some(tc) = obj.get_mut("taskComplete").and_then(Value::as_object_mut) {
        for key in ["result", "summary", "message"] {
            if let Some(Value::String(s)) = tc.get_mut(key) {
                *s = truncate_utf8(s, max_chars);
            }
        }
    }
}

fn mutate_checklists_in_map(map: &mut Map<String, Value>, cap: Option<usize>) -> bool {
    let mut changed = false;
    for k in CHECKLIST_ARRAY_KEYS {
        match cap {
            Some(max_len) => {
                if let Some(arr) = map.get_mut(*k).and_then(Value::as_array_mut) {
                    if arr.len() > max_len {
                        arr.truncate(max_len);
                        changed = true;
                    }
                }
            }
            None => {
                if map.remove(*k).is_some() {
                    changed = true;
                }
            }
        }
    }
    changed
}

fn trim_checklists_in_compact(obj: &mut Map<String, Value>, cap: Option<usize>) -> bool {
    let mut changed = mutate_checklists_in_map(obj, cap);
    for container in ["tool_input", "args", "parameters", "tool_info"] {
        if let Some(sub) = obj.get_mut(container).and_then(Value::as_object_mut) {
            changed |= mutate_checklists_in_map(sub, cap);
            if container == "tool_info" {
                if let Some(mcp) = sub
                    .get_mut("mcp_tool_arguments")
                    .and_then(Value::as_object_mut)
                {
                    changed |= mutate_checklists_in_map(mcp, cap);
                }
            }
        }
    }
    for (parent, child) in [
        ("toolCall", "args"),
        ("preToolUse", "parameters"),
        ("postToolUse", "parameters"),
        ("params", "update"),
    ] {
        if let Some(sub) = obj
            .get_mut(parent)
            .and_then(Value::as_object_mut)
            .and_then(|p| p.get_mut(child))
            .and_then(Value::as_object_mut)
        {
            changed |= mutate_checklists_in_map(sub, cap);
            if parent == "params" && child == "update" {
                if let Some(raw_in) = sub.get_mut("rawInput").and_then(Value::as_object_mut) {
                    changed |= mutate_checklists_in_map(raw_in, cap);
                }
            }
        }
    }
    changed
}

fn trim_compact_to_budget(compact: &mut Value) -> Option<String> {
    let mut serialized = serde_json::to_string(compact).ok()?;
    if serialized.len() <= MAX_COMPACT_JSON_BYTES {
        return Some(serialized);
    }

    if let Some(obj) = compact.as_object_mut() {
        // Stage 1-2: progressively shorten long outcome/prose strings before dropping them.
        for cap in [512, 160] {
            shrink_outcome_fields(obj, cap);
            serialized = serde_json::to_string(obj).ok()?;
            if serialized.len() <= MAX_COMPACT_JSON_BYTES {
                return Some(serialized);
            }
        }

        // Stage 3: drop optional prose keys one by one until within budget.
        for optional_key in [
            "last_assistant_message",
            "lastAssistantMessage",
            "last-assistant-message",
            "prompt_response",
            "response",
            "lastUserInput",
            "prompt",
            "user_prompt",
            "userPrompt",
            "message",
            "summary",
            "description",
            "task",
            "task_description",
        ] {
            if obj.remove(optional_key).is_some() {
                serialized = serde_json::to_string(obj).ok()?;
                if serialized.len() <= MAX_COMPACT_JSON_BYTES {
                    return Some(serialized);
                }
            }
        }
        for k in ["response", "user_prompt"] {
            let removed = obj
                .get_mut("tool_info")
                .and_then(Value::as_object_mut)
                .and_then(|ti| ti.remove(k))
                .is_some();
            if removed {
                serialized = serde_json::to_string(obj).ok()?;
                if serialized.len() <= MAX_COMPACT_JSON_BYTES {
                    return Some(serialized);
                }
            }
        }
        for k in ["message", "summary", "result"] {
            let removed = obj
                .get_mut("taskComplete")
                .and_then(Value::as_object_mut)
                .and_then(|tc| tc.remove(k))
                .is_some();
            if removed {
                if obj
                    .get("taskComplete")
                    .and_then(Value::as_object)
                    .is_some_and(Map::is_empty)
                {
                    obj.remove("taskComplete");
                }
                serialized = serde_json::to_string(obj).ok()?;
                if serialized.len() <= MAX_COMPACT_JSON_BYTES {
                    return Some(serialized);
                }
            }
        }

        // Stage 3b: progressively shrink checklist arrays (20 -> 12 -> drop) before dropping containers.
        if trim_checklists_in_compact(obj, Some(12)) {
            serialized = serde_json::to_string(obj).ok()?;
            if serialized.len() <= MAX_COMPACT_JSON_BYTES {
                return Some(serialized);
            }
        }
        if trim_checklists_in_compact(obj, None) {
            serialized = serde_json::to_string(obj).ok()?;
            if serialized.len() <= MAX_COMPACT_JSON_BYTES {
                return Some(serialized);
            }
        }

        // Stage 4: drop optional nested containers if still oversized (e.g. multibyte stress).
        for nested_key in [
            "args",
            "parameters",
            "tool_input",
            "properties",
            "tool_info",
            "preToolUse",
            "postToolUse",
            "toolCall",
            "params",
        ] {
            if obj.remove(nested_key).is_some() {
                serialized = serde_json::to_string(obj).ok()?;
                if serialized.len() <= MAX_COMPACT_JSON_BYTES {
                    return Some(serialized);
                }
            }
        }

        // Stage 5: emergency cap on remaining non-identity top-level strings.
        for (k, v) in obj.iter_mut() {
            if is_compact_identity_key(k) {
                continue;
            }
            if let Value::String(s) = v {
                *s = truncate_utf8(s, 64);
            }
        }
        serialized = serde_json::to_string(obj).ok()?;
        if serialized.len() <= MAX_COMPACT_JSON_BYTES {
            return Some(serialized);
        }

        // Stage 6 (hard post-condition): drop all non-identity keys (including arrays like
        // workspacePaths/workspace_roots/workspaceRoots/background_tasks), then retain only
        // byte-capped primary identity keys so output is guaranteed <= MAX_COMPACT_JSON_BYTES.
        obj.retain(|k, _| is_compact_identity_key(k));
        serialized = serde_json::to_string(obj).ok()?;
        if serialized.len() <= MAX_COMPACT_JSON_BYTES {
            return Some(serialized);
        }

        let mut minimal = Map::new();
        for group in [COMPACT_SESSION_KEYS, COMPACT_PARENT_KEYS, COMPACT_EVENT_KEYS] {
            if let Some((k, val)) = group.iter().find_map(|&k| {
                obj.get(k).and_then(|v| {
                    v.as_str()
                        .map(|s| (k, Value::String(truncate_utf8_bytes_plain(s, 256))))
                        .or_else(|| v.as_u64().map(|n| (k, Value::from(n))))
                        .or_else(|| v.as_i64().map(|n| (k, Value::from(n))))
                })
            }) {
                minimal.insert(k.to_string(), val);
            }
        }
        *obj = minimal;
        serialized = serde_json::to_string(obj).ok()?;
    }

    (serialized.len() <= MAX_COMPACT_JSON_BYTES).then_some(serialized)
}

fn prepare_wire_payload_with_cache(
    raw_bytes: &[u8],
    parsed_cache: &mut Option<Value>,
) -> Option<Box<RawValue>> {
    let text = String::from_utf8_lossy(raw_bytes);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }

    if raw_bytes.len() <= COMPACT_THRESHOLD_BYTES {
        let has_newlines =
            trimmed.as_bytes().contains(&b'\n') || trimmed.as_bytes().contains(&b'\r');
        if !has_newlines {
            if let Ok(raw_val) = RawValue::from_string(trimmed.to_string()) {
                return Some(raw_val);
            }
        } else {
            if parsed_cache.is_none() {
                *parsed_cache = serde_json::from_str::<Value>(trimmed).ok();
            }
            if let Some(val) = parsed_cache.as_ref() {
                if let Ok(minified) = serde_json::to_string(val) {
                    if let Ok(raw_val) = RawValue::from_string(minified) {
                        return Some(raw_val);
                    }
                }
            }
        }
    }

    let mut compact = if let Some(val) = parsed_cache.as_ref() {
        compact_parsed_payload(val)
    } else {
        match serde_json::from_str::<Value>(trimmed) {
            Ok(val) => {
                let c = compact_parsed_payload(&val);
                *parsed_cache = Some(val);
                c
            }
            Err(_) => salvage_truncated_json(trimmed)?,
        }
    };
    if let Some(obj) = compact.as_object_mut() {
        obj.insert(COMPACTED_MARKER_KEY.into(), Value::Bool(true));
    }
    let serialized = trim_compact_to_budget(&mut compact)?;
    RawValue::from_string(serialized).ok()
}

pub fn send_hook_wire(
    socket_path: &Path,
    agent: AgentKind,
    event_hint: &str,
    env_hints: &EnvHints,
    payload: &RawValue,
    timeout: Duration,
) -> Result<()> {
    send_hook_wire_with_usage(
        socket_path,
        agent,
        event_hint,
        env_hints,
        payload,
        None,
        timeout,
    )
}

pub fn send_hook_wire_with_usage(
    socket_path: &Path,
    agent: AgentKind,
    event_hint: &str,
    env_hints: &EnvHints,
    payload: &RawValue,
    usage_hint: Option<&UsageHint>,
    timeout: Duration,
) -> Result<()> {
    send_hook_wire_with_hints(
        socket_path,
        agent,
        event_hint,
        env_hints,
        payload,
        usage_hint,
        None,
        None,
        timeout,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn send_hook_wire_with_hints(
    socket_path: &Path,
    agent: AgentKind,
    event_hint: &str,
    env_hints: &EnvHints,
    payload: &RawValue,
    usage_hint: Option<&UsageHint>,
    outcome_detail: Option<&str>,
    turn_end_hint: Option<&TurnEndHint>,
    timeout: Duration,
) -> Result<()> {
    let line = hook_line(agent, event_hint, env_hints, payload, usage_hint, outcome_detail, turn_end_hint)?;
    send_line(socket_path, &line, timeout)
}

fn hook_line(
    agent: AgentKind,
    event_hint: &str,
    env_hints: &EnvHints,
    payload: &RawValue,
    usage_hint: Option<&UsageHint>,
    outcome_detail: Option<&str>,
    turn_end_hint: Option<&TurnEndHint>,
) -> Result<Vec<u8>> {
    let wire = UdsHookWire::new(
        agent,
        event_hint,
        now_epoch_ms(),
        current_parent_pid(),
        env_hints,
        payload,
    )
    .with_usage_hint(usage_hint)
    .with_outcome_detail(outcome_detail)
    .with_turn_end_hint(turn_end_hint);
    let mut line = serde_json::to_vec(&wire)?;
    line.push(b'\n');
    Ok(line)
}

fn send_line(socket_path: &Path, line: &[u8], timeout: Duration) -> Result<()> {
    let mut stream = UnixStream::connect(socket_path)?;
    stream.set_write_timeout(Some(timeout))?;
    stream.set_read_timeout(Some(timeout))?;
    stream.write_all(line)?;
    stream.flush()?;
    Ok(())
}

#[cfg(test)]
fn extract_raw_transcript_and_event(
    agent: AgentKind,
    raw_bytes: &[u8],
) -> (Option<String>, Option<String>, bool) {
    extract_raw_transcript_and_event_with_cache(agent, raw_bytes, &mut None)
}

fn extract_raw_transcript_and_event_with_cache(
    agent: AgentKind,
    raw_bytes: &[u8],
    parsed_cache: &mut Option<Value>,
) -> (Option<String>, Option<String>, bool) {
    let check_child = agent == AgentKind::Antigravity;
    if raw_bytes.len() <= COMPACT_THRESHOLD_BYTES {
        if parsed_cache.is_none() {
            *parsed_cache = serde_json::from_slice::<Value>(raw_bytes).ok();
        }
        if let Some(Value::Object(obj)) = parsed_cache.as_ref() {
            let tp = obj
                .get("transcriptPath")
                .or_else(|| obj.get("transcript_path"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let ev = obj
                .get("hookEventName")
                .or_else(|| obj.get("hook_event_name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let is_antigravity_child = if check_child {
                let conv = obj
                    .get("conversationId")
                    .or_else(|| obj.get("sessionId"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let root = obj
                    .get("rootConversationId")
                    .or_else(|| obj.get("parentConversationId"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                matches!((conv, root), (Some(c), Some(r)) if c != r)
            } else {
                false
            };
            return (tp, ev, is_antigravity_child);
        }
    }

    if !check_child {
        static TP_RE: OnceLock<Regex> = OnceLock::new();
        let re = TP_RE.get_or_init(|| {
            Regex::new(r#""(transcriptPath|transcript_path|hookEventName|hook_event_name)"\s*:\s*"((?:[^"\\]|\\.)*)""#)
                .expect("valid transcript regex")
        });
        let text = String::from_utf8_lossy(raw_bytes);
        let mut tp = None;
        let mut ev = None;
        for cap in re.captures_iter(&text) {
            let key = &cap[1];
            let val = serde_json::from_str::<String>(&format!("\"{}\"", &cap[2]))
                .unwrap_or_else(|_| cap[2].to_string());
            let trimmed = val.trim();
            if trimmed.is_empty() {
                continue;
            }
            if matches!(key, "transcriptPath" | "transcript_path") && tp.is_none() {
                tp = Some(trimmed.to_string());
            } else if matches!(key, "hookEventName" | "hook_event_name") && ev.is_none() {
                ev = Some(trimmed.to_string());
            }
            if tp.is_some() && ev.is_some() {
                break;
            }
        }
        return (tp, ev, false);
    }

    static AG_RE: OnceLock<Regex> = OnceLock::new();
    let re = AG_RE.get_or_init(|| {
        Regex::new(
            r#""(transcriptPath|transcript_path|hookEventName|hook_event_name|conversationId|sessionId|rootConversationId|parentConversationId)"\s*:\s*"((?:[^"\\]|\\.)*)""#,
        )
        .expect("valid antigravity transcript regex")
    });
    let text = String::from_utf8_lossy(raw_bytes);
    let mut tp = None;
    let mut ev = None;
    let mut conv = None;
    let mut root = None;
    for cap in re.captures_iter(&text) {
        let key = &cap[1];
        let val = serde_json::from_str::<String>(&format!("\"{}\"", &cap[2]))
            .unwrap_or_else(|_| cap[2].to_string());
        let trimmed = val.trim();
        if trimmed.is_empty() {
            continue;
        }
        match key {
            "transcriptPath" | "transcript_path" if tp.is_none() => tp = Some(trimmed.to_string()),
            "hookEventName" | "hook_event_name" if ev.is_none() => ev = Some(trimmed.to_string()),
            "conversationId" | "sessionId" if conv.is_none() => conv = Some(trimmed.to_string()),
            "rootConversationId" | "parentConversationId" if root.is_none() => {
                root = Some(trimmed.to_string())
            }
            _ => {}
        }
        if tp.is_some() && ev.is_some() && conv.is_some() && root.is_some() {
            break;
        }
    }
    let is_antigravity_child = matches!((conv.as_deref(), root.as_deref()), (Some(c), Some(r)) if c != r);
    (tp, ev, is_antigravity_child)
}

fn is_canceled_or_aborted_termination(reason: Option<&str>) -> bool {
    let Some(r) = reason.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let low = r.to_ascii_lowercase();
    low.contains("cancel")
        || low.contains("abort")
        || low.contains("error")
        || low.contains("fail")
        || low.contains("timeout")
}

fn should_extract_antigravity_outcome(
    agent: AgentKind,
    ev_low: &str,
    is_antigravity_child: bool,
    parsed_cache: Option<&Value>,
) -> bool {
    if agent != AgentKind::Antigravity || ev_low != "stop" || is_antigravity_child {
        return false;
    }
    let Some(obj) = parsed_cache.and_then(Value::as_object) else {
        return false;
    };
    if obj.get("fullyIdle").and_then(Value::as_bool) == Some(false) {
        return false;
    }
    let has_error = obj
        .get("error")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty());
    if has_error {
        return false;
    }
    !is_canceled_or_aborted_termination(obj.get("terminationReason").and_then(Value::as_str))
}

fn extract_transcript_hints_for_emit_with_home(
    agent: AgentKind,
    event_hint: &str,
    raw_bytes: &[u8],
    parsed_cache: &mut Option<Value>,
    home_dir: &Path,
    remaining: Duration,
) -> crate::usage::TranscriptTailScan {
    // Reserve >= 15ms of total_deadline for wire compaction, env_hints, and UDS delivery.
    if remaining < Duration::from_millis(18) {
        return crate::usage::TranscriptTailScan::default();
    }
    if !matches!(
        agent,
        AgentKind::Antigravity | AgentKind::Claude | AgentKind::Codex | AgentKind::Gemini
    ) {
        return crate::usage::TranscriptTailScan::default();
    }
    let (transcript_path, json_event, is_antigravity_child) =
        extract_raw_transcript_and_event_with_cache(agent, raw_bytes, parsed_cache);
    if is_antigravity_child {
        return crate::usage::TranscriptTailScan::default();
    }
    let Some(tp) = transcript_path else {
        return crate::usage::TranscriptTailScan::default();
    };
    let effective_event = if !event_hint.trim().is_empty() {
        event_hint.trim()
    } else {
        json_event.as_deref().unwrap_or("")
    };
    let ev_low = effective_event.to_ascii_lowercase();
    let should_scan = match agent {
        AgentKind::Antigravity => matches!(ev_low.as_str(), "posttooluse" | "postinvocation" | "stop"),
        AgentKind::Claude | AgentKind::Codex => matches!(ev_low.as_str(), "posttooluse" | "stop"),
        // Gemini's AfterAgent is the same for a completed turn and a terminal API error; only
        // the transcript tells them apart.
        AgentKind::Gemini => ev_low == "afteragent",
        _ => false,
    };
    if !should_scan {
        return crate::usage::TranscriptTailScan::default();
    }
    let include_antigravity_outcome =
        should_extract_antigravity_outcome(agent, &ev_low, is_antigravity_child, parsed_cache.as_ref());
    let scan_budget = remaining.saturating_sub(Duration::from_millis(15));
    crate::usage::scan_transcript_tail_for_emit(
        agent,
        &tp,
        home_dir,
        now_epoch_ms(),
        scan_budget,
        include_antigravity_outcome,
    )
}

fn extract_transcript_hints_for_emit(
    agent: AgentKind,
    event_hint: &str,
    raw_bytes: &[u8],
    parsed_cache: &mut Option<Value>,
    remaining: Duration,
) -> crate::usage::TranscriptTailScan {
    let Some(home_os) = std::env::var_os("HOME") else {
        return crate::usage::TranscriptTailScan::default();
    };
    let home_dir = PathBuf::from(home_os);
    extract_transcript_hints_for_emit_with_home(
        agent,
        event_hint,
        raw_bytes,
        parsed_cache,
        &home_dir,
        remaining,
    )
}

pub fn send_ping(socket_path: &Path) -> Result<()> {
    let mut line = serde_json::to_vec(&UdsPingWire::default())?;
    line.push(b'\n');

    let mut stream = UnixStream::connect(socket_path)?;
    stream.set_write_timeout(Some(PING_IO_TIMEOUT))?;
    stream.set_read_timeout(Some(PING_IO_TIMEOUT))?;
    stream.write_all(&line)?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let mut resp = String::new();
    reader.read_line(&mut resp)?;
    let parsed: Value = serde_json::from_str(resp.trim())?;
    if parsed.get("ok").and_then(Value::as_bool) == Some(true) {
        Ok(())
    } else {
        bail!("unexpected ping response: {}", resp.trim())
    }
}

fn write_passive_stdout(agent: AgentKind, event_hint: &str, raw_bytes: &[u8]) {
    let out = passive_stdout_for_payload(agent, event_hint, raw_bytes);
    if !out.is_empty() {
        let mut stdout = std::io::stdout().lock();
        let _ = stdout.write_all(out.as_bytes());
        let _ = stdout.flush();
    }
}

fn extract_steering_session_id(raw_bytes: &[u8]) -> Option<(String, bool)> {
    const SESSION_KEYS: &[&str] = &[
        "session_id",
        "sessionId",
        "sessionID",
        "conversation_id",
        "conversationId",
        "taskId",
        "thread_id",
        "thread-id",
        "threadId",
    ];
    if let Ok(val) = serde_json::from_slice::<Value>(raw_bytes) {
        let obj = val.as_object()?;
        let props = obj.get("properties").and_then(Value::as_object);
        let sid = SESSION_KEYS
            .iter()
            .find_map(|k| {
                obj.get(*k)
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            })
            .or_else(|| {
                props.and_then(|p| {
                    SESSION_KEYS.iter().find_map(|k| {
                        p.get(*k)
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string)
                    })
                })
            })
            .or_else(|| {
                props
                    .and_then(|p| p.get("info"))
                    .and_then(Value::as_object)
                    .and_then(|info| {
                        ["id", "sessionID", "session_id"]
                            .iter()
                            .find_map(|k| {
                                info.get(*k)
                                    .and_then(Value::as_str)
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_string)
                            })
                    })
            })?;
        let continuation_active = crate::steering::payload_has_continuation_guard(&val);
        return Some((sid, continuation_active));
    }
    // Truncated oversized tool payload fallback: salvage session ID & continuation guard cleanly.
    let text = String::from_utf8_lossy(raw_bytes);
    let salvaged = salvage_truncated_json(&text)?;
    let obj = salvaged.as_object()?;
    let sid = SESSION_KEYS.iter().find_map(|k| {
        obj.get(*k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    })?;
    let continuation_active = text.contains("\"stop_hook_active\":true")
        || text.contains("\"stop_hook_active\": true")
        || text.contains("\"continuationActive\":true")
        || text.contains("\"continuationActive\": true");
    Some((sid, continuation_active))
}

fn poll_steering_from_daemon(
    socket_path: &Path,
    agent: AgentKind,
    event_hint: &str,
    session_id: &str,
    continuation_active: bool,
    timeout: Duration,
) -> Option<String> {
    let req = UdsRequest::PollSteering(UdsPollSteeringPayload {
        agent,
        event_hint: event_hint.to_string(),
        session_id: session_id.to_string(),
        continuation_active,
    });
    let mut line = serde_json::to_vec(&req).ok()?;
    line.push(b'\n');

    let mut stream = UnixStream::connect(socket_path).ok()?;
    let io_timeout = timeout.clamp(Duration::from_millis(5), Duration::from_millis(25));
    let _ = stream.set_write_timeout(Some(io_timeout));
    let _ = stream.set_read_timeout(Some(io_timeout));
    stream.write_all(&line).ok()?;
    stream.flush().ok()?;

    let mut reader = BufReader::new(stream);
    let mut resp = String::new();
    reader.read_line(&mut resp).ok()?;
    let reply: UdsSteeringReply = serde_json::from_str(resp.trim()).ok()?;
    reply.stdout
}

/// OpenCode V1 `session.updated` / V2 `session.renamed`: the one prose field forwarded is the
/// session title, so the payload is rebuilt as `{event_type, properties: {sessionID, title},
/// cwd, worktree}` with the title through `redact::sanitize_agent_title`. `None` for any other
/// event; an empty buffer (nothing is sent) for a default, blank or child-session title.
fn project_opencode_title_event(event_hint: &str, raw_bytes: &[u8]) -> Option<Vec<u8>> {
    if !matches!(event_hint, "session.updated" | "session.renamed") {
        return None;
    }
    let val: Value = serde_json::from_slice(raw_bytes).ok().unwrap_or(Value::Null);
    let obj = val.as_object();
    let props = obj
        .and_then(|o| o.get("properties"))
        .and_then(Value::as_object);
    let info = props.and_then(|p| p.get("info")).and_then(Value::as_object);
    let field = |key: &str| {
        info.and_then(|i| i.get(key))
            .or_else(|| props.and_then(|p| p.get(key)))
            .and_then(Value::as_str)
    };
    let session_id = props
        .and_then(|p| p.get("sessionID"))
        .and_then(Value::as_str)
        .or_else(|| info.and_then(|i| i.get("id")).and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let title = field("title")
        .and_then(crate::redact::sanitize_agent_title)
        .filter(|t| !crate::adapters::opencode::is_default_title(t));
    let (Some(session_id), Some(title), None) = (session_id, title, field("parentID")) else {
        return Some(Vec::new());
    };
    let mut properties = Map::new();
    properties.insert("sessionID".into(), Value::String(truncate_utf8(session_id, SMALL_STRING_CAP)));
    properties.insert("title".into(), Value::String(title));
    let mut out = Map::new();
    out.insert("event_type".into(), Value::String(event_hint.into()));
    out.insert("properties".into(), Value::Object(properties));
    for key in ["cwd", "worktree"] {
        if let Some(dir) = obj.and_then(|o| o.get(key)).and_then(Value::as_str) {
            out.insert(key.into(), Value::String(dir.to_string()));
        }
    }
    serde_json::to_vec(&Value::Object(out)).ok()
}

pub fn run_emit(agent: AgentKind, event_hint: String) -> ExitCode {
    if should_suppress_for_grok_compat(agent) {
        return ExitCode::SUCCESS;
    }

    let total_deadline = Instant::now() + EMIT_IO_TIMEOUT;
    let mut raw_bytes = read_stdin_bounded(STDIN_READ_TIMEOUT, MAX_STDIN_BYTES);
    if agent == AgentKind::Opencode {
        if let Some(projected) = project_opencode_title_event(&event_hint, &raw_bytes) {
            raw_bytes = projected;
        }
    }
    let mut steering_stdout: Option<String> = None;

    if let Ok(paths) = HerdallPaths::resolve() {
        let mut parsed_payload: Option<Value> = None;
        let remaining_for_scan = total_deadline.saturating_duration_since(Instant::now());
        // Extract numeric usage + optional Antigravity Stop outcome from raw bytes BEFORE compaction/truncation.
        let transcript_scan = extract_transcript_hints_for_emit(
            agent,
            &event_hint,
            &raw_bytes,
            &mut parsed_payload,
            remaining_for_scan,
        );
        if !total_deadline.saturating_duration_since(Instant::now()).is_zero() {
            if let Some(raw_val) = prepare_wire_payload_with_cache(&raw_bytes, &mut parsed_payload) {
                let env_hints =
                    collect_env_hints_for_payload(&raw_bytes, parsed_payload.as_ref());
                let remaining = total_deadline.saturating_duration_since(Instant::now());
                if !remaining.is_zero() {
                    let line = hook_line(
                        agent,
                        &event_hint,
                        &env_hints,
                        &raw_val,
                        transcript_scan.usage_hint.as_ref(),
                        transcript_scan.outcome_detail.as_deref(),
                        transcript_scan.turn_end_hint.as_ref(),
                    );
                    if let Ok(line) = line {
                        if let Err(e) = send_line(&paths.socket_path(), &line, remaining) {
                            crate::cloud::start::after_failed_send(&paths, &line, &e);
                        }
                    }
                }
            }
        }

        // Phase 5: 0ms overhead when steering is disabled; bounded <=15ms UDS poll only when enabled + eligible hook.
        if crate::steering::is_steering_poll_hook(agent, &event_hint)
            && crate::steering::fast_steering_enabled(&paths)
        {
            if let Some((session_id, continuation_active)) = extract_steering_session_id(&raw_bytes) {
                steering_stdout = poll_steering_from_daemon(
                    &paths.socket_path(),
                    agent,
                    &event_hint,
                    &session_id,
                    continuation_active,
                    Duration::from_millis(15),
                );
            }
        }
    }

    if let Some(out) = steering_stdout {
        if !out.is_empty() {
            let mut stdout = std::io::stdout().lock();
            let _ = stdout.write_all(out.as_bytes());
            let _ = stdout.flush();
        }
    } else {
        write_passive_stdout(agent, &event_hint, &raw_bytes);
    }
    ExitCode::SUCCESS
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn fnv1a_32_hex(s: &str) -> String {
    let mut h: u32 = 0x811c9dc5;
    for b in s.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(0x01000193);
    }
    format!("{h:08x}")
}

/// Maximum UTF-8 bytes accepted for a pull request URL from the statusLine.
const MAX_STATUSLINE_PR_URL_BYTES: usize = 512;

/// Lowercase open-ended token (`review_state`, `kind`): `^[a-z_]{1,32}$`.
fn is_statusline_token(s: &str) -> bool {
    (1..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

/// Validates the statusLine `pr` object. `None` when absent or malformed (a non-positive or
/// non-integer `number` makes the whole object absent).
fn project_statusline_pr(pr: &Value) -> Option<Value> {
    let pr = pr.as_object()?;
    let number = pr.get("number").and_then(Value::as_u64).filter(|&n| n > 0)?;
    let mut out = Map::new();
    out.insert("number".into(), Value::from(number));
    if let Some(url) = pr.get("url").and_then(Value::as_str).filter(|u| {
        u.starts_with("https://")
            && u.len() <= MAX_STATUSLINE_PR_URL_BYTES
            && !u.chars().any(|c| c.is_whitespace() || c.is_control())
    }) {
        out.insert("url".into(), Value::String(url.to_string()));
    }
    for key in ["review_state", "kind"] {
        if let Some(v) = pr.get(key).and_then(Value::as_str).filter(|v| is_statusline_token(v)) {
            out.insert(key.into(), Value::String(v.to_string()));
        }
    }
    Some(Value::Object(out))
}

/// Projects ONLY numeric/metadata telemetry fields from Claude Code's `statusLine` stdin JSON
/// (Principle #3: never forwards arbitrary extra keys).
///
/// The one prose exception is `session_name`, the agent's own session title (set by `--name`,
/// `/rename`, or an AI-generated title). It is a short label the user already sees in Claude Code,
/// not conversation content, and Herdall shows it as the session goal. Because a user can type
/// anything into `/rename`, it still passes through `summarize_prompt` (whitespace collapse and
/// secret redaction) and is capped at 80 characters before it leaves the hook process.
fn build_claude_statusline_payload_from_value(val: &Value) -> Option<(String, String, u64)> {
    let obj = val.as_object()?;
    let mut out = Map::new();
    out.insert("hook_event_name".into(), Value::String("StatusLine".into()));

    let session_id = obj
        .get("session_id")
        .or_else(|| obj.get("sessionId"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(sid) = session_id {
        out.insert(
            "session_id".into(),
            Value::String(truncate_utf8(sid, SMALL_STRING_CAP)),
        );
    }

    let workspace = obj.get("workspace").and_then(Value::as_object);
    let cwd = workspace
        .and_then(|w| w.get("current_dir").or_else(|| w.get("project_dir")))
        .and_then(Value::as_str)
        .or_else(|| obj.get("cwd").and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(c) = cwd {
        out.insert("cwd".into(), Value::String(truncate_utf8(c, SMALL_STRING_CAP)));
    }

    let model = obj
        .get("model")
        .and_then(|m| {
            m.as_str()
                .or_else(|| m.as_object().and_then(|mo| mo.get("id").and_then(Value::as_str)))
        })
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(m) = model {
        out.insert("model".into(), Value::String(truncate_utf8(m, SMALL_STRING_CAP)));
    }

    // Claude Code build version (e.g. "2.1.351"): metadata only, used by the daemon to decide
    // which versioned hook events are safe to register. Only a strictly parseable X.Y.Z passes,
    // and it never counts as telemetry on its own.
    if let Some(v) = obj
        .get("version")
        .and_then(Value::as_str)
        .and_then(crate::hooks::claude_version::ClaudeVersion::parse)
    {
        out.insert("version".into(), Value::String(v.to_string()));
    }

    let mut has_telemetry = false;

    if let Some(cw) = obj.get("context_window").and_then(Value::as_object) {
        let mut cw_out = Map::new();
        if let Some(cu) = cw.get("current_usage").and_then(Value::as_object) {
            let mut cu_out = Map::new();
            for k in [
                "input_tokens",
                "output_tokens",
                "cache_creation_input_tokens",
                "cache_read_input_tokens",
            ] {
                if let Some(n) = cu.get(k).and_then(Value::as_u64) {
                    cu_out.insert(k.into(), Value::from(n));
                }
            }
            if !cu_out.is_empty() {
                cw_out.insert("current_usage".into(), Value::Object(cu_out));
            }
        }
        if let Some(sz) = cw.get("context_window_size").and_then(Value::as_u64) {
            cw_out.insert("context_window_size".into(), Value::from(sz));
        }
        if let Some(pct) = cw.get("used_percentage").and_then(crate::usage::json_as_f64) {
            cw_out.insert("used_percentage".into(), Value::from(pct));
        }
        if !cw_out.is_empty() {
            out.insert("context_window".into(), Value::Object(cw_out));
            has_telemetry = true;
        }
    }

    if let Some(name) = obj
        .get("session_name")
        .and_then(Value::as_str)
        .and_then(crate::redact::sanitize_agent_title)
    {
        out.insert("session_name".into(), Value::String(name));
        has_telemetry = true;
    }

    // Always forward `pr` so the daemon can clear a merged or closed PR: Claude Code drops the
    // key once the PR is no longer open. An explicit `null` alone is not telemetry.
    match obj.get("pr").and_then(project_statusline_pr) {
        Some(pr) => {
            out.insert("pr".into(), pr);
            has_telemetry = true;
        }
        None => {
            out.insert("pr".into(), Value::Null);
        }
    }

    if let Some(rl) = obj.get("rate_limits").and_then(Value::as_object) {
        let mut rl_out = Map::new();
        if let Some(w) = rl.get("spend_limit").and_then(Value::as_object) {
            let mut w_out = Map::new();
            if let Some(pct) = w.get("used_percentage").and_then(crate::usage::json_as_f64) {
                w_out.insert("used_percentage".into(), Value::from(pct));
            }
            if let Some(ms) = w.get("resets_at").and_then(crate::usage::parse_resets_at_ms) {
                w_out.insert("resets_at".into(), Value::from(ms));
            }
            if let Some(period) = w
                .get("period")
                .and_then(Value::as_str)
                .filter(|p| matches!(*p, "daily" | "weekly" | "monthly"))
            {
                w_out.insert("period".into(), Value::String(period.to_string()));
            }
            if w_out.contains_key("used_percentage") {
                rl_out.insert("spend_limit".into(), Value::Object(w_out));
            }
        }
        for win_key in ["five_hour", "seven_day"] {
            if let Some(w) = rl.get(win_key).and_then(Value::as_object) {
                let mut w_out = Map::new();
                if let Some(pct) = w
                    .get("used_percentage")
                    .or_else(|| w.get("used_percent"))
                    .and_then(crate::usage::json_as_f64)
                {
                    w_out.insert("used_percentage".into(), Value::from(pct));
                }
                if let Some(r) = w.get("resets_at") {
                    if let Some(ms) = crate::usage::parse_resets_at_ms(r) {
                        w_out.insert("resets_at".into(), Value::from(ms));
                    }
                }
                if !w_out.is_empty() {
                    rl_out.insert(win_key.into(), Value::Object(w_out));
                }
            }
        }
        if !rl_out.is_empty() {
            out.insert("rate_limits".into(), Value::Object(rl_out));
            has_telemetry = true;
        }
    }

    if let Some(cost) = obj.get("cost").and_then(Value::as_object) {
        let mut cost_out = Map::new();
        if let Some(usd) = cost
            .get("total_cost_usd")
            .and_then(crate::usage::json_as_f64)
            .filter(|&v| v > 0.0)
        {
            cost_out.insert("total_cost_usd".into(), Value::from(usd));
        }
        for k in ["total_lines_added", "total_lines_removed"] {
            if let Some(n) = cost.get(k).and_then(Value::as_u64) {
                cost_out.insert(k.into(), Value::from(n));
            }
        }
        if !cost_out.is_empty() {
            out.insert("cost".into(), Value::Object(cost_out));
            has_telemetry = true;
        }
    }

    if !has_telemetry {
        return None;
    }

    let serialized = serde_json::to_string(&Value::Object(out)).ok()?;
    let fp = fnv1a_64(serialized.as_bytes());
    let key_hash = fnv1a_32_hex(session_id.unwrap_or("default"));
    Some((key_hash, serialized, fp))
}

/// Projects ONLY allowlisted non-PII telemetry & live dialog/state fields from Antigravity CLI's
/// `statusLine` stdin JSON (Principle #3: never forwards `email`, `transcript_path`,
/// `plan_tier`, or arbitrary extra keys). The one prose exception is `conversation_title`, the
/// agent's own session title, forwarded only through `redact::sanitize_agent_title`
/// (bidi/control stripped, `summarize_prompt` redacted, <= 80 chars).
///
/// Returns `(throttle_key, compact_json, payload_fp, urgent_state_fp)` where `urgent_state_fp`
/// changes whenever `conversationId`, `tool_confirmation_pending`, `agent_state` or `cycle_mode`
/// changes so approval prompts, resolutions and mode switches bypass the 1s telemetry debounce.
#[cfg(test)]
fn build_antigravity_statusline_payload(raw_bytes: &[u8]) -> Option<(String, String, u64, u64)> {
    let val: Value = serde_json::from_slice(raw_bytes).ok()?;
    build_antigravity_statusline_payload_from_value(&val)
}

pub(crate) fn build_antigravity_statusline_payload_from_value(
    val: &Value,
) -> Option<(String, String, u64, u64)> {
    let obj = val.as_object()?;
    let mut out = Map::new();
    out.insert("hookEventName".into(), Value::String("StatusLine".into()));

    let conv_id = obj
        .get("conversation_id")
        .or_else(|| obj.get("session_id"))
        .or_else(|| obj.get("conversationId"))
        .or_else(|| obj.get("sessionId"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(cid) = conv_id {
        out.insert(
            "conversationId".into(),
            Value::String(truncate_utf8(cid, SMALL_STRING_CAP)),
        );
    }

    let workspace = obj.get("workspace").and_then(Value::as_object);
    let cwd = workspace
        .and_then(|w| w.get("current_dir").or_else(|| w.get("project_dir")))
        .and_then(Value::as_str)
        .or_else(|| obj.get("cwd").and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(c) = cwd {
        out.insert("cwd".into(), Value::String(truncate_utf8(c, SMALL_STRING_CAP)));
    }

    let model = obj
        .get("model")
        .and_then(|m| {
            m.as_str().or_else(|| {
                m.as_object().and_then(|mo| {
                    mo.get("id")
                        .or_else(|| mo.get("display_name"))
                        .and_then(Value::as_str)
                })
            })
        })
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(m) = model {
        out.insert("model".into(), Value::String(truncate_utf8(m, SMALL_STRING_CAP)));
    }

    let mut has_signal = false;
    let mut has_quota = false;

    if let Some(cw) = obj.get("context_window").and_then(Value::as_object) {
        let mut cw_out = Map::new();
        if let Some(cu) = cw.get("current_usage").and_then(Value::as_object) {
            let mut cu_out = Map::new();
            for k in [
                "input_tokens",
                "output_tokens",
                "cache_creation_input_tokens",
                "cache_read_input_tokens",
            ] {
                if let Some(n) = cu.get(k).and_then(Value::as_u64) {
                    cu_out.insert(k.into(), Value::from(n));
                }
            }
            if !cu_out.is_empty() {
                cw_out.insert("current_usage".into(), Value::Object(cu_out));
            }
        }
        if let Some(sz) = cw.get("context_window_size").and_then(Value::as_u64).filter(|&w| w > 0) {
            cw_out.insert("context_window_size".into(), Value::from(sz));
        }
        if let Some(pct) = cw.get("used_percentage").and_then(crate::usage::json_as_f64) {
            cw_out.insert("used_percentage".into(), Value::from(pct));
        }
        if !cw_out.is_empty() {
            out.insert("context_window".into(), Value::Object(cw_out));
            has_signal = true;
        }
    }

    if let Some(quota_map) = obj.get("quota").and_then(Value::as_object) {
        let mut q_out = Map::new();
        for (bucket_id, bucket_val) in quota_map.iter().take(16) {
            let clean_id = bucket_id.trim();
            if clean_id.is_empty() || clean_id.len() > 64 {
                continue;
            }
            let Some(b_obj) = bucket_val.as_object() else {
                continue;
            };
            let mut b_out = Map::new();
            if let Some(frac) = b_obj
                .get("remaining_fraction")
                .and_then(crate::usage::json_as_f64)
                .filter(|&f| (0.0..=1.0).contains(&f))
            {
                b_out.insert("remaining_fraction".into(), Value::from(frac));
            }
            if let Some(rt) = b_obj.get("reset_time") {
                if let Some(ms) = crate::usage::parse_resets_at_ms(rt) {
                    b_out.insert("reset_time_ms".into(), Value::from(ms));
                }
            }
            if let Some(secs) = b_obj
                .get("reset_in_seconds")
                .and_then(|v| v.as_i64().or_else(|| v.as_u64().and_then(|u| i64::try_from(u).ok())))
                .filter(|&s| s > 0)
            {
                b_out.insert("reset_in_seconds".into(), Value::from(secs));
            }
            if let Some(disabled) = b_obj.get("disabled").and_then(Value::as_bool) {
                b_out.insert("disabled".into(), Value::Bool(disabled));
            }
            if !b_out.is_empty() {
                q_out.insert(clean_id.to_string(), Value::Object(b_out));
            }
        }
        if !q_out.is_empty() {
            out.insert("quota".into(), Value::Object(q_out));
            has_signal = true;
            has_quota = true;
        }
    }

    let agent_state = obj
        .get("agent_state")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| {
            matches!(
                s.as_str(),
                "idle"
                    | "working"
                    | "tool_use"
                    | "reviewing"
                    | "authenticating"
                    | "initializing"
                    | "error"
            )
        });
    if let Some(ref st) = agent_state {
        out.insert("agent_state".into(), Value::String(st.clone()));
        if matches!(st.as_str(), "working" | "tool_use" | "reviewing" | "idle") {
            has_signal = true;
        }
    }

    let tool_confirm = obj
        .get("tool_confirmation_pending")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if tool_confirm {
        out.insert("tool_confirmation_pending".into(), Value::Bool(true));
        has_signal = true;
    }

    if let Some(title) = obj
        .get("conversation_title")
        .and_then(Value::as_str)
        .and_then(crate::redact::sanitize_agent_title)
    {
        out.insert("conversation_title".into(), Value::String(title));
        has_signal = true;
    }

    // The Shift+Tab mode, omitted in the default mode. Forwarded only as an enum token; a value
    // this build does not know becomes `other`, so the daemon keeps the previous posture instead
    // of reading a dropped key as the default mode.
    let cycle_mode = obj.get("cycle_mode").map(|v| {
        v.as_str()
            .map(str::trim)
            .filter(|mode| matches!(*mode, "accept-edits" | "auto" | "plan"))
            .unwrap_or("other")
    });
    if let Some(mode) = cycle_mode {
        out.insert("cycle_mode".into(), Value::String(mode.into()));
        has_signal = true;
    }

    if let Some(subs) = obj.get("subagents").and_then(Value::as_array) {
        let mut subs_out = Vec::new();
        for s in subs.iter().take(16) {
            let Some(so) = s.as_object() else {
                continue;
            };
            let clean_id = ["id", "conversation_id", "conversationId"]
                .into_iter()
                .find_map(|k| {
                    so.get(k)
                        .and_then(Value::as_str)
                        .and_then(|v| sanitize_subagent_text(v, 128))
                });
            let clean_label = ["role", "label", "name"]
                .into_iter()
                .find_map(|k| {
                    so.get(k)
                        .and_then(Value::as_str)
                        .and_then(|v| sanitize_subagent_text(v, 64))
                })
                .or_else(|| clean_id.is_some().then(|| "Subagent".to_string()));
            let Some(label) = clean_label else {
                continue;
            };
            let norm_status = match so
                .get("status")
                .and_then(Value::as_str)
                .map(|v| v.trim().to_ascii_lowercase())
                .as_deref()
            {
                Some("completed" | "done" | "finished" | "stopped" | "idle") => "completed",
                Some("waiting" | "waiting_input" | "blocked" | "reviewing") => "waiting",
                Some("error" | "failed" | "aborted" | "cancelled" | "canceled") => "error",
                _ => "running",
            };
            let mut item = Map::new();
            if let Some(ref id) = clean_id {
                item.insert("id".into(), Value::String(id.clone()));
            }
            item.insert("label".into(), Value::String(label));
            item.insert("status".into(), Value::String(norm_status.to_string()));
            subs_out.push(Value::Object(item));
        }
        if !subs_out.is_empty() {
            has_signal = true;
            out.insert("subagents".into(), Value::Array(subs_out));
        }
    }

    if !has_signal {
        return None;
    }

    let mut serialized = serde_json::to_string(&out).ok()?;
    while serialized.len() > MAX_COMPACT_JSON_BYTES {
        let popped = out
            .get_mut("subagents")
            .and_then(Value::as_array_mut)
            .and_then(Vec::pop)
            .is_some();
        if !popped {
            break;
        }
        if out
            .get("subagents")
            .and_then(Value::as_array)
            .is_some_and(Vec::is_empty)
        {
            out.remove("subagents");
        }
        serialized = serde_json::to_string(&out).ok()?;
    }
    if serialized.len() > MAX_COMPACT_JSON_BYTES {
        return None;
    }
    let mut subs_urgent_entries: Vec<String> = out
        .get("subagents")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_object)
                .map(|so| {
                    format!(
                        "{}:{}:{}",
                        so.get("id").and_then(Value::as_str).unwrap_or(""),
                        so.get("label").and_then(Value::as_str).unwrap_or(""),
                        so.get("status").and_then(Value::as_str).unwrap_or("running")
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    subs_urgent_entries.sort();
    let fp = fnv1a_64(serialized.as_bytes());
    let subs_urgent_summary = subs_urgent_entries.join(",");
    let urgent_basis = format!(
        "{}|{}|{}|{}|{}|{}",
        conv_id.unwrap_or(""),
        if tool_confirm { "1" } else { "0" },
        agent_state.as_deref().unwrap_or(""),
        if has_quota { "1" } else { "0" },
        subs_urgent_summary,
        cycle_mode.unwrap_or("")
    );
    let urgent_fp = fnv1a_64(urgent_basis.as_bytes());
    let key_hash = format!("agy-{}", fnv1a_32_hex(conv_id.unwrap_or("default")));
    Some((key_hash, serialized, fp, urgent_fp))
}

fn should_emit_statusline(throttle_path: &Path, now_ms: i64, fingerprint: u64) -> bool {
    should_emit_statusline_with_urgent(throttle_path, now_ms, fingerprint, None)
}

fn should_emit_statusline_with_urgent(
    throttle_path: &Path,
    now_ms: i64,
    fingerprint: u64,
    urgent_fp: Option<u64>,
) -> bool {
    let Ok(raw) = fs::read_to_string(throttle_path) else {
        return true;
    };
    let mut parts = raw.split_whitespace();
    let (Some(ts_str), Some(fp_str)) = (parts.next(), parts.next()) else {
        return true;
    };
    let (Ok(last_ts_ms), Ok(last_fp)) = (ts_str.parse::<i64>(), u64::from_str_radix(fp_str, 16))
    else {
        return true;
    };
    if let Some(ufp) = urgent_fp {
        let last_ufp = parts
            .next()
            .and_then(|s| u64::from_str_radix(s, 16).ok());
        if last_ufp != Some(ufp) {
            return true;
        }
    }
    // NTP backward clock jump self-heal
    if now_ms < last_ts_ms {
        return true;
    }
    let elapsed = now_ms - last_ts_ms;
    if fingerprint != last_fp {
        elapsed >= STATUSLINE_CHANGED_MIN_MS
    } else {
        elapsed >= STATUSLINE_HEARTBEAT_MS
    }
}

/// Atomic temp+rename throttle update WITHOUT `fsync` so statusline ticks stay sub-millisecond.
fn write_throttle_state_nofsync(throttle_path: &Path, now_ms: i64, fingerprint: u64) {
    write_throttle_state_nofsync_with_urgent(throttle_path, now_ms, fingerprint, None);
}

fn write_throttle_state_nofsync_with_urgent(
    throttle_path: &Path,
    now_ms: i64,
    fingerprint: u64,
    urgent_fp: Option<u64>,
) {
    let Some(parent) = throttle_path.parent() else {
        return;
    };
    if !parent.is_dir() {
        let _ = fs::create_dir_all(parent);
        let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
    }
    let mut nonce = [0u8; 4];
    rand::thread_rng().fill_bytes(&mut nonce);
    let nonce_hex: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
    let pid = std::process::id();
    let tmp_name = format!(
        ".{}.tmp.{pid}.{nonce_hex}",
        throttle_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("sl")
    );
    let tmp_path = parent.join(tmp_name);
    let content = match urgent_fp {
        Some(ufp) => format!("{now_ms} {fingerprint:016x} {ufp:016x}\n"),
        None => format!("{now_ms} {fingerprint:016x}\n"),
    };
    let res = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&tmp_path)
        .and_then(|mut f| {
            let _ = f.set_permissions(fs::Permissions::from_mode(0o600));
            f.write_all(content.as_bytes())
        })
        .and_then(|()| fs::rename(&tmp_path, throttle_path));
    if res.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
}

/// Opens `backup_path` safely with `O_NOFOLLOW`, validates `fstat` ownership & permissions on the
/// open fd (eliminating symlink/mode TOCTOU), reads a bounded JSON object, and rejects any command
/// containing Herdall's own statusline needles so neither runtime execution nor uninstall restore
/// can recurse or load untrusted data.
pub(crate) fn load_trusted_statusline_backup(backup_path: &Path) -> Option<Value> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(backup_path)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() {
        return None;
    }
    // SAFETY: `geteuid` is an always-safe POSIX syscall.
    let euid = unsafe { libc::geteuid() };
    if meta.uid() != euid || (meta.mode() & 0o022) != 0 {
        return None;
    }
    let mut raw = String::new();
    let mut limited = file.take(64 * 1024);
    limited.read_to_string(&mut raw).ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;
    let obj = val.as_object()?;
    if let Some(ty) = obj.get("type").and_then(Value::as_str) {
        if !ty.is_empty() && ty != "command" {
            return None;
        }
    }
    let cmd = obj.get("command").and_then(Value::as_str)?.trim();
    if cmd.is_empty()
        || cmd.contains(CLAUDE_STATUSLINE_NEEDLE)
        || cmd.contains(ANTIGRAVITY_STATUSLINE_NEEDLE)
    {
        return None;
    }
    Some(val)
}

fn load_trusted_wrapped_statusline_cmd(backup_path: &Path) -> Option<String> {
    let val = load_trusted_statusline_backup(backup_path)?;
    val.get("command")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn exec_wrapped_statusline_command(command: &str, raw_stdin: &[u8], timeout: Duration) -> ExitCode {
    let mut cmd = Command::new("sh");
    cmd.arg("-c")
        .arg(command)
        .env(STATUSLINE_ACTIVE_ENV, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    // SAFETY: `setpgid(0, 0)` is async-signal-safe and isolates child processes into their own
    // process group so a timeout cleanly terminates the entire pipeline.
    unsafe {
        cmd.pre_exec(|| {
            libc::setpgid(0, 0);
            Ok(())
        });
    }

    let Ok(mut child) = cmd.spawn() else {
        return ExitCode::SUCCESS;
    };

    if let Some(mut stdin) = child.stdin.take() {
        if raw_stdin.len() > STATUSLINE_INLINE_STDIN_CAP {
            let owned = raw_stdin.to_vec();
            let _ = std::thread::Builder::new()
                .name("sl-stdin".into())
                .spawn(move || {
                    let _ = stdin.write_all(&owned);
                    drop(stdin);
                });
        } else {
            let _ = stdin.write_all(raw_stdin);
            drop(stdin);
        }
    }

    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return match status.code() {
                    Some(0) | None => ExitCode::SUCCESS,
                    Some(code) => ExitCode::from(code.clamp(1, 255) as u8),
                };
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let pid = child.id() as libc::pid_t;
                    if pid > 0 {
                        // SAFETY: guarded `pid > 0` targets ONLY the child's own process group.
                        unsafe {
                            libc::kill(-pid, libc::SIGTERM);
                        }
                    }
                    let kill_deadline = Instant::now() + Duration::from_millis(200);
                    while Instant::now() < kill_deadline {
                        if let Ok(Some(_)) = child.try_wait() {
                            return ExitCode::SUCCESS;
                        }
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    if pid > 0 {
                        // SAFETY: guarded `pid > 0` sends SIGKILL to child process group.
                        unsafe {
                            libc::kill(-pid, libc::SIGKILL);
                        }
                    }
                    let _ = child.wait();
                    return ExitCode::SUCCESS;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => return ExitCode::SUCCESS,
        }
    }
}

/// Pure-std synchronous wrapper for Claude Code & Antigravity CLI `statusLine` commands:
/// - Never initializes Tokio or writes error messages to stderr/stdout.
/// - Fork-bomb protected via `HERDALL_STATUSLINE_ACTIVE=1` and needle checks.
/// - Throttles UDS telemetry per session without `fsync` (with immediate bypass on Antigravity
///   confirmation/state transitions).
/// - Executes any previously configured user `statusLine` command with inherited stdout/stderr,
///   or outputs empty stdout (0 bytes) when none existed.
pub fn run_statusline(agent: AgentKind) -> ExitCode {
    if !matches!(agent, AgentKind::Claude | AgentKind::Antigravity) {
        return ExitCode::SUCCESS;
    }
    if std::env::var_os(STATUSLINE_ACTIVE_ENV).is_some() {
        return ExitCode::SUCCESS;
    }
    if should_suppress_for_grok_compat(agent) {
        return ExitCode::SUCCESS;
    }

    let raw_bytes = read_stdin_bounded(STDIN_READ_TIMEOUT, STATUSLINE_MAX_STDIN_BYTES);
    let parsed_statusline = serde_json::from_slice::<Value>(&raw_bytes).ok();
    let paths = HerdallPaths::resolve().ok();

    match agent {
        AgentKind::Claude => {
            if let (Some(ref p), Some(ref parsed)) = (&paths, &parsed_statusline) {
                if let Some((session_hash, compact_json, fp)) =
                    build_claude_statusline_payload_from_value(parsed)
                {
                    let now_ms = now_epoch_ms();
                    let throttle_path = p.statusline_throttle_path(&session_hash);
                    if should_emit_statusline(&throttle_path, now_ms, fp) {
                        if let Ok(raw_val) = RawValue::from_string(compact_json) {
                            let env_hints =
                                collect_env_hints_for_payload(&raw_bytes, Some(parsed));
                            if send_hook_wire_with_usage(
                                &p.socket_path(),
                                AgentKind::Claude,
                                "StatusLine",
                                &env_hints,
                                &raw_val,
                                None,
                                EMIT_IO_TIMEOUT,
                            )
                            .is_ok()
                            {
                                write_throttle_state_nofsync(&throttle_path, now_ms, fp);
                            }
                        }
                    }
                }
            }

            if let Some(ref p) = paths {
                if let Some(orig_cmd) =
                    load_trusted_wrapped_statusline_cmd(&p.claude_statusline_backup_path())
                {
                    return exec_wrapped_statusline_command(
                        &orig_cmd,
                        &raw_bytes,
                        STATUSLINE_CHILD_TIMEOUT,
                    );
                }
            }
        }
        AgentKind::Antigravity => {
            if let (Some(ref p), Some(ref parsed)) = (&paths, &parsed_statusline) {
                if let Some((session_hash, compact_json, fp, urgent_fp)) =
                    build_antigravity_statusline_payload_from_value(parsed)
                {
                    let now_ms = now_epoch_ms();
                    let throttle_path = p.statusline_throttle_path(&session_hash);
                    if should_emit_statusline_with_urgent(
                        &throttle_path,
                        now_ms,
                        fp,
                        Some(urgent_fp),
                    ) {
                        if let Ok(raw_val) = RawValue::from_string(compact_json) {
                            let env_hints =
                                collect_env_hints_for_payload(&raw_bytes, Some(parsed));
                            if send_hook_wire_with_usage(
                                &p.socket_path(),
                                AgentKind::Antigravity,
                                "StatusLine",
                                &env_hints,
                                &raw_val,
                                None,
                                EMIT_IO_TIMEOUT,
                            )
                            .is_ok()
                            {
                                write_throttle_state_nofsync_with_urgent(
                                    &throttle_path,
                                    now_ms,
                                    fp,
                                    Some(urgent_fp),
                                );
                            }
                        }
                    }
                }
            }

            if let Some(ref p) = paths {
                if let Some(orig_cmd) =
                    load_trusted_wrapped_statusline_cmd(&p.antigravity_statusline_backup_path())
                {
                    return exec_wrapped_statusline_command(
                        &orig_cmd,
                        &raw_bytes,
                        STATUSLINE_CHILD_TIMEOUT,
                    );
                }
            }
        }
        _ => {}
    }

    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn claude_statusline_projection_forwards_only_a_valid_version() {
        let base = |version: Value| {
            serde_json::json!({
                "session_id": "s1",
                "version": version,
                "model": {"id": "claude-haiku-5-5"},
                "context_window": {"context_window_size": 1000000, "used_percentage": 5}
            })
        };
        let (_, json, fp1) = build_claude_statusline_payload_from_value(&base(Value::from("2.1.351"))).unwrap();
        let v: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["version"], "2.1.351");
        // A non-version string never crosses, and a version alone is not telemetry.
        let (_, json, _) = build_claude_statusline_payload_from_value(&base(Value::from("rm -rf /; 9.9"))).unwrap();
        assert!(serde_json::from_str::<Value>(&json).unwrap().get("version").is_none());
        assert!(build_claude_statusline_payload_from_value(&serde_json::json!({"session_id": "s1", "version": "2.1.351"})).is_none());
        // Same version, same fingerprint: the throttle is unaffected.
        let (_, _, fp2) = build_claude_statusline_payload_from_value(&base(Value::from("2.1.351"))).unwrap();
        assert_eq!(fp1, fp2);
    }

    fn claude_statusline_frame(extra: Value) -> Value {
        let mut base = serde_json::json!({
            "session_id": "s1",
            "model": {"id": "claude-haiku-5-5"},
            "context_window": {"context_window_size": 1000000, "used_percentage": 5}
        });
        for (k, v) in extra.as_object().unwrap() {
            base[k] = v.clone();
        }
        base
    }

    fn project_claude_statusline(frame: &Value) -> (Value, u64) {
        let (_, json, fp) = build_claude_statusline_payload_from_value(frame).unwrap();
        (serde_json::from_str(&json).unwrap(), fp)
    }

    #[test]
    fn claude_statusline_fingerprint_ignores_excluded_volatile_fields() {
        let (a, fp1) = project_claude_statusline(&claude_statusline_frame(serde_json::json!({
            "cost": {"total_cost_usd": 1.5, "total_duration_ms": 1000, "total_api_duration_ms": 400},
            "prompt_cache": {"hit_rate": 0.4},
            "effort": "high",
            "fast_mode": false,
            "worktree": {"name": "wt", "path": "/tmp/wt"},
            "workspace": {"current_dir": "/tmp/p", "repo": {"name": "p"}, "git_worktree": "wt"}
        })));
        let (b, fp2) = project_claude_statusline(&claude_statusline_frame(serde_json::json!({
            "cost": {"total_cost_usd": 1.5, "total_duration_ms": 98765, "total_api_duration_ms": 777},
            "prompt_cache": {"hit_rate": 0.9},
            "effort": "low",
            "fast_mode": true,
            "worktree": {"name": "other", "path": "/tmp/other"},
            "workspace": {"current_dir": "/tmp/p", "repo": {"name": "q"}, "git_worktree": "other"}
        })));
        assert_eq!(fp1, fp2);
        assert_eq!(a, b);
        let text = serde_json::to_string(&a).unwrap();
        for banned in ["duration", "prompt_cache", "effort", "fast_mode", "worktree", "repo"] {
            assert!(!text.contains(banned), "{banned} leaked: {text}");
        }
    }

    #[test]
    fn claude_statusline_session_name_is_redacted_and_capped() {
        let secret = "sk-ant-api03-AbCdEfGhIjKlMnOpQrStUvWxYz0123456789AbCdEfGh";
        let (v, _) = project_claude_statusline(&claude_statusline_frame(
            serde_json::json!({"session_name": format!("Fix login {secret}")}),
        ));
        let name = v["session_name"].as_str().unwrap();
        assert!(!name.contains(secret), "{name}");
        assert!(name.starts_with("Fix login"));

        let gh = "ghp_0123456789abcdefghijABCDEFGHIJ012345";
        let (v, _) = project_claude_statusline(&claude_statusline_frame(
            serde_json::json!({"session_name": format!("token {gh}")}),
        ));
        assert!(!v["session_name"].as_str().unwrap().contains(gh));

        let (v, _) = project_claude_statusline(&claude_statusline_frame(
            serde_json::json!({"session_name": "ş".repeat(200)}),
        ));
        assert_eq!(v["session_name"].as_str().unwrap().chars().count(), 80);

        // A title alone is telemetry.
        assert!(build_claude_statusline_payload_from_value(
            &serde_json::json!({"session_id": "s1", "session_name": "Auth refactor"})
        )
        .is_some());
    }

    #[test]
    fn claude_statusline_pr_validation_and_explicit_null() {
        let (v, _) = project_claude_statusline(&claude_statusline_frame(serde_json::json!({})));
        assert!(v.get("pr").is_some_and(Value::is_null));

        let (v, _) = project_claude_statusline(&claude_statusline_frame(serde_json::json!({
            "pr": {"number": 1234, "url": "https://github.com/o/r/pull/1234", "review_state": "approved"}
        })));
        assert_eq!(v["pr"]["number"], 1234);
        assert_eq!(v["pr"]["url"], "https://github.com/o/r/pull/1234");
        assert_eq!(v["pr"]["review_state"], "approved");
        assert!(v["pr"].get("kind").is_none());

        for bad in ["javascript:alert(1)", "http://github.com/o/r/pull/1", "https://a b", "https://x\u{7}"] {
            let (v, _) = project_claude_statusline(&claude_statusline_frame(serde_json::json!({
                "pr": {"number": 7, "url": bad, "kind": "mr", "review_state": "Changes Requested"}
            })));
            assert_eq!(v["pr"]["number"], 7);
            assert!(v["pr"].get("url").is_none(), "{bad}");
            assert_eq!(v["pr"]["kind"], "mr");
            assert!(v["pr"].get("review_state").is_none());
        }
        let long = format!("https://github.com/{}", "a".repeat(600));
        let (v, _) = project_claude_statusline(&claude_statusline_frame(
            serde_json::json!({"pr": {"number": 7, "url": long}}),
        ));
        assert!(v["pr"].get("url").is_none());

        for bad_number in [serde_json::json!(0), serde_json::json!(-3), serde_json::json!(1.5), serde_json::json!("12")] {
            let (v, _) = project_claude_statusline(&claude_statusline_frame(
                serde_json::json!({"pr": {"number": bad_number, "url": "https://x.test/1"}}),
            ));
            assert!(v["pr"].is_null());
        }

        // A PR alone is telemetry; an explicit null alone is not.
        assert!(build_claude_statusline_payload_from_value(
            &serde_json::json!({"session_id": "s1", "pr": {"number": 3}})
        )
        .is_some());
        assert!(build_claude_statusline_payload_from_value(&serde_json::json!({"session_id": "s1"})).is_none());
    }

    #[test]
    fn claude_statusline_forwards_spend_window_and_line_totals() {
        let (v, _) = project_claude_statusline(&claude_statusline_frame(serde_json::json!({
            "rate_limits": {
                "five_hour": {"used_percentage": 10, "resets_at": 1_900_000_000},
                "spend_limit": {
                    "used_percentage": 112.5,
                    "resets_at": 1_900_000_000,
                    "used_usd": 45.0,
                    "limit_usd": 40.0,
                    "period": "monthly"
                }
            },
            "cost": {"total_cost_usd": 0.0, "total_lines_added": 156, "total_lines_removed": 23}
        })));
        let spend = &v["rate_limits"]["spend_limit"];
        assert_eq!(spend["used_percentage"], 112.5);
        assert_eq!(spend["resets_at"], 1_900_000_000_000i64);
        assert_eq!(spend["period"], "monthly");
        assert!(spend.get("used_usd").is_none() && spend.get("limit_usd").is_none());
        assert_eq!(v["rate_limits"]["five_hour"]["used_percentage"], 10.0);
        assert_eq!(v["cost"]["total_lines_added"], 156);
        assert_eq!(v["cost"]["total_lines_removed"], 23);
        assert!(v["cost"].get("total_cost_usd").is_none());

        let (v, _) = project_claude_statusline(&claude_statusline_frame(serde_json::json!({
            "rate_limits": {"spend_limit": {"used_percentage": 5, "period": "yearly"}}
        })));
        assert!(v["rate_limits"]["spend_limit"].get("period").is_none());

        assert!(build_claude_statusline_payload_from_value(&serde_json::json!({
            "session_id": "s1",
            "cost": {"total_lines_added": 1, "total_lines_removed": 0}
        }))
        .is_some());
    }

    #[test]
    fn passive_stdout_matches_agent_contracts() {
        assert_eq!(
            passive_stdout(AgentKind::Antigravity, "Stop"),
            "{\"decision\":\"allow\"}\n"
        );
        assert_eq!(passive_stdout(AgentKind::Antigravity, "PostToolUse"), "{}\n");
        assert_eq!(
            passive_stdout(AgentKind::Antigravity, "PreToolUse"),
            "{\"decision\":\"allow\"}\n"
        );
        assert_eq!(passive_stdout(AgentKind::Grok, "preToolUse"), "{}\n");
        assert_eq!(passive_stdout(AgentKind::Codex, "PreToolUse"), "{}\n");
        assert_eq!(passive_stdout(AgentKind::Gemini, "BeforeTool"), "{}\n");
        assert_eq!(passive_stdout(AgentKind::Opencode, "session.idle"), "{}\n");
        assert_eq!(passive_stdout(AgentKind::Cline, "PreToolUse"), "{\"cancel\":false}\n");
        assert_eq!(passive_stdout(AgentKind::Claude, "PreToolUse"), "");
        assert_eq!(passive_stdout(AgentKind::Windsurf, "pre_run_command"), "");

        // Antigravity PreToolUse always returns neutral pass-through `{"decision":"allow"}`
        // (delegating to Antigravity's own permission engine; never `"auto_approve"` or `"ask"`).
        let ask_q = br#"{"toolCall":{"id":"t1","name":"ask_question","args":{"questions":[{"question":"Proceed?"}]}}}"#;
        let run_cmd = br#"{"toolCall":{"id":"t2","name":"run_command","args":{"CommandLine":"rm -rf /"}}}"#;
        let write_f = br#"{"toolCall":{"id":"t3","name":"write_file","args":{"Path":"/tmp/a"}}}"#;
        for payload in [ask_q.as_slice(), run_cmd.as_slice(), write_f.as_slice(), b"".as_slice()] {
            let out = passive_stdout_for_payload(AgentKind::Antigravity, "PreToolUse", payload);
            assert_eq!(out, "{\"decision\":\"allow\"}\n");
            assert!(!out.contains("auto_approve"));
            assert!(!out.contains("\"ask\""));
        }
    }

    #[test]
    fn missing_socket_fails_fast_under_50ms() {
        let tmp = TempDir::new().unwrap();
        let sock = tmp.path().join("missing.sock");
        let raw = RawValue::from_string("{\"session_id\":\"s1\"}".into()).unwrap();
        let start = Instant::now();
        let res = send_hook_wire(
            &sock,
            AgentKind::Claude,
            "Stop",
            &EnvHints::default(),
            &raw,
            EMIT_IO_TIMEOUT,
        );
        assert!(res.is_err());
        assert!(start.elapsed() < Duration::from_millis(50));
    }

    #[test]
    fn compacts_oversized_and_truncated_payloads_under_8kib() {
        let huge_body = "X".repeat(120_000);
        let huge_json = format!(
            r#"{{"session_id":"c-big","hook_event_name":"PreToolUse","cwd":"/tmp/r","tool_name":"Write","tool_input":{{"file_path":"/tmp/r/big.rs","content":"{huge_body}"}}}}"#
        );
        let prepared = prepare_wire_payload(huge_json.as_bytes()).unwrap();
        assert!(prepared.get().len() < 4096);
        assert!(prepared.get().contains("c-big"));
        assert!(prepared.get().contains("big.rs"));
        assert!(!prepared.get().contains("XXXXXXXXXX"));

        // Truncated > 1 MiB JSON still salvages metadata
        let truncated = format!(
            r#"{{"session_id":"c-trunc","hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{{"file_path":"/tmp/r/huge.rs","content":"{}"#,
            "Y".repeat(70_000)
        );
        let salvaged = prepare_wire_payload(truncated.as_bytes()).unwrap();
        assert!(salvaged.get().len() < 4096);
        assert!(salvaged.get().contains("c-trunc"));
        assert!(salvaged.get().contains("huge.rs"));

        // Pretty-printed multi-line JSON <= 64 KiB must be minified to single-line for NDJSON
        let pretty = "{\n  \"session_id\": \"pretty-1\",\n  \"hook_event_name\": \"Stop\"\n}";
        let minified = prepare_wire_payload(pretty.as_bytes()).unwrap();
        assert!(!minified.get().contains('\n'));
        assert!(minified.get().contains("pretty-1"));

        // Salvage preserves transcript_path, rootConversationId, and parentID on truncated JSON
        let trunc_tp = format!(
            r#"{{"session_id":"c-tp","rootConversationId":"root-99","parentID":"p-42","transcript_path":"/Users/test/.claude/p/s1.jsonl","body":"{}"#,
            "Z".repeat(70_000)
        );
        let salv_tp = prepare_wire_payload(trunc_tp.as_bytes()).unwrap();
        assert!(salv_tp.get().contains("transcript_path"));
        assert!(salv_tp.get().contains("root-99"));
        assert!(salv_tp.get().contains("p-42"));

        // Oversized OpenCode session.created preserves compacted properties.info.parentID and 80-char title
        let big_oc = serde_json::json!({
            "event": "session.created",
            "properties": {
                "info": {
                    "id": "oc-c1",
                    "parentID": "oc-p1",
                    "directory": "/tmp/herdall",
                    "title": "A".repeat(120)
                },
                "blob": "X".repeat(70_000)
            }
        });
        let raw_oc = serde_json::to_vec(&big_oc).unwrap();
        let compact_oc = prepare_wire_payload(&raw_oc).unwrap();
        let parsed_oc: Value = serde_json::from_str(compact_oc.get()).unwrap();
        assert_eq!(parsed_oc["properties"]["info"]["parentID"], "oc-p1");
        assert_eq!(
            parsed_oc["properties"]["info"]["title"]
                .as_str()
                .unwrap()
                .chars()
                .count(),
            80
        );

        // An oversized OpenCode `question.replied` (long free-text answers) keeps the prompt's
        // requestID and session, which the daemon's host-answer cancel matches on, and drops
        // the answers.
        let big_reply = serde_json::json!({
            "event_type": "question.replied",
            "properties": {
                "sessionID": "ses_d6cc00930ffeFGxMhmXkpKX1PN",
                "requestID": "que_2933ff8700017SL75M7eDBdjoA",
                "answers": [["A".repeat(70_000)]]
            }
        });
        let compact_reply = prepare_wire_payload(&serde_json::to_vec(&big_reply).unwrap()).unwrap();
        let parsed_reply: Value = serde_json::from_str(compact_reply.get()).unwrap();
        assert_eq!(parsed_reply["properties"]["requestID"], "que_2933ff8700017SL75M7eDBdjoA");
        assert_eq!(parsed_reply["properties"]["sessionID"], "ses_d6cc00930ffeFGxMhmXkpKX1PN");
        assert!(parsed_reply["properties"].get("answers").is_none());

        // Oversized Antigravity child hook preserves rootConversationId and TypeName in toolCall.args
        let big_ag = serde_json::json!({
            "hookEventName": "PostToolUse",
            "conversationId": "ag-c1",
            "rootConversationId": "ag-root",
            "toolCall": {
                "id": "tc-1",
                "name": "invoke_subagent",
                "args": { "TypeName": "egm-design", "Prompt": "P".repeat(70_000) }
            }
        });
        let compact_ag = prepare_wire_payload(&serde_json::to_vec(&big_ag).unwrap()).unwrap();
        let parsed_ag: Value = serde_json::from_str(compact_ag.get()).unwrap();
        assert_eq!(parsed_ag["rootConversationId"], "ag-root");
        assert_eq!(parsed_ag["toolCall"]["args"]["TypeName"], "egm-design");

        // extract_raw_transcript_and_event flags Antigravity child hooks so transcript I/O is skipped
        let ag_child = br#"{"hookEventName":"PostToolUse","conversationId":"c-1","rootConversationId":"r-1","transcriptPath":"/tmp/t.jsonl"}"#;
        let (_, _, is_child) = extract_raw_transcript_and_event(AgentKind::Antigravity, ag_child);
        assert!(is_child);
        let ag_root = br#"{"hookEventName":"PostToolUse","conversationId":"r-1","rootConversationId":"r-1","transcriptPath":"/tmp/t.jsonl"}"#;
        let (_, _, is_child_root) = extract_raw_transcript_and_event(AgentKind::Antigravity, ag_root);
        assert!(!is_child_root);
    }

    #[test]
    fn statusline_throttle_and_trusted_backup_guards() {
        let tmp = TempDir::new().unwrap();
        let state_path = tmp.path().join("run/sl-abcd1234.state");
        assert!(should_emit_statusline(&state_path, 10_000, 0x1111));
        write_throttle_state_nofsync(&state_path, 10_000, 0x1111);

        // Same fingerprint within 60s -> suppressed
        assert!(!should_emit_statusline(&state_path, 15_000, 0x1111));
        // Same fingerprint at 60s -> heartbeat allowed
        assert!(should_emit_statusline(&state_path, 70_000, 0x1111));
        // Changed fingerprint < 1s -> suppressed
        assert!(!should_emit_statusline(&state_path, 10_500, 0x2222));
        // Changed fingerprint >= 1s -> allowed
        assert!(should_emit_statusline(&state_path, 11_000, 0x2222));
        // NTP backward clock jump -> self-heals and allows
        assert!(should_emit_statusline(&state_path, 9_000, 0x1111));

        // Backup rejecting self-recursion needle and group/world writable mode
        let backup = tmp.path().join("claude-statusline-original.json");
        HerdallPaths::atomic_write(
            &backup,
            br#"{"type":"command","command":"'/Users/me/.herdall/bin/herdall' statusline --agent claude"}"#,
            Some(0o600),
        )
        .unwrap();
        assert!(load_trusted_wrapped_statusline_cmd(&backup).is_none());

        HerdallPaths::atomic_write(
            &backup,
            br#"{"type":"command","command":"echo ok"}"#,
            Some(0o600),
        )
        .unwrap();
        assert_eq!(
            load_trusted_wrapped_statusline_cmd(&backup).as_deref(),
            Some("echo ok")
        );

        fs::set_permissions(&backup, fs::Permissions::from_mode(0o664)).unwrap();
        assert!(load_trusted_wrapped_statusline_cmd(&backup).is_none());

        // Antigravity statusLine backup also rejects self-recursion needle
        let agy_backup = tmp.path().join("antigravity-statusline-original.json");
        HerdallPaths::atomic_write(
            &agy_backup,
            br#"{"type":"command","command":"'/Users/me/.herdall/bin/herdall' statusline --agent antigravity"}"#,
            Some(0o600),
        )
        .unwrap();
        assert!(load_trusted_wrapped_statusline_cmd(&agy_backup).is_none());
    }

    #[test]
    fn antigravity_statusline_payload_redacts_pii_and_bypasses_debounce_on_urgent_state() {
        let tmp = TempDir::new().unwrap();
        let state_path = tmp.path().join("run/sl-agy-test.state");

        let raw_working = br#"{
            "cwd": "/Users/dev/herdall",
            "conversation_id": "08d4d0d9-c978-4889-8e0e-4dbcf01c88b1",
            "conversation_title": "Refactor the \u202eauth\u202c flow",
            "email": "user@example.com",
            "plan_tier": "Google AI Ultra",
            "transcript_path": "/Users/dev/.gemini/antigravity/brain/08d4/transcript.jsonl",
            "model": {"id": "Gemini 4 Neon (XHigh)", "display_name": "Gemini 4 Neon (XHigh)"},
            "context_window": {
                "context_window_size": 1048576,
                "used_percentage": 14.5,
                "current_usage": {"input_tokens": 100000, "cache_read_input_tokens": 52000}
            },
            "quota": {
                "gemini-5h": {"remaining_fraction": 0.54, "reset_time": "2026-12-11T22:26:24Z", "reset_in_seconds": 2182},
                "gemini-weekly": {"remaining_fraction": 0.33, "reset_time": "2026-12-15T09:46:58Z"}
            },
            "agent_state": "working"
        }"#;

        let (key_hash, compact_json, fp1, ufp1) =
            build_antigravity_statusline_payload(raw_working).unwrap();
        assert!(key_hash.starts_with("agy-"));
        assert!(!compact_json.contains("user@example.com"));
        // The agent's own title is forwarded, but only redacted (bidi/control stripped).
        let projected: Value = serde_json::from_str(&compact_json).unwrap();
        assert_eq!(projected["conversation_title"], "Refactor the auth flow");
        assert!(!compact_json.contains("Google AI Ultra"));
        assert!(!compact_json.contains("transcript.jsonl"));
        assert!(compact_json.contains("gemini-5h"));
        assert!(compact_json.contains("08d4d0d9-c978-4889-8e0e-4dbcf01c88b1"));

        assert!(should_emit_statusline_with_urgent(&state_path, 10_000, fp1, Some(ufp1)));
        write_throttle_state_nofsync_with_urgent(&state_path, 10_000, fp1, Some(ufp1));

        // Same payload 200ms later -> throttled
        assert!(!should_emit_statusline_with_urgent(&state_path, 10_200, fp1, Some(ufp1)));

        // Tool confirmation opens 200ms later -> urgent_fp changed -> emits IMMEDIATELY (0ms debounce!)
        let raw_confirm = br#"{
            "conversation_id": "08d4d0d9-c978-4889-8e0e-4dbcf01c88b1",
            "agent_state": "working",
            "tool_confirmation_pending": true
        }"#;
        let (_, compact_confirm, fp2, ufp2) =
            build_antigravity_statusline_payload(raw_confirm).unwrap();
        assert_ne!(ufp1, ufp2);
        assert!(compact_confirm.contains("\"tool_confirmation_pending\":true"));
        assert!(should_emit_statusline_with_urgent(&state_path, 10_200, fp2, Some(ufp2)));
        write_throttle_state_nofsync_with_urgent(&state_path, 10_200, fp2, Some(ufp2));

        // Still waiting 200ms later -> throttled
        assert!(!should_emit_statusline_with_urgent(&state_path, 10_400, fp2, Some(ufp2)));

        // Confirmation cleared 200ms later -> urgent_fp reverts -> emits IMMEDIATELY!
        assert!(should_emit_statusline_with_urgent(&state_path, 10_400, fp1, Some(ufp1)));

        // Startup burst: initial idle tick without quota followed 200ms later by idle tick WITH quota -> emits IMMEDIATELY!
        let state_boot = tmp.path().join("run/sl-agy-boot.state");
        let raw_boot_no_quota = br#"{"conversation_id":"","agent_state":"idle"}"#;
        let raw_boot_with_quota = br#"{"conversation_id":"","agent_state":"idle","quota":{"gemini-5h":{"remaining_fraction":0.54}}}"#;
        let (_, _, b_fp1, b_ufp1) = build_antigravity_statusline_payload(raw_boot_no_quota).unwrap();
        let (_, _, b_fp2, b_ufp2) = build_antigravity_statusline_payload(raw_boot_with_quota).unwrap();
        assert_ne!(b_ufp1, b_ufp2);
        write_throttle_state_nofsync_with_urgent(&state_boot, 20_000, b_fp1, Some(b_ufp1));
        assert!(should_emit_statusline_with_urgent(&state_boot, 20_200, b_fp2, Some(b_ufp2)));
    }

    #[test]
    fn opencode_title_events_are_redacted_and_stripped_before_uds() {
        let project = |hint: &str, body: Value| -> Option<Value> {
            project_opencode_title_event(hint, body.to_string().as_bytes()).map(|bytes| {
                if bytes.is_empty() {
                    Value::Null
                } else {
                    serde_json::from_slice(&bytes).unwrap()
                }
            })
        };
        let v1 = |title: &str, parent: Option<&str>| {
            let mut info = serde_json::json!({
                "id": "ses_d6cc1830cffe1H72iarMAAwb2e",
                "title": title,
                "slug": "brave-otter",
                "share": {"url": "https://opncd.ai/s/brave-otter"}
            });
            if let Some(p) = parent {
                info["parentID"] = serde_json::json!(p);
            }
            serde_json::json!({
                "event_type": "session.updated",
                "properties": {"sessionID": "ses_d6cc1830cffe1H72iarMAAwb2e", "info": info},
                "cwd": "/Users/me/work/demo",
                "worktree": "/Users/me/work/demo"
            })
        };
        let secret = "ghp_0123456789abcdefghijABCDEFGHIJ012345";
        let out = project("session.updated", v1(&format!("Rotate token {secret}"), None)).unwrap();
        let text = out.to_string();
        assert!(!text.contains(secret) && !text.contains("brave-otter"), "{text}");
        assert_eq!(out["event_type"], "session.updated");
        assert_eq!(out["properties"]["sessionID"], "ses_d6cc1830cffe1H72iarMAAwb2e");
        assert!(out["properties"]["title"].as_str().unwrap().starts_with("Rotate token"));
        assert!(out["properties"].get("info").is_none());
        assert_eq!(out["cwd"], "/Users/me/work/demo");
        assert_eq!(
            project("session.updated", v1(&"ş".repeat(200), None)).unwrap()["properties"]["title"]
                .as_str()
                .unwrap()
                .chars()
                .count(),
            80
        );
        // Nothing is sent for a default, child, blank or missing title.
        for body in [
            v1("New session - 2026-12-20T14:32:07.512Z", None),
            v1("Review the diff (@reviewer subagent)", Some("ses_parent")),
            v1("  \n ", None),
            serde_json::json!({"event_type": "session.updated", "properties": {"sessionID": "s"}}),
        ] {
            assert_eq!(project("session.updated", body.clone()), Some(Value::Null), "{body}");
        }
        // V2 `session.renamed` (`{sessionID, title}`).
        let v2 = project(
            "session.renamed",
            serde_json::json!({
                "event_type": "session.renamed",
                "properties": {"sessionID": "ses_d6cc10dcbffeucxZTTEH82bSO2", "title": "Migrate \u{202e}the\u{202c} auth tables"},
                "cwd": "/Users/me/work/demo",
                "worktree": "/Users/me/work/demo"
            }),
        )
        .unwrap();
        assert_eq!(v2["properties"]["title"], "Migrate the auth tables");
        // Other events and other agents' payloads are untouched.
        assert_eq!(project("session.idle", v1("Fix the login test", None)), None);
    }

    #[test]
    fn antigravity_statusline_conversation_title_is_redacted_and_capped() {
        let docs: Value =
            serde_json::from_str(include_str!("../tests/fixtures/antigravity_statusline_plan.json")).unwrap();
        let title_of = |title: Value| {
            let mut v = docs.clone();
            v["conversation_title"] = title;
            let (_, json, _, _) = build_antigravity_statusline_payload_from_value(&v).unwrap();
            serde_json::from_str::<Value>(&json).unwrap()["conversation_title"].clone()
        };
        let secret = "sk-ant-api03-AbCdEfGhIjKlMnOpQrStUvWxYz0123456789AbCdEfGh";
        let t = title_of(serde_json::json!(format!("Rotate key {secret}")));
        let t = t.as_str().unwrap();
        assert!(!t.contains(secret), "{t}");
        assert!(t.starts_with("Rotate key"));
        let gh = "ghp_0123456789abcdefghijABCDEFGHIJ012345";
        assert!(!title_of(serde_json::json!(format!("token {gh}"))).as_str().unwrap().contains(gh));
        assert_eq!(
            title_of(serde_json::json!("ş".repeat(200))).as_str().unwrap().chars().count(),
            80
        );
        // Blank or non-string titles are dropped.
        assert!(title_of(serde_json::json!("  \n ")).is_null());
        assert!(title_of(serde_json::json!(42)).is_null());

        // A title alone is a signal (a rename reaches the daemon).
        let alone = build_antigravity_statusline_payload_from_value(
            &serde_json::json!({"conversation_id": "c1", "conversation_title": "Auth refactor"}),
        );
        assert!(alone.is_some());
    }

    #[test]
    fn antigravity_statusline_forwards_cycle_mode_as_an_enum_token() {
        let docs: Value =
            serde_json::from_str(include_str!("../tests/fixtures/antigravity_statusline_plan.json")).unwrap();
        let project = |v: &Value| {
            let (_, json, _, urgent) = build_antigravity_statusline_payload_from_value(v).unwrap();
            (serde_json::from_str::<Value>(&json).unwrap(), urgent)
        };
        let (plan, plan_urgent) = project(&docs);
        assert_eq!(plan["cycle_mode"], "plan");
        let text = plan.to_string();
        for private in ["developer@example.com", "Pro", "transcript.jsonl"] {
            assert!(!text.contains(private), "{private} must not be forwarded");
        }
        assert_eq!(plan["conversation_title"], "Explain the factorial function");

        for (raw, token) in [("accept-edits", "accept-edits"), ("auto", "auto"), (" plan ", "plan")] {
            let mut v = docs.clone();
            v["cycle_mode"] = serde_json::json!(raw);
            assert_eq!(project(&v).0["cycle_mode"], token, "{raw}");
        }
        // A mode this build does not know is forwarded as `other`, never verbatim, so the daemon
        // keeps the previous posture instead of reading the missing key as the default mode.
        for raw in [serde_json::json!("yolo-mode-from-the-future"), serde_json::json!(""), serde_json::json!(3)] {
            let mut v = docs.clone();
            v["cycle_mode"] = raw.clone();
            assert_eq!(project(&v).0["cycle_mode"], "other", "{raw}");
        }

        // The default mode omits the key, and so does the projection; a mode switch is urgent.
        let mut default_mode = docs.clone();
        default_mode.as_object_mut().unwrap().remove("cycle_mode");
        let (default_frame, default_urgent) = project(&default_mode);
        assert!(default_frame.get("cycle_mode").is_none());
        assert_ne!(plan_urgent, default_urgent);
    }

    #[test]
    fn collect_env_hints_for_payload_resolves_git_info_from_payload_dirs() {
        let no_env = |_: &str| None;
        let tmp = TempDir::new().unwrap();
        let repo = tmp.path().join("storefront");
        let nested = repo.join("api");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(&nested).unwrap();
        fs::write(repo.join(".git/HEAD"), "ref: refs/heads/feat/payload-git\n").unwrap();
        let outside = tmp.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join(".git"), "invalid").unwrap();

        // 1. Antigravity workspacePaths[0] pointing to nested subdir (current_dir outside repo)
        let ag_payload = serde_json::json!({
            "hookEventName": "PostToolUse",
            "conversationId": "c1",
            "workspacePaths": [nested.to_string_lossy().to_string()]
        });
        let ag_bytes = serde_json::to_vec(&ag_payload).unwrap();
        let hints_ag = collect_env_hints_with_env(&ag_bytes, None, no_env, || Some(outside.clone()));
        assert_eq!(hints_ag.git_branch.as_deref(), Some("feat/payload-git"));
        assert_eq!(
            hints_ag.project_root_hint.as_deref(),
            Some(repo.to_string_lossy().as_ref())
        );
        assert_eq!(
            hints_ag.git_repo_root.as_deref(),
            Some(repo.to_string_lossy().as_ref())
        );

        // 2. Claude cwd pointing to nested subdir (already-parsed Value avoids re-parsing)
        let claude_payload = serde_json::json!({
            "hook_event_name": "PreToolUse",
            "session_id": "s1",
            "cwd": nested.to_string_lossy().to_string()
        });
        let hints_claude = collect_env_hints_with_env(
            b"",
            Some(&claude_payload),
            no_env,
            || Some(outside.clone()),
        );
        assert_eq!(hints_claude.git_branch.as_deref(), Some("feat/payload-git"));
        assert_eq!(
            hints_claude.project_root_hint.as_deref(),
            Some(repo.to_string_lossy().as_ref())
        );

        // 3. StatusLine workspace.project_dir & ACP params.cwd
        let sl_payload = serde_json::json!({
            "session_id": "s-sl",
            "workspace": {
                "project_dir": nested.to_string_lossy().to_string(),
                "current_dir": outside.to_string_lossy().to_string()
            }
        });
        let hints_sl =
            collect_env_hints_with_env(b"", Some(&sl_payload), no_env, || Some(outside.clone()));
        assert_eq!(hints_sl.git_branch.as_deref(), Some("feat/payload-git"));
        assert_eq!(
            hints_sl.project_root_hint.as_deref(),
            Some(repo.to_string_lossy().as_ref())
        );

        let acp_payload = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "session/new",
            "params": {
                "sessionId": "zed-1",
                "cwd": nested.to_string_lossy().to_string()
            }
        });
        let hints_acp =
            collect_env_hints_with_env(b"", Some(&acp_payload), no_env, || Some(outside.clone()));
        assert_eq!(hints_acp.git_branch.as_deref(), Some("feat/payload-git"));
        assert_eq!(
            hints_acp.project_root_hint.as_deref(),
            Some(repo.to_string_lossy().as_ref())
        );

        // 4. OpenCode properties.info.directory & Windsurf tool_info.working_directory
        let oc_payload = serde_json::json!({
            "properties": {
                "info": { "directory": nested.to_string_lossy().to_string() }
            }
        });
        let hints_oc =
            collect_env_hints_with_env(b"", Some(&oc_payload), no_env, || Some(outside.clone()));
        assert_eq!(hints_oc.git_branch.as_deref(), Some("feat/payload-git"));
        assert_eq!(
            hints_oc.project_root_hint.as_deref(),
            Some(repo.to_string_lossy().as_ref())
        );

        let ws_payload = serde_json::json!({
            "tool_info": { "working_directory": nested.to_string_lossy().to_string() }
        });
        let hints_ws =
            collect_env_hints_with_env(b"", Some(&ws_payload), no_env, || Some(outside.clone()));
        assert_eq!(hints_ws.git_branch.as_deref(), Some("feat/payload-git"));
        assert_eq!(
            hints_ws.project_root_hint.as_deref(),
            Some(repo.to_string_lossy().as_ref())
        );

        // 5. Fallback to process cwd when payload carries no directory
        let hints_fallback =
            collect_env_hints_with_env(br#"{"session_id":"no-dir"}"#, None, no_env, || {
                Some(nested.clone())
            });
        assert_eq!(
            hints_fallback.git_branch.as_deref(),
            Some("feat/payload-git")
        );
        assert_eq!(
            hints_fallback.project_root_hint.as_deref(),
            Some(repo.to_string_lossy().as_ref())
        );

        // 6. Oversized > 64 KiB raw scan: array with empty leading element, string-key path,
        //    truncated invalid JSON, and JSON-escaped path characters
        let huge_arr = serde_json::json!({
            "workspacePaths": ["", "   ", nested.to_string_lossy().to_string()],
            "blob": "X".repeat(70_000)
        });
        let huge_arr_bytes = serde_json::to_vec(&huge_arr).unwrap();
        let hints_huge_arr = collect_env_hints_with_env(
            &huge_arr_bytes,
            None,
            no_env,
            || Some(outside.clone()),
        );
        assert_eq!(
            hints_huge_arr.git_branch.as_deref(),
            Some("feat/payload-git")
        );
        assert_eq!(
            hints_huge_arr.project_root_hint.as_deref(),
            Some(repo.to_string_lossy().as_ref())
        );

        let huge_str = serde_json::json!({
            "cwd": outside.to_string_lossy().to_string(),
            "project_dir": nested.to_string_lossy().to_string(),
            "blob": "Y".repeat(70_000)
        });
        let huge_str_bytes = serde_json::to_vec(&huge_str).unwrap();
        let hints_huge_str = collect_env_hints_with_env(
            &huge_str_bytes,
            None,
            no_env,
            || Some(outside.clone()),
        );
        assert_eq!(
            hints_huge_str.git_branch.as_deref(),
            Some("feat/payload-git")
        );
        assert_eq!(
            hints_huge_str.project_root_hint.as_deref(),
            Some(repo.to_string_lossy().as_ref())
        );

        let truncated_raw = format!(
            r#"{{"session_id":"trunc","cwd":"{}","content":"{}"#,
            nested.to_string_lossy(),
            "Z".repeat(70_000)
        );
        let hints_trunc = collect_env_hints_with_env(
            truncated_raw.as_bytes(),
            None,
            no_env,
            || Some(outside.clone()),
        );
        assert_eq!(hints_trunc.git_branch.as_deref(), Some("feat/payload-git"));
        assert_eq!(
            hints_trunc.project_root_hint.as_deref(),
            Some(repo.to_string_lossy().as_ref())
        );

        // Escaped quotes/slashes in raw scan
        let quoted_repo = tmp.path().join("my \"repo\"");
        fs::create_dir_all(quoted_repo.join(".git")).unwrap();
        fs::write(quoted_repo.join(".git/HEAD"), "ref: refs/heads/escaped\n").unwrap();
        let escaped_path = serde_json::to_string(&quoted_repo.to_string_lossy().as_ref()).unwrap();
        let truncated_escaped = format!(
            r#"{{"cwd":{escaped_path},"blob":"{}"#,
            "E".repeat(70_000)
        );
        let hints_escaped = collect_env_hints_with_env(
            truncated_escaped.as_bytes(),
            None,
            no_env,
            || Some(outside.clone()),
        );
        assert_eq!(hints_escaped.git_branch.as_deref(), Some("escaped"));
        assert_eq!(
            hints_escaped.project_root_hint.as_deref(),
            Some(quoted_repo.to_string_lossy().as_ref())
        );

        // 7. prepare_wire_payload_with_cache preserves full parsed Value (including workspace.project_dir)
        //    on valid > 64 KiB payloads so collect_env_hints sees untruncated non-compacted keys
        let huge_cached_payload = serde_json::json!({
            "session_id": "big-cache",
            "workspace": { "project_dir": nested.to_string_lossy().to_string() },
            "blob": "W".repeat(70_000)
        });
        let huge_cached_bytes = serde_json::to_vec(&huge_cached_payload).unwrap();
        let mut parsed_cache: Option<Value> = None;
        let wire = prepare_wire_payload_with_cache(&huge_cached_bytes, &mut parsed_cache).unwrap();
        assert!(wire.get().len() < 4096);
        assert!(parsed_cache.is_some());
        let hints_from_cache = collect_env_hints_with_env(
            b"",
            parsed_cache.as_ref(),
            no_env,
            || Some(outside.clone()),
        );
        assert_eq!(
            hints_from_cache.git_branch.as_deref(),
            Some("feat/payload-git")
        );
        assert_eq!(
            hints_from_cache.project_root_hint.as_deref(),
            Some(repo.to_string_lossy().as_ref())
        );
    }

    #[test]
    fn collect_env_hints_handles_project_dir_and_parent_session_env_vars() {
        let tmp = TempDir::new().unwrap();
        let env_repo = tmp.path().join("env-repo");
        let env_nested = env_repo.join("packages/web");
        let payload_repo = tmp.path().join("payload-repo");
        fs::create_dir_all(env_repo.join(".git")).unwrap();
        fs::create_dir_all(&env_nested).unwrap();
        fs::write(env_repo.join(".git/HEAD"), "ref: refs/heads/env-branch\n").unwrap();
        fs::create_dir_all(payload_repo.join(".git")).unwrap();
        fs::write(
            payload_repo.join(".git/HEAD"),
            "ref: refs/heads/payload-branch\n",
        )
        .unwrap();

        let nested_payload =
            serde_json::json!({ "cwd": env_nested.to_string_lossy().to_string() });

        // CLAUDE_PROJECT_DIR takes priority over nested payload cwd and sets primary project_root_hint;
        // HERDALL_PARENT_SESSION_KEY takes priority over CLAUDE_PARENT_SESSION_ID; terminal hints flow cleanly.
        let env_repo_str = env_repo.to_string_lossy().to_string();
        let h1 = collect_env_hints_with_env(
            b"",
            Some(&nested_payload),
            |k| match k {
                "CLAUDE_PROJECT_DIR" => Some(format!("\u{202E}{env_repo_str}\n")),
                "HERDALL_PARENT_SESSION_KEY" => Some("antigravity:root-123\u{202E}".into()),
                "CLAUDE_PARENT_SESSION_ID" => Some("ignored-claude-parent".into()),
                "TERM_PROGRAM" => Some("iTerm.app".into()),
                "TMUX" => Some("/tmp/tmux-501/default,123,0".into()),
                "SSH_TTY" => Some("/dev/ttys002".into()),
                _ => None,
            },
            || None,
        );
        assert_eq!(h1.git_branch.as_deref(), Some("env-branch"));
        assert_eq!(
            h1.project_root_hint.as_deref(),
            Some(env_repo_str.as_str())
        );
        assert_eq!(h1.parent_session_key.as_deref(), Some("antigravity:root-123"));
        assert_eq!(h1.term_program.as_deref(), Some("iTerm.app"));
        assert!(h1.has_tmux);
        assert_eq!(h1.tmux_socket.as_deref(), Some("/tmp/tmux-501/default"));
        assert!(h1.has_ssh_tty);

        // Unrelated CLAUDE_PROJECT_DIR must NOT hijack a payload whose cwd lies in another repo
        let unrelated_payload =
            serde_json::json!({ "cwd": payload_repo.to_string_lossy().to_string() });
        let h_unrelated = collect_env_hints_with_env(
            b"",
            Some(&unrelated_payload),
            |k| (k == "CLAUDE_PROJECT_DIR").then(|| env_repo_str.clone()),
            || None,
        );
        assert_eq!(h_unrelated.git_branch.as_deref(), Some("payload-branch"));
        assert_eq!(
            h_unrelated.project_root_hint.as_deref(),
            Some(payload_repo.to_string_lossy().as_ref())
        );

        // Root-only CLAUDE_PROJECT_DIR="/" must be ignored in favor of payload dir
        let h_root_dir = collect_env_hints_with_env(
            b"",
            Some(&unrelated_payload),
            |k| (k == "CLAUDE_PROJECT_DIR").then(|| "/".into()),
            || None,
        );
        assert_eq!(h_root_dir.git_branch.as_deref(), Some("payload-branch"));
        assert_eq!(
            h_root_dir.project_root_hint.as_deref(),
            Some(payload_repo.to_string_lossy().as_ref())
        );

        // CLAUDE_PARENT_SESSION_ID normalized via make_session_key unless already validly prefixed
        let h2 = collect_env_hints_with_env(
            b"",
            None,
            |k| match k {
                "CLAUDE_PARENT_SESSION_ID" => Some("sess/abc 99".into()),
                _ => None,
            },
            || None,
        );
        assert_eq!(h2.parent_session_key.as_deref(), Some("claude:sess_abc_99"));

        let h3 = collect_env_hints_with_env(
            b"",
            None,
            |k| match k {
                "CLAUDE_PARENT_SESSION_ID" => Some("claude:already-prefixed".into()),
                _ => None,
            },
            || None,
        );
        assert_eq!(
            h3.parent_session_key.as_deref(),
            Some("claude:already-prefixed")
        );

        // Malformed colon keys are rejected cleanly (never passed through as invalid session keys)
        for bad in [":", "claude:", ":abc", "https://example.com/foo", "unknown:123"] {
            let h_bad_herdall = collect_env_hints_with_env(
                b"",
                None,
                |k| (k == "HERDALL_PARENT_SESSION_KEY").then(|| bad.to_string()),
                || None,
            );
            assert_eq!(
                h_bad_herdall.parent_session_key, None,
                "expected HERDALL_PARENT_SESSION_KEY={bad:?} to be rejected"
            );

            let h_bad_claude = collect_env_hints_with_env(
                b"",
                None,
                |k| (k == "CLAUDE_PARENT_SESSION_ID").then(|| bad.to_string()),
                || None,
            );
            assert_eq!(
                h_bad_claude.parent_session_key, None,
                "expected CLAUDE_PARENT_SESSION_ID={bad:?} to be rejected"
            );
        }

        // Deep (> 512 char) CLAUDE_PROJECT_DIR is NOT truncated before read_git_info,
        // so git_branch still resolves while project_root_hint is truncated to <= 512 chars.
        let mut deep = tmp.path().to_path_buf();
        while deep.to_string_lossy().chars().count() < 540 {
            deep = deep.join("segment_0123456789_abcdefghij_klmnopqrst");
        }
        fs::create_dir_all(deep.join(".git")).unwrap();
        fs::write(deep.join(".git/HEAD"), "ref: refs/heads/deep-branch\n").unwrap();
        let deep_str = deep.to_string_lossy().to_string();
        assert!(deep_str.chars().count() > 512);
        let h_deep = collect_env_hints_with_env(
            b"",
            None,
            |k| (k == "CLAUDE_PROJECT_DIR").then(|| deep_str.clone()),
            || None,
        );
        assert_eq!(h_deep.git_branch.as_deref(), Some("deep-branch"));
        assert_eq!(
            h_deep
                .project_root_hint
                .as_deref()
                .map(|s| s.chars().count()),
            Some(512)
        );
    }

    #[test]
    fn compacts_gemini_windsurf_cline_outcomes_within_7kib_budget() {
        // 1. Oversized Gemini AfterAgent preserves top-level `response` up to 1600 chars with newlines
        let long_md = format!("## Gemini Summary\n{}\nAPI_KEY=secret99999", "a".repeat(2200));
        let big_gemini = serde_json::json!({
            "session_id": "gem-big",
            "hook_event_name": "AfterAgent",
            "response": long_md,
            "blob": "X".repeat(70_000)
        });
        let compact_gem = prepare_wire_payload(&serde_json::to_vec(&big_gemini).unwrap()).unwrap();
        assert!(compact_gem.get().len() <= MAX_COMPACT_JSON_BYTES);
        let parsed_gem: Value = serde_json::from_str(compact_gem.get()).unwrap();
        let gem_resp = parsed_gem["response"].as_str().unwrap();
        assert!(gem_resp.starts_with("## Gemini Summary\n"));
        assert_eq!(gem_resp.chars().count(), 1600);
        assert!(!gem_resp.contains("secret99999"));

        // 2. Oversized Windsurf post_cascade_response preserves tool_info.response up to 1600 chars
        let ws_md = format!("### Planner Response\n\n{}", "w".repeat(2200));
        let big_ws = serde_json::json!({
            "trajectory_id": "ws-big",
            "agent_action_name": "post_cascade_response",
            "tool_info": {
                "response": ws_md,
                "transcript": "T".repeat(70_000)
            }
        });
        let compact_ws = prepare_wire_payload(&serde_json::to_vec(&big_ws).unwrap()).unwrap();
        assert!(compact_ws.get().len() <= MAX_COMPACT_JSON_BYTES);
        let parsed_ws: Value = serde_json::from_str(compact_ws.get()).unwrap();
        let ws_resp = parsed_ws["tool_info"]["response"].as_str().unwrap();
        assert!(ws_resp.starts_with("### Planner Response\n\n"));
        assert_eq!(ws_resp.chars().count(), 1600);

        // 3. Oversized Cline TaskComplete preserves taskComplete.{result, summary, message} up to 1600c
        let big_cline = serde_json::json!({
            "taskId": "cline-big",
            "hookName": "TaskComplete",
            "taskComplete": {
                "result": format!("Done:\n{}", "r".repeat(2000)),
                "summary": "Short summary",
                "message": "Extra message"
            },
            "blob": "C".repeat(70_000)
        });
        let compact_cline = prepare_wire_payload(&serde_json::to_vec(&big_cline).unwrap()).unwrap();
        assert!(compact_cline.get().len() <= MAX_COMPACT_JSON_BYTES);
        let parsed_cline: Value = serde_json::from_str(compact_cline.get()).unwrap();
        let cline_res = parsed_cline["taskComplete"]["result"].as_str().unwrap();
        assert!(cline_res.starts_with("Done:\n"));
        assert_eq!(cline_res.chars().count(), 1600);
        assert_eq!(parsed_cline["taskComplete"]["summary"], "Short summary");
        assert_eq!(parsed_cline["taskComplete"]["message"], "Extra message");

        // 4. Pathological multibyte oversized payload with ALL outcome fields populated MUST stay <= 7 KiB
        let emoji_2000 = "🚀".repeat(2000);
        let pathological = serde_json::json!({
            "session_id": "multi-huge",
            "hook_event_name": "TaskComplete",
            "response": emoji_2000,
            "prompt_response": emoji_2000,
            "last_assistant_message": emoji_2000,
            "lastAssistantMessage": emoji_2000,
            "tool_info": { "response": emoji_2000 },
            "taskComplete": {
                "result": emoji_2000,
                "summary": emoji_2000,
                "message": emoji_2000
            },
            "blob": "Z".repeat(70_000)
        });
        let compact_path =
            prepare_wire_payload(&serde_json::to_vec(&pathological).unwrap()).unwrap();
        assert!(
            compact_path.get().len() <= MAX_COMPACT_JSON_BYTES,
            "expected <= {MAX_COMPACT_JSON_BYTES} bytes, got {}",
            compact_path.get().len()
        );
        assert!(compact_path.get().contains("multi-huge"));

        // 5. Oversized SubagentStart preserves top-level `description` and `task`
        let big_substart = serde_json::json!({
            "session_id": "sub-start-big",
            "hook_event_name": "SubagentStart",
            "agent_type": "general-purpose",
            "description": "Audit OAuth refresh flow",
            "task": "Verify token expiry handling",
            "blob": "S".repeat(70_000)
        });
        let compact_sub =
            prepare_wire_payload(&serde_json::to_vec(&big_substart).unwrap()).unwrap();
        assert!(compact_sub.get().len() <= MAX_COMPACT_JSON_BYTES);
        let parsed_sub: Value = serde_json::from_str(compact_sub.get()).unwrap();
        assert_eq!(parsed_sub["description"], "Audit OAuth refresh flow");
        assert_eq!(parsed_sub["task"], "Verify token expiry handling");

        // 6. Stage 5/6 multibyte + array + identity stress MUST obey hard <= 7 KiB post-condition
        let emoji_256 = "🚀".repeat(256);
        let mut stress = Map::new();
        for k in [
            "conversationId",
            "conversation_id",
            "rootConversationId",
            "parentConversationId",
            "parentID",
            "parentId",
            "parent_id",
            "parent_session_id",
            "parentSessionId",
            "sessionId",
            "session_id",
            "sessionID",
            "thread_id",
            "thread-id",
            "trajectory_id",
            "taskId",
            "task_id",
            "hookEventName",
            "hook_event_name",
            "hookName",
            "agent_action_name",
            "event_type",
            "type",
            "cwd",
            "worktree",
            "directory",
            "workspaceRoot",
            "workspace_root",
            "project_root",
            "transcriptPath",
            "transcript_path",
            "modelName",
            "model",
            "error",
            "error_message",
        ] {
            stress.insert(k.into(), Value::String(emoji_256.clone()));
        }
        for arr_k in ["workspacePaths", "workspace_roots", "workspaceRoots"] {
            stress.insert(arr_k.into(), Value::Array(vec![Value::String(emoji_256.clone())]));
        }
        stress.insert(
            "background_tasks".into(),
            Value::Array(vec![Value::String("bg".into())]),
        );
        stress.insert("blob".into(), Value::String("X".repeat(70_000)));
        let stress_bytes = serde_json::to_vec(&Value::Object(stress)).unwrap();
        let compact_stress = prepare_wire_payload(&stress_bytes).unwrap();
        assert!(
            compact_stress.get().len() <= MAX_COMPACT_JSON_BYTES,
            "Stage 6 hard budget violated: {} > {MAX_COMPACT_JSON_BYTES}",
            compact_stress.get().len()
        );
        let parsed_stress: Value = serde_json::from_str(compact_stress.get()).unwrap();
        assert!(parsed_stress.get("conversationId").is_some());
        assert!(parsed_stress.get("hookEventName").is_some());
    }

    #[test]
    fn antigravity_statusline_subagents_set_has_signal_and_flush_urgently() {
        let tmp = TempDir::new().unwrap();
        let state_path = tmp.path().join("run/sl-agy-subs.state");

        // Subagents-only payload (no quota/context/agent_state) must produce Some(...) (has_signal = true)
        let raw_sub_start = br#"{
            "conversation_id": "ag-sub-host",
            "subagents": [
                {"id": "sub-1", "role": "Codebase Researcher", "status": "running"}
            ]
        }"#;
        let (_, json1, fp1, ufp1) = build_antigravity_statusline_payload(raw_sub_start)
            .expect("subagents-only statusline must have signal");
        assert!(json1.contains("Codebase Researcher"));
        assert!(json1.contains("sub-1"));

        assert!(should_emit_statusline_with_urgent(
            &state_path,
            10_000,
            fp1,
            Some(ufp1)
        ));
        write_throttle_state_nofsync_with_urgent(&state_path, 10_000, fp1, Some(ufp1));

        // Identical tick 200ms later stays throttled
        assert!(!should_emit_statusline_with_urgent(
            &state_path,
            10_200,
            fp1,
            Some(ufp1)
        ));

        // Subagent completes 200ms later -> urgent_fp changes -> flushes immediately!
        let raw_sub_done = br#"{
            "conversation_id": "ag-sub-host",
            "subagents": [
                {"id": "sub-1", "role": "Codebase Researcher", "status": "completed"}
            ]
        }"#;
        let (_, _, fp2, ufp2) = build_antigravity_statusline_payload(raw_sub_done).unwrap();
        assert_ne!(ufp1, ufp2);
        assert!(should_emit_statusline_with_urgent(
            &state_path,
            10_200,
            fp2,
            Some(ufp2)
        ));

        // Order-independent urgent_fp for identical multi-subagent sets
        let raw_ab = br#"{
            "conversation_id": "ag-sub-host",
            "subagents": [
                {"id": "a", "role": "Alpha", "status": "running"},
                {"id": "b", "role": "Beta", "status": "running"}
            ]
        }"#;
        let raw_ba = br#"{
            "conversation_id": "ag-sub-host",
            "subagents": [
                {"id": "b", "role": "Beta", "status": "running"},
                {"id": "a", "role": "Alpha", "status": "running"}
            ]
        }"#;
        let (_, _, _, ufp_ab) = build_antigravity_statusline_payload(raw_ab).unwrap();
        let (_, _, _, ufp_ba) = build_antigravity_statusline_payload(raw_ba).unwrap();
        assert_eq!(ufp_ab, ufp_ba);

        // Lean {id?, label, status}, null id -> conversation_id, BiDi-only role -> name,
        // cancelled/reviewing/idle status normalization, and >16 entry cap.
        let mut many_subs = vec![
            serde_json::json!({
                "id": Value::Null,
                "conversation_id": "conv-fallback",
                "role": "\u{202E}",
                "name": "Fallback Name",
                "status": "reviewing"
            }),
            serde_json::json!({
                "id": "sub-cancel",
                "role": "Cancelled Worker",
                "name": "unused-name",
                "status": "cancelled"
            }),
            serde_json::json!({
                "id": "sub-idle",
                "name": "Idle Worker",
                "status": "idle"
            }),
        ];
        for i in 3..20 {
            many_subs.push(serde_json::json!({
                "id": format!("extra-{i}"),
                "name": format!("Worker {i}"),
                "status": "running"
            }));
        }
        let raw_edge = serde_json::to_vec(&serde_json::json!({
            "conversation_id": "ag-edge",
            "subagents": many_subs
        }))
        .unwrap();
        let (_, edge_json, _, _) = build_antigravity_statusline_payload(&raw_edge).unwrap();
        assert!(edge_json.len() <= MAX_COMPACT_JSON_BYTES);
        let edge_val: Value = serde_json::from_str(&edge_json).unwrap();
        let subs_arr = edge_val["subagents"].as_array().unwrap();
        assert_eq!(subs_arr.len(), 16, "must cap subagents at 16");
        assert_eq!(subs_arr[0]["id"], "conv-fallback");
        assert_eq!(subs_arr[0]["label"], "Fallback Name");
        assert_eq!(subs_arr[0]["status"], "waiting");
        assert!(subs_arr[0].get("role").is_none());
        assert!(subs_arr[0].get("name").is_none());
        assert_eq!(subs_arr[1]["label"], "Cancelled Worker");
        assert_eq!(subs_arr[1]["status"], "error");
        assert!(subs_arr[1].get("name").is_none());
        assert_eq!(subs_arr[2]["status"], "completed");
    }

    #[test]
    fn oversized_compaction_preserves_checklists_and_task_fields_within_7kib_budget() {
        // 1. >64 KiB TodoWrite payload preserves up to 20 sanitized checklist items <= 80 UTF-8 bytes
        let mut todos = Vec::new();
        for i in 0..25 {
            todos.push(serde_json::json!({
                "id": format!("t-{i}"),
                "content": format!("\u{202E}Task {i} with sk-proj-1234567890abcdef and {}", "🚀".repeat(25)),
                "activeForm": format!("Working {i}"),
                "status": if i < 2 { "completed" } else if i == 2 { "in_progress" } else { "pending" }
            }));
        }
        let huge_todo = serde_json::json!({
            "session_id": "cl-todo-big",
            "hook_event_name": "PostToolUse",
            "tool_name": "TodoWrite",
            "tool_input": {
                "todos": todos,
                "huge_blob": "B".repeat(70_000)
            }
        });
        let compact_todo = prepare_wire_payload(&serde_json::to_vec(&huge_todo).unwrap()).unwrap();
        assert!(
            compact_todo.get().len() <= MAX_COMPACT_JSON_BYTES,
            "compacted TodoWrite exceeded 7 KiB: {} bytes",
            compact_todo.get().len()
        );
        let parsed: Value = serde_json::from_str(compact_todo.get()).unwrap();
        let kept = parsed["tool_input"]["todos"].as_array().expect("todos preserved");
        assert_eq!(kept.len(), crate::redact::MAX_PLAN_STEPS);
        let first_content = kept[0]["content"].as_str().unwrap();
        assert!(!first_content.contains('\u{202E}'));
        assert!(!first_content.contains("sk-proj-1234567890abcdef"));
        assert!(first_content.len() <= crate::redact::MAX_PLAN_STEP_BYTES);

        // 2. >64 KiB Antigravity update_steps with huge sibling noise preserves steps
        let huge_ag = serde_json::json!({
            "conversationId": "ag-steps-big",
            "hookEventName": "PostToolUse",
            "toolCall": {
                "id": "tc-steps",
                "name": "update_steps",
                "args": {
                    "steps": [
                        { "title": "Read spec", "status": "done" },
                        { "title": "Write code", "status": "in_progress" }
                    ]
                }
            },
            "result": "R".repeat(70_000)
        });
        let compact_ag = prepare_wire_payload(&serde_json::to_vec(&huge_ag).unwrap()).unwrap();
        assert!(compact_ag.get().len() <= MAX_COMPACT_JSON_BYTES);
        let parsed_ag: Value = serde_json::from_str(compact_ag.get()).unwrap();
        assert_eq!(parsed_ag["toolCall"]["args"]["steps"].as_array().unwrap().len(), 2);

        // 3. >64 KiB Claude TaskCreated / TaskCompleted preserves task_id, task_subject, task_description, task_status
        let huge_task = serde_json::json!({
            "session_id": "cl-task-big",
            "hook_event_name": "TaskCreated",
            "task_id": "task-42",
            "task_subject": "Ship plan steps extractor",
            "task_description": "Implement universal cross-agent checklist extraction",
            "task_status": "pending",
            "extra_noise": "N".repeat(70_000)
        });
        let compact_task = prepare_wire_payload(&serde_json::to_vec(&huge_task).unwrap()).unwrap();
        assert!(compact_task.get().len() <= MAX_COMPACT_JSON_BYTES);
        let parsed_task: Value = serde_json::from_str(compact_task.get()).unwrap();
        assert_eq!(parsed_task["task_id"], "task-42");
        assert_eq!(parsed_task["task_subject"], "Ship plan steps extractor");
        assert_eq!(
            parsed_task["task_description"],
            "Implement universal cross-agent checklist extraction"
        );
        assert_eq!(parsed_task["task_status"], "pending");

        // 4. Stress test: multibyte prose + 20 max-length steps with all alias fields still stays <= 7 KiB
        let mut stress_steps = Vec::new();
        for i in 0..20 {
            let chunk = "Ş".repeat(38); // 76 UTF-8 bytes
            stress_steps.push(serde_json::json!({
                "id": format!("step-stress-id-{i}"),
                "taskId": format!("task-stress-id-{i}"),
                "title": chunk,
                "content": chunk,
                "step": chunk,
                "description": chunk,
                "subject": chunk,
                "activeForm": chunk,
                "status": "in_progress"
            }));
        }
        let stress_payload = serde_json::json!({
            "session_id": "stress-1",
            "hook_event_name": "PostToolUse",
            "tool_name": "TodoWrite",
            "last_assistant_message": "Ω".repeat(1500),
            "prompt_response": "Ω".repeat(1500),
            "response": "Ω".repeat(1500),
            "tool_input": {
                "todos": stress_steps,
                "blob": "X".repeat(70_000)
            }
        });
        let compact_stress =
            prepare_wire_payload(&serde_json::to_vec(&stress_payload).unwrap()).unwrap();
        assert!(
            compact_stress.get().len() <= MAX_COMPACT_JSON_BYTES,
            "stress compacted payload must NEVER exceed 7 KiB (got {})",
            compact_stress.get().len()
        );
        let parsed_stress: Value = serde_json::from_str(compact_stress.get()).unwrap();
        assert_eq!(parsed_stress["session_id"], "stress-1");
    }

    #[test]
    fn oversized_claude_payload_keeps_permission_mode_and_is_marked_compacted() {
        let raw = serde_json::json!({
            "session_id": "cl-big",
            "hook_event_name": "PostToolUse",
            "permission_mode": "bypassPermissions",
            "tool_name": "Bash",
            "tool_input": { "command": "cat big.log" },
            "tool_response": { "stdout": "y".repeat(COMPACT_THRESHOLD_BYTES + 512) }
        })
        .to_string();
        let compacted = prepare_wire_payload(raw.as_bytes()).unwrap();
        let parsed: Value = serde_json::from_str(compacted.get()).unwrap();
        assert_eq!(parsed["permission_mode"], "bypassPermissions");
        assert_eq!(parsed[COMPACTED_MARKER_KEY], true);
        assert!(parsed.get("tool_response").is_none());

        // A payload within budget passes through verbatim, unmarked.
        let small = raw.replace(&"y".repeat(COMPACT_THRESHOLD_BYTES + 512), "ok");
        let passed = prepare_wire_payload(small.as_bytes()).unwrap();
        let parsed: Value = serde_json::from_str(passed.get()).unwrap();
        assert_eq!(parsed["permission_mode"], "bypassPermissions");
        assert!(parsed.get(COMPACTED_MARKER_KEY).is_none());
    }

    #[test]
    fn oversized_grok_tui_payload_keeps_permission_mode_camel_case() {
        let raw = serde_json::json!({
            "hookEventName": "post_tool_use",
            "sessionId": "gk-big",
            "permissionMode": "plan",
            "toolName": "run_terminal_command",
            "toolResult": { "output": "y".repeat(COMPACT_THRESHOLD_BYTES + 512) },
            "hook_event_name": "PostToolUse",
            "session_id": "gk-big"
        })
        .to_string();
        let compacted = prepare_wire_payload(raw.as_bytes()).unwrap();
        let parsed: Value = serde_json::from_str(compacted.get()).unwrap();
        assert_eq!(parsed[COMPACTED_MARKER_KEY], true);
        assert_eq!(parsed["permissionMode"], "plan");
    }

    #[test]
    fn compact_checklist_array_omits_non_empty_unparseable_arrays_without_false_clear() {
        // Non-empty array of unparseable entries MUST NOT produce `steps: []` (which clears active checklists).
        let unparseable = serde_json::json!({
            "conversationId": "ag-unparseable",
            "hookEventName": "PostToolUse",
            "toolCall": {
                "id": "tc-bad",
                "name": "update_steps",
                "args": {
                    "steps": [123, {"foo": "bar"}, null]
                }
            },
            "noise": "X".repeat(70_000)
        });
        let compacted = prepare_wire_payload(&serde_json::to_vec(&unparseable).unwrap()).unwrap();
        let parsed: Value = serde_json::from_str(compacted.get()).unwrap();
        assert!(
            parsed["toolCall"]["args"].get("steps").is_none(),
            "non-empty unparseable steps must be omitted rather than serialized as []: {}",
            compacted.get()
        );

        // Explicit empty array `steps: []` MUST still be preserved as `[]` so explicit clears work.
        let explicit_clear = serde_json::json!({
            "conversationId": "ag-clear",
            "hookEventName": "PostToolUse",
            "toolCall": {
                "id": "tc-clear",
                "name": "update_steps",
                "args": {
                    "steps": []
                }
            },
            "noise": "Y".repeat(70_000)
        });
        let compacted_clear =
            prepare_wire_payload(&serde_json::to_vec(&explicit_clear).unwrap()).unwrap();
        let parsed_clear: Value = serde_json::from_str(compacted_clear.get()).unwrap();
        assert_eq!(parsed_clear["toolCall"]["args"]["steps"], serde_json::json!([]));
    }

    #[test]
    fn oversized_compaction_preserves_integer_task_ids_taskupdate_aliases_and_trims_acp_raw_input() {
        // 1. Top-level integer task_id on >64 KiB Claude TaskCreated / TaskCompleted
        let top_int_task = serde_json::json!({
            "session_id": "cl-int-top",
            "hook_event_name": "TaskCreated",
            "task_id": 42,
            "task_subject": "Ship integer ID compaction",
            "noise": "N".repeat(70_000)
        });
        let compact_top =
            prepare_wire_payload(&serde_json::to_vec(&top_int_task).unwrap()).unwrap();
        assert!(compact_top.get().len() <= MAX_COMPACT_JSON_BYTES);
        let parsed_top: Value = serde_json::from_str(compact_top.get()).unwrap();
        assert_eq!(parsed_top["task_id"], 42);
        assert_eq!(parsed_top["task_subject"], "Ship integer ID compaction");

        // 2. Integer taskId + TaskUpdate alias keys (`state`, `title`, `content`, `activeForm`) in tool_input
        let task_update_int = serde_json::json!({
            "session_id": "cl-int-tu",
            "hook_event_name": "PostToolUse",
            "tool_name": "TaskUpdate",
            "tool_input": {
                "taskId": 99,
                "state": "in_progress",
                "title": "Run full verification",
                "content": "Run clippy and cargo test",
                "activeForm": "Running clippy and cargo test",
                "blob": "B".repeat(70_000)
            }
        });
        let compact_tu =
            prepare_wire_payload(&serde_json::to_vec(&task_update_int).unwrap()).unwrap();
        assert!(compact_tu.get().len() <= MAX_COMPACT_JSON_BYTES);
        let parsed_tu: Value = serde_json::from_str(compact_tu.get()).unwrap();
        assert_eq!(parsed_tu["tool_input"]["taskId"], 99);
        assert_eq!(parsed_tu["tool_input"]["state"], "in_progress");
        assert_eq!(parsed_tu["tool_input"]["title"], "Run full verification");
        assert_eq!(parsed_tu["tool_input"]["content"], "Run clippy and cargo test");
        assert_eq!(
            parsed_tu["tool_input"]["activeForm"],
            "Running clippy and cargo test"
        );
        // Verify extract_plan_steps_update parses the compacted tool_input cleanly
        let update = crate::redact::extract_plan_steps_update("TaskUpdate", Some(&parsed_tu["tool_input"]));
        assert_eq!(
            update,
            Some(crate::protocol::PlanStepsUpdate::Upsert(
                crate::protocol::RunNode {
                    id: "99".into(),
                    label: "Run full verification".into(),
                    state: "active".into(),
                }
            ))
        );

        // 3. >64 KiB ACP session/update tool_call with oversized `params.update.rawInput.todos`
        // trims the checklist in Stage 3b rather than dropping all of `params` in Stage 4!
        let mut acp_todos = Vec::new();
        for i in 0..20 {
            let chunk = "Ş".repeat(38); // 76 UTF-8 bytes per field
            acp_todos.push(serde_json::json!({
                "id": format!("acp-todo-{i}"),
                "title": chunk,
                "content": chunk,
                "step": chunk,
                "description": chunk,
                "subject": chunk,
                "activeForm": chunk,
                "status": "in_progress"
            }));
        }
        let acp_payload = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {
                "sessionId": "acp-trim-1",
                "cwd": "/repo/herdall",
                "update": {
                    "sessionUpdate": "tool_call",
                    "toolCallId": "tc-acp-1",
                    "title": "TodoWrite",
                    "rawInput": {
                        "todos": acp_todos,
                        "blob": "Z".repeat(70_000)
                    }
                }
            }
        });
        let compact_acp =
            prepare_wire_payload(&serde_json::to_vec(&acp_payload).unwrap()).unwrap();
        assert!(
            compact_acp.get().len() <= MAX_COMPACT_JSON_BYTES,
            "ACP compacted payload exceeded 7 KiB: {} bytes",
            compact_acp.get().len()
        );
        let parsed_acp: Value = serde_json::from_str(compact_acp.get()).unwrap();
        // Stage 3b trimmed `rawInput.todos` so `params` and `params.update` survived intact!
        assert_eq!(parsed_acp["params"]["sessionId"], "acp-trim-1");
        assert_eq!(parsed_acp["params"]["update"]["sessionUpdate"], "tool_call");
        assert_eq!(parsed_acp["params"]["update"]["title"], "TodoWrite");
        let kept_todos_len = parsed_acp["params"]["update"]["rawInput"]
            .get("todos")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        assert!(
            kept_todos_len <= 12,
            "Stage 3b must trim oversized params.update.rawInput.todos (got {kept_todos_len})"
        );
    }

    #[test]
    fn parse_linux_proc_stat_handles_spaces_and_nested_parens_in_comm() {
        let stat =
            "1234 (my (app) v2) S 100 100 100 0 -1 4194304 10 0 0 0 1 1 0 0 20 0 1 0 987654 1024 10";
        assert_eq!(
            parse_linux_proc_stat(stat),
            Some(("my (app) v2".to_string(), 100, 987_654))
        );
        assert_eq!(parse_linux_proc_stat("malformed"), None);
        assert_eq!(parse_linux_proc_stat("1234 (short) S 100"), None);
    }

    #[test]
    fn walk_process_lineage_skips_at_most_one_shell_wrapper_and_stops_at_host() {
        use std::collections::HashMap;

        let proc_info = |pid: u32, ppid: u32, start_time_usec: u64, comm: &str| ProcInfo {
            pid,
            ppid,
            start_time_usec,
            comm: comm.to_string(),
        };

        // 1. herdall-emit -> sh(200) -> claude(300) -> bash(400) -> claude(500) -> iTerm2(600)
        let tree: HashMap<u32, ProcInfo> = [
            (200, proc_info(200, 300, 2_000, "sh")),
            (300, proc_info(300, 400, 3_000, "claude")),
            (400, proc_info(400, 500, 4_000, "bash")),
            (500, proc_info(500, 600, 5_000, "claude")),
            (600, proc_info(600, 1, 6_000, "iTerm2")),
        ]
        .into_iter()
        .collect();

        let (agent, ancestors) = walk_process_lineage(200, |pid| tree.get(&pid).cloned());
        assert_eq!(
            agent,
            Some(ProcessIdentity {
                pid: 300,
                start_time_usec: 3_000,
            })
        );
        assert_eq!(
            ancestors,
            vec![
                ProcessIdentity {
                    pid: 400,
                    start_time_usec: 4_000,
                },
                ProcessIdentity {
                    pid: 500,
                    start_time_usec: 5_000,
                },
            ]
        );

        // 2. 2 nested shells: herdall-emit -> sh(200) -> zsh(300) -> iTerm2(400)
        // Must skip at most 1 shell wrapper; candidate zsh(300) is still a shell -> agent = None,
        // and must NEVER promote iTerm2(400).
        let nested_shells: HashMap<u32, ProcInfo> = [
            (200, proc_info(200, 300, 2_000, "-sh")),
            (300, proc_info(300, 400, 3_000, "-zsh")),
            (400, proc_info(400, 1, 4_000, "iTerm2")),
        ]
        .into_iter()
        .collect();

        let (agent, ancestors) = walk_process_lineage(200, |pid| nested_shells.get(&pid).cloned());
        assert_eq!(agent, None);
        assert!(ancestors.is_empty());

        // 3. Direct agent `codex` (must NOT be mistakenly denylisted by `code*`!)
        let codex_tree: HashMap<u32, ProcInfo> = [
            (300, proc_info(300, 400, 3_000, "codex")),
            (400, proc_info(400, 1, 4_000, "iTerm2")),
        ]
        .into_iter()
        .collect();
        let (agent, ancestors) = walk_process_lineage(300, |pid| codex_tree.get(&pid).cloned());
        assert_eq!(
            agent,
            Some(ProcessIdentity {
                pid: 300,
                start_time_usec: 3_000,
            })
        );
        assert!(ancestors.is_empty());
    }

    #[test]
    fn walk_process_lineage_enforces_terminal_ide_multiplexer_host_denylist() {
        use std::collections::HashMap;

        let denylisted_hosts = [
            "launchd",
            "init",
            "systemd",
            "login",
            "sshd",
            "tmux",
            "screen",
            "zellij",
            "Terminal",
            "iTerm2",
            "Ghostty",
            "kitty",
            "wezterm-gui",
            "Alacritty",
            "Warp",
            "Electron",
            "Code Helper",
            "Cursor",
            "Windsurf",
        ];

        for host in denylisted_hosts {
            assert!(
                is_host_denylisted(host),
                "expected `{host}` to be denylisted"
            );

            // As direct candidate after 1 shell wrapper: excluded from agent_proc & ancestors.
            let direct_tree: HashMap<u32, ProcInfo> = [
                (
                    200,
                    ProcInfo {
                        pid: 200,
                        ppid: 300,
                        start_time_usec: 2_000,
                        comm: "sh".to_string(),
                    },
                ),
                (
                    300,
                    ProcInfo {
                        pid: 300,
                        ppid: 400,
                        start_time_usec: 3_000,
                        comm: host.to_string(),
                    },
                ),
                (
                    400,
                    ProcInfo {
                        pid: 400,
                        ppid: 1,
                        start_time_usec: 4_000,
                        comm: "claude".to_string(),
                    },
                ),
            ]
            .into_iter()
            .collect();

            let (agent, ancestors) =
                walk_process_lineage(200, |pid| direct_tree.get(&pid).cloned());
            assert_eq!(
                agent, None,
                "denylisted host `{host}` must not be assigned as agent_proc"
            );
            assert!(
                ancestors.is_empty(),
                "denylisted host `{host}` must terminate ancestor walk"
            );

            // As ancestor above an agent: terminates ancestor_procs before host.
            let ancestor_tree: HashMap<u32, ProcInfo> = [
                (
                    200,
                    ProcInfo {
                        pid: 200,
                        ppid: 300,
                        start_time_usec: 2_000,
                        comm: "claude".to_string(),
                    },
                ),
                (
                    300,
                    ProcInfo {
                        pid: 300,
                        ppid: 400,
                        start_time_usec: 3_000,
                        comm: host.to_string(),
                    },
                ),
                (
                    400,
                    ProcInfo {
                        pid: 400,
                        ppid: 1,
                        start_time_usec: 4_000,
                        comm: "claude".to_string(),
                    },
                ),
            ]
            .into_iter()
            .collect();

            let (agent, ancestors) =
                walk_process_lineage(200, |pid| ancestor_tree.get(&pid).cloned());
            assert_eq!(
                agent,
                Some(ProcessIdentity {
                    pid: 200,
                    start_time_usec: 2_000,
                })
            );
            assert!(
                ancestors.is_empty(),
                "denylisted host `{host}` must terminate ancestor_procs (got {ancestors:?})"
            );
        }
    }

    #[test]
    fn walk_process_lineage_cycle_guard_and_depth_cap() {
        use std::collections::HashMap;

        // Cycle: pid 200 -> ppid 300 -> ppid 200
        let cycle: HashMap<u32, ProcInfo> = [
            (
                200,
                ProcInfo {
                    pid: 200,
                    ppid: 300,
                    start_time_usec: 2_000,
                    comm: "claude".to_string(),
                },
            ),
            (
                300,
                ProcInfo {
                    pid: 300,
                    ppid: 200,
                    start_time_usec: 3_000,
                    comm: "bash".to_string(),
                },
            ),
        ]
        .into_iter()
        .collect();

        let (agent, ancestors) = walk_process_lineage(200, |pid| cycle.get(&pid).cloned());
        assert_eq!(
            agent,
            Some(ProcessIdentity {
                pid: 200,
                start_time_usec: 2_000,
            })
        );
        assert_eq!(
            ancestors,
            vec![ProcessIdentity {
                pid: 300,
                start_time_usec: 3_000,
            }]
        );

        // Depth cap: 20-level deep chain capped at MAX_ANCESTOR_PROCS (12)
        let mut deep = HashMap::new();
        for pid in 100u32..120u32 {
            deep.insert(
                pid,
                ProcInfo {
                    pid,
                    ppid: pid + 1,
                    start_time_usec: u64::from(pid) * 10,
                    comm: "claude".to_string(),
                },
            );
        }
        let (agent, ancestors) = walk_process_lineage(100, |pid| deep.get(&pid).cloned());
        assert_eq!(
            agent,
            Some(ProcessIdentity {
                pid: 100,
                start_time_usec: 1_000,
            })
        );
        assert_eq!(ancestors.len(), MAX_ANCESTOR_PROCS);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_live_read_proc_info_and_collect_process_lineage() {
        let self_pid = std::process::id();
        let info = read_proc_info(self_pid).expect("read_proc_info(self) must return Some on macOS");
        assert_eq!(info.pid, self_pid);
        assert!(info.start_time_usec > 0, "expected start_time_usec > 0");
        assert!(!info.comm.is_empty(), "expected non-empty comm");

        let (_agent, ancestors) = collect_process_lineage();
        assert!(ancestors.len() <= MAX_ANCESTOR_PROCS);
    }

    /// Gemini `AfterAgent` reads the turn ending from its `.jsonl` transcript; other Gemini events
    /// never open the transcript, and the hint reaches the daemon on the UDS line.
    #[test]
    fn gemini_after_agent_carries_the_transcript_turn_end_hint_on_the_wire() {
        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path();
        let chats = home.join(".gemini/tmp/proj/chats");
        std::fs::create_dir_all(&chats).unwrap();
        let tp = chats.join("session-2026-12-20T11-50-5f059fa9.jsonl");
        std::fs::write(&tp, include_str!("../tests/fixtures/gemini_transcript_quota_429.jsonl")).unwrap();
        let mut payload: Value =
            serde_json::from_str(include_str!("../tests/fixtures/gemini_after_agent_error.json")).unwrap();
        payload["transcript_path"] = Value::String(tp.to_str().unwrap().to_string());
        let raw = payload.to_string();

        let mut cache = None;
        let scan = extract_transcript_hints_for_emit_with_home(
            AgentKind::Gemini,
            "AfterAgent",
            raw.as_bytes(),
            &mut cache,
            home,
            Duration::from_millis(40),
        );
        let hint = scan.turn_end_hint.expect("terminal quota error");
        assert_eq!(hint.termination_reason, "stop_failure");
        assert!(hint.error_summary.as_deref().unwrap().contains("exhausted your daily quota"));
        assert_eq!(scan.usage_hint, None);

        let mut cache = None;
        let other = extract_transcript_hints_for_emit_with_home(
            AgentKind::Gemini,
            "AfterTool",
            raw.as_bytes(),
            &mut cache,
            home,
            Duration::from_millis(40),
        );
        assert_eq!(other, crate::usage::TranscriptTailScan::default());

        let raw_val = RawValue::from_string(raw).unwrap();
        let env_hints = EnvHints::default();
        let wire = UdsHookWire::new(AgentKind::Gemini, "AfterAgent", 1, None, &env_hints, &raw_val)
            .with_turn_end_hint(Some(&hint));
        let line = serde_json::to_string(&wire).unwrap();
        let back: crate::protocol::RawHookEnvelope = serde_json::from_str(&line).unwrap();
        assert_eq!(back.turn_end_hint, Some(hint));
        // Without a hint the wire carries no key at all.
        let plain = serde_json::to_string(&UdsHookWire::new(
            AgentKind::Gemini,
            "AfterAgent",
            1,
            None,
            &env_hints,
            &raw_val,
        ))
        .unwrap();
        assert!(!plain.contains("turn_end_hint"));
    }

    #[test]
    fn extract_transcript_hints_gates_antigravity_outcome_strictly() {
        let tmp = tempfile::TempDir::new().unwrap();
        let home = tmp.path();
        let logs = home.join(".gemini/antigravity-cli/brain/root-1/.system_generated/logs");
        std::fs::create_dir_all(&logs).unwrap();
        let tp = logs.join("transcript.jsonl");
        std::fs::write(
            &tp,
            r#"{"source":"MODEL","type":"PLANNER_RESPONSE","model":"gemini-4-neon-xhigh","input_tokens":5000,"content":"All checks green. Push to origin/main?"}
"#,
        )
        .unwrap();
        let tp_s = tp.to_str().unwrap();

        // 1. Clean root Antigravity Stop -> extracts BOTH usage_hint and outcome_detail
        let clean_stop = serde_json::json!({
            "hookEventName": "Stop",
            "conversationId": "root-1",
            "rootConversationId": "root-1",
            "fullyIdle": true,
            "error": "",
            "terminationReason": "NO_TOOL_CALL",
            "transcriptPath": tp_s
        })
        .to_string();
        let mut cache = None;
        let scan = extract_transcript_hints_for_emit_with_home(
            AgentKind::Antigravity,
            "Stop",
            clean_stop.as_bytes(),
            &mut cache,
            home,
            Duration::from_millis(40),
        );
        assert!(scan.usage_hint.is_some());
        assert_eq!(
            scan.outcome_detail.as_deref(),
            Some("All checks green. Push to origin/main?")
        );

        // 2. PostToolUse -> usage yes, outcome NO
        let post_tool = serde_json::json!({
            "hookEventName": "PostToolUse",
            "conversationId": "root-1",
            "rootConversationId": "root-1",
            "transcriptPath": tp_s
        })
        .to_string();
        let mut cache = None;
        let scan = extract_transcript_hints_for_emit_with_home(
            AgentKind::Antigravity,
            "PostToolUse",
            post_tool.as_bytes(),
            &mut cache,
            home,
            Duration::from_millis(40),
        );
        assert!(scan.usage_hint.is_some());
        assert_eq!(scan.outcome_detail, None);

        // 3. fullyIdle: false -> outcome NO
        let mid_stop = serde_json::json!({
            "hookEventName": "Stop",
            "conversationId": "root-1",
            "rootConversationId": "root-1",
            "fullyIdle": false,
            "terminationReason": "NO_TOOL_CALL",
            "transcriptPath": tp_s
        })
        .to_string();
        let mut cache = None;
        let scan = extract_transcript_hints_for_emit_with_home(
            AgentKind::Antigravity,
            "Stop",
            mid_stop.as_bytes(),
            &mut cache,
            home,
            Duration::from_millis(40),
        );
        assert_eq!(scan.outcome_detail, None);

        // 4. USER_CANCELED -> outcome NO
        let canceled = serde_json::json!({
            "hookEventName": "Stop",
            "conversationId": "root-1",
            "rootConversationId": "root-1",
            "fullyIdle": true,
            "terminationReason": "USER_CANCELED",
            "transcriptPath": tp_s
        })
        .to_string();
        let mut cache = None;
        let scan = extract_transcript_hints_for_emit_with_home(
            AgentKind::Antigravity,
            "Stop",
            canceled.as_bytes(),
            &mut cache,
            home,
            Duration::from_millis(40),
        );
        assert_eq!(scan.outcome_detail, None);

        // 5. Child subagent -> neither usage nor outcome
        let child = serde_json::json!({
            "hookEventName": "Stop",
            "conversationId": "child-9",
            "rootConversationId": "root-1",
            "fullyIdle": true,
            "terminationReason": "NO_TOOL_CALL",
            "transcriptPath": tp_s
        })
        .to_string();
        let mut cache = None;
        let scan = extract_transcript_hints_for_emit_with_home(
            AgentKind::Antigravity,
            "Stop",
            child.as_bytes(),
            &mut cache,
            home,
            Duration::from_millis(40),
        );
        assert_eq!(scan.usage_hint, None);
        assert_eq!(scan.outcome_detail, None);

        // 6. >64 KiB payload (non-parsed regex fallback) -> outcome NO
        let pad = "a".repeat(COMPACT_THRESHOLD_BYTES + 1024);
        let huge = serde_json::json!({
            "hookEventName": "Stop",
            "conversationId": "root-1",
            "rootConversationId": "root-1",
            "fullyIdle": true,
            "terminationReason": "NO_TOOL_CALL",
            "transcriptPath": tp_s,
            "blob": pad
        })
        .to_string();
        let mut cache = None;
        let scan = extract_transcript_hints_for_emit_with_home(
            AgentKind::Antigravity,
            "Stop",
            huge.as_bytes(),
            &mut cache,
            home,
            Duration::from_millis(40),
        );
        assert_eq!(scan.outcome_detail, None);
    }

    /// An oversized Gemini payload is compacted before UDS. The compaction keeps only the AfterTool
    /// error message and the small notification `details` fields Herdall reads, never tool output,
    /// file contents, diffs, info prompts or URLs.
    #[test]
    fn compaction_keeps_gemini_tool_error_and_notification_target_fields_only() {
        let after = serde_json::json!({
            "session_id": "g-1",
            "hook_event_name": "AfterTool",
            "tool_name": "run_shell_command",
            "tool_input": {"command": "cargo test"},
            "tool_response": {
                "llmContent": "CANARY_LLM_CONTENT",
                "returnDisplay": "CANARY_RETURN_DISPLAY",
                "error": {"message": "Command exited with code 101", "type": "execution_failed"}
            }
        });
        let compacted = compact_parsed_payload(&after);
        let text = compacted.to_string();
        assert!(!text.contains("CANARY"), "{text}");
        assert_eq!(compacted["tool_response"]["error"]["message"], "Command exited with code 101");
        let ok = compact_parsed_payload(&serde_json::json!({
            "session_id": "g-1",
            "tool_response": {"llmContent": "CANARY_LLM_CONTENT"}
        }));
        assert!(ok.get("tool_response").is_none(), "{ok}");

        let notif = serde_json::json!({
            "session_id": "g-1",
            "hook_event_name": "Notification",
            "notification_type": "ToolPermission",
            "details": {
                "type": "edit",
                "title": "Edit",
                "fileName": "lib.rs",
                "filePath": "/r/src/lib.rs",
                "fileDiff": "CANARY_DIFF",
                "originalContent": "CANARY_ORIGINAL",
                "newContent": "CANARY_NEW",
                "prompt": "CANARY_PROMPT",
                "urls": ["https://CANARY_URL"]
            }
        });
        let compacted = compact_parsed_payload(&notif);
        let text = compacted.to_string();
        assert!(!text.contains("CANARY"), "{text}");
        assert_eq!(compacted["details"]["type"], "edit");
        assert_eq!(compacted["details"]["filePath"], "/r/src/lib.rs");
        assert_eq!(compacted["details"]["title"], "Edit");

        // A secret straddling the 256-char cut is redacted whole, never left as a short prefix
        // the redactor's pattern would no longer match.
        let token = format!("ghp_{}", "Zq8vK2mN4pR6".repeat(3));
        let command = format!("echo {} {token}", "x".repeat(226));
        assert!(command.find("ghp_").unwrap() > 230);
        let exec = compact_parsed_payload(&serde_json::json!({
            "session_id": "g-1",
            "hook_event_name": "Notification",
            "notification_type": "ToolPermission",
            "details": {"type": "exec", "title": "Shell", "command": command, "rootCommand": "echo"}
        }));
        let kept = exec["details"]["command"].as_str().unwrap();
        assert!(kept.starts_with("echo xxx"), "{kept}");
        assert!(!kept.contains("ghp_Zq8v"), "{kept}");
        assert_eq!(exec["details"]["rootCommand"], "echo");
    }
}
