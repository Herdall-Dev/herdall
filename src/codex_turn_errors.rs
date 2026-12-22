//! Codex API-error turn endings (K3). `Stop` does not fire when a Codex turn ends on an API,
//! quota or rate-limit error. Codex 0.164+ sends a passive `PostModelRequest` with
//! `status: "failed"` for every failed attempt, but it writes the turn's final
//! `task_complete.error` to the rollout only after that hook returns, and it retries a retryable
//! error up to 6 times in the same turn without marking the last attempt (measured on Codex
//! 0.179.0). So the hook itself never ends the turn: the daemon schedules one bounded read of the
//! allowlisted rollout shortly after a failed attempt, and only the turn's `task_complete` with an
//! `error` ends it, as `stop_failure` through the one quota classifier.
//!
//! A later failed attempt replaces the pending read; a completed or cancelled `PostModelRequest`,
//! `UserPromptSubmit`, `Stop` and `Interrupt` cancel it; `SessionEnd` runs it at once (Codex has
//! already written `task_complete` by then) so the ending lands before the session ends.
//! `PreModelRequest` is not installed (Codex waits on it before every model request), so nothing
//! cancels the read when a retry starts: the next attempt's `PostModelRequest` comes only after
//! that retry's request finishes, often after `CHECK_DELAY`, so a superseded attempt may still
//! read once while Codex is retrying. That read is harmless only because the scan stops at the
//! turn's `task_started` and needs the turn's own `task_complete` with an `error` and the same
//! `turn_id`, which Codex writes only after the final attempt: keep both checks. The engine
//! applies the ending only while that turn is still the pending one (`SessionEngine`
//! `codex_model_request_applies`), so a race with the next prompt is harmless.

use crate::adapters::codex::{self, FailedModelRequest, ModelRequestCheck};
use crate::engine::SessionEngine;
use crate::protocol::{make_session_key, AgentKind, RawHookEnvelope, TurnEndHint};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tracing::{debug, warn};

/// How long after a failed `PostModelRequest` the daemon reads the rollout. Codex writes
/// `task_complete` ~50 ms after the hook returns. Its retries come about 1 s apart (a 429) or
/// several seconds apart (a 500), so a superseded attempt's read can still run mid-retry; it
/// finds no `task_complete` for the turn and ends nothing.
pub const CHECK_DELAY: Duration = Duration::from_millis(1_500);

/// The most sessions with a pending read at once; a burst past it skips the read (those turns
/// end through the stale sweep, as before K3).
const MAX_PENDING: usize = 1_024;

/// What the UDS handler does after `CodexTurnErrorWatch::observe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchAction {
    /// Spawn `run_scheduled_check` for this pending read.
    Schedule { session_key: String, generation: u64 },
    /// The session is ending with a read still pending: run it now, before ingesting the
    /// `SessionEnd`.
    CheckNow(FailedModelRequest),
    None,
}

/// The daemon's pending rollout reads, one per Codex session (`session_key -> (generation,
/// request)`). Every arm takes a new generation, so a scheduled read that wakes up to a newer
/// generation, or to none, does nothing.
#[derive(Debug, Default)]
pub struct CodexTurnErrorWatch {
    pending: Mutex<HashMap<String, (u64, FailedModelRequest)>>,
    next_generation: AtomicU64,
}

impl CodexTurnErrorWatch {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, (u64, FailedModelRequest)>> {
        self.pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Updates the pending reads for one incoming hook envelope (Codex only).
    pub fn observe(&self, envelope: &RawHookEnvelope) -> WatchAction {
        if envelope.agent != AgentKind::Codex {
            return WatchAction::None;
        }
        match codex::model_request_check(envelope) {
            ModelRequestCheck::Arm(request) => {
                let session_key = make_session_key(AgentKind::Codex, &request.session_id);
                if request.transcript_path.is_none() {
                    self.lock().remove(&session_key);
                    return WatchAction::None;
                }
                let mut pending = self.lock();
                if pending.len() >= MAX_PENDING && !pending.contains_key(&session_key) {
                    return WatchAction::None;
                }
                let generation = self.next_generation.fetch_add(1, Ordering::Relaxed) + 1;
                pending.insert(session_key.clone(), (generation, request));
                WatchAction::Schedule {
                    session_key,
                    generation,
                }
            }
            ModelRequestCheck::Clear {
                session_id,
                session_end,
            } => {
                let removed = self
                    .lock()
                    .remove(&make_session_key(AgentKind::Codex, &session_id));
                match removed {
                    Some((_, request)) if session_end => WatchAction::CheckNow(request),
                    _ => WatchAction::None,
                }
            }
            ModelRequestCheck::None => WatchAction::None,
        }
    }

    fn current(&self, session_key: &str, generation: u64) -> Option<FailedModelRequest> {
        self.lock()
            .get(session_key)
            .filter(|(g, _)| *g == generation)
            .map(|(_, request)| request.clone())
    }

    /// Removes the pending read if it is still `generation`; false when a newer attempt or a
    /// cancelling hook got there first.
    fn finish(&self, session_key: &str, generation: u64) -> bool {
        let mut pending = self.lock();
        if pending.get(session_key).is_some_and(|(g, _)| *g == generation) {
            pending.remove(session_key);
            true
        } else {
            false
        }
    }

    #[cfg(test)]
    fn pending_len(&self) -> usize {
        self.lock().len()
    }
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// The one bounded rollout read for `request`, off the async runtime.
async fn read_turn_error(home: &Path, request: &FailedModelRequest) -> Option<TurnEndHint> {
    let path = request.transcript_path.clone()?;
    let home = home.to_path_buf();
    let turn_id = request.turn_id.clone();
    match tokio::task::spawn_blocking(move || {
        crate::usage::scan_codex_rollout_turn_error(&path, &home, &turn_id)
    })
    .await
    {
        Ok(hint) => hint,
        Err(e) => {
            warn!("codex rollout check failed: {e}");
            None
        }
    }
}

async fn ingest_ending(engine: &SessionEngine, request: &FailedModelRequest, hint: TurnEndHint) {
    debug!("codex turn {} ended on an API error", request.turn_id);
    let envelope = codex::model_request_turn_end_envelope(request, hint, now_ms());
    if let Err(e) = engine.ingest(envelope).await {
        warn!("failed to enqueue the codex error ending: {e}");
    }
}

/// Waits `delay`, then reads the rollout once if this read is still the session's pending one,
/// and ingests a `stop_failure` ending when the turn's `task_complete` carries an error.
pub async fn run_scheduled_check(
    watch: Arc<CodexTurnErrorWatch>,
    engine: SessionEngine,
    home: PathBuf,
    session_key: String,
    generation: u64,
    delay: Duration,
) {
    tokio::time::sleep(delay).await;
    let Some(request) = watch.current(&session_key, generation) else {
        return;
    };
    let hint = read_turn_error(&home, &request).await;
    if !watch.finish(&session_key, generation) {
        return;
    }
    if let Some(hint) = hint {
        ingest_ending(&engine, &request, hint).await;
    }
}

/// The pending read of a session that is ending, run at once so its ending is ingested before the
/// `SessionEnd`.
pub async fn check_now(engine: &SessionEngine, home: &Path, request: FailedModelRequest) {
    if let Some(hint) = read_turn_error(home, &request).await {
        ingest_ending(engine, &request, hint).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{EnvHints, SessionStatus};
    use crate::store::SqliteStore;
    use serde_json::{json, Value};
    use std::fs;
    use tempfile::TempDir;

    const SID: &str = "01a29337-28df-7c92-a53a-39c0eb4a0fe0";
    const TURN: &str = "01a29337-28ef-7ea1-9252-0127710410d4";
    const USAGE_ROLLOUT: &str = include_str!("../tests/fixtures/codex_rollout_usage_limit_error.jsonl");

    fn env(event: &str, payload: Value) -> RawHookEnvelope {
        RawHookEnvelope {
            agent: AgentKind::Codex,
            event_hint: event.into(),
            received_at_ms: now_ms(),
            parent_pid: None,
            env_hints: EnvHints::default(),
            payload,
            usage_hint: None,
            outcome_detail: None,
            turn_end_hint: None,
            gate_lease: false,
        }
    }

    /// The spike 0.1 failed `PostModelRequest`, pointed at a rollout under `home`.
    fn failed_request(home: &Path, attempt: u64) -> (RawHookEnvelope, PathBuf) {
        let mut payload: Value =
            serde_json::from_str(include_str!("../tests/fixtures/codex_post_model_request_failed.json")).unwrap();
        let dir = home.join(".codex/sessions/2026/12/20");
        fs::create_dir_all(&dir).unwrap();
        let rollout = dir.join(format!("rollout-2026-12-20T14-29-55-{SID}.jsonl"));
        payload["transcript_path"] = json!(rollout.to_str().unwrap());
        payload["attempt_number"] = json!(attempt);
        (env("PostModelRequest", payload), rollout)
    }

    fn hook(event: &str) -> RawHookEnvelope {
        env(
            event,
            json!({"session_id": SID, "turn_id": TURN, "cwd": "/Users/dev/herdall-demo", "hook_event_name": event, "prompt": "hi 429", "permission_mode": "default"}),
        )
    }

    async fn start_engine(tmp: &TempDir) -> SessionEngine {
        SessionEngine::start(SqliteStore::open_writer(&tmp.path().join("h.db")).unwrap()).unwrap()
    }

    async fn status(engine: &SessionEngine) -> (SessionStatus, Option<String>, Option<String>) {
        let s = engine
            .get_session(make_session_key(AgentKind::Codex, SID))
            .await
            .unwrap()
            .unwrap();
        (s.status, s.last_termination_reason, s.last_error)
    }

    /// Runs what the UDS handler runs for one hook envelope, except that a scheduled read is
    /// returned instead of spawned, so the test decides when it wakes up.
    async fn deliver(
        watch: &Arc<CodexTurnErrorWatch>,
        engine: &SessionEngine,
        home: &Path,
        envelope: RawHookEnvelope,
    ) -> WatchAction {
        let action = watch.observe(&envelope);
        if let WatchAction::CheckNow(request) = &action {
            check_now(engine, home, request.clone()).await;
        }
        engine.ingest_and_wait(envelope).await.unwrap();
        action
    }

    /// The scheduled read of `action`, woken up now.
    async fn wake(watch: &Arc<CodexTurnErrorWatch>, engine: &SessionEngine, home: &Path, action: WatchAction) {
        let WatchAction::Schedule {
            session_key,
            generation,
        } = action
        else {
            panic!("expected a scheduled read, got {action:?}");
        };
        run_scheduled_check(
            watch.clone(),
            engine.clone(),
            home.to_path_buf(),
            session_key,
            generation,
            Duration::ZERO,
        )
        .await;
    }

    /// The usage-limit turn of spike 0.1 (one attempt, then `task_complete.error`): the failed
    /// request leaves the turn running, the read after it ends the turn once as a quota
    /// `stop_failure`, and a second read of the same rollout pushes nothing.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_failed_request_ends_the_turn_from_the_rollout_once() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let engine = start_engine(&tmp).await;
        let watch = Arc::new(CodexTurnErrorWatch::new());
        deliver(&watch, &engine, &home, hook("UserPromptSubmit")).await;
        let (failed, rollout) = failed_request(&home, 1);
        // At hook time the rollout has no task_complete yet.
        let before: String = USAGE_ROLLOUT.lines().take(5).map(|l| format!("{l}\n")).collect();
        fs::write(&rollout, before).unwrap();
        let action = deliver(&watch, &engine, &home, failed.clone()).await;
        assert_eq!(status(&engine).await.0, SessionStatus::Running);
        fs::write(&rollout, USAGE_ROLLOUT).unwrap();
        wake(&watch, &engine, &home, action).await;
        let (st, reason, error) = status(&engine).await;
        assert_eq!(st, SessionStatus::Error);
        assert_eq!(reason.as_deref(), Some("stop_failure"));
        let error = error.unwrap();
        assert!(error.starts_with("usage_limit_exceeded: You’ve hit your usage limit."), "{error}");
        assert!(crate::usage::is_quota_or_rate_limit_error(&error));
        assert_eq!(watch.pending_len(), 0);

        // The same ending again (a duplicate read) is dropped by the engine.
        let mut rx = engine.subscribe();
        let request = match codex::model_request_check(&failed) {
            ModelRequestCheck::Arm(r) => r,
            other => panic!("{other:?}"),
        };
        let hint = crate::usage::scan_codex_rollout_turn_error(rollout.to_str().unwrap(), &home, TURN).unwrap();
        let again = engine
            .ingest_and_wait(codex::model_request_turn_end_envelope(&request, hint, now_ms()))
            .await
            .unwrap();
        assert!(again.is_none());
        assert!(rx.try_recv().is_err());
        engine.shutdown_and_drain().await;
    }

    /// Retries (spike 0.1 429 rate limit: 6 failed attempts, then one `task_complete`): each
    /// failed attempt replaces the pending read, a superseded read never touches the rollout, and
    /// a read that finds no `task_complete` yet leaves the turn running.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_retried_request_never_ends_the_turn_before_the_final_attempt() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let engine = start_engine(&tmp).await;
        let watch = Arc::new(CodexTurnErrorWatch::new());
        deliver(&watch, &engine, &home, hook("UserPromptSubmit")).await;
        let (attempt1, rollout) = failed_request(&home, 1);
        let mid: String = USAGE_ROLLOUT.lines().take(5).map(|l| format!("{l}\n")).collect();
        fs::write(&rollout, &mid).unwrap();
        let a1 = deliver(&watch, &engine, &home, attempt1).await;
        let a2 = deliver(&watch, &engine, &home, failed_request(&home, 2).0).await;

        // Attempt 1's read wakes up to a newer generation and does nothing, even with an ending
        // on disk.
        fs::write(&rollout, USAGE_ROLLOUT).unwrap();
        wake(&watch, &engine, &home, a1).await;
        assert_eq!(watch.pending_len(), 1);
        assert_eq!(status(&engine).await.0, SessionStatus::Running);

        // Attempt 2's read finds no task_complete yet: Codex is still retrying.
        fs::write(&rollout, &mid).unwrap();
        wake(&watch, &engine, &home, a2).await;
        assert_eq!(watch.pending_len(), 0);
        assert_eq!(status(&engine).await.0, SessionStatus::Running);

        // The final attempt: its read finds the ending.
        let a6 = deliver(&watch, &engine, &home, failed_request(&home, 6).0).await;
        fs::write(&rollout, USAGE_ROLLOUT).unwrap();
        wake(&watch, &engine, &home, a6).await;
        assert_eq!(status(&engine).await.0, SessionStatus::Error);
        engine.shutdown_and_drain().await;
    }

    /// A successful retry, the next prompt, `Stop` and `Interrupt` cancel the pending read; a
    /// subagent's failed request never schedules one.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn later_hooks_cancel_the_pending_read() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let engine = start_engine(&tmp).await;
        let watch = Arc::new(CodexTurnErrorWatch::new());
        deliver(&watch, &engine, &home, hook("UserPromptSubmit")).await;
        let (failed, rollout) = failed_request(&home, 1);
        fs::write(&rollout, USAGE_ROLLOUT).unwrap();

        for cancel in ["UserPromptSubmit", "Stop", "Interrupt", "PreModelRequest"] {
            assert!(matches!(watch.observe(&failed), WatchAction::Schedule { .. }));
            assert_eq!(watch.observe(&hook(cancel)), WatchAction::None, "{cancel}");
            assert_eq!(watch.pending_len(), 0, "{cancel}");
        }
        let mut completed = failed.clone();
        completed.payload["status"] = json!("completed");
        completed.payload["error"] = Value::Null;
        assert!(matches!(watch.observe(&failed), WatchAction::Schedule { .. }));
        assert_eq!(watch.observe(&completed), WatchAction::None);
        assert_eq!(watch.pending_len(), 0);

        let mut subagent = failed.clone();
        subagent.payload["agent_id"] = json!("019a-sub");
        assert_eq!(watch.observe(&subagent), WatchAction::None);
        let mut other_thread = failed.clone();
        other_thread.payload["thread_id"] = json!("01a29337-ffff-7c92-a53a-39c0eb4a0fe0");
        assert_eq!(watch.observe(&other_thread), WatchAction::None);
        let mut no_path = failed.clone();
        no_path.payload["transcript_path"] = Value::Null;
        assert_eq!(watch.observe(&no_path), WatchAction::None);
        assert_eq!(watch.pending_len(), 0);

        // A cancelled read that wakes up anyway ends nothing, and the next prompt's turn stays
        // running even if an ending for the old turn arrives late.
        let pending = deliver(&watch, &engine, &home, failed.clone()).await;
        deliver(&watch, &engine, &home, hook("UserPromptSubmit")).await;
        wake(&watch, &engine, &home, pending).await;
        let request = match codex::model_request_check(&failed) {
            ModelRequestCheck::Arm(r) => r,
            other => panic!("{other:?}"),
        };
        let hint = crate::usage::scan_codex_rollout_turn_error(rollout.to_str().unwrap(), &home, TURN).unwrap();
        engine
            .ingest_and_wait(codex::model_request_turn_end_envelope(&request, hint, now_ms()))
            .await
            .unwrap();
        assert_eq!(status(&engine).await.0, SessionStatus::Running);
        engine.shutdown_and_drain().await;
    }

    /// `codex exec` ends the session right after the final failure: the pending read runs at
    /// `SessionEnd`, so the error lands before the session ends and is not lost, and a late
    /// scheduled read finds nothing left to do.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn session_end_runs_the_pending_read_first() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let engine = start_engine(&tmp).await;
        let watch = Arc::new(CodexTurnErrorWatch::new());
        deliver(&watch, &engine, &home, hook("UserPromptSubmit")).await;
        let (failed, rollout) = failed_request(&home, 1);
        fs::write(&rollout, USAGE_ROLLOUT).unwrap();
        let action = watch.observe(&failed);
        engine.ingest_and_wait(failed).await.unwrap();
        let mut end = hook("SessionEnd");
        end.payload = json!({"session_id": SID, "hook_event_name": "SessionEnd", "reason": "other", "cwd": "/Users/dev/herdall-demo"});
        let mut rx = engine.subscribe();
        deliver(&watch, &engine, &home, end).await;
        let (st, reason, error) = status(&engine).await;
        assert_eq!(st, SessionStatus::Ended);
        assert_eq!(reason.as_deref(), Some("other"));
        assert!(error.unwrap().starts_with("usage_limit_exceeded:"));
        let mut saw_error = false;
        while let Ok(ev) = rx.try_recv() {
            if let crate::protocol::StreamEvent::SessionUpdated { session, .. } = ev {
                saw_error |= session.status == SessionStatus::Error;
            }
        }
        assert!(saw_error, "the error ending is applied before SessionEnd");

        wake(&watch, &engine, &home, action).await;
        assert_eq!(status(&engine).await.0, SessionStatus::Ended);
        engine.shutdown_and_drain().await;
    }
}
