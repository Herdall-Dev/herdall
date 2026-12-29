pub mod cloud;
pub mod doctor;
pub mod replies;
pub mod status;
pub mod watch;

use crate::paths::HerdallPaths;
use crate::protocol::{SessionSnapshot, SessionStatus};
use anyhow::Result;
use chrono::Utc;
use std::time::Duration;

pub const DEFAULT_PORT: u16 = 7337;

pub fn resolve_port(paths: &HerdallPaths, explicit_port: Option<u16>) -> u16 {
    if let Some(p) = explicit_port {
        return p;
    }
    paths
        .read_runtime_meta()
        .map(|m| m.port)
        .unwrap_or(DEFAULT_PORT)
}

pub fn api_base(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

pub fn local_http_client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(5))
        .build()?)
}

pub fn local_sse_client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(3))
        .build()?)
}

pub fn format_ago(ts_ms: i64) -> String {
    let diff_sec = ((Utc::now().timestamp_millis() - ts_ms) / 1000).max(0);
    if diff_sec < 60 {
        format!("{diff_sec}s")
    } else if diff_sec < 3600 {
        format!("{}m", diff_sec / 60)
    } else if diff_sec < 86_400 {
        format!("{}h", diff_sec / 3600)
    } else {
        format!("{}d", diff_sec / 86_400)
    }
}

pub fn render_sessions_table(sessions: &[SessionSnapshot]) -> String {
    if sessions.is_empty() {
        return "No active agent sessions.\n".to_string();
    }
    let mut out = String::new();
    out.push_str(&format!(
        "{:<6} {:<12} {:<8} {:<18} {:<16} {:<6} {}\n",
        "STATE", "AGENT", "SURFACE", "PROJECT", "BRANCH", "AGO", "ACTIVITY"
    ));
    out.push_str(&"-".repeat(96));
    out.push('\n');

    for s in sessions {
        let branch = s.git_branch.as_deref().unwrap_or("-");
        let activity = if let Some(ref d) = s.digest {
            d.headline.clone()
        } else if let Some(ref w) = s.waiting {
            match (&w.tool_name, &w.target_summary, &w.message_preview) {
                (Some(tn), Some(tgt), _) => format!("wait({:?}): {tn} → {tgt}", w.reason),
                (_, _, Some(msg)) => format!("wait({:?}): {msg}", w.reason),
                _ => format!("waiting ({:?})", w.reason),
            }
        } else if let Some(tool) = s.active_tools.last() {
            match &tool.target_summary {
                Some(t) => format!("{} → {}", tool.name, t),
                None => tool.name.clone(),
            }
        } else if s.status == SessionStatus::Error {
            s.last_error
                .as_deref()
                .map(|e| format!("err: {e}"))
                .unwrap_or_else(|| "error".to_string())
        } else if let Some(ref outcome) = s.last_outcome_preview {
            if s.status == SessionStatus::Idle {
                outcome.clone()
            } else {
                s.last_tool_summary
                    .clone()
                    .unwrap_or_else(|| outcome.clone())
            }
        } else if let Some(ref tool) = s.last_tool_summary {
            tool.clone()
        } else if let Some(ref prompt) = s.last_prompt_preview {
            prompt.clone()
        } else {
            "-".to_string()
        };

        let mut suffixes = String::new();
        if s.active_tools.len() > 1 {
            suffixes.push_str(&format!(" [{} tools]", s.active_tools.len()));
        }
        let running_subs = s.running_subagents_count();
        if running_subs > 0 {
            suffixes.push_str(&format!(" [+{running_subs} sub]"));
        }

        out.push_str(&format!(
            "{:<6} {:<12} {:<8} {:<18} {:<16} {:<6} {}{}\n",
            s.display_badge(),
            s.agent.as_str(),
            s.surface.as_str(),
            crate::redact::truncate_utf8(&s.project_name, 18),
            crate::redact::truncate_utf8(branch, 16),
            format_ago(s.last_event_at_ms),
            crate::redact::truncate_utf8(&activity, 56),
            suffixes
        ));
    }
    out
}
