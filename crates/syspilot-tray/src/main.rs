#[cfg(test)]
mod dbus_test;
mod gamemode;
mod sentinels;
mod state;
mod terminal;
#[cfg(test)]
mod tests;
mod tray;
mod updater;

use ksni::{Handle, TrayMethods};
use notify::{Event, EventKind, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher};
use state::{SystemSnapshot, get_status_path, read_system_snapshot};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::mpsc;
use tray::SysPilotTray;

pub(crate) enum FsSignal {
    Dirty,
    Fault(String),
}

pub(crate) fn relevant(event: &Event, target: &Path) -> bool {
    matches!(
        event.kind,
        EventKind::Any | EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
    ) && event.paths.iter().any(|path| path == target)
}

pub(crate) fn bounded_error(error: impl ToString) -> String {
    error.to_string().chars().take(240).collect()
}

pub(crate) async fn read_with_retry(path: PathBuf) -> Result<SystemSnapshot, String> {
    let delays = [0, 40, 120];
    let mut last_error = String::new();

    for delay in delays {
        if delay != 0 {
            tokio::time::sleep(Duration::from_millis(delay)).await;
        }
        let candidate = path.clone();
        match tokio::task::spawn_blocking(move || read_system_snapshot(&candidate)).await {
            Ok(Ok(snapshot)) => return Ok(snapshot),
            Ok(Err(error)) => last_error = error,
            Err(error) => last_error = format!("snapshot worker failed: {error}"),
        }
    }

    Err(bounded_error(last_error))
}

pub(crate) async fn refresh(
    handle: &Handle<SysPilotTray>,
    path: &Path,
    current: &mut SystemSnapshot,
    last_error: &mut Option<String>,
) -> bool {
    match read_with_retry(path.to_path_buf()).await {
        Ok(mut snapshot) => {
            snapshot.peripherals = current.peripherals.clone();
            let changed = *current != snapshot || last_error.is_some();
            *current = snapshot.clone();
            *last_error = None;

            if changed {
                let updated = handle
                    .update(move |tray| {
                        apply_tray_snapshot_update(tray, snapshot);
                    })
                    .await
                    .is_some();
                trim_heap();
                updated
            } else {
                !handle.is_closed()
            }
        }
        Err(error) => {
            if last_error.as_deref() == Some(error.as_str()) {
                return !handle.is_closed();
            }

            eprintln!("SysPilot: {error}");
            *last_error = Some(error.clone());
            current.source_error = Some(error.clone());
            let failed_snapshot = current.clone();
            handle
                .update(move |tray| tray.snapshot = failed_snapshot)
                .await
                .is_some()
        }
    }
}

pub(crate) fn apply_tray_snapshot_update(tray: &mut SysPilotTray, snapshot: SystemSnapshot) {
    tray.snapshot = snapshot;
    if tray.snapshot.updates_check_state == syspilot_core::UpdateCheckState::Ok {
        if tray.snapshot.updates_total == 0 {
            tray.updates = None;
        } else if let Some(u) = tray.updates.as_mut() {
            u.core_count = tray.snapshot.core_updates;
            u.regular_count = tray.snapshot.regular_updates;
            u.aur_count = tray.snapshot.aur_updates;
            u.check_state = tray.snapshot.updates_check_state;
            u.standalone_count = tray.snapshot.standalone_updates;
            u.standalone_tools = tray.snapshot.standalone_tools.clone();
        }
    }
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        if let Ok(mut terminate) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {},
                _ = terminate.recv() => {},
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

pub struct TriageGuard(pub Arc<AtomicBool>);

impl Drop for TriageGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

pub fn try_acquire_triage_lock(in_flight: &Arc<AtomicBool>) -> Option<TriageGuard> {
    if in_flight
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        Some(TriageGuard(in_flight.clone()))
    } else {
        None
    }
}

#[inline]
pub(crate) fn trim_heap() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        let _ = libc::malloc_trim(0);
    }
}

pub(crate) fn try_spawn_triage_with<F, Fut>(
    in_flight: &Arc<AtomicBool>,
    check_pkgs: bool,
    gamemode_active: bool,
    runner: F,
) -> bool
where
    F: FnOnce(bool, bool) -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    if gamemode_active {
        return false;
    }
    let Some(guard) = try_acquire_triage_lock(in_flight) else {
        return false;
    };

    tokio::spawn(async move {
        let _guard = guard;
        runner(check_pkgs, gamemode_active).await;
    });
    true
}

pub(crate) async fn spawn_tray_service(
    tray: SysPilotTray,
) -> Result<Handle<SysPilotTray>, ksni::Error> {
    tray.assume_sni_available(true).spawn().await
}

pub(crate) const TRAY_MAX_BLOCKING_THREADS: usize = 2;
pub(crate) const TRAY_BLOCKING_KEEP_ALIVE: Duration = Duration::from_secs(2);
pub(crate) const PERIPHERAL_MANUAL_REFRESH_COOLDOWN: Duration = Duration::from_secs(5);
pub(crate) const PERIPHERAL_TIER1_INTERVAL: Duration = Duration::from_secs(60);
pub(crate) const PERIPHERAL_TIER2_NORMAL_INTERVAL: Duration = Duration::from_secs(613);
pub(crate) const PERIPHERAL_TIER2_TIGHT_INTERVAL: Duration = Duration::from_secs(300);

pub(crate) type PeripheralTaskResult = (
    syspilot_core::PeripheralRefreshResult,
    syspilot_core::PeripheralLinkTracker,
);

pub(crate) type PeripheralRefreshFn = fn(
    syspilot_core::PeripheralRefreshMode,
    &mut syspilot_core::PeripheralLinkTracker,
) -> syspilot_core::PeripheralRefreshResult;

pub(crate) fn should_reset_tier2_timer(escalated_full: bool) -> bool {
    escalated_full
}

pub(crate) fn is_peripheral_refresh_debounced(
    last_manual: Option<tokio::time::Instant>,
    now: tokio::time::Instant,
) -> bool {
    match last_manual {
        Some(last) => now.saturating_duration_since(last) < PERIPHERAL_MANUAL_REFRESH_COOLDOWN,
        None => false,
    }
}

pub(crate) fn select_tier2_peripheral_interval(
    peripherals: &[syspilot_core::PeripheralBattery],
) -> Duration {
    if syspilot_core::is_peripheral_tight_polling_needed(peripherals) {
        PERIPHERAL_TIER2_TIGHT_INTERVAL
    } else {
        PERIPHERAL_TIER2_NORMAL_INTERVAL
    }
}

pub(crate) fn spawn_peripheral_refresh_task(
    pending: &mut Option<tokio::task::JoinHandle<PeripheralTaskResult>>,
    tracker: &mut syspilot_core::PeripheralLinkTracker,
    mode: syspilot_core::PeripheralRefreshMode,
    refresh_fn: PeripheralRefreshFn,
) -> bool {
    if pending.is_some() {
        return false;
    }
    let mut moved_tracker = std::mem::take(tracker);
    *pending = Some(tokio::task::spawn_blocking(move || {
        let res = refresh_fn(mode, &mut moved_tracker);
        (res, moved_tracker)
    }));
    true
}

pub(crate) fn trigger_tier2_peripheral_refresh(
    pending: &mut Option<tokio::task::JoinHandle<PeripheralTaskResult>>,
    queued_tier2: &mut bool,
    tracker: &mut syspilot_core::PeripheralLinkTracker,
    refresh_fn: PeripheralRefreshFn,
) {
    if !spawn_peripheral_refresh_task(
        pending,
        tracker,
        syspilot_core::PeripheralRefreshMode::Full,
        refresh_fn,
    ) {
        *queued_tier2 = true;
    }
}

pub(crate) fn next_adaptive_tier2_interval(
    adaptive: bool,
    current: Duration,
    devices: &[syspilot_core::PeripheralBattery],
) -> Option<Duration> {
    if !adaptive {
        return None;
    }
    let desired = select_tier2_peripheral_interval(devices);
    (desired != current).then_some(desired)
}

fn is_peripheral_notification_recovered(p: &syspilot_core::PeripheralBattery) -> bool {
    if p.charging == Some(true) {
        return true;
    }
    if let Some(pct) = p.percentage {
        let recover_above = syspilot_core::effective_low_battery_threshold_pct(p)
            .saturating_add(syspilot_core::LOW_BATTERY_HYSTERESIS_PCT)
            .min(99);
        return pct > recover_above;
    }
    matches!(
        p.capacity_level,
        Some(
            syspilot_core::PeripheralCapacityLevel::Normal
                | syspilot_core::PeripheralCapacityLevel::High
                | syspilot_core::PeripheralCapacityLevel::Full
        )
    )
}

pub(crate) fn update_low_battery_notifications(
    notified: &mut std::collections::BTreeSet<String>,
    peripherals: &[syspilot_core::PeripheralBattery],
) -> Vec<(String, String)> {
    let mut alerts = Vec::new();
    for p in peripherals {
        if !p.online {
            continue;
        }
        if syspilot_core::is_peripheral_low_battery(p) {
            if notified.insert(p.name.clone()) {
                let level = match (p.percentage, p.capacity_level) {
                    (Some(pct), _) => format!("{pct}%"),
                    (None, Some(lvl)) => lvl.as_label().to_string(),
                    (None, None) => "low".to_string(),
                };
                alerts.push((
                    format!("Low Peripheral Battery: {}", p.name),
                    format!("{} battery is at {} — charge soon.", p.name, level),
                ));
            }
        } else if is_peripheral_notification_recovered(p) {
            notified.remove(&p.name);
        }
    }
    alerts
}

pub(crate) async fn send_desktop_notification(
    conn: &zbus::Connection,
    summary: &str,
    body: &str,
) -> zbus::Result<()> {
    let hints: std::collections::HashMap<&str, zbus::zvariant::Value<'_>> =
        std::collections::HashMap::from([("urgency", zbus::zvariant::Value::U8(1))]);
    let actions: Vec<&str> = Vec::new();
    let _: (u32,) = conn
        .call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "Notify",
            &(
                "SysPilot",
                0u32,
                "battery-low",
                summary,
                body,
                actions,
                hints,
                8000i32,
            ),
        )
        .await?
        .body()
        .deserialize()?;
    Ok(())
}

async fn dispatch_low_battery_notifications(
    notify_conn: &mut Option<zbus::Connection>,
    notified: &mut std::collections::BTreeSet<String>,
    devices: &[syspilot_core::PeripheralBattery],
) {
    const NOTIFY_DBUS_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

    let alerts = update_low_battery_notifications(notified, devices);
    if alerts.is_empty() {
        return;
    }
    if notify_conn.is_none() {
        match tokio::time::timeout(NOTIFY_DBUS_TIMEOUT, zbus::Connection::session()).await {
            Ok(Ok(c)) => *notify_conn = Some(c),
            Ok(Err(err)) => {
                eprintln!("SysPilot: failed to connect session bus for notification: {err}");
                return;
            }
            Err(_) => {
                eprintln!("SysPilot: timed out connecting session bus for notification");
                return;
            }
        }
    }
    let mut reset_conn = false;
    if let Some(conn) = notify_conn.as_ref() {
        for (summary, body) in alerts {
            match tokio::time::timeout(
                NOTIFY_DBUS_TIMEOUT,
                send_desktop_notification(conn, &summary, &body),
            )
            .await
            {
                Ok(Ok(())) => {}
                Ok(Err(err)) => {
                    eprintln!("SysPilot: failed to send low-battery notification: {err}");
                    reset_conn = true;
                }
                Err(_) => {
                    eprintln!("SysPilot: timed out sending low-battery notification");
                    reset_conn = true;
                }
            }
        }
    }
    if reset_conn {
        *notify_conn = None;
    }
}

pub(crate) fn handle_manual_peripheral_refresh(
    last_manual: &mut Option<tokio::time::Instant>,
    now: tokio::time::Instant,
    pending: &mut Option<tokio::task::JoinHandle<PeripheralTaskResult>>,
    queued_tier2: &mut bool,
    tracker: &mut syspilot_core::PeripheralLinkTracker,
    refresh_fn: PeripheralRefreshFn,
) -> bool {
    if is_peripheral_refresh_debounced(*last_manual, now) {
        return false;
    }
    *last_manual = Some(now);
    trigger_tier2_peripheral_refresh(pending, queued_tier2, tracker, refresh_fn);
    true
}

pub(crate) fn build_tray_runtime() -> std::io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(TRAY_MAX_BLOCKING_THREADS)
        .thread_keep_alive(TRAY_BLOCKING_KEEP_ALIVE)
        .build()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    build_tray_runtime()?.block_on(async_main())
}

async fn async_main() -> Result<(), Box<dyn std::error::Error>> {
    if unsafe { libc::getuid() == 0 } {
        eprintln!("FATAL: SysPilot tray daemon must not be executed as root (UID 0).");
        std::process::exit(1);
    }

    if !syspilot_core::acquire_single_instance_lock(".tray.lock") {
        return Ok(());
    }

    let status_path = get_status_path();
    let mut gamemode_watcher = gamemode::GameModeWatcher::new();
    let sentinels_state = sentinels::collect_sentinels();
    let gamemode_active = gamemode_watcher.is_active().await;

    let mut state = build_initial_state(&status_path, sentinels_state.clone(), gamemode_active);
    state.snapshot.peripherals = syspilot_core::read_cached_or_sysfs_peripherals();

    let (exit_tx, exit_rx) = mpsc::channel(1);
    let (peripheral_refresh_tx, peripheral_refresh_rx) = mpsc::channel(4);
    let tray = SysPilotTray::new(
        state.snapshot.clone(),
        sentinels_state,
        None,
        gamemode_active,
        terminal::resolve_syspilot(),
        exit_tx,
    )
    .with_peripheral_refresh_tx(peripheral_refresh_tx);
    let handle = spawn_tray_service(tray).await?;

    let (fs_tx, fs_rx) = mpsc::channel(8);
    let watcher = StatusWatcher::new(status_path.clone(), fs_tx.clone());
    let triage_in_flight = Arc::new(AtomicBool::new(false));
    let trigger_triage: TriageTrigger = Arc::new(move |check_pkgs, gm, tx| {
        try_spawn_triage_with(
            &triage_in_flight,
            check_pkgs,
            gm,
            move |pkgs, gm_flag| async move {
                match syspilot_core::run_triage(pkgs, gm_flag).await {
                    Ok(_) => {
                        trim_heap();
                        let _ = tx.try_send(FsSignal::Dirty);
                    }
                    Err(err) => {
                        eprintln!("[syspilot-tray] background triage failed: {err}");
                        trim_heap();
                    }
                }
            },
        )
    });

    trigger_startup_triage(&trigger_triage, &mut state, &fs_tx);

    let mut rt = DaemonRuntime {
        gamemode_watcher,
        exit_rx,
        fs_tx,
        fs_rx,
        watcher,
        collect_sentinels: sentinels::collect_sentinels,
        trigger_triage,
        peripheral_refresh_rx,
        refresh_peripherals: syspilot_core::refresh_peripherals_cache,
    };

    run_daemon_loop(
        DaemonConfig::production(status_path),
        &handle,
        &mut state,
        &mut rt,
        shutdown_signal(),
    )
    .await;

    drop(rt);
    let _ = shutdown_tray_handle(&handle, Duration::from_secs(2)).await;
    Ok(())
}

pub(crate) fn build_initial_state(
    status_path: &Path,
    sentinels_state: sentinels::SentinelStatus,
    gamemode_active: bool,
) -> DaemonState {
    let (snapshot, last_error) = match read_system_snapshot(status_path) {
        Ok(snapshot) => (snapshot, None),
        Err(error) => {
            let error = bounded_error(error);
            let snap = SystemSnapshot {
                source_error: Some(error.clone()),
                ..Default::default()
            };
            (snap, Some(error))
        }
    };
    DaemonState {
        snapshot,
        last_error,
        sentinels_state,
        gamemode_active,
        pending_pkg_check: false,
    }
}

pub(crate) const PRODUCTION_PKG_RETRY_DELAYS: [Duration; 3] = [
    Duration::from_secs(5),
    Duration::from_secs(15),
    Duration::from_secs(30),
];

pub(crate) fn next_pkg_retry_delay_with(
    check_state: syspilot_core::UpdateCheckState,
    consecutive_failures: u32,
    retry_attempts: u32,
    delays: [Duration; 3],
) -> Option<Duration> {
    if check_state != syspilot_core::UpdateCheckState::Failed || retry_attempts >= 3 {
        return None;
    }
    match consecutive_failures.max(retry_attempts.saturating_add(1)) {
        1 => Some(delays[0]),
        2 => Some(delays[1]),
        3 => Some(delays[2]),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) fn next_pkg_retry_delay(
    check_state: syspilot_core::UpdateCheckState,
    consecutive_failures: u32,
    retry_attempts: u32,
) -> Option<Duration> {
    next_pkg_retry_delay_with(
        check_state,
        consecutive_failures,
        retry_attempts,
        PRODUCTION_PKG_RETRY_DELAYS,
    )
}

pub(crate) fn resolve_pkg_retry_deadline_with(
    now: tokio::time::Instant,
    existing: Option<tokio::time::Instant>,
    snapshot: &SystemSnapshot,
    gamemode_active: bool,
    retry_attempts: u32,
    delays: [Duration; 3],
) -> Option<tokio::time::Instant> {
    if gamemode_active {
        return None;
    }
    let delay = next_pkg_retry_delay_with(
        snapshot.updates_check_state,
        snapshot.updates_consecutive_failures,
        retry_attempts,
        delays,
    )?;
    Some(existing.unwrap_or_else(|| now + delay))
}

#[cfg(test)]
pub(crate) fn resolve_pkg_retry_deadline(
    now: tokio::time::Instant,
    existing: Option<tokio::time::Instant>,
    snapshot: &SystemSnapshot,
    gamemode_active: bool,
    retry_attempts: u32,
) -> Option<tokio::time::Instant> {
    resolve_pkg_retry_deadline_with(
        now,
        existing,
        snapshot,
        gamemode_active,
        retry_attempts,
        PRODUCTION_PKG_RETRY_DELAYS,
    )
}

pub(crate) fn trigger_startup_triage(
    trigger: &TriageTrigger,
    state: &mut DaemonState,
    fs_tx: &mpsc::Sender<FsSignal>,
) {
    state.pending_pkg_check = !trigger(true, state.gamemode_active, fs_tx.clone());
}

fn dir_identity(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(path).ok()?;
    meta.is_dir().then_some((meta.dev(), meta.ino()))
}

pub(crate) fn dispatch_notify_result(
    result: notify::Result<Event>,
    target: &Path,
    fs_tx: &mpsc::Sender<FsSignal>,
    fault_pending: &AtomicBool,
) {
    match result {
        Ok(event) if relevant(&event, target) => {
            let _ = fs_tx.try_send(FsSignal::Dirty);
        }
        Err(error) => {
            if let Err(send_err) = fs_tx.try_send(FsSignal::Fault(bounded_error(error))) {
                fault_pending.store(true, Ordering::Release);
                eprintln!("SysPilot: status watcher fault signal dropped: {send_err}");
            }
        }
        _ => {}
    }
}

fn build_watcher(
    target: PathBuf,
    fs_tx: mpsc::Sender<FsSignal>,
    fault_pending: Arc<AtomicBool>,
) -> Option<RecommendedWatcher> {
    RecommendedWatcher::new(
        move |result| dispatch_notify_result(result, &target, &fs_tx, &fault_pending),
        notify::Config::default().with_event_kinds(EventKindMask::CORE),
    )
    .map_err(|error| eprintln!("SysPilot: watcher unavailable; polling fallback active: {error}"))
    .ok()
}

pub(crate) struct StatusWatcher {
    watcher: Option<RecommendedWatcher>,
    parent: Option<PathBuf>,
    watching: bool,
    watched_dir_id: Option<(u64, u64)>,
    target: PathBuf,
    fs_tx: mpsc::Sender<FsSignal>,
    pub(crate) fault_pending: Arc<AtomicBool>,
}

impl StatusWatcher {
    pub(crate) fn new(target: PathBuf, fs_tx: mpsc::Sender<FsSignal>) -> Self {
        let mut sw = Self {
            watcher: None,
            parent: target.parent().map(Path::to_path_buf),
            watching: false,
            watched_dir_id: None,
            target,
            fs_tx,
            fault_pending: Arc::new(AtomicBool::new(false)),
        };
        sw.ensure_watching();
        sw
    }

    #[cfg(test)]
    pub(crate) fn is_watching(&self) -> bool {
        self.watching
    }

    pub(crate) fn ensure_watching(&mut self) -> bool {
        if self.fault_pending.swap(false, Ordering::AcqRel) {
            self.handle_fault("queued watcher fault after channel saturation");
        }
        let current_dir_id = self.parent.as_deref().and_then(dir_identity);
        if self.watching {
            if current_dir_id.is_some() && current_dir_id == self.watched_dir_id {
                return true;
            }
            self.handle_fault("watched parent directory missing or replaced");
        }
        let Some(parent) = self.parent.as_deref() else {
            return false;
        };
        let Some(dir_id) = current_dir_id else {
            return false;
        };
        if self.watcher.is_none() {
            self.watcher = build_watcher(
                self.target.clone(),
                self.fs_tx.clone(),
                Arc::clone(&self.fault_pending),
            );
        }
        let Some(watcher) = self.watcher.as_mut() else {
            return false;
        };
        if watcher.watch(parent, RecursiveMode::NonRecursive).is_ok() {
            self.watching = true;
            self.watched_dir_id = Some(dir_id);
        } else {
            self.watcher = None;
            self.watched_dir_id = None;
        }
        self.watching
    }

    pub(crate) fn handle_fault(&mut self, error: &str) {
        if self.watching {
            if let (Some(watcher), Some(parent)) = (self.watcher.as_mut(), self.parent.as_deref()) {
                let _ = watcher.unwatch(parent);
            }
            self.watching = false;
        }
        self.watched_dir_id = None;
        self.watcher = None;
        eprintln!("SysPilot: filesystem watcher error: {error}");
    }
}

pub(crate) fn drain_fs_signals(fs_rx: &mut mpsc::Receiver<FsSignal>) -> Option<String> {
    let mut fault = None;
    while let Ok(sig) = fs_rx.try_recv() {
        if let FsSignal::Fault(err) = sig {
            fault = Some(err);
        }
    }
    fault
}

pub(crate) fn evaluate_sentinel_transition(
    prev: &sentinels::SentinelStatus,
    next: &sentinels::SentinelStatus,
) -> (bool, bool) {
    let changed = next != prev;
    let pacman_unlocked = prev.pacman_locked && !next.pacman_locked;
    let pacman_db_changed = next.pacman_db_mtime != prev.pacman_db_mtime;
    let summary_changed = next.summary_mtime != prev.summary_mtime;
    (
        changed,
        pacman_unlocked || pacman_db_changed || summary_changed,
    )
}

pub(crate) async fn shutdown_tray_handle(
    handle: &Handle<SysPilotTray>,
    timeout_dur: Duration,
) -> bool {
    if tokio::time::timeout(timeout_dur, handle.shutdown())
        .await
        .is_err()
    {
        eprintln!(
            "SysPilot: handle shutdown timed out after {}s (D-Bus teardown race); exiting",
            timeout_dur.as_secs()
        );
        return false;
    }
    true
}

pub(crate) fn make_interval(period: Duration) -> tokio::time::Interval {
    let mut interval = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    interval
}

pub(crate) type TriageTrigger =
    Arc<dyn Fn(bool, bool, mpsc::Sender<FsSignal>) -> bool + Send + Sync>;

pub(crate) struct DaemonConfig {
    pub status_path: PathBuf,
    pub poll_interval: Duration,
    pub gamemode_interval: Duration,
    pub sentinels_interval: Duration,
    pub updater_interval: Duration,
    pub triage_interval: Duration,
    pub fs_debounce: Duration,
    pub peripheral_tier1_interval: Duration,
    pub peripheral_tier2_interval: Duration,
    pub peripheral_tier2_adaptive: bool,
    pub initial_peripheral_probe: bool,
    pub pkg_retry_delays: [Duration; 3],
}

impl DaemonConfig {
    pub(crate) fn production(status_path: PathBuf) -> Self {
        Self {
            status_path,
            poll_interval: Duration::from_secs(30),
            gamemode_interval: Duration::from_secs(3),
            sentinels_interval: Duration::from_secs(10),
            updater_interval: Duration::from_secs(3600),
            triage_interval: Duration::from_secs(900),
            fs_debounce: Duration::from_millis(100),
            peripheral_tier1_interval: PERIPHERAL_TIER1_INTERVAL,
            peripheral_tier2_interval: PERIPHERAL_TIER2_NORMAL_INTERVAL,
            peripheral_tier2_adaptive: true,
            initial_peripheral_probe: true,
            pkg_retry_delays: PRODUCTION_PKG_RETRY_DELAYS,
        }
    }
}

pub(crate) struct DaemonState {
    pub snapshot: SystemSnapshot,
    pub last_error: Option<String>,
    pub sentinels_state: sentinels::SentinelStatus,
    pub gamemode_active: bool,
    pub pending_pkg_check: bool,
}

pub(crate) struct DaemonRuntime {
    pub gamemode_watcher: gamemode::GameModeWatcher,
    pub exit_rx: mpsc::Receiver<()>,
    pub fs_tx: mpsc::Sender<FsSignal>,
    pub fs_rx: mpsc::Receiver<FsSignal>,
    pub watcher: StatusWatcher,
    pub collect_sentinels: fn() -> sentinels::SentinelStatus,
    pub trigger_triage: TriageTrigger,
    pub peripheral_refresh_rx: mpsc::Receiver<()>,
    pub refresh_peripherals: PeripheralRefreshFn,
}

pub(crate) async fn run_daemon_loop(
    config: DaemonConfig,
    handle: &Handle<SysPilotTray>,
    state: &mut DaemonState,
    rt: &mut DaemonRuntime,
    shutdown: impl Future<Output = ()>,
) {
    let mut poll = make_interval(config.poll_interval);
    let mut gamemode_timer = make_interval(config.gamemode_interval);
    let mut sentinels_timer = make_interval(config.sentinels_interval);
    let mut updater_timer = make_interval(config.updater_interval);
    let mut triage_timer = make_interval(config.triage_interval);
    let mut peripheral_tier1_timer = make_interval(config.peripheral_tier1_interval);
    let mut current_tier2_interval = config.peripheral_tier2_interval;
    let mut peripheral_tier2_timer = make_interval(current_tier2_interval);
    let mut pending_sentinels: Option<tokio::task::JoinHandle<sentinels::SentinelStatus>> = None;
    let mut pending_peripherals: Option<tokio::task::JoinHandle<PeripheralTaskResult>> = None;
    let mut peripheral_tracker = syspilot_core::PeripheralLinkTracker::default();
    let mut queued_tier2_refresh = false;
    let mut last_manual_peripheral_refresh: Option<tokio::time::Instant> = None;
    let mut notified_low_peripherals = std::collections::BTreeSet::new();
    let mut notify_conn: Option<zbus::Connection> = None;
    let mut pkg_retry_deadline: Option<tokio::time::Instant> = None;
    let mut pkg_retry_attempts: u32 = 0;

    if config.initial_peripheral_probe {
        let _ = spawn_peripheral_refresh_task(
            &mut pending_peripherals,
            &mut peripheral_tracker,
            syspilot_core::PeripheralRefreshMode::Full,
            rt.refresh_peripherals,
        );
    }

    tokio::pin!(shutdown);

    loop {
        tokio::select! {
            _ = &mut shutdown => {
                eprintln!("SysPilot: shutdown signal received, terminating tray loop");
                break;
            }
            _ = rt.exit_rx.recv() => {
                eprintln!("SysPilot: user exit requested via tray menu");
                break;
            }
            _ = triage_timer.tick() => {
                let _ = (rt.trigger_triage)(false, state.gamemode_active, rt.fs_tx.clone());
            }
            Some(signal) = rt.fs_rx.recv() => match signal {
                FsSignal::Dirty => {
                    tokio::time::sleep(config.fs_debounce).await;
                    if let Some(err) = drain_fs_signals(&mut rt.fs_rx) {
                        rt.watcher.handle_fault(&err);
                    }
                    if !refresh(
                        handle,
                        &config.status_path,
                        &mut state.snapshot,
                        &mut state.last_error,
                    ).await {
                        eprintln!("SysPilot: handle closed during status refresh; exiting");
                        break;
                    }
                    if state.snapshot.updates_check_state != syspilot_core::UpdateCheckState::Failed
                    {
                        pkg_retry_attempts = 0;
                    }
                    if state.pending_pkg_check
                        && !state.gamemode_active
                        && (rt.trigger_triage)(true, false, rt.fs_tx.clone())
                    {
                        state.pending_pkg_check = false;
                        pkg_retry_deadline = None;
                    } else {
                        pkg_retry_deadline = resolve_pkg_retry_deadline_with(
                            tokio::time::Instant::now(),
                            pkg_retry_deadline,
                            &state.snapshot,
                            state.gamemode_active,
                            pkg_retry_attempts,
                            config.pkg_retry_delays,
                        );
                    }
                }
                FsSignal::Fault(error) => {
                    rt.watcher.handle_fault(&error);
                    if !refresh(
                        handle,
                        &config.status_path,
                        &mut state.snapshot,
                        &mut state.last_error,
                    ).await {
                        eprintln!("SysPilot: handle closed during fault recovery refresh; exiting");
                        break;
                    }
                }
            },
            _ = poll.tick() => {
                rt.watcher.ensure_watching();
                if !refresh(
                    handle,
                    &config.status_path,
                    &mut state.snapshot,
                    &mut state.last_error,
                ).await {
                    eprintln!("SysPilot: handle closed during periodic poll; exiting");
                    break;
                }
            }
            _ = gamemode_timer.tick() => {
                let active = rt.gamemode_watcher.is_active().await;
                if active != state.gamemode_active {
                    let was_active = state.gamemode_active;
                    state.gamemode_active = active;
                    if handle
                        .update(move |tray| tray.gamemode_active = active)
                        .await
                        .is_none()
                    {
                        eprintln!("SysPilot: handle closed during gamemode update; exiting");
                        break;
                    }
                    if was_active && !active {
                        let check_pkgs = state.pending_pkg_check;
                        if (rt.trigger_triage)(check_pkgs, false, rt.fs_tx.clone()) && check_pkgs {
                            state.pending_pkg_check = false;
                        }
                    }
                }
            }
            _ = sentinels_timer.tick() => {
                if pending_sentinels.is_none() {
                    let collect = rt.collect_sentinels;
                    pending_sentinels = Some(tokio::task::spawn_blocking(collect));
                }
            }
            Some(sentinel_res) = async {
                match pending_sentinels.as_mut() {
                    Some(handle) => Some(handle.await),
                    None => std::future::pending().await,
                }
            } => {
                pending_sentinels = None;
                let Ok(current_sentinels) = sentinel_res else {
                    continue;
                };
                let (changed, needs_pkg_triage) =
                    evaluate_sentinel_transition(&state.sentinels_state, &current_sentinels);
                if changed {
                    state.sentinels_state = current_sentinels.clone();
                    if handle
                        .update(move |tray| tray.sentinels = current_sentinels)
                        .await
                        .is_none()
                    {
                        eprintln!("SysPilot: handle closed during sentinels update; exiting");
                        break;
                    }
                }
                if needs_pkg_triage || (state.pending_pkg_check && !state.gamemode_active) {
                    state.pending_pkg_check =
                        !(rt.trigger_triage)(true, state.gamemode_active, rt.fs_tx.clone());
                }
            }
            _ = async {
                if let Some(deadline) = pkg_retry_deadline {
                    tokio::time::sleep_until(deadline).await;
                }
            }, if pkg_retry_deadline.is_some() && !state.gamemode_active => {
                pkg_retry_deadline = None;
                pkg_retry_attempts = pkg_retry_attempts.saturating_add(1);
                state.pending_pkg_check =
                    !(rt.trigger_triage)(true, state.gamemode_active, rt.fs_tx.clone());
            }
            _ = updater_timer.tick() => {
                pkg_retry_deadline = None;
                pkg_retry_attempts = 0;
                state.pending_pkg_check =
                    !(rt.trigger_triage)(true, state.gamemode_active, rt.fs_tx.clone());
            }
            _ = peripheral_tier1_timer.tick() => {
                let _ = spawn_peripheral_refresh_task(
                    &mut pending_peripherals,
                    &mut peripheral_tracker,
                    syspilot_core::PeripheralRefreshMode::Tier1Link,
                    rt.refresh_peripherals,
                );
            }
            _ = peripheral_tier2_timer.tick() => {
                trigger_tier2_peripheral_refresh(
                    &mut pending_peripherals,
                    &mut queued_tier2_refresh,
                    &mut peripheral_tracker,
                    rt.refresh_peripherals,
                );
            }
            Some(()) = rt.peripheral_refresh_rx.recv() => {
                let _ = handle_manual_peripheral_refresh(
                    &mut last_manual_peripheral_refresh,
                    tokio::time::Instant::now(),
                    &mut pending_peripherals,
                    &mut queued_tier2_refresh,
                    &mut peripheral_tracker,
                    rt.refresh_peripherals,
                );
            }
            Some(periph_res) = async {
                match pending_peripherals.as_mut() {
                    Some(h) => Some(h.await),
                    None => std::future::pending().await,
                }
            } => {
                pending_peripherals = None;
                if let Ok((res, updated_tracker)) = periph_res {
                    peripheral_tracker = updated_tracker;
                    if let Some(desired_tier2) = next_adaptive_tier2_interval(
                        config.peripheral_tier2_adaptive,
                        current_tier2_interval,
                        &res.devices,
                    ) {
                        current_tier2_interval = desired_tier2;
                        peripheral_tier2_timer = make_interval(desired_tier2);
                    } else if should_reset_tier2_timer(res.escalated_full) {
                        peripheral_tier2_timer = make_interval(current_tier2_interval);
                    }
                    dispatch_low_battery_notifications(
                        &mut notify_conn,
                        &mut notified_low_peripherals,
                        &res.devices,
                    )
                    .await;
                    if state.snapshot.peripherals != res.devices {
                        state.snapshot.peripherals = res.devices.clone();
                        if handle
                            .update(move |tray| tray.snapshot.peripherals = res.devices)
                            .await
                            .is_none()
                        {
                            eprintln!("SysPilot: handle closed during peripheral update; exiting");
                            break;
                        }
                    }
                    trim_heap();
                }
                if std::mem::take(&mut queued_tier2_refresh) {
                    let _ = spawn_peripheral_refresh_task(
                        &mut pending_peripherals,
                        &mut peripheral_tracker,
                        syspilot_core::PeripheralRefreshMode::Full,
                        rt.refresh_peripherals,
                    );
                }
            }
        }

        if handle.is_closed() {
            eprintln!("SysPilot: tray handle closed; exiting event loop");
            break;
        }
    }
}
