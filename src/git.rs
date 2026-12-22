use std::fs;
use std::path::{Path, PathBuf};

/// Compares path components with ASCII case-insensitive prefix matching (for macOS APFS/HFS+
/// case-insensitive filesystems where `/Users/foo/desktop` aliases `/Users/foo/Desktop`).
#[cfg(target_os = "macos")]
pub(crate) fn path_starts_with_ascii_case_insensitive(path: &Path, prefix: &Path) -> bool {
    let mut path_comps = path.components();
    for pref_comp in prefix.components() {
        let Some(p_comp) = path_comps.next() else {
            return false;
        };
        let matched = match (p_comp, pref_comp) {
            (std::path::Component::Normal(a), std::path::Component::Normal(b)) => a
                .to_string_lossy()
                .eq_ignore_ascii_case(&b.to_string_lossy()),
            (a, b) => a == b,
        };
        if !matched {
            return false;
        }
    }
    true
}

/// Returns true on macOS when `path` resides inside a TCC-protected user folder
/// (`~/Desktop`, `~/Documents`, `~/Downloads`, or iCloud Drive). Background LaunchAgents
/// must never call blocking filesystem syscalls on these paths synchronously because macOS
/// TCC can suspend the syscall waiting for user consent and stall the actor thread.
pub fn is_macos_tcc_protected(path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
            return false;
        };
        let protected = [
            home.join("Desktop"),
            home.join("Documents"),
            home.join("Downloads"),
            home.join("Library").join("Mobile Documents"),
        ];
        protected.iter().any(|dir| {
            if path_starts_with_ascii_case_insensitive(path, dir) {
                return true;
            }
            if let Ok(stripped) = dir.strip_prefix("/") {
                let private_dir = Path::new("/private").join(stripped);
                if path_starts_with_ascii_case_insensitive(path, &private_dir) {
                    return true;
                }
            }
            false
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        false
    }
}

/// Reads both the git repository root and current git branch (or 7-char detached HEAD SHA)
/// in a single ancestor walk purely via `std::fs`.
///
/// - Standard repo (`.git` directory): returns `(Some(repo_root), branch)`.
/// - Git worktree (`.git` file with `gitdir: <path>`): resolves relative/absolute `gitdir`,
///   reads `HEAD` for branch, and resolves the main repository root via `<gitdir>/commondir`
///   (falling back to stripping `/worktrees/<name>` from `.../.git/worktrees/<name>`).
/// - Non-worktree `.git` files (e.g. submodules) return `(Some(dir), branch)`.
///
/// Never spawns a `git` subprocess and never touches `.git/index.lock`.
pub fn read_git_info(start_dir: &Path) -> (Option<PathBuf>, Option<String>) {
    if start_dir.as_os_str().is_empty() {
        return (None, None);
    }
    let normalized_start = normalize_path_lexically(start_dir);
    let mut cur = Some(normalized_start.as_path());
    while let Some(dir) = cur {
        let dot_git = dir.join(".git");
        if dot_git.is_dir() {
            let branch = fs::read_to_string(dot_git.join("HEAD"))
                .ok()
                .and_then(|raw| parse_head_contents(&raw));
            return (Some(dir.to_path_buf()), branch);
        }
        if dot_git.is_file() {
            let Ok(content) = fs::read_to_string(&dot_git) else {
                return (None, None);
            };
            for line in content.lines() {
                if let Some(rest) = line.trim().strip_prefix("gitdir:") {
                    let target = rest.trim();
                    if target.is_empty() {
                        return (None, None);
                    }
                    let target_path = Path::new(target);
                    let resolved = if target_path.is_absolute() {
                        target_path.to_path_buf()
                    } else {
                        dir.join(target_path)
                    };
                    let branch = fs::read_to_string(resolved.join("HEAD"))
                        .ok()
                        .and_then(|raw| parse_head_contents(&raw));
                    let root = resolve_worktree_main_root(dir, &resolved);
                    return (Some(root), branch);
                }
            }
            return (None, None);
        }
        cur = dir.parent();
    }
    (None, None)
}

/// Reads the current git branch (or 7-char detached HEAD SHA) purely via `std::fs`.
/// Walks ancestor directories up to filesystem root and supports both normal `.git/HEAD`
/// directories and git worktree `.git` files (`gitdir: <path>`).
/// Never spawns a `git` subprocess and never touches `.git/index.lock`.
pub fn read_git_branch(start_dir: &Path) -> Option<String> {
    read_git_info(start_dir).1
}

fn normalize_path_lexically(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                } else if !matches!(
                    out.components().next_back(),
                    Some(Component::RootDir | Component::Prefix(_))
                ) {
                    out.push(comp);
                }
            }
            other => out.push(other),
        }
    }
    if out.as_os_str().is_empty() && !path.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

fn is_usable_repo_root(p: &Path) -> bool {
    !p.as_os_str().is_empty() && p.parent().is_some()
}

fn resolve_worktree_main_root(dir: &Path, gitdir: &Path) -> PathBuf {
    let norm_gitdir = normalize_path_lexically(gitdir);

    // 1. Prefer `<gitdir>/commondir` (written by `git worktree add` to point at main `.git`).
    if let Ok(common_raw) = fs::read_to_string(gitdir.join("commondir")) {
        let trimmed = common_raw.trim();
        if !trimmed.is_empty()
            && !trimmed.contains('\n')
            && !trimmed.contains('\r')
            && !trimmed.contains('\0')
        {
            let common_path = Path::new(trimmed);
            let common_joined = if common_path.is_absolute() {
                common_path.to_path_buf()
            } else {
                norm_gitdir.join(common_path)
            };
            let common_norm = normalize_path_lexically(&common_joined);
            if common_norm.file_name() == Some(std::ffi::OsStr::new(".git"))
                && common_norm.is_dir()
            {
                if let Some(root) = common_norm.parent().filter(|p| is_usable_repo_root(p)) {
                    return root.to_path_buf();
                }
            }
        }
    }

    // 2. Fallback: strip `/worktrees/<name>` from `.../.git/worktrees/<name>` and take `.git`'s parent.
    if let Some(worktrees_dir) = norm_gitdir.parent() {
        if worktrees_dir.file_name() == Some(std::ffi::OsStr::new("worktrees")) {
            if let Some(dot_git_dir) = worktrees_dir.parent() {
                if dot_git_dir.file_name() == Some(std::ffi::OsStr::new(".git")) {
                    if let Some(root) = dot_git_dir.parent().filter(|p| is_usable_repo_root(p)) {
                        return root.to_path_buf();
                    }
                }
            }
        }
    }

    // 3. Not a worktree (e.g. submodule or separate-git-dir): keep this directory as root.
    dir.to_path_buf()
}

fn parse_head_contents(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(ref_target) = trimmed.strip_prefix("ref:") {
        let ref_path = ref_target.trim();
        let branch = ref_path
            .strip_prefix("refs/heads/")
            .unwrap_or(ref_path)
            .trim();
        if branch.is_empty() {
            return None;
        }
        return Some(branch.to_string());
    }
    if trimmed.len() >= 7 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        return Some(trimmed[..7].to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn reads_branch_from_standard_repo_and_nested_subdir() {
        let tmp = TempDir::new().unwrap();
        fs::create_dir_all(tmp.path().join(".git")).unwrap();
        fs::write(tmp.path().join(".git/HEAD"), "ref: refs/heads/feat/phase1-collector\n").unwrap();
        let nested = tmp.path().join("crates/core/src");
        fs::create_dir_all(&nested).unwrap();

        assert_eq!(
            read_git_branch(tmp.path()).as_deref(),
            Some("feat/phase1-collector")
        );
        assert_eq!(
            read_git_branch(&nested).as_deref(),
            Some("feat/phase1-collector")
        );
    }

    #[test]
    fn reads_detached_head_short_sha() {
        let tmp = TempDir::new().unwrap();
        fs::create_dir_all(tmp.path().join(".git")).unwrap();
        fs::write(
            tmp.path().join(".git/HEAD"),
            "99435db1234567890abcdef1234567890abcdef0\n",
        )
        .unwrap();

        assert_eq!(read_git_branch(tmp.path()).as_deref(), Some("99435db"));
    }

    #[test]
    fn reads_worktree_gitdir_both_relative_and_absolute() {
        let tmp = TempDir::new().unwrap();
        let real_gitdir = tmp.path().join("main/.git/worktrees/wt1");
        fs::create_dir_all(&real_gitdir).unwrap();
        fs::write(real_gitdir.join("HEAD"), "ref: refs/heads/wt-branch\n").unwrap();

        // Relative gitdir pointer
        let wt_rel = tmp.path().join("wt-rel");
        fs::create_dir_all(&wt_rel).unwrap();
        fs::write(
            wt_rel.join(".git"),
            "gitdir: ../main/.git/worktrees/wt1\n",
        )
        .unwrap();
        assert_eq!(read_git_branch(&wt_rel).as_deref(), Some("wt-branch"));

        // Absolute gitdir pointer
        let wt_abs = tmp.path().join("wt-abs");
        fs::create_dir_all(&wt_abs).unwrap();
        fs::write(
            wt_abs.join(".git"),
            format!("gitdir: {}\n", real_gitdir.display()),
        )
        .unwrap();
        assert_eq!(read_git_branch(&wt_abs).as_deref(), Some("wt-branch"));
    }

    #[test]
    fn returns_none_for_non_git_directory() {
        let tmp = TempDir::new().unwrap();
        // Use a nested path with an empty `.git` file so ancestor walk terminates inside tmp.
        let sub = tmp.path().join("not-a-repo");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join(".git"), "invalid").unwrap();
        assert_eq!(read_git_branch(&sub), None);
        assert_eq!(read_git_info(&sub), (None, None));
    }

    #[test]
    fn read_git_info_resolves_standard_repo_and_nested_subdir() {
        let tmp = TempDir::new().unwrap();
        let repo = tmp.path().join("storefront");
        let nested = repo.join("api");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(&nested).unwrap();
        fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();

        assert_eq!(
            read_git_info(&repo),
            (Some(repo.clone()), Some("main".to_string()))
        );
        assert_eq!(
            read_git_info(&nested),
            (Some(repo), Some("main".to_string()))
        );
    }

    #[test]
    fn read_git_info_resolves_worktree_to_main_repo_root_relative_and_absolute() {
        let tmp = TempDir::new().unwrap();
        let main_repo = tmp.path().join("main");
        let wt1_gitdir = main_repo.join(".git/worktrees/wt1");
        fs::create_dir_all(&wt1_gitdir).unwrap();
        fs::write(wt1_gitdir.join("HEAD"), "ref: refs/heads/wt-branch\n").unwrap();
        fs::write(wt1_gitdir.join("commondir"), "../..\n").unwrap();

        // Relative gitdir + nested subdir inside worktree
        let wt_rel = tmp.path().join("wt-rel");
        let wt_rel_nested = wt_rel.join("packages/api");
        fs::create_dir_all(&wt_rel_nested).unwrap();
        fs::write(wt_rel.join(".git"), "gitdir: ../main/.git/worktrees/wt1\n").unwrap();
        assert_eq!(
            read_git_info(&wt_rel),
            (Some(main_repo.clone()), Some("wt-branch".to_string()))
        );
        assert_eq!(
            read_git_info(&wt_rel_nested),
            (Some(main_repo.clone()), Some("wt-branch".to_string()))
        );

        // Absolute gitdir with commondir
        let wt_abs = tmp.path().join("wt-abs");
        fs::create_dir_all(&wt_abs).unwrap();
        fs::write(
            wt_abs.join(".git"),
            format!("gitdir: {}\n", wt1_gitdir.display()),
        )
        .unwrap();
        assert_eq!(
            read_git_info(&wt_abs),
            (Some(main_repo.clone()), Some("wt-branch".to_string()))
        );

        // Fallback when commondir is absent: strip /worktrees/<name> and take parent of .git
        let wt2_gitdir = main_repo.join(".git/worktrees/wt2");
        fs::create_dir_all(&wt2_gitdir).unwrap();
        fs::write(wt2_gitdir.join("HEAD"), "ref: refs/heads/wt-fallback\n").unwrap();
        let wt_fallback = tmp.path().join("wt-fallback");
        fs::create_dir_all(&wt_fallback).unwrap();
        fs::write(
            wt_fallback.join(".git"),
            "gitdir: ../main/.git/worktrees/wt2\n",
        )
        .unwrap();
        assert_eq!(
            read_git_info(&wt_fallback),
            (Some(main_repo.clone()), Some("wt-fallback".to_string()))
        );

        // Non-worktree .git file (submodule) resolves root to the submodule directory itself
        let sub_gitdir = main_repo.join(".git/modules/sub");
        fs::create_dir_all(&sub_gitdir).unwrap();
        fs::write(sub_gitdir.join("HEAD"), "ref: refs/heads/sub-main\n").unwrap();
        let submod = main_repo.join("sub");
        fs::create_dir_all(&submod).unwrap();
        fs::write(submod.join(".git"), "gitdir: ../.git/modules/sub\n").unwrap();
        assert_eq!(
            read_git_info(&submod),
            (Some(submod.clone()), Some("sub-main".to_string()))
        );
    }

    #[test]
    fn read_git_info_normalizes_paths_handles_empty_and_rejects_malformed_commondir() {
        assert_eq!(read_git_info(Path::new("")), (None, None));

        let tmp = TempDir::new().unwrap();
        let repo = tmp.path().join("storefront");
        let nested = repo.join("api");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(&nested).unwrap();
        fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();

        // Trailing slash and `.` / `..` segments normalize cleanly
        let trailing = PathBuf::from(format!("{}/", nested.display()));
        assert_eq!(
            read_git_info(&trailing),
            (Some(repo.clone()), Some("main".to_string()))
        );
        let dotdot = nested.join("../api/.");
        assert_eq!(
            read_git_info(&dotdot),
            (Some(repo.clone()), Some("main".to_string()))
        );
        let parent_collapse = repo.join("nonexistent/..");
        assert_eq!(
            read_git_info(&parent_collapse),
            (Some(repo.clone()), Some("main".to_string()))
        );

        // Malformed commondir (empty, nonexistent, multi-line garbage, root traversal)
        // must fall back cleanly to stripping `/worktrees/<name>`.
        for (name, bad_commondir) in [
            ("wt-empty", "   \n"),
            ("wt-missing", "../../does-not-exist/.git\n"),
            ("wt-multiline", "../..\ngarbage-line\n"),
            ("wt-root", "/.git\n"),
        ] {
            let wt_gitdir = repo.join(".git/worktrees").join(name);
            fs::create_dir_all(&wt_gitdir).unwrap();
            fs::write(wt_gitdir.join("HEAD"), format!("ref: refs/heads/{name}\n")).unwrap();
            fs::write(wt_gitdir.join("commondir"), bad_commondir).unwrap();

            let wt_dir = tmp.path().join(name);
            fs::create_dir_all(&wt_dir).unwrap();
            fs::write(
                wt_dir.join(".git"),
                format!("gitdir: ../storefront/.git/worktrees/{name}\n"),
            )
            .unwrap();
            assert_eq!(
                read_git_info(&wt_dir),
                (Some(repo.clone()), Some(name.to_string())),
                "failed fallback for malformed commondir case {name}"
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn identifies_macos_tcc_protected_folders() {
        let home = PathBuf::from(std::env::var("HOME").unwrap());
        assert!(is_macos_tcc_protected(&home.join("Desktop/Projects/herdall")));
        assert!(is_macos_tcc_protected(&home.join("Documents/repo")));
        assert!(is_macos_tcc_protected(&home.join("Downloads/tmp")));
        assert!(!is_macos_tcc_protected(Path::new("/tmp/herdall-test")));
    }
}
