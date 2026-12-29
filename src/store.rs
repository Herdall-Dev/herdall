use crate::protocol::{CanonicalEvent, PairedDeviceInfo, ProcessIdentity, SessionPref, SessionSnapshot};
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::time::Duration;
use tracing::warn;

pub const SCHEMA_VERSION: i64 = 4;
pub const MAX_SESSION_EVENTS_LIMIT: usize = 200;
pub const MAX_GLOBAL_EVENTS_LIMIT: usize = 500;

const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS sessions (
    session_key TEXT PRIMARY KEY,
    agent TEXT NOT NULL,
    status TEXT NOT NULL,
    last_event_at_ms INTEGER NOT NULL,
    seq INTEGER NOT NULL,
    snapshot_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    seq INTEGER NOT NULL UNIQUE,
    session_key TEXT NOT NULL,
    agent TEXT NOT NULL,
    event_kind TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_events_session_id
    ON events(session_key, id DESC);

CREATE INDEX IF NOT EXISTS idx_events_created_at
    ON events(created_at_ms);

CREATE TABLE IF NOT EXISTS paired_devices (
    device_id TEXT PRIMARY KEY,
    device_name TEXT NOT NULL,
    platform TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    e2ee_key TEXT,
    created_at_ms INTEGER NOT NULL,
    last_seen_ms INTEGER NOT NULL,
    revoked_at_ms INTEGER
);

CREATE TABLE IF NOT EXISTS session_prefs (
    session_key TEXT PRIMARY KEY,
    pinned INTEGER NOT NULL DEFAULT 0,
    muted INTEGER NOT NULL DEFAULT 0,
    dismissed_at_ms INTEGER,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS device_push_tokens (
    device_id TEXT PRIMARY KEY,
    apns_env TEXT NOT NULL DEFAULT 'sandbox',
    alert_token TEXT,
    live_activity_token TEXT,
    live_activity_started_at_ms INTEGER,
    push_to_start_token TEXT,
    fcm_token TEXT,
    alert_grant TEXT,
    live_activity_grant TEXT,
    push_to_start_grant TEXT,
    fcm_grant TEXT,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS quota_alerts (
    agent TEXT NOT NULL,
    window_label TEXT NOT NULL,
    period_end_ms INTEGER NOT NULL,
    alerted_at_ms INTEGER NOT NULL,
    PRIMARY KEY (agent, window_label)
);

CREATE TABLE IF NOT EXISTS session_texts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_key TEXT NOT NULL,
    kind TEXT NOT NULL,
    body TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_session_texts_session
    ON session_texts(session_key, kind, id DESC);

CREATE INDEX IF NOT EXISTS idx_session_texts_created_at
    ON session_texts(created_at_ms);

CREATE TABLE IF NOT EXISTS session_processes (
    session_key TEXT PRIMARY KEY,
    pid INTEGER NOT NULL,
    start_time_usec INTEGER NOT NULL,
    codex_home TEXT
);
"#;

/// Events and the kept texts are deleted after this time.
pub const EVENT_TTL_MS: i64 = 7 * 86_400_000;

/// Newest texts of one kind kept per session. The first user message always stays as well.
pub const MAX_KEPT_PROMPTS: usize = 200;
const MAX_KEPT_INHERITED: usize = 200;
const MAX_KEPT_ANSWERS: usize = 10;

/// Redacted full-length texts for the handoff brief. They live only in this table: never on
/// `SessionSnapshot`, an event, a stream or a push.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionTextKind {
    /// A message the user wrote.
    Prompt,
    /// One message from the list in a brief that was pasted into this session
    /// (`UserWords::inherited`).
    Inherited,
    /// The agent's answer at the end of a turn.
    Answer,
}

impl SessionTextKind {
    fn as_str(self) -> &'static str {
        match self {
            SessionTextKind::Prompt => "prompt",
            SessionTextKind::Inherited => "inherited",
            SessionTextKind::Answer => "answer",
        }
    }

    fn keep(self) -> usize {
        match self {
            SessionTextKind::Prompt => MAX_KEPT_PROMPTS,
            SessionTextKind::Inherited => MAX_KEPT_INHERITED,
            SessionTextKind::Answer => MAX_KEPT_ANSWERS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionText {
    pub at_ms: i64,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevicePushTokens {
    pub device_id: String,
    pub apns_env: String,
    pub alert_token: Option<String>,
    pub live_activity_token: Option<String>,
    pub live_activity_started_at_ms: Option<i64>,
    pub push_to_start_token: Option<String>,
    #[serde(default)]
    pub fcm_token: Option<String>,
    #[serde(default)]
    pub alert_grant: Option<String>,
    #[serde(default)]
    pub live_activity_grant: Option<String>,
    #[serde(default)]
    pub push_to_start_grant: Option<String>,
    #[serde(default)]
    pub fcm_grant: Option<String>,
    pub updated_at_ms: i64,
}

/// Non-`Serialize` push dispatch target combining device tokens with platform & E2EE key
/// so `e2ee_key` can never be accidentally leaked into JSON status responses.
#[derive(Debug, Clone)]
pub struct ActivePushTarget {
    pub tokens: DevicePushTokens,
    pub platform: String,
    pub e2ee_key: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct PushTokenUpdate {
    pub apns_env: Option<String>,
    pub alert_token: Option<String>,
    pub live_activity_token: Option<String>,
    pub live_activity_started_at_ms: Option<i64>,
    pub push_to_start_token: Option<String>,
    pub clear_live_activity_token: bool,
    pub clear_push_to_start_token: bool,
    pub fcm_token: Option<String>,
    pub alert_grant: Option<String>,
    pub live_activity_grant: Option<String>,
    pub push_to_start_grant: Option<String>,
    pub fcm_grant: Option<String>,
}

fn ensure_column(tx: &rusqlite::Transaction<'_>, table: &str, col: &str, def: &str) -> Result<()> {
    let mut stmt = tx.prepare(&format!("PRAGMA table_info({table})"))?;
    let cols: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    drop(stmt);
    if !cols.iter().any(|c| c == col) {
        tx.execute(&format!("ALTER TABLE {table} ADD COLUMN {col} {def}"), [])?;
    }
    Ok(())
}

pub struct SqliteStore {
    conn: Connection,
}

impl SqliteStore {
    /// Opens (or creates with `0600` permissions) the writer SQLite WAL connection,
    /// sets `busy_timeout = 5000`, `user_version = 1`, and initializes the compact schema.
    pub fn open_writer(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).with_context(|| {
                    format!("failed to create DB parent dir {}", parent.display())
                })?;
            }
        }
        // Pre-create with 0600 so SQLite never exposes the DB file at default umask (0644).
        let _ = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .open(path)
            .with_context(|| format!("failed to pre-create DB file {}", path.display()))?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))
            .with_context(|| format!("failed to set 0600 permissions on {}", path.display()))?;

        let mut conn = Connection::open(path)
            .with_context(|| format!("failed to open SQLite writer at {}", path.display()))?;
        conn.busy_timeout(Duration::from_millis(5000))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let current_ver: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if current_ver > SCHEMA_VERSION {
            anyhow::bail!(
                "unsupported SQLite schema version {current_ver} (max supported: {SCHEMA_VERSION})"
            );
        }
        conn.execute_batch(SCHEMA_SQL)?;
        if current_ver < SCHEMA_VERSION {
            let tx = conn.transaction()?;
            ensure_column(&tx, "paired_devices", "e2ee_key", "TEXT")?;
            ensure_column(&tx, "device_push_tokens", "fcm_token", "TEXT")?;
            ensure_column(&tx, "device_push_tokens", "alert_grant", "TEXT")?;
            ensure_column(&tx, "device_push_tokens", "live_activity_grant", "TEXT")?;
            ensure_column(&tx, "device_push_tokens", "push_to_start_grant", "TEXT")?;
            ensure_column(&tx, "device_push_tokens", "fcm_grant", "TEXT")?;
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            tx.commit()?;
        }
        Ok(Self { conn })
    }

    /// Opens a separate read-only SQLite connection for REST queries (offloaded via `spawn_blocking`).
    pub fn open_reader(path: &Path) -> Result<Self> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .with_context(|| format!("failed to open SQLite reader at {}", path.display()))?;
        conn.busy_timeout(Duration::from_millis(5000))?;
        Ok(Self { conn })
    }

    /// Opens a short-lived read-write SQLite connection for admin/device operations (WAL + busy_timeout).
    pub fn open_rw(path: &Path) -> Result<Self> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
            .with_context(|| format!("failed to open SQLite rw at {}", path.display()))?;
        conn.busy_timeout(Duration::from_millis(5000))?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        Ok(Self { conn })
    }

    pub fn load_session_prefs(&self) -> Result<HashMap<String, SessionPref>> {
        let mut stmt = self.conn.prepare(
            "SELECT session_key, pinned, muted, dismissed_at_ms, updated_at_ms FROM session_prefs",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(SessionPref {
                session_key: row.get(0)?,
                pinned: row.get::<_, i64>(1)? != 0,
                muted: row.get::<_, i64>(2)? != 0,
                dismissed_at_ms: row.get(3)?,
                updated_at_ms: row.get(4)?,
            })
        })?;
        let mut out = HashMap::new();
        for item in rows {
            let pref = item?;
            out.insert(pref.session_key.clone(), pref);
        }
        Ok(out)
    }

    pub fn upsert_session_pref(&mut self, pref: &SessionPref) -> Result<()> {
        self.conn.execute(
            r#"
            INSERT INTO session_prefs (session_key, pinned, muted, dismissed_at_ms, updated_at_ms)
            VALUES (?1, ?2, ?3, ?4, ?5)
            ON CONFLICT(session_key) DO UPDATE SET
                pinned = excluded.pinned,
                muted = excluded.muted,
                dismissed_at_ms = excluded.dismissed_at_ms,
                updated_at_ms = excluded.updated_at_ms
            "#,
            params![
                pref.session_key,
                if pref.pinned { 1i64 } else { 0i64 },
                if pref.muted { 1i64 } else { 0i64 },
                pref.dismissed_at_ms,
                pref.updated_at_ms,
            ],
        )?;
        Ok(())
    }

    /// Atomically updates both `session_prefs` and `sessions` in a single SQLite transaction.
    pub fn apply_pref_and_snapshot_atomic(
        &mut self,
        pref: &SessionPref,
        snapshot: &SessionSnapshot,
    ) -> Result<()> {
        let snapshot_json = serde_json::to_string(snapshot)?;
        let tx = self.conn.transaction()?;
        tx.execute(
            r#"
            INSERT INTO session_prefs (session_key, pinned, muted, dismissed_at_ms, updated_at_ms)
            VALUES (?1, ?2, ?3, ?4, ?5)
            ON CONFLICT(session_key) DO UPDATE SET
                pinned = excluded.pinned,
                muted = excluded.muted,
                dismissed_at_ms = excluded.dismissed_at_ms,
                updated_at_ms = excluded.updated_at_ms
            "#,
            params![
                pref.session_key,
                if pref.pinned { 1i64 } else { 0i64 },
                if pref.muted { 1i64 } else { 0i64 },
                pref.dismissed_at_ms,
                pref.updated_at_ms,
            ],
        )?;
        tx.execute(
            r#"
            INSERT INTO sessions (session_key, agent, status, last_event_at_ms, seq, snapshot_json)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            ON CONFLICT(session_key) DO UPDATE SET
                agent = excluded.agent,
                status = excluded.status,
                last_event_at_ms = excluded.last_event_at_ms,
                seq = excluded.seq,
                snapshot_json = excluded.snapshot_json
            "#,
            params![
                snapshot.session_key,
                snapshot.agent.as_str(),
                snapshot.status.as_str(),
                snapshot.last_event_at_ms,
                snapshot.seq as i64,
                snapshot_json,
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn schema_version(&self) -> Result<i64> {
        let ver: i64 = self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?;
        Ok(ver)
    }

    pub fn insert_paired_device(
        &self,
        device_id: &str,
        device_name: &str,
        platform: &str,
        token_hash: &str,
        e2ee_key: Option<&str>,
        now_ms: i64,
    ) -> Result<()> {
        self.conn.execute(
            r#"
            INSERT INTO paired_devices (device_id, device_name, platform, token_hash, e2ee_key, created_at_ms, last_seen_ms, revoked_at_ms)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, NULL)
            "#,
            params![device_id, device_name, platform, token_hash, e2ee_key, now_ms],
        )?;
        Ok(())
    }

    /// Looks up a paired device's E2EE key and optional `revoked_at_ms`.
    /// Returns `Ok(None)` if the device does not exist, has no `e2ee_key`, or the DB is pre-v4.
    pub fn lookup_device_e2ee_key(
        &self,
        device_id: &str,
    ) -> Result<Option<(String, Option<i64>)>> {
        if self.schema_version()? < 4 {
            return Ok(None);
        }
        let row = self
            .conn
            .query_row(
                "SELECT e2ee_key, revoked_at_ms FROM paired_devices WHERE device_id = ?1",
                params![device_id],
                |row| Ok((row.get::<_, Option<String>>(0)?, row.get::<_, Option<i64>>(1)?)),
            )
            .optional()?;
        Ok(row.and_then(|(k, rev)| k.map(|key| (key, rev))))
    }

    pub fn list_paired_devices(&self) -> Result<Vec<PairedDeviceInfo>> {
        let mut stmt = self.conn.prepare(
            "SELECT device_id, device_name, platform, created_at_ms, last_seen_ms, revoked_at_ms FROM paired_devices ORDER BY created_at_ms DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(PairedDeviceInfo {
                device_id: row.get(0)?,
                device_name: row.get(1)?,
                platform: row.get(2)?,
                created_at_ms: row.get(3)?,
                last_seen_ms: row.get(4)?,
                revoked_at_ms: row.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn lookup_active_device_by_hash(&self, token_hash: &str) -> Result<Option<PairedDeviceInfo>> {
        let row = self
            .conn
            .query_row(
                "SELECT device_id, device_name, platform, created_at_ms, last_seen_ms, revoked_at_ms FROM paired_devices WHERE token_hash = ?1 AND revoked_at_ms IS NULL",
                params![token_hash],
                |row| {
                    Ok(PairedDeviceInfo {
                        device_id: row.get(0)?,
                        device_name: row.get(1)?,
                        platform: row.get(2)?,
                        created_at_ms: row.get(3)?,
                        last_seen_ms: row.get(4)?,
                        revoked_at_ms: row.get(5)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn touch_device_last_seen(&self, device_id: &str, now_ms: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE paired_devices SET last_seen_ms = ?2 WHERE device_id = ?1 AND revoked_at_ms IS NULL",
            params![device_id, now_ms],
        )?;
        Ok(())
    }

    /// Forgets a device completely. A paired one is revoked instead, so its token stays refused.
    pub fn delete_device(&self, device_id: &str) -> Result<()> {
        for table in ["device_push_tokens", "paired_devices"] {
            self.conn
                .execute(&format!("DELETE FROM {table} WHERE device_id = ?1"), params![device_id])?;
        }
        Ok(())
    }

    pub fn revoke_device(&self, device_id: &str, now_ms: i64) -> Result<bool> {
        let n = self.conn.execute(
            "UPDATE paired_devices SET revoked_at_ms = ?2 WHERE device_id = ?1 AND revoked_at_ms IS NULL",
            params![device_id, now_ms],
        )?;
        let _ = self.conn.execute(
            "DELETE FROM device_push_tokens WHERE device_id = ?1",
            params![device_id],
        );
        Ok(n > 0)
    }

    pub fn get_device_push_tokens(&self, device_id: &str) -> Result<Option<DevicePushTokens>> {
        if self.schema_version()? < 4 {
            let row = self
                .conn
                .query_row(
                    "SELECT device_id, apns_env, alert_token, live_activity_token, live_activity_started_at_ms, push_to_start_token, updated_at_ms FROM device_push_tokens WHERE device_id = ?1",
                    params![device_id],
                    |row| {
                        Ok(DevicePushTokens {
                            device_id: row.get(0)?,
                            apns_env: row.get(1)?,
                            alert_token: row.get(2)?,
                            live_activity_token: row.get(3)?,
                            live_activity_started_at_ms: row.get(4)?,
                            push_to_start_token: row.get(5)?,
                            fcm_token: None,
                            alert_grant: None,
                            live_activity_grant: None,
                            push_to_start_grant: None,
                            fcm_grant: None,
                            updated_at_ms: row.get(6)?,
                        })
                    },
                )
                .optional()?;
            return Ok(row);
        }
        let row = self
            .conn
            .query_row(
                r#"
                SELECT device_id, apns_env, alert_token, live_activity_token,
                       live_activity_started_at_ms, push_to_start_token,
                       fcm_token, alert_grant, live_activity_grant,
                       push_to_start_grant, fcm_grant, updated_at_ms
                FROM device_push_tokens
                WHERE device_id = ?1
                "#,
                params![device_id],
                |row| {
                    Ok(DevicePushTokens {
                        device_id: row.get(0)?,
                        apns_env: row.get(1)?,
                        alert_token: row.get(2)?,
                        live_activity_token: row.get(3)?,
                        live_activity_started_at_ms: row.get(4)?,
                        push_to_start_token: row.get(5)?,
                        fcm_token: row.get(6)?,
                        alert_grant: row.get(7)?,
                        live_activity_grant: row.get(8)?,
                        push_to_start_grant: row.get(9)?,
                        fcm_grant: row.get(10)?,
                        updated_at_ms: row.get(11)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn upsert_device_push_tokens(
        &mut self,
        device_id: &str,
        update: &PushTokenUpdate,
        now_ms: i64,
    ) -> Result<DevicePushTokens> {
        let existing = self.get_device_push_tokens(device_id)?;
        let apns_env = update
            .apns_env
            .clone()
            .or_else(|| existing.as_ref().map(|e| e.apns_env.clone()))
            .unwrap_or_else(|| "sandbox".to_string());
        let apns_env_changed = existing
            .as_ref()
            .is_some_and(|e| e.apns_env != apns_env);

        let alert_token_rotated = update.alert_token.is_some()
            && existing.as_ref().and_then(|e| e.alert_token.as_deref())
                != update.alert_token.as_deref();
        let alert_token = update
            .alert_token
            .clone()
            .or_else(|| existing.as_ref().and_then(|e| e.alert_token.clone()));
        let alert_grant = if update.alert_grant.is_some() {
            update.alert_grant.clone()
        } else if alert_token_rotated || apns_env_changed {
            None
        } else {
            existing.as_ref().and_then(|e| e.alert_grant.clone())
        };

        let la_token_rotated = update.live_activity_token.is_some()
            && existing
                .as_ref()
                .and_then(|e| e.live_activity_token.as_deref())
                != update.live_activity_token.as_deref();
        let (live_activity_token, live_activity_started_at_ms, live_activity_grant) =
            if update.clear_live_activity_token {
                (None, None, None)
            } else if update.live_activity_token.is_some() {
                (
                    update.live_activity_token.clone(),
                    update.live_activity_started_at_ms.or(Some(now_ms)),
                    if update.live_activity_grant.is_some() {
                        update.live_activity_grant.clone()
                    } else if la_token_rotated || apns_env_changed {
                        None
                    } else {
                        existing
                            .as_ref()
                            .and_then(|e| e.live_activity_grant.clone())
                    },
                )
            } else {
                (
                    existing
                        .as_ref()
                        .and_then(|e| e.live_activity_token.clone()),
                    update.live_activity_started_at_ms.or_else(|| {
                        existing
                            .as_ref()
                            .and_then(|e| e.live_activity_started_at_ms)
                    }),
                    if update.live_activity_grant.is_some() {
                        update.live_activity_grant.clone()
                    } else if apns_env_changed {
                        None
                    } else {
                        existing
                            .as_ref()
                            .and_then(|e| e.live_activity_grant.clone())
                    },
                )
            };

        let pts_token_rotated = update.push_to_start_token.is_some()
            && existing
                .as_ref()
                .and_then(|e| e.push_to_start_token.as_deref())
                != update.push_to_start_token.as_deref();
        let (push_to_start_token, push_to_start_grant) = if update.clear_push_to_start_token {
            (None, None)
        } else {
            let tok = update
                .push_to_start_token
                .clone()
                .or_else(|| existing.as_ref().and_then(|e| e.push_to_start_token.clone()));
            let grant = if update.push_to_start_grant.is_some() {
                update.push_to_start_grant.clone()
            } else if pts_token_rotated || apns_env_changed {
                None
            } else {
                existing
                    .as_ref()
                    .and_then(|e| e.push_to_start_grant.clone())
            };
            (tok, grant)
        };

        let fcm_token_rotated = update.fcm_token.is_some()
            && existing.as_ref().and_then(|e| e.fcm_token.as_deref())
                != update.fcm_token.as_deref();
        let fcm_token = update
            .fcm_token
            .clone()
            .or_else(|| existing.as_ref().and_then(|e| e.fcm_token.clone()));
        let fcm_grant = if update.fcm_grant.is_some() {
            update.fcm_grant.clone()
        } else if fcm_token_rotated {
            None
        } else {
            existing.as_ref().and_then(|e| e.fcm_grant.clone())
        };

        self.conn.execute(
            r#"
            INSERT INTO device_push_tokens (
                device_id, apns_env, alert_token, live_activity_token,
                live_activity_started_at_ms, push_to_start_token,
                fcm_token, alert_grant, live_activity_grant,
                push_to_start_grant, fcm_grant, updated_at_ms
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
            ON CONFLICT(device_id) DO UPDATE SET
                apns_env = excluded.apns_env,
                alert_token = excluded.alert_token,
                live_activity_token = excluded.live_activity_token,
                live_activity_started_at_ms = excluded.live_activity_started_at_ms,
                push_to_start_token = excluded.push_to_start_token,
                fcm_token = excluded.fcm_token,
                alert_grant = excluded.alert_grant,
                live_activity_grant = excluded.live_activity_grant,
                push_to_start_grant = excluded.push_to_start_grant,
                fcm_grant = excluded.fcm_grant,
                updated_at_ms = excluded.updated_at_ms
            "#,
            params![
                device_id,
                apns_env,
                alert_token,
                live_activity_token,
                live_activity_started_at_ms,
                push_to_start_token,
                fcm_token,
                alert_grant,
                live_activity_grant,
                push_to_start_grant,
                fcm_grant,
                now_ms,
            ],
        )?;

        Ok(DevicePushTokens {
            device_id: device_id.to_string(),
            apns_env,
            alert_token,
            live_activity_token,
            live_activity_started_at_ms,
            push_to_start_token,
            fcm_token,
            alert_grant,
            live_activity_grant,
            push_to_start_grant,
            fcm_grant,
            updated_at_ms: now_ms,
        })
    }

    pub fn list_active_ios_push_tokens(&self) -> Result<Vec<DevicePushTokens>> {
        if self.schema_version()? < 4 {
            let mut stmt = self.conn.prepare(
                r#"
                SELECT t.device_id, t.apns_env, t.alert_token, t.live_activity_token,
                       t.live_activity_started_at_ms, t.push_to_start_token, t.updated_at_ms
                FROM device_push_tokens t
                INNER JOIN paired_devices d ON d.device_id = t.device_id
                WHERE d.revoked_at_ms IS NULL
                ORDER BY t.updated_at_ms DESC
                "#,
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(DevicePushTokens {
                    device_id: row.get(0)?,
                    apns_env: row.get(1)?,
                    alert_token: row.get(2)?,
                    live_activity_token: row.get(3)?,
                    live_activity_started_at_ms: row.get(4)?,
                    push_to_start_token: row.get(5)?,
                    fcm_token: None,
                    alert_grant: None,
                    live_activity_grant: None,
                    push_to_start_grant: None,
                    fcm_grant: None,
                    updated_at_ms: row.get(6)?,
                })
            })?;
            let mut out = Vec::new();
            for item in rows {
                out.push(item?);
            }
            return Ok(out);
        }

        let mut stmt = self.conn.prepare(
            r#"
            SELECT t.device_id, t.apns_env, t.alert_token, t.live_activity_token,
                   t.live_activity_started_at_ms, t.push_to_start_token,
                   t.fcm_token, t.alert_grant, t.live_activity_grant,
                   t.push_to_start_grant, t.fcm_grant, t.updated_at_ms
            FROM device_push_tokens t
            INNER JOIN paired_devices d ON d.device_id = t.device_id
            WHERE d.revoked_at_ms IS NULL
            ORDER BY t.updated_at_ms DESC
            "#,
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(DevicePushTokens {
                device_id: row.get(0)?,
                apns_env: row.get(1)?,
                alert_token: row.get(2)?,
                live_activity_token: row.get(3)?,
                live_activity_started_at_ms: row.get(4)?,
                push_to_start_token: row.get(5)?,
                fcm_token: row.get(6)?,
                alert_grant: row.get(7)?,
                live_activity_grant: row.get(8)?,
                push_to_start_grant: row.get(9)?,
                fcm_grant: row.get(10)?,
                updated_at_ms: row.get(11)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn list_active_push_targets(&self) -> Result<Vec<ActivePushTarget>> {
        if self.schema_version()? < 4 {
            let mut stmt = self.conn.prepare(
                r#"
                SELECT t.device_id, t.apns_env, t.alert_token, t.live_activity_token,
                       t.live_activity_started_at_ms, t.push_to_start_token, t.updated_at_ms,
                       d.platform
                FROM device_push_tokens t
                INNER JOIN paired_devices d ON d.device_id = t.device_id
                WHERE d.revoked_at_ms IS NULL
                ORDER BY t.updated_at_ms DESC
                "#,
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(ActivePushTarget {
                    tokens: DevicePushTokens {
                        device_id: row.get(0)?,
                        apns_env: row.get(1)?,
                        alert_token: row.get(2)?,
                        live_activity_token: row.get(3)?,
                        live_activity_started_at_ms: row.get(4)?,
                        push_to_start_token: row.get(5)?,
                        fcm_token: None,
                        alert_grant: None,
                        live_activity_grant: None,
                        push_to_start_grant: None,
                        fcm_grant: None,
                        updated_at_ms: row.get(6)?,
                    },
                    platform: row.get(7)?,
                    e2ee_key: None,
                })
            })?;
            let mut out = Vec::new();
            for item in rows {
                out.push(item?);
            }
            return Ok(out);
        }

        let mut stmt = self.conn.prepare(
            r#"
            SELECT t.device_id, t.apns_env, t.alert_token, t.live_activity_token,
                   t.live_activity_started_at_ms, t.push_to_start_token,
                   t.fcm_token, t.alert_grant, t.live_activity_grant,
                   t.push_to_start_grant, t.fcm_grant, t.updated_at_ms,
                   d.platform, d.e2ee_key
            FROM device_push_tokens t
            INNER JOIN paired_devices d ON d.device_id = t.device_id
            WHERE d.revoked_at_ms IS NULL
            ORDER BY t.updated_at_ms DESC
            "#,
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ActivePushTarget {
                tokens: DevicePushTokens {
                    device_id: row.get(0)?,
                    apns_env: row.get(1)?,
                    alert_token: row.get(2)?,
                    live_activity_token: row.get(3)?,
                    live_activity_started_at_ms: row.get(4)?,
                    push_to_start_token: row.get(5)?,
                    fcm_token: row.get(6)?,
                    alert_grant: row.get(7)?,
                    live_activity_grant: row.get(8)?,
                    push_to_start_grant: row.get(9)?,
                    fcm_grant: row.get(10)?,
                    updated_at_ms: row.get(11)?,
                },
                platform: row.get(12)?,
                e2ee_key: row.get(13)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn clear_device_push_token_field(
        &mut self,
        device_id: &str,
        field: &str,
        now_ms: i64,
    ) -> Result<()> {
        match field {
            "alert_token" => {
                self.conn.execute(
                    "UPDATE device_push_tokens SET alert_token = NULL, alert_grant = NULL, updated_at_ms = ?2 WHERE device_id = ?1",
                    params![device_id, now_ms],
                )?;
            }
            "live_activity_token" => {
                self.conn.execute(
                    "UPDATE device_push_tokens SET live_activity_token = NULL, live_activity_started_at_ms = NULL, live_activity_grant = NULL, updated_at_ms = ?2 WHERE device_id = ?1",
                    params![device_id, now_ms],
                )?;
            }
            "push_to_start_token" => {
                self.conn.execute(
                    "UPDATE device_push_tokens SET push_to_start_token = NULL, push_to_start_grant = NULL, updated_at_ms = ?2 WHERE device_id = ?1",
                    params![device_id, now_ms],
                )?;
            }
            "fcm_token" => {
                self.conn.execute(
                    "UPDATE device_push_tokens SET fcm_token = NULL, fcm_grant = NULL, updated_at_ms = ?2 WHERE device_id = ?1",
                    params![device_id, now_ms],
                )?;
            }
            other => anyhow::bail!("unknown push token field: {other}"),
        }
        Ok(())
    }

    pub fn clear_device_push_grant_field(
        &mut self,
        device_id: &str,
        field: &str,
        now_ms: i64,
    ) -> Result<()> {
        match field {
            "alert_grant" => {
                self.conn.execute(
                    "UPDATE device_push_tokens SET alert_grant = NULL, updated_at_ms = ?2 WHERE device_id = ?1",
                    params![device_id, now_ms],
                )?;
            }
            "live_activity_grant" => {
                self.conn.execute(
                    "UPDATE device_push_tokens SET live_activity_grant = NULL, updated_at_ms = ?2 WHERE device_id = ?1",
                    params![device_id, now_ms],
                )?;
            }
            "push_to_start_grant" => {
                self.conn.execute(
                    "UPDATE device_push_tokens SET push_to_start_grant = NULL, updated_at_ms = ?2 WHERE device_id = ?1",
                    params![device_id, now_ms],
                )?;
            }
            "fcm_grant" => {
                self.conn.execute(
                    "UPDATE device_push_tokens SET fcm_grant = NULL, updated_at_ms = ?2 WHERE device_id = ?1",
                    params![device_id, now_ms],
                )?;
            }
            other => anyhow::bail!("unknown push grant field: {other}"),
        }
        Ok(())
    }

    /// Claims the one low-limit alert of an agent window's reset period. Returns `false` when that
    /// period already had its alert: `period_marker_ms` (a moment inside the window's current
    /// period) lies before the end of the period stored with the last alert. One row per
    /// agent and window, so the table never grows.
    pub fn claim_quota_alert(
        &mut self,
        agent: &str,
        window_label: &str,
        period_marker_ms: i64,
        period_end_ms: i64,
        now_ms: i64,
    ) -> Result<bool> {
        let changed = self.conn.execute(
            r#"
            INSERT INTO quota_alerts (agent, window_label, period_end_ms, alerted_at_ms)
            VALUES (?1, ?2, ?4, ?5)
            ON CONFLICT(agent, window_label) DO UPDATE SET
                period_end_ms = excluded.period_end_ms,
                alerted_at_ms = excluded.alerted_at_ms
            WHERE ?3 >= quota_alerts.period_end_ms
            "#,
            params![agent, window_label, period_marker_ms, period_end_ms, now_ms],
        )?;
        Ok(changed > 0)
    }

    /// Hydrates all valid sessions and computes `max_seq = MAX(sessions.seq, events.seq)`
    /// so daemon restarts never collide on `events.seq UNIQUE`. Corrupted rows are skipped with `warn!`.
    pub fn load_initial_state(&self) -> Result<(Vec<SessionSnapshot>, u64)> {
        let mut stmt = self
            .conn
            .prepare("SELECT session_key, snapshot_json FROM sessions ORDER BY last_event_at_ms DESC")?;
        let rows = stmt.query_map([], |row| {
            let key: String = row.get(0)?;
            let json_str: String = row.get(1)?;
            Ok((key, json_str))
        })?;

        let mut sessions = Vec::new();
        for row in rows {
            let (key, json_str) = row?;
            match serde_json::from_str::<SessionSnapshot>(&json_str) {
                Ok(snap) => sessions.push(snap),
                Err(e) => {
                    warn!("skipping corrupted session row '{key}' in SQLite: {e}");
                }
            }
        }

        let max_seq: i64 = self.conn.query_row(
            "SELECT MAX(COALESCE((SELECT MAX(seq) FROM sessions), 0), COALESCE((SELECT MAX(seq) FROM events), 0))",
            [],
            |row| row.get(0),
        )?;

        Ok((sessions, max_seq.max(0) as u64))
    }

    /// Atomically removes a single session (plus its events and prefs) in one transaction.
    pub fn delete_session(&mut self, session_key: &str) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "DELETE FROM events WHERE session_key = ?1",
            params![session_key],
        )?;
        tx.execute(
            "DELETE FROM session_prefs WHERE session_key = ?1",
            params![session_key],
        )?;
        tx.execute(
            "DELETE FROM session_texts WHERE session_key = ?1",
            params![session_key],
        )?;
        tx.execute(
            "DELETE FROM session_processes WHERE session_key = ?1",
            params![session_key],
        )?;
        tx.execute(
            "DELETE FROM sessions WHERE session_key = ?1",
            params![session_key],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Commits a session snapshot upsert and optional canonical event insert in a single transaction.
    /// Assigns `event.id = Some(rowid)` when an event is inserted.
    pub fn apply_atomic(
        &mut self,
        snapshot: &SessionSnapshot,
        event: Option<&mut CanonicalEvent>,
    ) -> Result<()> {
        self.apply_atomic_with_ghost_delete(snapshot, event, None)
    }

    /// Atomically upserts `snapshot`, optionally inserts `event`, and optionally deletes a folded
    /// ghost session (and its events/prefs) in a single SQLite transaction.
    pub fn apply_atomic_with_ghost_delete(
        &mut self,
        snapshot: &SessionSnapshot,
        event: Option<&mut CanonicalEvent>,
        ghost_session_key: Option<&str>,
    ) -> Result<()> {
        let snapshot_json = serde_json::to_string(snapshot)?;
        let tx = self.conn.transaction()?;
        if let Some(gk) = ghost_session_key {
            tx.execute("DELETE FROM events WHERE session_key = ?1", params![gk])?;
            tx.execute(
                "DELETE FROM session_prefs WHERE session_key = ?1",
                params![gk],
            )?;
            tx.execute("DELETE FROM session_texts WHERE session_key = ?1", params![gk])?;
            tx.execute("DELETE FROM session_processes WHERE session_key = ?1", params![gk])?;
            tx.execute("DELETE FROM sessions WHERE session_key = ?1", params![gk])?;
        }
        tx.execute(
            r#"
            INSERT INTO sessions (session_key, agent, status, last_event_at_ms, seq, snapshot_json)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            ON CONFLICT(session_key) DO UPDATE SET
                agent = excluded.agent,
                status = excluded.status,
                last_event_at_ms = excluded.last_event_at_ms,
                seq = excluded.seq,
                snapshot_json = excluded.snapshot_json
            "#,
            params![
                snapshot.session_key,
                snapshot.agent.as_str(),
                snapshot.status.as_str(),
                snapshot.last_event_at_ms,
                snapshot.seq as i64,
                snapshot_json,
            ],
        )?;

        let mut inserted_id: Option<i64> = None;
        if let Some(ev) = event.as_deref() {
            let payload_json = serde_json::to_string(ev)?;
            tx.execute(
                r#"
                INSERT INTO events (seq, session_key, agent, event_kind, payload_json, created_at_ms)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                "#,
                params![
                    ev.seq as i64,
                    ev.session_key,
                    ev.agent.as_str(),
                    ev.kind.kind_name(),
                    payload_json,
                    ev.timestamp_ms,
                ],
            )?;
            inserted_id = Some(tx.last_insert_rowid());
        }

        tx.commit()?;
        if let (Some(ev), Some(id)) = (event, inserted_id) {
            ev.id = Some(id);
        }
        Ok(())
    }

    /// Lists events for `session_key` with `id > after_id`, clamped to `1..=200`.
    /// When `after_id == 0`, returns the latest `limit` events in descending id order;
    /// when `after_id > 0`, returns events newer than `after_id` in ascending id order.
    pub fn list_events(
        &self,
        session_key: &str,
        after_id: i64,
        limit: usize,
    ) -> Result<Vec<CanonicalEvent>> {
        let clamped = limit.clamp(1, MAX_SESSION_EVENTS_LIMIT) as i64;
        let sql = if after_id > 0 {
            "SELECT id, payload_json FROM events WHERE session_key = ?1 AND id > ?2 ORDER BY id ASC LIMIT ?3"
        } else {
            "SELECT id, payload_json FROM events WHERE session_key = ?1 AND id > ?2 ORDER BY id DESC LIMIT ?3"
        };
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(params![session_key, after_id, clamped], |row| {
            let id: i64 = row.get(0)?;
            let raw: String = row.get(1)?;
            Ok((id, raw))
        })?;

        let mut out = Vec::new();
        for item in rows {
            let (id, raw) = item?;
            match serde_json::from_str::<CanonicalEvent>(&raw) {
                Ok(mut ev) => {
                    ev.id = Some(id);
                    out.push(ev);
                }
                Err(e) => {
                    warn!("skipping corrupted event row id={id} for '{session_key}': {e}");
                }
            }
        }
        Ok(out)
    }

    /// The newest `limit` events of one kind (`EventKind::kind_name`), newest first. Unlike
    /// `list_events`, a flood of tool calls cannot push the user's messages out of reach.
    pub fn list_events_of_kind(
        &self,
        session_key: &str,
        kind: &str,
        limit: usize,
    ) -> Result<Vec<CanonicalEvent>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, payload_json FROM events WHERE session_key = ?1 AND event_kind = ?2 ORDER BY id DESC LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![session_key, kind, limit as i64], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut out = Vec::new();
        for item in rows {
            let (id, raw) = item?;
            if let Ok(mut ev) = serde_json::from_str::<CanonicalEvent>(&raw) {
                ev.id = Some(id);
                out.push(ev);
            }
        }
        Ok(out)
    }

    /// Remembers which process a session runs in, so that after a daemon restart an open session is
    /// still told apart from a closed one, and which Codex folder it belongs to. No terminal hints
    /// in SQLite.
    pub fn keep_session_process(
        &mut self,
        session_key: &str,
        process: ProcessIdentity,
        codex_home: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO session_processes (session_key, pid, start_time_usec, codex_home) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(session_key) DO UPDATE SET
                pid = excluded.pid, start_time_usec = excluded.start_time_usec, codex_home = excluded.codex_home",
            params![session_key, process.pid, process.start_time_usec as i64, codex_home],
        )?;
        Ok(())
    }

    pub fn session_processes(&self) -> Result<Vec<(String, ProcessIdentity, Option<String>)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT session_key, pid, start_time_usec, codex_home FROM session_processes")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get(0)?,
                ProcessIdentity {
                    pid: row.get(1)?,
                    start_time_usec: row.get::<_, i64>(2)? as u64,
                },
                row.get(3)?,
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Keeps one redacted text of a session. A repeat of the newest text of that kind is ignored:
    /// Antigravity sends the same message again with every model call of a turn.
    pub fn keep_session_text(
        &mut self,
        session_key: &str,
        kind: SessionTextKind,
        body: &str,
        at_ms: i64,
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        let newest: Option<String> = tx
            .query_row(
                "SELECT body FROM session_texts WHERE session_key = ?1 AND kind = ?2 ORDER BY id DESC LIMIT 1",
                params![session_key, kind.as_str()],
                |row| row.get(0),
            )
            .optional()?;
        if newest.as_deref() == Some(body) {
            return Ok(());
        }
        tx.execute(
            "INSERT INTO session_texts (session_key, kind, body, created_at_ms) VALUES (?1, ?2, ?3, ?4)",
            params![session_key, kind.as_str(), body, at_ms],
        )?;
        tx.execute(
            r#"
            DELETE FROM session_texts
            WHERE session_key = ?1 AND kind = ?2
              AND id NOT IN (
                SELECT id FROM session_texts WHERE session_key = ?1 AND kind = ?2
                ORDER BY id DESC LIMIT ?3
              )
              AND (?2 <> 'prompt' OR id <> (
                SELECT MIN(id) FROM session_texts WHERE session_key = ?1 AND kind = ?2
              ))
            "#,
            params![session_key, kind.as_str(), kind.keep() as i64],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The kept texts of one kind, oldest first.
    pub fn session_texts(&self, session_key: &str, kind: SessionTextKind) -> Result<Vec<SessionText>> {
        let mut stmt = self.conn.prepare(
            "SELECT created_at_ms, body FROM session_texts WHERE session_key = ?1 AND kind = ?2 ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![session_key, kind.as_str()], |row| {
            Ok(SessionText {
                at_ms: row.get(0)?,
                body: row.get(1)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Lists global events with `seq > since_seq` ordered by `seq ASC`, clamped to `1..=500`.
    pub fn list_events_since_seq(
        &self,
        since_seq: u64,
        limit: usize,
    ) -> Result<Vec<CanonicalEvent>> {
        let Ok(since_i64) = i64::try_from(since_seq) else {
            return Ok(Vec::new());
        };
        let clamped = limit.clamp(1, MAX_GLOBAL_EVENTS_LIMIT) as i64;
        let mut stmt = self.conn.prepare(
            "SELECT id, payload_json FROM events WHERE seq > ?1 ORDER BY seq ASC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![since_i64, clamped], |row| {
            let id: i64 = row.get(0)?;
            let raw: String = row.get(1)?;
            Ok((id, raw))
        })?;

        let mut out = Vec::new();
        for item in rows {
            let (id, raw) = item?;
            match serde_json::from_str::<CanonicalEvent>(&raw) {
                Ok(mut ev) => {
                    ev.id = Some(id);
                    out.push(ev);
                }
                Err(e) => {
                    warn!("skipping corrupted global event row id={id}: {e}");
                }
            }
        }
        Ok(out)
    }

    /// Deletes expired events (`< now_ms - event_ttl_ms`) and expired `ended`/`stale`/`error`
    /// sessions (`< now_ms - session_ttl_ms`) in one transaction, returning `(deleted_events, evicted_keys)`.
    pub fn prune_expired(
        &mut self,
        now_ms: i64,
        event_ttl_ms: i64,
        session_ttl_ms: i64,
    ) -> Result<(usize, Vec<String>)> {
        let ev_cutoff = now_ms.saturating_sub(event_ttl_ms);
        let sess_cutoff = now_ms.saturating_sub(session_ttl_ms);
        let tx = self.conn.transaction()?;

        let deleted_events =
            tx.execute("DELETE FROM events WHERE created_at_ms < ?1", params![ev_cutoff])?;
        tx.execute(
            "DELETE FROM session_texts WHERE created_at_ms < ?1",
            params![ev_cutoff],
        )?;

        let evicted_keys: Vec<String> = {
            let mut stmt = tx.prepare(
                "SELECT session_key FROM sessions WHERE status IN ('ended', 'stale', 'error') AND last_event_at_ms < ?1",
            )?;
            let rows = stmt.query_map(params![sess_cutoff], |row| row.get::<_, String>(0))?;
            let mut keys = Vec::new();
            for k in rows {
                keys.push(k?);
            }
            keys
        };

        if !evicted_keys.is_empty() {
            tx.execute(
                "DELETE FROM session_texts WHERE session_key IN (SELECT session_key FROM sessions WHERE status IN ('ended', 'stale', 'error') AND last_event_at_ms < ?1)",
                params![sess_cutoff],
            )?;
            tx.execute(
                "DELETE FROM sessions WHERE status IN ('ended', 'stale', 'error') AND last_event_at_ms < ?1",
                params![sess_cutoff],
            )?;
            tx.execute(
                "DELETE FROM session_processes WHERE session_key NOT IN (SELECT session_key FROM sessions)",
                [],
            )?;
        }

        tx.commit()?;
        Ok((deleted_events, evicted_keys))
    }

    pub fn checkpoint_passive(&self) -> Result<()> {
        self.conn
            .execute_batch("PRAGMA wal_checkpoint(PASSIVE);")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{AgentKind, AgentSurface, EventKind, EventSource, SessionStatus};
    use tempfile::TempDir;

    fn sample_snapshot(key: &str, status: SessionStatus, seq: u64, ts: i64) -> SessionSnapshot {
        SessionSnapshot {
            session_key: key.into(),
            agent: AgentKind::Claude,
            surface: AgentSurface::Desktop,
            project_name: "herdall".into(),
            project_root: Some("/tmp/herdall".into()),
            cwd: Some("/tmp/herdall".into()),
            git_branch: Some("main".into()),
            status,
            model: Some("claude-sonnet".into()),
            seq,
            turn_seq: 1,
            active_tools: vec![],
            waiting: None,
            active_subagents: vec![],
            files_touched: vec!["src/store.rs".into()],
            last_prompt_preview: Some("Add compact store".into()),
            last_tool_summary: Some("Edit → src/store.rs".into()),
            last_tool_duration_ms: Some(45),
            last_outcome_preview: None,
            last_error: None,
            started_at_ms: ts - 1000,
            status_changed_at_ms: ts,
            last_event_at_ms: ts,
            turn_started_at_ms: Some(ts - 1000),
            last_turn_duration_ms: None,
            last_termination_reason: None,
            pinned: false,
            muted: false,
            digest: None,
            run: None,
            usage: None,
            quota_observed: false,
            rhythm: vec![],
            active_ms: 0,
            file_deltas: std::collections::BTreeMap::new(),
            last_outcome_detail: None,
            advisories: vec![],
            pending_steering_count: 0,
            brake_pending: false,
            last_steering_delivered_at_ms: None,
            watched: false,
            plan_steps: vec![],
            initial_goal: None,
            active_plan_path: None,
            last_gate_fallback: None,
            approval_posture: None,
            quota_auto_resume: None,
            agent_title: None,
            pull_request: None,
            line_totals: None,
            repo_root: None,
            active_allow_rules: Vec::new(),
            reply_route: None,
            cloud: None,
            kept_open: false,
        }
    }

    fn sample_event(key: &str, seq: u64, ts: i64) -> CanonicalEvent {
        CanonicalEvent {
            id: None,
            seq,
            source: EventSource::Hook,
            session_key: key.into(),
            agent: AgentKind::Claude,
            surface: AgentSurface::Desktop,
            timestamp_ms: ts,
            cwd: Some("/tmp/herdall".into()),
            project_root: Some("/tmp/herdall".into()),
            model: None,
            kind: EventKind::SessionStarted,
            parent_session_key: None,
            subagent_label_hint: None,
            subagent_id: None,
            tool_human_summary: None,
            plan_steps_update: None,
        }
    }

    #[test]
    fn claude_session_facts_round_trip_and_old_rows_still_load() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("herdall.db");
        let mut writer = SqliteStore::open_writer(&db_path).unwrap();
        let now = 2_000_000_000_000i64;
        let mut snap = sample_snapshot("claude:facts", SessionStatus::Running, 3, now);
        snap.agent_title = Some("Fix login redirect".into());
        snap.pull_request = Some(crate::protocol::PullRequestInfo {
            number: 1234,
            url: Some("https://github.com/o/r/pull/1234".into()),
            review_state: Some("approved".into()),
            kind: None,
        });
        snap.line_totals = Some(crate::protocol::LineTotals { added: 156, removed: 23 });
        snap.repo_root = Some("/tmp/herdall".into());
        writer.apply_atomic(&snap, None).unwrap();

        // A row written before these fields existed.
        let mut old = serde_json::to_value(sample_snapshot("claude:old", SessionStatus::Idle, 2, now - 10))
            .unwrap();
        for k in ["agent_title", "pull_request", "line_totals", "repo_root"] {
            assert!(old.get(k).is_none(), "absent fields are not serialized: {k}");
            old.as_object_mut().unwrap().remove(k);
        }
        writer
            .conn
            .execute(
                "INSERT INTO sessions (session_key, agent, status, last_event_at_ms, seq, snapshot_json) VALUES ('claude:old', 'claude', 'idle', ?1, 2, ?2)",
                rusqlite::params![now - 10, old.to_string()],
            )
            .unwrap();

        let (hydrated, _) = SqliteStore::open_reader(&db_path).unwrap().load_initial_state().unwrap();
        assert_eq!(hydrated.len(), 2);
        let facts = hydrated.iter().find(|s| s.session_key == "claude:facts").unwrap();
        assert_eq!(facts, &snap);
        let old = hydrated.iter().find(|s| s.session_key == "claude:old").unwrap();
        assert!(old.agent_title.is_none() && old.pull_request.is_none());
        assert!(old.line_totals.is_none() && old.repo_root.is_none());
    }

    #[test]
    fn opens_wal_0600_persists_atomically_and_hydrates_max_seq() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("herdall.db");
        let mut writer = SqliteStore::open_writer(&db_path).unwrap();

        let mode = fs::metadata(&db_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        let user_ver: i64 = writer
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(user_ver, SCHEMA_VERSION);

        let now = 2_000_000_000_000i64;
        let snap1 = sample_snapshot("claude:live", SessionStatus::Running, 5, now);
        let mut ev1 = sample_event("claude:live", 5, now);
        writer.apply_atomic(&snap1, Some(&mut ev1)).unwrap();
        assert!(ev1.id.unwrap() > 0);

        // Session-only update (e.g. ActivityPing) with higher seq 9
        let snap2 = sample_snapshot("claude:live", SessionStatus::Idle, 9, now + 500);
        writer.apply_atomic(&snap2, None).unwrap();

        // Insert a corrupted session row directly to verify load_initial_state skips it safely
        writer
            .conn
            .execute(
                "INSERT INTO sessions (session_key, agent, status, last_event_at_ms, seq, snapshot_json) VALUES ('bad:1', 'unknown', 'idle', 1, 2, '{not-json')",
                [],
            )
            .unwrap();

        let reader = SqliteStore::open_reader(&db_path).unwrap();
        let (hydrated, max_seq) = reader.load_initial_state().unwrap();
        assert_eq!(hydrated.len(), 1);
        assert_eq!(hydrated[0].session_key, "claude:live");
        assert_eq!(hydrated[0].status, SessionStatus::Idle);
        assert_eq!(max_seq, 9);

        let by_session = reader.list_events("claude:live", 0, 10).unwrap();
        assert_eq!(by_session.len(), 1);
        assert_eq!(by_session[0].id, ev1.id);

        let after = reader.list_events("claude:live", ev1.id.unwrap(), 10).unwrap();
        assert!(after.is_empty());

        let global = reader.list_events_since_seq(4, 10).unwrap();
        assert_eq!(global.len(), 1);
        assert_eq!(global[0].seq, 5);

        // Overflowing u64::MAX must return empty instead of wrapping negative
        assert!(reader.list_events_since_seq(u64::MAX, 10).unwrap().is_empty());

        writer.checkpoint_passive().unwrap();

        // Future schema version must be rejected instead of silently downgraded
        writer.conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1).unwrap();
        drop(writer);
        assert!(SqliteStore::open_writer(&db_path).is_err());
    }

    #[test]
    fn prunes_expired_events_and_returns_evicted_session_keys() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("herdall.db");
        let mut writer = SqliteStore::open_writer(&db_path).unwrap();

        let now = 2_000_000_000_000i64;
        let old = now - (40 * 86_400_000i64);

        let mut ev_live = sample_event("claude:live", 1, now);
        writer
            .apply_atomic(
                &sample_snapshot("claude:live", SessionStatus::Running, 1, now),
                Some(&mut ev_live),
            )
            .unwrap();

        let mut ev_err = sample_event("claude:old_err", 2, old);
        writer
            .apply_atomic(
                &sample_snapshot("claude:old_err", SessionStatus::Error, 2, old),
                Some(&mut ev_err),
            )
            .unwrap();

        let mut ev_end = sample_event("claude:old_end", 3, old);
        writer
            .apply_atomic(
                &sample_snapshot("claude:old_end", SessionStatus::Ended, 3, old),
                Some(&mut ev_end),
            )
            .unwrap();

        let (deleted_events, mut evicted_keys) = writer
            .prune_expired(now, 7 * 86_400_000, 30 * 86_400_000)
            .unwrap();
        evicted_keys.sort();
        assert_eq!(deleted_events, 2);
        assert_eq!(evicted_keys, vec!["claude:old_end", "claude:old_err"]);

        let (remaining, _) = writer.load_initial_state().unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].session_key, "claude:live");
    }

    #[test]
    fn upgrades_v1_non_destructively_and_manages_prefs_and_devices() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("v1.db");

        // Simulate a real v1 database with existing session row
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                r#"
                CREATE TABLE sessions (
                    session_key TEXT PRIMARY KEY,
                    agent TEXT NOT NULL,
                    status TEXT NOT NULL,
                    last_event_at_ms INTEGER NOT NULL,
                    seq INTEGER NOT NULL,
                    snapshot_json TEXT NOT NULL
                );
                CREATE TABLE events (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    seq INTEGER NOT NULL UNIQUE,
                    session_key TEXT NOT NULL,
                    agent TEXT NOT NULL,
                    event_kind TEXT NOT NULL,
                    payload_json TEXT NOT NULL,
                    created_at_ms INTEGER NOT NULL
                );
                PRAGMA user_version = 1;
                "#,
            )
            .unwrap();
            let v1_json = r#"{"session_key":"claude:old","agent":"claude","surface":"desktop","project_name":"herdall","project_root":"/tmp/h","cwd":"/tmp/h","git_branch":"main","status":"idle","model":null,"seq":3,"turn_seq":1,"active_tools":[],"waiting":null,"active_subagents":[],"files_touched":[],"last_prompt_preview":null,"last_tool_summary":null,"last_tool_duration_ms":null,"last_outcome_preview":null,"last_error":null,"started_at_ms":100,"status_changed_at_ms":100,"last_event_at_ms":200}"#;
            conn.execute(
                "INSERT INTO sessions VALUES ('claude:old','claude','idle',200,3,?1)",
                params![v1_json],
            )
            .unwrap();
        }

        let mut store = SqliteStore::open_writer(&db_path).unwrap();
        let (hydrated, max_seq) = store.load_initial_state().unwrap();
        assert_eq!(hydrated.len(), 1);
        assert_eq!(max_seq, 3);
        assert!(!hydrated[0].pinned);
        assert!(!hydrated[0].muted);

        // Session prefs upsert & load
        store
            .upsert_session_pref(&SessionPref {
                session_key: "claude:old".into(),
                pinned: true,
                muted: false,
                dismissed_at_ms: None,
                updated_at_ms: 500,
            })
            .unwrap();
        let prefs = store.load_session_prefs().unwrap();
        assert!(prefs["claude:old"].pinned);
        assert!(!prefs["claude:old"].muted);

        // Paired device lifecycle
        store
            .insert_paired_device("dev-1", "Alex's iPhone", "ios", "hash-abc", Some("e2ee-key-1"), 1000)
            .unwrap();
        let found = store.lookup_active_device_by_hash("hash-abc").unwrap().unwrap();
        assert_eq!(found.device_name, "Alex's iPhone");
        assert_eq!(
            store.lookup_device_e2ee_key("dev-1").unwrap(),
            Some(("e2ee-key-1".into(), None))
        );
        store.touch_device_last_seen("dev-1", 2000).unwrap();
        let listed = store.list_paired_devices().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].last_seen_ms, 2000);
        assert!(store.revoke_device("dev-1", 3000).unwrap());
        assert!(!store.revoke_device("dev-1", 3001).unwrap());
        assert!(store.lookup_active_device_by_hash("hash-abc").unwrap().is_none());
        assert_eq!(
            store.lookup_device_e2ee_key("dev-1").unwrap(),
            Some(("e2ee-key-1".into(), Some(3000)))
        );
    }

    #[test]
    fn upgrades_v3_idempotently_and_reader_survives_pre_v4() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("v3.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                r#"
                CREATE TABLE paired_devices (
                    device_id TEXT PRIMARY KEY,
                    device_name TEXT NOT NULL,
                    platform TEXT NOT NULL,
                    token_hash TEXT NOT NULL UNIQUE,
                    created_at_ms INTEGER NOT NULL,
                    last_seen_ms INTEGER NOT NULL,
                    revoked_at_ms INTEGER
                );
                CREATE TABLE device_push_tokens (
                    device_id TEXT PRIMARY KEY,
                    apns_env TEXT NOT NULL DEFAULT 'sandbox',
                    alert_token TEXT,
                    live_activity_token TEXT,
                    live_activity_started_at_ms INTEGER,
                    push_to_start_token TEXT,
                    updated_at_ms INTEGER NOT NULL
                );
                INSERT INTO paired_devices VALUES ('dev-legacy','Old iPhone','ios','hash-legacy',100,100,NULL);
                INSERT INTO device_push_tokens VALUES ('dev-legacy','production','aabbccdd',NULL,NULL,NULL,200);
                PRAGMA user_version = 3;
                "#,
            )
            .unwrap();
        }

        // Pre-v4 open_reader must NOT fail on missing v4 columns!
        let pre_reader = SqliteStore::open_reader(&db_path).unwrap();
        assert!(pre_reader.lookup_device_e2ee_key("dev-legacy").unwrap().is_none());
        let pre_toks = pre_reader.get_device_push_tokens("dev-legacy").unwrap().unwrap();
        assert_eq!(pre_toks.alert_token.as_deref(), Some("aabbccdd"));
        assert_eq!(pre_reader.list_active_ios_push_tokens().unwrap().len(), 1);
        assert_eq!(pre_reader.list_active_push_targets().unwrap().len(), 1);
        drop(pre_reader);

        // open_writer migrates v3 -> v4 idempotently
        let mut store = SqliteStore::open_writer(&db_path).unwrap();
        assert_eq!(store.schema_version().unwrap(), 4);

        // Upsert grants, then rotate token & apns_env to verify atomic grant invalidation
        let saved = store
            .upsert_device_push_tokens(
                "dev-legacy",
                &PushTokenUpdate {
                    apns_env: Some("production".into()),
                    alert_token: Some("aabbccdd".into()),
                    alert_grant: Some("g1.sig1".into()),
                    fcm_token: Some("fcm-tok-1".into()),
                    fcm_grant: Some("fg1.sig1".into()),
                    ..Default::default()
                },
                300,
            )
            .unwrap();
        assert_eq!(saved.alert_grant.as_deref(), Some("g1.sig1"));
        assert_eq!(saved.fcm_grant.as_deref(), Some("fg1.sig1"));

        // Rotating apns_env without new alert_grant clears alert_grant (but preserves fcm_grant)
        let env_changed = store
            .upsert_device_push_tokens(
                "dev-legacy",
                &PushTokenUpdate {
                    apns_env: Some("sandbox".into()),
                    ..Default::default()
                },
                400,
            )
            .unwrap();
        assert!(env_changed.alert_grant.is_none());
        assert_eq!(env_changed.fcm_grant.as_deref(), Some("fg1.sig1"));

        // clear_device_push_grant_field clears grant only, preserving raw token
        store
            .clear_device_push_grant_field("dev-legacy", "fcm_grant", 500)
            .unwrap();
        let after_clear_grant = store.get_device_push_tokens("dev-legacy").unwrap().unwrap();
        assert_eq!(after_clear_grant.fcm_token.as_deref(), Some("fcm-tok-1"));
        assert!(after_clear_grant.fcm_grant.is_none());
    }

    #[test]
    fn quota_alert_is_claimed_once_per_reset_period_and_survives_reopen() {
        const H: i64 = 3_600_000;
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("quota.db");
        {
            // A database written by a version without the table gains it on open.
            let store = SqliteStore::open_writer(&db_path).unwrap();
            store.conn.execute_batch("DROP TABLE quota_alerts").unwrap();
        }
        let mut store = SqliteStore::open_writer(&db_path).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);

        // Period ends at 5h; its middle is 2.5h.
        assert!(store.claim_quota_alert("claude", "5h", 5 * H / 2, 5 * H, 3 * H).unwrap());
        assert!(!store.claim_quota_alert("claude", "5h", 5 * H / 2, 5 * H, 4 * H).unwrap());
        // Other windows and agents are separate.
        assert!(store.claim_quota_alert("claude", "7d", 84 * H, 168 * H, 3 * H).unwrap());
        assert!(store.claim_quota_alert("codex", "5h", 5 * H / 2, 5 * H, 3 * H).unwrap());
        drop(store);

        let mut store = SqliteStore::open_rw(&db_path).unwrap();
        // The same period reported with a reset that drifted by ten minutes, before and after it.
        assert!(!store
            .claim_quota_alert("claude", "5h", 5 * H / 2 + 600_000, 5 * H + 600_000, 4 * H)
            .unwrap());
        assert!(!store
            .claim_quota_alert("claude", "5h", 5 * H / 2 - 600_000, 5 * H - 600_000, 4 * H)
            .unwrap());
        // The next period alerts again, once.
        assert!(store.claim_quota_alert("claude", "5h", 15 * H / 2, 10 * H, 6 * H).unwrap());
        assert!(!store.claim_quota_alert("claude", "5h", 15 * H / 2, 10 * H, 7 * H).unwrap());
    }

    #[test]
    fn kept_texts_skip_repeats_keep_the_first_message_and_go_with_the_session() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("texts.db");
        let mut store = SqliteStore::open_writer(&path).unwrap();
        let bodies = |store: &SqliteStore, key: &str, kind| -> Vec<String> {
            store.session_texts(key, kind).unwrap().into_iter().map(|t| t.body).collect()
        };
        for i in 0..MAX_KEPT_PROMPTS + 20 {
            for _ in 0..2 {
                store
                    .keep_session_text("claude:a", SessionTextKind::Prompt, &format!("p{i}"), i as i64)
                    .unwrap();
            }
        }
        let prompts = bodies(&store, "claude:a", SessionTextKind::Prompt);
        assert_eq!(prompts.len(), MAX_KEPT_PROMPTS + 1);
        assert_eq!((prompts[0].as_str(), prompts[1].as_str()), ("p0", "p20"));

        for i in 0..MAX_KEPT_ANSWERS + 3 {
            store
                .keep_session_text("claude:a", SessionTextKind::Answer, &format!("a{i}"), 1)
                .unwrap();
        }
        let answers = bodies(&store, "claude:a", SessionTextKind::Answer);
        assert_eq!((answers.len(), answers[0].as_str()), (MAX_KEPT_ANSWERS, "a3"));

        let now = 1_000 * 86_400_000;
        store.keep_session_text("claude:b", SessionTextKind::Prompt, "old", now - 8 * 86_400_000).unwrap();
        store.keep_session_text("claude:b", SessionTextKind::Prompt, "new", now).unwrap();
        store.prune_expired(now, 7 * 86_400_000, 30 * 86_400_000).unwrap();
        assert_eq!(bodies(&store, "claude:b", SessionTextKind::Prompt), ["new"]);
        store.delete_session("claude:b").unwrap();
        assert!(bodies(&store, "claude:b", SessionTextKind::Prompt).is_empty());
    }

}
