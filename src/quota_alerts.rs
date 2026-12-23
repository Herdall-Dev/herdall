//! Which account limits deserve a push, and what it says. Sending lives in `apns.rs`; the
//! once-per-reset-period memory is `SqliteStore::claim_quota_alert`.

use crate::protocol::{AgentKind, AgentQuota};
use crate::usage::{filter_quota_windows, LOW_QUOTA_REMAINING_PCT};
use chrono::TimeZone;

/// A quota observed longer ago than this never raises an alert.
pub const QUOTA_ALERT_MAX_AGE_MS: i64 = 10 * 60 * 1000;

const HOUR_MS: i64 = 60 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuotaAlert {
    pub agent: AgentKind,
    /// `5h` or `7d`.
    pub window_label: &'static str,
    pub remaining_pct: u8,
    pub resets_at_ms: Option<i64>,
    /// When the window's current reset period ends (estimated when the agent reports no reset).
    pub period_end_ms: i64,
    /// A moment inside the current period. Reported reset times drift (a 429 countdown is
    /// approximate), so periods are told apart by their middle, never by an exact reset time.
    pub period_marker_ms: i64,
}

/// Label, usual length and the furthest believable reset. A usage-limit error names its window by
/// the time left alone (under a day is `5h`, anything longer is `7d`), so a real reset can lie
/// beyond the usual length. Cutting it to that length would move the period along with the clock
/// and repeat the alert.
fn alert_window(label: &str) -> Option<(&'static str, i64, i64)> {
    match label {
        "5h" => Some(("5h", 5 * HOUR_MS, 24 * HOUR_MS)),
        "7d" => Some(("7d", 7 * 24 * HOUR_MS, 31 * 24 * HOUR_MS)),
        _ => None,
    }
}

/// Every fresh 5-hour or weekly window that is low or used up, grouped by agent with the lowest
/// window of an agent first. Spend windows never alert.
pub fn low_quota_alerts(quotas: &[AgentQuota], now_ms: i64) -> Vec<QuotaAlert> {
    let mut out: Vec<QuotaAlert> = quotas
        .iter()
        .filter(|q| now_ms.saturating_sub(q.updated_at_ms) <= QUOTA_ALERT_MAX_AGE_MS)
        .filter_map(|q| filter_quota_windows(q, now_ms))
        .flat_map(|q| {
            let agent = q.agent;
            q.windows.into_iter().filter_map(move |w| {
                let (window_label, length_ms, furthest_ms) = alert_window(&w.label)?;
                if w.remaining_pct > LOW_QUOTA_REMAINING_PCT
                    || w.resets_at_ms.is_some_and(|reset| reset <= now_ms)
                {
                    return None;
                }
                let period_end_ms = match w.resets_at_ms {
                    Some(reset) => reset.min(now_ms.saturating_add(furthest_ms)),
                    None => now_ms.saturating_add(length_ms),
                };
                Some(QuotaAlert {
                    agent,
                    window_label,
                    remaining_pct: w.remaining_pct,
                    resets_at_ms: w.resets_at_ms,
                    period_end_ms,
                    period_marker_ms: match w.resets_at_ms {
                        Some(_) => period_end_ms - length_ms / 2,
                        None => now_ms,
                    },
                })
            })
        })
        .collect();
    out.sort_by_key(|a| (a.agent, a.remaining_pct, a.window_label));
    out
}

impl QuotaAlert {
    pub fn title(&self, agent_name: &str) -> String {
        if self.remaining_pct == 0 {
            format!("{agent_name} hit its limit")
        } else {
            format!("{agent_name}: {}% left", self.remaining_pct)
        }
    }

    /// "5-hour limit. Resets at 16:40." in the host's time zone, with the weekday once the clock
    /// time alone could mean another day.
    pub fn body<Tz: TimeZone>(&self, now_ms: i64, tz: &Tz) -> String
    where
        Tz::Offset: std::fmt::Display,
    {
        let beyond_five_hours = self
            .resets_at_ms
            .is_some_and(|ms| ms - now_ms > 5 * HOUR_MS + HOUR_MS / 4);
        let window = if self.window_label == "5h" && beyond_five_hours {
            "Usage limit."
        } else if self.window_label == "5h" {
            "5-hour limit."
        } else {
            "Weekly limit."
        };
        let Some((reset_ms, reset)) = self
            .resets_at_ms
            .and_then(|ms| Some((ms, tz.timestamp_millis_opt(ms).single()?)))
        else {
            return window.to_string();
        };
        let format = if reset_ms - now_ms <= 12 * HOUR_MS {
            "at %H:%M"
        } else {
            "%a at %H:%M"
        };
        format!("{window} Resets {}.", reset.format(format))
    }

    /// Collapse-id and status suffix: `claude.5h`.
    pub fn id(&self) -> String {
        format!("{}.{}", self.agent.as_str(), self.window_label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::QuotaWindow;
    use chrono::{FixedOffset, Utc};

    // 2026-12-23 10:00:00 UTC, a Wednesday.
    const NOW: i64 = 1_798_020_000_000;

    fn quota(agent: AgentKind, windows: &[(&str, u8, Option<i64>)]) -> AgentQuota {
        AgentQuota {
            agent,
            windows: windows
                .iter()
                .map(|(label, pct, reset)| QuotaWindow {
                    label: label.to_string(),
                    remaining_pct: *pct,
                    resets_at_ms: *reset,
                    period: None,
                })
                .collect(),
            updated_at_ms: NOW,
        }
    }

    #[test]
    fn only_fresh_low_five_hour_and_weekly_windows_alert() {
        let soon = Some(NOW + HOUR_MS);
        let ids = |q: &AgentQuota| -> Vec<(String, u8)> {
            low_quota_alerts(std::slice::from_ref(q), NOW)
                .iter()
                .map(|a| (a.id(), a.remaining_pct))
                .collect()
        };
        assert!(ids(&quota(AgentKind::Claude, &[("5h", 26, soon), ("7d", 80, soon)])).is_empty());
        assert_eq!(
            ids(&quota(AgentKind::Claude, &[("5h", 25, soon), ("7d", 0, soon)])),
            vec![("claude.7d".to_string(), 0), ("claude.5h".to_string(), 25)]
        );
        // Spend windows, the unnamed 429 window and a window past its reset never alert.
        assert!(ids(&quota(
            AgentKind::Codex,
            &[("spend", 0, soon), ("quota", 0, None), ("5h", 3, Some(NOW - 1))]
        ))
        .is_empty());

        let mut stale = quota(AgentKind::Claude, &[("5h", 10, soon)]);
        stale.updated_at_ms = NOW - QUOTA_ALERT_MAX_AGE_MS;
        assert_eq!(ids(&stale).len(), 1);
        stale.updated_at_ms -= 1;
        assert!(ids(&stale).is_empty());
    }

    #[test]
    fn copy_names_the_window_and_the_local_reset_time() {
        let tz = FixedOffset::east_opt(3 * 3600).unwrap();
        let alert = |label: &str, pct: u8, reset: Option<i64>| {
            low_quota_alerts(&[quota(AgentKind::Claude, &[(label, pct, reset)])], NOW).remove(0)
        };
        // 13:40 UTC
        let five = alert("5h", 24, Some(NOW + 3 * HOUR_MS + 40 * 60_000));
        assert_eq!(five.title("Claude"), "Claude: 24% left");
        assert_eq!(five.body(NOW, &tz), "5-hour limit. Resets at 16:40.");
        assert_eq!(five.body(NOW, &Utc), "5-hour limit. Resets at 13:40.");

        let week = alert("7d", 0, Some(NOW + 48 * HOUR_MS));
        assert_eq!(week.title("Claude"), "Claude hit its limit");
        assert_eq!(week.body(NOW, &tz), "Weekly limit. Resets Fri at 13:00.");

        assert_eq!(alert("5h", 9, None).body(NOW, &tz), "5-hour limit.");
        // A daily limit known only from an error message is not a 5-hour one.
        let daily = alert("5h", 0, Some(NOW + 20 * HOUR_MS));
        assert_eq!(daily.body(NOW, &tz), "Usage limit. Resets Thu at 09:00.");
    }

    #[test]
    fn a_reset_beyond_the_usual_window_length_alerts_once() {
        let tmp = tempfile::TempDir::new().unwrap();
        let mut store =
            crate::store::SqliteStore::open_writer(&tmp.path().join("quota.db")).unwrap();
        // "Resets in 20h" becomes a `5h` window and "Resets in 480h" a `7d` one; the agent repeats
        // the error every hour until then.
        for (label, hours) in [("5h", 20), ("7d", 480)] {
            let reset = NOW + hours * HOUR_MS;
            let mut sent = 0;
            for hour in 0..hours {
                let now_ms = NOW + hour * HOUR_MS;
                let mut q = quota(AgentKind::Antigravity, &[(label, 0, Some(reset))]);
                q.updated_at_ms = now_ms;
                let a = low_quota_alerts(&[q], now_ms).remove(0);
                sent += usize::from(
                    store
                        .claim_quota_alert(
                            "antigravity",
                            label,
                            a.period_marker_ms,
                            a.period_end_ms,
                            now_ms,
                        )
                        .unwrap(),
                );
            }
            assert_eq!(sent, 1, "{label}");
        }
    }
}
