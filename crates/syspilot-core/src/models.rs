use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_STATUS_BYTES: u64 = 1_048_576;
pub const SUPPORTED_SCHEMA_MAJOR: &str = "1";
pub const CANONICAL_SUMMARY_SCHEMA_PREFIX: &str = "2.";
pub const STALE_AFTER_SECS: u64 = 21_600;
pub const CLOCK_SKEW_TOLERANCE_SECS: u64 = 60;

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CanonicalSummaryCounts {
    #[serde(default)]
    pub errors: u32,
    #[serde(default)]
    pub warnings: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalSummary {
    pub schema_version: String,
    pub status: String,
    pub timestamp: String,
    pub errors: u32,
    pub warnings: u32,
    pub kernel: String,
    pub gaming_detected: bool,
}

#[inline]
pub fn is_pre_boot_modified(modified: Option<SystemTime>, btime_secs: Option<u64>) -> bool {
    match (modified, btime_secs) {
        (Some(mtime), Some(btime)) => mtime < UNIX_EPOCH + std::time::Duration::from_secs(btime),
        _ => false,
    }
}

#[allow(clippy::result_unit_err)]
pub fn parse_canonical_summary(bytes: &[u8]) -> Result<CanonicalSummary, ()> {
    let val: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| ())?;
    let schema_version = match val.get("schema_version") {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => return Err(()),
    };
    if !schema_version.starts_with(CANONICAL_SUMMARY_SCHEMA_PREFIX) {
        return Err(());
    }
    let status = val
        .get("status")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or(())?
        .to_string();
    let timestamp = val
        .get("timestamp")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or(())?
        .to_string();
    let counts = val.get("counts");
    let errors = counts
        .and_then(|c| c.get("errors"))
        .and_then(|v| v.as_u64())
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(0);
    let warnings = counts
        .and_then(|c| c.get("warnings"))
        .and_then(|v| v.as_u64())
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(0);
    let kernel = val
        .get("environment")
        .and_then(|e| e.get("kernel"))
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_string();
    let gaming_detected = val
        .get("gaming")
        .and_then(|g| g.get("detected"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    Ok(CanonicalSummary {
        schema_version,
        status,
        timestamp,
        errors,
        warnings,
        kernel,
        gaming_detected,
    })
}

use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FailedServicesStatus {
    #[serde(default)]
    pub system: Vec<String>,
    #[serde(default)]
    pub user: Vec<String>,
    #[serde(default = "default_true")]
    pub user_manager_available: bool,
}

const fn default_true() -> bool {
    true
}

impl Default for FailedServicesStatus {
    fn default() -> Self {
        Self {
            system: Vec::new(),
            user: Vec::new(),
            user_manager_available: true,
        }
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct DiskUsage {
    #[serde(default)]
    pub total_gb: f32,
    #[serde(default)]
    pub used_gb: f32,
    #[serde(default, alias = "avail_gb")]
    pub free_gb: f32,
    #[serde(default)]
    pub used_pct: u8,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct DiskStatus {
    #[serde(default)]
    pub root: Option<DiskUsage>,
    #[serde(default)]
    pub home: Option<DiskUsage>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct PacnewStatus {
    #[serde(default)]
    pub count: usize,
    #[serde(default)]
    pub files: Vec<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct OrphanStatus {
    #[serde(default)]
    pub checked: bool,
    #[serde(default)]
    pub query_status: String,
    #[serde(default)]
    pub severity: String,
    #[serde(default)]
    pub affects_flight_status: bool,
    #[serde(default)]
    pub tiering_complete: bool,
    #[serde(default)]
    pub count: usize,
    #[serde(default)]
    pub packages: Vec<String>,
    #[serde(default)]
    pub optional_count: usize,
    #[serde(default)]
    pub optional_packages: Vec<String>,
    #[serde(default)]
    pub candidate_count: usize,
    #[serde(default)]
    pub tier1_count: usize,
    #[serde(default)]
    pub tier1_packages: Vec<String>,
    #[serde(default)]
    pub tier2_count: usize,
    #[serde(default)]
    pub tier2_packages: Vec<String>,
    #[serde(default)]
    pub tier3_count: usize,
    #[serde(default)]
    pub tier3_packages: Vec<String>,
    #[serde(default)]
    pub tier3_tags: BTreeMap<String, String>,
    #[serde(default)]
    pub unclassified_packages: Vec<String>,
    #[serde(default)]
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusJson {
    pub schema_version: String,
    pub status: String,
    #[serde(default)]
    pub status_reasons: Vec<String>,
    #[serde(default)]
    pub informational_reasons: Vec<String>,
    #[serde(default)]
    pub timestamp: Option<String>,
    #[serde(default)]
    pub gaming_mode: bool,
    #[serde(default)]
    pub reboot_pending: bool,
    #[serde(default)]
    pub updates: StatusUpdates,
    #[serde(default)]
    pub failed_services: Option<FailedServicesStatus>,
    #[serde(default)]
    pub disk: Option<DiskStatus>,
    #[serde(default)]
    pub pacnew: Option<PacnewStatus>,
    #[serde(default)]
    pub orphans: Option<OrphanStatus>,
    #[serde(default)]
    pub sys_health: Option<SysHealth>,
    #[serde(default)]
    pub security: Option<StatusSecurity>,
    #[serde(default)]
    pub firmware: Option<StatusFirmware>,
    #[serde(default)]
    pub firewall: Option<StatusFirewall>,
    #[serde(default)]
    pub app_update: Option<StatusAppUpdate>,
    #[serde(default)]
    pub reboot_safety: Option<crate::reboot_safety::RebootSafetyStatus>,
    #[serde(default)]
    pub gaming_readiness: Option<crate::gaming::GamingReadinessStatus>,
    #[serde(default)]
    pub mirrors: Option<SysHealthMirrors>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum UpdateCheckState {
    #[default]
    Unknown,
    Ok,
    Failed,
    Unavailable,
}

pub fn de_check_state<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<UpdateCheckState, D::Error> {
    let opt = Option::<String>::deserialize(d).unwrap_or(None);
    let state = match opt.as_deref() {
        Some("ok") => UpdateCheckState::Ok,
        Some("failed") => UpdateCheckState::Failed,
        Some("unavailable") => UpdateCheckState::Unavailable,
        _ => UpdateCheckState::Unknown,
    };
    Ok(state)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct StatusUpdates {
    #[serde(default)]
    pub total: u32,
    #[serde(default)]
    pub core_count: u32,
    #[serde(default)]
    pub regular_count: u32,
    #[serde(default)]
    pub aur_count: u32,
    #[serde(default)]
    pub standalone_count: u32,
    #[serde(default)]
    pub standalone_tools: Vec<String>,
    #[serde(default, deserialize_with = "de_check_state")]
    pub check_state: UpdateCheckState,
    #[serde(default)]
    pub consecutive_failures: u32,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct StatusSecurity {
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub tool: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub vulnerabilities_total: u32,
    #[serde(default)]
    pub high_risk_count: u32,
    #[serde(default)]
    pub packages: Vec<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct FirmwareQuirk {
    pub name: String,
    pub plugin: String,
    pub reason: String,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct StatusFirmware {
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub tool: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub updates_count: u32,
    #[serde(default)]
    pub devices_monitored: u32,
    #[serde(default)]
    pub pending_devices: Vec<String>,
    #[serde(default)]
    pub bypassed_quirks: Vec<FirmwareQuirk>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct StatusFirewall {
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub backend: String,
    #[serde(default)]
    pub default_zone: Option<String>,
    #[serde(default)]
    pub details: String,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct StatusAppUpdate {
    #[serde(default)]
    pub update_available: bool,
    #[serde(default)]
    pub current_version: String,
    #[serde(default)]
    pub latest_version: String,
    #[serde(default)]
    pub release_url: String,
    #[serde(default)]
    pub published_at: String,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct SysHealthMirrors {
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub arch_primary_alive: Option<bool>,
    #[serde(default)]
    pub arch_age_days: Option<f64>,
    #[serde(default)]
    pub arch_servers: Option<u32>,
    #[serde(default)]
    pub distro_age_days: Option<f64>,
    #[serde(default)]
    pub distro_servers: Option<u32>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActionableRemediation {
    #[serde(default)]
    pub check: Option<String>,
    #[serde(default)]
    pub severity: Option<String>,
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub suggested_fix: Option<String>,
    #[serde(default)]
    pub risk: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct SysHealth {
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub pre_boot_stale: bool,
    #[serde(default)]
    pub errors: u32,
    #[serde(default)]
    pub warnings: u32,
    #[serde(default)]
    pub environment: Option<SysHealthEnvironment>,
    #[serde(default)]
    pub gaming: Option<SysHealthGaming>,
    #[serde(default)]
    pub mirrors: Option<SysHealthMirrors>,
    #[serde(default)]
    pub actionable_remediations: Vec<ActionableRemediation>,
    #[serde(default)]
    pub parse_error: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct SysHealthEnvironment {
    pub os: Option<String>,
    pub kernel: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct SysHealthGaming {
    pub detected: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SystemSnapshot {
    pub status: String,
    pub status_reasons: Vec<String>,
    pub errors: u32,
    pub warnings: u32,
    pub updates_total: u32,
    pub core_updates: u32,
    pub regular_updates: u32,
    pub aur_updates: u32,
    pub standalone_updates: u32,
    pub standalone_tools: Vec<String>,
    pub updates_check_state: UpdateCheckState,
    pub updates_consecutive_failures: u32,
    pub reboot_pending: bool,
    pub kernel: String,
    pub os: String,
    pub gaming_detected: bool, // syspilot-lint:allow-unconsumed (superseded by GamingReadinessStatus)
    pub gaming_mode: bool,
    pub modified: Option<SystemTime>, // syspilot-lint:allow-unconsumed (consumed via age_seconds/age_label)
    pub cache_stale: bool,
    pub source_error: Option<String>,
    pub sys_health_parse_error: Option<String>,
    pub security_high_risk: u32,
    pub firmware_updates: u32,
    pub firewall_active: bool,
    pub app_update_available: bool,
    pub app_current_version: String, // syspilot-lint:allow-unconsumed (UI/tray use running env!("CARGO_PKG_VERSION"))
    pub app_latest_version: String,
    pub app_release_url: String, // syspilot-lint:allow-unconsumed (release metadata field)
    pub mirrors: Option<SysHealthMirrors>,
    pub pacnew_files: Vec<String>,
    pub actionable_remediations: Vec<ActionableRemediation>,
    pub peripherals: Vec<crate::peripheral_power::PeripheralBattery>,
}

impl Default for SystemSnapshot {
    fn default() -> Self {
        Self {
            status: "UNKNOWN".into(),
            status_reasons: Vec::new(),
            errors: 0,
            warnings: 0,
            updates_total: 0,
            core_updates: 0,
            regular_updates: 0,
            aur_updates: 0,
            standalone_updates: 0,
            standalone_tools: Vec::new(),
            updates_check_state: UpdateCheckState::Unknown,
            updates_consecutive_failures: 0,
            reboot_pending: false,
            kernel: "unknown".into(),
            os: "Linux".into(),
            gaming_detected: false,
            gaming_mode: false,
            modified: None,
            cache_stale: true,
            source_error: None,
            sys_health_parse_error: None,
            security_high_risk: 0,
            firmware_updates: 0,
            firewall_active: false,
            app_update_available: false,
            app_current_version: env!("CARGO_PKG_VERSION").into(),
            app_latest_version: String::new(),
            app_release_url: String::new(),
            mirrors: None,
            pacnew_files: Vec::new(),
            actionable_remediations: Vec::new(),
            peripherals: Vec::new(),
        }
    }
}

impl SystemSnapshot {
    pub fn age_seconds(&self) -> Option<u64> {
        let time = self.modified?;
        let now = SystemTime::now();
        match now.duration_since(time) {
            Ok(duration) => Some(duration.as_secs()),
            Err(err) => {
                if err.duration().as_secs() <= CLOCK_SKEW_TOLERANCE_SECS {
                    Some(0)
                } else {
                    None
                }
            }
        }
    }

    pub fn age_label(&self) -> String {
        match self.age_seconds() {
            Some(seconds) => format!("{seconds}s"),
            None => "unknown/clock-skew".into(),
        }
    }

    pub fn effective_status(&self) -> &str {
        if self.status == "ACTION_REQUIRED" || self.errors > 0 {
            "ACTION_REQUIRED"
        } else if matches!(
            self.status.as_str(),
            "REVIEW_WARNINGS" | "PRE_FLIGHT_ATTENTION"
        ) || self.warnings > 0
            || self.updates_total > 0
            || self.reboot_pending
            || self.security_high_risk > 0
            || self.sys_health_parse_error.is_some()
            || (self.updates_check_state == UpdateCheckState::Failed
                && self.updates_consecutive_failures >= 2)
            || crate::view::is_mirrorlist_warning(self.mirrors.as_ref())
            || self
                .peripherals
                .iter()
                .any(crate::peripheral_power::is_peripheral_low_battery)
        {
            "PRE_FLIGHT_ATTENTION"
        } else {
            self.status.as_str()
        }
    }

    pub fn has_data_problem(&self) -> bool {
        self.source_error.is_some() || self.cache_stale
    }
}

pub fn detect_kernel() -> String {
    detect_kernel_at(Path::new("/"))
}

pub fn detect_kernel_at(root: &Path) -> String {
    let osrelease = crate::sys_root::sub_path(root, "/proc/sys/kernel/osrelease");
    if let Ok(content) = std::fs::read_to_string(osrelease) {
        let trimmed = content.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    "unknown".to_string()
}

pub fn detect_os() -> String {
    detect_os_at(Path::new("/"))
}

pub fn detect_os_at(root: &Path) -> String {
    for rel in ["/etc/os-release", "/usr/lib/os-release"] {
        let path = crate::sys_root::sub_path(root, rel);
        if let Ok(content) = std::fs::read_to_string(path) {
            let mut name = None;
            let mut pretty_name = None;
            for line in content.lines() {
                let trimmed = line.trim();
                if let Some(val) = trimmed.strip_prefix("PRETTY_NAME=") {
                    pretty_name = Some(val.trim_matches('"').trim_matches('\'').to_string());
                } else if let Some(val) = trimmed.strip_prefix("NAME=") {
                    name = Some(val.trim_matches('"').trim_matches('\'').to_string());
                }
            }
            if let Some(p) = pretty_name {
                if !p.is_empty() {
                    return p;
                }
            }
            if let Some(n) = name {
                if !n.is_empty() {
                    return n;
                }
            }
        }
    }
    "Linux".to_string()
}

pub fn acquire_single_instance_lock(lock_name: &str) -> bool {
    use std::os::unix::io::AsRawFd;

    let state_dir = state_base().join("syspilot");
    let _ = std::fs::create_dir_all(&state_dir);
    let lock_path = state_dir.join(lock_name);

    let file = match std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
    {
        Ok(f) => f,
        Err(_) => return true,
    };

    const FLOCK_EX_NB: libc::c_int = 6;
    const _: () = assert!(FLOCK_EX_NB == (libc::LOCK_EX | libc::LOCK_NB));

    let res = unsafe { libc::flock(file.as_raw_fd(), FLOCK_EX_NB) };
    if res != 0 {
        return false;
    }

    std::mem::forget(file);
    true
}

pub fn state_base() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))
        .unwrap_or_else(|| PathBuf::from(".local/state"))
}

pub fn get_status_path() -> PathBuf {
    let path = std::env::var_os("SYSPILOT_STATUS_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| state_base().join("syspilot/status.json"));

    if path.is_absolute() {
        path
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    }
}

pub fn valid_schema(schema: &str) -> bool {
    let mut components = schema.split('.');
    matches!(
        (components.next(), components.next(), components.next()),
        (Some(SUPPORTED_SCHEMA_MAJOR), Some(minor), None)
            if !minor.is_empty() && minor.bytes().all(|byte| byte.is_ascii_digit())
    )
}

pub fn is_stale(modified: Option<SystemTime>) -> bool {
    let Some(time) = modified else {
        return true;
    };
    let now = SystemTime::now();
    match now.duration_since(time) {
        Ok(age) => age.as_secs() > STALE_AFTER_SECS,
        Err(err) => {
            // now < time: Clock skew detected.
            // If future timestamp is within tolerance (<= 60s), treat as fresh.
            err.duration().as_secs() > CLOCK_SKEW_TOLERANCE_SECS
        }
    }
}

#[allow(clippy::field_reassign_with_default)]
pub fn read_system_snapshot_or_fallback(path: &Path) -> SystemSnapshot {
    match read_system_snapshot(path) {
        Ok(snapshot) => snapshot,
        Err(err) => {
            let modified = std::fs::metadata(path).ok().and_then(|m| m.modified().ok());
            let mut fallback = SystemSnapshot::default();
            fallback.cache_stale = is_stale(modified);
            fallback.modified = modified;
            fallback.source_error = Some(err);
            fallback.os = detect_os();
            fallback.kernel = detect_kernel();
            fallback
        }
    }
}

pub fn read_system_snapshot(path: &Path) -> Result<SystemSnapshot, String> {
    let file = File::open(path).map_err(|error| format!("open status: {error}"))?;
    let metadata = file
        .metadata()
        .map_err(|error| format!("stat status: {error}"))?;

    if !metadata.is_file() {
        return Err("status is not a regular file".into());
    }

    let mut bytes = Vec::with_capacity(metadata.len().min(MAX_STATUS_BYTES) as usize);
    file.take(MAX_STATUS_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("read status: {error}"))?;
    if bytes.len() as u64 > MAX_STATUS_BYTES {
        return Err(format!("status exceeds {MAX_STATUS_BYTES} bytes"));
    }

    let parsed: StatusJson =
        serde_json::from_slice(&bytes).map_err(|error| format!("parse status JSON: {error}"))?;

    if !valid_schema(&parsed.schema_version) {
        return Err(format!(
            "unsupported schema_version {}",
            parsed.schema_version
        ));
    }

    let status = match parsed.status.as_str() {
        "ALL_CLEAR"
        | "FLIGHT_READY"
        | "REVIEW_WARNINGS"
        | "PRE_FLIGHT_ATTENTION"
        | "ACTION_REQUIRED" => parsed.status,
        other => return Err(format!("unsupported status {other}")),
    };

    let calculated_total = parsed
        .updates
        .core_count
        .checked_add(parsed.updates.regular_count)
        .and_then(|value| value.checked_add(parsed.updates.aur_count))
        .ok_or_else(|| "update counter overflow".to_string())?;
    if calculated_total != parsed.updates.total {
        return Err(format!(
            "inconsistent update counters: total={}, components={calculated_total}",
            parsed.updates.total
        ));
    }

    let pacnew_files = parsed.pacnew.map(|p| p.files).unwrap_or_default();
    let health = parsed.sys_health.unwrap_or_default();
    let sys_health_parse_error = health.parse_error.clone();
    let mirrors = parsed.mirrors.or(if health.available {
        health.mirrors
    } else {
        None
    });
    let (errors, warnings, environment, gaming_detected, actionable_remediations) =
        if health.available {
            (
                health.errors,
                health.warnings,
                health.environment,
                health
                    .gaming
                    .and_then(|gaming| gaming.detected)
                    .unwrap_or(false),
                health.actionable_remediations,
            )
        } else {
            (0, 0, health.environment, false, Vec::new())
        };

    let (os, kernel) = environment.map_or_else(
        || (detect_os(), detect_kernel()),
        |environment| {
            (
                environment
                    .os
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(detect_os),
                environment
                    .kernel
                    .filter(|s| !s.is_empty() && s != "unknown")
                    .unwrap_or_else(detect_kernel),
            )
        },
    );

    let modified = metadata.modified().ok().or_else(|| {
        metadata
            .created()
            .ok()
            .filter(|time| time.duration_since(UNIX_EPOCH).is_ok())
    });

    let security = parsed.security.unwrap_or_default();
    let firmware = parsed.firmware.unwrap_or_default();
    let firewall = parsed.firewall.unwrap_or_default();
    let app_update = parsed.app_update.unwrap_or_default();

    Ok(SystemSnapshot {
        status,
        status_reasons: parsed.status_reasons,
        errors,
        warnings,
        updates_total: parsed.updates.total,
        core_updates: parsed.updates.core_count,
        regular_updates: parsed.updates.regular_count,
        aur_updates: parsed.updates.aur_count,
        standalone_updates: parsed.updates.standalone_count,
        standalone_tools: parsed.updates.standalone_tools,
        updates_check_state: parsed.updates.check_state,
        updates_consecutive_failures: parsed.updates.consecutive_failures,
        reboot_pending: parsed.reboot_pending,
        kernel,
        os,
        gaming_detected,
        gaming_mode: parsed.gaming_mode,
        modified,
        cache_stale: is_stale(modified),
        source_error: None,
        sys_health_parse_error,
        security_high_risk: security.high_risk_count,
        firmware_updates: firmware.updates_count,
        firewall_active: firewall.active,
        app_update_available: app_update.update_available,
        app_current_version: if app_update.current_version.is_empty() {
            env!("CARGO_PKG_VERSION").into()
        } else {
            app_update.current_version
        },
        app_latest_version: app_update.latest_version,
        app_release_url: app_update.release_url,
        mirrors,
        pacnew_files,
        actionable_remediations,
        peripherals: Vec::new(),
    })
}

pub fn detect_gpu() -> String {
    detect_gpu_at(Path::new("/"))
}

pub fn detect_gpu_at(root: &Path) -> String {
    // 1. Try NVIDIA procfs (official driver telemetry)
    let nv_gpus_dir = crate::sys_root::sub_path(root, "/proc/driver/nvidia/gpus");
    let nv_ver_path = crate::sys_root::sub_path(root, "/proc/driver/nvidia/version");
    if let Ok(entries) = std::fs::read_dir(nv_gpus_dir) {
        let mut sorted: Vec<_> = entries.flatten().collect();
        sorted.sort_by_key(|e| e.file_name());
        for entry in sorted {
            let info_path = entry.path().join("information");
            if let Ok(content) = std::fs::read_to_string(&info_path) {
                for line in content.lines() {
                    if let Some(model) = line.strip_prefix("Model:") {
                        let model_trimmed = model.trim();
                        let driver_suffix = std::fs::read_to_string(&nv_ver_path)
                            .ok()
                            .and_then(|ver_content| {
                                ver_content
                                    .split_whitespace()
                                    .skip_while(|&w| w != "Module")
                                    .nth(1)
                                    .map(|v| format!(" • DRIVER {v}"))
                            })
                            .unwrap_or_default();
                        return format!("{model_trimmed}{driver_suffix}").to_uppercase();
                    }
                }
            }
        }
    }

    // 2. Sysfs PCI display controller scan (zero-fork, deterministic BDF order)
    let pci_dir = crate::sys_root::sub_path(root, "/sys/bus/pci/devices");
    if let Ok(entries) = std::fs::read_dir(pci_dir) {
        let mut sorted: Vec<_> = entries.flatten().collect();
        sorted.sort_by_key(|e| e.file_name());
        for entry in sorted {
            let dev_path = entry.path();
            let class_path = dev_path.join("class");
            if let Ok(class_str) = std::fs::read_to_string(&class_path) {
                let class_trimmed = class_str.trim().to_lowercase();
                // 0x0300xx (VGA), 0x0302xx (3D controller), 0x0380xx (Display controller)
                if class_trimmed.starts_with("0x03") {
                    let vendor_id = std::fs::read_to_string(dev_path.join("vendor"))
                        .unwrap_or_default()
                        .trim()
                        .to_lowercase();
                    let device_id = std::fs::read_to_string(dev_path.join("device"))
                        .unwrap_or_default()
                        .trim()
                        .to_lowercase();
                    let driver_name = std::fs::read_link(dev_path.join("driver"))
                        .ok()
                        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_uppercase()))
                        .unwrap_or_else(|| "GENERIC".into());

                    let vendor_name = match vendor_id.as_str() {
                        "0x10de" => "NVIDIA",
                        "0x1002" => "AMD/ATI",
                        "0x8086" => "INTEL",
                        _ => "PCI DISPLAY",
                    };

                    return format!(
                        "{vendor_name} GPU ({vendor_id}:{device_id}) • DRIVER: {driver_name}"
                    )
                    .to_uppercase();
                }
            }
        }
    }

    "DEFAULT DISPLAY ADAPTER".into()
}
