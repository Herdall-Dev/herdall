//! What the user set on this computer and cloud machines have to know when they alert the phones:
//! which sessions are muted and whether alerts may name details.

use super::{http_client, Board, CloudHandle};
use crate::engine::SessionEngine;
use crate::protocol::{SessionSnapshot, StreamEvent};
use crate::relay::RelayHandle;
use std::collections::BTreeSet;
use std::time::Duration;
use tokio::sync::{broadcast, watch};
use tokio::time::Instant;
use tracing::{debug, warn};

/// The board forgets an entry that nobody renews for 60 days.
const RENEWAL: Duration = Duration::from_secs(24 * 60 * 60);
const RETRY: Duration = Duration::from_secs(60);

/// Read by `publish::DeviceItem`.
pub(super) fn item(muted: &BTreeSet<String>, hide_alert_details: bool) -> serde_json::Value {
    serde_json::json!({ "muted": muted, "hide_alert_details": hide_alert_details })
}

/// `computer_id` names this computer on the board. It must stay the same for as long as the computer
/// has the link: an entry under an old name would keep its mutes in force for 60 days.
pub async fn tell_machines(
    engine: SessionEngine,
    cloud: CloudHandle,
    relay: RelayHandle,
    computer_id: String,
    mut stop: watch::Receiver<bool>,
) {
    let http = match http_client() {
        Ok(http) => http,
        Err(e) => return warn!("cloud machines do not learn the settings from here: {e:#}"),
    };
    // Each computer with the link has an entry of its own.
    let id = format!("computer|{computer_id}");
    let mut events = engine.subscribe();
    let mut cloud_changed = cloud.subscribe();
    let mut loaded_changed = cloud.loaded_tx.subscribe();
    let mut relay_changed = relay.subscribe();
    let mut muted = BTreeSet::new();
    // The link whose sessions `muted` is about.
    let mut muted_on = None;
    let mut told = None;
    let mut next = Instant::now();
    while !*stop.borrow() {
        let cfg = cloud_changed.borrow_and_update().clone();
        let hide_details = relay_changed.borrow_and_update().push_privacy_mode;
        let loaded = loaded_changed
            .borrow_and_update()
            .clone()
            .filter(|link| cfg.as_ref().is_some_and(|c| c.show_here && c.link == *link));
        if muted_on != loaded {
            muted.clear();
            if loaded.is_some() {
                collect_mutes(&engine, &mut muted).await;
            }
            muted_on = loaded;
        }
        let wish = cfg.and_then(|cfg| {
            let entry = match (cfg.phone_has_link, cfg.show_here && muted_on.is_none()) {
                // This computer alerts its phones itself, so the machines need nothing from it.
                (false, _) => None,
                // An empty list would take the mutes back that were told before the last start.
                (true, true) => return None,
                (true, false) => Some(item(&muted, hide_details).to_string()),
            };
            Some((cfg.link, entry))
        });
        if let Some((link, entry)) = &wish {
            if told != wish || Instant::now() >= next {
                let sent = async {
                    let board = link.viewer()?;
                    let state = match entry {
                        Some(entry) => board.put_device(&http, &id, entry.as_bytes()).await?,
                        None => board.remove_device(&http, &id).await?,
                    };
                    match state {
                        Board::Open => Ok(()),
                        // Nobody else notices when the sessions are not shown here (`view.rs`).
                        Board::Closed => cloud.forget_closed(link),
                    }
                };
                let is_sent = sent.await.map_err(|e| debug!("cloud machines keep the old settings: {e:#}")).is_ok();
                told = wish.clone();
                next = Instant::now() + if is_sent { RENEWAL } else { RETRY };
            }
        }
        tokio::select! {
            _ = stop.changed() => {}
            res = cloud_changed.changed() => if res.is_err() { return },
            res = loaded_changed.changed() => if res.is_err() { return },
            res = relay_changed.changed() => if res.is_err() { return },
            _ = tokio::time::sleep_until(next), if wish.is_some() => {}
            event = events.recv() => match event {
                // Before the board is loaded, `collect_mutes` still comes.
                Ok(StreamEvent::SessionUpdated { session, .. }) if muted_on.is_some() => note_mute(*session, &mut muted),
                Ok(_) => {}
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    if muted_on.is_some() {
                        collect_mutes(&engine, &mut muted).await;
                    }
                }
                Err(broadcast::error::RecvError::Closed) => return,
            },
        }
    }
}

/// From the engine, because no event names a muted session that is not on the list. Local sessions
/// stay out: their keys are nothing for a cloud machine.
async fn collect_mutes(engine: &SessionEngine, muted: &mut BTreeSet<String>) {
    let now_ms = chrono::Utc::now().timestamp_millis();
    if let Ok((_, sessions)) = engine.list_sessions(true, now_ms).await {
        sessions.into_iter().for_each(|session| note_mute(session, muted));
    }
}

fn note_mute(session: SessionSnapshot, muted: &mut BTreeSet<String>) {
    if session.cloud.is_none() {
        return;
    }
    if session.muted {
        muted.insert(session.session_key);
    } else {
        muted.remove(&session.session_key);
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake_board::{session, until, FakeBoard};
    use super::super::{adopt_session, CloudConfig, ItemKind, SessionItem};
    use super::*;
    use crate::paths::HerdallPaths;
    use crate::protocol::SessionStatus;
    use crate::relay::RelayConfig;
    use crate::store::SqliteStore;

    struct Computer {
        engine: SessionEngine,
        cloud: CloudHandle,
        relay: RelayHandle,
        _dir: tempfile::TempDir,
        _stop: watch::Sender<bool>,
    }

    fn computer(cfg: CloudConfig) -> Computer {
        let dir = tempfile::TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(dir.path().join("d"));
        let engine = SessionEngine::start(SqliteStore::open_writer(&dir.path().join("c.db")).unwrap()).unwrap();
        let cloud = CloudHandle::new(paths.clone(), Some(cfg));
        let relay = RelayHandle::new(paths, RelayConfig::generate_new(false).unwrap());
        let (stop, stopped) = watch::channel(false);
        tokio::spawn(tell_machines(engine.clone(), cloud.clone(), relay.clone(), "fp".into(), stopped));
        Computer { engine, cloud, relay, _dir: dir, _stop: stop }
    }

    #[tokio::test]
    async fn mutes_are_told_once_the_board_is_loaded_and_under_one_name() {
        let board = FakeBoard::start().await;
        let cfg = CloudConfig { link: board.link.clone(), show_here: true, phone_has_link: true };
        let pc = computer(cfg.clone());
        let entry = || board.get(ItemKind::Device, "computer|fp").map(|e| e["muted"].clone());
        let now = chrono::Utc::now().timestamp_millis();
        // The old one has left the list, but it can go on any time.
        for (key, at_ms) in [("claude:old", now - 48 * 3_600_000), ("claude:new", now)] {
            let item = SessionItem { v: 1, session: Some(session(key, SessionStatus::Idle, at_ms)), url: None };
            pc.engine.set_cloud_session(adopt_session(item, now, now, true).unwrap(), now, now).await.unwrap();
        }
        let mute = |key: &str, is_muted| pc.engine.set_session_pref(key.into(), None, Some(is_muted), false, now);
        mute("claude:old", true).await.unwrap();

        // Nothing goes out before the board is loaded: an empty list would undo every mute.
        pc.relay.follow_alert_privacy(true);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(board.requests("").is_empty());
        pc.cloud.loaded_tx.send_replace(Some(board.link.clone()));
        until(|| entry() == Some(serde_json::json!(["claude:old"]))).await;

        // Another relay room changes nothing about the entry.
        pc.relay.rotate_room().unwrap();
        mute("claude:new", true).await.unwrap();
        until(|| entry() == Some(serde_json::json!(["claude:new", "claude:old"]))).await;
        mute("claude:new", false).await.unwrap();
        until(|| entry() == Some(serde_json::json!(["claude:old"]))).await;

        // The computer alerts itself again, so its wishes leave the board.
        pc.cloud.set(Some(CloudConfig { phone_has_link: false, ..cfg })).unwrap();
        until(|| entry().is_none()).await;
    }

    #[tokio::test]
    async fn a_link_that_was_removed_elsewhere_is_forgotten_without_a_list_here() {
        let board = FakeBoard::start().await;
        board.answer_with(Some(410));
        let link = board.link.clone();
        let pc = computer(CloudConfig { link, show_here: false, phone_has_link: true });
        until(|| pc.cloud.config().is_none()).await;
    }
}
