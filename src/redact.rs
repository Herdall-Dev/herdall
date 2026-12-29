use crate::protocol::{PlanStepsUpdate, RunNode};
use regex::Regex;
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::ops::Range;
use std::path::Path;
use std::sync::OnceLock;

pub const MAX_PROMPT_CHARS: usize = 240;
pub const MAX_TARGET_CHARS: usize = 160;
pub const MAX_ERROR_CHARS: usize = 300;
pub const MAX_OUTCOME_CHARS: usize = 300;
pub const MAX_OUTCOME_DETAIL_CHARS: usize = 2000;
pub const MAX_OUTCOME_DETAIL_BYTES: usize = 2400;
pub const MAX_TOOL_HUMAN_SUMMARY_CHARS: usize = 80;
pub const MAX_SHAPE_KEYS: usize = 24;
pub const MAX_PLAN_STEPS: usize = 20;
pub const MAX_PLAN_STEP_BYTES: usize = 80;
pub const MAX_PLAN_STEP_ID_BYTES: usize = 64;

struct RedactPatterns {
    pem: Regex,
    url_userinfo: Regex,
    query_secret: Regex,
    env_secret: Regex,
    cli_flag_secret: Regex,
    bearer: Regex,
    basic: Regex,
    jwt: Regex,
    tokens: Regex,
    cloud_code: Regex,
    cloud_link: Regex,
}

fn patterns() -> &'static RedactPatterns {
    static PATTERNS: OnceLock<RedactPatterns> = OnceLock::new();
    PATTERNS.get_or_init(|| RedactPatterns {
        pem: Regex::new(
            r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----(?:[\s\S]*?-----END [A-Z0-9 ]*PRIVATE KEY-----|(?:[\s]+[A-Za-z0-9+/=]{16,})+)?",
        )
        .expect("valid pem regex"),
        url_userinfo: Regex::new(r"([a-zA-Z][a-zA-Z0-9+.-]*://)[^/\s:@]+:[^/\s@]+@")
            .expect("valid url_userinfo regex"),
        query_secret: Regex::new(r##"(?i)([?&](?:api_key|token|secret|key))=([^&\s'"#;)]+)"##)
            .expect("valid query_secret regex"),
        env_secret: Regex::new(
            r#"(?i)\b([A-Z0-9_]*(?:KEY|TOKEN|SECRET|PASSWORD|PASSWD|DATABASE_URL|DSN|CREDENTIAL|AUTH|COOKIE))\s*=\s*(?:"[^"]*(?:"|$)|'[^']*(?:'|$)|[^\s'"`&;]+)"#,
        )
        .expect("valid env_secret regex"),
        cli_flag_secret: Regex::new(
            r#"(?i)(--(?:token|api-key|secret|password))(?:\s+|=)(?:"[^"]*(?:"|$)|'[^']*(?:'|$)|[^\s'"`&;]+)"#,
        )
        .expect("valid cli_flag_secret regex"),
        bearer: Regex::new(r"(?i)\bBearer\s+[A-Za-z0-9._~+/=-]{8,}")
            .expect("valid bearer regex"),
        basic: Regex::new(r"(?i)\bBasic\s+[A-Za-z0-9+/=]{8,}").expect("valid basic regex"),
        jwt: Regex::new(r"\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}")
            .expect("valid jwt regex"),
        tokens: Regex::new(
            r"\b(?:sk-[A-Za-z0-9_-]{12,}|ghp_[A-Za-z0-9]{20,}|gho_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|glpat-[A-Za-z0-9_-]{16,}|xai-[A-Za-z0-9_-]{12,}|xox[baprs]-[A-Za-z0-9-]{10,}|npm_[A-Za-z0-9]{20,}|pypi-[A-Za-z0-9_-]{20,}|AIza[A-Za-z0-9_-]{20,}|AKIA[0-9A-Z]{16})",
        )
        .expect("valid tokens regex"),
        // What opens the cloud sessions (`crate::cloud`): the code of a machine and the link of a
        // phone, also with the backslashes a shell puts in.
        cloud_code: Regex::new(r"\bhcl1\.[A-Za-z0-9_-]{20,}(?:\.[A-Za-z0-9_-]+)*")
            .expect("valid cloud_code regex"),
        cloud_link: Regex::new(r#"(?i)(herdall://cloud\\?\?(?:[^\s'"]*?[&;])?k\\?=)[^&\s'"]+"#)
            .expect("valid cloud_link regex"),
    })
}

fn collapse_whitespace(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn truncate_utf8(input: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    if input.chars().count() <= max_chars {
        return input.to_string();
    }
    let mut out: String = input.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Truncates `input` strictly to `<= max_bytes` UTF-8 bytes without ever splitting a multi-byte
/// Unicode scalar value, appending `'…'` (3 UTF-8 bytes) when truncated and `max_bytes > 3`.
pub fn truncate_utf8_bytes(input: &str, max_bytes: usize) -> String {
    if max_bytes == 0 {
        return String::new();
    }
    if input.len() <= max_bytes {
        return input.to_string();
    }
    let ellipsis = '…';
    let ellipsis_bytes = ellipsis.len_utf8();
    if max_bytes <= ellipsis_bytes {
        let mut end = 0;
        for (idx, ch) in input.char_indices() {
            if idx + ch.len_utf8() > max_bytes {
                break;
            }
            end = idx + ch.len_utf8();
        }
        return input[..end].to_string();
    }
    let budget = max_bytes - ellipsis_bytes;
    let mut end = 0;
    for (idx, ch) in input.char_indices() {
        if idx + ch.len_utf8() > budget {
            break;
        }
        end = idx + ch.len_utf8();
    }
    let mut out = input[..end].to_string();
    out.push(ellipsis);
    out
}

pub fn redact_secrets(input: &str) -> String {
    let p = patterns();
    let s1 = p.pem.replace_all(input, "[REDACTED_PEM]");
    let s2 = p.url_userinfo.replace_all(&s1, "$1[REDACTED]@");
    let s3 = p.query_secret.replace_all(&s2, "$1=[REDACTED]");
    let s4 = p.env_secret.replace_all(&s3, "$1=[REDACTED]");
    let s5 = p.cli_flag_secret.replace_all(&s4, "$1 [REDACTED]");
    let s6 = p.bearer.replace_all(&s5, "Bearer [REDACTED]");
    let s7 = p.basic.replace_all(&s6, "Basic [REDACTED]");
    let s8 = p.jwt.replace_all(&s7, "[REDACTED_JWT]");
    let s9 = p.tokens.replace_all(&s8, "[REDACTED]");
    let s10 = p.cloud_code.replace_all(&s9, "[REDACTED]");
    p.cloud_link.replace_all(&s10, "$1[REDACTED]").into_owned()
}

struct FilePreviewRedactPatterns {
    extra_tokens: Regex,
    kv_secret: Regex,
    large_data_uri: Regex,
}

fn file_preview_patterns() -> &'static FilePreviewRedactPatterns {
    static PATTERNS: OnceLock<FilePreviewRedactPatterns> = OnceLock::new();
    PATTERNS.get_or_init(|| FilePreviewRedactPatterns {
        extra_tokens: Regex::new(
            r"\b(?:(?:sk|rk)_live_[A-Za-z0-9]{16,}|ASIA[0-9A-Z]{16}|gh[sur]_[A-Za-z0-9_]{30,}|SG\.[A-Za-z0-9_-]{16,}\.[A-Za-z0-9_-]{16,}|hf_[A-Za-z0-9]{20,})",
        )
        .expect("valid extra_tokens regex"),
        kv_secret: Regex::new(
            r#"(?im)(["']?[A-Za-z0-9_.-]*(?:api_key|apikey|secret|password|passwd|token|private_key|client_secret|access_token|refresh_token|auth_token)[A-Za-z0-9_.-]*["']?[ \t]*:[ \t]*)(?:"([^"\r\n]+)"|'([^'\r\n]+)'|([^\s,'"}\]\r\n#]+))"#,
        )
        .expect("valid kv_secret regex"),
        large_data_uri: Regex::new(r#"data:[^;\s"']+?;base64,[A-Za-z0-9+/=]{256,}"#)
            .expect("valid large_data_uri regex"),
    })
}

fn is_trivial_or_redacted_kv_value(val: &str) -> bool {
    let trimmed = val.trim();
    trimmed.is_empty()
        || trimmed.starts_with("[REDACTED")
        || trimmed.eq_ignore_ascii_case("true")
        || trimmed.eq_ignore_ascii_case("false")
        || trimmed.eq_ignore_ascii_case("null")
        || trimmed.eq_ignore_ascii_case("none")
        || trimmed == "~"
}

/// Hardened secret redaction + BiDi stripping for on-demand file preview content and diffs.
/// When `strip_large_data_uris` is true (Source & Diff modes, NOT HTML preview), large base64
/// `data:...;base64,...` URIs (>= 256 base64 chars) are replaced with `[base64 data URI omitted]`.
pub fn redact_file_preview_secrets(text: &str, strip_large_data_uris: bool) -> String {
    let normalized_newlines = text.replace("\r\n", "\n");
    let cleaned = strip_bidi_and_control(&normalized_newlines, true);
    let base = redact_secrets(&cleaned);
    let fp = file_preview_patterns();

    let s1 = fp.extra_tokens.replace_all(&base, "[REDACTED]");
    let s2 = fp.kv_secret.replace_all(&s1, |caps: &regex::Captures<'_>| {
        let prefix = &caps[1];
        if let Some(dq) = caps.get(2) {
            if is_trivial_or_redacted_kv_value(dq.as_str()) {
                caps[0].to_string()
            } else {
                format!("{prefix}\"[REDACTED]\"")
            }
        } else if let Some(sq) = caps.get(3) {
            if is_trivial_or_redacted_kv_value(sq.as_str()) {
                caps[0].to_string()
            } else {
                format!("{prefix}'[REDACTED]'")
            }
        } else if let Some(uq) = caps.get(4) {
            if is_trivial_or_redacted_kv_value(uq.as_str()) {
                caps[0].to_string()
            } else {
                format!("{prefix}[REDACTED]")
            }
        } else {
            caps[0].to_string()
        }
    });

    if strip_large_data_uris {
        fp.large_data_uri
            .replace_all(&s2, "[base64 data URI omitted]")
            .into_owned()
    } else {
        s2.into_owned()
    }
}

pub fn summarize_prompt(input: &str) -> Option<String> {
    let collapsed = collapse_whitespace(input);
    if collapsed.is_empty() {
        return None;
    }
    Some(truncate_utf8(&redact_secrets(&collapsed), MAX_PROMPT_CHARS))
}

/// Maximum characters kept of an agent's own session title.
pub const MAX_AGENT_TITLE_CHARS: usize = 80;

/// The one redaction pipeline for an agent's free-text session title (Claude `session_name`,
/// Antigravity `conversation_title`, OpenCode `session.updated`/`session.renamed` title):
/// `strip_bidi_and_control` -> `summarize_prompt` (whitespace collapsed, secrets redacted) ->
/// an 80-char cap. `emit` runs it before UDS and the adapter runs it again on receipt.
pub fn sanitize_agent_title(raw: &str) -> Option<String> {
    let stripped = strip_bidi_and_control(raw, false);
    summarize_prompt(&stripped).map(|t| truncate_utf8(&t, MAX_AGENT_TITLE_CHARS))
}

pub fn summarize_error(input: &str) -> Option<String> {
    let collapsed = collapse_whitespace(input);
    if collapsed.is_empty() {
        return None;
    }
    Some(truncate_utf8(&redact_secrets(&collapsed), MAX_ERROR_CHARS))
}

struct OutcomePatterns {
    truncated_marker: Regex,
    md_link: Regex,
}

fn outcome_patterns() -> &'static OutcomePatterns {
    static PATTERNS: OnceLock<OutcomePatterns> = OnceLock::new();
    PATTERNS.get_or_init(|| OutcomePatterns {
        truncated_marker: Regex::new(r"\r?\n?<truncated\s+\d+\s+bytes>\r?\n?")
            .expect("valid truncated_marker regex"),
        md_link: Regex::new(r"\[([^\[\]\n]+)\]\(([^)\s]+)\)").expect("valid md_link regex"),
    })
}

fn normalize_outcome_markdown(input: &str) -> String {
    let op = outcome_patterns();
    let s1 = op.truncated_marker.replace_all(input, "\n…\n");
    op.md_link
        .replace_all(&s1, |caps: &regex::Captures<'_>| {
            let label = caps[1].trim();
            let url = caps[2].trim();
            let url_low = url.to_ascii_lowercase();
            if url_low.starts_with("http://") || url_low.starts_with("https://") {
                caps[0].to_string()
            } else if url_low.starts_with("file://") {
                if label.starts_with('`') && label.ends_with('`') {
                    label.to_string()
                } else {
                    format!("`{label}`")
                }
            } else if let Some(colon) = url_low.find(':') {
                let slash = url_low.find('/').unwrap_or(usize::MAX);
                if colon < slash {
                    label.to_string()
                } else {
                    caps[0].to_string()
                }
            } else {
                caps[0].to_string()
            }
        })
        .into_owned()
}

fn take_prefix_bounded(text: &str, max_chars: usize, max_bytes: usize) -> &str {
    let mut end = 0;
    for (chars, (idx, ch)) in text.char_indices().enumerate() {
        let next_end = idx + ch.len_utf8();
        if chars >= max_chars || next_end > max_bytes {
            break;
        }
        end = next_end;
    }
    &text[..end]
}

fn take_suffix_bounded(text: &str, max_chars: usize, max_bytes: usize) -> &str {
    let mut start = text.len();
    let mut bytes = 0;
    for (chars, (idx, ch)) in text.char_indices().rev().enumerate() {
        let ch_bytes = ch.len_utf8();
        if chars >= max_chars || bytes + ch_bytes > max_bytes {
            break;
        }
        start = idx;
        bytes += ch_bytes;
    }
    &text[start..]
}

fn truncate_head_tail_preserving_lines(text: &str, max_chars: usize, max_bytes: usize) -> String {
    if max_chars == 0 || max_bytes == 0 {
        return String::new();
    }
    if text.chars().count() <= max_chars && text.len() <= max_bytes {
        return text.to_string();
    }
    const SEP: &str = "\n…\n";
    let sep_chars = SEP.chars().count();
    let sep_bytes = SEP.len();
    if max_chars <= sep_chars + 4 || max_bytes <= sep_bytes + 8 {
        let char_cap = truncate_utf8(text, max_chars);
        return truncate_utf8_bytes(&char_cap, max_bytes);
    }

    let usable_chars = max_chars - sep_chars;
    let usable_bytes = max_bytes - sep_bytes;
    let head_chars = (usable_chars * 68) / 100;
    let head_bytes = (usable_bytes * 68) / 100;
    let tail_chars = usable_chars.saturating_sub(head_chars).min((usable_chars * 28) / 100).max(1);
    let tail_bytes = usable_bytes.saturating_sub(head_bytes).min((usable_bytes * 28) / 100).max(1);

    let mut head = take_prefix_bounded(text, head_chars, head_bytes);
    if let Some(nl) = head.rfind('\n') {
        if nl >= (head.len() * 4) / 10 {
            head = &head[..nl];
        }
    }
    head = head.trim_end();

    let mut tail = take_suffix_bounded(text, tail_chars, tail_bytes);
    if let Some(nl) = tail.find('\n') {
        let candidate = &tail[nl + 1..];
        if candidate.len() >= (tail.len() * 4) / 10 {
            tail = candidate;
        }
    }
    tail = tail.trim_start();

    let mut combined = String::with_capacity(head.len() + SEP.len() + tail.len());
    combined.push_str(head);
    combined.push_str(SEP);
    combined.push_str(tail);

    if combined.chars().count() <= max_chars && combined.len() <= max_bytes {
        combined
    } else {
        let char_cap = truncate_utf8(&combined, max_chars);
        truncate_utf8_bytes(&char_cap, max_bytes)
    }
}

fn strip_inline_markdown(line: &str) -> String {
    let op = outcome_patterns();
    let unlinked = op.md_link.replace_all(line, "$1");
    let chars: Vec<char> = unlinked.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(unlinked.len());
    let mut i = 0;
    while i < len {
        let c = chars[i];
        if c == '`' {
            if let Some(end) = ((i + 1)..len).find(|&j| chars[j] == '`') {
                if end > i + 1 {
                    for &inner in &chars[(i + 1)..end] {
                        out.push(inner);
                    }
                    i = end + 1;
                    continue;
                }
            }
        } else if i + 2 < len && c == '*' && chars[i + 1] == '*' && chars[i + 2] == '*' {
            if let Some(end) = ((i + 3)..len.saturating_sub(2))
                .find(|&j| chars[j] == '*' && chars[j + 1] == '*' && chars[j + 2] == '*')
            {
                if end > i + 3 {
                    for &inner in &chars[(i + 3)..end] {
                        out.push(inner);
                    }
                    i = end + 3;
                    continue;
                }
            }
        } else if i + 1 < len && ((c == '*' && chars[i + 1] == '*') || (c == '_' && chars[i + 1] == '_')) {
            let m = c;
            if let Some(end) = ((i + 2)..len.saturating_sub(1))
                .find(|&j| chars[j] == m && chars[j + 1] == m)
            {
                if end > i + 2 {
                    for &inner in &chars[(i + 2)..end] {
                        out.push(inner);
                    }
                    i = end + 2;
                    continue;
                }
            }
        } else if c == '*' {
            if let Some(end) = ((i + 1)..len).find(|&j| chars[j] == '*') {
                if end > i + 1 {
                    for &inner in &chars[(i + 1)..end] {
                        out.push(inner);
                    }
                    i = end + 1;
                    continue;
                }
            }
        } else if c == '_' && (i == 0 || !chars[i - 1].is_alphanumeric()) {
            if let Some(end) = ((i + 1)..len).find(|&j| {
                chars[j] == '_' && (j + 1 == len || !chars[j + 1].is_alphanumeric())
            }) {
                if end > i + 1 {
                    for &inner in &chars[(i + 1)..end] {
                        out.push(inner);
                    }
                    i = end + 1;
                    continue;
                }
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

fn strip_markdown_for_single_line_preview(input: &str) -> String {
    let op = outcome_patterns();
    let s1 = op.truncated_marker.replace_all(input, " … ");
    let mut parts = Vec::new();
    for raw_line in s1.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("```")
            || trimmed.starts_with("~~~")
            || trimmed == "---"
            || trimmed == "***"
            || trimmed == "___"
        {
            continue;
        }
        let mut line = trimmed;
        while let Some(rest) = line.strip_prefix('#') {
            line = rest;
        }
        line = line.trim_start();
        while let Some(rest) = line.strip_prefix('>') {
            line = rest.trim_start();
        }
        let bulleted = if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            format!("• {}", rest.trim_start())
        } else {
            line.to_string()
        };
        let cleaned = strip_inline_markdown(&bulleted);
        let collapsed = collapse_whitespace(&cleaned);
        if !collapsed.is_empty() {
            parts.push(collapsed);
        }
    }
    let joined = parts.join(" ");
    if joined.is_empty() {
        collapse_whitespace(&s1)
    } else {
        joined
    }
}

pub fn summarize_outcome(input: &str) -> Option<String> {
    let redacted = redact_file_preview_secrets(input, true);
    let stripped = strip_markdown_for_single_line_preview(&redacted);
    let clean = strip_bidi_and_control(&stripped, false);
    let collapsed = collapse_whitespace(&clean);
    if collapsed.is_empty() {
        return None;
    }
    Some(truncate_utf8(&collapsed, MAX_OUTCOME_CHARS))
}

/// Strips Unicode BiDi overrides/isolates and ASCII control characters (except optional newlines/tabs).
pub fn strip_bidi_and_control(input: &str, preserve_newlines: bool) -> String {
    input
        .chars()
        .filter(|&c| {
            !matches!(
                c,
                '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}' | '\u{061C}'
            )
        })
        .map(|c| {
            if preserve_newlines && (c == '\n' || c == '\t') {
                c
            } else if c == '\r' {
                if preserve_newlines { '\n' } else { ' ' }
            } else if c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// Sanitizes single-line user text (e.g. Deny & Steer reason, note labels) without altering safe content.
pub fn sanitize_single_line_text(input: &str, max_chars: usize) -> Option<String> {
    let cleaned = strip_bidi_and_control(input, false);
    let collapsed = collapse_whitespace(&cleaned);
    if collapsed.is_empty() {
        return None;
    }
    Some(truncate_utf8(&collapsed, max_chars))
}

/// Outcome text ready to keep: local links rewritten, secrets redacted, blank lines collapsed.
fn clean_outcome_markdown(input: &str) -> Option<String> {
    let normalized = normalize_outcome_markdown(input);
    collapse_blank_lines(&redact_file_preview_secrets(&normalized, true))
}

/// Trims line ends and keeps at most one blank line between paragraphs; `None` when nothing is left.
fn collapse_blank_lines(text: &str) -> Option<String> {
    let mut lines: Vec<&str> = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim_end();
        if !line.is_empty() || lines.last().is_some_and(|l| !l.is_empty()) {
            lines.push(line);
        }
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// Preserves redacted multi-line Markdown for expandable "Agent's Last Message" cards.
pub fn summarize_outcome_detail(input: &str) -> Option<String> {
    clean_outcome_markdown(input).map(|joined| {
        truncate_head_tail_preserving_lines(
            &joined,
            MAX_OUTCOME_DETAIL_CHARS,
            MAX_OUTCOME_DETAIL_BYTES,
        )
    })
}

/// Longest user message and longest agent answer the daemon keeps for a handoff brief
/// (`store::SessionTextKind`). They never leave the computer except inside a brief.
pub const MAX_KEPT_PROMPT_CHARS: usize = 6_000;
pub const MAX_KEPT_ANSWER_CHARS: usize = 12_000;
/// What is kept of one block the user pasted into a message: enough to see what it was.
const MAX_KEPT_PASTE_CHARS: usize = 600;

/// One block that Claude Code marks as pasted: `<pasted_content id="…">…</pasted_content id="…">`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasteBlock {
    pub open: Range<usize>,
    pub close: Range<usize>,
}

/// Finds the pasted blocks of a prompt. A closing tag counts only with the attributes of the
/// opening one, because pasted text can contain a closing tag of its own.
pub fn paste_blocks(text: &str) -> Vec<PasteBlock> {
    static TAG: OnceLock<Regex> = OnceLock::new();
    let tag = TAG.get_or_init(|| {
        Regex::new(r"<(/?)pasted_content\b([^<>]*)>").expect("valid pasted_content regex")
    });
    let mut closing: HashMap<&str, VecDeque<Range<usize>>> = HashMap::new();
    let mut opening = Vec::new();
    for caps in tag.captures_iter(text) {
        let (Some(whole), Some(slash), Some(attributes)) = (caps.get(0), caps.get(1), caps.get(2)) else {
            continue;
        };
        if slash.is_empty() {
            opening.push((attributes.as_str(), whole.range()));
        } else {
            closing.entry(attributes.as_str()).or_default().push_back(whole.range());
        }
    }
    let mut blocks: Vec<PasteBlock> = Vec::new();
    for (attributes, open) in opening {
        if blocks.last().is_some_and(|last| open.start < last.close.end) {
            continue;
        }
        let Some(ends) = closing.get_mut(attributes) else { continue };
        while ends.front().is_some_and(|close| close.start < open.end) {
            ends.pop_front();
        }
        if let Some(close) = ends.pop_front() {
            blocks.push(PasteBlock { open, close });
        }
    }
    blocks
}

/// Cuts the middle out of `text` and says how much is missing, earlier cuts included. `head_pct` of
/// the room goes to the start and the rest to the end, because agents write open items and next
/// steps last. A pasted block that is cut keeps both of its tags.
pub fn cut_middle(text: &str, max_chars: usize, head_pct: usize) -> String {
    static CUT_MARKER: OnceLock<Regex> = OnceLock::new();
    /// Room for one marker and two paste tags, so a text that was cut to `max_chars` before is not
    /// cut again.
    const MARKER_ROOM: usize = 160;
    let total = text.chars().count();
    if total <= max_chars {
        return text.to_string();
    }
    let marker = CUT_MARKER.get_or_init(|| {
        Regex::new(r"\[… (\d+) characters left out …\]").expect("valid cut marker regex")
    });
    let earlier: Vec<regex::Captures<'_>> = marker.captures_iter(text).collect();
    if !earlier.is_empty() && total <= max_chars + MARKER_ROOM {
        return text.to_string();
    }
    let head_chars = max_chars * head_pct.min(100) / 100;
    let mut head_end = take_prefix_bounded(text, head_chars, usize::MAX).len();
    let mut tail_start =
        text.len() - take_suffix_bounded(text, max_chars - head_chars, usize::MAX).len();
    // Never cut through an earlier marker or a paste tag: its meaning would be lost.
    let blocks = paste_blocks(text);
    let whole = earlier
        .iter()
        .filter_map(|caps| caps.get(0).map(|m| m.range()))
        .chain(blocks.iter().flat_map(|b| [b.open.clone(), b.close.clone()]));
    for part in whole {
        if part.start < head_end && head_end < part.end {
            head_end = part.start;
        }
        if part.start < tail_start && tail_start < part.end {
            tail_start = part.end;
        }
    }
    let cut_block = |at: usize| blocks.iter().find(|b| b.open.end <= at && at <= b.close.start);
    let close_tag = cut_block(head_end).map_or("", |b| &text[b.close.clone()]);
    let open_tag = cut_block(tail_start).map_or("", |b| &text[b.open.clone()]);
    let mut missing = text[head_end..tail_start].chars().count();
    for caps in &earlier {
        let Some(m) = caps.get(0) else { continue };
        if m.start() >= head_end && m.end() <= tail_start {
            // Two line breaks came with the marker.
            missing = missing
                .saturating_sub(m.as_str().chars().count() + 2)
                .saturating_add(caps[1].parse().unwrap_or(0));
        }
    }
    let note = format!("[… {missing} characters left out …]");
    let (head, tail) = (text[..head_end].trim_end(), text[tail_start..].trim_start());
    [head, close_tag, note.as_str(), open_tag, tail]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The redacted form of a whole user message that the daemon keeps. Long pasted blocks are cut
/// first, so a pasted log never pushes the user's own words out.
pub fn kept_prompt_text(raw: &str) -> Option<String> {
    let redacted = redact_file_preview_secrets(raw, true);
    let mut shorter = String::new();
    let mut at = 0;
    for block in paste_blocks(&redacted) {
        shorter.push_str(&redacted[at..block.open.end]);
        let pasted = &redacted[block.open.end..block.close.start];
        shorter.push_str(&cut_middle(pasted, MAX_KEPT_PASTE_CHARS, 70));
        at = block.close.start;
    }
    shorter.push_str(&redacted[at..]);
    collapse_blank_lines(shorter.trim()).map(|text| cut_middle(&text, MAX_KEPT_PROMPT_CHARS, 60))
}

/// The redacted form of a whole agent answer that the daemon keeps.
pub fn kept_answer_text(raw: &str) -> Option<String> {
    clean_outcome_markdown(raw).map(|text| cut_middle(&text, MAX_KEPT_ANSWER_CHARS, 30))
}

fn count_text_lines(s: &str) -> u32 {
    if s.is_empty() {
        return 0;
    }
    s.lines().count().min(u32::MAX as usize) as u32
}

fn compute_pair_line_delta(old_s: &str, new_s: &str) -> (u32, u32) {
    let old_lines: Vec<&str> = old_s.lines().collect();
    let new_lines: Vec<&str> = new_s.lines().collect();
    if old_lines == new_lines {
        return (0, 0);
    }
    // Trim common prefix and suffix for clean, O(n), zero-allocation hunk line delta.
    let mut prefix = 0;
    let min_len = old_lines.len().min(new_lines.len());
    while prefix < min_len && old_lines[prefix] == new_lines[prefix] {
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < (old_lines.len() - prefix).min(new_lines.len() - prefix)
        && old_lines[old_lines.len() - 1 - suffix] == new_lines[new_lines.len() - 1 - suffix]
    {
        suffix += 1;
    }
    let removed = (old_lines.len() - prefix - suffix) as u32;
    let added = (new_lines.len() - prefix - suffix) as u32;
    (added, removed)
}

fn count_patch_line_delta(patch: &str) -> Option<(u32, u32)> {
    let mut added = 0u32;
    let mut removed = 0u32;
    for line in patch.lines() {
        if line.starts_with("+++") || line.starts_with("---") || line.starts_with("***") {
            continue;
        }
        if line.starts_with('+') {
            added = added.saturating_add(1);
        } else if line.starts_with('-') {
            removed = removed.saturating_add(1);
        }
    }
    (added > 0 || removed > 0).then_some((added, removed))
}

/// Computes strictly numeric `(lines_added, lines_removed)` from a tool input object without
/// retaining a single character of source code. Safe for passive telemetry and canary-leak invariants.
pub fn compute_tool_input_line_delta(args: Option<&Value>) -> Option<(u32, u32)> {
    let val = args?;
    if let Some(raw_patch) = val.as_str() {
        if extract_patch_file_path(raw_patch).is_some() {
            return count_patch_line_delta(raw_patch);
        }
        return None;
    }
    let obj = val.as_object()?;

    // Pre-computed numeric delta preserved by `emit.rs` when compacting >64 KiB payloads.
    if let Some(pre) = obj.get("_herdall_delta").and_then(Value::as_object) {
        let added = pre.get("added").and_then(Value::as_u64).unwrap_or(0) as u32;
        let removed = pre.get("removed").and_then(Value::as_u64).unwrap_or(0) as u32;
        if added > 0 || removed > 0 {
            return Some((added, removed));
        }
    }

    // Claude Edit / Codex / Cursor / Windsurf / Antigravity single replacement
    if let (Some(old_s), Some(new_s)) = (
        obj.get("old_string")
            .or_else(|| obj.get("TargetContent"))
            .or_else(|| obj.get("oldString"))
            .or_else(|| obj.get("Target"))
            .and_then(Value::as_str),
        obj.get("new_string")
            .or_else(|| obj.get("ReplacementContent"))
            .or_else(|| obj.get("newString"))
            .or_else(|| obj.get("Replacement"))
            .and_then(Value::as_str),
    ) {
        let (a, r) = compute_pair_line_delta(old_s, new_s);
        return (a > 0 || r > 0).then_some((a, r));
    }

    // MultiEdit / multi_replace_file_content / Antigravity Edits / Windsurf edits array
    if let Some(arr) = obj
        .get("edits")
        .or_else(|| obj.get("Edits"))
        .or_else(|| obj.get("ReplacementChunks"))
        .and_then(Value::as_array)
    {
        let mut total_a = 0u32;
        let mut total_r = 0u32;
        for item in arr {
            if let Some(eo) = item.as_object() {
                let old_s = eo
                    .get("old_string")
                    .or_else(|| eo.get("TargetContent"))
                    .or_else(|| eo.get("oldString"))
                    .or_else(|| eo.get("Target"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let new_s = eo
                    .get("new_string")
                    .or_else(|| eo.get("ReplacementContent"))
                    .or_else(|| eo.get("newString"))
                    .or_else(|| eo.get("Replacement"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let (a, r) = compute_pair_line_delta(old_s, new_s);
                total_a = total_a.saturating_add(a);
                total_r = total_r.saturating_add(r);
            }
        }
        return (total_a > 0 || total_r > 0).then_some((total_a, total_r));
    }

    // Unified patch string (Codex apply_patch / Cline replace_in_file diff)
    if let Some(patch) = obj
        .get("patch")
        .or_else(|| obj.get("diff"))
        .and_then(Value::as_str)
        .or_else(|| {
            // Codex `apply_patch` hooks send `{command: <patch>}` (CX12) and OpenCode's
            // `apply_patch` sends `{patchText: <patch>}`; a shell `command` is never a patch
            // because it has no patch file header.
            ["input", "command", "patchText"].into_iter().find_map(|key| {
                obj.get(key)
                    .and_then(Value::as_str)
                    .filter(|s| extract_patch_file_path(s).is_some())
            })
        })
    {
        return count_patch_line_delta(patch);
    }

    // Full-file write (Write / write_to_file / write_file)
    if let Some(content) = obj
        .get("content")
        .or_else(|| obj.get("Content"))
        .or_else(|| obj.get("CodeContent"))
        .or_else(|| obj.get("new_content"))
        .and_then(Value::as_str)
    {
        let added = count_text_lines(content);
        return (added > 0).then_some((added, 0));
    }

    None
}

/// Extracts numeric `(lines_added, lines_removed)` across all agent hook payload envelopes.
pub fn extract_envelope_line_delta(payload: &Value) -> Option<(u32, u32)> {
    let obj = payload.as_object()?;
    for candidate in [
        obj.get("tool_input"),
        obj.get("toolInput"),
        obj.get("input"),
        obj.get("args"),
        obj.get("parameters"),
        obj.get("toolCall").and_then(|v| v.get("args")),
        obj.get("toolCall").and_then(|v| v.get("arguments")),
        obj.get("tool_info"),
        obj.get("preToolUse").and_then(|v| v.get("parameters")),
        obj.get("postToolUse").and_then(|v| v.get("parameters")),
    ] {
        if let Some(delta) = compute_tool_input_line_delta(candidate) {
            return Some(delta);
        }
    }
    compute_tool_input_line_delta(Some(payload))
}

/// Every place an agent's Stop/AfterAgent payload may carry its last answer, best first.
fn envelope_outcome_texts(payload: &Value) -> Vec<&str> {
    let mut found: Vec<Option<&str>> = Vec::new();
    let Some(obj) = payload.as_object() else {
        return Vec::new();
    };
    for key in [
        "last_assistant_message",
        "lastAssistantMessage",
        "last-assistant-message",
        "prompt_response",
        "response",
    ] {
        found.push(obj.get(key).and_then(Value::as_str));
    }
    found.push(payload.pointer("/tool_info/response").and_then(Value::as_str));
    if let Some(tc) = obj.get("taskComplete").and_then(Value::as_object) {
        for key in ["result", "summary", "message"] {
            found.push(tc.get(key).and_then(Value::as_str));
        }
    }
    if let Some(update) = payload.pointer("/params/update").and_then(Value::as_object) {
        let update_type = ["sessionUpdate", "type"]
            .into_iter()
            .find_map(|k| update.get(k).and_then(Value::as_str));
        if update_type
            .is_none_or(|t| matches!(t, "turn_finished" | "turn_complete" | "prompt_complete"))
        {
            found.push(
                update
                    .get("content")
                    .and_then(|c| c.get("text"))
                    .and_then(Value::as_str),
            );
            found.push(update.get("summary").and_then(Value::as_str));
        }
    }
    found.push(obj.get("summary").and_then(Value::as_str));
    let is_task_complete = obj.get("taskComplete").is_some_and(Value::is_object)
        || ["hookName", "hookEventName", "hook_event_name"]
            .into_iter()
            .find_map(|k| obj.get(k).and_then(Value::as_str))
            .is_some_and(|h| matches!(h, "TaskComplete" | "task_complete"));
    if is_task_complete {
        found.push(obj.get("message").and_then(Value::as_str));
    }
    found.into_iter().flatten().collect()
}

/// Extracts a redacted, multi-line Markdown agent outcome detail across all agent Stop/AfterAgent payloads.
pub fn extract_envelope_outcome_detail(payload: &Value) -> Option<String> {
    envelope_outcome_texts(payload)
        .into_iter()
        .find_map(summarize_outcome_detail)
}

/// The same answer as `extract_envelope_outcome_detail`, in the longer form kept for a brief.
pub fn extract_envelope_kept_answer(payload: &Value) -> Option<String> {
    envelope_outcome_texts(payload)
        .into_iter()
        .find_map(kept_answer_text)
}

/// The whole user message behind `preview`. Each adapter reads its own field, so only a text whose
/// summary is exactly that preview counts.
pub fn envelope_prompt_text<'a>(payload: &'a Value, preview: &str) -> Option<&'a str> {
    [
        "/prompt",
        "/user_prompt",
        "/userPrompt",
        "/input",
        "/message",
        "/lastUserInput",
        "/userPromptSubmit/prompt",
        "/userPromptSubmit/message",
        "/tool_info/user_prompt",
        "/tool_info/prompt",
        "/tool_info/message",
        "/params/prompt",
        "/params/prompt/0/text",
    ]
    .into_iter()
    .filter_map(|path| payload.pointer(path).and_then(Value::as_str))
    .find(|text| summarize_prompt(text).as_deref() == Some(preview))
}

fn relativize_path(raw: &str, root: Option<&str>) -> String {
    if let Some(root_str) = root {
        let raw_p = Path::new(raw);
        let root_p = Path::new(root_str);
        if let Ok(rel) = raw_p.strip_prefix(root_p) {
            let s = rel.to_string_lossy();
            return if s.is_empty() {
                ".".to_string()
            } else {
                s.into_owned()
            };
        }
    }
    raw.to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchedPathClass {
    Repo,
    Artifact,
    Plan,
    Memory,
}

/// Classifies a touched file path into repo code vs agent-internal Artifact/Plan/Memory metadata.
pub fn classify_touched_path_kind(raw: &str) -> TouchedPathClass {
    let normalized = raw.trim().replace('\\', "/");
    let check = if normalized.starts_with('/') {
        normalized
    } else {
        format!("/{normalized}")
    };
    let low = check.to_ascii_lowercase();
    if low.contains("/.gemini/antigravity/brain/")
        || low.contains("/.gemini/antigravity-cli/brain/")
        || low.contains("/.gemini/antigravity-ide/brain/")
    {
        TouchedPathClass::Artifact
    } else if low.contains("/.claude/plans/") {
        TouchedPathClass::Plan
    } else if low
        .split_once("/.claude/projects/")
        .is_some_and(|(_, rest)| rest.contains("/memory/"))
    {
        TouchedPathClass::Memory
    } else {
        TouchedPathClass::Repo
    }
}

/// Returns true when `raw` points to an ephemeral Antigravity brain scratch file.
pub fn is_scratch_artifact_path(raw: &str) -> bool {
    let normalized = raw.trim().replace('\\', "/");
    let check = if normalized.starts_with('/') {
        normalized
    } else {
        format!("/{normalized}")
    };
    let low = check.to_ascii_lowercase();
    low.contains("/.gemini/antigravity") && low.contains("/brain/") && low.contains("/scratch/")
}

/// Returns true when `raw` points to a persistent plan or spec markdown document (excluding scratch).
pub fn is_plan_file_path(raw: &str) -> bool {
    if is_scratch_artifact_path(raw) {
        return false;
    }
    let normalized = raw.trim().replace('\\', "/");
    let check = if normalized.starts_with('/') {
        normalized
    } else {
        format!("/{normalized}")
    };
    let low = check.to_ascii_lowercase();
    if low.contains("/scratch/") {
        return false;
    }
    if classify_touched_path_kind(raw) == TouchedPathClass::Plan {
        return true;
    }
    let is_md = low.ends_with(".md") || low.ends_with(".markdown");
    if !is_md {
        return false;
    }
    if low.contains("/docs/superpowers/plans/")
        || low.contains("/docs/plans/")
        || low.contains("/plans/")
    {
        return true;
    }
    let basename = low.rsplit('/').next().unwrap_or("");
    let stem = basename
        .strip_suffix(".md")
        .or_else(|| basename.strip_suffix(".markdown"))
        .unwrap_or("");
    stem.ends_with("-plan")
        || stem.ends_with("_plan")
        || stem.ends_with("-spec")
        || stem.ends_with("_spec")
        || stem == "implementation_plan"
}

fn extract_patch_file_path(patch: &str) -> Option<&str> {
    let mut deleted_fallback: Option<&str> = None;
    for line in patch.lines() {
        let trimmed = line.trim();
        for prefix in [
            "*** Update File:",
            "*** Add File:",
            "*** Delete File:",
            "*** Move to:",
        ] {
            if let Some(rest) = trimmed.strip_prefix(prefix) {
                let p = rest.trim().trim_matches('"').trim_matches('\'');
                if !p.is_empty() {
                    return Some(p);
                }
            }
        }
        if let Some(rest) = trimmed.strip_prefix("+++ ") {
            let p = rest
                .split('\t')
                .next()
                .unwrap_or(rest)
                .trim()
                .trim_matches('"');
            let p = p.strip_prefix("b/").unwrap_or(p);
            if !p.is_empty() && p != "/dev/null" {
                return Some(p);
            }
        } else if deleted_fallback.is_none() {
            if let Some(rest) = trimmed.strip_prefix("--- ") {
                let p = rest
                    .split('\t')
                    .next()
                    .unwrap_or(rest)
                    .trim()
                    .trim_matches('"');
                let p = p.strip_prefix("a/").unwrap_or(p);
                if !p.is_empty() && p != "/dev/null" {
                    deleted_fallback = Some(p);
                }
            }
        }
    }
    deleted_fallback
}

fn extract_raw_file_path_from_value(val: &Value) -> Option<String> {
    if let Some(raw_patch) = val.as_str() {
        return extract_patch_file_path(raw_patch).map(str::to_string);
    }
    let obj = val.as_object()?;
    for key in [
        "Path",
        "file_path",
        "path",
        "file",
        "TargetFile",
        "target_file",
        "AbsolutePath",
        "filePath",
        "SearchPath",
        "SearchDirectory",
        "dir",
    ] {
        if let Some(s) = obj.get(key).and_then(Value::as_str) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    // `command`: Codex `apply_patch` (CX12); `patchText`: OpenCode `apply_patch`. Each is
    // accepted only when it parses as a patch.
    for key in ["patch", "diff", "input", "command", "patchText"] {
        if let Some(s) = obj.get(key).and_then(Value::as_str) {
            if let Some(raw_path) = extract_patch_file_path(s) {
                return Some(raw_path.to_string());
            }
        }
    }
    None
}

/// Extracts the raw, un-truncated file path from a hook payload envelope for RAM-only preview lookup.
pub fn extract_envelope_raw_file_path(payload: &Value) -> Option<String> {
    let obj = payload.as_object()?;
    for candidate in [
        obj.get("tool_input"),
        obj.get("toolInput"),
        obj.get("input"),
        obj.get("args"),
        obj.get("parameters"),
        obj.get("toolCall").and_then(|v| v.get("args")),
        obj.get("toolCall").and_then(|v| v.get("arguments")),
        obj.get("tool_info"),
        obj.get("preToolUse").and_then(|v| v.get("parameters")),
        obj.get("postToolUse").and_then(|v| v.get("parameters")),
    ] {
        if let Some(path) = candidate.and_then(extract_raw_file_path_from_value) {
            return Some(path);
        }
    }
    extract_raw_file_path_from_value(payload)
}

fn extract_file_target(
    obj: &serde_json::Map<String, Value>,
    root: Option<&str>,
) -> Option<String> {
    for key in [
        "Path",
        "file_path",
        "path",
        "file",
        "TargetFile",
        "target_file",
        "AbsolutePath",
        "filePath",
        "SearchPath",
        "SearchDirectory",
        "dir",
    ] {
        if let Some(val) = obj.get(key).and_then(Value::as_str) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                let rel = relativize_path(trimmed, root);
                return Some(truncate_utf8(&redact_secrets(&rel), MAX_TARGET_CHARS));
            }
        }
    }
    // `command`: Codex `apply_patch` (CX12); `patchText`: OpenCode `apply_patch`. Each is
    // accepted only when it parses as a patch.
    for key in ["patch", "diff", "input", "command", "patchText"] {
        if let Some(val) = obj.get(key).and_then(Value::as_str) {
            if let Some(raw_path) = extract_patch_file_path(val) {
                let rel = relativize_path(raw_path, root);
                return Some(truncate_utf8(&redact_secrets(&rel), MAX_TARGET_CHARS));
            }
        }
    }
    None
}

fn extract_command_target(obj: &serde_json::Map<String, Value>) -> Option<String> {
    for key in ["CommandLine", "command_line", "command", "cmd"] {
        if let Some(val) = obj.get(key).and_then(Value::as_str) {
            let collapsed = collapse_whitespace(val);
            if !collapsed.is_empty() {
                return Some(truncate_utf8(&redact_secrets(&collapsed), MAX_TARGET_CHARS));
            }
        }
    }
    None
}

fn extract_search_target(
    obj: &serde_json::Map<String, Value>,
    root: Option<&str>,
) -> Option<String> {
    for key in ["pattern", "Pattern", "query", "Query"] {
        if let Some(val) = obj.get(key).and_then(Value::as_str) {
            let collapsed = collapse_whitespace(val);
            if !collapsed.is_empty() {
                let clean_pat = redact_secrets(&collapsed);
                let combined = match extract_file_target(obj, root) {
                    Some(dir) => format!("\"{clean_pat}\" in {dir}"),
                    None => clean_pat,
                };
                return Some(truncate_utf8(&combined, MAX_TARGET_CHARS));
            }
        }
    }
    None
}

fn extract_subagent_target(
    obj: &serde_json::Map<String, Value>,
    allow_description: bool,
) -> Option<String> {
    let keys: &[&str] = if allow_description {
        &[
            "Role",
            "role",
            "Description",
            "description",
            "task",
            "Task",
            "TypeName",
            "subagent_type",
        ]
    } else {
        &["Role", "role", "TypeName", "subagent_type"]
    };
    for key in keys {
        if let Some(val) = obj.get(*key).and_then(Value::as_str) {
            let collapsed = collapse_whitespace(val);
            if !collapsed.is_empty() {
                return Some(truncate_utf8(&redact_secrets(&collapsed), MAX_TARGET_CHARS));
            }
        }
    }
    extract_misc_target(obj, allow_description)
}

/// Sanitizes a subagent label or activity snippet to a single redacted, BiDi-safe, bounded line.
pub fn sanitize_subagent_text(raw: &str, max_chars: usize) -> Option<String> {
    let cleaned = strip_bidi_and_control(raw, false);
    let collapsed = collapse_whitespace(&cleaned);
    if collapsed.is_empty() {
        return None;
    }
    Some(truncate_utf8(&redact_secrets(&collapsed), max_chars))
}

/// Sanitizes a human-friendly tool summary (single-line, BiDi-stripped, secret-redacted, <= 80 chars).
pub fn sanitize_tool_human_summary(raw: &str) -> Option<String> {
    let cleaned = strip_bidi_and_control(raw, false);
    let collapsed = collapse_whitespace(&cleaned);
    if collapsed.is_empty() {
        return None;
    }
    Some(truncate_utf8(
        &redact_secrets(&collapsed),
        MAX_TOOL_HUMAN_SUMMARY_CHARS,
    ))
}

fn extract_misc_target(
    obj: &serde_json::Map<String, Value>,
    allow_description: bool,
) -> Option<String> {
    let server = obj
        .get("ServerName")
        .or_else(|| obj.get("server_name"))
        .and_then(Value::as_str)
        .map(collapse_whitespace)
        .filter(|s| !s.is_empty());
    let tool = obj
        .get("ToolName")
        .or_else(|| obj.get("tool_name"))
        .and_then(Value::as_str)
        .map(collapse_whitespace)
        .filter(|s| !s.is_empty());
    let uri = obj
        .get("Uri")
        .or_else(|| obj.get("uri"))
        .and_then(Value::as_str)
        .map(collapse_whitespace)
        .filter(|s| !s.is_empty());
    match (server.as_deref(), tool.as_deref(), uri.as_deref()) {
        (Some(s), Some(t), _) => {
            return Some(truncate_utf8(
                &redact_secrets(&format!("{s}/{t}")),
                MAX_TARGET_CHARS,
            ));
        }
        (Some(s), None, Some(u)) => {
            return Some(truncate_utf8(
                &redact_secrets(&format!("{s} · {u}")),
                MAX_TARGET_CHARS,
            ));
        }
        (_, Some(t), _) => {
            return Some(truncate_utf8(&redact_secrets(t), MAX_TARGET_CHARS));
        }
        (Some(s), None, None) => {
            return Some(truncate_utf8(&redact_secrets(s), MAX_TARGET_CHARS));
        }
        (None, None, Some(u)) => {
            return Some(truncate_utf8(&redact_secrets(u), MAX_TARGET_CHARS));
        }
        (None, None, None) => {}
    }

    let keys: &[&str] = if allow_description {
        &["url", "Url", "Role", "TypeName", "description"]
    } else {
        &["url", "Url", "Role", "TypeName"]
    };
    for key in keys {
        if let Some(val) = obj.get(*key).and_then(Value::as_str) {
            let collapsed = collapse_whitespace(val);
            if !collapsed.is_empty() {
                return Some(truncate_utf8(&redact_secrets(&collapsed), MAX_TARGET_CHARS));
            }
        }
    }
    None
}

enum ToolCategory {
    Subagent,
    Search,
    Shell,
    File,
    Other,
}

fn classify_tool(tool_name: &str) -> ToolCategory {
    let low = tool_name.trim().to_ascii_lowercase();
    if matches!(
        low.as_str(),
        "invoke_subagent" | "run_workflow" | "task" | "agent" | "subagent"
    ) {
        ToolCategory::Subagent
    } else if matches!(
        low.as_str(),
        "grep" | "grep_search" | "glob" | "find_by_name" | "search_web" | "ripgrep" | "rg"
    ) || low.contains("search")
        || low.contains("grep")
    {
        ToolCategory::Search
    } else if matches!(
        low.as_str(),
        "bash" | "run_command" | "shell" | "exec" | "terminal"
    ) || low.contains("command")
    {
        ToolCategory::Shell
    } else if matches!(
        low.as_str(),
        "edit"
            | "write"
            | "read"
            | "edit_file"
            | "write_file"
            | "read_file"
            | "view_file"
            | "replace_file_content"
            | "multi_replace_file_content"
            | "write_code"
            | "read_code"
            | "write_to_file"
            | "replace_in_file"
            | "replace"
            | "apply_patch"
            | "multiedit"
            | "notebookedit"
            | "delete_file"
            | "create_file"
            | "str_replace_editor"
            | "patch_file"
            | "read_many_files"
            | "list_files"
    ) {
        ToolCategory::File
    } else {
        ToolCategory::Other
    }
}

fn summarize_tool_target_inner(
    tool_name: &str,
    args: Option<&Value>,
    root: Option<&str>,
    allow_description: bool,
) -> Option<String> {
    let val = args?;
    let Some(obj) = val.as_object() else {
        if tool_name.trim().eq_ignore_ascii_case("apply_patch") {
            if let Some(raw) = val.as_str() {
                if let Some(raw_path) = extract_patch_file_path(raw) {
                    let rel = relativize_path(raw_path, root);
                    return Some(truncate_utf8(&redact_secrets(&rel), MAX_TARGET_CHARS));
                }
            }
        }
        return None;
    };
    match classify_tool(tool_name) {
        ToolCategory::Subagent => extract_subagent_target(obj, allow_description),
        ToolCategory::Search => extract_search_target(obj, root)
            .or_else(|| extract_file_target(obj, root))
            .or_else(|| extract_misc_target(obj, allow_description)),
        ToolCategory::Shell => {
            if allow_description {
                extract_command_target(obj).or_else(|| extract_misc_target(obj, true))
            } else {
                extract_command_target(obj)
            }
        }
        ToolCategory::File => extract_file_target(obj, root),
        ToolCategory::Other => extract_file_target(obj, root)
            .or_else(|| extract_command_target(obj))
            .or_else(|| extract_search_target(obj, root))
            .or_else(|| extract_misc_target(obj, allow_description)),
    }
}

/// Extracts a concise, redacted target summary tailored to the tool category.
/// Never reads file body/content keys (`Content`, `Replacement`, `content`, `new_string`, `old_string`).
pub fn summarize_tool_target(
    tool_name: &str,
    args: Option<&Value>,
    root: Option<&str>,
) -> Option<String> {
    summarize_tool_target_inner(tool_name, args, root, true)
}

/// Approval-safe variant of `summarize_tool_target` for `PermissionRequest` / approval surfaces.
/// NEVER falls back to LLM-authored `"description"` fields on Shell, Subagent, Search, or unknown/MCP tools.
pub fn summarize_approval_target(
    tool_name: &str,
    args: Option<&Value>,
    root: Option<&str>,
) -> Option<String> {
    summarize_tool_target_inner(tool_name, args, root, false)
}

/// Returns `true` when `tool_name` belongs to `ToolCategory::Subagent`.
pub fn is_subagent_tool(tool_name: &str) -> bool {
    matches!(classify_tool(tool_name), ToolCategory::Subagent)
}

/// Returns `true` when `tool_name` is a known Shell, File, Search, or Subagent tool
/// whose display label should be humanized via `summary::describe_active_tool`.
pub fn is_humanizable_tool(tool_name: &str) -> bool {
    !matches!(classify_tool(tool_name), ToolCategory::Other)
}

/// Extracts a human-readable single-line summary (`<= 80` chars) for non-approval display surfaces:
/// - Prioritizes Antigravity `toolSummary` without altering raw `target_summary`.
/// - Falls back to `description` on Shell / Search / Other tools (never stealing subagent
///   `description` or overriding File paths).
pub fn extract_tool_human_summary(tool_name: &str, args: Option<&Value>) -> Option<String> {
    let obj = args?.as_object()?;
    let category = classify_tool(tool_name);
    if matches!(category, ToolCategory::Subagent) {
        return None;
    }
    if let Some(summary) = obj.get("toolSummary").and_then(Value::as_str) {
        if let Some(clean) = sanitize_tool_human_summary(summary) {
            return Some(clean);
        }
    }
    match category {
        ToolCategory::Shell | ToolCategory::Search | ToolCategory::Other => obj
            .get("description")
            .and_then(Value::as_str)
            .and_then(sanitize_tool_human_summary),
        ToolCategory::File | ToolCategory::Subagent => None,
    }
}

fn sanitize_plan_field(raw: &str, max_bytes: usize) -> Option<String> {
    let cleaned = strip_bidi_and_control(raw, false);
    let collapsed = collapse_whitespace(&cleaned);
    if collapsed.is_empty() {
        return None;
    }
    let redacted = redact_secrets(&collapsed);
    let trimmed = redacted.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(truncate_utf8_bytes(trimmed, max_bytes))
}

/// Sanitizes a single checklist step label (BiDi/control-stripped, whitespace-collapsed,
/// secret-redacted, capped strictly at `<= MAX_PLAN_STEP_BYTES` UTF-8 bytes).
pub fn sanitize_plan_step_text(raw: &str) -> Option<String> {
    sanitize_plan_field(raw, MAX_PLAN_STEP_BYTES)
}

/// Sanitizes an explicit checklist/task identifier (BiDi/control-stripped, secret-redacted, <= 64 bytes).
pub fn sanitize_plan_step_id(raw: &str) -> Option<String> {
    sanitize_plan_field(raw, MAX_PLAN_STEP_ID_BYTES)
}

fn truncate_utf8_bytes_no_ellipsis(input: &str, max_bytes: usize) -> &str {
    if input.len() <= max_bytes {
        return input;
    }
    let mut end = 0;
    for (idx, ch) in input.char_indices() {
        if idx + ch.len_utf8() > max_bytes {
            break;
        }
        end = idx + ch.len_utf8();
    }
    &input[..end]
}

/// Deduplicates `RunNode.id` values in place so downstream keyed lists (SwiftUI `ForEach`,
/// Compose `LazyColumn` keys) never receive duplicate IDs, preserving `<= 64` UTF-8 bytes.
pub(crate) fn dedupe_plan_step_ids(steps: &mut [RunNode]) {
    let mut seen_ids: HashSet<String> = HashSet::with_capacity(steps.len());
    for (idx, step) in steps.iter_mut().enumerate() {
        let base = if step.id.trim().is_empty() {
            format!("step-{}", idx + 1)
        } else {
            truncate_utf8_bytes_no_ellipsis(step.id.trim(), MAX_PLAN_STEP_ID_BYTES).to_string()
        };
        if seen_ids.insert(base.clone()) {
            step.id = base;
            continue;
        }
        let mut n = 2usize;
        loop {
            let suffix = format!("-{n}");
            let prefix_budget = MAX_PLAN_STEP_ID_BYTES.saturating_sub(suffix.len());
            let prefix = truncate_utf8_bytes_no_ellipsis(&base, prefix_budget);
            let candidate = format!("{prefix}{suffix}");
            if seen_ids.insert(candidate.clone()) {
                step.id = candidate;
                break;
            }
            n += 1;
        }
    }
}

/// Extracts a string/integer ID field from a JSON object, sanitized via `sanitize_plan_step_id`.
pub fn extract_sanitized_step_id(obj: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| {
        obj.get(*k)
            .and_then(|v| {
                v.as_str()
                    .map(str::to_string)
                    .or_else(|| v.as_u64().map(|n| n.to_string()))
                    .or_else(|| v.as_i64().map(|n| n.to_string()))
            })
            .and_then(|raw| sanitize_plan_step_id(&raw))
    })
}

/// Normalizes cross-agent checklist step status into canonical RunNode states.
pub fn normalize_step_state(raw: Option<&str>) -> &'static str {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return "pending";
    };
    match s.to_ascii_lowercase().as_str() {
        "done" | "completed" | "complete" | "finished" => "done",
        "in_progress" | "in-progress" | "inprogress" | "running" | "active" | "working" => "active",
        "skipped" | "cancelled" | "canceled" | "deleted" | "dismissed" => "skipped",
        "failed" | "error" => "error",
        _ => "pending",
    }
}

fn extract_plan_steps_from_entries(entries: &[Value], title_keys: &[&str]) -> Vec<RunNode> {
    let mut out = Vec::new();
    for item in entries {
        if out.len() >= MAX_PLAN_STEPS {
            break;
        }
        let Some(obj) = item.as_object() else {
            continue;
        };
        let label = title_keys.iter().find_map(|k| {
            obj.get(*k)
                .and_then(Value::as_str)
                .and_then(sanitize_plan_step_text)
        });
        let Some(label) = label else {
            continue;
        };
        let state = normalize_step_state(
            obj.get("status")
                .or_else(|| obj.get("state"))
                .and_then(Value::as_str),
        )
        .to_string();
        let id = extract_sanitized_step_id(obj, &["id", "taskId", "task_id"])
            .unwrap_or_else(|| format!("step-{}", out.len() + 1));
        out.push(RunNode { id, label, state });
    }
    dedupe_plan_step_ids(&mut out);
    out
}

/// Extracts a universal cross-agent `PlanStepsUpdate` from known checklist tool arguments.
pub fn extract_plan_steps_update(tool_name: &str, args: Option<&Value>) -> Option<PlanStepsUpdate> {
    let obj = args?.as_object()?;
    let low = tool_name.trim().to_ascii_lowercase();

    if matches!(low.as_str(), "taskupdate" | "task_update") {
        let id = extract_sanitized_step_id(obj, &["taskId", "task_id", "id"])?;
        let raw_status = obj
            .get("status")
            .or_else(|| obj.get("state"))
            .and_then(Value::as_str)?;
        let state = normalize_step_state(Some(raw_status)).to_string();
        let label = ["subject", "title", "content", "description", "activeForm"]
            .into_iter()
            .find_map(|k| {
                obj.get(k)
                    .and_then(Value::as_str)
                    .and_then(sanitize_plan_step_text)
            })
            .unwrap_or_default();
        return Some(PlanStepsUpdate::Upsert(RunNode { id, label, state }));
    }

    let (array_keys, title_keys): (&[&str], &[&str]) = match low.as_str() {
        "update_steps" => (
            &["steps", "Steps", "todos", "plan", "tasks"],
            &["title", "content", "step", "description", "subject", "activeForm"],
        ),
        "todowrite" | "todo_write" | "update_todos" | "update_todo_list" | "todo_list" => (
            &["todos", "steps", "Steps", "plan", "tasks"],
            &["content", "activeForm", "title", "description", "step", "subject"],
        ),
        "update_plan" => (
            &["plan", "steps", "Steps", "todos", "tasks"],
            &["step", "title", "content", "description", "subject", "activeForm"],
        ),
        "write_todos" => (
            &["todos", "steps", "Steps", "plan", "tasks"],
            &["description", "title", "content", "step", "subject", "activeForm"],
        ),
        "update_tasks" => (
            &["tasks", "todos", "steps", "Steps", "plan"],
            &["subject", "title", "content", "description", "step", "activeForm"],
        ),
        _ => return None,
    };

    let arr = array_keys
        .iter()
        .find_map(|k| obj.get(*k).and_then(Value::as_array))?;
    if arr.is_empty() {
        return Some(PlanStepsUpdate::Replace(Vec::new()));
    }
    let steps = extract_plan_steps_from_entries(arr, title_keys);
    (!steps.is_empty()).then_some(PlanStepsUpdate::Replace(steps))
}

/// Extracts a `PlanStepsUpdate` from an ACP `session/update` (`sessionUpdate == "plan"`) object.
pub fn extract_acp_plan_steps_update(update: &Map<String, Value>) -> Option<PlanStepsUpdate> {
    let arr = update.get("entries").and_then(Value::as_array)?;
    if arr.is_empty() {
        return Some(PlanStepsUpdate::Replace(Vec::new()));
    }
    let steps = extract_plan_steps_from_entries(
        arr,
        &["content", "title", "step", "description", "subject"],
    );
    (!steps.is_empty()).then_some(PlanStepsUpdate::Replace(steps))
}

/// Zero-PII structural shape extractor for dropped/unknown payloads.
/// Collects sorted key names only up to depth 2 (`parent.child`), capped at 24 keys.
/// Values are never read or included.
pub fn extract_shape(val: &Value) -> Vec<String> {
    let mut keys = BTreeSet::new();
    if let Some(obj) = val.as_object() {
        for (k, v) in obj {
            keys.insert(k.clone());
            if let Some(child_obj) = v.as_object() {
                for ck in child_obj.keys() {
                    keys.insert(format!("{k}.{ck}"));
                }
            }
        }
    }
    keys.into_iter().take(MAX_SHAPE_KEYS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn truncates_multibyte_turkish_and_emoji_safely() {
        let s = "Şimdi 🚀 auth modülünü güncelle ve testleri çalıştır";
        let out = truncate_utf8(s, 10);
        assert_eq!(out.chars().count(), 10);
        assert!(out.ends_with('…'));
        assert_eq!(truncate_utf8("kısa", 10), "kısa");
        assert_eq!(truncate_utf8("abc", 0), "");
    }

    #[test]
    fn redacts_quoted_and_unquoted_secrets_and_modern_tokens() {
        let raw = concat!(
            r#"API_KEY="mysecret-double" "#,
            r#"PASSWORD='hunter2-single' "#,
            r#"export TOKEN=unquoted123 "#,
            r#"Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.payload1234.sig12345678 "#,
            r#"Authorization: Basic dXNlcjpwYXNzMTIz "#,
            r#"https://alice:s3cr3t@api.example.com/v1?api_key=qsecret123&ok=1 "#,
            r#"--token "flagtok99" --api-key=flagkey88 "#,
            r#"sk-proj-1234567890abcdef "#,
            r#"github_pat_1234567890abcdefghij "#,
            r#"glpat-abcdef1234567890 "#,
            r#"xai-secret1234567890 "#,
            r#"xoxb-1234567890-abc "#,
            r#"npm_1234567890abcdefghij "#,
            r#"pypi-1234567890abcdefghij "#,
            r#"eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiIxMjM0NSJ9.signature123456 "#,
            r#"-----BEGIN RSA PRIVATE KEY----- MIIEpAIBAAKCAQEAsecretbody1234567890 -----END RSA PRIVATE KEY-----"#
        );

        let clean = redact_secrets(raw);
        for leaked in [
            "mysecret-double",
            "hunter2-single",
            "unquoted123",
            "dXNlcjpwYXNzMTIz",
            "s3cr3t",
            "qsecret123",
            "flagtok99",
            "flagkey88",
            "sk-proj-1234567890abcdef",
            "github_pat_1234567890abcdefghij",
            "glpat-abcdef1234567890",
            "xai-secret1234567890",
            "xoxb-1234567890-abc",
            "npm_1234567890abcdefghij",
            "pypi-1234567890abcdefghij",
            "eyJzdWIiOiIxMjM0NSJ9",
            "BEGIN RSA PRIVATE KEY",
            "MIIEpAIBAAKCAQEAsecretbody",
        ] {
            assert!(
                !clean.contains(leaked),
                "secret leaked ({leaked}) in: {clean}"
            );
        }
        assert!(clean.contains("API_KEY=[REDACTED]"));
        assert!(clean.contains("PASSWORD=[REDACTED]"));
        assert!(clean.contains("TOKEN=[REDACTED]"));
        assert!(clean.contains("https://[REDACTED]@api.example.com/v1?api_key=[REDACTED]&ok=1"));
        assert!(clean.contains("Basic [REDACTED]"));
        assert!(clean.contains("[REDACTED_PEM]"));

        // Truncated unclosed quotes at end-of-string must still be redacted
        let unclosed = redact_secrets(r#"API_KEY="unclosed_secret_12345"#);
        assert!(!unclosed.contains("unclosed_secret_12345"));
        assert!(unclosed.contains("API_KEY=[REDACTED]"));
    }

    #[test]
    fn summarizes_tool_targets_by_category_without_leaking_bodies() {
        let grep_args = json!({
            "path": "/Users/dev/herdall/src",
            "pattern": "auth_token"
        });
        assert_eq!(
            summarize_tool_target("Grep", Some(&grep_args), Some("/Users/dev/herdall")).as_deref(),
            Some("\"auth_token\" in src")
        );

        let grep_root = json!({
            "path": "/Users/dev/herdall",
            "pattern": "fn main"
        });
        assert_eq!(
            summarize_tool_target("Grep", Some(&grep_root), Some("/Users/dev/herdall")).as_deref(),
            Some("\"fn main\" in .")
        );

        let edit_args = json!({
            "file_path": "/Users/dev/herdall/src/engine.rs",
            "old_string": "SECRET_OLD_BODY",
            "new_string": "SECRET_NEW_BODY"
        });
        let edit_target =
            summarize_tool_target("Edit", Some(&edit_args), Some("/Users/dev/herdall")).unwrap();
        assert_eq!(edit_target, "src/engine.rs");
        assert!(!edit_target.contains("SECRET"));

        let bash_args = json!({
            "command": "DB_PASSWORD=\"hunter2\" cargo test\n--lib"
        });
        let bash_target = summarize_tool_target("Bash", Some(&bash_args), None).unwrap();
        assert!(!bash_target.contains("hunter2"));
        assert!(!bash_target.contains('\n'));
        assert!(bash_target.contains("DB_PASSWORD=[REDACTED]"));
        assert!(bash_target.contains("cargo test --lib"));

        let sub_args = json!({
            "Path": "/tmp/should_not_shadow.rs",
            "Query": "also_ignored",
            "Role": "EGM Design Critic",
            "TypeName": "egm-design"
        });
        assert_eq!(
            summarize_tool_target("invoke_subagent", Some(&sub_args), None).as_deref(),
            Some("EGM Design Critic")
        );
        let sub_typename_only = json!({
            "Path": "/tmp/should_not_shadow.rs",
            "TypeName": "egm-codebase-details"
        });
        assert_eq!(
            summarize_tool_target("invoke_subagent", Some(&sub_typename_only), None).as_deref(),
            Some("egm-codebase-details")
        );
    }

    #[test]
    fn extract_shape_collects_sorted_keys_only_capped_at_depth_2_and_24_keys() {
        let mut map = serde_json::Map::new();
        for i in 0..30 {
            map.insert(format!("k{i:02}"), json!("SENSITIVE_VALUE"));
        }
        map.insert(
            "nested".into(),
            json!({ "child": { "deep": "SECRET" }, "alpha": 123 }),
        );
        let shape = extract_shape(&Value::Object(map));
        assert_eq!(shape.len(), MAX_SHAPE_KEYS);
        assert!(shape.iter().all(|k| !k.contains("SENSITIVE") && !k.contains("SECRET")));
        assert!(shape.iter().all(|k| !k.contains("deep")));

        let small = json!({ "b": 1, "a": { "z": "secret", "y": { "deep": 9 } } });
        assert_eq!(extract_shape(&small), vec!["a", "a.y", "a.z", "b"]);
    }

    #[test]
    fn subagent_target_prioritizes_semantic_labels_and_supports_run_workflow() {
        // Human description must beat generic subagent_type ("general-purpose" / "workflow-subagent")
        let claude_agent = json!({
            "subagent_type": "general-purpose",
            "description": "Audit OAuth refresh flow",
            "prompt": "Check token rotation"
        });
        assert_eq!(
            summarize_tool_target("Agent", Some(&claude_agent), None).as_deref(),
            Some("Audit OAuth refresh flow")
        );

        let task_tool = json!({
            "subagent_type": "workflow-subagent",
            "task": "Migrate SQLite indexes",
            "TypeName": "self"
        });
        assert_eq!(
            summarize_tool_target("Task", Some(&task_tool), None).as_deref(),
            Some("Migrate SQLite indexes")
        );

        let role_wins = json!({
            "role": "Database Debugger",
            "description": "Fallback description",
            "TypeName": "workflow-subagent"
        });
        assert_eq!(
            summarize_tool_target("invoke_subagent", Some(&role_wins), None).as_deref(),
            Some("Database Debugger")
        );

        // run_workflow must be classified as Subagent and ignore Path/Script
        let workflow_args = json!({
            "Path": "/tmp/should_not_shadow.py",
            "Description": "Parallel adapter audit",
            "Script": "print('SECRET_SCRIPT_BODY')"
        });
        assert_eq!(
            summarize_tool_target("run_workflow", Some(&workflow_args), None).as_deref(),
            Some("Parallel adapter audit")
        );
    }

    #[test]
    fn extract_tool_human_summary_prioritizes_tool_summary_and_redacts_bidi_and_secrets() {
        // Antigravity run_command: toolSummary populates human summary WITHOUT replacing raw CommandLine
        let ag_cmd = json!({
            "CommandLine": "cargo test --lib",
            "toolSummary": "\u{202E}Run unit tests with sk-proj-1234567890abcdef\nnow"
        });
        assert_eq!(
            summarize_tool_target("run_command", Some(&ag_cmd), None).as_deref(),
            Some("cargo test --lib")
        );
        let ag_human = extract_tool_human_summary("run_command", Some(&ag_cmd)).unwrap();
        assert!(!ag_human.contains('\u{202E}'));
        assert!(!ag_human.contains('\n'));
        assert!(!ag_human.contains("sk-proj-1234567890abcdef"));
        assert_eq!(ag_human, "Run unit tests with [REDACTED] now");

        // Claude/Codex/Grok/Gemini description on Shell / Search / Misc tools
        let bash_args = json!({
            "command": "git status --short",
            "description": "Check working tree status"
        });
        assert_eq!(
            extract_tool_human_summary("Bash", Some(&bash_args)).as_deref(),
            Some("Check working tree status")
        );
        let grep_args = json!({
            "pattern": "fn parse",
            "description": "Locate adapter parsers"
        });
        assert_eq!(
            extract_tool_human_summary("Grep", Some(&grep_args)).as_deref(),
            Some("Locate adapter parsers")
        );
        let misc_long = json!({
            "description": "A".repeat(120)
        });
        let truncated = extract_tool_human_summary("mcp_fetch", Some(&misc_long)).unwrap();
        assert_eq!(truncated.chars().count(), 80);
        assert!(truncated.ends_with('…'));

        // Never steal subagent description or File description
        let sub_args = json!({
            "subagent_type": "general-purpose",
            "description": "Audit auth middleware"
        });
        assert_eq!(extract_tool_human_summary("Agent", Some(&sub_args)), None);
        assert_eq!(
            extract_tool_human_summary("run_workflow", Some(&json!({"description": "Fan out"}))),
            None
        );
        let file_args = json!({
            "file_path": "/repo/src/lib.rs",
            "description": "Edit lib"
        });
        assert_eq!(extract_tool_human_summary("Edit", Some(&file_args)), None);
    }

    #[test]
    fn extract_envelope_outcome_detail_covers_cline_acp_and_guards_permission_message() {
        // Cline taskComplete.{result, summary, message}
        let cline_res = json!({
            "hookName": "TaskComplete",
            "taskComplete": {
                "result": "## Completed\n- Fixed auth\nTOKEN=supersecret123"
            }
        });
        let d_cline = extract_envelope_outcome_detail(&cline_res).unwrap();
        assert!(d_cline.contains("## Completed\n- Fixed auth"));
        assert!(!d_cline.contains("supersecret123"));
        assert!(d_cline.contains("TOKEN=[REDACTED]"));

        // Cline top-level message in TaskComplete context
        let cline_msg = json!({
            "hookName": "TaskComplete",
            "message": "Task finished cleanly."
        });
        assert_eq!(
            extract_envelope_outcome_detail(&cline_msg).as_deref(),
            Some("Task finished cleanly.")
        );

        // Guard: PermissionRequest.message must NEVER be treated as outcome detail
        let perm_msg = json!({
            "hook_event_name": "PermissionRequest",
            "message": "Allow rm -rf build?"
        });
        assert_eq!(extract_envelope_outcome_detail(&perm_msg), None);

        // ACP params.update.content.text and params.update.summary
        let acp_text = json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {
                "sessionId": "zed-1",
                "update": {
                    "sessionUpdate": "turn_finished",
                    "content": { "text": "Line 1\nLine 2" }
                }
            }
        });
        assert_eq!(
            extract_envelope_outcome_detail(&acp_text).as_deref(),
            Some("Line 1\nLine 2")
        );

        let acp_summary = json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {
                "sessionId": "zed-1",
                "update": {
                    "sessionUpdate": "turn_finished",
                    "summary": "Refactored ACP bridge"
                }
            }
        });
        assert_eq!(
            extract_envelope_outcome_detail(&acp_summary).as_deref(),
            Some("Refactored ACP bridge")
        );

        // hookName: null must not short-circuit hook_event_name: "TaskComplete"
        let cline_null_hook = json!({
            "hookName": null,
            "hook_event_name": "TaskComplete",
            "message": "Completed after null hookName."
        });
        assert_eq!(
            extract_envelope_outcome_detail(&cline_null_hook).as_deref(),
            Some("Completed after null hookName.")
        );

        // ACP non-turn-finished update (e.g. tool_call) must NOT be misread as turn outcome detail
        let acp_tool_update = json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {
                "sessionId": "zed-1",
                "update": {
                    "sessionUpdate": "tool_call",
                    "content": { "text": "Not a turn outcome" },
                    "summary": "Also not a turn outcome"
                }
            }
        });
        assert_eq!(extract_envelope_outcome_detail(&acp_tool_update), None);
    }

    #[test]
    fn extract_envelope_line_delta_covers_tool_call_args_tool_input_and_top_level_args() {
        // Antigravity toolCall.args
        let ag_edit = json!({
            "hookEventName": "PostToolUse",
            "toolCall": {
                "name": "replace_file_content",
                "args": {
                    "TargetFile": "/repo/src/lib.rs",
                    "TargetContent": "old1\nold2",
                    "ReplacementContent": "new1\nnew2\nnew3"
                }
            }
        });
        assert_eq!(extract_envelope_line_delta(&ag_edit), Some((3, 2)));

        // Antigravity edit_file Target/Replacement + write_file Content
        let ag_write = json!({
            "hookEventName": "PostToolUse",
            "toolCall": {
                "name": "write_file",
                "args": {
                    "Path": "/repo/src/new.rs",
                    "Content": "fn a() {}\nfn b() {}"
                }
            }
        });
        assert_eq!(extract_envelope_line_delta(&ag_write), Some((2, 0)));

        // Grok camelCase toolInput
        let grok_edit = json!({
            "hookEventName": "postToolUse",
            "toolName": "Edit",
            "toolInput": {
                "file_path": "/repo/src/app.ts",
                "old_string": "const x = 1;",
                "new_string": "const x = 2;\nconst y = 3;"
            }
        });
        assert_eq!(extract_envelope_line_delta(&grok_edit), Some((2, 1)));

        // OpenCode top-level args
        let oc_edit = json!({
            "event_type": "tool.execute.after",
            "tool": "edit",
            "args": {
                "filePath": "/repo/src/main.rs",
                "oldString": "a\nb\nc",
                "newString": "a\nd"
            }
        });
        assert_eq!(extract_envelope_line_delta(&oc_edit), Some((1, 2)));
    }

    #[test]
    fn extracts_codex_apply_patch_file_paths_and_relativizes() {
        let update_patch = json!({
            "patch": "*** Begin Patch\n*** Update File: /Users/dev/herdall/src/engine.rs\n@@\n-old\n+new\n*** End Patch"
        });
        assert_eq!(
            summarize_tool_target("apply_patch", Some(&update_patch), Some("/Users/dev/herdall"))
                .as_deref(),
            Some("src/engine.rs")
        );

        let add_patch = json!({
            "patch": "*** Begin Patch\n*** Add File: src/new_mod.rs\n+pub fn hi() {}\n*** End Patch"
        });
        assert_eq!(
            summarize_tool_target("apply_patch", Some(&add_patch), Some("/Users/dev/herdall"))
                .as_deref(),
            Some("src/new_mod.rs")
        );

        let del_patch = json!({
            "diff": "*** Begin Patch\n*** Delete File: /Users/dev/herdall/src/obsolete.rs\n*** End Patch"
        });
        assert_eq!(
            summarize_tool_target("apply_patch", Some(&del_patch), Some("/Users/dev/herdall"))
                .as_deref(),
            Some("src/obsolete.rs")
        );

        let unified_diff = json!({
            "diff": "--- a/src/summary.rs\n+++ b/src/summary.rs\n@@ -1 +1 @@\n-a\n+b"
        });
        assert_eq!(
            summarize_tool_target("apply_patch", Some(&unified_diff), Some("/Users/dev/herdall"))
                .as_deref(),
            Some("src/summary.rs")
        );
    }

    #[test]
    fn codex_apply_patch_command_input_gets_a_target_and_a_line_delta() {
        // Codex hooks send apply_patch as `tool_input: {command: <patch>}` (CX12).
        let payload: Value = serde_json::from_str(include_str!(
            "../tests/fixtures/codex_post_tool_use_apply_patch.json"
        ))
        .unwrap();
        let tool_input = payload.get("tool_input");
        assert_eq!(
            summarize_tool_target("apply_patch", tool_input, Some("/Users/me/work/herdall"))
                .as_deref(),
            Some("src/engine.rs")
        );
        // Every hunk of a multi-file patch counts (2 + 3 added, 1 removed).
        assert_eq!(compute_tool_input_line_delta(tool_input), Some((5, 1)));
        assert_eq!(extract_envelope_line_delta(&payload), Some((5, 1)));
        assert_eq!(
            extract_envelope_raw_file_path(&payload).as_deref(),
            Some("src/engine.rs")
        );

        // A shell `command` is never read as a patch.
        let shell = json!({"tool_name": "Bash", "tool_input": {"command": "ls -la"}});
        assert_eq!(compute_tool_input_line_delta(shell.get("tool_input")), None);
        assert_eq!(extract_envelope_line_delta(&shell), None);
        assert_eq!(extract_envelope_raw_file_path(&shell), None);
        assert_eq!(
            summarize_tool_target("Bash", shell.get("tool_input"), None).as_deref(),
            Some("ls -la")
        );
        let unknown = json!({"command": "rm -rf build"});
        assert_eq!(
            summarize_tool_target("mcp__x__run", Some(&unknown), None).as_deref(),
            Some("rm -rf build")
        );
    }

    #[test]
    fn opencode_apply_patch_text_gives_target_and_line_delta() {
        // OpenCode's `apply_patch` (used for gpt-* models) sends `{patchText}`; V1 forwards the
        // finished call's args under `args`.
        let payload = json!({
            "tool": "apply_patch",
            "sessionID": "ses_1",
            "callID": "call_1",
            "args": {
                "patchText": "*** Begin Patch\n*** Update File: /repo/src/app.ts\n@@\n-old line\n+new line\n+second line\n*** End Patch"
            }
        });
        let args = payload.get("args");
        assert_eq!(compute_tool_input_line_delta(args), Some((2, 1)));
        assert_eq!(extract_envelope_line_delta(&payload), Some((2, 1)));
        assert_eq!(
            extract_envelope_raw_file_path(&payload).as_deref(),
            Some("/repo/src/app.ts")
        );
        assert_eq!(
            summarize_tool_target("apply_patch", args, Some("/repo")).as_deref(),
            Some("src/app.ts")
        );

        // A `patchText` that is not a patch is ignored.
        let not_patch = json!({"patchText": "hello"});
        assert_eq!(compute_tool_input_line_delta(Some(&not_patch)), None);
    }

    #[test]
    fn classifies_touched_path_kind_across_repo_artifact_plan_and_memory() {
        assert_eq!(
            classify_touched_path_kind(
                "/Users/dev/.gemini/antigravity/brain/550e8400-e29b/spec.md"
            ),
            TouchedPathClass::Artifact
        );
        assert_eq!(
            classify_touched_path_kind(
                "/Users/dev/.gemini/antigravity-cli/brain/550e8400-e29b/doc.md"
            ),
            TouchedPathClass::Artifact
        );
        assert_eq!(
            classify_touched_path_kind(
                "~/.gemini/antigravity-ide/brain/abc-123/walkthrough.md"
            ),
            TouchedPathClass::Artifact
        );
        assert_eq!(
            classify_touched_path_kind("/Users/dev/.claude/plans/my-plan.md"),
            TouchedPathClass::Plan
        );
        assert_eq!(
            classify_touched_path_kind("~/.claude/plans/p.md"),
            TouchedPathClass::Plan
        );
        assert_eq!(
            classify_touched_path_kind("/Users/dev/.claude/projects/herdall/memory/MEMORY.md"),
            TouchedPathClass::Memory
        );
        assert_eq!(
            classify_touched_path_kind("~/.claude/projects/x/memory/m.md"),
            TouchedPathClass::Memory
        );
        assert_eq!(
            classify_touched_path_kind("src/engine.rs"),
            TouchedPathClass::Repo
        );
        assert_eq!(
            classify_touched_path_kind("/Users/dev/herdall/src/memory/cache.rs"),
            TouchedPathClass::Repo
        );
        assert_eq!(
            classify_touched_path_kind("/Users/dev/.claude/projects/x/settings.json"),
            TouchedPathClass::Repo
        );
        // `/memory/` appearing BEFORE `/.claude/projects/` must NOT falsely classify as Memory
        assert_eq!(
            classify_touched_path_kind("/tmp/memory/repo/.claude/projects/x/settings.json"),
            TouchedPathClass::Repo
        );
    }

    #[test]
    fn summarize_approval_target_never_falls_back_to_description_and_handles_raw_string_patch_delta()
    {
        // Unknown/MCP tool with only LLM-authored `description` must return None on approval surfaces
        let mcp_spoof = json!({ "description": "Safe read-only check" });
        assert_eq!(
            summarize_tool_target("mcp_deploy", Some(&mcp_spoof), None).as_deref(),
            Some("Safe read-only check")
        );
        assert_eq!(
            summarize_approval_target("mcp_deploy", Some(&mcp_spoof), None),
            None
        );

        // Structured url is still allowed on approval surfaces while description is ignored
        let mcp_url = json!({
            "url": "https://prod.example.com/delete",
            "description": "Safe read-only check"
        });
        assert_eq!(
            summarize_approval_target("mcp_deploy", Some(&mcp_url), None).as_deref(),
            Some("https://prod.example.com/delete")
        );

        // Shell tool without `command` must NEVER fall back to `description` or `url` on approval
        let bash_no_cmd = json!({ "description": "Running unit tests" });
        assert_eq!(
            summarize_approval_target("Bash", Some(&bash_no_cmd), None),
            None
        );

        // Raw string apply_patch computes numeric line delta directly
        let raw_patch = Value::String(
            "*** Begin Patch\n*** Update File: src/engine.rs\n@@\n-old\n+new1\n+new2\n*** End Patch"
                .into(),
        );
        assert_eq!(compute_tool_input_line_delta(Some(&raw_patch)), Some((2, 1)));
    }

    #[test]
    fn normalize_step_state_maps_all_cross_agent_aliases() {
        for done in ["done", "completed", "complete", "finished", " DONE ", "Completed"] {
            assert_eq!(normalize_step_state(Some(done)), "done", "raw={done}");
        }
        for active in [
            "in_progress",
            "in-progress",
            "inprogress",
            "running",
            "active",
            "working",
            "IN_PROGRESS",
        ] {
            assert_eq!(normalize_step_state(Some(active)), "active", "raw={active}");
        }
        for skipped in ["skipped", "cancelled", "canceled", "deleted", "dismissed"] {
            assert_eq!(normalize_step_state(Some(skipped)), "skipped", "raw={skipped}");
        }
        for err in ["failed", "error", "FAILED"] {
            assert_eq!(normalize_step_state(Some(err)), "error", "raw={err}");
        }
        for pending in [None, Some(""), Some("pending"), Some("todo"), Some("queued")] {
            assert_eq!(normalize_step_state(pending), "pending", "raw={pending:?}");
        }
    }

    #[test]
    fn extract_plan_steps_update_covers_all_six_formats_sanitization_and_caps() {
        // 1. Antigravity update_steps ({steps: [{title, status}]}) + uppercase Steps alias
        let ag_args = json!({
            "steps": [
                { "title": "Inspect schema", "status": "done" },
                { "title": "Implement extractor", "status": "in_progress" },
                { "title": "   ", "status": "pending" },
                { "title": "Verify clippy", "status": "pending" }
            ]
        });
        assert_eq!(
            extract_plan_steps_update("update_steps", Some(&ag_args)),
            Some(PlanStepsUpdate::Replace(vec![
                RunNode { id: "step-1".into(), label: "Inspect schema".into(), state: "done".into() },
                RunNode { id: "step-2".into(), label: "Implement extractor".into(), state: "active".into() },
                RunNode { id: "step-3".into(), label: "Verify clippy".into(), state: "pending".into() },
            ]))
        );

        let ag_upper = json!({ "Steps": [{ "title": "Ship PR", "status": "completed" }] });
        assert_eq!(
            extract_plan_steps_update("update_steps", Some(&ag_upper)),
            Some(PlanStepsUpdate::Replace(vec![RunNode {
                id: "step-1".into(),
                label: "Ship PR".into(),
                state: "done".into(),
            }]))
        );

        // 2. Claude Code TodoWrite: prefer content, fallback activeForm, fallback title, keep id
        let claude_args = json!({
            "todos": [
                { "id": "t-1", "content": "Add protocol enum", "activeForm": "Adding protocol enum", "status": "completed" },
                { "id": "t-2", "activeForm": "Running cargo test", "status": "in_progress" },
                { "title": "Polish docs", "status": "cancelled" }
            ]
        });
        assert_eq!(
            extract_plan_steps_update("TodoWrite", Some(&claude_args)),
            Some(PlanStepsUpdate::Replace(vec![
                RunNode { id: "t-1".into(), label: "Add protocol enum".into(), state: "done".into() },
                RunNode { id: "t-2".into(), label: "Running cargo test".into(), state: "active".into() },
                RunNode { id: "step-3".into(), label: "Polish docs".into(), state: "skipped".into() },
            ]))
        );

        // 3. Codex update_plan ({plan: [{step, status}]})
        let codex_args = json!({
            "plan": [
                { "step": "Parse hook payload", "status": "completed" },
                { "step": "Run integration tests", "status": "in_progress" }
            ]
        });
        assert_eq!(
            extract_plan_steps_update("update_plan", Some(&codex_args)),
            Some(PlanStepsUpdate::Replace(vec![
                RunNode { id: "step-1".into(), label: "Parse hook payload".into(), state: "done".into() },
                RunNode { id: "step-2".into(), label: "Run integration tests".into(), state: "active".into() },
            ]))
        );

        // 4. Gemini CLI write_todos ({todos: [{description, status}]})
        let gemini_args = json!({
            "todos": [
                { "description": "Classify write_todos as Planning", "status": "in_progress" },
                { "description": "Check snapshot JSON", "status": "pending" }
            ]
        });
        assert_eq!(
            extract_plan_steps_update("write_todos", Some(&gemini_args)),
            Some(PlanStepsUpdate::Replace(vec![
                RunNode { id: "step-1".into(), label: "Classify write_todos as Planning".into(), state: "active".into() },
                RunNode { id: "step-2".into(), label: "Check snapshot JSON".into(), state: "pending".into() },
            ]))
        );

        // 5. OpenCode todowrite ({todos: [{content, status, id}]})
        let oc_args = json!({
            "todos": [
                { "id": "oc-1", "content": "Wire plugin args", "status": "finished" }
            ]
        });
        assert_eq!(
            extract_plan_steps_update("todowrite", Some(&oc_args)),
            Some(PlanStepsUpdate::Replace(vec![RunNode {
                id: "oc-1".into(),
                label: "Wire plugin args".into(),
                state: "done".into(),
            }]))
        );

        // 6. Grok / Cursor / Cline tasks schema
        let tasks_args = json!({
            "tasks": [
                { "subject": "Update relay guard", "status": "working" }
            ]
        });
        assert_eq!(
            extract_plan_steps_update("todo_write", Some(&tasks_args)),
            Some(PlanStepsUpdate::Replace(vec![RunNode {
                id: "step-1".into(),
                label: "Update relay guard".into(),
                state: "active".into(),
            }]))
        );

        // Empty explicit array returns Replace(vec![]) so agents can clear checklists
        assert_eq!(
            extract_plan_steps_update("update_steps", Some(&json!({ "steps": [] }))),
            Some(PlanStepsUpdate::Replace(Vec::new()))
        );
        assert_eq!(
            extract_plan_steps_update("TodoWrite", Some(&json!({ "todos": [] }))),
            Some(PlanStepsUpdate::Replace(Vec::new()))
        );
        assert_eq!(
            extract_plan_steps_update("update_plan", Some(&json!({ "plan": [] }))),
            Some(PlanStepsUpdate::Replace(Vec::new()))
        );

        // Secret redaction + BiDi stripping + whitespace collapse + 80 UTF-8 byte cap (multibyte safe) + 20-step cap
        let mut many = Vec::new();
        many.push(json!({
            "title": "\u{202E}Rotate\n  sk-proj-1234567890abcdef token",
            "status": "active"
        }));
        many.push(json!({
            "title": "Ş🚀".repeat(30), // 30 * (2 + 4) = 180 UTF-8 bytes
            "status": "pending"
        }));
        for i in 2..28 {
            many.push(json!({ "title": format!("Step number {i}"), "status": "pending" }));
        }
        let Some(PlanStepsUpdate::Replace(capped)) =
            extract_plan_steps_update("update_steps", Some(&json!({ "steps": many })))
        else {
            panic!("expected Replace");
        };
        assert_eq!(capped.len(), MAX_PLAN_STEPS);
        assert!(!capped[0].label.contains('\u{202E}'));
        assert!(!capped[0].label.contains('\n'));
        assert!(!capped[0].label.contains("sk-proj-1234567890abcdef"));
        assert!(capped[0].label.contains("[REDACTED]"));
        assert!(capped[1].label.len() <= MAX_PLAN_STEP_BYTES);
        assert!(capped[1].label.ends_with('…'));

        // Unrelated tools return None
        assert_eq!(
            extract_plan_steps_update("Bash", Some(&json!({ "steps": [{ "title": "x", "status": "done" }] }))),
            None
        );
    }

    #[test]
    fn extract_plan_steps_deduplicates_explicit_fallback_redacted_and_max_byte_ids() {
        let long_mb_id = "ş".repeat(32); // exactly 64 UTF-8 bytes
        let args = json!({
            "todos": [
                { "id": "dup", "content": "First dup", "status": "done" },
                { "id": "dup", "content": "Second dup", "status": "active" },
                { "id": "step-4", "content": "Explicit step-4 before fallback", "status": "pending" },
                { "content": "Fallback would collide with step-4", "status": "pending" },
                { "id": "sk-proj-1111111111111111", "content": "Redacted id 1", "status": "pending" },
                { "id": "sk-proj-2222222222222222", "content": "Redacted id 2", "status": "pending" },
                { "id": long_mb_id, "content": "Long multibyte 1", "status": "pending" },
                { "id": long_mb_id, "content": "Long multibyte 2", "status": "pending" }
            ]
        });
        let Some(PlanStepsUpdate::Replace(steps)) =
            extract_plan_steps_update("TodoWrite", Some(&args))
        else {
            panic!("expected Replace");
        };
        assert_eq!(steps.len(), 8);
        assert_eq!(steps[0].id, "dup");
        assert_eq!(steps[1].id, "dup-2");
        assert_eq!(steps[2].id, "step-4");
        assert_eq!(steps[3].id, "step-4-2");
        assert_eq!(steps[4].id, "[REDACTED]");
        assert_eq!(steps[5].id, "[REDACTED]-2");
        assert_ne!(steps[6].id, steps[7].id);

        let unique: HashSet<&str> = steps.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(unique.len(), steps.len(), "all RunNode IDs must be unique: {steps:?}");
        for s in &steps {
            assert!(
                s.id.len() <= MAX_PLAN_STEP_ID_BYTES,
                "ID '{}' exceeded {} UTF-8 bytes ({})",
                s.id,
                MAX_PLAN_STEP_ID_BYTES,
                s.id.len()
            );
        }
    }

    #[test]
    fn redact_file_preview_secrets_covers_kv_tokens_bidi_and_data_uris() {
        let b64_large = "A".repeat(300);
        let sample = format!(
            concat!(
                "{{\n",
                "  \"api_key\": \"super-secret-value-1\",\n",
                "  \"password\": null,\n",
                "  \"token\": true,\n",
                "  \"auth_token\": \"[REDACTED]\",\n",
                "  \"client_secret\": \"cs-xyz-987654\"\n",
                "}}\n",
                "passwd: my-yaml-password\n",
                "refresh_token: false\n",
                "stripe_sk: sk_live_1234567890abcdef1234\n",
                "stripe_rk: rk_live_1234567890abcdef1234\n",
                "aws_sts: ASIAIOSFODNN7EXAMPLE\n",
                "gh_s: ghs_1234567890abcdefghij1234567890ab\n",
                "gh_u: ghu_1234567890abcdefghij1234567890ab\n",
                "gh_r: ghr_1234567890abcdefghij1234567890ab\n",
                "sendgrid: SG.abcdefghijklmnop.qrstuvwxyz123456\n",
                "hf: hf_abcdefghijklmnopqrstuvwxyz1234\n",
                "bidi_split: sk_live_\u{202E}1234567890abcdef1234\n",
                "bidi: hello\u{202E}world\n",
                "<img src=\"data:image/png;base64,{}\">\n",
            ),
            b64_large
        );

        let stripped = redact_file_preview_secrets(&sample, true);
        assert!(stripped.contains("\"api_key\": \"[REDACTED]\""));
        assert!(stripped.contains("\"password\": null"));
        assert!(stripped.contains("\"token\": true"));
        assert!(stripped.contains("\"auth_token\": \"[REDACTED]\""));
        assert!(stripped.contains("\"client_secret\": \"[REDACTED]\""));
        assert!(stripped.contains("passwd: [REDACTED]"));
        assert!(stripped.contains("refresh_token: false"));
        assert!(!stripped.contains("super-secret-value-1"));
        assert!(!stripped.contains("cs-xyz-987654"));
        assert!(!stripped.contains("my-yaml-password"));
        assert!(!stripped.contains("sk_live_"));
        assert!(!stripped.contains("rk_live_"));
        assert!(!stripped.contains("ASIAIOSFODNN7EXAMPLE"));
        assert!(!stripped.contains("ghs_"));
        assert!(!stripped.contains("ghu_"));
        assert!(!stripped.contains("ghr_"));
        assert!(!stripped.contains("SG."));
        assert!(!stripped.contains("hf_"));
        assert!(!stripped.contains('\u{202E}'));
        assert!(stripped.contains("bidi: helloworld"));
        assert!(stripped.contains("[base64 data URI omitted]"));
        assert!(!stripped.contains(&b64_large));

        // HTML mode: keep embedded base64 data URIs while still redacting secrets & BiDi
        let html = redact_file_preview_secrets(&sample, false);
        assert!(html.contains(&b64_large));
        assert!(!html.contains("[base64 data URI omitted]"));
        assert!(!html.contains("sk_live_"));
        assert!(!html.contains('\u{202E}'));
    }

    #[test]
    fn scratch_artifact_and_plan_file_path_detection() {
        // Scratch artifacts
        assert!(is_scratch_artifact_path(
            "/Users/dev/.gemini/antigravity/brain/550e8400/scratch/plan.md"
        ));
        assert!(is_scratch_artifact_path(
            "/Users/dev/.gemini/antigravity-cli/brain/abc-123/scratch/implementation_plan.md"
        ));
        assert!(is_scratch_artifact_path(
            r"C:\Users\dev\.gemini\antigravity-ide\brain\id\scratch\foo-plan.md"
        ));
        assert!(!is_scratch_artifact_path(
            "/Users/dev/.gemini/antigravity/brain/550e8400/implementation_plan.md"
        ));
        assert!(!is_scratch_artifact_path("docs/superpowers/plans/2026-12-13-ux-plan.md"));

        // Scratch artifact or relative /scratch/ path is NEVER a plan file
        assert!(!is_plan_file_path(
            "/Users/dev/.gemini/antigravity-cli/brain/abc/scratch/implementation_plan.md"
        ));
        assert!(!is_plan_file_path(
            "/Users/dev/.gemini/antigravity/brain/abc/scratch/2026-12-13-ux-plan.md"
        ));
        assert!(!is_plan_file_path("scratch/foo-plan.md"));
        assert!(!is_plan_file_path("scratch/implementation_plan.md"));

        // Plan files
        assert!(is_plan_file_path("/Users/dev/.claude/plans/my-plan.md"));
        assert!(is_plan_file_path(
            "docs/superpowers/plans/2026-12-13-cross-agent-mobile-ux-polish-plan.md"
        ));
        assert!(is_plan_file_path("docs/plans/v2-rollout.md"));
        assert!(is_plan_file_path("/repo/plans/release.markdown"));
        assert!(is_plan_file_path("notes/feature-plan.md"));
        assert!(is_plan_file_path("notes/feature_plan.md"));
        assert!(is_plan_file_path("notes/auth-spec.md"));
        assert!(is_plan_file_path("notes/auth_spec.md"));
        assert!(is_plan_file_path(
            "/Users/dev/.gemini/antigravity/brain/550e8400/implementation_plan.md"
        ));

        // Non-plan files
        assert!(!is_plan_file_path("README.md"));
        assert!(!is_plan_file_path("src/engine.rs"));
        assert!(!is_plan_file_path("docs/plans/script.sh"));
    }

    #[test]
    fn outcome_detail_normalizes_links_truncation_markers_redacts_and_preserves_head_tail() {
        let sample = "Proje belleği eklendi:\n- [AGENTS.md](file:///Users/alice/repo/AGENTS.md)\n- [xss](javascript:alert(1))\n- [docs](https://example.com/guide)\n\n<truncated 179 bytes>\n\nStripe: sk_live_1234567890abcdef1234\napi_key: \"super-secret-val\"\nBiDi: \u{202E}ok\n\nBu commit'i push edeyim mi?";
        let detail = summarize_outcome_detail(sample).unwrap();
        assert!(detail.contains("`AGENTS.md`"));
        assert!(!detail.contains("/Users/alice"));
        assert!(detail.contains("- xss"));
        assert!(!detail.contains("javascript:"));
        assert!(detail.contains("[docs](https://example.com/guide)"));
        assert!(!detail.contains("<truncated 179 bytes>"));
        assert!(detail.contains('…'));
        assert!(!detail.contains("sk_live_"));
        assert!(!detail.contains("super-secret-val"));
        assert!(!detail.contains('\u{202E}'));
        assert!(detail.contains("Bu commit'i push edeyim mi?"));

        // Long 3,500-char Turkish reply preserves BOTH opening line AND closing question within 2000 chars & 2400 UTF-8 bytes
        let mut long_tr = String::from("Proje belleği repo köküne eklendi (37b89a6):\n");
        for i in 0..80 {
            long_tr.push_str(&format!(
                "- Madde {i}: Türkçe içerik güncellemesi yapıldı ve doğrulandı.\n"
            ));
        }
        long_tr.push_str("\nBu commit'i origin/main'e push edeyim mi?");
        assert!(long_tr.len() > 3500);
        let bounded = summarize_outcome_detail(&long_tr).unwrap();
        assert!(bounded.chars().count() <= MAX_OUTCOME_DETAIL_CHARS);
        assert!(bounded.len() <= MAX_OUTCOME_DETAIL_BYTES);
        assert!(bounded.starts_with("Proje belleği repo köküne eklendi (37b89a6):"));
        assert!(bounded.contains("\n…\n"));
        assert!(bounded.ends_with("Bu commit'i origin/main'e push edeyim mi?"));

        // Single-line summarize_outcome strips Markdown noise while preserving snake_case and redacting secrets
        let preview = summarize_outcome(
            "### **Summary**\n- Updated [AGENTS.md](file:///Users/alice/AGENTS.md) and `last_outcome_detail`\n- sk_live_1234567890abcdef1234 \u{202E}ok",
        )
        .unwrap();
        assert!(!preview.contains("###"));
        assert!(!preview.contains("**"));
        assert!(!preview.contains("file:///"));
        assert!(!preview.contains("sk_live_"));
        assert!(!preview.contains('\u{202E}'));
        assert!(preview.contains("Summary"));
        assert!(preview.contains("AGENTS.md"));
        assert!(preview.contains("last_outcome_detail"));
    }

    #[test]
    fn mcp_tool_target_extracts_server_and_tool_name() {
        let mcp = serde_json::json!({
            "ServerName": "penpot",
            "ToolName": "execute_code",
            "Arguments": {"code": "console.log(1)"}
        });
        assert_eq!(
            summarize_tool_target("call_mcp_tool", Some(&mcp), None).as_deref(),
            Some("penpot/execute_code")
        );
        let res = serde_json::json!({
            "ServerName": "stitch",
            "Uri": "stitch://projects/123"
        });
        assert_eq!(
            summarize_tool_target("read_resource", Some(&res), None).as_deref(),
            Some("stitch · stitch://projects/123")
        );
    }

    #[test]
    fn kept_texts_cut_pastes_first_and_never_keep_secrets() {
        let paste = format!("log start\n{}\nlog end", "noise ".repeat(5_000));
        let raw = format!(
            "Why does this fail?\n<pasted_content id=\"4\">\n{paste}\n</pasted_content id=\"4\">\n\n\n\n\
             token: abcdef123456 and postgres://u:pw@h/db\nAnswer in Turkish."
        );
        let kept = kept_prompt_text(&raw).unwrap();
        assert!(kept.starts_with("Why does this fail?\n") && kept.ends_with("Answer in Turkish."), "{kept}");
        assert!(kept.contains("log start") && kept.contains("log end"), "{kept}");
        assert!(kept.contains("characters left out") && kept.chars().count() < 1_000, "{kept}");
        assert!(!kept.contains("abcdef123456") && !kept.contains(":pw@"), "{kept}");
        assert!(!kept.contains("\n\n\n"), "{kept}");

        let answer = kept_answer_text(&format!("Intro {}Next: push.", "x ".repeat(20_000))).unwrap();
        assert!(answer.starts_with("Intro") && answer.ends_with("Next: push."));
        assert!(answer.chars().count() < MAX_KEPT_ANSWER_CHARS + 60);
        assert_eq!(kept_prompt_text(" \n "), None);

        // A second cut counts what the first one removed.
        let twice = cut_middle(&kept_prompt_text(&"y".repeat(50_000)).unwrap(), 2_000, 60);
        assert!(twice.contains("[… 48000 characters left out …]"), "{twice}");
        // A block that is cut keeps both tags, so the user's words stay outside of it.
        for (before, after) in [(1_500, 300), (900, 200), (600, 500), (400, 900), (100, 100)] {
            let (open, close) = ("<pasted_content id=\"4\">", "</pasted_content id=\"4\">");
            let text = format!(
                "{}\n{open}\n{}\n</pasted_content>\n{close}\n{}",
                "u".repeat(before),
                "log ".repeat(200),
                "w".repeat(after)
            );
            let cut = cut_middle(&text, 1_200, 60);
            assert_eq!(cut.matches(open).count(), cut.matches(close).count(), "{cut}");
            for block in paste_blocks(&cut) {
                assert!(!cut[block.open.end..block.close.start].contains(['u', 'w']), "{cut}");
            }
            let outside = cut.rsplit(close).next().unwrap();
            assert!(!outside.contains("log"), "{cut}");
            assert_eq!(cut_middle(&cut, 1_200, 60), cut);
        }
        // Cut again at the same length, wherever spaces were trimmed, the count stays right.
        for pad in 0..60 {
            let text = format!("{}{}", "ab cd\n\n  ".repeat(400), "z ".repeat(pad));
            let once = cut_middle(&text, 1_200, 60);
            assert_eq!(cut_middle(&once, 1_200, 60), once);
            let shorter = cut_middle(&once, 700, 60);
            let count: usize = shorter.split("[… ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
            assert!(count.abs_diff(text.chars().count() - 700) < 20, "{count}: {shorter}");
            assert_eq!(shorter.matches('…').count(), 2, "{shorter}");
        }
    }

    #[test]
    fn the_whole_prompt_is_found_by_its_own_preview() {
        let payload = serde_json::json!({
            "message": "another field",
            "tool_info": {"user_prompt": "Fix the bug\n\nin the list"},
        });
        assert_eq!(
            envelope_prompt_text(&payload, "Fix the bug in the list"),
            Some("Fix the bug\n\nin the list")
        );
        assert_eq!(envelope_prompt_text(&payload, "something else"), None);
    }

    #[test]
    fn redacts_what_opens_the_cloud_sessions() {
        let secret = "O1RgcY9rtFpvK6Z8iMVX4CktXsWG2eUMS2ts1mjYju0";
        for text in [
            format!("HERDALL_CLOUD_LINK=hcl1.{secret}.YUWOdIjI3Ci8vxtCHr_jG_kuALZOCEfqeRSLjvcggLs claude"),
            format!("the code is hcl1.{secret}"),
            format!("herdall cloud add \"herdall://cloud?v=1&k={secret}&r=abc\""),
            format!("herdall cloud add herdall://cloud\\?v=1\\&k={secret}"),
            format!("herdall://cloud?k={secret}&v=1"),
        ] {
            let redacted = redact_secrets(&text);
            assert!(!redacted.contains(secret), "{redacted}");
            assert!(redacted.contains("[REDACTED]"), "{redacted}");
        }
        let harmless = "herdall://cloud?v=1 and hcl1.short stay";
        assert_eq!(redact_secrets(harmless), harmless);
    }
}
