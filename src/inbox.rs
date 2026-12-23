use crate::paths::HerdallPaths;
use crate::phone_error::{self, PhoneError};
use crate::steering::sanitize_steering_text;
use anyhow::{Context, Result};
use base64::engine::general_purpose::{STANDARD as BASE64_STD, URL_SAFE_NO_PAD};
use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, DirBuilder};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub const MAX_INBOX_IMAGE_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_INBOX_CHUNK_BYTES: usize = 240 * 1024;
pub const MAX_INBOX_CHUNKS_PER_TRANSFER: u32 = 160;
pub const MAX_PENDING_TRANSFERS: usize = 8;
/// Idle timeout between chunks for an in-flight transfer (sliding window refreshed on each chunk).
pub const INBOX_TRANSFER_TTL_MS: i64 = 60_000;
/// Hard ceiling on total transfer lifetime so active high-RTT 5G uploads succeed while preventing
/// slow-loris memory pinning.
pub const INBOX_TRANSFER_MAX_LIFETIME_MS: i64 = 5 * 60_000;
pub const INBOX_FILE_TTL_MS: i64 = 24 * 3600 * 1000;

/// Parameters for ingesting a single E2EE Relay image chunk.
#[derive(Debug)]
pub struct InboxChunkInput<'a> {
    pub transfer_id: &'a str,
    pub session_key: &'a str,
    pub chunk_index: u32,
    pub total_chunks: u32,
    pub chunk_bytes: Vec<u8>,
    pub raw_caption: Option<&'a str>,
    pub now_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxItem {
    pub id: String,
    pub session_key: String,
    pub path: String,
    pub mime: String,
    pub size_bytes: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    pub created_at_ms: i64,
    pub expires_at_ms: i64,
}

#[derive(Debug, Clone)]
struct PendingTransfer {
    session_key: String,
    total_chunks: u32,
    caption: Option<String>,
    chunks: BTreeMap<u32, Vec<u8>>,
    total_bytes: usize,
    created_at_ms: i64,
    last_activity_at_ms: i64,
}

impl PendingTransfer {
    fn is_alive(&self, now_ms: i64) -> bool {
        now_ms.saturating_sub(self.last_activity_at_ms) < INBOX_TRANSFER_TTL_MS
            && now_ms.saturating_sub(self.created_at_ms) < INBOX_TRANSFER_MAX_LIFETIME_MS
    }
}

#[derive(Default)]
struct InboxInner {
    pending: BTreeMap<String, PendingTransfer>,
    items: BTreeMap<String, Vec<InboxItem>>,
}

#[derive(Clone)]
pub struct InboxManager {
    paths: HerdallPaths,
    inner: Arc<Mutex<InboxInner>>,
}

/// Strictly validates magic bytes for PNG, JPEG, and WebP images.
/// Rejects SVG, HTML, scripts, PDFs, or arbitrary binaries.
pub fn detect_image_format(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.len() >= 8 && bytes[0..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A] {
        return Some(("image/png", "png"));
    }
    if bytes.len() >= 3 && bytes[0..3] == [0xFF, 0xD8, 0xFF] {
        return Some(("image/jpeg", "jpg"));
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(("image/webp", "webp"));
    }
    None
}

pub fn decode_b64_flexible(raw: &str) -> Result<Vec<u8>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return phone_error::fail(phone_error::IMAGE_UNSUPPORTED, "empty base64 payload");
    }
    BASE64_STD
        .decode(trimmed)
        .or_else(|_| URL_SAFE_NO_PAD.decode(trimmed))
        .map_err(|_| {
            PhoneError::new(phone_error::TRANSFER_FAILED, "invalid base64 image payload").into()
        })
}

fn session_hash_dir_name(session_key: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(session_key.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(16);
    for b in &digest[..8] {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn new_image_id() -> String {
    let mut bytes = [0u8; 6];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    let mut hex = String::with_capacity(16);
    hex.push_str("img-");
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

impl InboxManager {
    pub fn new(paths: HerdallPaths) -> Self {
        Self {
            paths,
            inner: Arc::new(Mutex::new(InboxInner::default())),
        }
    }

    pub fn store_image(
        &self,
        session_key: &str,
        bytes: &[u8],
        raw_caption: Option<&str>,
        now_ms: i64,
    ) -> Result<InboxItem> {
        let sk = session_key.trim();
        if sk.is_empty() {
            return phone_error::fail(phone_error::BAD_REQUEST, "missing session_key");
        }
        if bytes.is_empty() {
            return phone_error::fail(phone_error::IMAGE_UNSUPPORTED, "empty image payload");
        }
        if bytes.len() > MAX_INBOX_IMAGE_BYTES {
            return phone_error::fail(phone_error::IMAGE_TOO_LARGE, format!("image exceeds maximum size of {MAX_INBOX_IMAGE_BYTES} bytes"));
        }
        let Some((mime, ext)) = detect_image_format(bytes) else {
            return phone_error::fail(phone_error::IMAGE_UNSUPPORTED, "unsupported image format (only PNG, JPEG, and WebP magic bytes are accepted)");
        };
        let caption = raw_caption.and_then(sanitize_steering_text);

        let dir = self.paths.inbox_dir().join(session_hash_dir_name(sk));
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .with_context(|| format!("failed to create inbox dir {}", dir.display()))?;
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));

        let id = new_image_id();
        let file_path: PathBuf = dir.join(format!("{id}.{ext}"));
        HerdallPaths::atomic_write(&file_path, bytes, Some(0o600))?;

        let item = InboxItem {
            id,
            session_key: sk.to_string(),
            path: file_path.to_string_lossy().into_owned(),
            mime: mime.to_string(),
            size_bytes: bytes.len(),
            caption,
            created_at_ms: now_ms,
            expires_at_ms: now_ms.saturating_add(INBOX_FILE_TTL_MS),
        };

        {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let list = guard.items.entry(sk.to_string()).or_default();
            list.push(item.clone());
            if list.len() > 16 {
                let drain = list.len() - 16;
                list.drain(0..drain);
            }
        }
        Ok(item)
    }

    /// Reassembles chunked E2EE Relay image frames (`<= 240 KiB` raw per chunk, `<= 2 MiB` total).
    /// Returns `Ok(Some(item))` once all `total_chunks` have been received and validated.
    pub fn ingest_chunk(&self, input: InboxChunkInput<'_>) -> Result<Option<InboxItem>> {
        let InboxChunkInput {
            transfer_id,
            session_key,
            chunk_index,
            total_chunks,
            chunk_bytes,
            raw_caption,
            now_ms,
        } = input;
        let tid = transfer_id.trim();
        if tid.is_empty() || tid.len() > 64 {
            return phone_error::fail(phone_error::BAD_REQUEST, "invalid transfer_id");
        }
        let sk = session_key.trim();
        if sk.is_empty() {
            return phone_error::fail(phone_error::BAD_REQUEST, "missing session_key");
        }
        if total_chunks == 0 || total_chunks > MAX_INBOX_CHUNKS_PER_TRANSFER {
            return phone_error::fail(phone_error::IMAGE_TOO_LARGE, format!("invalid total_chunks (must be 1..={MAX_INBOX_CHUNKS_PER_TRANSFER})"));
        }
        if chunk_index >= total_chunks {
            return phone_error::fail(phone_error::TRANSFER_FAILED, "chunk_index out of bounds");
        }
        if chunk_bytes.len() > MAX_INBOX_CHUNK_BYTES {
            return phone_error::fail(phone_error::IMAGE_TOO_LARGE, format!("chunk exceeds {MAX_INBOX_CHUNK_BYTES} byte limit"));
        }

        let assembled: Option<(String, Vec<u8>, Option<String>)> = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.pending.retain(|_, tr| tr.is_alive(now_ms));

            if !guard.pending.contains_key(tid) && guard.pending.len() >= MAX_PENDING_TRANSFERS {
                return phone_error::fail(phone_error::TOO_BUSY, "too many concurrent inbox transfers");
            }
            let entry = guard
                .pending
                .entry(tid.to_string())
                .or_insert_with(|| PendingTransfer {
                    session_key: sk.to_string(),
                    total_chunks,
                    caption: raw_caption.and_then(sanitize_steering_text),
                    chunks: BTreeMap::new(),
                    total_bytes: 0,
                    created_at_ms: now_ms,
                    last_activity_at_ms: now_ms,
                });

            if entry.session_key != sk || entry.total_chunks != total_chunks {
                return phone_error::fail(phone_error::TRANSFER_FAILED, "transfer metadata mismatch");
            }
            entry.last_activity_at_ms = now_ms;
            if entry.caption.is_none() {
                entry.caption = raw_caption.and_then(sanitize_steering_text);
            }
            if let Some(prev) = entry.chunks.insert(chunk_index, chunk_bytes) {
                entry.total_bytes = entry.total_bytes.saturating_sub(prev.len());
            }
            entry.total_bytes = entry
                .chunks
                .values()
                .map(Vec::len)
                .fold(0usize, usize::saturating_add);
            if entry.total_bytes > MAX_INBOX_IMAGE_BYTES {
                guard.pending.remove(tid);
                return phone_error::fail(phone_error::IMAGE_TOO_LARGE, format!("assembled image exceeds {MAX_INBOX_IMAGE_BYTES} byte limit"));
            }

            if entry.chunks.len() as u32 == entry.total_chunks {
                let done = guard.pending.remove(tid).unwrap();
                let mut combined = Vec::with_capacity(done.total_bytes);
                for idx in 0..done.total_chunks {
                    if let Some(part) = done.chunks.get(&idx) {
                        combined.extend_from_slice(part);
                    }
                }
                Some((done.session_key, combined, done.caption))
            } else {
                None
            }
        };

        if let Some((sk, bytes, caption)) = assembled {
            let item = self.store_image(&sk, &bytes, caption.as_deref(), now_ms)?;
            Ok(Some(item))
        } else {
            Ok(None)
        }
    }

    pub fn list_for_session(&self, session_key: &str, now_ms: i64) -> Vec<InboxItem> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(list) = guard.items.get_mut(session_key) else {
            return Vec::new();
        };
        list.retain(|i| i.expires_at_ms > now_ms && std::path::Path::new(&i.path).is_file());
        list.clone()
    }

    /// Removes inbox files older than 24 hours from disk and RAM.
    pub fn prune_expired(&self, now_ms: i64) -> usize {
        let mut removed = 0usize;
        {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.pending.retain(|_, tr| tr.is_alive(now_ms));
            for list in guard.items.values_mut() {
                list.retain(|i| {
                    if i.expires_at_ms <= now_ms {
                        let _ = fs::remove_file(&i.path);
                        removed += 1;
                        false
                    } else {
                        true
                    }
                });
            }
            guard.items.retain(|_, list| !list.is_empty());
        }

        // Also scan disk directory for orphaned files older than 24h after daemon restarts.
        // Strictly reject symlinks via `symlink_metadata` so cleanup can never escape `~/.herdall/inbox`.
        let root = self.paths.inbox_dir();
        if let Ok(entries) = fs::read_dir(&root) {
            let cutoff = std::time::SystemTime::now()
                .checked_sub(std::time::Duration::from_secs(24 * 3600));
            for dir_ent in entries.flatten() {
                let p = dir_ent.path();
                let Ok(dir_meta) = fs::symlink_metadata(&p) else {
                    continue;
                };
                if dir_meta.file_type().is_symlink() || !dir_meta.is_dir() {
                    continue;
                }
                if let Ok(files) = fs::read_dir(&p) {
                    for f in files.flatten() {
                        let fp = f.path();
                        let Ok(f_meta) = fs::symlink_metadata(&fp) else {
                            continue;
                        };
                        if f_meta.file_type().is_symlink() || !f_meta.is_file() {
                            continue;
                        }
                        if let Some(c) = cutoff {
                            if let Ok(mtime) = f_meta.modified() {
                                if mtime < c && fs::remove_file(&fp).is_ok() {
                                    removed += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        removed
    }
}

/// Builds a concise, fenced steering whisper referencing a newly uploaded mobile image.
pub fn format_inbox_steering_whisper(item: &InboxItem) -> String {
    match item.caption.as_deref() {
        Some(cap) if !cap.is_empty() => format!(
            "User shared a screenshot via Herdall AirDrop to Agent at `{}` ({}, {} bytes). Note: {}",
            item.path, item.mime, item.size_bytes, cap
        ),
        _ => format!(
            "User shared a screenshot via Herdall AirDrop to Agent at `{}` ({}, {} bytes). Inspect it for UI/error context.",
            item.path, item.mime, item.size_bytes
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn sample_png() -> Vec<u8> {
        let mut v = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        v.extend_from_slice(&[0u8; 64]);
        v
    }

    #[test]
    fn validates_magic_bytes_stores_0600_reassembles_chunks_and_rejects_svg_or_oversize() {
        let tmp = TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let mgr = InboxManager::new(paths);
        let now = 1_800_000_000_000i64;

        // Rejects SVG / HTML scripts
        assert!(mgr
            .store_image("claude:s1", b"<svg onload=alert(1)></svg>", None, now)
            .is_err());

        // Single-shot PNG stores with 0600 permissions inside hashed subdir (no traversal!)
        let png = sample_png();
        let item = mgr
            .store_image("../escape:s1", &png, Some("Button misaligned"), now)
            .unwrap();
        assert_eq!(item.mime, "image/png");
        assert_eq!(item.caption.as_deref(), Some("Button misaligned"));
        assert!(!item.path.contains(".."));
        let mode = fs::metadata(&item.path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        // Chunked reassembly (2 chunks)
        let part1 = png[..24].to_vec();
        let part2 = png[24..].to_vec();
        let r1 = mgr
            .ingest_chunk(InboxChunkInput {
                transfer_id: "tr-1",
                session_key: "claude:s2",
                chunk_index: 0,
                total_chunks: 2,
                chunk_bytes: part1,
                raw_caption: Some("Dark mode glitch"),
                now_ms: now,
            })
            .unwrap();
        assert!(r1.is_none());
        let r2 = mgr
            .ingest_chunk(InboxChunkInput {
                transfer_id: "tr-1",
                session_key: "claude:s2",
                chunk_index: 1,
                total_chunks: 2,
                chunk_bytes: part2,
                raw_caption: None,
                now_ms: now + 50,
            })
            .unwrap()
            .expect("final chunk should assemble image");
        assert_eq!(r2.size_bytes, png.len());
        assert_eq!(r2.caption.as_deref(), Some("Dark mode glitch"));
        assert_eq!(mgr.list_for_session("claude:s2", now + 100).len(), 1);

        // Rejects total_chunks exceeding cap (160 max for 14 KiB relay chunks up to 2 MiB)
        assert!(mgr
            .ingest_chunk(InboxChunkInput {
                transfer_id: "tr-oversplit",
                session_key: "claude:s2",
                chunk_index: 0,
                total_chunks: MAX_INBOX_CHUNKS_PER_TRANSFER + 1,
                chunk_bytes: vec![1, 2],
                raw_caption: None,
                now_ms: now,
            })
            .is_err());

        // TTL prune removes expired items after 24h
        let pruned = mgr.prune_expired(now + INBOX_FILE_TTL_MS + 1000);
        assert!(pruned >= 2);
        assert!(mgr.list_for_session("claude:s2", now + INBOX_FILE_TTL_MS + 2000).is_empty());
    }

    #[test]
    fn sliding_activity_ttl_survives_high_rtt_5g_while_evicting_idle_and_slow_loris() {
        let tmp = TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let mgr = InboxManager::new(paths);
        let t0 = 1_800_000_000_000i64;
        let png = sample_png();

        // Active 4-chunk upload arriving every 25s (total 75s > 60s idle TTL) MUST succeed!
        let c0 = png[..18].to_vec();
        let c1 = png[18..36].to_vec();
        let c2 = png[36..54].to_vec();
        let c3 = png[54..].to_vec();
        assert!(mgr
            .ingest_chunk(InboxChunkInput {
                transfer_id: "tr-5g",
                session_key: "claude:slow5g",
                chunk_index: 0,
                total_chunks: 4,
                chunk_bytes: c0,
                raw_caption: Some("High RTT 5G screenshot"),
                now_ms: t0,
            })
            .unwrap()
            .is_none());
        assert!(mgr
            .ingest_chunk(InboxChunkInput {
                transfer_id: "tr-5g",
                session_key: "claude:slow5g",
                chunk_index: 1,
                total_chunks: 4,
                chunk_bytes: c1,
                raw_caption: None,
                now_ms: t0 + 25_000,
            })
            .unwrap()
            .is_none());
        assert!(mgr
            .ingest_chunk(InboxChunkInput {
                transfer_id: "tr-5g",
                session_key: "claude:slow5g",
                chunk_index: 2,
                total_chunks: 4,
                chunk_bytes: c2,
                raw_caption: None,
                now_ms: t0 + 50_000,
            })
            .unwrap()
            .is_none());
        let item = mgr
            .ingest_chunk(InboxChunkInput {
                transfer_id: "tr-5g",
                session_key: "claude:slow5g",
                chunk_index: 3,
                total_chunks: 4,
                chunk_bytes: c3,
                raw_caption: None,
                now_ms: t0 + 75_000,
            })
            .unwrap()
            .expect("active transfer past 60s total elapsed must complete");
        assert_eq!(item.size_bytes, png.len());

        // Abandoned transfer idle for >= 60s is evicted (chunk 1 starts a fresh incomplete entry).
        assert!(mgr
            .ingest_chunk(InboxChunkInput {
                transfer_id: "tr-idle",
                session_key: "claude:idle",
                chunk_index: 0,
                total_chunks: 2,
                chunk_bytes: png[..24].to_vec(),
                raw_caption: None,
                now_ms: t0,
            })
            .unwrap()
            .is_none());
        assert!(mgr
            .ingest_chunk(InboxChunkInput {
                transfer_id: "tr-idle",
                session_key: "claude:idle",
                chunk_index: 1,
                total_chunks: 2,
                chunk_bytes: png[24..].to_vec(),
                raw_caption: None,
                now_ms: t0 + INBOX_TRANSFER_TTL_MS + 1,
            })
            .unwrap()
            .is_none());

        // Slow-loris transfer exceeding INBOX_TRANSFER_MAX_LIFETIME_MS is strictly evicted.
        let mut ts = t0;
        for idx in 0..6u32 {
            assert!(mgr
                .ingest_chunk(InboxChunkInput {
                    transfer_id: "tr-loris",
                    session_key: "claude:loris",
                    chunk_index: idx,
                    total_chunks: 8,
                    chunk_bytes: vec![0u8; 8],
                    raw_caption: None,
                    now_ms: ts,
                })
                .unwrap()
                .is_none());
            ts += 50_000;
        }
        assert!(mgr
            .ingest_chunk(InboxChunkInput {
                transfer_id: "tr-loris",
                session_key: "claude:loris",
                chunk_index: 6,
                total_chunks: 8,
                chunk_bytes: vec![0u8; 8],
                raw_caption: None,
                now_ms: t0 + INBOX_TRANSFER_MAX_LIFETIME_MS,
            })
            .unwrap()
            .is_none());
        assert!(mgr
            .ingest_chunk(InboxChunkInput {
                transfer_id: "tr-loris",
                session_key: "claude:loris",
                chunk_index: 7,
                total_chunks: 8,
                chunk_bytes: vec![0u8; 8],
                raw_caption: None,
                now_ms: t0 + INBOX_TRANSFER_MAX_LIFETIME_MS + 100,
            })
            .unwrap()
            .is_none());
    }

    #[test]
    fn reassembles_out_of_order_pipelined_chunks_with_late_caption_and_rejects_blank_session_key() {
        let tmp = TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let mgr = InboxManager::new(paths);
        let t0 = 1_800_000_000_000i64;
        let png = sample_png();

        // Blank session_key must be rejected on both store_image and ingest_chunk
        assert!(mgr.store_image("   ", &png, None, t0).is_err());
        assert!(mgr
            .ingest_chunk(InboxChunkInput {
                transfer_id: "tr-blank",
                session_key: "  ",
                chunk_index: 0,
                total_chunks: 1,
                chunk_bytes: png.clone(),
                raw_caption: None,
                now_ms: t0,
            })
            .is_err());

        // Pipelined chunks arriving out of order [3, 1, 2, 0], with caption only on chunk 0 arriving last
        let parts = [
            png[..18].to_vec(),
            png[18..36].to_vec(),
            png[36..54].to_vec(),
            png[54..].to_vec(),
        ];
        for &idx in &[3u32, 1, 2] {
            assert!(mgr
                .ingest_chunk(InboxChunkInput {
                    transfer_id: "tr-ooo",
                    session_key: "claude:ooo",
                    chunk_index: idx,
                    total_chunks: 4,
                    chunk_bytes: parts[idx as usize].clone(),
                    raw_caption: None,
                    now_ms: t0 + i64::from(idx) * 20,
                })
                .unwrap()
                .is_none());
        }
        let item = mgr
            .ingest_chunk(InboxChunkInput {
                transfer_id: "tr-ooo",
                session_key: "claude:ooo",
                chunk_index: 0,
                total_chunks: 4,
                chunk_bytes: parts[0].clone(),
                raw_caption: Some("Red circle on header"),
                now_ms: t0 + 100,
            })
            .unwrap()
            .expect("chunk 0 arriving last should complete out-of-order transfer");
        assert_eq!(item.size_bytes, png.len());
        assert_eq!(item.caption.as_deref(), Some("Red circle on header"));
        assert_eq!(fs::read(&item.path).unwrap(), png);
    }
}
