use crate::models::state_base;
use serde::{Deserialize, Serialize};
#[cfg(test)]
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::time::timeout;

use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_REPO: &str = "Gbur79/SysPilot";
pub const RELEASE_CACHE_TTL_SECS: u64 = 86_400;
pub const RELEASE_FETCH_TIMEOUT_SECS: u64 = 4;
pub const RELEASE_WAIT_TIMEOUT_SECS: u64 = 5;
pub const MAX_RELEASE_BYTES: usize = 262_144;
pub const MAX_SOURCE_REPO_BYTES: usize = 4_096;

pub fn open_regular_nofollow(path: &Path) -> Option<std::fs::File> {
    if !std::fs::symlink_metadata(path).ok()?.is_file() {
        return None;
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    Some(file)
}

#[allow(clippy::result_unit_err)]
pub fn read_bounded_regular_file(
    path: &Path,
    max_bytes: usize,
) -> Result<(Vec<u8>, SystemTime), ()> {
    let file = open_regular_nofollow(path).ok_or(())?;
    let meta = file.metadata().map_err(|_| ())?;
    let mtime = meta.modified().map_err(|_| ())?;
    let mut bytes = Vec::with_capacity(meta.len().min(max_bytes as u64) as usize);
    file.take((max_bytes as u64) + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ())?;
    if bytes.len() > max_bytes {
        return Err(());
    }
    Ok((bytes, mtime))
}

#[cfg(test)]
thread_local! {
    static TEST_CACHE_PATH: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static TEST_RELEASE_URL: RefCell<Option<String>> = const { RefCell::new(None) };
}

#[cfg(test)]
pub fn set_test_release_overrides(cache_path: Option<PathBuf>, url: Option<String>) {
    TEST_CACHE_PATH.with(|c| *c.borrow_mut() = cache_path);
    TEST_RELEASE_URL.with(|u| *u.borrow_mut() = url);
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct GitHubRelease {
    #[serde(default)]
    pub tag_name: String,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub published_at: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct CachedReleaseInfo {
    #[serde(default)]
    pub timestamp: u64,
    pub release: GitHubRelease,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstallOrigin {
    Pacman,
    GitClone,
    #[default]
    Standalone,
}

pub fn parse_version_components(v: &str) -> Vec<u64> {
    let clean = v.trim().trim_start_matches(['v', 'V']);
    clean
        .split('.')
        .filter_map(|part| {
            let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse::<u64>().ok()
        })
        .collect()
}

pub fn is_newer_version(current: &str, upstream: &str) -> bool {
    let curr = parse_version_components(current);
    let ups = parse_version_components(upstream);
    let max_len = curr.len().max(ups.len());
    for i in 0..max_len {
        let c = curr.get(i).copied().unwrap_or(0);
        let u = ups.get(i).copied().unwrap_or(0);
        if u > c {
            return true;
        } else if u < c {
            return false;
        }
    }
    false
}

pub fn get_release_cache_path() -> PathBuf {
    #[cfg(test)]
    if let Some(custom) = TEST_CACHE_PATH.with(|c| c.borrow().clone()) {
        return custom;
    }
    state_base().join("syspilot/github_release.json")
}

pub fn read_cached_release(cache_path: &Path) -> Option<CachedReleaseInfo> {
    let (bytes, _) = read_bounded_regular_file(cache_path, MAX_RELEASE_BYTES).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn write_cached_release(cache_path: &Path, info: &CachedReleaseInfo) -> std::io::Result<()> {
    if let Some(parent) = cache_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json_bytes = serde_json::to_vec_pretty(info)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

    let rand_suffix: u64 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(12345);
    let pid = std::process::id();
    let tmp_path = cache_path.with_extension(format!("tmp.{pid}.{rand_suffix}"));
    let mut tmp_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp_path)?;
    if let Err(err) = tmp_file
        .write_all(&json_bytes)
        .and_then(|()| tmp_file.sync_all())
    {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }
    drop(tmp_file);
    if let Err(err) = std::fs::rename(&tmp_path, cache_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(())
}

pub async fn fetch_latest_github_release() -> Result<GitHubRelease, String> {
    let url = {
        #[cfg(test)]
        {
            TEST_RELEASE_URL
                .with(|u| u.borrow().clone())
                .unwrap_or_else(|| {
                    format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest")
                })
        }
        #[cfg(not(test))]
        {
            format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest")
        }
    };
    let user_agent = format!("User-Agent: SysPilot-Updater/{CURRENT_VERSION}");
    let mut cmd = crate::exec::new_tokio_command("curl");
    cmd.args([
        "-sS",
        "--fail",
        "--max-time",
        &RELEASE_FETCH_TIMEOUT_SECS.to_string(),
        "-H",
        "Accept: application/vnd.github+json",
        "-H",
        &user_agent,
        &url,
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true);

    let child = cmd
        .spawn()
        .map_err(|e| format!("failed to spawn curl: {e}"))?;
    let output = match timeout(
        Duration::from_secs(RELEASE_WAIT_TIMEOUT_SECS),
        child.wait_with_output(),
    )
    .await
    {
        Ok(res) => res.map_err(|e| format!("curl wait failed: {e}"))?,
        Err(_) => {
            return Err(format!(
                "fetch timed out after {RELEASE_WAIT_TIMEOUT_SECS}s"
            ));
        }
    };

    if !output.status.success() {
        let err_msg = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "curl error (exit {}): {}",
            output.status.code().unwrap_or(-1),
            err_msg.trim()
        ));
    }

    if output.stdout.len() > MAX_RELEASE_BYTES {
        return Err(format!(
            "GitHub release payload exceeded {MAX_RELEASE_BYTES} bytes"
        ));
    }

    serde_json::from_slice::<GitHubRelease>(&output.stdout)
        .map_err(|e| format!("failed to parse GitHub release JSON: {e}"))
}

pub async fn check_upstream_release(force_refresh: bool) -> Option<GitHubRelease> {
    let cache_path = get_release_cache_path();
    let cached = read_cached_release(&cache_path);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    if !force_refresh {
        if let Some(ref c) = cached {
            if now.saturating_sub(c.timestamp) < RELEASE_CACHE_TTL_SECS {
                return Some(c.release.clone());
            }
        }
    }

    match fetch_latest_github_release().await {
        Ok(rel) => {
            let info = CachedReleaseInfo {
                timestamp: now,
                release: rel.clone(),
            };
            let _ = write_cached_release(&cache_path, &info);
            Some(rel)
        }
        Err(_) => cached.map(|c| c.release),
    }
}

fn is_syspilot_pkg_dir_name(name: &str) -> bool {
    name.strip_prefix("syspilot-")
        .and_then(|rest| rest.chars().next())
        .is_some_and(|c| c.is_ascii_digit())
}

fn has_pacman_syspilot_entry(root: &Path) -> bool {
    let local_db = crate::sys_root::sub_path(root, "/var/lib/pacman/local");
    let Ok(entries) = std::fs::read_dir(local_db) else {
        return false;
    };
    entries.flatten().any(|entry| {
        entry
            .file_name()
            .to_str()
            .is_some_and(is_syspilot_pkg_dir_name)
    })
}

fn has_git_ancestor(start: &Path) -> bool {
    start.ancestors().any(|dir| dir.join(".git").exists())
}

fn has_valid_source_repo(state_dir: Option<&Path>) -> bool {
    let Some(base) = state_dir else {
        return false;
    };
    let repo_file = base.join("syspilot/source_repo");
    let Ok((bytes, _)) = read_bounded_regular_file(&repo_file, MAX_SOURCE_REPO_BYTES) else {
        return false;
    };
    let Ok(raw) = std::str::from_utf8(&bytes) else {
        return false;
    };
    let line = raw.lines().next().map(str::trim).unwrap_or("");
    let repo_path = Path::new(line);
    repo_path.is_absolute() && repo_path.join(".git").exists()
}

pub fn detect_install_origin_with_state_at(
    root: &Path,
    state_dir: Option<&Path>,
    exe_override: Option<&Path>,
    cwd_override: Option<&Path>,
) -> InstallOrigin {
    if let Some(exe) = exe_override {
        if exe.starts_with("/usr/bin") && has_pacman_syspilot_entry(root) {
            return InstallOrigin::Pacman;
        }
        if has_git_ancestor(exe) || has_valid_source_repo(state_dir) {
            return InstallOrigin::GitClone;
        }
        if cwd_override.is_some_and(has_git_ancestor) {
            return InstallOrigin::GitClone;
        }
        return InstallOrigin::Standalone;
    }
    if has_pacman_syspilot_entry(root)
        && crate::sys_root::sub_path(root, "/usr/bin/syspilot").exists()
    {
        return InstallOrigin::Pacman;
    }
    if has_valid_source_repo(state_dir) || cwd_override.is_some_and(has_git_ancestor) {
        return InstallOrigin::GitClone;
    }
    InstallOrigin::Standalone
}

pub fn detect_install_origin_at(
    root: &Path,
    exe_override: Option<&Path>,
    cwd_override: Option<&Path>,
) -> InstallOrigin {
    detect_install_origin_with_state_at(root, None, exe_override, cwd_override)
}

pub fn detect_install_origin() -> InstallOrigin {
    let exe = std::env::current_exe().ok();
    let state = state_base();
    detect_install_origin_with_state_at(Path::new("/"), Some(&state), exe.as_deref(), None)
}
