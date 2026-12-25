use crate::paths::HerdallPaths;
use crate::protocol::{
    AgentKind, AgentQuota, QuotaWindow, QuotasFile, SessionUsage, TurnEndHint, UsageHint,
    QUOTA_WINDOW_SPEND,
};
use anyhow::Result;
use chrono::DateTime;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tracing::warn;

pub const TAIL_CHUNK_BYTES: usize = 32 * 1024;
pub const TAIL_MAX_BYTES: usize = 512 * 1024;
pub const TAIL_MAX_BUDGET: Duration = Duration::from_millis(10);

pub const QUOTA_RESET_GRACE_MS: i64 = 60_000;
/// How long a window is still sent to clients after its reset. Claude continues a stopped session a
/// minute or two after the reset, and until then the apps' wait advice needs the reset time. Limit
/// lists hide such a window themselves after `QUOTA_RESET_GRACE_MS`.
pub const QUOTA_RETAIN_AFTER_RESET_MS: i64 = 10 * 60_000;
pub const QUOTA_FRESHNESS_KEEPALIVE_MS: i64 = 10 * 60 * 1000;
pub const QUOTA_SHORT_WINDOW_TTL_MS: i64 = 6 * 60 * 60 * 1000;
pub const QUOTA_MAX_AGE_MS: i64 = 24 * 60 * 60 * 1000;

/// An account window with this much left or less counts as low: handoff ranking and the push alert.
pub const LOW_QUOTA_REMAINING_PCT: u8 = 25;

/// Returns a well-known fallback context window size (in tokens) when the agent itself did not
/// report an explicit `context_window_tokens`. Unknown models return `None` so Herdall renders raw
/// token counts rather than guessing fake percentages.
pub fn lookup_context_window(model: &str) -> Option<u64> {
    let m = model.trim().to_ascii_lowercase();
    if m.is_empty() {
        return None;
    }
    if m.starts_with("claude-") {
        if m.contains("1m") {
            return Some(1_000_000);
        }
        // Modern Claude 4.6+ / 5.x / Fable models default to 1M context in both Claude CLI
        // and Claude Code Desktop (`~/.claude/cache/model-catalog/*ccd.json`).
        if is_modern_claude_1m_model(&m) {
            return Some(1_000_000);
        }
        return Some(200_000);
    }
    if m.starts_with("gemini-") && !m.starts_with("gemini-1.0") {
        return Some(1_000_000);
    }
    if m.starts_with("gpt-4.1") {
        return Some(1_047_576);
    }
    if m.starts_with("gpt-4o") {
        return Some(128_000);
    }
    if m.starts_with("o3") || m.starts_with("o4-mini") {
        return Some(200_000);
    }
    None
}

fn is_modern_claude_1m_model(m: &str) -> bool {
    // Legacy 200k generations stay 200k unless tagged with `1m`:
    // claude-3-*, claude-haiku-4-5*, claude-sonnet-4-5*, claude-opus-4-5*, 4-0..4-4.
    if m.starts_with("claude-fable-") {
        return true;
    }
    for prefix in ["claude-opus-", "claude-sonnet-", "claude-haiku-"] {
        if let Some(rest) = m.strip_prefix(prefix) {
            let mut parts = rest.split('-');
            let major = parts.next().and_then(|s| s.parse::<u32>().ok());
            let minor = parts.next().and_then(|s| s.parse::<u32>().ok());
            return match (major, minor) {
                (Some(maj), _) if maj >= 5 => true,
                (Some(4), Some(min)) if min >= 6 && prefix != "claude-haiku-" => true,
                _ => false,
            };
        }
    }
    false
}

/// Reads Claude's own local `~/.claude/cache/model-catalog/*ccd.json` cache (non-symlink, bounded
/// to <= 512 KiB) to resolve an exact `runtime.max_input_tokens` for `model` when available.
pub fn lookup_claude_catalog_context_window(model: &str, home_dir: &Path) -> Option<u64> {
    let target = model.trim();
    if target.is_empty() {
        return None;
    }
    let dir = home_dir.join(".claude").join("cache").join("model-catalog");
    let entries = fs::read_dir(&dir).ok()?;
    let mut checked = 0usize;
    for entry in entries.flatten() {
        if checked >= 6 {
            break;
        }
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !name.ends_with("ccd.json") {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.file_type().is_file() || meta.len() > 512 * 1024 {
            continue;
        }
        checked += 1;
        let Ok(raw) = fs::read(&path) else {
            continue;
        };
        let Ok(val) = serde_json::from_slice::<Value>(&raw) else {
            continue;
        };
        let Some(models) = val
            .get("catalog")
            .and_then(|c| c.get("config"))
            .and_then(|c| c.get("models"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        for m in models {
            if let Some(id) = m.get("id").and_then(Value::as_str) {
                if id.eq_ignore_ascii_case(target) {
                    if let Some(max_in) = m
                        .get("runtime")
                        .and_then(|r| r.get("max_input_tokens"))
                        .and_then(Value::as_u64)
                        .filter(|&w| w > 0)
                    {
                        return Some(max_in);
                    }
                }
            }
        }
    }
    None
}

/// Single source of truth for "this agent error means a quota / rate / usage limit".
///
/// Used by quota parsing, the error headline, Baton Pass handoff triggers and the
/// catch-up digest so they can never disagree. Covers HTTP 429, Gemini/Antigravity
/// `RESOURCE_EXHAUSTED`, generic quota text, and Claude Code `StopFailure` `rate_limit`.
/// Codex `codex_error_info` labels (`codex_error_info_label`): `usage_limit_exceeded`, the
/// `*_spend_limit_exceeded` family, `rate_limit_exceeded`, and
/// `response_too_many_failed_attempts (http 429)` (the retry limit on a 429; on any other status it
/// is not a quota). `server_overloaded` is transient capacity, not a quota, so it stays out.
pub fn is_quota_or_rate_limit_error(error_text: &str) -> bool {
    let low = error_text.to_ascii_lowercase();
    low.contains("429")
        || low.contains("resource_exhausted")
        || low.contains("resourceexhausted")
        || low.contains("quota")
        || low.contains("rate limit")
        || low.contains("rate_limit")
        || low.contains("usage limit")
        || low.contains("usage_limit_exceeded")
        || low.contains("spend_limit_exceeded")
}

/// Parses a quota-exhausted error message (such as Antigravity HTTP 429
/// `"Individual quota reached ... Resets in 122h38m19s."`) into a 0%-remaining `AgentQuota`
/// so the UI shows exact reset countdowns and triggers Baton Pass Handoff immediately.
pub fn parse_quota_exhausted_from_error(
    agent: AgentKind,
    error_text: &str,
    now_ms: i64,
) -> Option<AgentQuota> {
    if !is_quota_or_rate_limit_error(error_text) {
        return None;
    }
    let low = error_text.to_ascii_lowercase();
    let resets_at_ms = parse_relative_reset_duration_ms(&low)
        .and_then(|dur_ms| now_ms.checked_add(dur_ms));
    let label = if let Some(reset_ms) = resets_at_ms {
        let hours = (reset_ms - now_ms) / (60 * 60 * 1000);
        if hours >= 24 {
            "7d"
        } else {
            "5h"
        }
    } else {
        "quota"
    };
    Some(AgentQuota {
        agent,
        windows: vec![QuotaWindow {
            label: label.to_string(),
            remaining_pct: 0,
            resets_at_ms,
            period: None,
        }],
        updated_at_ms: now_ms,
    })
}

fn parse_relative_reset_duration_ms(lower_text: &str) -> Option<i64> {
    let idx = lower_text
        .find("resets in ")
        .map(|i| i + "resets in ".len())
        .or_else(|| lower_text.find("reset in ").map(|i| i + "reset in ".len()))
        .or_else(|| lower_text.find("try again in ").map(|i| i + "try again in ".len()))?;
    let tail = &lower_text[idx..];
    let mut total_secs: i64 = 0;
    let mut matched = false;
    let mut cur_num: i64 = 0;
    let mut has_digits = false;

    for ch in tail.chars() {
        if ch.is_ascii_digit() {
            cur_num = cur_num.saturating_mul(10).saturating_add((ch as u8 - b'0') as i64);
            has_digits = true;
            continue;
        }
        if has_digits {
            let mult = match ch {
                'd' => Some(86_400),
                'h' => Some(3_600),
                'm' => Some(60),
                's' => Some(1),
                ' ' => continue,
                _ => None,
            };
            if let Some(m) = mult {
                total_secs = total_secs.saturating_add(cur_num.saturating_mul(m));
                matched = true;
                cur_num = 0;
                has_digits = false;
                continue;
            }
            break;
        }
        if ch == ' ' {
            continue;
        }
        break;
    }

    (matched && total_secs > 0).then(|| total_secs.saturating_mul(1_000))
}

pub fn compute_used_pct(context_tokens: u64, window_tokens: u64) -> Option<u8> {
    if window_tokens == 0 {
        return None;
    }
    let pct = ((context_tokens as u128) * 100 + (window_tokens as u128) / 2) / (window_tokens as u128);
    Some(pct.min(100) as u8)
}

/// Converts a finite positive USD float into integer microdollars (`1 USD = 1_000_000`).
/// Zero/negative/NaN costs return `None` so subscription/free tiers never render `<$0.01`.
pub fn usd_to_micros(usd: f64) -> Option<u64> {
    if !usd.is_finite() || usd <= 0.0 {
        return None;
    }
    let micros = (usd * 1_000_000.0).round();
    if !micros.is_finite() || micros <= 0.0 || micros > u64::MAX as f64 {
        return None;
    }
    let val = micros as u64;
    (val > 0).then_some(val)
}

/// Constructs a `SessionUsage` while guarding against guessed model windows smaller than actual
/// reported tokens (discarding guessed windows instead of clamping to a misleading `100%`).
pub fn build_session_usage(
    context_tokens: Option<u64>,
    explicit_window: Option<u64>,
    explicit_pct: Option<u8>,
    model: Option<&str>,
    cost_usd_micros: Option<u64>,
) -> Option<SessionUsage> {
    let tokens = context_tokens.filter(|&t| t > 0);
    let cost = cost_usd_micros.filter(|&c| c > 0);
    let explicit_win = explicit_window.filter(|&w| w > 0);

    let window = explicit_win.or_else(|| {
        model
            .and_then(lookup_context_window)
            .filter(|&guessed| !tokens.is_some_and(|t| t > guessed))
    });

    let pct = explicit_pct.map(|p| p.min(100)).or_else(|| {
        match (tokens, window) {
            (Some(t), Some(w)) => compute_used_pct(t, w),
            _ => None,
        }
    });

    if tokens.is_none() && window.is_none() && pct.is_none() && cost.is_none() {
        return None;
    }

    Some(SessionUsage {
        context_tokens: tokens,
        context_window_tokens: window,
        context_used_pct: pct,
        cost_usd_micros: cost,
    })
}

/// Sticky field-wise merge so transcript tail updates lacking `cost_usd_micros` never erase cost
/// reported by Claude `statusLine`, and streaming zero-token frames never wipe live context.
pub fn merge_session_usage(
    existing: Option<&SessionUsage>,
    incoming: &SessionUsage,
    model: Option<&str>,
) -> SessionUsage {
    let prev_tokens = existing.and_then(|e| e.context_tokens).filter(|&t| t > 0);
    let incoming_tokens = incoming.context_tokens.filter(|&t| t > 0);
    let context_tokens = incoming_tokens.or(prev_tokens);

    let incoming_win = incoming.context_window_tokens.filter(|&w| w > 0);
    let prev_win = existing.and_then(|e| e.context_window_tokens).filter(|&w| w > 0);
    let mut context_window_tokens = incoming_win.or(prev_win);

    if context_window_tokens.is_none() {
        if let Some(guessed) = model.and_then(lookup_context_window) {
            if !context_tokens.is_some_and(|t| t > guessed) {
                context_window_tokens = Some(guessed);
            }
        }
    } else if incoming_win.is_none() {
        // If tokens grew beyond a previously guessed window and no explicit window was provided,
        // avoid a fake 100% clamp.
        if let (Some(t), Some(w)) = (context_tokens, context_window_tokens) {
            if t > w && model.and_then(lookup_context_window) == Some(w) {
                context_window_tokens = None;
            }
        }
    }

    let context_used_pct = if let Some(p) = incoming.context_used_pct {
        let existing_has_context = prev_tokens.is_some()
            || existing
                .and_then(|e| e.context_used_pct)
                .is_some_and(|ep| ep > 0);
        if p == 0 && incoming_tokens.is_none() && existing_has_context {
            existing.and_then(|e| e.context_used_pct)
        } else {
            Some(p.min(100))
        }
    } else if let (Some(t), Some(w)) = (context_tokens, context_window_tokens) {
        compute_used_pct(t, w)
    } else if incoming_tokens.is_some() && context_window_tokens.is_none() {
        None
    } else {
        existing.and_then(|e| e.context_used_pct)
    };

    let cost_usd_micros = incoming
        .cost_usd_micros
        .filter(|&c| c > 0)
        .or_else(|| existing.and_then(|e| e.cost_usd_micros).filter(|&c| c > 0));

    SessionUsage {
        context_tokens,
        context_window_tokens,
        context_used_pct,
        cost_usd_micros,
    }
}

/// Gate for standalone telemetry broadcasts so minor token jitter never spams SSE clients.
pub fn usage_materially_changed(prev: Option<&SessionUsage>, next: &SessionUsage) -> bool {
    let Some(p) = prev else {
        return true;
    };
    if p.context_used_pct != next.context_used_pct {
        return true;
    }
    if p.context_window_tokens != next.context_window_tokens {
        return true;
    }
    match (p.context_tokens, next.context_tokens) {
        (Some(a), Some(b)) if a.abs_diff(b) >= 1_000 => return true,
        (None, Some(_)) | (Some(_), None) => return true,
        _ => {}
    }
    match (p.cost_usd_micros, next.cost_usd_micros) {
        (Some(a), Some(b)) if a.abs_diff(b) >= 10_000 => return true,
        (None, Some(_)) | (Some(_), None) => return true,
        _ => {}
    }
    false
}

pub fn json_as_f64(val: &Value) -> Option<f64> {
    val.as_f64()
        .or_else(|| val.as_i64().map(|n| n as f64))
        .or_else(|| val.as_u64().map(|n| n as f64))
        .filter(|f| f.is_finite())
}

pub fn pct_used_to_remaining(used: f64) -> Option<u8> {
    if !used.is_finite() {
        return None;
    }
    let clamped = used.clamp(0.0, 100.0).round() as u8;
    Some(100u8.saturating_sub(clamped))
}

/// Normalizes unix seconds, unix milliseconds, or RFC3339 timestamps into Unix epoch milliseconds.
pub fn parse_resets_at_ms(val: &Value) -> Option<i64> {
    if let Some(n) = val.as_i64() {
        if n >= 10_000_000_000 {
            return Some(n);
        }
        if n >= 1_000_000_000 {
            return n.checked_mul(1_000);
        }
        return None;
    }
    if let Some(f) = val.as_f64().filter(|f| f.is_finite() && *f > 0.0) {
        let n = f.round() as i64;
        if n >= 10_000_000_000 {
            return Some(n);
        }
        if n >= 1_000_000_000 {
            return n.checked_mul(1_000);
        }
        return None;
    }
    if let Some(s) = val.as_str() {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
            return Some(dt.timestamp_millis());
        }
        if let Ok(n) = trimmed.parse::<i64>() {
            if n >= 10_000_000_000 {
                return Some(n);
            }
            if n >= 1_000_000_000 {
                return n.checked_mul(1_000);
            }
        }
    }
    None
}

/// The windows that count for a decision or an alert right now.
pub fn filter_quota_windows(quota: &AgentQuota, now_ms: i64) -> Option<AgentQuota> {
    windows_with_grace(quota, now_ms, QUOTA_RESET_GRACE_MS)
}

/// The windows the daemon keeps and sends to clients (`QUOTA_RETAIN_AFTER_RESET_MS`).
pub fn retained_quota_windows(quota: &AgentQuota, now_ms: i64) -> Option<AgentQuota> {
    windows_with_grace(quota, now_ms, QUOTA_RETAIN_AFTER_RESET_MS)
}

fn windows_with_grace(quota: &AgentQuota, now_ms: i64, grace_ms: i64) -> Option<AgentQuota> {
    if now_ms - quota.updated_at_ms > QUOTA_MAX_AGE_MS {
        return None;
    }
    let windows: Vec<QuotaWindow> = quota
        .windows
        .iter()
        .filter(|w| {
            if let Some(reset) = w.resets_at_ms {
                now_ms < reset + grace_ms
            } else {
                let ttl = if w.label.eq_ignore_ascii_case("5h") {
                    QUOTA_SHORT_WINDOW_TTL_MS
                } else {
                    QUOTA_MAX_AGE_MS
                };
                now_ms - quota.updated_at_ms <= ttl
            }
        })
        .cloned()
        .collect();
    if windows.is_empty() {
        return None;
    }
    Some(AgentQuota {
        agent: quota.agent,
        windows,
        updated_at_ms: quota.updated_at_ms,
    })
}

/// Compares quota slices semantically (agent + windows), ignoring `updated_at_ms` so unchanged
/// 60-second heartbeats refresh TTL in RAM without causing `seq` churn, `fsync`s, or SSE noise.
pub fn quotas_semantically_equal(a: &[AgentQuota], b: &[AgentQuota]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b.iter())
            .all(|(x, y)| x.agent == y.agent && x.windows == y.windows)
}

/// Returns true if quotas changed semantically OR an existing agent's observation timestamp
/// advanced by at least `QUOTA_FRESHNESS_KEEPALIVE_MS` (10m) so active sessions never look stale.
pub fn quotas_changed_or_refreshed(prev: &[AgentQuota], next: &[AgentQuota]) -> bool {
    if !quotas_semantically_equal(prev, next) {
        return true;
    }
    prev.iter().zip(next.iter()).any(|(p, n)| {
        n.updated_at_ms.saturating_sub(p.updated_at_ms) >= QUOTA_FRESHNESS_KEEPALIVE_MS
    })
}

pub fn visible_quotas(map: &BTreeMap<AgentKind, AgentQuota>, now_ms: i64) -> Vec<AgentQuota> {
    map.values()
        .filter_map(|q| retained_quota_windows(q, now_ms))
        .collect()
}

pub fn load_quotas_file(path: &Path) -> QuotasFile {
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return QuotasFile::default(),
        Err(e) => {
            warn!("failed to read {}: {e}", path.display());
            return QuotasFile::default();
        }
    };
    match serde_json::from_str::<QuotasFile>(&raw) {
        Ok(f) => f,
        Err(e) => {
            warn!("ignoring invalid quotas file {}: {e}", path.display());
            QuotasFile::default()
        }
    }
}

pub fn save_quotas_file(path: &Path, file: &QuotasFile) -> Result<()> {
    let mut bytes = serde_json::to_vec_pretty(file)?;
    bytes.push(b'\n');
    HerdallPaths::atomic_write(path, &bytes, Some(0o600))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TranscriptTailScan {
    pub usage_hint: Option<UsageHint>,
    pub outcome_detail: Option<String>,
    /// Gemini `AfterAgent` only: the turn ended on an API error the transcript recorded.
    pub turn_end_hint: Option<TurnEndHint>,
}

fn allowed_transcript_subdirs(agent: AgentKind) -> Option<&'static [&'static str]> {
    match agent {
        AgentKind::Antigravity => Some(&[".gemini", ".antigravity"]),
        AgentKind::Claude => Some(&[".claude"]),
        AgentKind::Codex => Some(&[".codex"]),
        // `~/.gemini/tmp/<project>/chats/session-*.jsonl` (0.39 and later); never Antigravity's
        // own `~/.gemini` folders.
        AgentKind::Gemini => Some(&[".gemini/tmp"]),
        _ => None,
    }
}

fn path_in_allowed_transcript_roots(agent: AgentKind, canon: &Path, home_dir: &Path) -> bool {
    let Some(allowed_roots) = allowed_transcript_subdirs(agent) else {
        return false;
    };
    allowed_roots
        .iter()
        .filter_map(|sub| fs::canonicalize(home_dir.join(sub)).ok())
        .any(|root| canon.starts_with(&root))
}

/// Verifies `raw_path` is a non-symlink regular `.jsonl` file inside the agent's allowed home
/// transcript directory and returns its canonicalized path to prevent intermediate symlink TOCTOU.
pub fn resolve_allowed_transcript_path(
    agent: AgentKind,
    raw_path: &Path,
    home_dir: &Path,
) -> Option<PathBuf> {
    let has_jsonl_ext = raw_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("jsonl"));
    if !has_jsonl_ext {
        return None;
    }
    let sym_meta = fs::symlink_metadata(raw_path).ok()?;
    if sym_meta.file_type().is_symlink() || !sym_meta.file_type().is_file() {
        return None;
    }
    let canon = fs::canonicalize(raw_path).ok()?;
    path_in_allowed_transcript_roots(agent, &canon, home_dir).then_some(canon)
}

pub fn is_allowed_transcript_path(agent: AgentKind, raw_path: &Path, home_dir: &Path) -> bool {
    resolve_allowed_transcript_path(agent, raw_path, home_dir).is_some()
}

/// Safe public entry point used by `herdall emit`: enforces agent-scoped directory allowlist,
/// non-symlink `.jsonl` validation, `O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC`, and macOS `F_GETPATH`
/// fd containment before scanning the canonicalized tail within `budget`.
pub fn scan_transcript_tail_for_emit(
    agent: AgentKind,
    raw_path: &str,
    home_dir: &Path,
    now_ms: i64,
    budget: Duration,
    include_antigravity_outcome: bool,
) -> TranscriptTailScan {
    let path = Path::new(raw_path.trim());
    let Some(canon) = resolve_allowed_transcript_path(agent, path, home_dir) else {
        return TranscriptTailScan::default();
    };
    scan_transcript_path_internal(
        agent,
        &canon,
        Some(home_dir),
        now_ms,
        budget,
        include_antigravity_outcome,
    )
}

/// Safe public entry point used by `herdall emit` / callers needing numeric usage only.
pub fn scan_transcript_tail(
    agent: AgentKind,
    raw_path: &str,
    home_dir: &Path,
    now_ms: i64,
    budget: Duration,
) -> Option<UsageHint> {
    scan_transcript_tail_for_emit(agent, raw_path, home_dir, now_ms, budget, false).usage_hint
}

/// How much of a Codex rollout's tail the daemon reads after a failed `PostModelRequest`. The
/// `task_complete` it looks for is the turn's last record, written ~50 ms after the hook returns.
pub const CODEX_TURN_ERROR_TAIL_BYTES: usize = 256 * 1024;
const CODEX_TURN_ERROR_MAX_LINES: usize = 2_000;
const CODEX_ERROR_INFO_MAX_LEN: usize = 64;

/// Codex `codex_error_info` (codex-rs `protocol/src/codex_error_info.rs`) as one label: a unit
/// variant is a snake_case string (`usage_limit_exceeded`), a variant with fields a single-key
/// object (`{"response_too_many_failed_attempts":{"http_status_code":429}}`), labelled
/// `response_too_many_failed_attempts (http 429)` so the one quota classifier sees the status.
/// Anything else (several keys, a non-token kind) has no label.
pub fn codex_error_info_label(info: &Value) -> Option<String> {
    let (kind, fields) = match info {
        Value::String(s) => (s.as_str(), None),
        Value::Object(map) if map.len() == 1 => {
            let (k, v) = map.iter().next()?;
            (k.as_str(), Some(v))
        }
        _ => return None,
    };
    let is_token = !kind.is_empty()
        && kind.len() <= CODEX_ERROR_INFO_MAX_LEN
        && kind
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if !is_token {
        return None;
    }
    let status = fields
        .and_then(|f| f.get("http_status_code"))
        .and_then(Value::as_u64)
        .filter(|code| (100..=599).contains(code));
    Some(match status {
        Some(code) => format!("{kind} (http {code})"),
        None => kind.to_string(),
    })
}

/// One Codex rollout line, read backward from EOF while looking for how `turn_id` ended:
/// `None` keeps scanning, `Some(None)` is a boundary with no error ending (the turn's own
/// `task_started`, another turn's start or end, `turn_aborted`, or a clean `task_complete`), and
/// `Some(Some(hint))` is the turn's `task_complete` with an `error`. Only `type`, `payload.type`,
/// `payload.turn_id` and `payload.error.{message, codex_error_info}` are read; the message only
/// through `summarize_error` (it carries URLs and reset times).
fn codex_rollout_turn_end(line: &[u8], turn_id: &str) -> Option<Option<TurnEndHint>> {
    #[derive(serde::Deserialize)]
    struct RolloutLine<'a> {
        #[serde(default, rename = "type", borrow)]
        kind: Option<std::borrow::Cow<'a, str>>,
        #[serde(default, borrow)]
        payload: Option<RolloutEvent<'a>>,
    }
    #[derive(serde::Deserialize)]
    struct RolloutEvent<'a> {
        #[serde(default, rename = "type", borrow)]
        kind: Option<std::borrow::Cow<'a, str>>,
        #[serde(default, borrow)]
        turn_id: Option<std::borrow::Cow<'a, str>>,
        #[serde(default)]
        error: Option<Value>,
    }
    if !contains_subslice(line, b"\"event_msg\"")
        || !(contains_subslice(line, b"\"task_") || contains_subslice(line, b"\"turn_aborted\""))
    {
        return None;
    }
    let record = serde_json::from_slice::<RolloutLine<'_>>(line).ok()?;
    if record.kind.as_deref() != Some("event_msg") {
        return None;
    }
    let event = record.payload?;
    match event.kind.as_deref() {
        Some("task_started" | "turn_aborted") => Some(None),
        Some("task_complete") => {
            if event.turn_id.as_deref() != Some(turn_id) {
                return Some(None);
            }
            let Some(error) = event.error.filter(|e| !e.is_null()) else {
                return Some(None);
            };
            let label = error.get("codex_error_info").and_then(codex_error_info_label);
            let message = error
                .get("message")
                .and_then(Value::as_str)
                .and_then(crate::redact::summarize_error);
            let summary = match (label, message) {
                (Some(label), Some(message)) => format!("{label}: {message}"),
                (Some(label), None) => label,
                (None, Some(message)) => message,
                (None, None) => "Codex reported an API error".to_string(),
            };
            Some(Some(TurnEndHint {
                termination_reason: "stop_failure".into(),
                error_summary: Some(summary),
            }))
        }
        _ => None,
    }
}

/// Daemon-side, after a failed Codex `PostModelRequest` hook has returned: did `turn_id` end on an
/// API error? Codex writes `task_complete.error` only after that hook returns, and retries a
/// retryable error up to 6 times in the same turn with no final-attempt marker, so the rollout's
/// `task_complete` is the only final word. The path goes through the transcript allowlist
/// (`~/.codex`, non-symlink `.jsonl`, `O_NOFOLLOW`, fd containment); at most
/// `CODEX_TURN_ERROR_TAIL_BYTES` and `CODEX_TURN_ERROR_MAX_LINES` are read. Blocking: call it from
/// `spawn_blocking`.
pub fn scan_codex_rollout_turn_error(raw_path: &str, home_dir: &Path, turn_id: &str) -> Option<TurnEndHint> {
    let turn_id = turn_id.trim();
    if turn_id.is_empty() {
        return None;
    }
    let canon = resolve_allowed_transcript_path(AgentKind::Codex, Path::new(raw_path.trim()), home_dir)?;
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(&canon)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() {
        return None;
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let fd_canon = crate::file_preview::canonical_path_from_fd(file.as_raw_fd()).ok()?;
        if !path_in_allowed_transcript_roots(AgentKind::Codex, &fd_canon, home_dir) {
            return None;
        }
    }
    let len = meta.len();
    let start = len.saturating_sub(CODEX_TURN_ERROR_TAIL_BYTES as u64);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = vec![0u8; (len - start) as usize];
    let n = read_exact_bounded(&mut file, &mut buf).ok()?;
    buf.truncate(n);
    let body: &[u8] = if start > 0 {
        let nl = buf.iter().position(|&b| b == b'\n')?;
        &buf[nl + 1..]
    } else {
        &buf
    };
    for raw_line in body.rsplit(|&b| b == b'\n').take(CODEX_TURN_ERROR_MAX_LINES) {
        let line = raw_line.strip_suffix(b"\r").unwrap_or(raw_line);
        if line.is_empty() {
            continue;
        }
        if let Some(end) = codex_rollout_turn_end(line, turn_id) {
            return end;
        }
    }
    None
}

fn read_exact_bounded(file: &mut fs::File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match file.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(filled)
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || needle.len() > haystack.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn str_field<'a>(obj: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    for k in keys {
        if let Some(s) = obj.get(*k).and_then(Value::as_str) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

fn parse_antigravity_usage_from_obj(
    obj: &Map<String, Value>,
    pending_tokens: &mut Option<u64>,
) -> Option<UsageHint> {
    let model = str_field(obj, &["model", "modelName"]).map(str::to_string);

    if let Some(tokens) = *pending_tokens {
        if let Some(m) = model {
            let usage = build_session_usage(Some(tokens), None, None, Some(&m), None);
            return Some(UsageHint {
                usage,
                quota: None,
                model: Some(m),
                subscription_auth: false,
            });
        }
        return None;
    }

    let input = obj.get("input_tokens").and_then(Value::as_u64)?;
    let cache_read = obj.get("cache_read_tokens").and_then(Value::as_u64).unwrap_or(0);
    let cache_creation = obj
        .get("cache_creation_tokens")
        .or_else(|| obj.get("cache_creation_input_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let total = input.saturating_add(cache_read).saturating_add(cache_creation);
    if total == 0 {
        return None;
    }

    if let Some(m) = model {
        let usage = build_session_usage(Some(total), None, None, Some(&m), None);
        Some(UsageHint {
            usage,
            quota: None,
            model: Some(m),
            subscription_auth: false,
        })
    } else {
        // e.g. CHECKPOINT line has newest token count without `model`; hold tokens and keep
        // scanning backward in the same chunk for the nearest model slug.
        *pending_tokens = Some(total);
        None
    }
}

/// Inspects a single Antigravity compact transcript JSON object while scanning backward from EOF.
/// Returns `true` when outcome search has settled (either extracted a terminal `PLANNER_RESPONSE`
/// or hit a turn/tool boundary so prior turns and pre-tool narrations never bleed through).
fn inspect_antigravity_outcome_from_obj(
    obj: &Map<String, Value>,
    outcome_detail: &mut Option<String>,
) -> bool {
    let Some(ty) = obj.get("type").and_then(Value::as_str) else {
        return false;
    };
    match ty {
        // Never cross a user turn boundary or a post-response tool result boundary.
        "USER_INPUT" | "GENERIC" | "TOOL_RESULT" => true,
        // Checkpoints and system notifications sit around responses without ending the search.
        "CHECKPOINT" | "SYSTEM_MESSAGE" => false,
        "PLANNER_RESPONSE" => {
            if let Some(src) = obj.get("source").and_then(Value::as_str) {
                if !src.eq_ignore_ascii_case("MODEL") {
                    return false;
                }
            }
            // A PLANNER_RESPONSE with non-empty `tool_calls` is an intermediate step, not final prose.
            if obj
                .get("tool_calls")
                .and_then(Value::as_array)
                .is_some_and(|calls| !calls.is_empty())
            {
                return true;
            }
            if let Some(raw) = str_field(obj, &["content", "response", "text"]) {
                *outcome_detail = crate::redact::summarize_outcome_detail(raw);
            }
            true
        }
        _ => false,
    }
}

/// One line of a Gemini CLI `.jsonl` chat transcript, read backward. Line 1 is session metadata
/// (no `type`); `{"$set": …}` and `{"$rewindTo": …}` are control lines. Message records are
/// `{id, timestamp, type: user|gemini|error|info, content, …}`; a tool `functionResponse` is also
/// a `user` record, and a rewound user line stays in the file. The turn's records are the ones
/// after its last `user` record: an `error` among them (not necessarily the last one: an `info`
/// "This request failed…" follows it in the default error verbosity) is a terminal API error.
/// Only the error record's `content` text is read, and only through `summarize_error`.
fn process_gemini_line(line: &[u8], turn_end_hint: &mut Option<TurnEndHint>, done: &mut bool) {
    #[derive(serde::Deserialize)]
    struct GeminiRecord<'a> {
        #[serde(default, rename = "type", borrow)]
        kind: Option<std::borrow::Cow<'a, str>>,
        #[serde(default)]
        content: Option<Value>,
    }
    let Ok(record) = serde_json::from_slice::<GeminiRecord<'_>>(line) else {
        return;
    };
    match record.kind.as_deref() {
        Some("user") => *done = true,
        Some("error") if turn_end_hint.is_none() => {
            let summary = record
                .content
                .as_ref()
                .and_then(Value::as_str)
                .and_then(crate::redact::summarize_error)
                .unwrap_or_else(|| "Gemini reported an API error".to_string());
            *turn_end_hint = Some(TurnEndHint {
                termination_reason: "stop_failure".into(),
                error_summary: Some(summary),
            });
        }
        _ => {}
    }
}

fn process_antigravity_line(
    line: &[u8],
    pending_tokens: &mut Option<u64>,
    usage_hint: &mut Option<UsageHint>,
    outcome_detail: &mut Option<String>,
    outcome_done: &mut bool,
) {
    let want_usage = usage_hint.is_none();
    let want_outcome = !*outcome_done;
    if !want_usage && !want_outcome {
        return;
    }

    let need_model_only = pending_tokens.is_some();
    let usage_candidate = want_usage
        && if !need_model_only {
            contains_subslice(line, b"\"input_tokens\"")
        } else {
            contains_subslice(line, b"\"model\"") || contains_subslice(line, b"\"modelName\"")
        };
    let outcome_candidate = want_outcome && contains_subslice(line, b"\"type\"");

    if !usage_candidate && !outcome_candidate {
        return;
    }
    let Ok(val) = serde_json::from_slice::<Value>(line) else {
        return;
    };
    let Some(obj) = val.as_object() else {
        return;
    };

    if usage_candidate {
        if let Some(hint) = parse_antigravity_usage_from_obj(obj, pending_tokens) {
            *usage_hint = Some(hint);
        }
    }
    if outcome_candidate && inspect_antigravity_outcome_from_obj(obj, outcome_detail) {
        *outcome_done = true;
    }
}

fn parse_claude_transcript_line(
    line: &[u8],
    home_dir: Option<&Path>,
    subscription_auth: bool,
) -> Option<UsageHint> {
    if !contains_subslice(line, b"\"input_tokens\"") {
        return None;
    }
    let val: Value = serde_json::from_slice(line).ok()?;
    let obj = val.as_object()?;
    if obj.get("isSidechain").and_then(Value::as_bool) == Some(true) {
        return None;
    }

    let msg_obj = obj.get("message").and_then(Value::as_object);
    let usage_obj = msg_obj
        .and_then(|m| m.get("usage"))
        .and_then(Value::as_object)
        .or_else(|| obj.get("usage").and_then(Value::as_object))?;

    let input = usage_obj.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
    let cache_creation = usage_obj
        .get("cache_creation_input_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let cache_read = usage_obj
        .get("cache_read_input_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let total = input.saturating_add(cache_creation).saturating_add(cache_read);
    if total == 0 {
        return None;
    }

    let model = msg_obj
        .and_then(|m| str_field(m, &["model"]))
        .or_else(|| str_field(obj, &["model"]))
        .or_else(|| str_field(obj, &["requestedModel"]))
        .map(str::to_string);

    let catalog_window = match (model.as_deref(), home_dir) {
        (Some(m), Some(h)) => lookup_claude_catalog_context_window(m, h),
        _ => None,
    };
    let usage = build_session_usage(Some(total), catalog_window, None, model.as_deref(), None)?;
    Some(UsageHint {
        usage: Some(usage),
        quota: None,
        model,
        subscription_auth,
    })
}

fn parse_codex_window(w_obj: &Map<String, Value>, default_label: &str) -> Option<QuotaWindow> {
    let used = w_obj
        .get("used_percent")
        .or_else(|| w_obj.get("used_percentage"))
        .and_then(json_as_f64)?;
    let remaining_pct = pct_used_to_remaining(used)?;
    let label = match w_obj
        .get("window_minutes")
        .or_else(|| w_obj.get("window_mins"))
        .and_then(Value::as_u64)
    {
        Some(m) if m > 0 && m <= 360 => "5h".to_string(),
        Some(m) if m > 360 => "7d".to_string(),
        _ => default_label.to_string(),
    };
    let resets_at_ms = w_obj.get("resets_at").and_then(parse_resets_at_ms);
    Some(QuotaWindow {
        label,
        remaining_pct,
        resets_at_ms,
        period: None,
    })
}

/// Codex `individual_limit` (`SpendControlLimitSnapshot {unit, limit, used, remaining_percent,
/// resets_at}`) as the `spend` window. Codex reports no billing period, so `period` stays `None`.
fn parse_codex_spend_window(limit: &Map<String, Value>) -> Option<QuotaWindow> {
    let remaining = limit.get("remaining_percent").and_then(Value::as_i64)?;
    Some(QuotaWindow {
        label: QUOTA_WINDOW_SPEND.to_string(),
        remaining_pct: remaining.clamp(0, 100) as u8,
        resets_at_ms: limit.get("resets_at").and_then(parse_resets_at_ms),
        period: None,
    })
}

/// Codex's own "limit reached" flags make the matching window exhausted (0%), so the quota bar
/// and Baton Pass agree with Codex even before `used_percent` reaches 100:
/// `spend_control_reached` and the `workspace_*` reached types exhaust the spend window (a
/// `quota` window when there is none); any other reached type (`rate_limit_reached`) exhausts the
/// most-used of 5h/7d.
fn mark_codex_limit_reached(rl: &Map<String, Value>, windows: &mut Vec<QuotaWindow>) {
    let spend_reached = rl.get("spend_control_reached").and_then(Value::as_bool) == Some(true);
    let reached_type = rl.get("rate_limit_reached_type").and_then(Value::as_str);
    if spend_reached || reached_type.is_some_and(|t| t.starts_with("workspace_")) {
        match windows.iter_mut().find(|w| w.label == QUOTA_WINDOW_SPEND) {
            Some(spend) => spend.remaining_pct = 0,
            None => windows.push(QuotaWindow {
                label: "quota".to_string(),
                remaining_pct: 0,
                resets_at_ms: None,
                period: None,
            }),
        }
    } else if reached_type.is_some() {
        match windows
            .iter_mut()
            .filter(|w| w.label != QUOTA_WINDOW_SPEND)
            .min_by_key(|w| w.remaining_pct)
        {
            Some(binding) => binding.remaining_pct = 0,
            None => windows.push(QuotaWindow {
                label: "quota".to_string(),
                remaining_pct: 0,
                resets_at_ms: None,
                period: None,
            }),
        }
    }
}

fn parse_codex_rollout_line(line: &[u8], now_ms: i64) -> Option<UsageHint> {
    if !contains_subslice(line, b"\"token_count\"") {
        return None;
    }
    let val: Value = serde_json::from_slice(line).ok()?;
    let obj = val.as_object()?;
    let payload = if obj.get("type").and_then(Value::as_str) == Some("event_msg") {
        obj.get("payload").and_then(Value::as_object)?
    } else {
        obj
    };
    if payload.get("type").and_then(Value::as_str) != Some("token_count") {
        return None;
    }

    let info = payload.get("info").and_then(Value::as_object);
    // Codex `last_token_usage.input_tokens` ALREADY includes `cached_input_tokens`; NEVER add
    // `cached_input_tokens` and NEVER use cumulative `total_token_usage`.
    let context_tokens = info
        .and_then(|i| i.get("last_token_usage"))
        .and_then(Value::as_object)
        .and_then(|u| u.get("input_tokens"))
        .and_then(Value::as_u64)
        .filter(|&t| t > 0);
    let context_window_tokens = info
        .and_then(|i| i.get("model_context_window"))
        .and_then(Value::as_u64)
        .filter(|&w| w > 0);
    let model = str_field(payload, &["model"])
        .or_else(|| info.and_then(|i| str_field(i, &["model"])))
        .or_else(|| str_field(obj, &["model"]))
        .map(str::to_string);

    let usage = build_session_usage(
        context_tokens,
        context_window_tokens,
        None,
        model.as_deref(),
        None,
    );

    let rl_obj = payload
        .get("rate_limits")
        .or_else(|| info.and_then(|i| i.get("rate_limits")))
        .and_then(Value::as_object);

    let quota = rl_obj.and_then(|rl| {
        // Codex keeps one snapshot per `limit_id`; a missing id is its default `"codex"` bucket
        // (`merge_rate_limit_fields`). Any other bucket (a model-scoped limit) would overwrite
        // the default 5h/7d windows, so it is ignored.
        if !matches!(rl.get("limit_id"), None | Some(Value::Null))
            && rl.get("limit_id").and_then(Value::as_str) != Some("codex")
        {
            return None;
        }
        let mut windows = Vec::new();
        for (key, fallback_label) in [("primary", "5h"), ("secondary", "7d")] {
            if let Some(w_obj) = rl.get(key).and_then(Value::as_object) {
                if let Some(win) = parse_codex_window(w_obj, fallback_label) {
                    if !windows.iter().any(|existing: &QuotaWindow| existing.label == win.label) {
                        windows.push(win);
                    }
                }
            }
        }
        if let Some(spend) = rl
            .get("individual_limit")
            .and_then(Value::as_object)
            .and_then(parse_codex_spend_window)
        {
            windows.push(spend);
        }
        mark_codex_limit_reached(rl, &mut windows);
        if windows.is_empty() {
            return None;
        }
        let updated_at_ms = obj
            .get("timestamp")
            .and_then(parse_resets_at_ms)
            .unwrap_or(now_ms);
        Some(AgentQuota {
            agent: AgentKind::Codex,
            windows,
            updated_at_ms,
        })
    });

    if usage.is_none() && quota.is_none() {
        return None;
    }

    Some(UsageHint {
        usage,
        quota,
        model,
        subscription_auth: false,
    })
}

/// Backward chunked tail scanner over a local `.jsonl` transcript file.
/// Opens with `O_NONBLOCK | O_NOFOLLOW | O_CLOEXEC`, validates `is_file()` + macOS `F_GETPATH`
/// fd containment, reads at most `TAIL_MAX_BYTES` (512 KiB) in `32 KiB` chunks within `budget`
/// (capped at 10ms), handles lines > 32 KiB via carry buffer, and tracks usage and optional
/// Antigravity terminal outcome independently.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn scan_transcript_path_unchecked(
    agent: AgentKind,
    path: &Path,
    now_ms: i64,
    budget: Duration,
) -> Option<UsageHint> {
    scan_transcript_path_internal(agent, path, None, now_ms, budget, false).usage_hint
}

fn chunk_has_claude_subscription_auth(slice: &[u8]) -> bool {
    contains_subslice(slice, b"\"oauth-20")
        || (contains_subslice(slice, b"\"api-request-route\"")
            && contains_subslice(slice, b"\"credential\":\"login\""))
}

pub(crate) fn scan_transcript_path_internal(
    agent: AgentKind,
    path: &Path,
    home_dir: Option<&Path>,
    now_ms: i64,
    budget: Duration,
    include_antigravity_outcome: bool,
) -> TranscriptTailScan {
    let started = Instant::now();
    let cap = budget.min(TAIL_MAX_BUDGET);
    if cap.is_zero() {
        return TranscriptTailScan::default();
    }

    let Ok(mut file) = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
    else {
        return TranscriptTailScan::default();
    };
    let Ok(meta) = file.metadata() else {
        return TranscriptTailScan::default();
    };
    if !meta.is_file() {
        return TranscriptTailScan::default();
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if let Some(home) = home_dir {
        let Ok(fd_canon) = crate::file_preview::canonical_path_from_fd(file.as_raw_fd()) else {
            return TranscriptTailScan::default();
        };
        if !path_in_allowed_transcript_roots(agent, &fd_canon, home) {
            return TranscriptTailScan::default();
        }
    }
    let file_len = meta.len();
    if file_len == 0 {
        return TranscriptTailScan::default();
    }

    let mut offset = file_len;
    let mut bytes_read_total = 0usize;
    let mut carry: Vec<u8> = Vec::new();
    let mut ag_pending_tokens: Option<u64> = None;
    let mut saw_claude_oauth = false;
    let mut usage_hint: Option<UsageHint> = None;
    let mut outcome_detail: Option<String> = None;
    let mut outcome_done = match agent {
        AgentKind::Antigravity => !include_antigravity_outcome,
        // Gemini reads no usage; the scan ends at the turn's `user` record.
        AgentKind::Gemini => false,
        _ => true,
    };
    let mut turn_end_hint: Option<TurnEndHint> = None;
    // Gemini transcripts carry no usage the scan reads, so only the outcome search bounds it.
    let needs_usage = agent != AgentKind::Gemini;

    while offset > 0 && bytes_read_total < TAIL_MAX_BYTES && started.elapsed() < cap {
        if (usage_hint.is_some() || !needs_usage) && outcome_done {
            break;
        }
        let remaining_bytes = TAIL_MAX_BYTES - bytes_read_total;
        let read_len = (TAIL_CHUNK_BYTES as u64)
            .min(offset)
            .min(remaining_bytes as u64) as usize;
        if read_len == 0 {
            break;
        }
        offset -= read_len as u64;
        if file.seek(SeekFrom::Start(offset)).is_err() {
            break;
        }
        let mut chunk = vec![0u8; read_len];
        let n = match read_exact_bounded(&mut file, &mut chunk) {
            Ok(n) if n > 0 => n,
            _ => break,
        };
        chunk.truncate(n);
        bytes_read_total += n;

        let buf = if carry.is_empty() {
            chunk
        } else {
            let mut combined = Vec::with_capacity(chunk.len() + carry.len());
            combined.extend_from_slice(&chunk);
            combined.extend_from_slice(&carry);
            carry.clear();
            combined
        };

        let scan_slice: &[u8] = if offset > 0 {
            match buf.iter().position(|&b| b == b'\n') {
                Some(nl) => {
                    carry = buf[..nl].to_vec();
                    &buf[nl + 1..]
                }
                None => {
                    // Single JSONL line spans > 32 KiB: retain full buffer as carry and continue
                    // reading earlier chunks up to TAIL_MAX_BYTES.
                    carry = buf;
                    continue;
                }
            }
        } else {
            &buf[..]
        };

        if agent == AgentKind::Claude && !saw_claude_oauth {
            saw_claude_oauth = chunk_has_claude_subscription_auth(scan_slice);
        }

        for raw_line in scan_slice.rsplit(|&b| b == b'\n') {
            if started.elapsed() >= cap || ((usage_hint.is_some() || !needs_usage) && outcome_done) {
                break;
            }
            let line = raw_line.strip_suffix(b"\r").unwrap_or(raw_line);
            if line.is_empty() {
                continue;
            }
            match agent {
                AgentKind::Antigravity => process_antigravity_line(
                    line,
                    &mut ag_pending_tokens,
                    &mut usage_hint,
                    &mut outcome_detail,
                    &mut outcome_done,
                ),
                AgentKind::Claude => {
                    if usage_hint.is_none() {
                        usage_hint = parse_claude_transcript_line(line, home_dir, saw_claude_oauth);
                    }
                }
                AgentKind::Codex => {
                    if usage_hint.is_none() {
                        usage_hint = parse_codex_rollout_line(line, now_ms);
                    }
                }
                AgentKind::Gemini => process_gemini_line(line, &mut turn_end_hint, &mut outcome_done),
                _ => return TranscriptTailScan::default(),
            }
        }
    }

    // If Antigravity captured a newer CHECKPOINT token count without finding an older model line
    // within budget, still emit raw tokens (no fake percentage).
    if usage_hint.is_none() {
        if let Some(tokens) = ag_pending_tokens {
            usage_hint = Some(UsageHint {
                usage: build_session_usage(Some(tokens), None, None, None, None),
                quota: None,
                model: None,
                subscription_auth: false,
            });
        }
    }

    TranscriptTailScan {
        usage_hint,
        outcome_detail,
        turn_end_hint,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;

    #[test]
    fn model_context_window_lookup_and_over_window_guard() {
        assert_eq!(lookup_context_window("claude-opus-4-6"), Some(1_000_000));
        assert_eq!(lookup_context_window("claude-sonnet-4-6"), Some(1_000_000));
        assert_eq!(lookup_context_window("claude-opus-5-5"), Some(1_000_000));
        assert_eq!(lookup_context_window("claude-haiku-5-5"), Some(1_000_000));
        assert_eq!(lookup_context_window("claude-fable-5-2"), Some(1_000_000));
        assert_eq!(lookup_context_window("claude-sonnet-4-5"), Some(200_000));
        assert_eq!(lookup_context_window("claude-haiku-4-5-20251001"), Some(200_000));
        assert_eq!(lookup_context_window("claude-sonnet-4-5[1m]"), Some(1_000_000));
        assert_eq!(lookup_context_window("claude-opus-4-6-1m"), Some(1_000_000));
        assert_eq!(lookup_context_window("gemini-4-neon-xhigh"), Some(1_000_000));
        assert_eq!(lookup_context_window("gemini-2.5-pro"), Some(1_000_000));
        assert_eq!(lookup_context_window("gemini-1.0-pro"), None);
        assert_eq!(lookup_context_window("gpt-4.1"), Some(1_047_576));
        assert_eq!(lookup_context_window("gpt-4o"), Some(128_000));
        assert_eq!(lookup_context_window("o3-mini"), Some(200_000));
        assert_eq!(lookup_context_window("custom-unknown-llm"), None);

        // Over-window guard: if context_tokens exceeds guessed window (200k on 4-5), omit guessed window & pct
        let u = build_session_usage(Some(420_000), None, None, Some("claude-sonnet-4-5"), None)
            .unwrap();
        assert_eq!(u.context_tokens, Some(420_000));
        assert_eq!(u.context_window_tokens, None);
        assert_eq!(u.context_used_pct, None);

        // Explicit window is always trusted
        let u2 = build_session_usage(Some(128_000), Some(200_000), None, Some("unknown"), None)
            .unwrap();
        assert_eq!(u2.context_window_tokens, Some(200_000));
        assert_eq!(u2.context_used_pct, Some(64));

        // Zero cost returns None
        assert_eq!(usd_to_micros(0.0), None);
        assert_eq!(usd_to_micros(-1.0), None);
        assert_eq!(usd_to_micros(1.45), Some(1_450_000));
    }

    #[test]
    fn sticky_merge_preserves_cost_and_ignores_zero_reset() {
        let existing = SessionUsage {
            context_tokens: Some(120_000),
            context_window_tokens: Some(200_000),
            context_used_pct: Some(60),
            cost_usd_micros: Some(1_450_000),
        };
        // Transcript update with newer tokens but no cost preserves existing cost
        let incoming = SessionUsage {
            context_tokens: Some(150_000),
            context_window_tokens: None,
            context_used_pct: None,
            cost_usd_micros: None,
        };
        let merged = merge_session_usage(Some(&existing), &incoming, Some("claude-sonnet-4-5"));
        assert_eq!(merged.context_tokens, Some(150_000));
        assert_eq!(merged.context_window_tokens, Some(200_000));
        assert_eq!(merged.context_used_pct, Some(75));
        assert_eq!(merged.cost_usd_micros, Some(1_450_000));
        assert!(usage_materially_changed(Some(&existing), &merged));

        // Streaming zero-token / null current_usage frame (e.g. Claude StatusLine `current_usage: null, used_percentage: 0`)
        // passes through `build_session_usage` with `context_tokens: None, context_used_pct: Some(0)`
        // and MUST NOT overwrite live context with `0% · 150k / 200k`!
        let zero_delta = build_session_usage(None, Some(200_000), Some(0), None, None).unwrap();
        assert_eq!(zero_delta.context_tokens, None);
        assert_eq!(zero_delta.context_used_pct, Some(0));
        let merged2 = merge_session_usage(Some(&merged), &zero_delta, None);
        assert_eq!(merged2, merged);
        assert!(!usage_materially_changed(Some(&merged), &merged2));
    }

    #[test]
    fn scans_antigravity_transcript_across_chunks_and_merges_checkpoint_with_model() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("transcript.jsonl");
        let mut f = fs::File::create(&path).unwrap();
        // > 40 KiB of padding prose earlier in file (verifying multi-chunk backward seek)
        let pad = "x".repeat(45_000);
        writeln!(f, r#"{{"type":"USER_INPUT","text":"{pad}"}}"#).unwrap();
        writeln!(
            f,
            r#"{{"type":"PLANNER_RESPONSE","model":"gemini-4-neon-xhigh","input_tokens":8888,"cache_read_tokens":494094,"output_tokens":827}}"#
        )
        .unwrap();
        writeln!(
            f,
            r#"{{"type":"CHECKPOINT","input_tokens":18109,"cache_read_tokens":502983,"output_tokens":7694}}"#
        )
        .unwrap();
        // Even a > 35 KiB trailing line without input_tokens must not defeat backward chunk scan
        let trailing_tool = "y".repeat(36_000);
        writeln!(f, r#"{{"type":"TOOL_RESULT","body":"{trailing_tool}"}}"#).unwrap();

        let hint =
            scan_transcript_path_unchecked(AgentKind::Antigravity, &path, 1_700_000_000_000, TAIL_MAX_BUDGET)
                .unwrap();
        assert_eq!(hint.model.as_deref(), Some("gemini-4-neon-xhigh"));
        let usage = hint.usage.unwrap();
        // CHECKPOINT's newer tokens (18109 + 502983 = 521092) + PLANNER_RESPONSE's model (1M window) -> 52%
        assert_eq!(usage.context_tokens, Some(521_092));
        assert_eq!(usage.context_window_tokens, Some(1_000_000));
        assert_eq!(usage.context_used_pct, Some(52));
    }

    #[test]
    fn scans_claude_transcript_skipping_sidechain() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("session.jsonl");
        let mut f = fs::File::create(&path).unwrap();
        writeln!(
            f,
            r#"{{"type":"assistant","isSidechain":false,"message":{{"model":"claude-opus-4-6","usage":{{"input_tokens":12000,"cache_creation_input_tokens":8000,"cache_read_input_tokens":100000,"output_tokens":500}}}}}}"#
        )
        .unwrap();
        writeln!(
            f,
            r#"{{"type":"assistant","isSidechain":true,"message":{{"model":"claude-haiku-4-5","usage":{{"input_tokens":999,"cache_read_input_tokens":1}}}}}}"#
        )
        .unwrap();

        let hint =
            scan_transcript_path_unchecked(AgentKind::Claude, &path, 1_700_000_000_000, TAIL_MAX_BUDGET)
                .unwrap();
        assert_eq!(hint.model.as_deref(), Some("claude-opus-4-6"));
        let usage = hint.usage.unwrap();
        assert_eq!(usage.context_tokens, Some(120_000));
        assert_eq!(usage.context_window_tokens, Some(1_000_000));
        assert_eq!(usage.context_used_pct, Some(12));
        assert!(!hint.subscription_auth);
    }

    #[test]
    fn claude_desktop_oauth_transcript_reads_catalog_and_marks_subscription_auth() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path();
        let cat_dir = home.join(".claude/cache/model-catalog");
        fs::create_dir_all(&cat_dir).unwrap();
        fs::write(
            cat_dir.join("test-ccd.json"),
            r#"{"catalog":{"config":{"models":[{"id":"claude-custom-preview","runtime":{"max_input_tokens":1000000}}]}}}"#,
        )
        .unwrap();

        let proj = home.join(".claude/projects");
        fs::create_dir_all(&proj).unwrap();
        let path = proj.join("desktop.jsonl");
        let mut f = fs::File::create(&path).unwrap();
        writeln!(
            f,
            r#"{{"type":"api-request","params":{{"model":"claude-custom-preview","betas":["oauth-2025-04-20"]}}}}"#
        )
        .unwrap();
        writeln!(
            f,
            r#"{{"type":"assistant","isSidechain":false,"message":{{"model":"claude-custom-preview","usage":{{"input_tokens":158600,"output_tokens":200}}}}}}"#
        )
        .unwrap();

        let hint = scan_transcript_tail(
            AgentKind::Claude,
            path.to_str().unwrap(),
            home,
            1_700_000_000_000,
            TAIL_MAX_BUDGET,
        )
        .unwrap();
        assert!(hint.subscription_auth);
        let usage = hint.usage.unwrap();
        assert_eq!(usage.context_window_tokens, Some(1_000_000));
        assert_eq!(usage.context_used_pct, Some(16));
    }

    #[test]
    fn parses_429_quota_exhausted_reset_countdown() {
        let now_ms = 1_797_000_000_000i64;
        let q = parse_quota_exhausted_from_error(
            AgentKind::Antigravity,
            "transport error (ResourceExhausted, HTTP 429): Individual quota reached. Resets in 122h38m19s.",
            now_ms,
        )
        .unwrap();
        assert_eq!(q.agent, AgentKind::Antigravity);
        assert_eq!(q.windows.len(), 1);
        assert_eq!(q.windows[0].label, "7d");
        assert_eq!(q.windows[0].remaining_pct, 0);
        let expected_ms = now_ms + (122 * 3600 + 38 * 60 + 19) * 1000;
        assert_eq!(q.windows[0].resets_at_ms, Some(expected_ms));

        assert!(parse_quota_exhausted_from_error(AgentKind::Antigravity, "network timeout", now_ms).is_none());
    }

    #[test]
    fn single_quota_classifier_covers_every_agent_error_shape() {
        // Union of the four classifiers it replaced, plus Claude Code `StopFailure` values
        // captured live (Phase 0, Claude Code 2.1.351).
        let quota = [
            "HTTP 429 quota exceeded",
            "transport error (ResourceExhausted, HTTP 429)",
            "RESOURCE_EXHAUSTED: Individual quota reached",
            "insufficient_quota",
            "Rate limit reached for requests",
            "rate_limit: API Error: Request rejected (429) · rate limited",
            "rate_limit",
            "Claude usage limit reached. Resets at 4pm",
        ];
        for text in quota {
            assert!(is_quota_or_rate_limit_error(text), "should be quota: {text}");
        }
        let other = [
            "server_error: API Error: 529 Overloaded",
            "authentication_failed: Invalid API key",
            "network timeout",
            "max_output_tokens",
            "",
        ];
        for text in other {
            assert!(!is_quota_or_rate_limit_error(text), "should not be quota: {text}");
        }
        // The headline and the handoff path must agree with the parser on the StopFailure shape.
        let sf = "rate_limit: API Error: Request rejected (429)";
        assert_eq!(crate::summary::classify_error_headline(sf).0, "Quota / rate limit reached");
        assert!(parse_quota_exhausted_from_error(AgentKind::Claude, sf, 1).is_some());
    }

    #[test]
    fn scans_codex_rollout_using_last_token_usage_and_rate_limits() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("rollout-2026.jsonl");
        let mut f = fs::File::create(&path).unwrap();
        writeln!(
            f,
            r#"{{"timestamp":"2026-12-09T10:00:00Z","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":9999999}},"last_token_usage":{{"input_tokens":64000,"cached_input_tokens":40000,"output_tokens":800}},"model_context_window":256000}},"rate_limits":{{"primary":{{"used_percent":16.0,"window_minutes":300,"resets_at":1796830000}},"secondary":{{"used_percent":9.4,"window_minutes":10080,"resets_at":1797400000}}}}}}}}"#
        )
        .unwrap();

        let hint =
            scan_transcript_path_unchecked(AgentKind::Codex, &path, 1_796_820_000_000, TAIL_MAX_BUDGET)
                .unwrap();
        let usage = hint.usage.unwrap();
        // MUST use last_token_usage.input_tokens (64000), NOT 64000+40000 and NOT total_token_usage
        assert_eq!(usage.context_tokens, Some(64_000));
        assert_eq!(usage.context_window_tokens, Some(256_000));
        assert_eq!(usage.context_used_pct, Some(25));

        let quota = hint.quota.unwrap();
        assert_eq!(quota.agent, AgentKind::Codex);
        assert_eq!(quota.windows.len(), 2);
        assert_eq!(quota.windows[0].label, "5h");
        assert_eq!(quota.windows[0].remaining_pct, 84);
        assert_eq!(quota.windows[0].resets_at_ms, Some(1_796_830_000_000));
        assert_eq!(quota.windows[1].label, "7d");
        assert_eq!(quota.windows[1].remaining_pct, 91);
        assert_eq!(
            quota.updated_at_ms,
            DateTime::parse_from_rfc3339("2026-12-09T10:00:00Z")
                .unwrap()
                .timestamp_millis()
        );

        // Handles rate_limits: null gracefully
        let path2 = tmp.path().join("rollout-null.jsonl");
        fs::write(
            &path2,
            r#"{"type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":10000},"model_context_window":100000},"rate_limits":null}}"#,
        )
        .unwrap();
        let hint2 =
            scan_transcript_path_unchecked(AgentKind::Codex, &path2, 1_796_820_000_000, TAIL_MAX_BUDGET)
                .unwrap();
        assert_eq!(hint2.usage.unwrap().context_used_pct, Some(10));
        assert!(hint2.quota.is_none());
    }

    #[test]
    fn codex_rate_limits_follow_the_limit_id_rule_and_map_the_spend_limit() {
        let lines: Vec<&str> = include_str!("../tests/fixtures/codex_rollout_token_count_rate_limits.jsonl")
            .lines()
            .collect();
        type Window = (String, u8, Option<i64>, Option<String>);
        let windows = |line: &str| -> Option<Vec<Window>> {
            let hint = parse_codex_rollout_line(line.as_bytes(), 1)?;
            hint.quota.map(|q| {
                assert_eq!(q.agent, AgentKind::Codex);
                q.windows
                    .into_iter()
                    .map(|w| (w.label, w.remaining_pct, w.resets_at_ms, w.period))
                    .collect()
            })
        };
        let w = |label: &str, pct: u8, resets_s: i64| {
            (label.to_string(), pct, Some(resets_s * 1000), None::<String>)
        };

        // No `limit_id` (Codex's default bucket): 5h, 7d and the individual spend limit.
        assert_eq!(
            windows(lines[0]),
            Some(vec![w("5h", 84, 1_797_792_000), w("7d", 91, 1_798_300_000), w("spend", 68, 1_799_000_000)])
        );
        // `limit_id: "codex"` is the same bucket.
        assert_eq!(windows(lines[1]), Some(vec![w("5h", 79, 1_797_792_000), w("7d", 90, 1_798_300_000)]));
        // Another bucket (a model-scoped limit) never fills 5h/7d; the context usage still counts.
        let foreign = parse_codex_rollout_line(lines[2].as_bytes(), 1).unwrap();
        assert!(foreign.quota.is_none());
        assert_eq!(foreign.usage.unwrap().context_tokens, Some(72_000));
        // A spend-only frame carries only `spend`; spend control reached means exhausted.
        assert_eq!(windows(lines[3]), Some(vec![w("spend", 0, 1_799_000_000)]));
        // `rate_limit_reached_type` exhausts the binding window even below 100% used.
        assert_eq!(windows(lines[4]), Some(vec![w("5h", 0, 1_797_792_000), w("7d", 60, 1_798_300_000)]));

        // Spend control reached with a remaining percent still above 0 is exhausted too.
        let mut v: Value = serde_json::from_str(lines[0]).unwrap();
        v["payload"]["rate_limits"]["spend_control_reached"] = serde_json::json!(true);
        let spend = windows(&v.to_string()).unwrap();
        assert_eq!(spend[2], w("spend", 0, 1_799_000_000));
        // A workspace limit with no spend window still reports an exhausted quota.
        let mut v: Value = serde_json::from_str(lines[1]).unwrap();
        v["payload"]["rate_limits"]["rate_limit_reached_type"] =
            serde_json::json!("workspace_owner_credits_depleted");
        let ws = windows(&v.to_string()).unwrap();
        assert_eq!(ws.last().unwrap(), &("quota".to_string(), 0, None, None));
        // A malformed individual limit is ignored.
        let mut v: Value = serde_json::from_str(lines[1]).unwrap();
        v["payload"]["rate_limits"]["individual_limit"] = serde_json::json!({"remaining_percent": "lots"});
        assert_eq!(windows(&v.to_string()).unwrap().len(), 2);
    }

    #[test]
    fn allowlist_enforces_agent_scope_jsonl_and_rejects_symlinks() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path();
        let claude_dir = home.join(".claude/projects");
        fs::create_dir_all(&claude_dir).unwrap();
        let real_file = claude_dir.join("s1.jsonl");
        fs::write(&real_file, "{}\n").unwrap();

        assert!(is_allowed_transcript_path(AgentKind::Claude, &real_file, home));
        assert!(!is_allowed_transcript_path(AgentKind::Codex, &real_file, home));

        let non_jsonl = claude_dir.join("s1.txt");
        fs::write(&non_jsonl, "{}\n").unwrap();
        assert!(!is_allowed_transcript_path(AgentKind::Claude, &non_jsonl, home));

        let outside = home.join("secret.jsonl");
        fs::write(&outside, "{}\n").unwrap();
        assert!(!is_allowed_transcript_path(AgentKind::Claude, &outside, home));

        let sym = claude_dir.join("link.jsonl");
        std::os::unix::fs::symlink(&real_file, &sym).unwrap();
        assert!(!is_allowed_transcript_path(AgentKind::Claude, &sym, home));
    }

    #[test]
    fn quota_expiry_and_semantic_equality() {
        let t0 = 1_800_000_000_000i64;
        let q = AgentQuota {
            agent: AgentKind::Claude,
            windows: vec![
                QuotaWindow {
                    label: "5h".into(),
                    remaining_pct: 76,
                    resets_at_ms: Some(t0 + 10_000),
                    period: None,
                },
                QuotaWindow {
                    label: "7d".into(),
                    remaining_pct: 58,
                    resets_at_ms: Some(t0 + 3_600_000),
                    period: None,
                },
            ],
            updated_at_ms: t0,
        };
        // Within 60s grace after 5h reset -> still visible
        let kept = filter_quota_windows(&q, t0 + 10_000 + 59_000).unwrap();
        assert_eq!(kept.windows.len(), 2);

        // Past 60s grace after 5h reset -> 5h drops, 7d stays
        let kept2 = filter_quota_windows(&q, t0 + 10_000 + 60_000).unwrap();
        assert_eq!(kept2.windows.len(), 1);
        assert_eq!(kept2.windows[0].label, "7d");
        // Clients still get it for ten minutes, for the wait advice.
        assert_eq!(retained_quota_windows(&q, t0 + 10_000 + 599_000).unwrap().windows.len(), 2);
        assert_eq!(retained_quota_windows(&q, t0 + 10_000 + 600_000).unwrap().windows.len(), 1);

        // Older than 24h -> whole quota drops
        assert!(filter_quota_windows(&q, t0 + QUOTA_MAX_AGE_MS + 1).is_none());

        // Semantic equality ignores updated_at_ms
        let mut q_newer = q.clone();
        q_newer.updated_at_ms = t0 + 60_000;
        assert!(quotas_semantically_equal(
            std::slice::from_ref(&q),
            std::slice::from_ref(&q_newer)
        ));

        // Freshness keepalive suppresses 60s unchanged heartbeats, refreshes at >= 10m
        assert!(!quotas_changed_or_refreshed(
            std::slice::from_ref(&q),
            &[q_newer]
        ));
        let mut q_10m = q.clone();
        q_10m.updated_at_ms = t0 + QUOTA_FRESHNESS_KEEPALIVE_MS;
        assert!(quotas_changed_or_refreshed(&[q], &[q_10m]));
    }

    /// Gemini CLI 0.74.1 `.jsonl` chat transcripts as they stood when `AfterAgent` fired (spike
    /// 0.2): the error record of the turn (after its last `user` record, a rewound user line or a
    /// tool `functionResponse` included) becomes a `stop_failure` hint, even when an `info`
    /// record follows it; a completed turn gives none.
    #[test]
    fn gemini_after_agent_transcript_tail_yields_the_turn_error() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path();
        let chats = home.join(".gemini/tmp/proj/chats");
        fs::create_dir_all(&chats).unwrap();
        let scan = |content: &str| {
            let tp = chats.join("session-2026-12-20T11-50-5f059fa9.jsonl");
            fs::write(&tp, content).unwrap();
            scan_transcript_tail_for_emit(
                AgentKind::Gemini,
                tp.to_str().unwrap(),
                home,
                1_700_000_000_000,
                TAIL_MAX_BUDGET,
                false,
            )
        };
        let failure = |content: &str| {
            let hint = scan(content).turn_end_hint.expect("an error turn gives a hint");
            assert_eq!(hint.termination_reason, "stop_failure");
            hint.error_summary.expect("error text")
        };

        let quota = failure(include_str!("../tests/fixtures/gemini_transcript_quota_429.jsonl"));
        assert!(quota.starts_with("[API Error: You have exhausted your daily quota on this model.]"));
        assert!(is_quota_or_rate_limit_error(&quota));
        for fixture in [
            include_str!("../tests/fixtures/gemini_transcript_400.jsonl"),
            include_str!("../tests/fixtures/gemini_transcript_tool_then_400.jsonl"),
        ] {
            let err = failure(fixture);
            assert!(err.contains("INVALID_ARGUMENT"), "{err}");
            assert!(!is_quota_or_rate_limit_error(&err));
        }
        let server = failure(include_str!("../tests/fixtures/gemini_transcript_500_full_verbosity.jsonl"));
        assert!(server.contains("\"code\":500"), "{server}");
        assert!(!is_quota_or_rate_limit_error(&server));

        let completed = scan(include_str!("../tests/fixtures/gemini_transcript_completed.jsonl"));
        assert_eq!(completed, TranscriptTailScan::default());

        // An error of an earlier turn never ends the next one.
        let next_turn = format!(
            "{}{}\n",
            include_str!("../tests/fixtures/gemini_transcript_400.jsonl"),
            r#"{"id": "u2", "timestamp": "2026-12-20T11:49:00.000Z", "type": "user", "content": [{"text": "try again"}]}"#
        );
        assert_eq!(scan(&next_turn).turn_end_hint, None);
    }

    /// `codex_error_info` is a string or a single-key object (spike 0.1, Codex 0.179.0); the
    /// labels go through the one classifier, and the retry limit counts only on a 429.
    #[test]
    fn codex_error_info_labels_and_the_quota_classifier() {
        let label = |v: serde_json::Value| codex_error_info_label(&v);
        assert_eq!(label(serde_json::json!("usage_limit_exceeded")).as_deref(), Some("usage_limit_exceeded"));
        assert_eq!(
            label(serde_json::json!({"response_too_many_failed_attempts": {"http_status_code": 429}})).as_deref(),
            Some("response_too_many_failed_attempts (http 429)")
        );
        assert_eq!(
            label(serde_json::json!({"response_too_many_failed_attempts": {"http_status_code": null}})).as_deref(),
            Some("response_too_many_failed_attempts")
        );
        assert_eq!(label(serde_json::json!({"a": 1, "b": 2})), None);
        assert_eq!(label(serde_json::json!("Not A Token")), None);
        assert_eq!(label(serde_json::json!(42)), None);
        assert_eq!(label(serde_json::json!("x".repeat(65))), None);

        for quota in [
            "usage_limit_exceeded",
            "rate_limit_exceeded",
            "api_key_spend_limit_exceeded",
            "organization_spend_limit_exceeded",
            "response_too_many_failed_attempts (http 429)",
        ] {
            assert!(is_quota_or_rate_limit_error(quota), "should be quota: {quota}");
        }
        for other in [
            "internal_server_error: We’re currently experiencing high demand, which may cause temporary errors.",
            "response_too_many_failed_attempts (http 500): exceeded retry limit, last status: 500 Internal Server Error",
            "server_overloaded",
            "context_window_exceeded",
        ] {
            assert!(!is_quota_or_rate_limit_error(other), "should not be quota: {other}");
        }
    }

    /// Codex 0.179.0 rollouts from spike 0.1: the turn's `task_complete.error` becomes a
    /// `stop_failure` hint for that turn only. Before the final attempt (no `task_complete` yet),
    /// for another turn, after a clean ending or a later turn, and outside `~/.codex` there is none.
    #[test]
    fn codex_rollout_turn_error_is_read_from_the_final_task_complete_only() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path();
        let dir = home.join(".codex/sessions/2026/12/20");
        fs::create_dir_all(&dir).unwrap();
        let tp = dir.join("rollout-2026-12-20T14-29-55-01a29337-28df-7c92-a53a-39c0eb4a0fe0.jsonl");
        let scan = |content: &str, turn: &str| {
            fs::write(&tp, content).unwrap();
            scan_codex_rollout_turn_error(tp.to_str().unwrap(), home, turn)
        };

        let usage = include_str!("../tests/fixtures/codex_rollout_usage_limit_error.jsonl");
        let usage_turn = "01a29337-28ef-7ea1-9252-0127710410d4";
        let hint = scan(usage, usage_turn).expect("usage limit ending");
        assert_eq!(hint.termination_reason, "stop_failure");
        let summary = hint.error_summary.unwrap();
        assert!(summary.starts_with("usage_limit_exceeded: You’ve hit your usage limit."), "{summary}");
        assert!(is_quota_or_rate_limit_error(&summary));

        let rate = include_str!("../tests/fixtures/codex_rollout_rate_limit_retry_error.jsonl");
        let rate_turn = "01a29338-4521-7640-bb2e-d67c327b7a91";
        let summary = scan(rate, rate_turn).unwrap().error_summary.unwrap();
        assert!(
            summary.starts_with(
                "response_too_many_failed_attempts (http 429): exceeded retry limit, last status: 429 Too Many Requests."
            ),
            "{summary}"
        );
        assert!(is_quota_or_rate_limit_error(&summary));
        // A non-final attempt: the turn has not written its task_complete yet.
        let before_final: String = rate.lines().take(4).map(|l| format!("{l}\n")).collect();
        assert_eq!(scan(&before_final, rate_turn), None);

        let server = include_str!("../tests/fixtures/codex_rollout_internal_server_error.jsonl");
        let summary = scan(server, "01a29337-3f31-79d3-938e-799531496b3c").unwrap().error_summary.unwrap();
        assert_eq!(
            summary,
            "internal_server_error: We’re currently experiencing high demand, which may cause temporary errors."
        );
        assert!(!is_quota_or_rate_limit_error(&summary));

        // Another turn's id, and a later turn started after the error, give nothing.
        assert_eq!(scan(usage, rate_turn), None);
        let later = format!(
            "{usage}{}\n",
            r#"{"timestamp":"2026-12-20T11:31:00.000Z","ordinal":11,"type":"event_msg","payload":{"type":"task_started","turn_id":"01a29337-9999-7ea1-9252-0127710410d4","started_at":1797766260}}"#
        );
        assert_eq!(scan(&later, usage_turn), None);
        // A clean ending of the same turn.
        let clean = usage.replace(
            r#""last_agent_message":null,"error":{"#,
            r#""last_agent_message":"Done.","unused":{"#,
        );
        assert_eq!(scan(&clean, usage_turn), None);
        // Only the error fields leave the parser: the user prompt never does.
        assert!(!scan(usage, usage_turn).unwrap().error_summary.unwrap().contains("hi 429"));

        // Outside the allowlist, or not a `.jsonl`, nothing is read.
        let outside = home.join("rollout.jsonl");
        fs::write(&outside, usage).unwrap();
        assert_eq!(scan_codex_rollout_turn_error(outside.to_str().unwrap(), home, usage_turn), None);
        let json = dir.join("rollout.json");
        fs::write(&json, usage).unwrap();
        assert_eq!(scan_codex_rollout_turn_error(json.to_str().unwrap(), home, usage_turn), None);
        #[cfg(unix)]
        {
            let link = dir.join("link.jsonl");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            assert_eq!(scan_codex_rollout_turn_error(link.to_str().unwrap(), home, usage_turn), None);
        }
        assert_eq!(scan_codex_rollout_turn_error(tp.to_str().unwrap(), home, " "), None);
    }

    /// The read is bounded: a `task_complete` buried under more than the tail bound of later
    /// records is not found (the turn then ends through the stale sweep, as before).
    #[test]
    fn codex_rollout_turn_error_scan_is_bounded() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path();
        let dir = home.join(".codex/sessions/2026/12/20");
        fs::create_dir_all(&dir).unwrap();
        let tp = dir.join("rollout-bounded.jsonl");
        let usage = include_str!("../tests/fixtures/codex_rollout_usage_limit_error.jsonl");
        let filler = format!(
            "{}\n",
            r#"{"type":"event_msg","payload":{"type":"token_count","info":null}}"#
        );
        let mut content = usage.to_string();
        while content.len() < CODEX_TURN_ERROR_TAIL_BYTES + 4096 {
            content.push_str(&filler);
        }
        fs::write(&tp, &content).unwrap();
        assert_eq!(
            scan_codex_rollout_turn_error(tp.to_str().unwrap(), home, "01a29337-28ef-7ea1-9252-0127710410d4"),
            None
        );
    }

    /// Gemini transcripts before 0.39 are one `.json` document, which the allowlist rejects; the
    /// allowlist covers only `~/.gemini/tmp`, never Antigravity's `~/.gemini` folders.
    #[test]
    fn gemini_transcript_allowlist_is_jsonl_under_gemini_tmp_only() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path();
        let chats = home.join(".gemini/tmp/proj/chats");
        fs::create_dir_all(&chats).unwrap();
        let legacy = chats.join("session-2026-12-20T11-50-5f059fa9.json");
        fs::write(&legacy, include_str!("../tests/fixtures/gemini_transcript_quota_429.jsonl")).unwrap();
        assert!(!is_allowed_transcript_path(AgentKind::Gemini, &legacy, home));
        let scan = scan_transcript_tail_for_emit(
            AgentKind::Gemini,
            legacy.to_str().unwrap(),
            home,
            1_700_000_000_000,
            TAIL_MAX_BUDGET,
            false,
        );
        assert_eq!(scan, TranscriptTailScan::default());

        let jsonl = chats.join("session-2026-12-20T11-50-5f059fa9.jsonl");
        fs::write(&jsonl, "{}\n").unwrap();
        assert!(is_allowed_transcript_path(AgentKind::Gemini, &jsonl, home));
        let agy = home.join(".gemini/antigravity-cli/brain/c/.system_generated/logs");
        fs::create_dir_all(&agy).unwrap();
        let agy_file = agy.join("transcript.jsonl");
        fs::write(&agy_file, "{}\n").unwrap();
        assert!(!is_allowed_transcript_path(AgentKind::Gemini, &agy_file, home));
        let outside = home.join(".gemini/settings.jsonl");
        fs::write(&outside, "{}\n").unwrap();
        assert!(!is_allowed_transcript_path(AgentKind::Gemini, &outside, home));
    }

    #[test]
    fn antigravity_stop_transcript_extracts_outcome_and_respects_boundaries() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path();
        let logs_dir = home.join(".gemini/antigravity-cli/brain/conv-1/.system_generated/logs");
        fs::create_dir_all(&logs_dir).unwrap();
        let tp = logs_dir.join("transcript.jsonl");

        // 1. Terminal PLANNER_RESPONSE followed by CHECKPOINT -> extracts BOTH usage and outcome,
        //    normalizes <truncated N bytes> and strips file:// links.
        fs::write(
            &tp,
            concat!(
                r#"{"type":"USER_INPUT","content":"Create AGENTS.md"}"#, "\n",
                r#"{"source":"MODEL","type":"PLANNER_RESPONSE","model":"gemini-4-neon-xhigh","input_tokens":5000,"cache_read_tokens":95000,"content":"Proje belleği eklendi ([AGENTS.md](file:///Users/dev/herdall/AGENTS.md)).\n<truncated 179 bytes>\nBu commit'i push edeyim mi?"}"#, "\n",
                r#"{"type":"CHECKPOINT","input_tokens":6000,"cache_read_tokens":104000}"#, "\n",
            ),
        )
        .unwrap();
        let scan = scan_transcript_tail_for_emit(
            AgentKind::Antigravity,
            tp.to_str().unwrap(),
            home,
            1_700_000_000_000,
            TAIL_MAX_BUDGET,
            true,
        );
        let usage = scan.usage_hint.unwrap().usage.unwrap();
        assert_eq!(usage.context_tokens, Some(110_000));
        let outcome = scan.outcome_detail.unwrap();
        assert!(outcome.contains("`AGENTS.md`"));
        assert!(!outcome.contains("/Users/dev/herdall"));
        assert!(!outcome.contains("<truncated 179 bytes>"));
        assert!(outcome.contains('…'));
        assert!(outcome.contains("Bu commit'i push edeyim mi?"));

        // 2. When include_antigravity_outcome == false (e.g. PostToolUse), outcome_detail stays None.
        let scan_no_out = scan_transcript_tail_for_emit(
            AgentKind::Antigravity,
            tp.to_str().unwrap(),
            home,
            1_700_000_000_000,
            TAIL_MAX_BUDGET,
            false,
        );
        assert!(scan_no_out.usage_hint.is_some());
        assert_eq!(scan_no_out.outcome_detail, None);

        // 3. Stops at USER_INPUT -> never leaks Turn 1 reply into Turn 2 when Turn 2 has no response.
        fs::write(
            &tp,
            concat!(
                r#"{"source":"MODEL","type":"PLANNER_RESPONSE","model":"gemini-4-neon-xhigh","input_tokens":5000,"content":"Turn 1 old summary"}"#, "\n",
                r#"{"type":"USER_INPUT","content":"Turn 2"}"#, "\n",
                r#"{"type":"CHECKPOINT","input_tokens":7000}"#, "\n",
            ),
        )
        .unwrap();
        let scan_t2 = scan_transcript_tail_for_emit(
            AgentKind::Antigravity,
            tp.to_str().unwrap(),
            home,
            1_700_000_000_000,
            TAIL_MAX_BUDGET,
            true,
        );
        assert_eq!(scan_t2.outcome_detail, None);

        // 4. Stops at GENERIC / TOOL_RESULT and ignores PLANNER_RESPONSE with tool_calls (no pre-tool narration hijack).
        fs::write(
            &tp,
            concat!(
                r#"{"type":"USER_INPUT","content":"Run tests"}"#, "\n",
                r#"{"source":"MODEL","type":"PLANNER_RESPONSE","model":"gemini-4-neon-xhigh","input_tokens":5000,"content":"Let me run cargo test now...","tool_calls":[{"name":"run_command"}]}"#, "\n",
                r#"{"source":"MODEL","type":"GENERIC","content":"test result: ok."}"#, "\n",
            ),
        )
        .unwrap();
        let scan_tool = scan_transcript_tail_for_emit(
            AgentKind::Antigravity,
            tp.to_str().unwrap(),
            home,
            1_700_000_000_000,
            TAIL_MAX_BUDGET,
            true,
        );
        assert_eq!(scan_tool.outcome_detail, None);
    }
}
