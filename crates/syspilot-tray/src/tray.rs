use crate::sentinels::SentinelStatus;
use crate::state::SystemSnapshot;
use crate::terminal::{spawn_detached_gui, spawn_terminal_command};
use crate::updater::UpdateSummary;
use ksni::{Category, MenuItem, Status, ToolTip, Tray};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

pub struct SysPilotTray {
    pub snapshot: SystemSnapshot,
    pub sentinels: SentinelStatus,
    pub updates: Option<UpdateSummary>,
    pub gamemode_active: bool,
    syspilot: Option<PathBuf>,
    exit_tx: mpsc::Sender<()>,
    pub(crate) refresh_peripherals_tx: Option<mpsc::Sender<()>>,
    pub(crate) last_gui_spawn: Option<Instant>,
}

impl SysPilotTray {
    pub fn new(
        snapshot: SystemSnapshot,
        sentinels: SentinelStatus,
        updates: Option<UpdateSummary>,
        gamemode_active: bool,
        syspilot: Option<PathBuf>,
        exit_tx: mpsc::Sender<()>,
    ) -> Self {
        Self {
            snapshot,
            sentinels,
            updates,
            gamemode_active,
            syspilot,
            exit_tx,
            refresh_peripherals_tx: None,
            last_gui_spawn: None,
        }
    }

    pub(crate) fn with_peripheral_refresh_tx(mut self, tx: mpsc::Sender<()>) -> Self {
        self.refresh_peripherals_tx = Some(tx);
        self
    }

    pub fn effective_updates(&self) -> (u32, u32) {
        if let Some(u) = &self.updates {
            // If snapshot was refreshed to 0 (e.g. after upgrade),
            // while internal cache holds older package count, authoritative state is clean (0).
            if self.snapshot.updates_total == 0
                && self.snapshot.updates_check_state == syspilot_core::UpdateCheckState::Ok
            {
                (0, 0)
            } else {
                (u.package_total(), u.core_count)
            }
        } else {
            (self.snapshot.updates_total, self.snapshot.core_updates)
        }
    }

    pub fn effective_standalone_updates(&self) -> (u32, &[String]) {
        if let Some(u) = &self.updates {
            (u.standalone_count, u.standalone_tools.as_slice())
        } else {
            (
                self.snapshot.standalone_updates,
                self.snapshot.standalone_tools.as_slice(),
            )
        }
    }
}

pub fn resolve_tray_app_versions_with<'a>(
    snapshot: &'a SystemSnapshot,
    running_version: &'a str,
) -> (&'a str, Option<&'a str>) {
    let latest = snapshot
        .app_latest_version
        .trim()
        .trim_start_matches(['v', 'V']);
    let available = if snapshot.app_update_available
        && !latest.is_empty()
        && syspilot_core::is_newer_version(running_version, latest)
    {
        Some(latest)
    } else {
        None
    };
    (running_version, available)
}

impl SysPilotTray {
    #[allow(clippy::field_reassign_with_default)]
    fn action_gui(&self, label: &str) -> MenuItem<Self> {
        use ksni::menu::StandardItem;
        let executable = self.syspilot.clone();
        let mut item = StandardItem::default();
        item.label = label.into();
        item.enabled = executable.is_some();
        item.activate = Box::new(move |_| {
            if let Some(path) = executable.as_deref() {
                if let Err(error) = spawn_detached_gui(path) {
                    eprintln!("SysPilot: {error}");
                }
            } else {
                eprintln!("SysPilot: menu action failed: executable not found");
            }
        });
        item.into()
    }

    #[allow(clippy::field_reassign_with_default)]
    fn action(
        &self,
        label: &str,
        args: &'static [&'static str],
        title: &'static str,
    ) -> MenuItem<Self> {
        use ksni::menu::StandardItem;
        let executable = self.syspilot.clone();
        let mut item = StandardItem::default();
        item.label = label.into();
        item.enabled = executable.is_some();
        item.activate = Box::new(move |_| {
            if let Some(path) = executable.as_deref() {
                if let Err(error) = spawn_terminal_command(path, args, title) {
                    eprintln!("SysPilot: {error}");
                }
            } else {
                eprintln!("SysPilot: terminal action '{title}' failed: executable not found");
            }
        });
        item.into()
    }
}

pub fn is_gui_spawn_debounced(last_spawn: Option<Instant>, now: Instant) -> bool {
    match last_spawn {
        Some(last) => now.saturating_duration_since(last) < Duration::from_millis(1500),
        None => false,
    }
}

impl Tray for SysPilotTray {
    const MENU_ON_ACTIVATE: bool = false;

    fn id(&self) -> String {
        "syspilot-sentinel".into()
    }

    fn title(&self) -> String {
        "SysPilot SRE Copilot".into()
    }

    fn category(&self) -> Category {
        Category::SystemServices
    }

    fn status(&self) -> Status {
        if self.sentinels.pacman_orphaned_lock
            || self.sentinels.reboot_pending
            || self.snapshot.has_data_problem()
            || !matches!(
                self.snapshot.effective_status(),
                "ALL_CLEAR" | "FLIGHT_READY"
            )
        {
            Status::NeedsAttention
        } else {
            Status::Active
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        if is_gui_spawn_debounced(self.last_gui_spawn, Instant::now()) {
            return;
        }
        if let Some(path) = self.syspilot.as_deref() {
            if let Err(error) = spawn_detached_gui(path) {
                eprintln!("SysPilot: {error}");
            } else {
                self.last_gui_spawn = Some(Instant::now());
            }
        } else {
            eprintln!("SysPilot: activate failed: syspilot executable path not resolved");
        }
    }

    fn icon_name(&self) -> String {
        if self.sentinels.pacman_orphaned_lock {
            return "dialog-error".into();
        }
        if self.sentinels.reboot_pending || self.snapshot.reboot_pending {
            return "dialog-warning".into();
        }
        if self.snapshot.has_data_problem() {
            return "dialog-warning".into();
        }

        match self.snapshot.effective_status() {
            "ACTION_REQUIRED" => "dialog-error".into(),
            "REVIEW_WARNINGS" | "PRE_FLIGHT_ATTENTION" => "dialog-warning".into(),
            "ALL_CLEAR" | "FLIGHT_READY" if self.gamemode_active => "input-gaming".into(),
            "ALL_CLEAR" | "FLIGHT_READY" => "security-high".into(),
            _ => "utilities-system-monitor".into(),
        }
    }

    fn tool_tip(&self) -> ToolTip {
        let (total_updates, core_updates) = self.effective_updates();
        let anomalies = syspilot_core::build_dashboard_anomalies(&self.snapshot);

        let reboot_required = self.sentinels.reboot_pending || self.snapshot.reboot_pending;

        let title = if self.sentinels.pacman_orphaned_lock {
            "SysPilot — Pacman database locked (orphaned db.lck)".into()
        } else if reboot_required {
            "SysPilot — Reboot required (new kernel installed)".into()
        } else if let Some(error) = &self.snapshot.source_error {
            format!("SysPilot — telemetry unavailable: {error}")
        } else if self.snapshot.cache_stale {
            format!(
                "SysPilot — telemetry stale (age {})",
                self.snapshot.age_label()
            )
        } else if self.snapshot.updates_check_state == syspilot_core::UpdateCheckState::Failed
            && self.snapshot.updates_consecutive_failures >= 2
        {
            "SysPilot — Official update check failed".into()
        } else if self.snapshot.effective_status() == "ACTION_REQUIRED" {
            "SysPilot — action required".into()
        } else if self.snapshot.security_high_risk > 0 {
            format!(
                "SysPilot — {} high-risk security CVE(s) pending",
                self.snapshot.security_high_risk
            )
        } else if syspilot_core::is_primary_mirror_dead(self.snapshot.mirrors.as_ref()) {
            "SysPilot — Primary Arch mirror DEAD (refresh mirrors)".into()
        } else if let Some(gpu_anom) = anomalies.iter().find(|a| {
            matches!(
                a.label.as_str(),
                "GPU BUS DROP" | "PCIE AER FAULT" | "PCIE LINK" | "PREV BOOT GPU"
            )
        }) {
            format!(
                "SysPilot — {} ({})",
                self.snapshot.effective_status(),
                gpu_anom.label
            )
        } else if total_updates > 0 {
            format!("SysPilot — {total_updates} updates available ({core_updates} core)")
        } else if self.gamemode_active {
            "SysPilot — GameMode active".into()
        } else if anomalies.len() == 1 {
            format!(
                "SysPilot — {} ({})",
                self.snapshot.effective_status(),
                anomalies[0].label
            )
        } else if !anomalies.is_empty() {
            format!(
                "SysPilot — {} ({} alerts)",
                self.snapshot.effective_status(),
                anomalies.len()
            )
        } else if let (_, Some(latest)) =
            resolve_tray_app_versions_with(&self.snapshot, env!("CARGO_PKG_VERSION"))
        {
            format!(
                "SysPilot v{} — Update v{} available",
                env!("CARGO_PKG_VERSION"),
                latest
            )
        } else {
            format!("SysPilot — Status: {}", self.snapshot.effective_status())
        };

        let mut description = String::with_capacity(256);
        let _ = write!(
            description,
            "Updates:  {} ({} core) \u{00b7} Reboot: {}\nDisk (/): {}% used ({:.1}G free)",
            total_updates,
            core_updates,
            if reboot_required {
                "REQUIRED ⚠"
            } else {
                "clean"
            },
            self.sentinels.root_used_pct,
            self.sentinels.root_avail_gb,
        );
        if self.snapshot.mirrors.is_some() {
            let m = syspilot_core::format_mirrorlist_state(self.snapshot.mirrors.as_ref());
            let _ = write!(description, "\nMirrors:  {} ({})", m.status, m.details);
        }

        let (standalone_count, standalone_tools) = self.effective_standalone_updates();
        if standalone_count > 0 {
            let update_word = if standalone_count == 1 {
                "update"
            } else {
                "updates"
            };
            let tools_list = if standalone_tools.is_empty() {
                "standalone tools".to_string()
            } else {
                standalone_tools.join(", ")
            };
            let _ = write!(
                description,
                "\nTools: {standalone_count} standalone {update_word} ({tools_list})"
            );
        }

        for anomaly in anomalies.iter().take(3) {
            let _ = write!(description, "\n{}: {}", anomaly.label, anomaly.details);
        }
        let remaining = anomalies.len().saturating_sub(3);
        if remaining > 0 {
            let _ = write!(description, "\nAlerts: +{remaining} more (open Dashboard)");
        }

        if !self.snapshot.peripherals.is_empty() {
            description.push_str("\n\nPeripherals:");
            for p in &self.snapshot.peripherals {
                let _ = write!(
                    description,
                    "\n  \u{2022} {}",
                    syspilot_core::format_peripheral_entry(p)
                );
            }
        }

        let (app_ver, app_latest) =
            resolve_tray_app_versions_with(&self.snapshot, env!("CARGO_PKG_VERSION"));
        if let Some(latest) = app_latest {
            let _ = write!(
                description,
                "\n\nSysPilot: v{app_ver} (v{latest} available)"
            );
        } else {
            let _ = write!(description, "\n\nSysPilot: v{app_ver}");
        }

        ToolTip {
            title,
            description,
            icon_name: self.icon_name(),
            icon_pixmap: Vec::new(),
        }
    }

    #[allow(clippy::field_reassign_with_default)]
    fn menu(&self) -> Vec<MenuItem<Self>> {
        use ksni::menu::StandardItem;

        let (total_updates, core_updates) = self.effective_updates();
        let anomalies = syspilot_core::build_dashboard_anomalies(&self.snapshot);

        let header = if self.sentinels.pacman_orphaned_lock {
            "CRITICAL — Pacman database locked (orphaned db.lck)".into()
        } else if self.sentinels.reboot_pending || self.snapshot.reboot_pending {
            "REBOOT REQUIRED — New kernel modules installed".into()
        } else if self.snapshot.source_error.is_some() {
            "Telemetry unavailable — last known data is not trusted".into()
        } else if self.snapshot.cache_stale {
            format!("Telemetry stale — cache age {}", self.snapshot.age_label())
        } else if self.snapshot.updates_check_state == syspilot_core::UpdateCheckState::Failed
            && self.snapshot.updates_consecutive_failures >= 2
        {
            "SysPilot — Official update check failed".into()
        } else if syspilot_core::is_primary_mirror_dead(self.snapshot.mirrors.as_ref()) {
            "Primary mirror DEAD — refresh mirrors before upgrading".into()
        } else if total_updates > 0 {
            format!(
                "Updates Pending — {} packages ({} core), {} errors",
                total_updates, core_updates, self.snapshot.errors
            )
        } else if let Some(first_anomaly) = anomalies.first() {
            if anomalies.len() == 1 {
                format!(
                    "{} — {}: {}",
                    self.snapshot.effective_status(),
                    first_anomaly.label,
                    first_anomaly.details
                )
            } else {
                format!(
                    "{} — {} exceptions (first: {})",
                    self.snapshot.effective_status(),
                    anomalies.len(),
                    first_anomaly.label
                )
            }
        } else if !matches!(
            self.snapshot.effective_status(),
            "ALL_CLEAR" | "FLIGHT_READY"
        ) {
            format!(
                "{} — Pre-flight review recommended",
                self.snapshot.effective_status()
            )
        } else {
            format!(
                "{} — System primed and healthy (0 errors)",
                self.snapshot.effective_status()
            )
        };
        let exit_tx = self.exit_tx.clone();

        let mut header_item = StandardItem::default();
        header_item.label = header;
        header_item.enabled = false;

        let mut exit_item = StandardItem::default();
        exit_item.label = "Exit SysPilot".into();
        exit_item.activate = Box::new(move |_| {
            if exit_tx.try_send(()).is_err() {
                eprintln!("SysPilot: exit signal channel full or closed");
            }
        });

        let mut refresh_periph_item = StandardItem::default();
        refresh_periph_item.label = "🔋 Refresh Peripherals".into();
        refresh_periph_item.enabled = self.refresh_peripherals_tx.is_some();
        let refresh_periph_tx = self.refresh_peripherals_tx.clone();
        refresh_periph_item.activate = Box::new(move |_| {
            if let Some(tx) = &refresh_periph_tx {
                let _ = tx.try_send(());
            }
        });

        let (app_ver, app_latest) =
            resolve_tray_app_versions_with(&self.snapshot, env!("CARGO_PKG_VERSION"));
        let mut items = vec![
            header_item.into(),
            MenuItem::Separator,
            self.action_gui(&format!("✈ Open SysPilot Dashboard (v{app_ver})")),
            self.action("🔍 Full System Diagnostic", &["-a"], "SysPilot Audit"),
            self.action("⚡ Guarded System Upgrade", &["-u"], "Guarded Upgrade"),
            self.action(
                "🤖 Ask SysPilot Copilot",
                &["--copilot-shell"],
                "SysPilot AI Copilot",
            ),
            refresh_periph_item.into(),
        ];
        if let Some(latest) = app_latest {
            items.push(self.action(
                &format!("🚀 Update SysPilot (v{app_ver} -> v{latest})"),
                &["--self-update"],
                "SysPilot Suite Self-Update",
            ));
        }
        items.push(MenuItem::Separator);
        items.push(exit_item.into());
        items
    }
}
