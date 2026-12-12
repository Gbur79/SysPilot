use crate::models::{FirmwareQuirk, StatusFirmware, state_base};
use crate::sys_root::sub_path;
use serde::{Deserialize, Serialize};
#[cfg(test)]
use std::cell::RefCell;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::time::timeout;

pub const FIRMWARE_CACHE_TTL_SECS: u64 = 43_200;
pub const MAX_FIRMWARE_CACHE_BYTES: u64 = 65_536;

static FIRMWARE_CACHE_SEQ: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
thread_local! {
    static TEST_FWUPD_ROOT: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static TEST_FWUPD_BIN: RefCell<Option<Option<PathBuf>>> = const { RefCell::new(None) };
    static TEST_FIRMWARE_CACHE_PATH: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static TEST_FIRMWARE_TIMEOUT: RefCell<Option<Duration>> = const { RefCell::new(None) };
}

#[cfg(test)]
pub fn set_test_fwupd_overrides(root: Option<PathBuf>, bin: Option<Option<PathBuf>>) {
    TEST_FWUPD_ROOT.with(|r| *r.borrow_mut() = root);
    TEST_FWUPD_BIN.with(|b| *b.borrow_mut() = bin);
}

#[cfg(test)]
pub fn set_test_firmware_cache_path(path: Option<PathBuf>) {
    TEST_FIRMWARE_CACHE_PATH.with(|p| *p.borrow_mut() = path);
}

#[cfg(test)]
pub fn set_test_firmware_timeout(timeout: Option<Duration>) {
    TEST_FIRMWARE_TIMEOUT.with(|t| *t.borrow_mut() = timeout);
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CachedFirmwareInfo {
    pub timestamp: u64,
    pub btime: u64,
    pub status: StatusFirmware,
}

pub fn firmware_cache_path_in(state_dir: &Path) -> PathBuf {
    state_dir.join("syspilot/firmware_cache.json")
}

pub fn get_firmware_cache_path() -> PathBuf {
    #[cfg(test)]
    if let Some(custom) = TEST_FIRMWARE_CACHE_PATH.with(|p| p.borrow().clone()) {
        return custom;
    }
    firmware_cache_path_in(&state_base())
}

fn active_firmware_btime() -> Option<u64> {
    #[cfg(test)]
    if let Some(root) = TEST_FWUPD_ROOT.with(|r| r.borrow().clone()) {
        return crate::triage::read_boot_epoch_secs_at(&root);
    }
    crate::triage::read_boot_epoch_secs_at(Path::new("/"))
}

pub fn is_firmware_cacheable(status: &StatusFirmware) -> bool {
    status.available && status.updates_count == 0 && status.pending_devices.is_empty()
}

pub fn is_firmware_cache_valid(
    cached: &CachedFirmwareInfo,
    now_secs: u64,
    current_btime: Option<u64>,
    force_refresh: bool,
) -> bool {
    if force_refresh {
        return false;
    }
    let Some(btime) = current_btime else {
        return false;
    };
    if cached.btime != btime || !is_firmware_cacheable(&cached.status) {
        return false;
    }
    now_secs
        .checked_sub(cached.timestamp)
        .is_some_and(|age| age < FIRMWARE_CACHE_TTL_SECS)
}

fn is_non_symlink_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

pub fn read_cached_firmware(cache_path: &Path) -> Option<CachedFirmwareInfo> {
    let parent = cache_path.parent()?;
    if !is_non_symlink_dir(parent) {
        return None;
    }
    let sym_meta = fs::symlink_metadata(cache_path).ok()?;
    if !sym_meta.is_file() {
        return None;
    }
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(cache_path)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() {
        return None;
    }
    let mut data = String::new();
    let read_bytes = file
        .take(MAX_FIRMWARE_CACHE_BYTES + 1)
        .read_to_string(&mut data)
        .ok()?;
    if read_bytes as u64 > MAX_FIRMWARE_CACHE_BYTES {
        return None;
    }
    serde_json::from_str(&data).ok()
}

pub fn write_cached_firmware_atomic(
    cache_path: &Path,
    info: &CachedFirmwareInfo,
) -> std::io::Result<()> {
    let parent = cache_path.parent().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "missing cache parent dir")
    })?;
    if let Ok(meta) = fs::symlink_metadata(parent) {
        if !meta.is_dir() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "refusing symlink or non-dir cache parent",
            ));
        }
    }
    let mut dir_builder = fs::DirBuilder::new();
    dir_builder.recursive(true).mode(0o700);
    dir_builder.create(parent)?;
    if let Ok(meta) = fs::symlink_metadata(cache_path) {
        if !meta.is_file() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "refusing symlink or non-regular cache file",
            ));
        }
    }
    let json_bytes = serde_json::to_vec_pretty(info)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let pid = std::process::id();
    let seq = FIRMWARE_CACHE_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_path = parent.join(format!(".firmware_cache.json.tmp.{pid}.{seq}.{nanos}"));
    let write_res = (|| -> std::io::Result<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(libc::O_NOFOLLOW)
            .mode(0o600)
            .open(&tmp_path)?;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        file.write_all(&json_bytes)?;
        file.flush()?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }
    if let Err(e) = fs::rename(&tmp_path, cache_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }
    if let Ok(dir) = fs::File::open(parent) {
        let _ = dir.sync_all();
    }
    Ok(())
}

pub fn invalidate_firmware_cache(cache_path: &Path) {
    if cache_path.parent().is_some_and(is_non_symlink_dir) {
        if let Ok(meta) = fs::symlink_metadata(cache_path) {
            if meta.is_file() {
                let _ = fs::remove_file(cache_path);
            }
        }
    }
}

pub fn parse_timeout_ms(raw: Option<&str>, default_ms: u64) -> Duration {
    let ms = raw
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|&ms| ms > 0)
        .unwrap_or(default_ms);
    Duration::from_millis(ms)
}

pub fn default_firmware_timeout() -> Duration {
    #[cfg(test)]
    if let Some(d) = TEST_FIRMWARE_TIMEOUT.with(|t| *t.borrow()) {
        return d;
    }
    parse_timeout_ms(
        std::env::var("SYSPILOT_FIRMWARE_TIMEOUT_MS")
            .ok()
            .as_deref(),
        3500,
    )
}

pub fn is_secure_boot_enabled_at(root: &Path) -> bool {
    let sb_var = sub_path(
        root,
        "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c",
    );
    match fs::read(sb_var) {
        Ok(data) => data.get(4).copied() == Some(1),
        Err(_) => false,
    }
}

pub fn is_secure_boot_enabled() -> bool {
    #[cfg(test)]
    if let Some(root) = TEST_FWUPD_ROOT.with(|r| r.borrow().clone()) {
        return is_secure_boot_enabled_at(&root);
    }
    is_secure_boot_enabled_at(Path::new("/"))
}

#[derive(Debug, Deserialize)]
struct FwupdOutput {
    #[serde(default, rename = "Devices")]
    devices: Vec<FwupdDevice>,
}

#[derive(Debug, Deserialize)]
pub struct FwupdDevice {
    #[serde(default, rename = "Name")]
    pub name: Option<String>,
    #[serde(default, rename = "Plugin")]
    pub plugin: Option<String>,
    #[serde(default, rename = "Protocol")]
    pub protocol: Option<String>,
    #[serde(default, rename = "Protocols")]
    pub protocols: Option<Vec<String>>,
    #[serde(default, rename = "UpdateState")]
    pub update_state: Option<i64>,
    #[serde(default, rename = "UpdateError")]
    pub update_error: Option<String>,
}

pub fn parse_fwupd_devices(
    devices: Vec<FwupdDevice>,
    secure_boot_active: bool,
) -> (u32, u32, Vec<String>, Vec<FirmwareQuirk>) {
    let devices_monitored = devices.len() as u32;
    let mut pending_names = Vec::new();
    let mut bypassed = Vec::new();

    for d in devices {
        let dev_name = d.name.unwrap_or_else(|| "Unknown".into());
        let dev_name_lower = dev_name.to_ascii_lowercase();
        let plugin = d.plugin.unwrap_or_default().to_ascii_lowercase();
        let protocol = d.protocol.unwrap_or_default().to_ascii_lowercase();
        let protocols: Vec<String> = d
            .protocols
            .unwrap_or_default()
            .into_iter()
            .map(|p| p.to_ascii_lowercase())
            .collect();
        let err_lower = d
            .update_error
            .as_deref()
            .unwrap_or_default()
            .to_ascii_lowercase();

        let has_nvram_error = ["nvram", "no space left", "insufficient space"]
            .iter()
            .any(|pat| err_lower.contains(pat));

        let is_sb_plugin =
            ["uefi_kek", "uefi_dbx", "uefi_db", "uefi_pk"].contains(&plugin.as_str());
        let is_sb_proto = std::iter::once(protocol.as_str())
            .chain(protocols.iter().map(String::as_str))
            .any(|p| p.starts_with("org.uefi.dbx"));
        let is_sb_name = ["kek", "dbx", "uefi ca", "revocation"]
            .iter()
            .any(|pat| dev_name_lower.contains(pat));

        let is_sb_cert = is_sb_plugin || is_sb_proto || is_sb_name;

        if (is_sb_cert && !secure_boot_active) || has_nvram_error {
            let reason = if has_nvram_error {
                "NVRAM write limit (insufficient NVRAM storage)".into()
            } else {
                "NVRAM write limit (Secure Boot disabled)".into()
            };
            bypassed.push(FirmwareQuirk {
                name: dev_name,
                plugin,
                reason,
            });
        } else {
            pending_names.push(dev_name);
        }
    }

    let updates_count = pending_names.len() as u32;
    (updates_count, devices_monitored, pending_names, bypassed)
}

pub async fn check_firmware_updates(skip: bool) -> StatusFirmware {
    check_firmware_updates_with_options(skip, false).await
}

pub async fn check_firmware_updates_with_options(
    skip: bool,
    force_refresh: bool,
) -> StatusFirmware {
    let cache_path = get_firmware_cache_path();
    let current_btime = active_firmware_btime();
    check_firmware_updates_with_cache(skip, force_refresh, &cache_path, current_btime).await
}

pub async fn check_firmware_updates_at(
    skip: bool,
    force_refresh: bool,
    state_dir: &Path,
    root: &Path,
) -> StatusFirmware {
    let cache_path = firmware_cache_path_in(state_dir);
    let current_btime = crate::triage::read_boot_epoch_secs_at(root);
    check_firmware_updates_with_cache(skip, force_refresh, &cache_path, current_btime).await
}

async fn check_firmware_updates_with_cache(
    skip: bool,
    force_refresh: bool,
    cache_path: &Path,
    current_btime: Option<u64>,
) -> StatusFirmware {
    if skip {
        return StatusFirmware {
            available: false,
            tool: "fwupd".into(),
            reason: "skipped".into(),
            updates_count: 0,
            devices_monitored: 0,
            pending_devices: Vec::new(),
            bypassed_quirks: Vec::new(),
        };
    }
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Some(cached) = read_cached_firmware(cache_path) {
        if is_firmware_cache_valid(&cached, now_secs, current_btime, force_refresh) {
            return cached.status;
        }
    }
    let status = probe_live_fwupdmgr().await;
    if is_firmware_cacheable(&status) {
        if let Some(btime) = current_btime {
            let info = CachedFirmwareInfo {
                timestamp: now_secs,
                btime,
                status: status.clone(),
            };
            let _ = write_cached_firmware_atomic(cache_path, &info);
        }
    } else {
        invalidate_firmware_cache(cache_path);
    }
    status
}

async fn probe_live_fwupdmgr() -> StatusFirmware {
    let fwupd_opt = {
        #[cfg(test)]
        {
            TEST_FWUPD_BIN
                .with(|b| b.borrow().clone())
                .unwrap_or_else(|| crate::updater::find_executable("fwupdmgr"))
        }
        #[cfg(not(test))]
        {
            crate::updater::find_executable("fwupdmgr")
        }
    };

    let Some(fwupd_bin) = fwupd_opt else {
        return StatusFirmware {
            available: false,
            tool: "fwupd".into(),
            reason: "not_installed".into(),
            updates_count: 0,
            devices_monitored: 0,
            pending_devices: Vec::new(),
            bypassed_quirks: Vec::new(),
        };
    };

    let run_cmd = async {
        let mut cmd = crate::exec::new_tokio_command(fwupd_bin);
        cmd.args(["get-updates", "--no-unreported-check", "--json"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let child = cmd.spawn()?;
        child.wait_with_output().await
    };

    match timeout(default_firmware_timeout(), run_cmd).await {
        Ok(Ok(output)) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr).to_ascii_lowercase();
            let trimmed = stdout.trim();

            if output.status.success() {
                if trimmed.is_empty() {
                    return StatusFirmware {
                        available: true,
                        tool: "fwupd".into(),
                        reason: String::new(),
                        updates_count: 0,
                        devices_monitored: 0,
                        pending_devices: Vec::new(),
                        bypassed_quirks: Vec::new(),
                    };
                }
                match serde_json::from_str::<FwupdOutput>(trimmed) {
                    Ok(data) => {
                        let sb_active = is_secure_boot_enabled();
                        let (updates_count, devices_monitored, pending_devices, bypassed_quirks) =
                            parse_fwupd_devices(data.devices, sb_active);

                        StatusFirmware {
                            available: true,
                            tool: "fwupd".into(),
                            reason: String::new(),
                            updates_count,
                            devices_monitored,
                            pending_devices,
                            bypassed_quirks,
                        }
                    }
                    Err(e) => StatusFirmware {
                        available: false,
                        tool: "fwupd".into(),
                        reason: format!("parse_error: {e}"),
                        updates_count: 0,
                        devices_monitored: 0,
                        pending_devices: Vec::new(),
                        bypassed_quirks: Vec::new(),
                    },
                }
            } else if output.status.code() == Some(2) || stderr.contains("no updatable devices") {
                StatusFirmware {
                    available: true,
                    tool: "fwupd".into(),
                    reason: String::new(),
                    updates_count: 0,
                    devices_monitored: 0,
                    pending_devices: Vec::new(),
                    bypassed_quirks: Vec::new(),
                }
            } else {
                StatusFirmware {
                    available: false,
                    tool: "fwupd".into(),
                    reason: format!("exit_{}", output.status.code().unwrap_or(-1)),
                    updates_count: 0,
                    devices_monitored: 0,
                    pending_devices: Vec::new(),
                    bypassed_quirks: Vec::new(),
                }
            }
        }
        Ok(Err(e)) => StatusFirmware {
            available: false,
            tool: "fwupd".into(),
            reason: format!("io_error: {e}"),
            updates_count: 0,
            devices_monitored: 0,
            pending_devices: Vec::new(),
            bypassed_quirks: Vec::new(),
        },
        Err(_) => StatusFirmware {
            available: false,
            tool: "fwupd".into(),
            reason: "timeout".into(),
            updates_count: 0,
            devices_monitored: 0,
            pending_devices: Vec::new(),
            bypassed_quirks: Vec::new(),
        },
    }
}
