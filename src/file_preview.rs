use crate::engine::ResolvedSessionFile;
#[cfg(target_os = "macos")]
use crate::git::path_starts_with_ascii_case_insensitive;
use crate::git::read_git_info;
use crate::paths::HerdallPaths;
use crate::redact::redact_file_preview_secrets;
use anyhow::Result;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const MAX_PREVIEW_BYTES: usize = 96 * 1024;
/// Largest image a phone may read. Above it the reply is `image_too_large`.
pub const MAX_PREVIEW_IMAGE_BYTES: u64 = 5 * 1024 * 1024;
/// Raw bytes of one image part. Base64 inside the encrypted frame inside base64 has to stay below
/// the relay's 512 KiB host frame, so one part is never cut (`image_part_fits_the_relay_frame`).
pub const IMAGE_PART_BYTES: usize = 240 * 1024;
pub const MAX_IN_FLIGHT: usize = 2;
pub const TCC_CIRCUIT_BREAKER_TTL: Duration = Duration::from_secs(60);
const SEMAPHORE_ACQUIRE_TIMEOUT: Duration = Duration::from_millis(1_500);
const IO_OP_TIMEOUT: Duration = Duration::from_secs(3);
const BINARY_SNIFF_BYTES: usize = 8192;

const TCC_BLOCKED_MSG: &str =
    "macOS blocked access to this folder. Grant Herdall Files & Folders access in System Settings → Privacy & Security.";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilePreviewMode {
    #[default]
    Off,
    ArtifactsOnly,
    AllTouched,
}

impl FilePreviewMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::ArtifactsOnly => "artifacts_only",
            Self::AllTouched => "all_touched",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilePreviewConfig {
    #[serde(default)]
    pub mode: FilePreviewMode,
    #[serde(default)]
    pub allow_remote: bool,
}

impl FilePreviewConfig {
    pub fn effective_mode_for(&self, is_remote: bool) -> FilePreviewMode {
        if is_remote && !self.allow_remote {
            FilePreviewMode::Off
        } else {
            self.mode
        }
    }
}

pub fn load_file_preview_config(path: &Path) -> FilePreviewConfig {
    let Ok(bytes) = fs::read(path) else {
        return FilePreviewConfig::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

pub fn save_file_preview_config(path: &Path, cfg: &FilePreviewConfig) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(cfg)?;
    HerdallPaths::atomic_write(path, &bytes, Some(0o600))
}

fn default_preview_mode() -> String {
    "auto".to_string()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilePreviewRequest {
    pub path: String,
    #[serde(default = "default_preview_mode")]
    pub mode: String,
    /// Set by clients that can show images. Without it an image gets the same `binary_file` reply
    /// as before images were supported.
    #[serde(default)]
    pub accept_images: bool,
    /// First byte of the wanted image part.
    #[serde(default)]
    pub image_offset: u64,
    /// `FilePreviewImage::tag` of the first part; later parts must come from the same file.
    #[serde(default)]
    pub image_tag: Option<String>,
}

/// One part of an image file. The phone asks for the next one at `offset` + decoded length of `data`
/// until it holds `total_bytes`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilePreviewImage {
    /// `image/png`, `image/jpeg`, `image/gif` or `image/webp`, from the first bytes of the file.
    pub media_type: String,
    pub total_bytes: u64,
    /// Changes when the file changes (size, modification time, inode).
    pub tag: String,
    pub offset: u64,
    /// Standard base64 with padding.
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilePreviewResponse {
    pub ok: bool,
    pub path: String,
    pub display_name: String,
    pub file_class: String,
    pub active_mode: String,
    pub available_modes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    /// Only for clients that sent `accept_images`; `content` is then absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<FilePreviewImage>,
}

impl FilePreviewResponse {
    fn error(
        path: String,
        display_name: String,
        file_class: &str,
        code: &str,
        message: impl Into<String>,
    ) -> Self {
        Self {
            ok: false,
            path,
            display_name,
            file_class: file_class.to_string(),
            active_mode: "content".to_string(),
            available_modes: Vec::new(),
            language: None,
            content: None,
            truncated: false,
            original_bytes: None,
            error_code: Some(code.to_string()),
            error_message: Some(message.into()),
            image: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FilePreviewService {
    semaphore: Arc<tokio::sync::Semaphore>,
    tcc_breaker: Arc<Mutex<HashMap<PathBuf, Instant>>>,
    home_dir: Option<PathBuf>,
}

impl Default for FilePreviewService {
    fn default() -> Self {
        Self::new()
    }
}

enum OpenReadError {
    NotAllowlisted(String),
    BlockedSensitive,
    NotFound,
    PermissionDenied,
    BinaryFile,
    ImageTooLarge(u64),
    ImageChanged,
    Io(String),
}

/// What a client that can show images asked for.
struct ImagePartRequest {
    offset: u64,
    tag: Option<String>,
}

struct OpenedFileData {
    canonical_path: PathBuf,
    raw_text: String,
    image: Option<FilePreviewImage>,
    truncated: bool,
    original_bytes: Option<u64>,
    git_root: Option<PathBuf>,
    project_root_canon: Option<PathBuf>,
}

impl FilePreviewService {
    pub fn new() -> Self {
        Self::with_home_dir(std::env::var_os("HOME").map(PathBuf::from))
    }

    pub fn with_home_dir(home_dir: Option<PathBuf>) -> Self {
        Self {
            semaphore: Arc::new(tokio::sync::Semaphore::new(MAX_IN_FLIGHT)),
            tcc_breaker: Arc::new(Mutex::new(HashMap::new())),
            home_dir,
        }
    }

    pub fn is_tcc_root_blocked(&self, path: &Path) -> bool {
        let Some(root) = tcc_root_for_path(path, self.home_dir.as_deref()) else {
            return false;
        };
        let now = Instant::now();
        let mut guard = self
            .tcc_breaker
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, exp| *exp > now);
        guard.get(&root).is_some_and(|exp| *exp > now)
    }

    fn trip_tcc_breaker(&self, root: PathBuf) {
        let mut guard = self
            .tcc_breaker
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.insert(root, Instant::now() + TCC_CIRCUIT_BREAKER_TTL);
    }

    pub async fn preview(
        &self,
        cfg: &FilePreviewConfig,
        is_remote: bool,
        resolved: Option<ResolvedSessionFile>,
        req: &FilePreviewRequest,
    ) -> FilePreviewResponse {
        let display_name = file_display_name(&req.path);

        // 1. Policy check
        if cfg.mode == FilePreviewMode::Off {
            return FilePreviewResponse::error(
                req.path.clone(),
                display_name,
                "repo",
                "disabled",
                "File preview is turned off in Herdall Host Settings.",
            );
        }
        if is_remote && !cfg.allow_remote {
            return FilePreviewResponse::error(
                req.path.clone(),
                display_name,
                "repo",
                "disabled",
                "Remote file preview is disabled in Herdall Host Settings.",
            );
        }

        // 2. Allowlist & Traversal check
        let Some(resolved) = resolved else {
            return FilePreviewResponse::error(
                req.path.clone(),
                display_name,
                "repo",
                "not_allowlisted",
                "File is not in this session's touched files list.",
            );
        };
        let display_name = file_display_name(&resolved.display_path);

        if has_nul_or_parent_dir(&req.path) || has_nul_or_parent_dir(&resolved.resolved_path) {
            return FilePreviewResponse::error(
                req.path.clone(),
                display_name,
                "repo",
                "not_allowlisted",
                "Path traversal is not permitted.",
            );
        }

        let Some(target_path) = resolve_target_path(
            &resolved.resolved_path,
            resolved.project_root.as_deref(),
            resolved.git_root.as_deref(),
            self.home_dir.as_deref(),
        ) else {
            return FilePreviewResponse::error(
                req.path.clone(),
                display_name,
                "repo",
                "not_allowlisted",
                "File path could not be resolved against an allowed root.",
            );
        };

        if path_has_parent_dir(&target_path) {
            return FilePreviewResponse::error(
                req.path.clone(),
                display_name,
                "repo",
                "not_allowlisted",
                "Path traversal is not permitted.",
            );
        }

        // 3. Classify (anchored to home_dir) & Policy check for ArtifactsOnly
        let pre_file_class =
            classify_path_anchored_to_home(&target_path, self.home_dir.as_deref(), false);
        let artifacts_only = cfg.mode == FilePreviewMode::ArtifactsOnly;
        if artifacts_only && pre_file_class == "repo" {
            return FilePreviewResponse::error(
                req.path.clone(),
                display_name,
                pre_file_class,
                "disabled",
                "Only artifacts and plans are enabled for preview in Herdall Host Settings.",
            );
        }

        // 4. Full-Path Sensitive Blocklist (checked BEFORE open)
        if is_sensitive_path(&target_path) {
            return FilePreviewResponse::error(
                req.path.clone(),
                display_name,
                pre_file_class,
                "blocked_sensitive",
                "This file may contain sensitive credentials and cannot be previewed.",
            );
        }

        // 4.5. 60s Per-TCC-Root Circuit Breaker (checked BEFORE touching disk)
        let tcc_root = tcc_root_for_path(&target_path, self.home_dir.as_deref());
        if tcc_root.is_some() && self.is_tcc_root_blocked(&target_path) {
            return FilePreviewResponse::error(
                req.path.clone(),
                display_name,
                pre_file_class,
                "tcc_blocked",
                TCC_BLOCKED_MSG,
            );
        }

        // Bounded concurrency guard
        let _permit = match tokio::time::timeout(
            SEMAPHORE_ACQUIRE_TIMEOUT,
            self.semaphore.clone().acquire_owned(),
        )
        .await
        {
            Ok(Ok(permit)) => permit,
            _ => {
                return FilePreviewResponse::error(
                    req.path.clone(),
                    display_name,
                    pre_file_class,
                    "timeout",
                    "File preview worker is busy. Try again shortly.",
                );
            }
        };

        // 5 & 6. Hardened Open, Canonical FD Containment, Binary Check & 96 KiB UTF-8 Read
        let target_clone = target_path.clone();
        let project_root_opt = resolved.project_root.clone().map(PathBuf::from);
        let git_root_opt = resolved.git_root.clone().map(PathBuf::from);
        let home_dir_opt = self.home_dir.clone();
        let is_repo = pre_file_class == "repo";
        let image_request = req.accept_images.then(|| ImagePartRequest {
            offset: req.image_offset,
            tag: req.image_tag.clone(),
        });

        let read_outcome = tokio::time::timeout(
            IO_OP_TIMEOUT,
            tokio::task::spawn_blocking(move || {
                open_verify_and_read(
                    &target_clone,
                    project_root_opt.as_deref(),
                    git_root_opt.as_deref(),
                    home_dir_opt.as_deref(),
                    is_repo,
                    artifacts_only,
                    image_request,
                )
            }),
        )
        .await;

        let opened = match read_outcome {
            Err(_) => {
                if let Some(root) = tcc_root {
                    self.trip_tcc_breaker(root);
                    return FilePreviewResponse::error(
                        req.path.clone(),
                        display_name,
                        pre_file_class,
                        "tcc_blocked",
                        TCC_BLOCKED_MSG,
                    );
                }
                return FilePreviewResponse::error(
                    req.path.clone(),
                    display_name,
                    pre_file_class,
                    "timeout",
                    "Timed out while reading file.",
                );
            }
            Ok(Err(_)) => {
                return FilePreviewResponse::error(
                    req.path.clone(),
                    display_name,
                    pre_file_class,
                    "io_error",
                    "File preview worker failed unexpectedly.",
                );
            }
            Ok(Ok(Err(err))) => match err {
                OpenReadError::NotAllowlisted(msg) => {
                    return FilePreviewResponse::error(
                        req.path.clone(),
                        display_name,
                        pre_file_class,
                        "not_allowlisted",
                        msg,
                    );
                }
                OpenReadError::BlockedSensitive => {
                    return FilePreviewResponse::error(
                        req.path.clone(),
                        display_name,
                        pre_file_class,
                        "blocked_sensitive",
                        "This file may contain sensitive credentials and cannot be previewed.",
                    );
                }
                OpenReadError::NotFound => {
                    return FilePreviewResponse::error(
                        req.path.clone(),
                        display_name,
                        pre_file_class,
                        "not_found",
                        "File no longer exists on disk.",
                    );
                }
                OpenReadError::PermissionDenied => {
                    if let Some(root) = tcc_root {
                        self.trip_tcc_breaker(root);
                        return FilePreviewResponse::error(
                            req.path.clone(),
                            display_name,
                            pre_file_class,
                            "tcc_blocked",
                            TCC_BLOCKED_MSG,
                        );
                    }
                    return FilePreviewResponse::error(
                        req.path.clone(),
                        display_name,
                        pre_file_class,
                        "permission_denied",
                        "Permission denied while reading file.",
                    );
                }
                OpenReadError::BinaryFile => {
                    return FilePreviewResponse::error(
                        req.path.clone(),
                        display_name,
                        pre_file_class,
                        "binary_file",
                        "Binary files cannot be previewed.",
                    );
                }
                OpenReadError::ImageTooLarge(size) => {
                    let mut response = FilePreviewResponse::error(
                        req.path.clone(),
                        display_name,
                        pre_file_class,
                        "image_too_large",
                        "This image is too large to preview.",
                    );
                    response.original_bytes = Some(size);
                    return response;
                }
                OpenReadError::ImageChanged => {
                    return FilePreviewResponse::error(
                        req.path.clone(),
                        display_name,
                        pre_file_class,
                        "file_changed",
                        "The file changed while it was being read.",
                    );
                }
                OpenReadError::Io(msg) => {
                    return FilePreviewResponse::error(
                        req.path.clone(),
                        display_name,
                        pre_file_class,
                        "io_error",
                        msg,
                    );
                }
            },
            Ok(Ok(Ok(data))) => data,
        };

        // Re-verify file_class against the canonical F_GETPATH path anchored to home_dir.
        let file_class =
            classify_path_anchored_to_home(&opened.canonical_path, self.home_dir.as_deref(), true);
        if artifacts_only && file_class == "repo" {
            return FilePreviewResponse::error(
                req.path.clone(),
                display_name,
                file_class,
                "disabled",
                "Only artifacts and plans are enabled for preview in Herdall Host Settings.",
            );
        }

        // An image has no text and no diff.
        if let Some(image) = opened.image {
            return FilePreviewResponse {
                ok: true,
                path: req.path.clone(),
                display_name,
                file_class: file_class.to_string(),
                active_mode: "content".to_string(),
                available_modes: vec!["content".to_string()],
                language: None,
                content: None,
                truncated: false,
                original_bytes: Some(image.total_bytes),
                error_code: None,
                error_message: None,
                image: Some(image),
            };
        }

        // 7. Mode & available_modes resolution
        let ext = opened
            .canonical_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase());
        let is_doc_ext = matches!(ext.as_deref(), Some("md" | "markdown" | "html" | "htm"));
        let is_html = matches!(ext.as_deref(), Some("html" | "htm"));
        let language = ext.as_deref().and_then(infer_language).map(str::to_string);

        let available_modes: Vec<String> = if file_class != "repo" {
            vec!["content".to_string()]
        } else if is_doc_ext {
            vec!["content".to_string(), "diff".to_string()]
        } else {
            vec!["diff".to_string(), "content".to_string()]
        };

        let requested_mode = req.mode.trim().to_ascii_lowercase();
        let is_auto = requested_mode.is_empty() || requested_mode == "auto";
        let mut active_mode = if file_class != "repo" || requested_mode == "content" {
            "content".to_string()
        } else if requested_mode == "diff" {
            "diff".to_string()
        } else if is_doc_ext {
            "content".to_string()
        } else {
            "diff".to_string()
        };

        // 8. Hardened git diff (NEVER --no-index) or content
        let mut truncated = opened.truncated;
        let mut original_bytes = opened.original_bytes;

        let raw_output = if active_mode == "diff" {
            // Prefer the worktree/project root that actually contains `canonical_path`
            // (so git worktrees run `git diff` inside the worktree checkout, not the main repo root).
            let git_dir = opened
                .project_root_canon
                .as_deref()
                .filter(|pr| opened.canonical_path.starts_with(pr) && pr.join(".git").exists())
                .or_else(|| {
                    opened
                        .git_root
                        .as_deref()
                        .filter(|gr| opened.canonical_path.starts_with(gr))
                })
                .or_else(|| {
                    opened
                        .project_root_canon
                        .as_deref()
                        .filter(|pr| opened.canonical_path.starts_with(pr))
                });
            let rel_for_diff = git_dir
                .and_then(|root| opened.canonical_path.strip_prefix(root).ok())
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| display_name.clone());

            match compute_hardened_diff(git_dir, &rel_for_diff, &opened.raw_text).await {
                DiffOutcome::Diff(diff_text) => diff_text,
                DiffOutcome::TrackedClean => {
                    if is_auto {
                        active_mode = "content".to_string();
                        opened.raw_text
                    } else {
                        String::new()
                    }
                }
            }
        } else {
            opened.raw_text
        };

        let strip_large_data_uris = !(active_mode == "content" && is_html);
        let redacted = redact_file_preview_secrets(&raw_output, strip_large_data_uris);

        let final_content = if redacted.len() > MAX_PREVIEW_BYTES {
            truncated = true;
            if original_bytes.is_none() {
                original_bytes = Some(redacted.len() as u64);
            }
            truncate_str_to_max_bytes(&redacted, MAX_PREVIEW_BYTES).to_string()
        } else {
            redacted
        };

        FilePreviewResponse {
            ok: true,
            path: req.path.clone(),
            display_name,
            file_class: file_class.to_string(),
            active_mode,
            available_modes,
            language,
            content: Some(final_content),
            truncated,
            original_bytes,
            error_code: None,
            error_message: None,
            image: None,
        }
    }
}

enum DiffOutcome {
    Diff(String),
    TrackedClean,
}

async fn run_git_command(git_root: &Path, args: &[&str]) -> Option<std::process::Output> {
    let mut cmd = tokio::process::Command::new("git");
    cmd.arg("--no-pager")
        .args(["-c", "diff.external="])
        .args(args)
        .current_dir(git_root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_LITERAL_PATHSPECS", "1")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    tokio::time::timeout(IO_OP_TIMEOUT, cmd.output())
        .await
        .ok()
        .and_then(Result::ok)
}

async fn compute_hardened_diff(
    git_dir: Option<&Path>,
    rel_path: &str,
    verified_file_text: &str,
) -> DiffOutcome {
    if let Some(root) = git_dir {
        if root.join(".git").exists() {
            let ls = run_git_command(
                root,
                &[
                    "-c",
                    "core.fsmonitor=false",
                    "ls-files",
                    "--error-unmatch",
                    "--",
                    rel_path,
                ],
            )
            .await;

            if ls.is_some_and(|out| out.status.success()) {
                // Tracked file: check working-tree diff, then staged (--cached) diff
                if let Some(out) = run_git_command(
                    root,
                    &[
                        "-c",
                        "core.fsmonitor=false",
                        "diff",
                        "--no-color",
                        "--no-ext-diff",
                        "--no-textconv",
                        "--",
                        rel_path,
                    ],
                )
                .await
                {
                    if out.status.success() && !out.stdout.is_empty() {
                        return DiffOutcome::Diff(String::from_utf8_lossy(&out.stdout).into_owned());
                    }
                }
                if let Some(out) = run_git_command(
                    root,
                    &[
                        "-c",
                        "core.fsmonitor=false",
                        "diff",
                        "--cached",
                        "--no-color",
                        "--no-ext-diff",
                        "--no-textconv",
                        "--",
                        rel_path,
                    ],
                )
                .await
                {
                    if out.status.success() && !out.stdout.is_empty() {
                        return DiffOutcome::Diff(String::from_utf8_lossy(&out.stdout).into_owned());
                    }
                }
                return DiffOutcome::TrackedClean;
            }
        }
    }

    // Untracked file (or non-git directory): NEVER invoke `git diff --no-index`.
    // Synthesize a clean unified `+` diff directly from the already-verified fd text.
    DiffOutcome::Diff(synthesize_added_file_diff(rel_path, verified_file_text))
}

fn synthesize_added_file_diff(rel_path: &str, text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return format!("--- /dev/null\n+++ b/{rel_path}\n");
    }
    let mut out = String::with_capacity(text.len() + 64);
    out.push_str("--- /dev/null\n");
    out.push_str(&format!("+++ b/{rel_path}\n"));
    out.push_str(&format!("@@ -0,0 +1,{} @@\n", lines.len()));
    for line in lines {
        out.push('+');
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn open_verify_and_read(
    target_path: &Path,
    project_root: Option<&Path>,
    git_root: Option<&Path>,
    home_dir: Option<&Path>,
    is_repo: bool,
    artifacts_only: bool,
    image_request: Option<ImagePartRequest>,
) -> std::result::Result<OpenedFileData, OpenReadError> {
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(target_path)
        .map_err(|e| {
            if e.raw_os_error() == Some(libc::ELOOP) {
                OpenReadError::NotAllowlisted("Symlinks cannot be previewed.".to_string())
            } else {
                match e.kind() {
                    std::io::ErrorKind::NotFound => OpenReadError::NotFound,
                    std::io::ErrorKind::PermissionDenied => OpenReadError::PermissionDenied,
                    _ => OpenReadError::Io(format!("Failed to open file: {e}")),
                }
            }
        })?;

    let meta = file
        .metadata()
        .map_err(|e| OpenReadError::Io(format!("Failed to stat file: {e}")))?;
    if !meta.file_type().is_file() {
        return Err(OpenReadError::NotAllowlisted(
            "Only regular files can be previewed.".to_string(),
        ));
    }

    let canonical_path = canonical_path_from_fd(file.as_raw_fd()).map_err(|e| {
        OpenReadError::Io(format!("Failed to resolve canonical file descriptor path: {e}"))
    })?;

    // Re-check sensitive blocklist on the canonical real path!
    if is_sensitive_path(&canonical_path) {
        return Err(OpenReadError::BlockedSensitive);
    }

    let project_root_canon = if artifacts_only {
        None
    } else {
        project_root.and_then(|p| fs::canonicalize(p).ok())
    };
    let mut git_root_canon = if artifacts_only {
        None
    } else {
        git_root.and_then(|p| fs::canonicalize(p).ok())
    };

    if !is_contained_in_allowed_roots(
        &canonical_path,
        project_root_canon.as_deref(),
        git_root_canon.as_deref(),
        home_dir,
    ) {
        return Err(OpenReadError::NotAllowlisted(
            "Resolved file path escapes allowed project or artifact roots.".to_string(),
        ));
    }

    if is_repo && git_root_canon.is_none() {
        if let Some(parent) = canonical_path.parent() {
            git_root_canon = read_git_info(parent)
                .0
                .and_then(|g| fs::canonicalize(g).ok());
        }
    }

    // Only after every check above, and only for a client that can show it.
    if let Some(request) = image_request {
        if let Some(image) = read_image_part(&file, &meta, &request)? {
            return Ok(OpenedFileData {
                canonical_path,
                raw_text: String::new(),
                image: Some(image),
                truncated: false,
                original_bytes: None,
                git_root: git_root_canon,
                project_root_canon,
            });
        }
    }

    // Read up to MAX_PREVIEW_BYTES + 1 bytes from the already-opened fd
    let mut buf = Vec::with_capacity(MAX_PREVIEW_BYTES.min(meta.len() as usize) + 1);
    let mut chunk = [0u8; 8192];
    while buf.len() <= MAX_PREVIEW_BYTES {
        let remaining = (MAX_PREVIEW_BYTES + 1) - buf.len();
        let to_read = remaining.min(chunk.len());
        match file.read(&mut chunk[..to_read]) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(e) => return Err(OpenReadError::Io(format!("Failed to read file: {e}"))),
        }
    }

    let sniff_len = buf.len().min(BINARY_SNIFF_BYTES);
    if buf[..sniff_len].contains(&0u8) {
        return Err(OpenReadError::BinaryFile);
    }

    let truncated = buf.len() > MAX_PREVIEW_BYTES || meta.len() > MAX_PREVIEW_BYTES as u64;
    let original_bytes = truncated.then_some(meta.len());
    let slice = if buf.len() > MAX_PREVIEW_BYTES {
        utf8_safe_prefix(&buf, MAX_PREVIEW_BYTES)
    } else {
        &buf[..]
    };
    let raw_text = String::from_utf8_lossy(slice).into_owned();

    Ok(OpenedFileData {
        canonical_path,
        raw_text,
        image: None,
        truncated,
        original_bytes,
        git_root: git_root_canon,
        project_root_canon,
    })
}

/// The kinds a phone can show, told by the first bytes and never by the name. SVG is text.
fn image_media_type(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if head.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if head.len() >= 12 && head.starts_with(b"RIFF") && &head[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

fn image_tag(meta: &fs::Metadata) -> String {
    let mut hasher = Sha256::new();
    for part in [
        meta.dev() as i128,
        meta.ino() as i128,
        meta.size() as i128,
        meta.mtime() as i128,
        meta.mtime_nsec() as i128,
    ] {
        hasher.update(part.to_be_bytes());
    }
    hasher.finalize()[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn read_full_at(file: &fs::File, len: usize, offset: u64) -> std::io::Result<Vec<u8>> {
    let mut buf = vec![0u8; len];
    let mut filled = 0;
    while filled < len {
        match file.read_at(&mut buf[filled..], offset + filled as u64) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    buf.truncate(filled);
    Ok(buf)
}

/// `Ok(None)` when the file is not an image. The already verified descriptor is used throughout, so
/// nothing is opened by name again.
fn read_image_part(
    file: &fs::File,
    meta: &fs::Metadata,
    request: &ImagePartRequest,
) -> std::result::Result<Option<FilePreviewImage>, OpenReadError> {
    let io_error = |e: std::io::Error| OpenReadError::Io(format!("Failed to read file: {e}"));
    let head = read_full_at(file, BINARY_SNIFF_BYTES, 0).map_err(io_error)?;
    // Every real image has a zero byte near its start. A file without one is text, and text only
    // leaves with its secrets redacted.
    let Some(media_type) = image_media_type(&head).filter(|_| head.contains(&0)) else {
        // The first part was an image, this file is not one any more.
        return if request.offset > 0 || request.tag.is_some() {
            Err(OpenReadError::ImageChanged)
        } else {
            Ok(None)
        };
    };
    let total = meta.len();
    if total > MAX_PREVIEW_IMAGE_BYTES {
        return Err(OpenReadError::ImageTooLarge(total));
    }
    let tag = image_tag(meta);
    let is_same_file = match request.tag.as_deref() {
        Some(expected) => expected == tag,
        None => request.offset == 0,
    };
    if !is_same_file || request.offset >= total {
        return Err(OpenReadError::ImageChanged);
    }
    let wanted = (total - request.offset).min(IMAGE_PART_BYTES as u64) as usize;
    let bytes = read_full_at(file, wanted, request.offset).map_err(io_error)?;
    let after = file.metadata().map_err(io_error)?;
    if bytes.len() != wanted || image_tag(&after) != tag {
        return Err(OpenReadError::ImageChanged);
    }
    Ok(Some(FilePreviewImage {
        media_type: media_type.to_string(),
        total_bytes: total,
        tag,
        offset: request.offset,
        data: base64::engine::general_purpose::STANDARD.encode(bytes),
    }))
}

#[cfg(target_os = "macos")]
pub(crate) fn canonical_path_from_fd(fd: std::os::fd::RawFd) -> std::io::Result<PathBuf> {
    let mut buf = [0u8; libc::PATH_MAX as usize];
    // SAFETY: `fd` is an open file descriptor owned by `File`; `buf` has size `PATH_MAX` as required by `F_GETPATH`.
    let rc = unsafe { libc::fcntl(fd, libc::F_GETPATH, buf.as_mut_ptr()) };
    if rc == -1 {
        return Err(std::io::Error::last_os_error());
    }
    let nul_pos = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let os_str = <std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(&buf[..nul_pos]);
    Ok(PathBuf::from(os_str))
}

/// Rejects Linux `/proc/self/fd` paths suffixed with `" (deleted)"` so unlinked sensitive files
/// (e.g. `.env (deleted)` or `id_rsa.pem (deleted)`) can never bypass `is_sensitive_path` extension checks.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn reject_linux_deleted_fd_path(path: &Path) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    if path.as_os_str().as_bytes().ends_with(b" (deleted)") {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "file was unlinked after open",
        ));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
pub(crate) fn canonical_path_from_fd(fd: std::os::fd::RawFd) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let raw = fs::read_link(format!("/proc/self/fd/{fd}"))?;
    reject_linux_deleted_fd_path(&raw)?;
    let mut st = std::mem::MaybeUninit::<libc::stat>::zeroed();
    // SAFETY: `fd` is an open file descriptor owned by `File`; `st` is valid writable memory for `fstat`.
    let rc = unsafe { libc::fstat(fd, st.as_mut_ptr()) };
    if rc != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `fstat` succeeded (rc == 0) so `st` is initialized.
    let fd_stat = unsafe { st.assume_init() };
    let path_meta = fs::symlink_metadata(&raw)?;
    if path_meta.dev() != fd_stat.st_dev || path_meta.ino() != fd_stat.st_ino {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "file descriptor inode mismatch after open",
        ));
    }
    Ok(raw)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub(crate) fn canonical_path_from_fd(_fd: std::os::fd::RawFd) -> std::io::Result<PathBuf> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "canonical fd path lookup unsupported on this platform",
    ))
}

fn classify_path_anchored_to_home(
    path: &Path,
    home_dir: Option<&Path>,
    canonicalize_roots: bool,
) -> &'static str {
    let Some(home) = home_dir else {
        return "repo";
    };

    let resolve_root = |p: PathBuf| -> Option<PathBuf> {
        if canonicalize_roots {
            fs::canonicalize(p).ok()
        } else {
            Some(p)
        }
    };

    let strip_home_root = |p: &Path, root: &Path| -> Option<Vec<String>> {
        if let Ok(rel) = p.strip_prefix(root) {
            return Some(
                rel.components()
                    .filter_map(|c| match c {
                        Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                        _ => None,
                    })
                    .collect(),
            );
        }
        #[cfg(target_os = "macos")]
        {
            if let Ok(stripped) = root.strip_prefix("/") {
                let private_root = Path::new("/private").join(stripped);
                if let Ok(rel) = p.strip_prefix(&private_root) {
                    return Some(
                        rel.components()
                            .filter_map(|c| match c {
                                Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                                _ => None,
                            })
                            .collect(),
                    );
                }
            }
        }
        None
    };

    // ~/.claude/plans/<file...>
    if let Some(plans_root) = resolve_root(home.join(".claude").join("plans")) {
        if let Some(rel) = strip_home_root(path, &plans_root) {
            if !rel.is_empty() {
                return "plan";
            }
        }
    }

    // ~/.claude/projects/<single_segment>/memory/<file...>
    if let Some(projects_root) = resolve_root(home.join(".claude").join("projects")) {
        if let Some(rel) = strip_home_root(path, &projects_root) {
            if rel.len() >= 3 && rel[1].eq_ignore_ascii_case("memory") {
                return "memory";
            }
        }
    }

    // ~/.gemini/antigravity*/brain/<file...>
    if let Some(gemini_root) = resolve_root(home.join(".gemini")) {
        if let Some(rel) = strip_home_root(path, &gemini_root) {
            if rel.len() >= 3
                && rel[0].to_ascii_lowercase().starts_with("antigravity")
                && rel[1].eq_ignore_ascii_case("brain")
            {
                return "artifact";
            }
        }
    }

    "repo"
}

fn is_contained_in_allowed_roots(
    canonical_path: &Path,
    project_root_canon: Option<&Path>,
    git_root_canon: Option<&Path>,
    home_dir: Option<&Path>,
) -> bool {
    if let Some(root) = project_root_canon {
        if canonical_path.starts_with(root) {
            return true;
        }
    }
    if let Some(root) = git_root_canon {
        if canonical_path.starts_with(root) {
            return true;
        }
    }
    let Some(home) = home_dir else {
        return false;
    };

    // ~/.claude/plans/<file...>
    if let Ok(plans_root) = fs::canonicalize(home.join(".claude").join("plans")) {
        if let Ok(rel) = canonical_path.strip_prefix(&plans_root) {
            if rel.components().next().is_some() {
                return true;
            }
        }
    }

    // ~/.claude/projects/<any_single_segment>/memory/<file...>
    if let Ok(projects_root) = fs::canonicalize(home.join(".claude").join("projects")) {
        if let Ok(rel) = canonical_path.strip_prefix(&projects_root) {
            let mut comps = rel.components();
            let first = comps.next();
            let second = comps.next();
            let has_child = comps.next().is_some();
            if matches!(first, Some(Component::Normal(_)))
                && matches!(second, Some(Component::Normal(s)) if s == "memory")
                && has_child
            {
                return true;
            }
        }
    }

    // ~/.gemini/antigravity*/brain/<file...>
    if let Ok(gemini_root) = fs::canonicalize(home.join(".gemini")) {
        if let Ok(rel) = canonical_path.strip_prefix(&gemini_root) {
            let mut comps = rel.components();
            let first = comps.next();
            let second = comps.next();
            let has_child = comps.next().is_some();
            let first_matches = matches!(
                first,
                Some(Component::Normal(s)) if s.to_string_lossy().to_ascii_lowercase().starts_with("antigravity")
            );
            let second_matches = matches!(second, Some(Component::Normal(s)) if s == "brain");
            if first_matches && second_matches && has_child {
                return true;
            }
        }
    }

    false
}

fn tcc_root_for_path(path: &Path, home_dir: Option<&Path>) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let home = home_dir?;
        let protected = [
            home.join("Desktop"),
            home.join("Documents"),
            home.join("Downloads"),
            home.join("Library").join("Mobile Documents"),
        ];
        for root in protected {
            if path_starts_with_ascii_case_insensitive(path, &root) {
                return Some(root);
            }
            if let Ok(stripped) = root.strip_prefix("/") {
                let private_root = Path::new("/private").join(stripped);
                if path_starts_with_ascii_case_insensitive(path, &private_root) {
                    return Some(root);
                }
            }
        }
        None
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (path, home_dir);
        None
    }
}

fn has_nul_or_parent_dir(raw: &str) -> bool {
    if raw.contains('\0') {
        return true;
    }
    path_has_parent_dir(Path::new(raw))
}

fn path_has_parent_dir(path: &Path) -> bool {
    path.components()
        .any(|c| matches!(c, Component::ParentDir))
}

fn resolve_target_path(
    raw: &str,
    project_root: Option<&str>,
    git_root: Option<&str>,
    home_dir: Option<&Path>,
) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        let home = home_dir?;
        return Some(home.join(rest));
    }
    let p = Path::new(trimmed);
    if p.is_absolute() {
        return Some(p.to_path_buf());
    }
    let base = project_root.or(git_root)?.trim();
    if base.is_empty() || !Path::new(base).is_absolute() {
        return None;
    }
    Some(Path::new(base).join(p))
}

pub(crate) fn is_sensitive_path(path: &Path) -> bool {
    for comp in path.components() {
        if let Component::Normal(os_name) = comp {
            let name = os_name.to_string_lossy().to_ascii_lowercase();
            if matches!(
                name.as_str(),
                ".herdall" | ".aws" | ".ssh" | ".kube" | ".gnupg" | ".netrc" | ".git"
            ) {
                return true;
            }
        }
    }

    let Some(file_name) = path.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()) else {
        return false;
    };

    if file_name == ".env"
        || file_name.starts_with(".env.")
        || file_name == "id_rsa"
        || file_name.starts_with("id_rsa.")
        || file_name == "id_ed25519"
        || file_name.starts_with("id_ed25519.")
        || file_name == "credentials"
        || file_name.starts_with("credentials.")
        || file_name.contains("secret")
        || file_name.ends_with(".tfstate")
        || file_name.contains(".tfstate.")
    {
        return true;
    }

    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        let low_ext = ext.to_ascii_lowercase();
        if matches!(
            low_ext.as_str(),
            "p8" | "pem" | "key" | "p12" | "pfx" | "jks" | "keystore" | "tfstate"
        ) {
            return true;
        }
    }

    false
}

fn utf8_safe_prefix(bytes: &[u8], max_bytes: usize) -> &[u8] {
    if bytes.len() <= max_bytes {
        return bytes;
    }
    let mut end = max_bytes;
    // Walk back up to 3 bytes if `end` sits inside a multi-byte UTF-8 sequence.
    let min_end = max_bytes.saturating_sub(3);
    while end > min_end && std::str::from_utf8(&bytes[..end]).is_err() {
        // Only walk back over trailing continuation bytes or incomplete lead bytes
        let b = bytes[end - 1];
        if (b & 0xC0) == 0x80 || (b & 0x80) != 0 {
            end -= 1;
        } else {
            break;
        }
    }
    &bytes[..end]
}

fn truncate_str_to_max_bytes(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn file_display_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.to_string())
}

fn infer_language(ext: &str) -> Option<&'static str> {
    match ext {
        "md" | "markdown" => Some("markdown"),
        "html" | "htm" => Some("html"),
        "rs" => Some("rust"),
        "swift" => Some("swift"),
        "kt" | "kts" => Some("kotlin"),
        "ts" => Some("typescript"),
        "tsx" => Some("tsx"),
        "js" | "mjs" | "cjs" => Some("javascript"),
        "jsx" => Some("jsx"),
        "json" => Some("json"),
        "yaml" | "yml" => Some("yaml"),
        "toml" => Some("toml"),
        "py" => Some("python"),
        "sh" | "bash" | "zsh" => Some("shell"),
        "go" => Some("go"),
        "java" => Some("java"),
        "c" | "h" => Some("c"),
        "cc" | "cpp" | "cxx" | "hpp" => Some("cpp"),
        "css" => Some("css"),
        "sql" => Some("sql"),
        "xml" => Some("xml"),
        "txt" => Some("text"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::{symlink, PermissionsExt};
    use std::process::Command as StdCommand;
    use tempfile::TempDir;

    fn req(path: &str, mode: &str) -> FilePreviewRequest {
        FilePreviewRequest {
            path: path.to_string(),
            mode: mode.to_string(),
            ..FilePreviewRequest::default()
        }
    }

    fn resolved(
        path: &str,
        project_root: Option<&Path>,
        git_root: Option<&Path>,
    ) -> ResolvedSessionFile {
        ResolvedSessionFile {
            resolved_path: path.to_string(),
            display_path: path.to_string(),
            project_root: project_root.map(|p| p.to_string_lossy().into_owned()),
            git_root: git_root.map(|p| p.to_string_lossy().into_owned()),
        }
    }

    #[test]
    fn config_persistence_roundtrip_0600_and_corrupt_fallback() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("file-preview.json");

        // Missing file -> default (Off, allow_remote: false)
        assert_eq!(load_file_preview_config(&path), FilePreviewConfig::default());

        let cfg = FilePreviewConfig {
            mode: FilePreviewMode::AllTouched,
            allow_remote: true,
        };
        save_file_preview_config(&path, &cfg).unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(load_file_preview_config(&path), cfg);

        // Corrupt JSON -> default
        fs::write(&path, b"{not valid json").unwrap();
        assert_eq!(load_file_preview_config(&path), FilePreviewConfig::default());
    }

    #[tokio::test]
    async fn policy_modes_off_artifacts_only_and_remote_gate() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let repo = tmp.path().join("repo");
        let plan_dir = home.join(".claude").join("plans");
        fs::create_dir_all(&repo).unwrap();
        fs::create_dir_all(&plan_dir).unwrap();

        let repo_file = repo.join("main.rs");
        let plan_file = plan_dir.join("rollout.md");
        fs::write(&repo_file, "fn main() {}\n").unwrap();
        fs::write(&plan_file, "# Plan\n").unwrap();

        let svc = FilePreviewService::with_home_dir(Some(home));

        // 1. Off -> disabled
        let off_cfg = FilePreviewConfig {
            mode: FilePreviewMode::Off,
            allow_remote: true,
        };
        let r_off = svc
            .preview(
                &off_cfg,
                false,
                Some(resolved(&plan_file.to_string_lossy(), Some(&repo), None)),
                &req(&plan_file.to_string_lossy(), "auto"),
            )
            .await;
        assert!(!r_off.ok);
        assert_eq!(r_off.error_code.as_deref(), Some("disabled"));

        // 2. ArtifactsOnly -> allows plan, rejects repo with disabled
        let art_cfg = FilePreviewConfig {
            mode: FilePreviewMode::ArtifactsOnly,
            allow_remote: false,
        };
        let r_plan = svc
            .preview(
                &art_cfg,
                false,
                Some(resolved(&plan_file.to_string_lossy(), Some(&repo), None)),
                &req(&plan_file.to_string_lossy(), "auto"),
            )
            .await;
        assert!(r_plan.ok, "expected plan ok, got {r_plan:?}");
        assert_eq!(r_plan.file_class, "plan");

        let r_repo = svc
            .preview(
                &art_cfg,
                false,
                Some(resolved("main.rs", Some(&repo), None)),
                &req("main.rs", "auto"),
            )
            .await;
        assert!(!r_repo.ok);
        assert_eq!(r_repo.error_code.as_deref(), Some("disabled"));

        // 3. allow_remote: false rejects remote even when mode is AllTouched
        let local_only = FilePreviewConfig {
            mode: FilePreviewMode::AllTouched,
            allow_remote: false,
        };
        let r_remote = svc
            .preview(
                &local_only,
                true,
                Some(resolved("main.rs", Some(&repo), None)),
                &req("main.rs", "auto"),
            )
            .await;
        assert!(!r_remote.ok);
        assert_eq!(r_remote.error_code.as_deref(), Some("disabled"));
    }

    #[tokio::test]
    async fn allowlist_traversal_direct_symlink_and_intermediate_dir_symlink_escape_rejected() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let repo = tmp.path().join("repo");
        let outside = tmp.path().join("outside");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&repo).unwrap();
        fs::create_dir_all(&outside).unwrap();

        let outside_file = outside.join("outside_note.txt");
        fs::write(&outside_file, "outside data\n").unwrap();

        let direct_link = repo.join("link.txt");
        symlink(&outside_file, &direct_link).unwrap();

        let escape_dir = repo.join("escape_dir");
        symlink(&outside, &escape_dir).unwrap();

        let cfg = FilePreviewConfig {
            mode: FilePreviewMode::AllTouched,
            allow_remote: true,
        };
        let svc = FilePreviewService::with_home_dir(Some(home));

        // 1. Not in session allowlist
        let r_none = svc.preview(&cfg, false, None, &req("main.rs", "auto")).await;
        assert!(!r_none.ok);
        assert_eq!(r_none.error_code.as_deref(), Some("not_allowlisted"));

        // 2. `..` traversal
        let r_trav = svc
            .preview(
                &cfg,
                false,
                Some(resolved("../outside/outside_note.txt", Some(&repo), None)),
                &req("../outside/outside_note.txt", "auto"),
            )
            .await;
        assert!(!r_trav.ok);
        assert_eq!(r_trav.error_code.as_deref(), Some("not_allowlisted"));

        // 3. Direct symlink rejected via O_NOFOLLOW
        let r_sym = svc
            .preview(
                &cfg,
                false,
                Some(resolved("link.txt", Some(&repo), None)),
                &req("link.txt", "auto"),
            )
            .await;
        assert!(!r_sym.ok);
        assert_eq!(r_sym.error_code.as_deref(), Some("not_allowlisted"));

        // 4. Intermediate directory symlink escaping project_root rejected via F_GETPATH / realpath
        let r_dir_sym = svc
            .preview(
                &cfg,
                false,
                Some(resolved("escape_dir/outside_note.txt", Some(&repo), None)),
                &req("escape_dir/outside_note.txt", "auto"),
            )
            .await;
        assert!(!r_dir_sym.ok);
        assert_eq!(r_dir_sym.error_code.as_deref(), Some("not_allowlisted"));
    }

    #[tokio::test]
    async fn fifo_rejected_non_blockingly_without_hanging() {
        let tmp = TempDir::new().unwrap();
        let repo = tmp.path().join("repo");
        fs::create_dir_all(&repo).unwrap();
        let fifo_path = repo.join("pipe.txt");
        let c_path = std::ffi::CString::new(fifo_path.to_str().unwrap()).unwrap();
        // SAFETY: valid NUL-terminated path for mkfifo.
        let rc = unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) };
        assert_eq!(rc, 0, "mkfifo failed");

        let cfg = FilePreviewConfig {
            mode: FilePreviewMode::AllTouched,
            allow_remote: true,
        };
        let svc = FilePreviewService::with_home_dir(Some(tmp.path().to_path_buf()));

        let res = tokio::time::timeout(
            Duration::from_secs(2),
            svc.preview(
                &cfg,
                false,
                Some(resolved("pipe.txt", Some(&repo), None)),
                &req("pipe.txt", "content"),
            ),
        )
        .await
        .expect("FIFO preview must not hang!");
        assert!(!res.ok);
        assert_eq!(res.error_code.as_deref(), Some("not_allowlisted"));
    }

    #[tokio::test]
    async fn sensitive_blocklist_rejects_credential_files() {
        let tmp = TempDir::new().unwrap();
        let repo = tmp.path().join("repo");
        fs::create_dir_all(repo.join(".herdall")).unwrap();
        fs::create_dir_all(repo.join(".aws")).unwrap();
        fs::create_dir_all(repo.join(".ssh")).unwrap();
        fs::create_dir_all(repo.join(".git")).unwrap();

        let cases = [
            ".env",
            ".env.local",
            "AuthKey.p8",
            ".herdall/token",
            ".aws/credentials",
            ".ssh/id_ed25519",
            ".git/config",
            "secrets.yaml",
        ];
        for rel in cases {
            fs::write(repo.join(rel), "TOP_SECRET=1\n").unwrap();
        }

        let cfg = FilePreviewConfig {
            mode: FilePreviewMode::AllTouched,
            allow_remote: true,
        };
        let svc = FilePreviewService::with_home_dir(Some(tmp.path().to_path_buf()));

        for rel in cases {
            let res = svc
                .preview(
                    &cfg,
                    false,
                    Some(resolved(rel, Some(&repo), None)),
                    &req(rel, "content"),
                )
                .await;
            assert!(!res.ok, "expected {rel} to be blocked, got {res:?}");
            assert_eq!(
                res.error_code.as_deref(),
                Some("blocked_sensitive"),
                "wrong error_code for {rel}"
            );
        }
    }

    #[tokio::test]
    async fn allows_artifact_plan_memory_roots_and_enforces_exact_auto_mode_table() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let repo = tmp.path().join("repo");
        let brain = home.join(".gemini/antigravity-cli/brain/1111-2222");
        let plans = home.join(".claude/plans");
        let mem = home.join(".claude/projects/my-proj/memory");
        fs::create_dir_all(&repo).unwrap();
        fs::create_dir_all(&brain).unwrap();
        fs::create_dir_all(&plans).unwrap();
        fs::create_dir_all(&mem).unwrap();

        let art_file = brain.join("plan.md");
        let plan_file = plans.join("foo.md");
        let mem_file = mem.join("mem.md");
        let repo_md = repo.join("README.md");
        let repo_html = repo.join("preview.html");
        let repo_rs = repo.join("lib.rs");

        fs::write(&art_file, "# Artifact\n").unwrap();
        fs::write(&plan_file, "# Claude Plan\n").unwrap();
        fs::write(&mem_file, "# Memory\n").unwrap();
        fs::write(&repo_md, "# Repo Doc\n").unwrap();
        fs::write(&repo_html, "<h1>Hi</h1>\n").unwrap();
        fs::write(&repo_rs, "pub fn hi() {}\n").unwrap();

        let cfg = FilePreviewConfig {
            mode: FilePreviewMode::AllTouched,
            allow_remote: true,
        };
        let svc = FilePreviewService::with_home_dir(Some(home));

        for (file, expected_class) in [
            (&art_file, "artifact"),
            (&plan_file, "plan"),
            (&mem_file, "memory"),
        ] {
            let p = file.to_string_lossy().into_owned();
            let res = svc
                .preview(
                    &cfg,
                    false,
                    Some(resolved(&p, Some(&repo), None)),
                    &req(&p, "auto"),
                )
                .await;
            assert!(res.ok, "expected ok for {p}, got {res:?}");
            assert_eq!(res.file_class, expected_class);
            assert_eq!(res.available_modes, vec!["content"]);
            assert_eq!(res.active_mode, "content");
        }

        // Repo .md and .html -> available ["content", "diff"], auto -> "content"
        for (rel, lang) in [("README.md", "markdown"), ("preview.html", "html")] {
            let res = svc
                .preview(
                    &cfg,
                    false,
                    Some(resolved(rel, Some(&repo), None)),
                    &req(rel, "auto"),
                )
                .await;
            assert!(res.ok, "expected ok for {rel}, got {res:?}");
            assert_eq!(res.file_class, "repo");
            assert_eq!(res.available_modes, vec!["content", "diff"]);
            assert_eq!(res.active_mode, "content");
            assert_eq!(res.language.as_deref(), Some(lang));
        }

        // Repo .rs -> available ["diff", "content"], auto -> "diff" (synthesized since untracked)
        let res_rs = svc
            .preview(
                &cfg,
                false,
                Some(resolved("lib.rs", Some(&repo), None)),
                &req("lib.rs", "auto"),
            )
            .await;
        assert!(res_rs.ok, "expected ok for lib.rs, got {res_rs:?}");
        assert_eq!(res_rs.file_class, "repo");
        assert_eq!(res_rs.available_modes, vec!["diff", "content"]);
        assert_eq!(res_rs.active_mode, "diff");
        assert_eq!(res_rs.language.as_deref(), Some("rust"));
    }

    #[tokio::test]
    async fn binary_detection_redaction_html_data_uri_preservation_and_96k_utf8_cap() {
        let tmp = TempDir::new().unwrap();
        let repo = tmp.path().join("repo");
        fs::create_dir_all(&repo).unwrap();

        // 1. NUL-byte binary file -> binary_file
        fs::write(
            repo.join("img.png"),
            b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR",
        )
        .unwrap();

        // 2. Redaction + data URI stripping in source vs preservation in HTML
        let b64 = "A".repeat(300);
        let secret_src = format!(
            "\"api_key\": \"raw-secret-123\"\nstripe: sk_live_1234567890abcdef99\nbidi: a\u{202E}b\nimg: data:image/png;base64,{b64}\n"
        );
        fs::write(repo.join("config.yaml"), &secret_src).unwrap();
        fs::write(
            repo.join("page.html"),
            format!("<p>sk_live_1234567890abcdef99</p><img src=\"data:image/png;base64,{b64}\">"),
        )
        .unwrap();

        // 3. > 96 KiB multi-byte UTF-8 file
        let big = "ğ".repeat(60_000); // 120_000 bytes (> 96 KiB)
        fs::write(repo.join("big.txt"), &big).unwrap();

        let cfg = FilePreviewConfig {
            mode: FilePreviewMode::AllTouched,
            allow_remote: true,
        };
        let svc = FilePreviewService::with_home_dir(Some(tmp.path().to_path_buf()));

        let r_bin = svc
            .preview(
                &cfg,
                false,
                Some(resolved("img.png", Some(&repo), None)),
                &req("img.png", "content"),
            )
            .await;
        assert!(!r_bin.ok);
        assert_eq!(r_bin.error_code.as_deref(), Some("binary_file"));

        let r_yaml = svc
            .preview(
                &cfg,
                false,
                Some(resolved("config.yaml", Some(&repo), None)),
                &req("config.yaml", "content"),
            )
            .await;
        assert!(r_yaml.ok);
        let y_body = r_yaml.content.unwrap();
        assert!(!y_body.contains("raw-secret-123"));
        assert!(!y_body.contains("sk_live_"));
        assert!(!y_body.contains('\u{202E}'));
        assert!(y_body.contains("[base64 data URI omitted]"));
        assert!(!y_body.contains(&b64));

        let r_html = svc
            .preview(
                &cfg,
                false,
                Some(resolved("page.html", Some(&repo), None)),
                &req("page.html", "content"),
            )
            .await;
        assert!(r_html.ok);
        let h_body = r_html.content.unwrap();
        assert!(!h_body.contains("sk_live_"));
        assert!(
            h_body.contains(&b64),
            "HTML preview must keep embedded base64 data URI"
        );

        let r_big = svc
            .preview(
                &cfg,
                false,
                Some(resolved("big.txt", Some(&repo), None)),
                &req("big.txt", "content"),
            )
            .await;
        assert!(r_big.ok);
        assert!(r_big.truncated);
        assert_eq!(r_big.original_bytes, Some(big.len() as u64));
        let b_body = r_big.content.unwrap();
        assert!(b_body.len() <= MAX_PREVIEW_BYTES);
    }

    #[tokio::test]
    async fn real_git_repo_tracked_diff_and_untracked_synthesized_diff() {
        let tmp = TempDir::new().unwrap();
        let repo = tmp.path().join("repo");
        fs::create_dir_all(&repo).unwrap();

        let run_git = |args: &[&str]| {
            let status = StdCommand::new("git")
                .args(args)
                .current_dir(&repo)
                .env("GIT_AUTHOR_NAME", "Test")
                .env("GIT_AUTHOR_EMAIL", "test@example.com")
                .env("GIT_COMMITTER_NAME", "Test")
                .env("GIT_COMMITTER_EMAIL", "test@example.com")
                .status()
                .expect("git command failed");
            assert!(status.success(), "git {:?} failed", args);
        };

        run_git(&["init"]);
        fs::write(
            repo.join("tracked.rs"),
            "fn a() {\n    println!(\"old\");\n}\n",
        )
        .unwrap();
        run_git(&["add", "tracked.rs"]);
        run_git(&["commit", "-m", "init"]);

        // Modify tracked file
        fs::write(
            repo.join("tracked.rs"),
            "fn a() {\n    println!(\"new\");\n}\n",
        )
        .unwrap();
        // Create untracked file
        fs::write(
            repo.join("untracked.rs"),
            "pub const X: i32 = 1;\npub const Y: i32 = 2;\n",
        )
        .unwrap();

        let cfg = FilePreviewConfig {
            mode: FilePreviewMode::AllTouched,
            allow_remote: true,
        };
        let svc = FilePreviewService::with_home_dir(Some(tmp.path().to_path_buf()));

        let r_tracked = svc
            .preview(
                &cfg,
                false,
                Some(resolved("tracked.rs", Some(&repo), Some(&repo))),
                &req("tracked.rs", "diff"),
            )
            .await;
        assert!(r_tracked.ok, "expected tracked diff ok, got {r_tracked:?}");
        assert_eq!(r_tracked.active_mode, "diff");
        let td = r_tracked.content.unwrap();
        assert!(
            td.contains("-    println!(\"old\");"),
            "missing removed line: {td}"
        );
        assert!(
            td.contains("+    println!(\"new\");"),
            "missing added line: {td}"
        );

        let r_untracked = svc
            .preview(
                &cfg,
                false,
                Some(resolved("untracked.rs", Some(&repo), Some(&repo))),
                &req("untracked.rs", "diff"),
            )
            .await;
        assert!(
            r_untracked.ok,
            "expected untracked diff ok, got {r_untracked:?}"
        );
        assert_eq!(r_untracked.active_mode, "diff");
        let ud = r_untracked.content.unwrap();
        assert!(
            ud.contains("--- /dev/null"),
            "missing /dev/null header: {ud}"
        );
        assert!(
            ud.contains("+++ b/untracked.rs"),
            "missing +++ header: {ud}"
        );
        assert!(
            ud.contains("@@ -0,0 +1,2 @@"),
            "missing hunk header: {ud}"
        );
        assert!(
            ud.contains("+pub const X: i32 = 1;"),
            "missing +line 1: {ud}"
        );
        assert!(
            ud.contains("+pub const Y: i32 = 2;"),
            "missing +line 2: {ud}"
        );
    }

    const PNG_HEAD: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR";

    fn image_req(path: &str, offset: u64, tag: Option<&str>) -> FilePreviewRequest {
        FilePreviewRequest {
            accept_images: true,
            image_offset: offset,
            image_tag: tag.map(str::to_string),
            ..req(path, "auto")
        }
    }

    fn all_touched() -> FilePreviewConfig {
        FilePreviewConfig {
            mode: FilePreviewMode::AllTouched,
            allow_remote: true,
        }
    }

    fn decoded(image: &FilePreviewImage) -> Vec<u8> {
        base64::engine::general_purpose::STANDARD
            .decode(&image.data)
            .unwrap()
    }

    #[tokio::test]
    async fn images_are_told_by_their_first_bytes_and_only_for_clients_that_ask() {
        let tmp = TempDir::new().unwrap();
        let repo = tmp.path().join("repo");
        fs::create_dir_all(&repo).unwrap();
        let svc = FilePreviewService::with_home_dir(Some(tmp.path().join("home")));
        let cfg = all_touched();
        let webp = b"RIFF\x10\x00\x00\x00WEBPVP8 \x00\x00".to_vec();
        for (name, bytes, media_type) in [
            ("a.png", PNG_HEAD.to_vec(), "image/png"),
            ("b.txt", b"\xff\xd8\xff\xe0\x00\x10JFIF\x00".to_vec(), "image/jpeg"),
            ("c", b"GIF89a\x01\x00\x01\x00".to_vec(), "image/gif"),
            ("d.webp", webp, "image/webp"),
        ] {
            fs::write(repo.join(name), &bytes).unwrap();
            let file = || Some(resolved(name, Some(&repo), None));
            let shown = svc.preview(&cfg, true, file(), &image_req(name, 0, None)).await;
            assert!(shown.ok, "{name}: {shown:?}");
            let image = shown.image.as_ref().unwrap();
            assert_eq!(image.media_type, media_type);
            assert_eq!(image.total_bytes, bytes.len() as u64);
            assert_eq!(decoded(image), bytes);
            assert_eq!(shown.available_modes, ["content"]);
            assert_eq!(shown.active_mode, "content");
            assert_eq!(shown.content, None);

            // Asking for the change of an image gives the image.
            let mut diff = image_req(name, 0, None);
            diff.mode = "diff".into();
            assert_eq!(svc.preview(&cfg, true, file(), &diff).await, shown);

            // The reply an app without images has always got, to the byte.
            let old: FilePreviewRequest =
                serde_json::from_value(serde_json::json!({ "path": name, "mode": "auto" })).unwrap();
            let reply = svc.preview(&cfg, true, file(), &old).await;
            assert_eq!(
                serde_json::to_string(&reply).unwrap(),
                format!(
                    "{{\"ok\":false,\"path\":\"{name}\",\"display_name\":\"{name}\",\"file_class\":\"repo\",\
                     \"active_mode\":\"content\",\"available_modes\":[],\"truncated\":false,\
                     \"error_code\":\"binary_file\",\"error_message\":\"Binary files cannot be previewed.\"}}"
                )
            );
        }

        // SVG stays text, a wrong name makes no image, and other binary files stay binary.
        for (name, bytes, code) in [
            ("logo.svg", b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec(), None),
            ("notes.png", b"just text".to_vec(), None),
            ("tool.png", b"\x7fELF\x00\x00".to_vec(), Some("binary_file")),
        ] {
            fs::write(repo.join(name), &bytes).unwrap();
            let shown = svc
                .preview(&cfg, true, Some(resolved(name, Some(&repo), None)), &image_req(name, 0, None))
                .await;
            assert_eq!(shown.image, None);
            assert_eq!(shown.error_code.as_deref(), code);
            assert_eq!(shown.content.is_some(), code.is_none());
        }
    }

    /// Text is redacted before it leaves, images are not. A text must not pass as an image.
    #[tokio::test]
    async fn a_text_that_begins_like_an_image_is_still_redacted() {
        let tmp = TempDir::new().unwrap();
        let repo = tmp.path().join("repo");
        fs::create_dir_all(&repo).unwrap();
        let svc = FilePreviewService::with_home_dir(None);
        let secret = "sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789";
        for head in ["GIF89a", "GIF87a", "RIFF0000WEBP"] {
            fs::write(repo.join("notes.txt"), format!("{head} notes\nkey {secret}\n")).unwrap();
            let file = Some(resolved("notes.txt", Some(&repo), None));
            let mut request = image_req("notes.txt", 0, None);
            request.mode = "content".into();
            let shown = svc.preview(&all_touched(), true, file, &request).await;
            assert_eq!(shown.image, None, "{head}");
            let content = shown.content.unwrap();
            assert!(content.starts_with(head) && !content.contains(secret), "{content}");
        }
    }

    #[tokio::test]
    async fn every_guard_also_holds_for_images() {
        let tmp = TempDir::new().unwrap();
        let repo = tmp.path().join("repo");
        let outside = tmp.path().join("outside");
        fs::create_dir_all(repo.join(".ssh")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        for path in [repo.join("ok.png"), outside.join("x.png"), repo.join(".ssh/key.png")] {
            fs::write(path, PNG_HEAD).unwrap();
        }
        symlink(outside.join("x.png"), repo.join("link.png")).unwrap();
        symlink(&outside, repo.join("dir")).unwrap();
        fs::create_dir(repo.join("folder.png")).unwrap();
        let svc = FilePreviewService::with_home_dir(Some(tmp.path().join("home")));
        let check = |path: &'static str, cfg: FilePreviewConfig, in_list: bool| {
            let svc = svc.clone();
            let file = in_list.then(|| resolved(path, Some(&repo), None));
            async move {
                let reply = svc.preview(&cfg, true, file, &image_req(path, 0, None)).await;
                assert_eq!(reply.image, None);
                reply.error_code.unwrap()
            }
        };
        let on = all_touched();
        assert_eq!(check("ok.png", on.clone(), false).await, "not_allowlisted");
        assert_eq!(check("../outside/x.png", on.clone(), true).await, "not_allowlisted");
        assert_eq!(check("link.png", on.clone(), true).await, "not_allowlisted");
        assert_eq!(check("dir/x.png", on.clone(), true).await, "not_allowlisted");
        assert_eq!(check("folder.png", on.clone(), true).await, "not_allowlisted");
        assert_eq!(check(".ssh/key.png", on.clone(), true).await, "blocked_sensitive");
        assert_eq!(check("gone.png", on.clone(), true).await, "not_found");
        let local_only = FilePreviewConfig { allow_remote: false, ..on.clone() };
        assert_eq!(check("ok.png", local_only, true).await, "disabled");
        let artifacts = FilePreviewConfig { mode: FilePreviewMode::ArtifactsOnly, ..on.clone() };
        assert_eq!(check("ok.png", artifacts, true).await, "disabled");
        assert_eq!(check("ok.png", FilePreviewConfig::default(), true).await, "disabled");
    }

    #[tokio::test]
    async fn an_image_comes_in_parts_of_one_and_the_same_file() {
        let tmp = TempDir::new().unwrap();
        let repo = tmp.path().join("repo");
        fs::create_dir_all(&repo).unwrap();
        let path = repo.join("shot.png");
        let mut bytes = PNG_HEAD.to_vec();
        bytes.extend((0..IMAGE_PART_BYTES * 2).map(|i| (i % 251) as u8));
        fs::write(&path, &bytes).unwrap();
        let svc = FilePreviewService::with_home_dir(None);
        let cfg = all_touched();
        let ask = |offset: u64, tag: Option<String>| {
            let svc = svc.clone();
            let cfg = cfg.clone();
            let file = Some(resolved("shot.png", Some(&repo), None));
            async move {
                svc.preview(&cfg, true, file, &image_req("shot.png", offset, tag.as_deref()))
                    .await
            }
        };

        let first = ask(0, None).await.image.unwrap();
        assert_eq!(decoded(&first).len(), IMAGE_PART_BYTES);
        let tag = Some(first.tag.clone());
        let second = ask(IMAGE_PART_BYTES as u64, tag.clone()).await.image.unwrap();
        let third = ask(IMAGE_PART_BYTES as u64 * 2, tag.clone()).await.image.unwrap();
        assert_eq!(third.tag, first.tag);
        assert_eq!([decoded(&first), decoded(&second), decoded(&third)].concat(), bytes);

        let code = |reply: FilePreviewResponse| {
            assert_eq!(reply.image, None);
            reply.error_code.unwrap()
        };
        // Past the end, and a later part without saying of which file.
        assert_eq!(code(ask(bytes.len() as u64, tag.clone()).await), "file_changed");
        assert_eq!(code(ask(10, None).await), "file_changed");

        // Same size, new content: a new file under the old name and one written in place.
        bytes[100] ^= 1;
        fs::write(repo.join("new.png"), &bytes).unwrap();
        fs::rename(repo.join("new.png"), &path).unwrap();
        assert_eq!(code(ask(IMAGE_PART_BYTES as u64, tag.clone()).await), "file_changed");
        let renamed = ask(0, None).await.image.unwrap();
        assert_ne!(renamed.tag, first.tag);
        std::thread::sleep(Duration::from_millis(20));
        fs::write(&path, &bytes).unwrap();
        assert_eq!(code(ask(0, Some(renamed.tag)).await), "file_changed");

        // Not an image any more, then gone.
        fs::write(&path, "text").unwrap();
        assert_eq!(code(ask(IMAGE_PART_BYTES as u64, tag.clone()).await), "file_changed");
        fs::remove_file(&path).unwrap();
        assert_eq!(code(ask(IMAGE_PART_BYTES as u64, tag).await), "not_found");

        // The limit itself is fine, one byte more is not.
        for (size, too_large) in [
            (MAX_PREVIEW_IMAGE_BYTES, false),
            (MAX_PREVIEW_IMAGE_BYTES + 1, true),
        ] {
            fs::write(&path, PNG_HEAD).unwrap();
            fs::OpenOptions::new().write(true).open(&path).unwrap().set_len(size).unwrap();
            let reply = ask(0, None).await;
            assert_eq!(reply.ok, !too_large);
            assert_eq!(reply.original_bytes, Some(size));
            if too_large {
                assert_eq!(code(reply), "image_too_large");
            }
        }
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn tcc_circuit_breaker_trips_on_permission_denied_and_short_circuits_subsequent_calls() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let desktop_repo = home.join("Desktop").join("proj");
        fs::create_dir_all(&desktop_repo).unwrap();

        let denied_file = desktop_repo.join("denied.rs");
        let normal_file = desktop_repo.join("normal.rs");
        fs::write(&denied_file, "fn secret() {}\n").unwrap();
        fs::write(&normal_file, "fn normal() {}\n").unwrap();
        // Remove read permissions on denied_file to trigger EACCES inside TCC root ~/Desktop
        fs::set_permissions(&denied_file, fs::Permissions::from_mode(0o000)).unwrap();

        let cfg = FilePreviewConfig {
            mode: FilePreviewMode::AllTouched,
            allow_remote: true,
        };
        let svc = FilePreviewService::with_home_dir(Some(home.clone()));

        let r1 = svc
            .preview(
                &cfg,
                false,
                Some(resolved("denied.rs", Some(&desktop_repo), None)),
                &req("denied.rs", "content"),
            )
            .await;
        // Restore permissions so tempdir cleanup never fails
        let _ = fs::set_permissions(&denied_file, fs::Permissions::from_mode(0o600));

        assert!(!r1.ok);
        assert_eq!(r1.error_code.as_deref(), Some("tcc_blocked"));
        assert!(svc.is_tcc_root_blocked(&normal_file));

        // Second call to a completely readable file under the same TCC root short-circuits immediately!
        let r2 = svc
            .preview(
                &cfg,
                false,
                Some(resolved("normal.rs", Some(&desktop_repo), None)),
                &req("normal.rs", "content"),
            )
            .await;
        assert!(!r2.ok);
        assert_eq!(r2.error_code.as_deref(), Some("tcc_blocked"));
    }

    #[tokio::test]
    async fn artifacts_only_rejects_repo_claude_plans_and_symlink_escape_to_repo() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let repo = tmp.path().join("repo");
        let repo_fake_plans = repo.join(".claude").join("plans");
        let home_plans = home.join(".claude").join("plans");
        fs::create_dir_all(&repo_fake_plans).unwrap();
        fs::create_dir_all(&home_plans).unwrap();

        let fake_plan_in_repo = repo_fake_plans.join("foo.rs");
        fs::write(&fake_plan_in_repo, "fn private_repo_code() {}\n").unwrap();

        let repo_target = repo.join("foo.rs");
        fs::write(&repo_target, "fn repo_secret_logic() {}\n").unwrap();

        // Intermediate symlink inside ~/.claude/plans pointing into the repo
        let symlink_dir = home_plans.join("link");
        symlink(&repo, &symlink_dir).unwrap();
        let escaped_via_plans = symlink_dir.join("foo.rs");

        let cfg = FilePreviewConfig {
            mode: FilePreviewMode::ArtifactsOnly,
            allow_remote: true,
        };
        let svc = FilePreviewService::with_home_dir(Some(home));

        // 1. `<repo>/.claude/plans/foo.rs` must be classified as "repo" and rejected with disabled
        let r_repo_fake = svc
            .preview(
                &cfg,
                false,
                Some(resolved(".claude/plans/foo.rs", Some(&repo), None)),
                &req(".claude/plans/foo.rs", "content"),
            )
            .await;
        assert!(!r_repo_fake.ok, "repo .claude/plans file must be blocked under ArtifactsOnly");
        assert_eq!(r_repo_fake.error_code.as_deref(), Some("disabled"));
        assert_eq!(r_repo_fake.file_class, "repo");

        // 2. `~/.claude/plans/link/foo.rs` -> resolves to `<repo>/foo.rs` -> blocked under ArtifactsOnly!
        let escaped_str = escaped_via_plans.to_string_lossy().into_owned();
        let r_symlink_escape = svc
            .preview(
                &cfg,
                false,
                Some(resolved(&escaped_str, Some(&repo), None)),
                &req(&escaped_str, "content"),
            )
            .await;
        assert!(
            !r_symlink_escape.ok,
            "symlink from ~/.claude/plans into repo must be blocked under ArtifactsOnly"
        );
        assert_eq!(
            r_symlink_escape.error_code.as_deref(),
            Some("not_allowlisted")
        );
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn tcc_circuit_breaker_matches_case_insensitive_macos_apfs_paths() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path().join("home");
        let desktop_repo = home.join("Desktop").join("proj");
        fs::create_dir_all(&desktop_repo).unwrap();

        let denied_file = desktop_repo.join("denied.rs");
        let normal_file = desktop_repo.join("normal.rs");
        fs::write(&denied_file, "fn secret() {}\n").unwrap();
        fs::write(&normal_file, "fn normal() {}\n").unwrap();
        fs::set_permissions(&denied_file, fs::Permissions::from_mode(0o000)).unwrap();

        let cfg = FilePreviewConfig {
            mode: FilePreviewMode::AllTouched,
            allow_remote: true,
        };
        let svc = FilePreviewService::with_home_dir(Some(home.clone()));

        // Trip breaker using lowercase `desktop` path (valid alias on case-insensitive macOS APFS)
        let lower_desktop_repo = home.join("desktop").join("proj");
        let r1 = svc
            .preview(
                &cfg,
                false,
                Some(resolved("denied.rs", Some(&lower_desktop_repo), None)),
                &req("denied.rs", "content"),
            )
            .await;
        let _ = fs::set_permissions(&denied_file, fs::Permissions::from_mode(0o600));

        assert!(!r1.ok);
        assert_eq!(r1.error_code.as_deref(), Some("tcc_blocked"));

        // Both canonical `Desktop` and uppercase `DESKTOP` must hit the exact same breaker key
        assert!(svc.is_tcc_root_blocked(&normal_file));
        assert!(svc.is_tcc_root_blocked(&home.join("DESKTOP").join("proj").join("normal.rs")));

        let r2 = svc
            .preview(
                &cfg,
                false,
                Some(resolved("normal.rs", Some(&desktop_repo), None)),
                &req("normal.rs", "content"),
            )
            .await;
        assert!(!r2.ok);
        assert_eq!(r2.error_code.as_deref(), Some("tcc_blocked"));
    }

    #[test]
    fn linux_deleted_fd_path_is_rejected_before_sensitive_check() {
        assert!(reject_linux_deleted_fd_path(Path::new("/repo/.env (deleted)")).is_err());
        assert!(reject_linux_deleted_fd_path(Path::new("/repo/id_rsa.pem (deleted)")).is_err());
        assert!(reject_linux_deleted_fd_path(Path::new("/repo/src/main.rs")).is_ok());
    }
}
