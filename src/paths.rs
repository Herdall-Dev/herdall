use anyhow::{bail, Context, Result};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// macOS `sockaddr_un.sun_path` is 104 bytes including the NUL terminator.
pub const MAX_UDS_PATH_BYTES: usize = 100;

#[derive(Debug, Clone)]
pub struct HerdallPaths {
    pub root: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeMeta {
    pub pid: u32,
    pub port: u16,
    pub version: String,
    pub daemon_epoch: String,
    #[serde(default)]
    pub tls_port: Option<u16>,
    #[serde(default)]
    pub tls_fingerprint: Option<String>,
}

pub struct DaemonLock {
    file: File,
}

impl Drop for DaemonLock {
    fn drop(&mut self) {
        // SAFETY: `self.file` owns a valid open file descriptor.
        unsafe {
            libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
        }
    }
}

impl HerdallPaths {
    pub fn from_root(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn resolve() -> Result<Self> {
        if let Ok(custom) = std::env::var("HERDALL_HOME") {
            let trimmed = custom.trim();
            if !trimmed.is_empty() {
                return Ok(Self {
                    root: PathBuf::from(trimmed),
                });
            }
        }
        let home = std::env::var("HOME").context("HOME environment variable is not set")?;
        let trimmed_home = home.trim();
        if trimmed_home.is_empty() {
            bail!("HOME environment variable is empty");
        }
        Ok(Self {
            root: PathBuf::from(trimmed_home).join(".herdall"),
        })
    }

    pub fn socket_path(&self) -> PathBuf {
        self.root.join("herdall.sock")
    }

    pub fn db_path(&self) -> PathBuf {
        self.root.join("herdall.db")
    }

    pub fn token_path(&self) -> PathBuf {
        self.root.join("auth.token")
    }

    pub fn lock_path(&self) -> PathBuf {
        self.root.join("daemon.lock")
    }

    pub fn runtime_path(&self) -> PathBuf {
        self.root.join("runtime.json")
    }

    pub fn bin_dir(&self) -> PathBuf {
        self.root.join("bin")
    }

    pub fn installed_binary_path(&self) -> PathBuf {
        self.bin_dir().join("herdall")
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.root.join("backups")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }

    pub fn tls_dir(&self) -> PathBuf {
        self.root.join("tls")
    }

    pub fn tls_cert_path(&self) -> PathBuf {
        self.tls_dir().join("cert.pem")
    }

    pub fn tls_key_path(&self) -> PathBuf {
        self.tls_dir().join("key.pem")
    }

    pub fn apns_dir(&self) -> PathBuf {
        self.root.join("apns")
    }

    pub fn apns_config_path(&self) -> PathBuf {
        self.apns_dir().join("config.json")
    }

    pub fn relay_config_path(&self) -> PathBuf {
        self.root.join("relay.json")
    }

    pub fn bridge_config_path(&self) -> PathBuf {
        self.root.join("bridge.json")
    }

    pub fn run_dir(&self) -> PathBuf {
        self.root.join("run")
    }

    pub fn quotas_path(&self) -> PathBuf {
        self.root.join("quotas.json")
    }

    pub fn gate_config_path(&self) -> PathBuf {
        self.root.join("gate.json")
    }

    pub fn gate_audit_log_path(&self) -> PathBuf {
        self.logs_dir().join("gate-audit.jsonl")
    }

    pub fn steering_config_path(&self) -> PathBuf {
        self.root.join("steering.json")
    }

    pub fn steering_audit_log_path(&self) -> PathBuf {
        self.logs_dir().join("steering-audit.jsonl")
    }

    pub fn inbox_dir(&self) -> PathBuf {
        self.root.join("inbox")
    }

    pub fn handoff_config_path(&self) -> PathBuf {
        self.root.join("handoff.json")
    }

    pub fn file_preview_config_path(&self) -> PathBuf {
        self.root.join("file-preview.json")
    }

    pub fn claude_statusline_backup_path(&self) -> PathBuf {
        self.root.join("claude-statusline-original.json")
    }

    pub fn antigravity_statusline_backup_path(&self) -> PathBuf {
        self.root.join("antigravity-statusline-original.json")
    }

    pub fn statusline_throttle_path(&self, session_hash_hex: &str) -> PathBuf {
        self.run_dir().join(format!("sl-{session_hash_hex}.state"))
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        for dir in [
            &self.root,
            &self.bin_dir(),
            &self.backups_dir(),
            &self.logs_dir(),
            &self.tls_dir(),
            &self.apns_dir(),
            &self.run_dir(),
        ] {
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)
                .with_context(|| format!("failed to create directory {}", dir.display()))?;
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
                .with_context(|| format!("failed to set 0700 permissions on {}", dir.display()))?;
        }
        Ok(())
    }

    pub fn load_or_create_token(&self) -> Result<String> {
        self.ensure_dirs()?;
        let path = self.token_path();
        if path.exists() {
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600))
                .with_context(|| format!("failed to tighten permissions on {}", path.display()))?;
            let existing = self.read_token()?;
            if !existing.is_empty() {
                return Ok(existing);
            }
        }
        let mut bytes = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut bytes);
        let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        Self::atomic_write(&path, format!("{token}\n").as_bytes(), Some(0o600))?;
        Ok(token)
    }

    pub fn read_token(&self) -> Result<String> {
        let path = self.token_path();
        let raw = fs::read_to_string(&path)
            .with_context(|| format!("failed to read auth token from {}", path.display()))?;
        Ok(raw.trim().to_string())
    }

    pub fn acquire_daemon_lock(&self) -> Result<DaemonLock> {
        self.ensure_dirs()?;
        let path = self.lock_path();
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .mode(0o600)
            .open(&path)
            .with_context(|| format!("failed to open daemon lock {}", path.display()))?;
        // SAFETY: `file` is a valid open file descriptor; `LOCK_EX | LOCK_NB` is non-blocking.
        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc != 0 {
            let err = std::io::Error::last_os_error();
            bail!(
                "another herdall daemon holds {} ({err})",
                path.display()
            );
        }
        Ok(DaemonLock { file })
    }

    pub fn validate_socket_path_len(path: &Path) -> Result<()> {
        let len = path.as_os_str().as_bytes().len();
        if len >= MAX_UDS_PATH_BYTES {
            bail!(
                "Unix socket path is {} bytes (limit < {} for macOS SUN_LEN): {}",
                len,
                MAX_UDS_PATH_BYTES,
                path.display()
            );
        }
        Ok(())
    }

    pub fn write_runtime_meta(&self, meta: &RuntimeMeta) -> Result<()> {
        self.ensure_dirs()?;
        let bytes = serde_json::to_vec_pretty(meta)?;
        Self::atomic_write(&self.runtime_path(), &bytes, Some(0o600))
    }

    pub fn read_runtime_meta(&self) -> Result<RuntimeMeta> {
        let path = self.runtime_path();
        let raw = fs::read_to_string(&path)
            .with_context(|| format!("failed to read runtime metadata {}", path.display()))?;
        serde_json::from_str(&raw)
            .with_context(|| format!("invalid runtime metadata JSON in {}", path.display()))
    }

    pub fn remove_runtime_meta(&self) -> Result<()> {
        let path = self.runtime_path();
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e).with_context(|| format!("failed to remove {}", path.display())),
        }
    }

    /// Atomically writes `contents` to `path`, applying `mode` at temp-file creation time
    /// to avoid any `0644 -> 0600` permission TOCTOU window, and removes the temp file on failure.
    pub fn atomic_write(path: &Path, contents: &[u8], mode: Option<u32>) -> Result<()> {
        let parent = path
            .parent()
            .with_context(|| format!("path has no parent: {}", path.display()))?;
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }

        let mut nonce = [0u8; 8];
        rand::thread_rng().fill_bytes(&mut nonce);
        let suffix: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
        let tmp_name = format!(
            ".{}.tmp.{}",
            path.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
            suffix
        );
        let tmp_path = parent.join(tmp_name);

        let write_result = (|| -> Result<()> {
            let mut opts = OpenOptions::new();
            opts.create_new(true).write(true);
            if let Some(m) = mode {
                opts.mode(m);
            }
            let mut file = opts
                .open(&tmp_path)
                .with_context(|| format!("failed to create temp file {}", tmp_path.display()))?;
            if let Some(m) = mode {
                // Ensure exact bits via fchmod on the open fd even if umask masked bits.
                file.set_permissions(fs::Permissions::from_mode(m))?;
            }
            file.write_all(contents)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp_path, path).with_context(|| {
                format!(
                    "failed to rename {} to {}",
                    tmp_path.display(),
                    path.display()
                )
            })?;
            Ok(())
        })();

        if write_result.is_err() {
            let _ = fs::remove_file(&tmp_path);
        }
        write_result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn ensure_dirs_and_token_lifecycle() {
        let tmp = TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));

        paths.ensure_dirs().unwrap();
        assert!(paths.root.is_dir());
        assert!(paths.bin_dir().is_dir());
        assert!(paths.backups_dir().is_dir());
        assert!(paths.logs_dir().is_dir());
        assert!(paths.run_dir().is_dir());
        let run_mode = fs::metadata(paths.run_dir()).unwrap().permissions().mode() & 0o777;
        assert_eq!(run_mode, 0o700);

        let root_mode = fs::metadata(&paths.root).unwrap().permissions().mode() & 0o777;
        assert_eq!(root_mode, 0o700);

        let token1 = paths.load_or_create_token().unwrap();
        assert_eq!(token1.len(), 64);
        assert!(token1.chars().all(|c| c.is_ascii_hexdigit()));

        let token_mode = fs::metadata(paths.token_path())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(token_mode, 0o600);

        let token2 = paths.load_or_create_token().unwrap();
        assert_eq!(token1, token2);
        assert_eq!(paths.read_token().unwrap(), token1);
    }

    #[test]
    fn daemon_lock_enforces_single_instance() {
        let tmp = TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));

        let lock1 = paths.acquire_daemon_lock().unwrap();
        assert!(paths.acquire_daemon_lock().is_err());
        drop(lock1);

        let _lock2 = paths.acquire_daemon_lock().unwrap();
    }

    #[test]
    fn validates_socket_path_length_for_macos_sun_len() {
        assert!(HerdallPaths::validate_socket_path_len(Path::new("/tmp/herdall.sock")).is_ok());
        let too_long = PathBuf::from(format!("/tmp/{}/herdall.sock", "a".repeat(95)));
        assert!(HerdallPaths::validate_socket_path_len(&too_long).is_err());
    }

    #[test]
    fn runtime_meta_roundtrip_and_cleanup() {
        let tmp = TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let meta = RuntimeMeta {
            pid: 4242,
            port: 7337,
            version: "0.1.0".into(),
            daemon_epoch: "epoch-1".into(),
            tls_port: Some(7338),
            tls_fingerprint: Some("fp-abc".into()),
        };

        paths.write_runtime_meta(&meta).unwrap();
        let mode = fs::metadata(paths.runtime_path())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(paths.read_runtime_meta().unwrap(), meta);

        paths.remove_runtime_meta().unwrap();
        assert!(!paths.runtime_path().exists());
        // Removing again is a no-op
        paths.remove_runtime_meta().unwrap();
    }

    #[test]
    fn atomic_write_cleans_up_temp_file_on_rename_failure() {
        let tmp = TempDir::new().unwrap();
        // Attempting to atomically rename a file over an existing directory fails on Unix.
        let target_dir = tmp.path().join("existing_dir");
        fs::create_dir(&target_dir).unwrap();

        let res = HerdallPaths::atomic_write(&target_dir, b"data", Some(0o600));
        assert!(res.is_err());

        let leftovers: Vec<_> = fs::read_dir(tmp.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp."))
            .collect();
        assert!(leftovers.is_empty(), "temp file leaked: {leftovers:?}");
    }
}
