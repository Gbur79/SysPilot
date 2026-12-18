use crate::release::read_bounded_regular_file;
use crate::sys_root::sub_path;
use crate::updater::validate_secure_runtime_dir_meta;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::io::{AsRawFd, RawFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const MAX_PERIPHERAL_CACHE_BYTES: usize = 65_536;
pub const MAX_SYSFS_ATTR_BYTES: usize = 4_096;
pub const MAX_USB_IDS_BYTES: usize = 2_097_152;
pub const LOW_BATTERY_WARN_THRESHOLD_PCT: u8 = 10;
pub const LOW_BATTERY_HYSTERESIS_PCT: u8 = 5;
pub const MAX_DEVICE_LOW_BATT_THRESHOLD_PCT: u8 = 50;
pub const TIGHT_POLLING_THRESHOLD_PCT: u8 = 15;
const RAZER_VENDOR_ID: u16 = 0x1532;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RazerPidSpec {
    pid: u16,
    kind: PeripheralKind,
    is_wired: bool,
    wireless_sibling_pid: Option<u16>,
}
const SUPPORTED_RAZER_PID_SPECS: &[RazerPidSpec] = &[
    RazerPidSpec {
        pid: 0x0290,
        kind: PeripheralKind::Keyboard,
        is_wired: false,
        wireless_sibling_pid: None,
    },
    RazerPidSpec {
        pid: 0x0292,
        kind: PeripheralKind::Keyboard,
        is_wired: true,
        wireless_sibling_pid: Some(0x0290),
    },
    RazerPidSpec {
        pid: 0x00B7,
        kind: PeripheralKind::Mouse,
        is_wired: false,
        wireless_sibling_pid: None,
    },
    RazerPidSpec {
        pid: 0x00B6,
        kind: PeripheralKind::Mouse,
        is_wired: true,
        wireless_sibling_pid: Some(0x00B7),
    },
];
const RAZER_CONTROL_INTERFACE_NUM: &str = "02";
const RAZER_KEYBOARD_PROTOCOL: &str = "01";
const RAZER_REPORT_LEN: usize = 90;
const HIDRAW_FEATURE_LEN: usize = 91;
// <linux/hidraw.h>: _IOC(_IOC_WRITE|_IOC_READ, 'H', 0x06/0x07, 91)
const HIDIOCSFEATURE_91: libc::Ioctl = 0xc05b_4806;
const HIDIOCGFEATURE_91: libc::Ioctl = 0xc05b_4807;
const FLOCK_EX_NB: libc::c_int = 6;
const _: () = assert!(FLOCK_EX_NB == (libc::LOCK_EX | libc::LOCK_NB));
const RAZER_IO_SETTLE_DELAY: Duration = Duration::from_millis(25);
const RAZER_RETRY_BACKOFF: Duration = Duration::from_millis(60);
const RAZER_MAX_RETRIES: usize = 2;
const RAZER_FLOCK_MAX_ATTEMPTS: usize = 10;
const RAZER_FLOCK_RETRY_DELAY: Duration = Duration::from_millis(25);

#[cfg(test)]
thread_local! {
    static TEST_RAZER_FLOCK_RETRY_DELAY: std::cell::RefCell<Option<Duration>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn set_test_razer_flock_retry_delay(delay: Option<Duration>) {
    TEST_RAZER_FLOCK_RETRY_DELAY.with(|d| *d.borrow_mut() = delay);
}

pub(crate) fn active_razer_flock_retry_delay() -> Duration {
    #[cfg(test)]
    if let Some(delay) = TEST_RAZER_FLOCK_RETRY_DELAY.with(|d| *d.borrow()) {
        return delay;
    }
    RAZER_FLOCK_RETRY_DELAY
}
const RAZER_STATUS_BUSY: u8 = 0x01;
const RAZER_STATUS_OK: u8 = 0x02;
const RAZER_STATUS_TIMEOUT: u8 = 0x04;
const CMD_CLASS_INFO: u8 = 0x00;
const CMD_ID_GET_FIRMWARE: u8 = 0x81;
const CMD_SIZE_GET_FIRMWARE: u8 = 0x02;
const CMD_ID_GET_SERIAL: u8 = 0x82;
const CMD_SIZE_GET_SERIAL: u8 = 0x16;
const CMD_ID_GET_POLLING_RATE: u8 = 0x85;
const CMD_SIZE_GET_POLLING_RATE: u8 = 0x01;
const CMD_ID_DUALLINK_STATUS: u8 = 0xBF;
const CMD_SIZE_DUALLINK_STATUS: u8 = 0x50;
const CMD_ID_DUALLINK_PRIMARY: u8 = 0xC5;
const CMD_SIZE_DUALLINK_PRIMARY: u8 = 0x03;
const CMD_CLASS_DPI: u8 = 0x04;
const CMD_ID_GET_DPI_XY: u8 = 0x85;
const CMD_SIZE_GET_DPI_XY: u8 = 0x07;
const RAZER_VARSTORE: u8 = 0x01;
const RAZER_TX_MODULUS: u8 = 31;
const RAZER_LEGACY_SLAVE_TX: u8 = 0x1f;
const CMD_CLASS_POWER: u8 = 0x07;
const CMD_ID_GET_BATTERY: u8 = 0x80;
const CMD_ID_GET_LOW_BATT_THRESHOLD: u8 = 0x82;
const CMD_SIZE_LOW_BATT_THRESHOLD: u8 = 0x01;
const CMD_ID_GET_IDLE_TIMER: u8 = 0x83;
const CMD_SIZE_IDLE_TIMER: u8 = 0x02;
const CMD_ID_GET_CHARGING: u8 = 0x84;
const CMD_SIZE_POWER: u8 = 0x02;

static PERIPHERAL_CACHE_SEQ: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
thread_local! {
    static TEST_PERIPHERAL_SYS_ROOT: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
    static TEST_PERIPHERAL_RUNTIME_DIR: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub fn set_test_peripheral_overrides(sys_root: Option<PathBuf>, runtime_dir: Option<PathBuf>) {
    TEST_PERIPHERAL_SYS_ROOT.with(|r| *r.borrow_mut() = sys_root);
    TEST_PERIPHERAL_RUNTIME_DIR.with(|d| *d.borrow_mut() = runtime_dir);
}

fn effective_sys_root() -> PathBuf {
    #[cfg(test)]
    if let Some(root) = TEST_PERIPHERAL_SYS_ROOT.with(|r| r.borrow().clone()) {
        return root;
    }
    PathBuf::from("/")
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PeripheralKind {
    Keyboard,
    Mouse,
    Gamepad,
    Device,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PeripheralSource {
    SysfsPowerSupply,
    RazerHidraw,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PeripheralCapacityLevel {
    Critical,
    Low,
    Normal,
    High,
    Full,
}

impl PeripheralCapacityLevel {
    pub fn as_label(self) -> &'static str {
        match self {
            Self::Critical => "Critical",
            Self::Low => "Low",
            Self::Normal => "Normal",
            Self::High => "High",
            Self::Full => "Full",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PeripheralBattery {
    pub name: String,
    pub kind: PeripheralKind,
    pub percentage: Option<u8>,
    #[serde(default)]
    pub charging: Option<bool>,
    pub online: bool,
    pub source: PeripheralSource,
    #[serde(default)]
    pub last_seen_epoch: Option<u64>,
    #[serde(default)]
    pub capacity_level: Option<PeripheralCapacityLevel>,
    #[serde(default)]
    pub low_battery_threshold_pct: Option<u8>,
    #[serde(default)]
    pub idle_timer_secs: Option<u16>,
    #[serde(default)]
    pub polling_hz: Option<u16>,
    #[serde(default)]
    pub dpi_xy: Option<(u16, u16)>,
    #[serde(default)]
    pub firmware_version: Option<String>,
    #[serde(default)]
    pub shared_dongle: bool,
    #[serde(default)]
    pub dongle_pid: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RazerLkgEntry {
    pub serial: String,
    pub name: String,
    pub kind: PeripheralKind,
    pub percentage: u8,
    pub last_seen_epoch: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct PeripheralBatteryCache {
    pub schema_version: u32,
    pub updated_epoch: u64,
    pub devices: Vec<PeripheralBattery>,
    pub tier1_devices: Vec<PeripheralBattery>,
    pub tier2_devices: Vec<PeripheralBattery>,
    pub razer_lkg: BTreeMap<String, RazerLkgEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeripheralRefreshMode {
    Tier1,
    Tier1Link,
    Full,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeripheralRefreshResult {
    pub devices: Vec<PeripheralBattery>,
    pub escalated_full: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SlotLinkState {
    pub last_connected: Option<bool>,
    pub last_emitted_online: Option<bool>,
    pub consecutive_misses: u8,
    pub mismatch_streak: u8,
    pub skips_remaining: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PeripheralLinkTracker {
    pub slots: BTreeMap<(u16, u16), SlotLinkState>,
    pub wired_pids: BTreeSet<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RazerResponseError {
    BadCrc,
    HeaderMismatch,
    Busy,
    Timeout,
    CommandFailed(u8),
    EmptyOrInvalidSerial,
}

pub fn effective_low_battery_threshold_pct(p: &PeripheralBattery) -> u8 {
    p.low_battery_threshold_pct
        .filter(|&t| (1..=MAX_DEVICE_LOW_BATT_THRESHOLD_PCT).contains(&t))
        .map_or(LOW_BATTERY_WARN_THRESHOLD_PCT, |t| {
            t.max(LOW_BATTERY_WARN_THRESHOLD_PCT)
        })
}

pub fn is_peripheral_low_battery(p: &PeripheralBattery) -> bool {
    if !p.online || p.charging == Some(true) {
        return false;
    }
    if let Some(pct) = p.percentage {
        return pct <= effective_low_battery_threshold_pct(p);
    }
    matches!(
        p.capacity_level,
        Some(PeripheralCapacityLevel::Low | PeripheralCapacityLevel::Critical)
    )
}

pub fn is_peripheral_tight_polling_needed(peripherals: &[PeripheralBattery]) -> bool {
    peripherals.iter().any(|p| {
        p.online
            && p.charging != Some(true)
            && (p.percentage.is_some_and(|pct| {
                pct <= effective_low_battery_threshold_pct(p).max(TIGHT_POLLING_THRESHOLD_PCT)
            }) || (p.percentage.is_none()
                && matches!(
                    p.capacity_level,
                    Some(PeripheralCapacityLevel::Low | PeripheralCapacityLevel::Critical)
                )))
    })
}

pub fn format_peripheral_entry(p: &PeripheralBattery) -> String {
    if p.online {
        let level_label = if p.capacity_level == Some(PeripheralCapacityLevel::Full) {
            Some("Full".to_string())
        } else if let Some(pct) = p.percentage {
            Some(format!("{pct}%"))
        } else {
            p.capacity_level.map(|lvl| lvl.as_label().to_string())
        };
        let base = match (p.charging == Some(true), &level_label) {
            (true, Some(lvl)) => format!("{} {}", p.name, lvl),
            (true, None) => format!("{} charging", p.name),
            (false, Some(lvl)) => format!("{} {}", p.name, lvl),
            (false, None) => format!("{} online", p.name),
        };
        let mut extras = Vec::new();
        if p.charging == Some(true) && level_label.is_some() {
            extras.push("charging".to_string());
        }
        if let Some(hz) = p.polling_hz {
            extras.push(format!("{hz}Hz"));
        }
        if let Some((x, y)) = p.dpi_xy {
            if x == y {
                extras.push(format!("{x} DPI"));
            } else {
                extras.push(format!("{x}x{y} DPI"));
            }
        }
        if extras.is_empty() {
            base
        } else {
            format!("{base} ({})", extras.join(" \u{00b7} "))
        }
    } else {
        match (p.percentage, p.capacity_level) {
            (Some(pct), _) => format!("{}: offline (last {}%)", p.name, pct),
            (None, Some(lvl)) => format!("{}: offline (last {})", p.name, lvl.as_label()),
            (None, None) => format!("{}: offline", p.name),
        }
    }
}

pub fn format_peripheral_tooltip_line(peripherals: &[PeripheralBattery]) -> Option<String> {
    if peripherals.is_empty() {
        return None;
    }
    let parts: Vec<String> = peripherals.iter().map(format_peripheral_entry).collect();
    Some(format!("Peripherals: {}", parts.join(", ")))
}

fn current_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn peripheral_runtime_dir_from(xdg_runtime_dir: Option<&Path>, uid: u32) -> PathBuf {
    match xdg_runtime_dir {
        Some(dir) if !dir.as_os_str().is_empty() => dir.join("syspilot"),
        _ => std::env::temp_dir().join(format!("syspilot-{uid}")),
    }
}

pub fn ensure_secure_peripheral_runtime_dir(dir: &Path, uid: u32) -> std::io::Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(true).mode(0o700);
    builder.create(dir)?;
    let meta = fs::symlink_metadata(dir)?;
    if !validate_secure_runtime_dir_meta(
        meta.is_dir(),
        meta.file_type().is_symlink(),
        meta.uid(),
        uid,
    ) {
        return Err(io_perm_denied("insecure peripheral runtime dir"));
    }
    Ok(())
}

fn default_runtime_dir() -> PathBuf {
    #[cfg(test)]
    if let Some(dir) = TEST_PERIPHERAL_RUNTIME_DIR.with(|d| d.borrow().clone()) {
        return dir;
    }
    let uid = unsafe { libc::getuid() };
    let env_dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    peripheral_runtime_dir_from(env_dir.as_deref(), uid)
}

pub fn peripheral_battery_cache_path() -> PathBuf {
    default_runtime_dir().join("peripheral-battery.json")
}

fn peripheral_lock_path() -> PathBuf {
    default_runtime_dir().join("razer-hidraw.lock")
}

fn read_sysfs_attr(path: &Path) -> Option<String> {
    let (bytes, _) = read_bounded_regular_file(path, MAX_SYSFS_ATTR_BYTES).ok()?;
    let text = String::from_utf8_lossy(&bytes).trim().to_string();
    Some(text)
}

const KIND_KEYWORDS: &[(&[&str], PeripheralKind)] = &[
    (&["keyboard", "kbd", "keychron"], PeripheralKind::Keyboard),
    (
        &[
            "mouse",
            "deathadder",
            "viper",
            "basilisk",
            "mx master",
            "mx vertical",
        ],
        PeripheralKind::Mouse,
    ),
    (
        &[
            "gamepad",
            "controller",
            "dualsense",
            "dualshock",
            "xbox",
            "joystick",
        ],
        PeripheralKind::Gamepad,
    ),
];

fn infer_peripheral_kind(raw_type: Option<&str>, name: &str) -> PeripheralKind {
    for text in raw_type.into_iter().chain(std::iter::once(name)) {
        let low = text.to_ascii_lowercase();
        for &(patterns, kind) in KIND_KEYWORDS {
            if patterns.iter().any(|pat| low.contains(pat)) {
                return kind;
            }
        }
    }
    PeripheralKind::Device
}

fn parse_capacity_level(raw: &str) -> Option<PeripheralCapacityLevel> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "critical" => Some(PeripheralCapacityLevel::Critical),
        "low" => Some(PeripheralCapacityLevel::Low),
        "normal" => Some(PeripheralCapacityLevel::Normal),
        "high" => Some(PeripheralCapacityLevel::High),
        "full" => Some(PeripheralCapacityLevel::Full),
        _ => None,
    }
}

fn parse_sysfs_charging_status(status: &str) -> Option<bool> {
    let trimmed = status.trim();
    if trimmed.eq_ignore_ascii_case("Charging") {
        Some(true)
    } else if trimmed.eq_ignore_ascii_case("Discharging")
        || trimmed.eq_ignore_ascii_case("Not charging")
        || trimmed.eq_ignore_ascii_case("Full")
    {
        Some(false)
    } else {
        None
    }
}

pub fn read_sysfs_peripherals_at(root: &Path) -> Vec<PeripheralBattery> {
    read_sysfs_peripherals_at_epoch(root, current_epoch_secs())
}

pub fn read_sysfs_peripherals_at_epoch(root: &Path, now_epoch: u64) -> Vec<PeripheralBattery> {
    let ps_dir = sub_path(root, "/sys/class/power_supply");
    let Ok(entries) = fs::read_dir(ps_dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();

    let mut out = Vec::new();
    for dev_dir in paths {
        let Some(scope) = read_sysfs_attr(&dev_dir.join("scope")) else {
            continue;
        };
        if scope != "Device" {
            continue;
        }
        let percentage = read_sysfs_attr(&dev_dir.join("capacity"))
            .and_then(|s| s.parse::<u8>().ok())
            .filter(|&pct| pct <= 100);
        let capacity_level =
            read_sysfs_attr(&dev_dir.join("capacity_level")).and_then(|s| parse_capacity_level(&s));
        let status = read_sysfs_attr(&dev_dir.join("status")).unwrap_or_default();
        let charging = parse_sysfs_charging_status(&status);

        let explicit_offline = read_sysfs_attr(&dev_dir.join("online")).as_deref() == Some("0")
            || read_sysfs_attr(&dev_dir.join("present")).as_deref() == Some("0");
        let online = !explicit_offline && (percentage.is_some() || capacity_level.is_some());

        let fallback_name = dev_dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Wireless Device".to_string());
        let name = read_sysfs_attr(&dev_dir.join("model_name"))
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback_name);
        let raw_type = read_sysfs_attr(&dev_dir.join("type"));
        let kind = infer_peripheral_kind(raw_type.as_deref(), &name);

        out.push(PeripheralBattery {
            name,
            kind,
            percentage,
            charging,
            online,
            source: PeripheralSource::SysfsPowerSupply,
            last_seen_epoch: online.then_some(now_epoch),
            capacity_level,
            low_battery_threshold_pct: None,
            idle_timer_secs: None,
            polling_hz: None,
            dpi_xy: None,
            firmware_version: None,
            shared_dongle: false,
            dongle_pid: None,
        });
    }
    out
}

pub fn compute_razer_crc(frame: &[u8; RAZER_REPORT_LEN]) -> u8 {
    frame[2..88].iter().fold(0u8, |acc, &b| acc ^ b)
}

pub fn build_razer_report(
    tx: u8,
    data_size: u8,
    cmd_class: u8,
    cmd_id: u8,
) -> [u8; RAZER_REPORT_LEN] {
    let mut frame = [0u8; RAZER_REPORT_LEN];
    frame[0] = 0x00;
    frame[1] = tx;
    frame[5] = data_size;
    frame[6] = cmd_class;
    frame[7] = cmd_id;
    frame[88] = compute_razer_crc(&frame);
    frame
}

pub fn validate_razer_response(
    frame: &[u8; RAZER_REPORT_LEN],
    expected_tx: u8,
    expected_class: u8,
    expected_id: u8,
) -> Result<(), RazerResponseError> {
    if compute_razer_crc(frame) != frame[88] {
        return Err(RazerResponseError::BadCrc);
    }
    if frame[1] != expected_tx || frame[6] != expected_class || frame[7] != expected_id {
        return Err(RazerResponseError::HeaderMismatch);
    }
    match frame[0] {
        RAZER_STATUS_OK => Ok(()),
        RAZER_STATUS_BUSY => Err(RazerResponseError::Busy),
        RAZER_STATUS_TIMEOUT => Err(RazerResponseError::Timeout),
        other => Err(RazerResponseError::CommandFailed(other)),
    }
}

pub fn parse_razer_serial(
    frame: &[u8; RAZER_REPORT_LEN],
    expected_tx: u8,
) -> Result<String, RazerResponseError> {
    validate_razer_response(frame, expected_tx, CMD_CLASS_INFO, CMD_ID_GET_SERIAL)?;
    let raw_bytes = &frame[8..30];
    let end = raw_bytes
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(raw_bytes.len());
    let slice = &raw_bytes[..end];
    if slice.is_empty() || !slice.iter().all(|&b| b.is_ascii_graphic()) {
        return Err(RazerResponseError::EmptyOrInvalidSerial);
    }
    Ok(String::from_utf8_lossy(slice).into_owned())
}

fn scale_razer_raw_battery(raw: u8) -> u8 {
    let scaled = (u16::from(raw) * 100 + 127) / 255;
    scaled.min(100) as u8
}

pub fn parse_razer_battery_raw(
    frame: &[u8; RAZER_REPORT_LEN],
    expected_tx: u8,
) -> Result<(u8, Option<PeripheralCapacityLevel>), RazerResponseError> {
    validate_razer_response(frame, expected_tx, CMD_CLASS_POWER, CMD_ID_GET_BATTERY)?;
    let raw = frame[9];
    let level = (raw == u8::MAX).then_some(PeripheralCapacityLevel::Full);
    Ok((scale_razer_raw_battery(raw), level))
}

pub fn parse_razer_battery(
    frame: &[u8; RAZER_REPORT_LEN],
    expected_tx: u8,
) -> Result<u8, RazerResponseError> {
    parse_razer_battery_raw(frame, expected_tx).map(|(pct, _)| pct)
}

pub fn parse_razer_charging(
    frame: &[u8; RAZER_REPORT_LEN],
    expected_tx: u8,
) -> Result<bool, RazerResponseError> {
    validate_razer_response(frame, expected_tx, CMD_CLASS_POWER, CMD_ID_GET_CHARGING)?;
    Ok(frame[9] != 0)
}

pub fn parse_razer_low_battery_threshold(
    frame: &[u8; RAZER_REPORT_LEN],
    expected_tx: u8,
) -> Result<Option<u8>, RazerResponseError> {
    validate_razer_response(
        frame,
        expected_tx,
        CMD_CLASS_POWER,
        CMD_ID_GET_LOW_BATT_THRESHOLD,
    )?;
    // Sentinels 0x00 (0%) and 0xff (100%) are rejected by the 1..=50% bounds check below.
    let pct = scale_razer_raw_battery(frame[8]);
    Ok(((1..=MAX_DEVICE_LOW_BATT_THRESHOLD_PCT).contains(&pct)).then_some(pct))
}

pub fn parse_razer_idle_timer(
    frame: &[u8; RAZER_REPORT_LEN],
    expected_tx: u8,
) -> Result<u16, RazerResponseError> {
    validate_razer_response(frame, expected_tx, CMD_CLASS_POWER, CMD_ID_GET_IDLE_TIMER)?;
    Ok(u16::from_be_bytes([frame[8], frame[9]]))
}

pub fn parse_razer_firmware(
    frame: &[u8; RAZER_REPORT_LEN],
    expected_tx: u8,
) -> Result<Option<String>, RazerResponseError> {
    validate_razer_response(frame, expected_tx, CMD_CLASS_INFO, CMD_ID_GET_FIRMWARE)?;
    if frame[8] == 0 && frame[9] == 0 {
        return Ok(None);
    }
    Ok(Some(format!("v{}.{:02}", frame[8], frame[9])))
}

pub fn parse_razer_polling_rate(
    frame: &[u8; RAZER_REPORT_LEN],
    expected_tx: u8,
) -> Result<Option<u16>, RazerResponseError> {
    validate_razer_response(frame, expected_tx, CMD_CLASS_INFO, CMD_ID_GET_POLLING_RATE)?;
    let hz = match frame[8] {
        1 | 2 | 3 | 4 | 5 | 8 | 10 => Some(1000 / u16::from(frame[8])),
        _ => None,
    };
    Ok(hz)
}

pub fn parse_razer_dpi_xy(
    frame: &[u8; RAZER_REPORT_LEN],
    expected_tx: u8,
) -> Result<Option<(u16, u16)>, RazerResponseError> {
    validate_razer_response(frame, expected_tx, CMD_CLASS_DPI, CMD_ID_GET_DPI_XY)?;
    let x = u16::from_be_bytes([frame[9], frame[10]]);
    let y = u16::from_be_bytes([frame[11], frame[12]]);
    Ok((x > 0 && y > 0).then_some((x, y)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DualLinkEntry {
    pub pid: u16,
    pub connected: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DualLinkPrimary {
    pub device_type: u8,
    pub pid: u16,
}

pub fn next_duallink_tx(seq: &mut u8, is_master: bool) -> u8 {
    let slot = *seq % RAZER_TX_MODULUS;
    *seq = slot + 1;
    if is_master { slot + 0x80 } else { slot }
}

pub fn device_type_to_peripheral_kind(dev_type: u8) -> PeripheralKind {
    match dev_type {
        1 => PeripheralKind::Mouse,
        2 => PeripheralKind::Keyboard,
        4..=7 => PeripheralKind::Gamepad,
        _ => PeripheralKind::Device,
    }
}

pub fn parse_razer_duallink_status(
    frame: &[u8; RAZER_REPORT_LEN],
    expected_tx: u8,
) -> Result<Vec<DualLinkEntry>, RazerResponseError> {
    validate_razer_response(frame, expected_tx, CMD_CLASS_INFO, CMD_ID_DUALLINK_STATUS)?;
    let data_len = usize::from(frame[5]).min(80);
    if data_len == 0 {
        return Ok(Vec::new());
    }
    let count = usize::from(frame[8]);
    let entries = frame[9..8 + data_len]
        .chunks_exact(3)
        .take(count)
        .map(|chunk| DualLinkEntry {
            pid: u16::from_be_bytes([chunk[1], chunk[2]]),
            connected: chunk[0] == 1,
        })
        .collect();
    Ok(entries)
}

pub fn parse_razer_duallink_primary(
    frame: &[u8; RAZER_REPORT_LEN],
    expected_tx: u8,
) -> Result<DualLinkPrimary, RazerResponseError> {
    validate_razer_response(frame, expected_tx, CMD_CLASS_INFO, CMD_ID_DUALLINK_PRIMARY)?;
    if frame[5] < 3 {
        return Err(RazerResponseError::HeaderMismatch);
    }
    Ok(DualLinkPrimary {
        device_type: frame[8],
        pid: u16::from_be_bytes([frame[9], frame[10]]),
    })
}

const KNOWN_RAZER_PIDS: &[(u16, &str, PeripheralKind)] = &[
    (0x00B6, "Razer DeathAdder V3 Pro", PeripheralKind::Mouse),
    (0x00B7, "Razer DeathAdder V3 Pro", PeripheralKind::Mouse),
    (
        0x0290,
        "Razer DeathStalker V2 Pro",
        PeripheralKind::Keyboard,
    ),
    (
        0x0291,
        "Razer DeathStalker V2 Pro",
        PeripheralKind::Keyboard,
    ),
    (
        0x0292,
        "Razer DeathStalker V2 Pro",
        PeripheralKind::Keyboard,
    ),
];

fn lookup_usb_ids_razer_name(path: &Path, pid: u16) -> Option<String> {
    let (bytes, _) = read_bounded_regular_file(path, MAX_USB_IDS_BYTES).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut in_razer = false;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix('\t') {
            if in_razer && !rest.starts_with('\t') {
                if let Some((hex_pid, model)) = rest.split_once(char::is_whitespace) {
                    if u16::from_str_radix(hex_pid, 16) == Ok(pid) {
                        let trimmed = model.trim();
                        if !trimmed.is_empty() {
                            return Some(
                                if trimmed
                                    .as_bytes()
                                    .get(..5)
                                    .is_some_and(|p| p.eq_ignore_ascii_case(b"razer"))
                                {
                                    trimmed.to_string()
                                } else {
                                    format!("Razer {trimmed}")
                                },
                            );
                        }
                    }
                }
            }
        } else if !line.starts_with('#') {
            in_razer = line
                .as_bytes()
                .get(..5)
                .is_some_and(|p| p.eq_ignore_ascii_case(b"1532 "));
        }
    }
    None
}

pub fn resolve_razer_pid_name_at(sys_root: &Path, pid: u16) -> String {
    if let Some(&(_, name, _)) = KNOWN_RAZER_PIDS.iter().find(|&&(p, _, _)| p == pid) {
        return name.to_string();
    }
    for rel in ["/usr/share/hwdata/usb.ids", "/usr/share/misc/usb.ids"] {
        if let Some(name) = lookup_usb_ids_razer_name(&sub_path(sys_root, rel), pid) {
            return name;
        }
    }
    format!("Razer Device (0x{pid:04X})")
}

fn razer_pid_spec(pid: u16) -> Option<&'static RazerPidSpec> {
    SUPPORTED_RAZER_PID_SPECS.iter().find(|s| s.pid == pid)
}

fn is_wired_razer_pid(pid: u16) -> bool {
    razer_pid_spec(pid).is_some_and(|s| s.is_wired)
}

fn infer_razer_pid_kind(pid: u16, name: &str) -> PeripheralKind {
    if let Some(&(_, _, kind)) = KNOWN_RAZER_PIDS.iter().find(|&&(p, _, _)| p == pid) {
        return kind;
    }
    infer_peripheral_kind(None, name)
}

pub trait RazerTransport {
    fn send_and_recv(
        &mut self,
        req: &[u8; RAZER_REPORT_LEN],
    ) -> std::io::Result<[u8; RAZER_REPORT_LEN]>;
}

fn raw_hidraw_ioctl(fd: RawFd, req: libc::Ioctl, buf: *mut u8) -> i32 {
    unsafe { libc::ioctl(fd, req, buf) }
}

fn hidraw_feature_exchange_with<F>(
    fd: RawFd,
    req: &[u8; RAZER_REPORT_LEN],
    settle_delay: Duration,
    mut ioctl_fn: F,
) -> std::io::Result<[u8; RAZER_REPORT_LEN]>
where
    F: FnMut(RawFd, libc::Ioctl, *mut u8) -> i32,
{
    let mut sbuf = [0u8; HIDRAW_FEATURE_LEN];
    sbuf[1..].copy_from_slice(req);
    if ioctl_fn(fd, HIDIOCSFEATURE_91, sbuf.as_mut_ptr()) < 0 {
        return Err(std::io::Error::last_os_error());
    }
    std::thread::sleep(settle_delay);
    let mut gbuf = [0u8; HIDRAW_FEATURE_LEN];
    if ioctl_fn(fd, HIDIOCGFEATURE_91, gbuf.as_mut_ptr()) < 0 {
        return Err(std::io::Error::last_os_error());
    }
    let mut resp = [0u8; RAZER_REPORT_LEN];
    resp.copy_from_slice(&gbuf[1..]);
    Ok(resp)
}

fn open_hidraw_char_device(dev_path: &Path) -> std::io::Result<fs::File> {
    let meta = fs::symlink_metadata(dev_path)?;
    if !meta.file_type().is_char_device() {
        return Err(io_perm_denied("hidraw target is not a char device"));
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(dev_path)?;
    if !file.metadata()?.file_type().is_char_device() {
        return Err(io_perm_denied("opened hidraw fd is not a char device"));
    }
    Ok(file)
}

struct HidrawTransport {
    file: fs::File,
}

impl RazerTransport for HidrawTransport {
    fn send_and_recv(
        &mut self,
        req: &[u8; RAZER_REPORT_LEN],
    ) -> std::io::Result<[u8; RAZER_REPORT_LEN]> {
        hidraw_feature_exchange_with(
            self.file.as_raw_fd(),
            req,
            RAZER_IO_SETTLE_DELAY,
            raw_hidraw_ioctl,
        )
    }
}

fn parse_hid_id(uevent: &str) -> Option<(u16, u16)> {
    for line in uevent.lines() {
        if let Some(val) = line.strip_prefix("HID_ID=") {
            let mut parts = val.trim().split(':');
            let _bus = parts.next()?;
            let vid = u16::from_str_radix(parts.next()?, 16).ok()?;
            let pid = u16::from_str_radix(parts.next()?, 16).ok()?;
            return Some((vid, pid));
        }
    }
    None
}

fn discover_razer_control_hidraw_nodes(
    sys_root: &Path,
    dev_root: &Path,
) -> Vec<(u16, u16, PathBuf)> {
    let hidraw_dir = sub_path(sys_root, "/sys/class/hidraw");
    let Ok(entries) = fs::read_dir(hidraw_dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();

    let mut nodes = Vec::new();
    for entry_path in paths {
        let Some(node_name) = entry_path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let dev_dir = entry_path.join("device");
        let Some(uevent) = read_sysfs_attr(&dev_dir.join("uevent")) else {
            continue;
        };
        let Some((vid, pid)) = parse_hid_id(&uevent) else {
            continue;
        };
        if vid != RAZER_VENDOR_ID || razer_pid_spec(pid).is_none() {
            continue;
        }
        let Some(usb_iface_dir) = fs::canonicalize(&dev_dir)
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
        else {
            continue;
        };
        let Some(iface_num) = read_sysfs_attr(&usb_iface_dir.join("bInterfaceNumber")) else {
            continue;
        };
        let Some(iface_proto) = read_sysfs_attr(&usb_iface_dir.join("bInterfaceProtocol")) else {
            continue;
        };
        if iface_num != RAZER_CONTROL_INTERFACE_NUM || iface_proto == RAZER_KEYBOARD_PROTOCOL {
            continue;
        }
        let dev_node = sub_path(dev_root, "/dev").join(node_name);
        nodes.push((vid, pid, dev_node));
    }
    nodes
}

fn query_razer_with_retries<T, P>(
    transport: &mut dyn RazerTransport,
    req: &[u8; RAZER_REPORT_LEN],
    retry_backoff: Duration,
    mut parse: P,
) -> Result<T, RazerResponseError>
where
    P: FnMut(&[u8; RAZER_REPORT_LEN]) -> Result<T, RazerResponseError>,
{
    for attempt in 0..=RAZER_MAX_RETRIES {
        let resp = transport
            .send_and_recv(req)
            .map_err(|_| RazerResponseError::Timeout)?;
        match parse(&resp) {
            Ok(val) => return Ok(val),
            Err(RazerResponseError::Busy | RazerResponseError::HeaderMismatch)
                if attempt < RAZER_MAX_RETRIES =>
            {
                std::thread::sleep(retry_backoff);
            }
            Err(err) => return Err(err),
        }
    }
    unreachable!("0..=RAZER_MAX_RETRIES always returns")
}

const RAZER_SLOTS: &[(u8, PeripheralKind, &str)] = &[
    (0x9f, PeripheralKind::Keyboard, "Razer Keyboard"),
    (0x1f, PeripheralKind::Mouse, "Razer Mouse"),
];

fn lkg_offline_device(lkg: &RazerLkgEntry) -> PeripheralBattery {
    PeripheralBattery {
        name: lkg.name.clone(),
        kind: lkg.kind,
        percentage: Some(lkg.percentage),
        charging: None,
        online: false,
        source: PeripheralSource::RazerHidraw,
        last_seen_epoch: Some(lkg.last_seen_epoch),
        capacity_level: None,
        low_battery_threshold_pct: None,
        idle_timer_secs: None,
        polling_hz: None,
        dpi_xy: None,
        firmware_version: None,
        shared_dongle: false,
        dongle_pid: None,
    }
}

#[derive(Clone, Copy)]
enum KeyboardSlotMode<'a> {
    Probe,
    CoveredByOpenRazer(Option<&'a str>),
}

struct OpenRazerProbeSpec {
    driver_name: &'static str,
    kind: PeripheralKind,
    default_name: &'static str,
    legacy_tx_suffix: Option<&'static str>,
}

fn parse_openrazer_dpi(raw: &str) -> Option<(u16, u16)> {
    let (x_str, y_str) = raw.trim().split_once(':')?;
    let x = x_str.trim().parse::<u16>().ok()?;
    let y = y_str.trim().parse::<u16>().ok()?;
    (x > 0 && y > 0).then_some((x, y))
}

fn openrazer_dir_matches_pid(dir_name: &str, vid: u16, pid: u16) -> bool {
    let prefix = format!("0003:{vid:04X}:{pid:04X}.");
    dir_name.len() > prefix.len()
        && dir_name.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

fn read_openrazer_device_at(
    sys_root: &Path,
    probe_spec: &OpenRazerProbeSpec,
    vid: u16,
    pid: u16,
    now_epoch: u64,
    lkg_map: &mut BTreeMap<String, RazerLkgEntry>,
) -> Option<PeripheralBattery> {
    let driver_dir = sub_path(
        sys_root,
        &format!("/sys/bus/hid/drivers/{}", probe_spec.driver_name),
    );
    let entries = fs::read_dir(driver_dir).ok()?;
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();

    for entry_path in paths {
        let Some(dir_name) = entry_path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !openrazer_dir_matches_pid(dir_name, vid, pid) {
            continue;
        }
        let Some(raw_level) =
            read_sysfs_attr(&entry_path.join("charge_level")).and_then(|s| s.parse::<u8>().ok())
        else {
            continue;
        };
        if raw_level == 0 {
            continue;
        }
        let pct = scale_razer_raw_battery(raw_level);
        let capacity_level = (raw_level == u8::MAX).then_some(PeripheralCapacityLevel::Full);
        let charging = read_sysfs_attr(&entry_path.join("charge_status"))
            .and_then(|s| s.parse::<u8>().ok())
            .map(|v| v != 0);
        let name = read_sysfs_attr(&entry_path.join("device_type"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| probe_spec.default_name.to_string());
        let polling_hz = read_sysfs_attr(&entry_path.join("poll_rate"))
            .and_then(|s| s.parse::<u16>().ok())
            .filter(|&hz| (100..=8000).contains(&hz));
        let dpi_xy = if probe_spec.kind == PeripheralKind::Mouse {
            read_sysfs_attr(&entry_path.join("dpi")).and_then(|s| parse_openrazer_dpi(&s))
        } else {
            None
        };
        let firmware_version = read_sysfs_attr(&entry_path.join("firmware_version")).filter(|s| {
            !s.is_empty()
                && s.len() <= 32
                && s != "v0.0"
                && s != "v0.00"
                && s.bytes().all(|b| b.is_ascii_graphic())
        });
        let pid_key = format!("{vid:04x}:{pid:04x}:pid{pid:04x}");
        let existing_serial = lkg_map
            .get(&pid_key)
            .or_else(|| {
                probe_spec
                    .legacy_tx_suffix
                    .and_then(|sfx| lkg_map.get(&format!("{vid:04x}:{pid:04x}:{sfx}")))
            })
            .map(|e| e.serial.clone())
            .unwrap_or_default();
        lkg_map.insert(
            pid_key,
            RazerLkgEntry {
                serial: existing_serial,
                name: name.clone(),
                kind: probe_spec.kind,
                percentage: pct,
                last_seen_epoch: now_epoch,
            },
        );
        return Some(PeripheralBattery {
            name,
            kind: probe_spec.kind,
            percentage: Some(pct),
            charging,
            online: true,
            source: PeripheralSource::RazerHidraw,
            last_seen_epoch: Some(now_epoch),
            capacity_level,
            low_battery_threshold_pct: None,
            idle_timer_secs: None,
            polling_hz,
            dpi_xy,
            firmware_version,
            shared_dongle: false,
            dongle_pid: Some(pid),
        });
    }
    None
}

fn openrazer_probe_spec_for_pid(spec: &RazerPidSpec) -> OpenRazerProbeSpec {
    if spec.kind == PeripheralKind::Mouse {
        OpenRazerProbeSpec {
            driver_name: "razermouse",
            kind: PeripheralKind::Mouse,
            default_name: "Razer Mouse",
            legacy_tx_suffix: Some("tx1f"),
        }
    } else {
        OpenRazerProbeSpec {
            driver_name: "razerkbd",
            kind: PeripheralKind::Keyboard,
            default_name: "Razer Keyboard",
            legacy_tx_suffix: Some("tx9f"),
        }
    }
}

fn read_openrazer_for_spec_at(
    sys_root: &Path,
    vid: u16,
    spec: &RazerPidSpec,
    now_epoch: u64,
    lkg_map: &mut BTreeMap<String, RazerLkgEntry>,
) -> Option<PeripheralBattery> {
    let probe_spec = openrazer_probe_spec_for_pid(spec);
    read_openrazer_device_at(sys_root, &probe_spec, vid, spec.pid, now_epoch, lkg_map)
}

fn discover_openrazer_wired_pids_at(sys_root: &Path) -> BTreeSet<u16> {
    SUPPORTED_RAZER_PID_SPECS
        .iter()
        .filter(|s| s.is_wired)
        .filter_map(|spec| {
            let probe_spec = openrazer_probe_spec_for_pid(spec);
            let driver_dir = sub_path(
                sys_root,
                &format!("/sys/bus/hid/drivers/{}", probe_spec.driver_name),
            );
            let entries = fs::read_dir(driver_dir).ok()?;
            entries
                .flatten()
                .any(|e| {
                    e.file_name()
                        .to_str()
                        .is_some_and(|n| openrazer_dir_matches_pid(n, RAZER_VENDOR_ID, spec.pid))
                })
                .then_some(spec.pid)
        })
        .collect()
}

pub fn read_openrazer_keyboard_at(
    sys_root: &Path,
    vid: u16,
    pid: u16,
    now_epoch: u64,
    lkg_map: &mut BTreeMap<String, RazerLkgEntry>,
) -> Option<PeripheralBattery> {
    let probe_spec = OpenRazerProbeSpec {
        driver_name: "razerkbd",
        kind: PeripheralKind::Keyboard,
        default_name: "Razer Keyboard",
        legacy_tx_suffix: Some("tx9f"),
    };
    read_openrazer_device_at(sys_root, &probe_spec, vid, pid, now_epoch, lkg_map)
}

fn emit_lkg_offline_for_slots(
    vid: u16,
    pid: u16,
    include_keyboard: bool,
    lkg_map: &BTreeMap<String, RazerLkgEntry>,
    out: &mut Vec<PeripheralBattery>,
) {
    for &(tx, _, _) in RAZER_SLOTS {
        if tx == 0x9f && !include_keyboard {
            continue;
        }
        let legacy_key = format!("{vid:04x}:{pid:04x}:tx{tx:02x}");
        let lkg = if tx == 0x9f {
            let pid_key = format!("{vid:04x}:{pid:04x}:pid{pid:04x}");
            lkg_map.get(&pid_key).or_else(|| lkg_map.get(&legacy_key))
        } else {
            lkg_map.get(&legacy_key)
        };
        if let Some(lkg) = lkg {
            out.push(lkg_offline_device(lkg));
        }
    }
}

pub fn probe_razer_slots_with_transport(
    transport: &mut dyn RazerTransport,
    vid: u16,
    pid: u16,
    now_epoch: u64,
    retry_backoff: Duration,
    lkg_map: &mut BTreeMap<String, RazerLkgEntry>,
) -> Vec<PeripheralBattery> {
    probe_razer_slots_with_transport_selected(
        transport,
        vid,
        pid,
        now_epoch,
        retry_backoff,
        lkg_map,
        KeyboardSlotMode::Probe,
    )
}

struct RazerDeviceQuery<'a> {
    kind: PeripheralKind,
    name: &'a str,
    lkg_key: &'a str,
    legacy_lkg_key: Option<&'a str>,
    is_master: bool,
    reject_zero_unplugged: bool,
    emit_without_lkg: bool,
    override_lkg_metadata: bool,
    shared_dongle: bool,
    dongle_pid: Option<u16>,
}

struct RazerProbeCtx<'a> {
    now_epoch: u64,
    retry_backoff: Duration,
    lkg_map: &'a mut BTreeMap<String, RazerLkgEntry>,
    seen_serials: &'a mut BTreeSet<String>,
}

enum RazerSlotOutcome {
    Online(PeripheralBattery),
    Offline { dedup_serial: bool, transient: bool },
    DuplicateSerial,
}

fn emit_offline_device_entry(
    spec: &RazerDeviceQuery<'_>,
    lkg_map: &BTreeMap<String, RazerLkgEntry>,
    dedup_serials: Option<&mut BTreeSet<String>>,
    out: &mut Vec<PeripheralBattery>,
) {
    let lkg_opt = lkg_map
        .get(spec.lkg_key)
        .or_else(|| spec.legacy_lkg_key.and_then(|k| lkg_map.get(k)));
    if let Some(lkg) = lkg_opt {
        if dedup_serials.is_none_or(|seen| seen.insert(lkg.serial.clone())) {
            let mut offline = lkg_offline_device(lkg);
            if spec.override_lkg_metadata {
                offline.name = spec.name.to_string();
                offline.kind = spec.kind;
            }
            offline.shared_dongle = spec.shared_dongle;
            offline.dongle_pid = spec.dongle_pid;
            out.push(offline);
        }
    } else if spec.emit_without_lkg {
        out.push(PeripheralBattery {
            name: spec.name.to_string(),
            kind: spec.kind,
            percentage: None,
            charging: None,
            online: false,
            source: PeripheralSource::RazerHidraw,
            last_seen_epoch: None,
            capacity_level: None,
            low_battery_threshold_pct: None,
            idle_timer_secs: None,
            polling_hz: None,
            dpi_xy: None,
            firmware_version: None,
            shared_dongle: spec.shared_dongle,
            dongle_pid: spec.dongle_pid,
        });
    }
}

fn query_razer_polling_rate(
    transport: &mut dyn RazerTransport,
    tx: u8,
    retry_backoff: Duration,
) -> Option<u16> {
    let req = build_razer_report(
        tx,
        CMD_SIZE_GET_POLLING_RATE,
        CMD_CLASS_INFO,
        CMD_ID_GET_POLLING_RATE,
    );
    query_razer_with_retries(transport, &req, retry_backoff, |resp| {
        parse_razer_polling_rate(resp, tx)
    })
    .ok()
    .flatten()
}

fn query_razer_firmware(
    transport: &mut dyn RazerTransport,
    tx: u8,
    retry_backoff: Duration,
) -> Option<String> {
    let req = build_razer_report(
        tx,
        CMD_SIZE_GET_FIRMWARE,
        CMD_CLASS_INFO,
        CMD_ID_GET_FIRMWARE,
    );
    query_razer_with_retries(transport, &req, retry_backoff, |resp| {
        parse_razer_firmware(resp, tx)
    })
    .ok()
    .flatten()
}

fn query_razer_dpi_xy(
    transport: &mut dyn RazerTransport,
    tx: u8,
    retry_backoff: Duration,
) -> Option<(u16, u16)> {
    let mut req = build_razer_report(tx, CMD_SIZE_GET_DPI_XY, CMD_CLASS_DPI, CMD_ID_GET_DPI_XY);
    req[8] = RAZER_VARSTORE;
    req[88] = compute_razer_crc(&req);
    query_razer_with_retries(transport, &req, retry_backoff, |resp| {
        parse_razer_dpi_xy(resp, tx)
    })
    .ok()
    .flatten()
}

fn query_connected_razer_device_online<F>(
    ctx: &mut RazerProbeCtx<'_>,
    transport: &mut dyn RazerTransport,
    spec: &RazerDeviceQuery<'_>,
    mut next_tx: F,
) -> RazerSlotOutcome
where
    F: FnMut(bool) -> u8,
{
    let tx_serial = next_tx(spec.is_master);
    let serial_req = build_razer_report(
        tx_serial,
        CMD_SIZE_GET_SERIAL,
        CMD_CLASS_INFO,
        CMD_ID_GET_SERIAL,
    );
    let serial = match query_razer_with_retries(transport, &serial_req, ctx.retry_backoff, |resp| {
        parse_razer_serial(resp, tx_serial)
    }) {
        Ok(s) => s,
        Err(_) => {
            return RazerSlotOutcome::Offline {
                dedup_serial: true,
                transient: true,
            };
        }
    };

    if !ctx.seen_serials.insert(serial.clone()) {
        return RazerSlotOutcome::DuplicateSerial;
    }

    let tx_batt = next_tx(spec.is_master);
    let batt_req = build_razer_report(tx_batt, CMD_SIZE_POWER, CMD_CLASS_POWER, CMD_ID_GET_BATTERY);
    let Ok((pct, capacity_level)) =
        query_razer_with_retries(transport, &batt_req, ctx.retry_backoff, |resp| {
            parse_razer_battery_raw(resp, tx_batt)
        })
    else {
        return RazerSlotOutcome::Offline {
            dedup_serial: false,
            transient: true,
        };
    };

    let tx_chg = next_tx(spec.is_master);
    let chg_req = build_razer_report(tx_chg, CMD_SIZE_POWER, CMD_CLASS_POWER, CMD_ID_GET_CHARGING);
    let charging = query_razer_with_retries(transport, &chg_req, ctx.retry_backoff, |resp| {
        parse_razer_charging(resp, tx_chg)
    })
    .ok();

    if spec.reject_zero_unplugged && pct == 0 && charging == Some(false) {
        return RazerSlotOutcome::Offline {
            dedup_serial: false,
            transient: false,
        };
    }

    let tx_lowthr = next_tx(spec.is_master);
    let lowthr_req = build_razer_report(
        tx_lowthr,
        CMD_SIZE_LOW_BATT_THRESHOLD,
        CMD_CLASS_POWER,
        CMD_ID_GET_LOW_BATT_THRESHOLD,
    );
    let low_battery_threshold_pct =
        query_razer_with_retries(transport, &lowthr_req, ctx.retry_backoff, |resp| {
            parse_razer_low_battery_threshold(resp, tx_lowthr)
        })
        .ok()
        .flatten();

    let tx_idle = next_tx(spec.is_master);
    let idle_req = build_razer_report(
        tx_idle,
        CMD_SIZE_IDLE_TIMER,
        CMD_CLASS_POWER,
        CMD_ID_GET_IDLE_TIMER,
    );
    let idle_timer_secs =
        query_razer_with_retries(transport, &idle_req, ctx.retry_backoff, |resp| {
            parse_razer_idle_timer(resp, tx_idle)
        })
        .ok();

    let tx_poll = next_tx(spec.is_master);
    let polling_hz = query_razer_polling_rate(transport, tx_poll, ctx.retry_backoff);

    let dpi_xy = if spec.kind == PeripheralKind::Mouse {
        let tx_dpi = next_tx(spec.is_master);
        query_razer_dpi_xy(transport, tx_dpi, ctx.retry_backoff)
    } else {
        None
    };

    let tx_fw = next_tx(spec.is_master);
    let firmware_version = query_razer_firmware(transport, tx_fw, ctx.retry_backoff);

    let name = spec.name.to_string();
    ctx.lkg_map.insert(
        spec.lkg_key.to_string(),
        RazerLkgEntry {
            serial,
            name: name.clone(),
            kind: spec.kind,
            percentage: pct,
            last_seen_epoch: ctx.now_epoch,
        },
    );
    RazerSlotOutcome::Online(PeripheralBattery {
        name,
        kind: spec.kind,
        percentage: Some(pct),
        charging,
        online: true,
        source: PeripheralSource::RazerHidraw,
        last_seen_epoch: Some(ctx.now_epoch),
        capacity_level,
        low_battery_threshold_pct,
        idle_timer_secs,
        polling_hz,
        dpi_xy,
        firmware_version,
        shared_dongle: spec.shared_dongle,
        dongle_pid: spec.dongle_pid,
    })
}

fn query_connected_razer_device<F>(
    ctx: &mut RazerProbeCtx<'_>,
    transport: &mut dyn RazerTransport,
    spec: &RazerDeviceQuery<'_>,
    out: &mut Vec<PeripheralBattery>,
    next_tx: F,
) where
    F: FnMut(bool) -> u8,
{
    match query_connected_razer_device_online(ctx, transport, spec, next_tx) {
        RazerSlotOutcome::Online(dev) => out.push(dev),
        RazerSlotOutcome::Offline { dedup_serial, .. } => {
            let dedup = dedup_serial.then_some(&mut *ctx.seen_serials);
            emit_offline_device_entry(spec, ctx.lkg_map, dedup, out);
        }
        RazerSlotOutcome::DuplicateSerial => {}
    }
}

fn probe_razer_slots_with_transport_selected(
    transport: &mut dyn RazerTransport,
    vid: u16,
    pid: u16,
    now_epoch: u64,
    retry_backoff: Duration,
    lkg_map: &mut BTreeMap<String, RazerLkgEntry>,
    keyboard_mode: KeyboardSlotMode<'_>,
) -> Vec<PeripheralBattery> {
    let include_keyboard = matches!(keyboard_mode, KeyboardSlotMode::Probe);
    let mut devices = Vec::new();
    let mut seen_serials = BTreeSet::new();
    if let KeyboardSlotMode::CoveredByOpenRazer(Some(serial)) = keyboard_mode {
        seen_serials.insert(serial.to_string());
    }

    let mut ctx = RazerProbeCtx {
        now_epoch,
        retry_backoff,
        lkg_map,
        seen_serials: &mut seen_serials,
    };
    let pid_key = format!("{vid:04x}:{pid:04x}:pid{pid:04x}");
    for &(tx, kind, default_name) in RAZER_SLOTS {
        if tx == 0x9f && !include_keyboard {
            continue;
        }
        let slot_key = format!("{vid:04x}:{pid:04x}:tx{tx:02x}");
        let legacy_lkg_key = (tx == 0x9f).then_some(pid_key.as_str());
        let spec = RazerDeviceQuery {
            kind,
            name: default_name,
            lkg_key: &slot_key,
            legacy_lkg_key,
            is_master: false,
            reject_zero_unplugged: false,
            emit_without_lkg: false,
            override_lkg_metadata: false,
            shared_dongle: false,
            dongle_pid: Some(pid),
        };
        query_connected_razer_device(&mut ctx, transport, &spec, &mut devices, |_| tx);
    }
    devices
}

fn acquire_razer_flock_retry_with<F>(
    max_attempts: usize,
    retry_delay: Duration,
    mut try_flock: F,
) -> std::io::Result<()>
where
    F: FnMut() -> std::io::Result<()>,
{
    for attempt in 0..=max_attempts {
        match try_flock() {
            Ok(()) => return Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock && attempt < max_attempts => {
                std::thread::sleep(retry_delay);
            }
            Err(err) => return Err(err),
        }
    }
    unreachable!("0..=max_attempts always returns")
}

pub fn acquire_razer_flock_with(
    lock_path: &Path,
    max_attempts: usize,
    retry_delay: Duration,
) -> std::io::Result<fs::File> {
    if fs::symlink_metadata(lock_path).is_ok_and(|m| !m.is_file()) {
        return Err(io_perm_denied("refusing symlink or non-regular razer lock"));
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .custom_flags(libc::O_NOFOLLOW)
        .mode(0o600)
        .open(lock_path)?;
    acquire_razer_flock_retry_with(max_attempts, retry_delay, || {
        if unsafe { libc::flock(file.as_raw_fd(), FLOCK_EX_NB) } == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    })?;
    Ok(file)
}

struct RazerDongleProbeCtx<'a> {
    sys_root: &'a Path,
    vid: u16,
    pid: u16,
    now_epoch: u64,
    retry_backoff: Duration,
    lkg_map: &'a mut BTreeMap<String, RazerLkgEntry>,
    prev_tier2: &'a [PeripheralBattery],
    tracker: &'a mut PeripheralLinkTracker,
}

struct RazerHyperspeedCtx<'a> {
    sys_root: &'a Path,
    lock_path: &'a Path,
    mode: PeripheralRefreshMode,
    now_epoch: u64,
    lkg_map: &'a mut BTreeMap<String, RazerLkgEntry>,
    prev_tier2: &'a [PeripheralBattery],
    tracker: &'a mut PeripheralLinkTracker,
}

fn mismatch_skip_count(streak: u8) -> u8 {
    match streak {
        0 | 1 => 0,
        2 => 1,
        3 => 3,
        _ => 9,
    }
}

fn evaluate_duallink_escalation(
    dongle_pid: u16,
    entries: &[DualLinkEntry],
    tracker: &mut PeripheralLinkTracker,
) -> bool {
    let mut escalate = false;
    for entry in entries {
        let Some(track) = tracker.slots.get_mut(&(dongle_pid, entry.pid)) else {
            escalate = true;
            continue;
        };
        if track.last_connected != Some(entry.connected) {
            track.mismatch_streak = 0;
            track.skips_remaining = 0;
            escalate = true;
        } else if entry.connected && track.last_emitted_online != Some(true) {
            if track.skips_remaining > 0 {
                track.skips_remaining -= 1;
            } else {
                escalate = true;
            }
        } else if !entry.connected && track.last_emitted_online == Some(true) {
            escalate = true;
        }
    }
    escalate
}

fn find_retained_online_device(
    prev_tier2: &[PeripheralBattery],
    name: &str,
    kind: PeripheralKind,
    dongle_pid: Option<u16>,
) -> Option<PeripheralBattery> {
    prev_tier2
        .iter()
        .find(|p| p.online && p.dongle_pid == dongle_pid && p.kind == kind && p.name == name)
        .cloned()
}

fn query_duallink_status_with_seq(
    transport: &mut dyn RazerTransport,
    seq: &mut u8,
    retry_backoff: Duration,
) -> Result<Vec<DualLinkEntry>, RazerResponseError> {
    let tx_bf = next_duallink_tx(seq, true);
    let bf_req = build_razer_report(
        tx_bf,
        CMD_SIZE_DUALLINK_STATUS,
        CMD_CLASS_INFO,
        CMD_ID_DUALLINK_STATUS,
    );
    query_razer_with_retries(transport, &bf_req, retry_backoff, |resp| {
        parse_razer_duallink_status(resp, tx_bf)
    })
}

fn probe_razer_duallink_entries_at(
    dctx: &mut RazerDongleProbeCtx<'_>,
    transport: &mut dyn RazerTransport,
    seq: &mut u8,
    entries: Vec<DualLinkEntry>,
) -> Vec<PeripheralBattery> {
    let mut out = Vec::new();
    let mut seen_serials = BTreeSet::new();

    let tx_c5 = next_duallink_tx(seq, true);
    let c5_req = build_razer_report(
        tx_c5,
        CMD_SIZE_DUALLINK_PRIMARY,
        CMD_CLASS_INFO,
        CMD_ID_DUALLINK_PRIMARY,
    );
    let primary = query_razer_with_retries(transport, &c5_req, dctx.retry_backoff, |resp| {
        parse_razer_duallink_primary(resp, tx_c5)
    })
    .ok();
    let primary_pid = primary.map_or(dctx.pid, |p| p.pid);
    let shared_dongle = entries.len() > 1;
    let dongle_pid = Some(dctx.pid);

    let primary_connected = entries.iter().any(|e| e.pid == primary_pid && e.connected);
    let mut include_keyboard = true;
    if primary_connected
        && let Some(mut kbd) = read_openrazer_keyboard_at(
            dctx.sys_root,
            dctx.vid,
            dctx.pid,
            dctx.now_epoch,
            dctx.lkg_map,
        )
    {
        kbd.shared_dongle = shared_dongle;
        kbd.dongle_pid = dongle_pid;
        if kbd.polling_hz.is_none() {
            let tx_poll = next_duallink_tx(seq, true);
            kbd.polling_hz = query_razer_polling_rate(transport, tx_poll, dctx.retry_backoff);
        }
        if kbd.firmware_version.is_none() {
            let tx_fw = next_duallink_tx(seq, true);
            kbd.firmware_version = query_razer_firmware(transport, tx_fw, dctx.retry_backoff);
        }
        let pid_key = format!("{:04x}:{:04x}:pid{:04x}", dctx.vid, dctx.pid, primary_pid);
        let legacy_key = format!("{:04x}:{:04x}:tx9f", dctx.vid, dctx.pid);
        if let Some(existing) = dctx
            .lkg_map
            .get(&pid_key)
            .or_else(|| dctx.lkg_map.get(&legacy_key))
            && !existing.serial.is_empty()
        {
            seen_serials.insert(existing.serial.clone());
        }
        out.push(kbd);
        include_keyboard = false;
    }

    for entry in entries {
        let is_primary = entry.pid == primary_pid;
        if is_primary && !include_keyboard {
            dctx.tracker.slots.insert(
                (dctx.pid, entry.pid),
                SlotLinkState {
                    last_connected: Some(entry.connected),
                    last_emitted_online: Some(true),
                    consecutive_misses: 0,
                    mismatch_streak: 0,
                    skips_remaining: 0,
                },
            );
            continue;
        }
        let name = resolve_razer_pid_name_at(dctx.sys_root, entry.pid);
        let kind = if is_primary {
            primary.map_or_else(
                || infer_razer_pid_kind(entry.pid, &name),
                |p| device_type_to_peripheral_kind(p.device_type),
            )
        } else {
            infer_razer_pid_kind(entry.pid, &name)
        };
        let pid_key = format!("{:04x}:{:04x}:pid{:04x}", dctx.vid, dctx.pid, entry.pid);
        let legacy_key = format!(
            "{:04x}:{:04x}:tx{}",
            dctx.vid,
            dctx.pid,
            if is_primary { "9f" } else { "1f" }
        );
        let spec = RazerDeviceQuery {
            kind,
            name: &name,
            lkg_key: &pid_key,
            legacy_lkg_key: Some(&legacy_key),
            is_master: is_primary,
            reject_zero_unplugged: !is_primary,
            emit_without_lkg: true,
            override_lkg_metadata: true,
            shared_dongle,
            dongle_pid,
        };
        let mut track = dctx
            .tracker
            .slots
            .get(&(dctx.pid, entry.pid))
            .copied()
            .unwrap_or_default();
        if !entry.connected {
            emit_offline_device_entry(&spec, dctx.lkg_map, Some(&mut seen_serials), &mut out);
            track.last_connected = Some(false);
            track.last_emitted_online = Some(false);
            track.consecutive_misses = 0;
            track.mismatch_streak = 0;
            track.skips_remaining = 0;
            dctx.tracker.slots.insert((dctx.pid, entry.pid), track);
            continue;
        }
        let mut ctx = RazerProbeCtx {
            now_epoch: dctx.now_epoch,
            retry_backoff: dctx.retry_backoff,
            lkg_map: dctx.lkg_map,
            seen_serials: &mut seen_serials,
        };
        match query_connected_razer_device_online(&mut ctx, transport, &spec, |master| {
            next_duallink_tx(seq, master)
        }) {
            RazerSlotOutcome::Online(dev) => {
                out.push(dev);
                track.last_connected = Some(true);
                track.last_emitted_online = Some(true);
                track.consecutive_misses = 0;
                track.mismatch_streak = 0;
                track.skips_remaining = 0;
            }
            RazerSlotOutcome::DuplicateSerial => {
                track.last_connected = Some(true);
                track.last_emitted_online = Some(true);
                track.consecutive_misses = 0;
                track.mismatch_streak = 0;
                track.skips_remaining = 0;
            }
            RazerSlotOutcome::Offline {
                dedup_serial,
                transient,
            } => {
                if transient
                    && track.last_emitted_online == Some(true)
                    && track.consecutive_misses == 0
                    && let Some(retained) =
                        find_retained_online_device(dctx.prev_tier2, &name, kind, dongle_pid)
                {
                    out.push(retained);
                    track.last_connected = Some(true);
                    track.last_emitted_online = Some(true);
                    track.consecutive_misses = 1;
                    track.mismatch_streak = 0;
                    track.skips_remaining = 0;
                } else {
                    let dedup = dedup_serial.then_some(&mut seen_serials);
                    emit_offline_device_entry(&spec, dctx.lkg_map, dedup, &mut out);
                    track.last_connected = Some(true);
                    track.last_emitted_online = Some(false);
                    track.consecutive_misses = track.consecutive_misses.saturating_add(1);
                    track.mismatch_streak = track.mismatch_streak.saturating_add(1);
                    track.skips_remaining = mismatch_skip_count(track.mismatch_streak);
                }
            }
        }
        dctx.tracker.slots.insert((dctx.pid, entry.pid), track);
    }
    out
}

fn sync_wireless_sibling_lkg(
    sys_root: &Path,
    vid: u16,
    wired_spec: &RazerPidSpec,
    dev: &PeripheralBattery,
    now_epoch: u64,
    lkg_map: &mut BTreeMap<String, RazerLkgEntry>,
) {
    let Some(sib_pid) = wired_spec.wireless_sibling_pid else {
        return;
    };
    let Some(pct) = dev.percentage else {
        return;
    };
    let wired_key = format!("{vid:04x}:{:04x}:pid{:04x}", wired_spec.pid, wired_spec.pid);
    let wired_serial = lkg_map
        .get(&wired_key)
        .map(|e| e.serial.clone())
        .unwrap_or_default();
    let sib_key = format!("{vid:04x}:{sib_pid:04x}:pid{sib_pid:04x}");
    let existing_sib_serial = lkg_map
        .get(&sib_key)
        .map(|e| e.serial.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or(wired_serial);
    let sib_name = resolve_razer_pid_name_at(sys_root, sib_pid);
    lkg_map.insert(
        sib_key,
        RazerLkgEntry {
            serial: existing_sib_serial,
            name: sib_name,
            kind: wired_spec.kind,
            percentage: pct,
            last_seen_epoch: now_epoch,
        },
    );
    let vid_prefix = format!("{vid:04x}:");
    let pid_suffix = format!(":pid{sib_pid:04x}");
    for (k, entry) in lkg_map.iter_mut() {
        if k.starts_with(&vid_prefix) && k.ends_with(&pid_suffix) {
            entry.percentage = pct;
            entry.last_seen_epoch = now_epoch;
        }
    }
}

fn collect_openrazer_wired_fallback(
    sys_root: &Path,
    now_epoch: u64,
    lkg_map: &mut BTreeMap<String, RazerLkgEntry>,
    seen_nodes: &[(u16, u16, PathBuf)],
    out: &mut Vec<PeripheralBattery>,
) {
    for spec in SUPPORTED_RAZER_PID_SPECS.iter().filter(|s| s.is_wired) {
        if seen_nodes.iter().any(|&(_, pid, _)| pid == spec.pid) {
            continue;
        }
        if let Some(dev) =
            read_openrazer_for_spec_at(sys_root, RAZER_VENDOR_ID, spec, now_epoch, lkg_map)
        {
            sync_wireless_sibling_lkg(sys_root, RAZER_VENDOR_ID, spec, &dev, now_epoch, lkg_map);
            out.push(dev);
        }
    }
}

fn deduplicate_wired_wireless_ghosts(out: &mut Vec<PeripheralBattery>) {
    let active_wired: Vec<(PeripheralKind, Option<u16>)> = out
        .iter()
        .filter(|p| p.online)
        .filter_map(|p| {
            p.dongle_pid
                .and_then(razer_pid_spec)
                .filter(|s| s.is_wired)
                .map(|s| (s.kind, s.wireless_sibling_pid))
        })
        .collect();
    out.retain(|p| {
        if p.online {
            return true;
        }
        !active_wired.iter().any(|&(wired_kind, sib_pid)| {
            p.kind == wired_kind
                && (p.dongle_pid == sib_pid
                    || p.dongle_pid.is_none()
                    || (p.shared_dongle
                        && p.dongle_pid.is_some_and(|dpid| {
                            razer_pid_spec(dpid).is_some_and(|ds| !ds.is_wired)
                        })))
        })
    });
}

fn probe_razer_wired_node_at<F>(
    sys_root: &Path,
    vid: u16,
    spec: &RazerPidSpec,
    dev_node: &Path,
    now_epoch: u64,
    lkg_map: &mut BTreeMap<String, RazerLkgEntry>,
    open_transport: &mut F,
) -> Vec<PeripheralBattery>
where
    F: FnMut(&Path) -> std::io::Result<Box<dyn RazerTransport>>,
{
    let mut out = Vec::new();
    if let Some(mut dev) = read_openrazer_for_spec_at(sys_root, vid, spec, now_epoch, lkg_map) {
        let needs_enrichment = dev.polling_hz.is_none()
            || dev.firmware_version.is_none()
            || (dev.kind == PeripheralKind::Mouse && dev.dpi_xy.is_none());
        if needs_enrichment && let Ok(mut transport) = open_transport(dev_node) {
            if dev.polling_hz.is_none() {
                dev.polling_hz = query_razer_polling_rate(
                    &mut *transport,
                    RAZER_LEGACY_SLAVE_TX,
                    RAZER_RETRY_BACKOFF,
                );
            }
            if dev.kind == PeripheralKind::Mouse && dev.dpi_xy.is_none() {
                dev.dpi_xy =
                    query_razer_dpi_xy(&mut *transport, RAZER_LEGACY_SLAVE_TX, RAZER_RETRY_BACKOFF);
            }
            if dev.firmware_version.is_none() {
                dev.firmware_version = query_razer_firmware(
                    &mut *transport,
                    RAZER_LEGACY_SLAVE_TX,
                    RAZER_RETRY_BACKOFF,
                );
            }
        }
        sync_wireless_sibling_lkg(sys_root, vid, spec, &dev, now_epoch, lkg_map);
        out.push(dev);
        return out;
    }

    let name = resolve_razer_pid_name_at(sys_root, spec.pid);
    let pid_key = format!("{vid:04x}:{:04x}:pid{:04x}", spec.pid, spec.pid);
    let legacy_key = format!("{vid:04x}:{:04x}:tx1f", spec.pid);
    let query_spec = RazerDeviceQuery {
        kind: spec.kind,
        name: &name,
        lkg_key: &pid_key,
        legacy_lkg_key: Some(&legacy_key),
        is_master: false,
        reject_zero_unplugged: false,
        emit_without_lkg: false,
        override_lkg_metadata: true,
        shared_dongle: false,
        dongle_pid: Some(spec.pid),
    };
    match open_transport(dev_node) {
        Ok(mut transport) => {
            let mut seen_serials = BTreeSet::new();
            let mut ctx = RazerProbeCtx {
                now_epoch,
                retry_backoff: RAZER_RETRY_BACKOFF,
                lkg_map,
                seen_serials: &mut seen_serials,
            };
            query_connected_razer_device(&mut ctx, &mut *transport, &query_spec, &mut out, |_| {
                RAZER_LEGACY_SLAVE_TX
            });
            if let Some(dev) = out.iter().find(|d| d.online) {
                sync_wireless_sibling_lkg(sys_root, vid, spec, dev, now_epoch, lkg_map);
            }
        }
        Err(err) => {
            eprintln!(
                "SysPilot: failed to open wired hidraw device {}: {err}",
                dev_node.display()
            );
            emit_offline_device_entry(&query_spec, lkg_map, None, &mut out);
        }
    }
    out
}

fn probe_razer_dongle_legacy_at(
    dctx: &mut RazerDongleProbeCtx<'_>,
    transport: &mut dyn RazerTransport,
) -> Vec<PeripheralBattery> {
    let mut out = Vec::new();
    let mut known_serial = None;
    let has_openrazer = if let Some(kbd) = read_openrazer_keyboard_at(
        dctx.sys_root,
        dctx.vid,
        dctx.pid,
        dctx.now_epoch,
        dctx.lkg_map,
    ) {
        out.push(kbd);
        let pid_key = format!("{:04x}:{:04x}:pid{:04x}", dctx.vid, dctx.pid, dctx.pid);
        let legacy_key = format!("{:04x}:{:04x}:tx9f", dctx.vid, dctx.pid);
        known_serial = dctx
            .lkg_map
            .get(&pid_key)
            .or_else(|| dctx.lkg_map.get(&legacy_key))
            .map(|e| e.serial.clone())
            .filter(|s| !s.is_empty());
        true
    } else {
        false
    };
    let keyboard_mode = if has_openrazer {
        KeyboardSlotMode::CoveredByOpenRazer(known_serial.as_deref())
    } else {
        KeyboardSlotMode::Probe
    };
    out.extend(probe_razer_slots_with_transport_selected(
        transport,
        dctx.vid,
        dctx.pid,
        dctx.now_epoch,
        dctx.retry_backoff,
        dctx.lkg_map,
        keyboard_mode,
    ));
    out
}

fn probe_razer_dongle_with_tracker_at(
    dctx: &mut RazerDongleProbeCtx<'_>,
    transport: &mut dyn RazerTransport,
) -> Option<Vec<PeripheralBattery>> {
    let mut seq: u8 = 0;
    match query_duallink_status_with_seq(transport, &mut seq, dctx.retry_backoff) {
        Ok(entries) if !entries.is_empty() => Some(probe_razer_duallink_entries_at(
            dctx, transport, &mut seq, entries,
        )),
        Ok(_) | Err(RazerResponseError::CommandFailed(0x05)) => {
            Some(probe_razer_dongle_legacy_at(dctx, transport))
        }
        Err(err) => {
            eprintln!(
                "SysPilot: 0x00/0xBF probe failed for {:04x}:{:04x} ({err:?}); retaining state",
                dctx.vid, dctx.pid
            );
            None
        }
    }
}

pub fn probe_razer_dongle_with_transport_at(
    sys_root: &Path,
    transport: &mut dyn RazerTransport,
    vid: u16,
    pid: u16,
    now_epoch: u64,
    retry_backoff: Duration,
    lkg_map: &mut BTreeMap<String, RazerLkgEntry>,
) -> Vec<PeripheralBattery> {
    let mut tracker = PeripheralLinkTracker::default();
    let mut dctx = RazerDongleProbeCtx {
        sys_root,
        vid,
        pid,
        now_epoch,
        retry_backoff,
        lkg_map,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    probe_razer_dongle_with_tracker_at(&mut dctx, transport).unwrap_or_default()
}

fn probe_razer_hyperspeed_with_nodes_at<F>(
    hctx: &mut RazerHyperspeedCtx<'_>,
    nodes: &[(u16, u16, PathBuf)],
    mut open_transport: F,
) -> Option<(Vec<PeripheralBattery>, bool)>
where
    F: FnMut(&Path) -> std::io::Result<Box<dyn RazerTransport>>,
{
    let mut working_tracker = hctx.tracker.clone();
    working_tracker
        .slots
        .retain(|&(dpid, _), _| nodes.iter().any(|&(_, p, _)| p == dpid));
    let or_wired_pids = discover_openrazer_wired_pids_at(hctx.sys_root);
    if nodes.is_empty() {
        working_tracker.wired_pids = or_wired_pids.clone();
        if hctx.mode == PeripheralRefreshMode::Full {
            let mut out = Vec::new();
            if !or_wired_pids.is_empty() {
                collect_openrazer_wired_fallback(
                    hctx.sys_root,
                    hctx.now_epoch,
                    hctx.lkg_map,
                    &[],
                    &mut out,
                );
            }
            *hctx.tracker = working_tracker;
            return Some((out, true));
        }
        if !or_wired_pids.is_empty() {
            let prev_pids: BTreeSet<u16> = hctx
                .prev_tier2
                .iter()
                .filter_map(|p| p.dongle_pid)
                .collect();
            if hctx.prev_tier2.iter().all(|p| p.dongle_pid.is_some()) && prev_pids == or_wired_pids
            {
                *hctx.tracker = working_tracker;
                return None;
            }
            let mut out = Vec::new();
            collect_openrazer_wired_fallback(
                hctx.sys_root,
                hctx.now_epoch,
                hctx.lkg_map,
                &[],
                &mut out,
            );
            if !out.is_empty() {
                *hctx.tracker = working_tracker;
                return Some((out, true));
            }
        }
        *hctx.tracker = working_tracker;
        return Some((Vec::new(), false));
    }

    let mut current_wired_pids: BTreeSet<u16> = nodes
        .iter()
        .filter_map(|&(_, pid, _)| is_wired_razer_pid(pid).then_some(pid))
        .collect();
    current_wired_pids.extend(or_wired_pids.iter().copied());
    let prev_dongle_removed = hctx.prev_tier2.iter().any(|p| {
        p.dongle_pid.is_some_and(|dpid| {
            !nodes.iter().any(|&(_, pid, _)| pid == dpid) && !or_wired_pids.contains(&dpid)
        })
    });
    let wired_edge = current_wired_pids != working_tracker.wired_pids || prev_dongle_removed;
    working_tracker.wired_pids = current_wired_pids;

    let Some(parent) = hctx.lock_path.parent() else {
        eprintln!(
            "SysPilot: invalid razer lock path without parent: {}",
            hctx.lock_path.display()
        );
        return None;
    };
    if let Err(err) = ensure_secure_peripheral_runtime_dir(parent, unsafe { libc::getuid() }) {
        eprintln!(
            "SysPilot: failed to prepare peripheral runtime dir {}: {err}",
            parent.display()
        );
        return None;
    }
    let _lock = match acquire_razer_flock_with(
        hctx.lock_path,
        RAZER_FLOCK_MAX_ATTEMPTS,
        active_razer_flock_retry_delay(),
    ) {
        Ok(lock) => lock,
        Err(err) => {
            eprintln!(
                "SysPilot: failed to acquire razer hidraw lock {}: {err}",
                hctx.lock_path.display()
            );
            return None;
        }
    };

    if hctx.mode == PeripheralRefreshMode::Tier1Link {
        enum Tier1NodeResult {
            Probed(Vec<PeripheralBattery>),
            Unchanged {
                vid: u16,
                pid: u16,
                entries: Vec<DualLinkEntry>,
            },
        }
        let mut escalated_any = wired_edge;
        let mut node_results = Vec::with_capacity(nodes.len());
        for &(vid, pid, ref dev_node) in nodes {
            if let Some(wired_spec) = razer_pid_spec(pid).filter(|s| s.is_wired) {
                if wired_edge {
                    let probed = probe_razer_wired_node_at(
                        hctx.sys_root,
                        vid,
                        wired_spec,
                        dev_node,
                        hctx.now_epoch,
                        hctx.lkg_map,
                        &mut open_transport,
                    );
                    node_results.push(Tier1NodeResult::Probed(probed));
                } else {
                    node_results.push(Tier1NodeResult::Unchanged {
                        vid,
                        pid,
                        entries: Vec::new(),
                    });
                }
                continue;
            }
            let Ok(mut transport) = open_transport(dev_node) else {
                eprintln!(
                    "SysPilot: failed to open hidraw device during link check {}; retaining state",
                    dev_node.display()
                );
                return None;
            };
            let mut seq: u8 = 0;
            match query_duallink_status_with_seq(&mut *transport, &mut seq, RAZER_RETRY_BACKOFF) {
                Ok(entries) if !entries.is_empty() => {
                    if evaluate_duallink_escalation(pid, &entries, &mut working_tracker)
                        || wired_edge
                    {
                        escalated_any = true;
                        let mut dctx = RazerDongleProbeCtx {
                            sys_root: hctx.sys_root,
                            vid,
                            pid,
                            now_epoch: hctx.now_epoch,
                            retry_backoff: RAZER_RETRY_BACKOFF,
                            lkg_map: hctx.lkg_map,
                            prev_tier2: hctx.prev_tier2,
                            tracker: &mut working_tracker,
                        };
                        let probed = probe_razer_duallink_entries_at(
                            &mut dctx,
                            &mut *transport,
                            &mut seq,
                            entries,
                        );
                        node_results.push(Tier1NodeResult::Probed(probed));
                    } else {
                        node_results.push(Tier1NodeResult::Unchanged { vid, pid, entries });
                    }
                }
                Ok(_) | Err(RazerResponseError::CommandFailed(0x05)) => {
                    if wired_edge {
                        let mut dctx = RazerDongleProbeCtx {
                            sys_root: hctx.sys_root,
                            vid,
                            pid,
                            now_epoch: hctx.now_epoch,
                            retry_backoff: RAZER_RETRY_BACKOFF,
                            lkg_map: hctx.lkg_map,
                            prev_tier2: hctx.prev_tier2,
                            tracker: &mut working_tracker,
                        };
                        let probed = probe_razer_dongle_legacy_at(&mut dctx, &mut *transport);
                        node_results.push(Tier1NodeResult::Probed(probed));
                    } else {
                        node_results.push(Tier1NodeResult::Unchanged {
                            vid,
                            pid,
                            entries: Vec::new(),
                        });
                    }
                }
                Err(err) => {
                    eprintln!(
                        "SysPilot: 0x00/0xBF link check failed on {} ({err:?}); retaining state",
                        dev_node.display()
                    );
                    return None;
                }
            }
        }
        if !escalated_any {
            *hctx.tracker = working_tracker;
            return None;
        }
        let mut out = Vec::new();
        for res in node_results {
            match res {
                Tier1NodeResult::Probed(probed) => out.extend(probed),
                Tier1NodeResult::Unchanged { vid, pid, entries } => {
                    let prev_for_pid: Vec<PeripheralBattery> = hctx
                        .prev_tier2
                        .iter()
                        .filter(|p| p.dongle_pid == Some(pid))
                        .cloned()
                        .collect();
                    if !prev_for_pid.is_empty() {
                        out.extend(prev_for_pid);
                    } else {
                        let shared_dongle = entries.len() > 1;
                        for entry in entries {
                            let name = resolve_razer_pid_name_at(hctx.sys_root, entry.pid);
                            let kind = infer_razer_pid_kind(entry.pid, &name);
                            let pid_key = format!("{vid:04x}:{pid:04x}:pid{:04x}", entry.pid);
                            let spec = RazerDeviceQuery {
                                kind,
                                name: &name,
                                lkg_key: &pid_key,
                                legacy_lkg_key: None,
                                is_master: false,
                                reject_zero_unplugged: false,
                                emit_without_lkg: true,
                                override_lkg_metadata: true,
                                shared_dongle,
                                dongle_pid: Some(pid),
                            };
                            emit_offline_device_entry(&spec, hctx.lkg_map, None, &mut out);
                        }
                    }
                }
            }
        }
        if wired_edge {
            collect_openrazer_wired_fallback(
                hctx.sys_root,
                hctx.now_epoch,
                hctx.lkg_map,
                nodes,
                &mut out,
            );
        } else {
            for &pid in &or_wired_pids {
                if !nodes.iter().any(|&(_, npid, _)| npid == pid) {
                    out.extend(
                        hctx.prev_tier2
                            .iter()
                            .filter(|p| p.dongle_pid == Some(pid))
                            .cloned(),
                    );
                }
            }
        }
        deduplicate_wired_wireless_ghosts(&mut out);
        *hctx.tracker = working_tracker;
        return Some((out, true));
    }

    let mut out = Vec::new();
    for &(vid, pid, ref dev_node) in nodes {
        if let Some(wired_spec) = razer_pid_spec(pid).filter(|s| s.is_wired) {
            out.extend(probe_razer_wired_node_at(
                hctx.sys_root,
                vid,
                wired_spec,
                dev_node,
                hctx.now_epoch,
                hctx.lkg_map,
                &mut open_transport,
            ));
            continue;
        }
        let mut transport = match open_transport(dev_node) {
            Ok(transport) => transport,
            Err(err) => {
                eprintln!(
                    "SysPilot: failed to open hidraw device {}: {err}",
                    dev_node.display()
                );
                let openrazer_kbd = read_openrazer_keyboard_at(
                    hctx.sys_root,
                    vid,
                    pid,
                    hctx.now_epoch,
                    hctx.lkg_map,
                );
                let include_keyboard = openrazer_kbd.is_none();
                if let Some(kbd) = openrazer_kbd {
                    out.push(kbd);
                }
                emit_lkg_offline_for_slots(vid, pid, include_keyboard, hctx.lkg_map, &mut out);
                working_tracker.slots.retain(|&(dpid, _), _| dpid != pid);
                continue;
            }
        };
        let mut dctx = RazerDongleProbeCtx {
            sys_root: hctx.sys_root,
            vid,
            pid,
            now_epoch: hctx.now_epoch,
            retry_backoff: RAZER_RETRY_BACKOFF,
            lkg_map: hctx.lkg_map,
            prev_tier2: hctx.prev_tier2,
            tracker: &mut working_tracker,
        };
        let probed = probe_razer_dongle_with_tracker_at(&mut dctx, &mut *transport)?;
        out.extend(probed);
    }
    collect_openrazer_wired_fallback(hctx.sys_root, hctx.now_epoch, hctx.lkg_map, nodes, &mut out);
    deduplicate_wired_wireless_ghosts(&mut out);
    *hctx.tracker = working_tracker;
    Some((out, true))
}

pub fn probe_razer_hyperspeed_at(
    sys_root: &Path,
    dev_root: &Path,
    lock_path: &Path,
    lkg_map: &mut BTreeMap<String, RazerLkgEntry>,
) -> Option<Vec<PeripheralBattery>> {
    let nodes = discover_razer_control_hidraw_nodes(sys_root, dev_root);
    let mut tracker = PeripheralLinkTracker::default();
    let mut hctx = RazerHyperspeedCtx {
        sys_root,
        lock_path,
        mode: PeripheralRefreshMode::Full,
        now_epoch: current_epoch_secs(),
        lkg_map,
        prev_tier2: &[],
        tracker: &mut tracker,
    };
    probe_razer_hyperspeed_with_nodes_at(&mut hctx, &nodes, |dev_node| {
        Ok(Box::new(HidrawTransport {
            file: open_hidraw_char_device(dev_node)?,
        }))
    })
    .map(|(devices, _)| devices)
}

pub fn read_peripheral_cache(cache_path: &Path) -> Option<PeripheralBatteryCache> {
    let parent = cache_path.parent()?;
    let uid = unsafe { libc::getuid() };
    let parent_ok = fs::symlink_metadata(parent).is_ok_and(|m| {
        validate_secure_runtime_dir_meta(m.is_dir(), m.file_type().is_symlink(), m.uid(), uid)
    });
    if !parent_ok {
        return None;
    }
    let (bytes, _) = read_bounded_regular_file(cache_path, MAX_PERIPHERAL_CACHE_BYTES).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn io_perm_denied(msg: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::PermissionDenied, msg)
}

pub fn write_peripheral_cache_atomic(
    cache_path: &Path,
    cache: &PeripheralBatteryCache,
) -> std::io::Result<()> {
    let parent = cache_path
        .parent()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "missing parent"))?;
    if fs::symlink_metadata(parent).is_ok_and(|m| !m.is_dir()) {
        return Err(io_perm_denied("refusing symlink or non-dir cache parent"));
    }
    ensure_secure_peripheral_runtime_dir(parent, unsafe { libc::getuid() })?;
    if fs::symlink_metadata(cache_path).is_ok_and(|m| !m.is_file()) {
        return Err(io_perm_denied("refusing symlink or non-regular cache file"));
    }
    let json_bytes = serde_json::to_vec_pretty(cache)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let seq = PERIPHERAL_CACHE_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_path = parent.join(format!(
        ".peripheral-battery.json.tmp.{}.{seq}.{nanos}",
        std::process::id()
    ));
    let write_res = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(libc::O_NOFOLLOW)
            .mode(0o600)
            .open(&tmp_path)?;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        file.write_all(&json_bytes)?;
        file.flush()?;
        file.sync_all()?;
        fs::rename(&tmp_path, cache_path)
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }
    if let Ok(dir) = fs::File::open(parent) {
        let _ = dir.sync_all();
    }
    Ok(())
}

#[derive(PartialEq, Eq)]
struct PeripheralStateKey<'a> {
    name: &'a str,
    kind: PeripheralKind,
    percentage: Option<u8>,
    charging: Option<bool>,
    online: bool,
    source: PeripheralSource,
    capacity_level: Option<PeripheralCapacityLevel>,
    low_battery_threshold_pct: Option<u8>,
    idle_timer_secs: Option<u16>,
    polling_hz: Option<u16>,
    dpi_xy: Option<(u16, u16)>,
    firmware_version: Option<&'a str>,
    shared_dongle: bool,
    dongle_pid: Option<u16>,
}

fn peripheral_state_key(p: &PeripheralBattery) -> PeripheralStateKey<'_> {
    PeripheralStateKey {
        name: &p.name,
        kind: p.kind,
        percentage: p.percentage,
        charging: p.charging,
        online: p.online,
        source: p.source,
        capacity_level: p.capacity_level,
        low_battery_threshold_pct: p.low_battery_threshold_pct,
        idle_timer_secs: p.idle_timer_secs,
        polling_hz: p.polling_hz,
        dpi_xy: p.dpi_xy,
        firmware_version: p.firmware_version.as_deref(),
        shared_dongle: p.shared_dongle,
        dongle_pid: p.dongle_pid,
    }
}

fn razer_lkg_state_key(l: &RazerLkgEntry) -> (&str, &str, PeripheralKind, u8) {
    (&l.serial, &l.name, l.kind, l.percentage)
}

fn peripheral_cache_state_changed(
    prev: Option<&PeripheralBatteryCache>,
    next: &PeripheralBatteryCache,
) -> bool {
    let Some(prev) = prev else {
        return true;
    };
    if prev.schema_version != next.schema_version
        || prev.devices.len() != next.devices.len()
        || prev.razer_lkg.len() != next.razer_lkg.len()
    {
        return true;
    }
    let devices_same = prev
        .devices
        .iter()
        .zip(next.devices.iter())
        .all(|(a, b)| peripheral_state_key(a) == peripheral_state_key(b));
    let lkg_same = prev
        .razer_lkg
        .iter()
        .zip(next.razer_lkg.iter())
        .all(|((ak, av), (bk, bv))| ak == bk && razer_lkg_state_key(av) == razer_lkg_state_key(bv));
    !(devices_same && lkg_same)
}

pub fn refresh_peripherals_state_at(
    sys_root: &Path,
    dev_root: &Path,
    cache_path: &Path,
    lock_path: &Path,
    mode: PeripheralRefreshMode,
    tracker: &mut PeripheralLinkTracker,
) -> PeripheralRefreshResult {
    let prev = read_peripheral_cache(cache_path);
    let mut cache = prev.clone().unwrap_or_default();
    cache.schema_version = 1;
    cache.updated_epoch = current_epoch_secs();
    cache.tier1_devices = read_sysfs_peripherals_at_epoch(sys_root, cache.updated_epoch);
    let mut escalated_full = false;
    if mode != PeripheralRefreshMode::Tier1 {
        let prev_tier2 = prev
            .as_ref()
            .map_or(&[][..], |p| p.tier2_devices.as_slice());
        let nodes = discover_razer_control_hidraw_nodes(sys_root, dev_root);
        let mut hctx = RazerHyperspeedCtx {
            sys_root,
            lock_path,
            mode,
            now_epoch: cache.updated_epoch,
            lkg_map: &mut cache.razer_lkg,
            prev_tier2,
            tracker,
        };
        if let Some((tier2, escalated)) =
            probe_razer_hyperspeed_with_nodes_at(&mut hctx, &nodes, |dev_node| {
                Ok(Box::new(HidrawTransport {
                    file: open_hidraw_char_device(dev_node)?,
                }))
            })
        {
            cache.tier2_devices = tier2;
            escalated_full = escalated;
        }
    }
    cache.devices = [
        cache.tier1_devices.as_slice(),
        cache.tier2_devices.as_slice(),
    ]
    .concat();
    let devices = if !peripheral_cache_state_changed(prev.as_ref(), &cache) {
        prev.map(|p| p.devices).unwrap_or(cache.devices)
    } else {
        if let Err(err) = write_peripheral_cache_atomic(cache_path, &cache) {
            eprintln!(
                "SysPilot: failed to write peripheral cache {}: {err}",
                cache_path.display()
            );
        }
        cache.devices
    };
    PeripheralRefreshResult {
        devices,
        escalated_full,
    }
}

pub fn refresh_peripherals_cache(
    mode: PeripheralRefreshMode,
    tracker: &mut PeripheralLinkTracker,
) -> PeripheralRefreshResult {
    let root = effective_sys_root();
    refresh_peripherals_state_at(
        &root,
        &root,
        &peripheral_battery_cache_path(),
        &peripheral_lock_path(),
        mode,
        tracker,
    )
}

pub fn read_cached_or_sysfs_peripherals_at(
    sys_root: &Path,
    cache_path: &Path,
) -> Vec<PeripheralBattery> {
    read_peripheral_cache(cache_path)
        .map(|c| c.devices)
        .unwrap_or_else(|| read_sysfs_peripherals_at(sys_root))
}

pub fn read_cached_or_sysfs_peripherals() -> Vec<PeripheralBattery> {
    let root = effective_sys_root();
    read_cached_or_sysfs_peripherals_at(&root, &peripheral_battery_cache_path())
}

#[cfg(test)]
#[path = "peripheral_power_test.rs"]
mod tests;
