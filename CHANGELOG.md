# Changelog

All notable changes to the **SysPilot** project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [2.1.26] - 2026-12-31

### Fixed
- **Backward-Compatible `.pacnew` Path Enrichment (`syspilot-core`):** In `build_dashboard_anomalies()`, enrich generic `pacnew` / `*PACNEW*` remediations (`CONF_PACNEW_UNMERGED`) whose `summary` does not yet include `.pacnew` (ASCII case-insensitive) with the first local path from `snapshot.pacnew_files` (plus `(+N)` when multiple exist), preserving `PATCH-069` summaries without duplication.

### Changed
- **OPSEC & Dev Tooling:** Sanitized maintainer metadata in `packaging/PKGBUILD`, anonymized the GPU UUID in `host_endeavouros_maxwell.json` and a test comment in `tests.rs`, and switched `dev-tools/verify-rust.sh --cov-diff` package resolution to `cargo metadata`.

## [2.1.25] - 2026-12-24

### Fixed
- **Canonical LCARS Alert Banner (`syspilot-gui`):** Replaced the legacy `1px` wireframe box inside `AlertBannerPattern` in LCARS mode with canonical `LcarsTelemetryRow` (`height: 24px`, `#00000000` background, `border-width: 0px`, uppercase Antonio text via `.to-uppercase()`, aligned with `POD 00..03` `200px`/`4px`/`80px` columns). Classic skin retains its isolated `36px` banner.
- **Tab 0 Auto-Resize for Attention Banners (`syspilot-gui`):** Included `has_attention` (`+32px` LCARS / `+44px` Classic) in `compute_tab0_window_height()` and `compute_tab_window_size()`, plus `attention.message` length in `tab0_max_detail_chars` (auto-width up to `1040px`), preventing vertical clipping of `POD 03` (`ORPHAN PACKAGES`, `STANDALONE TOOLS`).
- **Regression Guards (`syspilot-gui`):** Added a static LCARS canon check (`LcarsTelemetryRow` reuse and `border-width: 0px` in LCARS) and headless pixel assertions verifying no `1px` amber border on the mid track and an unclipped bottom `POD 03` row at `652px`.

## [2.1.24] - 2026-12-24

### Fixed
- **Dual-Skin Alert Explanation Parity (`syspilot-gui`, `syspilot-core`):** Added the `has_attention` / `RED ALERT` banner to the default LCARS skin by reusing `AlertBannerPattern` across both LCARS and Classic skins, exposing `accent_color` (`Theme.status-red` for `RED ALERT`, amber for `ATTENTION`) and vertically centering its `22px` badge pill while maintaining `0px` footprint and `0` layout spacing when nominal.
- **Exception Telemetry (`POD 00`) Failed-Service Visibility (`syspilot-core`):** Surfaced `"Failed systemd system services:"` (`FAILED SERVICES` / `ALERT`) and `"Failed user units:"` (`FAILED USER UNITS` / `WARN`) from `status_reasons` inside `build_dashboard_anomalies()`, ensuring failed systemd units remain visible even when `sys-health` `summary.json` reports `ALL_CLEAR` (`errors: 0`).
- **Regression Tests (`syspilot-core`, `syspilot-gui`):** Added `0 / 1 / N` unit tests for failed-service `status_reasons` parsing and dual-skin headless pixel tests verifying red pill rendering on `RED ALERT` and `0` alert pixels on `ALL_CLEAR`.

## [2.1.23] - 2026-12-19

### Added
- **Xorg 26 ABI / SDDM Wayland-Only Pre-Reboot Safety Probe (`syspilot-core`, `copilot/`):** Added `check_reboot_safety_at()` checks and Copilot playbook/quirk guidance detecting SDDM `DisplayServer=x11` (or default/unset) on Wayland-only systems facing legacy NVIDIA Xorg Video Driver ABI mismatches, using full `sddm.conf(5)` precedence (`/usr/lib/sddm/sddm.conf.d/*.conf` -> `/etc/sddm.conf.d/*.conf` -> `/etc/sddm.conf`).

### Changed & Performance
- **GUI Telemetry Offload & Modularization (`syspilot-gui`):** Offloaded Tab 2 telemetry onto background workers with channel-based updates, extracted callback wiring, `apply_row`, `Cow` labels, and `RowTone::rgb`, and trimmed `tokio` features to `rt` and `time`.
- **ALPM DB Prefilter & Reusable AI Telemetry Builder (`syspilot-core`):** Prefiltered local ALPM database scans and consolidated reusable AI telemetry snapshot generation.
- **Tray Tooltip Formatting (`syspilot-tray`):** Formatted tooltip output using `write!` with a bulleted peripherals list.

### Tooling & CI
- **Faster & Safer Rust Verification (`dev-tools/`):** Sped up `syspilot-core` unit tests, added `--cov-diff`, `--mutants-only`, `cargo test` timeouts, `-p`/`--pkg` scoping, workspace-stamped target cleanup, cross-root `SYSPILOT_PROJECT_ROOT` fail-closed guards, isolated `CARGO_TARGET_DIR` in `test-cli.sh`, `shellcheck -S warning` alignment, and the `udev` `60->65` migration notice in `build-and-install.sh`.

## [2.1.22] - 2026-12-17

### Added & Fixed / Wired Razer USB Mode, `razermouse` Sysfs & Mixed-Mode Deduplication (`BP-NEON-20261217-SYSPILOT-WIRED-RAZER-IMPL`)
- **Expanded Control-Interface PID Topology & `udev` `uaccess` (`crates/syspilot-core/src/peripheral_power.rs`, `packaging/65-razer-hyperspeed-uaccess.rules`):** Replaced bare `0x0290` allowlisting with `RazerPidSpec` (`SUPPORTED_RAZER_PID_SPECS`) covering `0x0290` (DeathStalker V2 Pro dongle), `0x0292` (DeathStalker V2 Pro Wired), `0x00B7` (DeathAdder V3 Pro wireless), and `0x00B6` (DeathAdder V3 Pro Wired), and expanded `ENV{ID_USB_MODEL_ID}=="0290|0292|00b6|00b7"` on `SUBSYSTEM=="hidraw"`, `ENV{ID_USB_INTERFACE_NUM}=="02"`, `TAG+="uaccess"`.
- **Wired Probe Path, Unified OpenRazer `razerkbd`/`razermouse` & `tx 0x1f` Fallback (`crates/syspilot-core/src/peripheral_power.rs`):** Generalized `read_openrazer_device_at()` across `razerkbd` and `razermouse` (`charge_level`, `charge_status`, `device_type`, `poll_rate`, `firmware_version`, and `dpi` `"%u:%u"` via `parse_openrazer_dpi()`), skipped DualLink `0x00/0xBF` and `0x00/0xC5` on wired nodes, enriched missing attributes over legacy `tx 0x1f`, used `spec.kind` as single source of truth on `tx 0x1f` fallback (fixing wired keyboard -> `Mouse` misclassification), and supported OpenRazer sysfs fallback when control `hidraw` nodes are absent or return `EACCES`.
- **Cross-Node Sibling Deduplication & Wireless LKG Sync (`crates/syspilot-core/src/peripheral_power.rs`):** Added `deduplicate_wired_wireless_ghosts()` to suppress mixed-mode `online: false` wireless ghosts matching an active wired sibling (regardless of OpenRazer ` (Wired)` naming suffixes, while preserving unrelated dongles), and `sync_wireless_sibling_lkg()` to keep both wired and paired wireless LKG entries (`1532:<sib>:pid<sib>` and `1532:*:pid<sib>`) up to date across cable unplugs.
- **`Tier1Link` (`60s`) Wired & Dongle Topology-Edge Escalation (`crates/syspilot-core/src/peripheral_power.rs`):** Extended `PeripheralLinkTracker` with `wired_pids` and `discover_openrazer_wired_pids_at()`, avoiding OpenRazer `charge_level`/`charge_status` polling on steady wired nodes in `Tier1Link` while escalating cleanly on wired plug/unplug, dongle unplug while a wired device stays connected (`prev_dongle_removed`), and OpenRazer-only wired transitions.

## [2.1.21] - 2026-12-16

### Fixed & Hardened / Peripheral Wake Detection & DualLink Polling (`BP-NEON-20261216-PERIPH-WAKE-02`)
- **Passive `0x00/0xBF` Link Edge Escalation (`crates/syspilot-core/src/peripheral_power.rs`, `crates/syspilot-tray/src/main.rs`):** Replaced passive `60s` Tier 1-only ticks with `PeripheralRefreshMode::Tier1Link` (`PeripheralRefreshMode::{Tier1, Tier1Link, Full}` + `PeripheralRefreshResult { devices, escalated_full }`), running a fast dongle-NVRAM `0x00/0xBF` check under a single non-blocking `flock` and escalating directly into a `Full` probe (without double `0xBF` queries) whenever any paired peripheral connects/wakes or disconnects (`<= 60s` wake recovery instead of up to `10 min`).
- **In-Memory Link Tracker, Exponential Backoff & Transactional Multi-Dongle Commit (`crates/syspilot-core/src/peripheral_power.rs`):** Added `PeripheralLinkTracker` (`SlotLinkState`) in `syspilot-tray` without altering `peripheral-battery.json` schema v1, featuring exponential tick backoff (`60s -> 120s -> 240s -> 600s`) on persistent `0xBF connected == true` vs `online == false` mismatches, hotplug pruning of unplugged dongles, multi-dongle ordering and legacy `0x05` sibling retention, and atomic `working_tracker` commits (rolling back partial multi-dongle mutations on transport errors).
- **Eliminated `razerkbd/device_serial` (`tx=0xFF`) Polling & Gated `razerkbd` Reads (`crates/syspilot-core/src/peripheral_power.rs`):** Gated `read_openrazer_keyboard_at()` behind `0x00/0xBF` `primary_connected == true`, removed `device_serial` reads (eliminating kernel `tx=0xFF` errors), and canonicalized `razer_lkg` keys to `{vid:04x}:{pid:04x}:pid{pid:04x}` (preserving/migrating legacy `tx9f` serials and updating LKG unconditionally when `charge_level > 0`).
- **Non-Flip Retention, 1-Miss Transient Protection & `613s` Non-Harmonic `Full` Cadence (`crates/syspilot-core/src/peripheral_power.rs`, `crates/syspilot-tray/src/main.rs`):** Retained cached `tier2_devices` across `flock` contention and non-`0x05` `0x00/0xBF` errors (removing `mark_retained_devices_offline()`), added 1-miss retention (`find_retained_online_device`) on transient slave `0x82`/`0x80` failures while keeping `reject_zero_unplugged` immediate-offline, and moved `PERIPHERAL_TIER2_NORMAL_INTERVAL` to `613s` (reset on `Tier1Link -> Full` escalations) to break `600s` harmonic phase-lock with `openrazer-daemon`.

## [2.1.20] - 2026-12-16

### Changed / Dependency Maintenance (`ISSUE-20261216T085010969869-ED9B`)
- **Serde & Serde JSON Updates (`Cargo.toml`, `Cargo.lock`):** Bumped `serde` (`1.0.229 -> 1.0.230`, updating `serde_core` and `serde_derive`) and `serde_json` (`1.0.154 -> 1.0.157`, addressing `RUSTSEC-2026-0649`) across `syspilot-core`, `syspilot-tray`, and `syspilot-cli`.

### Fixed & Hardened / Rust Verification, Mutation Testing & D-Bus Harness (`PATCH-059`, `PATCH-060`)
- **Two-Stage Fail-Fast Mutation Testing & Cache Hygiene (`dev-tools/verify-rust.sh`):** Added out-of-tree `/var/tmp` `cargo-mutants` isolation with `EXIT`/`INT`/`TERM` cleanup traps, a two-stage fail-fast `syspilot-tray` shim (fast unit tests `--skip dbus_test::` before `dbus_test::`), `.syspilot-mutants-dirty` + `cargo clean -p` protection against stale mutated `target/debug/build` binaries, and `--mutants-filter <regex>` (`SYSPILOT_MUTANTS_FILTER`) for targeted mutation runs.
- **Dual-Skin GUI Smoke & Footprint Structural Fallback (`dev-tools/smoke-gui.sh`, `dev-tools/bench-footprint.sh`):** Added advisory `flock` serialization and bounded retry strictly for transient `winit-femtovg` `EGL_BAD_ALLOC` (`[3003] out of memory`) failures, plus `NO_RELEASE(STRUCTURAL_PASS)` fallback when inspecting debug binaries.
- **Hermetic D-Bus Test Resilience (`crates/syspilot-tray/src/dbus_test.rs`, `dev-tools/test-cli.sh`):** Cut `dbus_test::` baseline runtime from `6.52s` to `1.58s`, added a `15s` parent process-group watchdog (`SIGKILL` on hang), moved `MockGameMode` onto `.internal_executor(false)` ticked by `tokio::spawn`, and expanded `dev-tools/test-cli.sh` (`23/23` tests).

## [2.1.19] - 2026-12-13

### Added / Read-Only Peripheral Mode & Topology Telemetry (`BP-NEON-20261213-SYSPILOT-PERIPHERAL-TELEMETRY`)
- **Read-Only Razer HID Mode & Firmware Probes (`crates/syspilot-core/src/peripheral_power.rs`):** Added strictly read-only (`cmd_id >= 0x80`) `GET_POLLING_RATE` (`0x01, 0x00, 0x85`, `1000 / val` for divisors `1, 2, 3, 4, 5, 8, 10`), `GET_DPI_XY` (`0x07, 0x04, 0x85` with `RAZER_VARSTORE = 0x01`, big-endian `[9..11]` / `[11..13]`, queried only for awake `Mouse` slots when `0x00/0xBF` reports `status == 1`), and `GET_FIRMWARE` (`0x02, 0x00, 0x81`, `v<major>.<minor>`, filtering zeroed `v0.00`), plus OpenRazer `sysfs` `poll_rate` / `firmware_version` reading and master-`tx` enrichment when `poll_rate` is absent.
- **Backward-Compatible Schema & Topology (`crates/syspilot-core/src/peripheral_power.rs`):** Extended `PeripheralBattery` (`#[serde(default)]`) and `PeripheralStateKey` with `polling_hz`, `dpi_xy`, `firmware_version`, `shared_dongle`, and `dongle_pid`.
- **Tray Hover Tooltip Formatting (`crates/syspilot-core/src/peripheral_power.rs`, `crates/syspilot-tray/src/tray.rs`):** Updated `format_peripheral_entry()` to render online mode telemetry cleanly (e.g. `Razer DeathAdder V3 Pro 98% (500Hz · 800 DPI)`, `Razer DeathStalker V2 Pro 61% (1000Hz)`), omitting unavailable fields and offline telemetry.

### Added / Razer HyperSpeed DualLink Discovery, PID Resolution & Sleep Guardrail (`BP-NEON-20261213-DUALLINK-CORE`)
- **DualLink Discovery & Dynamic `tx_id` Routing (`crates/syspilot-core/src/peripheral_power.rs`):** Added `0x00/0xBF` (`parse_razer_duallink_status`) and `0x00/0xC5` (`parse_razer_duallink_primary`) queries with per-command sequence wrapping (`next_duallink_tx`: `slot + 0x80` master `0x80..0x9E`, `slot` slave `0x00..0x1E`), falling back cleanly to legacy `RAZER_SLOTS` when `0x00/0xBF` is unsupported.
- **Sleep Guardrail (`crates/syspilot-core/src/peripheral_power.rs`):** When `0x00/0xBF` reports `status == 0` (`connected == false`), slave RF queries are skipped completely and the device is emitted as `online: false` using LKG (`pid{:04x}` with legacy `tx9f`/`tx1f` migration) or `percentage: None`; connected secondary devices returning `0%` while not charging are also classified offline.
- **PID-to-Name Resolution (`crates/syspilot-core/src/peripheral_power.rs`):** Added `resolve_razer_pid_name_at()` with built-in Razer HyperSpeed PIDs (`0x00B6`/`0x00B7` DeathAdder V3 Pro, `0x0290`–`0x0292` DeathStalker V2 Pro), bounded `/usr/share/{hwdata,misc}/usb.ids` lookup, and `Razer Device (0xXXXX)` fallback.

## [2.1.18] - 2026-12-13

### Fixed / OpenRazer Sleep `charge_level == 0` Cross-Check & Hermetic GUI Test Isolation (`BP-NEON-20261213-OPENRAZER-ZERO`)
- **OpenRazer `charge_level == 0` Sleep False Low-Battery (`crates/syspilot-core/src/peripheral_power.rs`):** `read_openrazer_keyboard_with_serial_at()` now skips `charge_level == 0` entries so `lkg_map` is preserved and `probe_razer_dongle_with_transport_at()` cross-checks `tx 0x9f` `GET_SERIAL` (`0x00/0x82`) over the locked `hidraw` transport. Sleeping keyboards (`status != 0x02`) emit LKG `online: false` with `charging: None` instead of false `0% online`, true `0% online` is emitted only when `0x9f` responds `0x02` with battery `0x00`, and `charge_level > 0` continues skipping `0x9f` `hidraw` traffic.
- **Hermetic GUI Test Isolation (`crates/syspilot-gui/src/main.rs`):** Replaced the per-test `TEST_SKIP_LIVE_PERIPHERALS` guard with `#[cfg(test)]` isolation in `attach_gui_peripherals()`, ensuring all GUI tests calling `evaluate_watcher_reload` / `load_and_apply_snapshot` are isolated from live `$XDG_RUNTIME_DIR/syspilot/peripheral-battery.json`.
- **Udev Documentation (`packaging/65-razer-hyperspeed-uaccess.rules`):** Documented that interface `02` is both the raw mouse HID and Razer feature-report command surface.

## [2.1.17] - 2026-12-13

### Added & Improved / Peripheral `capacity_level`, Device Low-Battery Threshold, `Option<bool>` Charging & Tray Notifications (`BP-NEON-20261213-SYSPILOT-F5F6F8`)
- **Tier 1 `sysfs` `capacity_level` Fallback (`crates/syspilot-core/src/peripheral_power.rs` — F5):** Added `PeripheralCapacityLevel` (`Critical`, `Low`, `Normal`, `High`, `Full`) so devices exposing only `capacity_level` without numeric `capacity` stay `online: true`, flag `Low`/`Critical` in `is_peripheral_low_battery()` and `is_peripheral_tight_polling_needed()`, and render level labels in [view.rs](crates/syspilot-core/src/view.rs) and tray tooltips.
- **Device Low-Battery Threshold, `"Full"` Label & Idle Timer Probe (`crates/syspilot-core/src/peripheral_power.rs` — F6):** Added read-only Razer `07/82` (`parse_razer_low_battery_threshold`, ignoring `0x00`/`0xff` sentinels and values `> 50%`) and `07/83` (`parse_razer_idle_timer`) probes; `effective_low_battery_threshold_pct()` honours device thresholds (e.g. `0x55` / `33%` on `tx 0x1f`) alongside `10%` floor; raw `255` displays `"Full"` instead of `"100%"`.
- **One-Shot Low-Battery Desktop Notifications (`crates/syspilot-tray/src/main.rs` — F6):** Added `zbus` `org.freedesktop.Notifications.Notify` dispatch with a `3 s` D-Bus timeout, reconnect-on-error, and `LOW_BATTERY_HYSTERESIS_PCT` (`5%`) deadband (`update_low_battery_notifications()`), verified via isolated `MockNotifications` D-Bus test.
- **Unknown Charging Preservation (`crates/syspilot-core/src/peripheral_power.rs` — F8):** Changed `PeripheralBattery::charging` from `bool` to `Option<bool>` (`#[serde(default)]`, backward-compatible with v2.1.16 cache JSON) across Tier 1 `sysfs`, OpenRazer `sysfs`, Razer `hidraw`, and offline LKG entries.
- **Hermetic GUI Test Isolation (`crates/syspilot-gui/src/main.rs`):** Added `#[cfg(test)] TEST_SKIP_LIVE_PERIPHERALS` RAII guard in `test_headless_watcher_preserves_state_on_transient_read_error` so live `$XDG_RUNTIME_DIR/syspilot/peripheral-battery.json` never leaks into unit tests.

## [2.1.16] - 2026-12-13

### Fixed & Hardened / Peripheral Battery Efficiency, OpenRazer Sysfs & Zero Silent Failures (`BP-NEON-20261213-SYSPILOT-PERIPH-F1F3F4`)
- **State-Delta Cache Writes (`crates/syspilot-core/src/peripheral_power.rs` — F1):** `refresh_peripherals_state_at()` now compares `schema_version`, `devices`, and `razer_lkg` (ignoring `updated_epoch` and `last_seen_epoch`) and skips `write_peripheral_cache_atomic()` when state is unchanged, eliminating redundant 60 s `fsync`s, GUI full-snapshot reloads, and tray D-Bus updates.
- **OpenRazer `sysfs` Preference for Keyboard Slot (`tx 0x9f` — F3):** Added `read_openrazer_keyboard_at()` scanning `/sys/bus/hid/drivers/razerkbd/0003:<VID>:<PID>.*` (`charge_level`, `charge_status`, `device_type`, `device_serial`) with UTF-8-safe prefix matching and cross-slot serial deduplication (`KeyboardSlotMode`), avoiding `hidraw` contention with `openrazer-daemon` while keeping raw `hidraw` for uncovered slots (`tx 0x1f` mouse).
- **Zero Silent Failures (`crates/syspilot-core/src/peripheral_power.rs` — F4):** Added `eprintln!` diagnostics on runtime-dir, `flock`, `open_hidraw_char_device`, and cache-write errors; `hidraw` open errors now emit LKG entries offline, and lock/runtime-dir failures mark retained `tier2_devices` offline/stale (`online: false, charging: false`).

## [2.1.15] - 2026-12-13

### Added / Universal Wireless Peripheral Battery Monitoring (`BP-NEON-20261213-PERIPHERAL-BATT-IMPL-R2`)
- **Tier 1 Universal `sysfs` & Tier 2 Isolated Razer HyperSpeed Fallback (`crates/syspilot-core/src/peripheral_power.rs`):**
  - Added `read_sysfs_peripherals_at()` scanning `<root>/sys/class/power_supply/*` (`scope == "Device"`, excluding system batteries `BAT0`/`AC`), parsing `capacity` (`0..=100`), `status`, `online`/`present`, `model_name`, and `type` via `read_bounded_regular_file()` (`O_NOFOLLOW`).
  - Added isolated Razer HyperSpeed `1532:0290` control-interface fallback (`probe_razer_hyperspeed_at()`, `bInterfaceNumber == "02"` and `bInterfaceProtocol != "01"`, excluding keyboard input interfaces) with `open_hidraw_char_device()`, `HIDIOCSFEATURE_91`/`HIDIOCGFEATURE_91` feature reports, XOR CRC validation (`[2..88]`), bounded retries (`0..=2`), advisory `flock`, and atomic `0600` `$XDG_RUNTIME_DIR/syspilot/peripheral-battery.json` cache with Last-Known-Good offline tracking.
- **Tray Sentinel Tooltip, Refresh Menu & Adaptive Cadence (`crates/syspilot-tray/src/{main.rs,tray.rs}`):**
  - Added `Peripherals:` summary line in `SysPilotTray::tool_tip()`, `"Refresh Peripherals"` tray menu item with `>= 5s` cooldown (`PERIPHERAL_MANUAL_REFRESH_COOLDOWN`), `60s` Tier 1 sysfs polling, and adaptive Tier 2 cadence (`600s` normal, tightening to `300s` when `<= 15%`), elevating status to `NeedsAttention` with `LOW BATTERY` warning at `<= 10%` (`online && !charging`).
- **Read-Only GUI Integration & Dual-Skin `POD 00` Alerts (`crates/syspilot-core/src/{models.rs,view.rs}`, `crates/syspilot-gui/src/main.rs`):**
  - Added `SystemSnapshot.peripherals` (`#[serde(default)]`) populated read-only from the runtime cache or Tier 1 `sysfs` (never opening `/dev/hidraw*` from `syspilot-gui`), surfacing `LOW BATTERY` / `WARN` anomalies in `POD 00 // EXCEPTION TELEMETRY` (LCARS) and `⚠ Exception Telemetry` (Classic) when `online && !charging && percentage <= 10`.

### Added / Packaging & Documentation for Razer HyperSpeed `uaccess` (`BP-NEON-20261213-RAZER-UACCESS-PKG`)
- **Control-Interface `udev` Rule (`packaging/65-razer-hyperspeed-uaccess.rules`, `packaging/PKGBUILD`):** Shipped `ENV{ID_USB_VENDOR_ID}=="1532"`, `ENV{ID_USB_MODEL_ID}=="0290"`, `ENV{ID_USB_INTERFACE_NUM}=="02"` `TAG+="uaccess"` installed to `/usr/lib/udev/rules.d/65-razer-hyperspeed-uaccess.rules` by `packaging/PKGBUILD` (keeping `dev-tools/build-and-install.sh` rootless and documented in `README.md`, with packaging assertions in `dev-tools/test-cli.sh`).

### Fixed & Hardened / User Systemd Service Sync, Shared Bounded I/O & Dev Tooling
- **Source-Installed Systemd User Unit Sync (`bin/syspilot`, `dev-tools/build-and-install.sh`):** Added `ensure_user_tray_unit()` and `stop_tray_lock_holders()` so `--enable-autostart` and source rebuilds keep `~/.config/systemd/user/syspilot-tray.service` synchronized cleanly without orphaned `.tray.lock` processes.
- **Bounded Regular File I/O Unification (`crates/syspilot-cli/src/main.rs`, `crates/syspilot-core/src/{firmware.rs,release.rs}`):** Consolidated CLI/core file reads onto shared `syspilot_core::read_bounded_regular_file()`.
- **Verification Harness Hardening (`dev-tools/{bench-footprint.sh,smoke-gui.sh,test-cli.sh,verify-rust.sh}`):** Added external `CARGO_TARGET_DIR` support, `NO_RELEASE(STRUCTURAL_PASS)` / `STALE_RELEASE` handling, and clear `ENOSPC` diagnostics.

## [2.1.14] - 2026-12-12

### Fixed & Improved / Self-Update, Origin Detection & Version Visibility (`BP-NEON-20261212-SYSPILOT-SELF-UPDATE-A`)
- **Source-Repo Tracking & Fast Release Rebuilds (`dev-tools/build-and-install.sh`, `bin/syspilot`):** Added `--release-only` to `dev-tools/build-and-install.sh` (skips `clippy`/`cargo test` on end-user self-updates), installed `bin/syspilot-faf-repair`, and atomically persisted the canonical repository root to `~/.local/state/syspilot/source_repo` (`0700` dir, `0600` file). Updated `bin/syspilot` with `resolve_source_repo()`, `pacman -Qqo` owner detection (`pacman_owner_pkg()`), `10#`/digit-prefix `is_newer_version()` hardening (`-rc1`/`08`), `HEAD`/version skip guards, and origin-aware `--check-update` / `--self-update` output.
- **Hardened Release Cache & Origin Precedence (`crates/syspilot-core/src/{release.rs,triage.rs,models.rs}`):** Replaced `read_cached_release`/`write_cached_release` raw I/O with `open_regular_nofollow()` (`symlink_metadata` + `O_NOFOLLOW`), bounded reads (`MAX_RELEASE_BYTES = 262_144`, `MAX_SOURCE_REPO_BYTES = 4_096`), `0600` PID-scoped atomic writes, `Accept: application/vnd.github+json` + versioned `User-Agent`, and `RELEASE_WAIT_TIMEOUT_SECS = 5`. Fixed `detect_install_origin_with_state_at()` precedence so host `/usr/bin/syspilot` does not shadow local `~/.local/bin` source installs, dropped arbitrary CWD `.git` heuristics in `detect_install_origin()`, and added `TriageOptions::force_release_refresh` for GUI manual refreshes.
- **Installed Version & Update Visibility Across Tray & Dual-Skin GUI (`crates/syspilot-tray/src/tray.rs`, `crates/syspilot-gui/{src/main.rs,ui/appwindow.slint}`):** Surfaced installed version (`env!("CARGO_PKG_VERSION")`) and conditional update action/tooltip in `syspilot-tray` (`resolve_tray_app_versions_with()`), added origin-aware `format_self_update_with_origin()` + `dispatch_self_update_action()` (no wasted post-triage for `Pacman`/`Standalone`; offline `LOCAL` badge instead of `LATEST`), and restored Dual-Skin parity in `appwindow.slint` (Classic header version pill; LCARS left-spine `"SUITE v..."` & clickable `Pasek Pomocniczy 2` update indicator + dynamic row 08 button label).

### Added & Improved / Clean-Only Firmware Probe Caching (`BP-NEON-20261212-PERF-OPT-01`)
- **12h Clean-Only Sidecar Cache (`crates/syspilot-core/src/firmware.rs`):** Added `FIRMWARE_CACHE_TTL_SECS` (`43_200s`) and `CachedFirmwareInfo` persisted to an atomic `0600`, symlink-safe (`O_NOFOLLOW`, `symlink_metadata`, `DirBuilder::mode(0o700)`, `create_new`, `MAX_FIRMWARE_CACHE_BYTES = 65_536`) sidecar `firmware_cache.json` under `state_base()/syspilot/`, leaving `StatusJson.schema_version` at `"1.0"`.
- **Strict Invalidation & Fail-Open Semantics (`crates/syspilot-core/src/firmware.rs`):** Caches only verified clean probes (`available && updates_count == 0 && pending_devices.is_empty()`); never caches `updates_count > 0`, errors, timeouts, `not_installed`, or `skipped` (GameMode). Invalidates stale caches on live non-cacheable results, host `/proc/stat` `btime` mismatch, TTL expiry (`>= 43_200s`), future timestamps (`checked_sub`), or corrupt/missing JSON (fail-open to live `fwupdmgr`).
- **Triage & GUI Refresh Bypass Plumbing (`crates/syspilot-core/src/triage.rs`, `crates/syspilot-gui/src/main.rs`):** Extracted `is_firmware_cache_valid()` / `is_firmware_cacheable()` and added `TriageOptions { bypass_firmware_cache }` + `run_triage_with_options()` (preserving `run_triage()` for `syspilot-tray`). Wired GUI `WorkerCmd::RefreshTelemetry` (`04 REFRESH DATA`) and `WorkerCmd::PostTaskTriage` via `execute_worker_cmd_with()` to unconditionally bypass the firmware cache.
- **Test Coverage (`crates/syspilot-core/src/tests.rs`, `crates/syspilot-gui/src/main.rs`):** Added unit and integration tests covering clean hits, TTL boundaries, `btime` mismatch, `force_refresh` / GUI worker bypass, non-caching & invalidation of dirty/error/timeout results, symlink/FIFO/OOM bounds, and `0600` permissions.

### Fixed / LCARS Tab 2 (`03 PLAYBOOKS`) Dual-Skin Parity (`BP-NEON-20261211-LCARS-TAB2-PARITY`)
- **Pure LCARS Chrome in `03 PLAYBOOKS` (`crates/syspilot-gui/ui/appwindow.slint`):** Replaced the hardcoded Classic `ActionButton`s (`COPY SRE TELEMETRY FOR AI`, `INTERACTIVE AI SHELL`) and `Theme.surface`/`border-subtle` card chrome in the LCARS Tab 2 (`active-tab == 2`) view with an OLED `#000000` bar, `6px` green status rail, `"Antonio"` status text (`min-width: 0px`), and split-pill `LcarsActionButton`s (`height: 36px`, explicit `0px` inner seam radii and `18px` outer caps).
- **Telemetry Pod & Scroll Clearance (`crates/syspilot-gui/ui/appwindow.slint`):** Added `LcarsPodHeader` (`POD 02 // LIVE SRE TELEMETRY SNAPSHOT`), replaced the Classic-bordered telemetry container with a flat `#050810` block + `4px` `Theme.tricorder-cyan` left rail (`min-width: 0px` on wrapping `Text`), and added `padding-bottom: 12px` to the Tab 2 `ScrollView` `VerticalLayout` to prevent bottom-edge line clipping.

## [2.1.13] - 2026-12-11

### Fixed & Improved / Cold-Start Update Discovery & Parallel Triage (`BP-NEON-20261211-01`)
- **Single-Barrier Parallel `run_triage()` (`crates/syspilot-core/src/triage.rs`):** Consolidated `updates_fut` (`check_official_updates_detailed`, `check_aur_updates`, `check_standalone_updates_detailed_at`) and all independent system/network probes (`check_failed_services`, `check_pacnew_files`, `check_orphan_packages_at`, `check_security_vulnerabilities`, `check_firmware_updates`, `check_host_firewall`, `check_mirrors`, `resolve_sys_health_with_previous_boot_at`, `check_upstream_release`) into a single `tokio::join!` barrier, cutting cold-start triage latency from sequential sum-of-probes (~10s+) to slowest-probe duration, with explicit worker panic logging.
- **Bounded Cold-Start / Failure Backoff in `syspilot-tray` (`crates/syspilot-tray/src/main.rs`):** Added `next_pkg_retry_delay()` and `resolve_pkg_retry_deadline()` (`5s` ➔ `15s` ➔ `30s`) when `updates_check_state == UpdateCheckState::Failed` (eliminating the 60-minute blind spot when `syspilot-tray` starts before `NetworkManager` finishes IPv4/DNS activation), guarded by a local `pkg_retry_attempts >= 3` cap (`UpdateCheckError::Busy` storm protection), non-sliding deadline preservation across `FsSignal` ticks, and `!state.gamemode_active` gating.
- **Mutation-Tight Edge-Case Coverage (`crates/syspilot-tray/src/tests.rs`):** Added unit tests covering all `UpdateCheckState` variants, `0..=4` failure thresholds, `Busy` retry-attempt escalation, `existing` deadline preservation, and GameMode suppression.

## [2.1.12] - 2026-12-10

### Fixed & Hardened / `syspilot-tray` 24/7 Resilience, D-Bus Timeouts & Inotify Recovery (`PATCH-053`)
- **Bounded D-Bus `GameModeWatcher` Timeouts (`crates/syspilot-tray/src/gamemode.rs`):** Added `is_active_with_timeout()` (default `500ms` in `is_active()`) and bounded `check_connection()` with `500ms` `tokio::time::timeout` around `ClientCount` property reads, invalidating `proxy`/`conn` on timeout so a stalled `gamemoded` cannot freeze the `current_thread` Tokio event loop.
- **Inotify `(dev, ino)` Replacement Detection & Fault Latch (`crates/syspilot-tray/src/main.rs`):** Tracked `(dev, ino)` (`dir_identity` / `watched_dir_id`) in `StatusWatcher::ensure_watching()` so deleting or replacing `~/.local/state/syspilot` between 30s polls triggers `handle_fault()` and re-arms inotify on the new inode; added `fault_pending: Arc<AtomicBool>` fallback when `fs_tx` (`mpsc::channel(8)`) is saturated by `Dirty` events.
- **Non-Blocking Sentinels & Heap Hygiene (`crates/syspilot-tray/src/main.rs`, `Cargo.toml`):** Offloaded `collect_sentinels` to a single in-flight `pending_sentinels` `JoinHandle` in `tokio::select!`, called `trim_heap()` (`libc::malloc_trim(0)`) on snapshot refresh updates, and removed unused `tempfile` dev-dependency from `crates/syspilot-tray/Cargo.toml`.

## [2.1.11] - 2026-12-08

### Fixed & Hardened / `syspilot-gui` Concurrency, Error-Surfacing & FFI Hardening (`PATCH-052`)
- **FFI, Monotonic Debounce & `build.rs` Hygiene (`PATCH-052a`, `crates/syspilot-gui/{src/main.rs,build.rs}`):** Handled `libc::localtime_r` null return in `compute_stardate()` with deterministic fallback; replaced `unsafe { libc::clock_gettime }` in `monotonic_now_ms()` / `can_spawn_task_with_window()` with `OnceLock<Instant>` (`+ 1` encoding); replaced `.unwrap()` in `build.rs` with `.expect(...)` and added `cargo:rerun-if-changed=ui`.
- **Unified Action & Triage Error Surfacing (`PATCH-052b`, `crates/syspilot-gui/src/{lib.rs,main.rs}`, `crates/syspilot-core/src/triage.rs`, `crates/syspilot-tray/src/main.rs`):** Added `report_ui_action_error` / `apply_ui_action_error` non-destructive UI banner via `upgrade_in_event_loop` (with process-isolated `tests/ui_event_loop.rs` coverage) and updated `syspilot_core::run_triage` to return `Result<StatusJson, String>` so persistence errors propagate instead of being silently ignored.
- **Off-Thread `DashboardViewModel`, GPU Cache & Watcher State Preservation (`PATCH-052c`, `crates/syspilot-gui/src/main.rs`):** Moved `build_dashboard_view_model` off the Wayland UI thread, cached `detect_gpu()` in `OnceLock<String>`, gated 1s file-watcher reloads on `(modified_time, len)`, preserved last-known-good metrics on transient read errors, and joined the watcher thread on shutdown.
- **Single Persistent Tokio Worker & Throttled `malloc_trim(0)` (`PATCH-052d`, `crates/syspilot-gui/src/main.rs`):** Replaced per-callback `std::thread::spawn` + `tokio::runtime::Builder::new_current_thread()` in `spawn_post_triage_worker` and `on_refresh_clicked` with a single persistent `mpsc::Sender<WorkerCmd>` worker owning one reusable `current_thread` Tokio runtime, `HeapTrimThrottle` (`libc::malloc_trim(0)` with 30s cooldown), and clean `GuiWorkerGuard` shutdown/join.

### Changed / Dependency Maintenance (`PATCH-051`)
- **Tray & GUI Dependency Updates (`crates/syspilot-tray/Cargo.toml`, `crates/syspilot-tray/ARCHITECTURE.md`, `Cargo.lock`):** Upgraded `ksni` from `0.3.7` to `0.3.8` (raising manifest floor from `0.3.6` to `0.3.8`) and updated `slint` / `slint-build` (`i-slint-*` workspace tree) from `1.19.0` to `1.19.1` (upstream `ListView`, `FemtoVG`, and `Software` renderer fixes). Kept `zbus` pinned at `5.19.0` (`^5`) to avoid duplicate `5.x`/`6.x` dependency trees while `ksni` and `slint`/`accesskit_unix` remain on `zbus ^5`.

## [2.1.10] - 2026-11-28

### Added / Copilot "GPU & Crash Triage" Playbook & Sanitized Support Bundle Export (`PATCH-050`)
- **Zero-Subprocess Telemetry & PII Sanitizer (`crates/syspilot-core/src/copilot.rs`):** Extended `build_ai_telemetry_markdown_at(root, status_path)` (`spawn_count() == 0`) with DMI BIOS metadata, PCIe link negotiation/AER state, pure-Rust ALPM `%NAME%`/`%VERSION%` kernel/GPU package alignment (`collect_gpu_kernel_packages_at`), and token-bounded PII redaction (`sanitize_telemetry_text_at`: hostname, MAC, non-loopback IPv4, RFC-4122 UUID, `/home/<user>`, `serial`/`machine-id`).
- **On-Demand Sanitized Bundle & Dual-Skin Playbook (`crates/syspilot-gui/{ui/appwindow.slint,src/main.rs}`):** Added `export_gpu_crash_bundle_at` (bounded `-b 0`/`-b -1` `journalctl -k -p 0..4`, `<= 64 KiB` cap, TOCTOU-free `0600` atomic write) wired to Dual-Skin `"gpu_triage"` playbook action (`05 // GPU TRIAGE` in LCARS, `MaintenanceCard` in Classic) with `AtomicBool` + RAII in-flight guard.

## [2.1.9] - 2026-11-28

### Added / Native Cross-Boot GPU/PCIe Forensics, `Xid` Decoder & PCIe Link Telemetry (`PATCH-049`)
- **Cross-Boot GPU/PCIe Forensics & `Xid` Classifier (`crates/syspilot-core/src/previous_boot.rs`):** Extended `journalctl -b -1 -k` probe window (`-p 0..4 --lines=400`, preserving 2-spawn budget) with pure-Rust `GpuPcieFaultClass` (`BusDropHw` > `PcieAer` > `DriverFault`) classifying NVIDIA `Xid` `48/61/62/79`, `GPU has fallen off the bus`, `pcieport AER Uncorrected/Fatal`, `amdgpu` timeouts/resets, `i915`/`xe` hangs, and routing `GPU_BUS_DROP_HW_SUSPECT` / `PCIE_AER_ERROR` / `PREV_BOOT_GPU_FAULT` instead of generic `SYS_UNCLEAN_SHUTDOWN`.
- **Hermetic PCIe Link & DMI BIOS Probes (`crates/syspilot-core/src/{reboot_safety,triage,view}.rs`):** Added zero-subprocess `audit_gpu_pcie_links_at(root)` (parent-bridge `max_link_width` capped, D3cold `suspended`-safe, `aer_dev_fatal`/`aer_dev_nonfatal`, ASPM idle speed-tolerant) and `read_dmi_bios_info_at(root)`, emitting `PCIE_LINK_DEGRADED` and surfacing crisp labels across `syspilot-tray` and Dual-Skin `syspilot-gui` (`POD 00`, Classic Exception Telemetry, GPU telemetry row).

## [2.1.8] - 2026-11-22

### Added & Hardened / Zero-Fork Native Rust Fast-Path, Cross-Boot Integrity & Dependency Modernization (`PATCH-046`, `PATCH-047a`, `PATCH-047b`, `PATCH-047c`, `PATCH-048`)
- **Native Rust CLI Fast-Path (`crates/syspilot-cli`, `PATCH-047c`):** Ported hot CLI flags (`-s`/`--status`, `-j`/`--json`, `--tray`/no-args, `--gui`, `-v`/`--version`, `-h`/`--help`) to a lightweight native Rust binary `syspilot` sharing `syspilot-core::models::parse_canonical_summary` and `is_pre_boot_modified`, eliminating `bash`/`jq`/`awk`/`stat` subprocess forks. Enforced TOCTOU-free `O_NOFOLLOW | O_NONBLOCK` + `fstat` bounded reads for `summary.json` and `config.env`, `process_group(0)` SIGHUP-isolated GUI spawning, and `SYSPILOT_SHELL_FALLBACK=1` delegation to `bin/syspilot` (installed under `lib/syspilot/bin/syspilot`) for heavy/interactive operations while preserving both Slint renderers (`renderer-femtovg` + `renderer-software`).
- **Native D-Bus `systemd1`, ALPM Orphan Parser & Standalone Cache Probe (`PATCH-047a`, `PATCH-047b`):**
  - `crates/syspilot-core/src/services.rs`: replaced `systemctl` subprocesses with native async `zbus` queries (`org.freedesktop.systemd1.Manager::ListUnitsFiltered(&["failed"])`, `GetUnit`, `Transient`, `Slice`, `CacheProperties::No`) and isolated two-bus `dbus-run-session` integration testing (`spawn_count() == 0`).
  - `crates/syspilot-core/src/orphans.rs`: replaced `pacman` orphan classification subprocesses with a direct read-only ALPM local DB parser (`/var/lib/pacman/local/*/desc`) via `sys_root::sub_path`.
  - `crates/syspilot-core/src/updater.rs`: replaced `sys-health --software --json` subprocess in `check_standalone_updates_detailed` with hermetic cache inspection gated by `btime` pre-boot staleness and `STANDALONE_CACHE_TTL_SECS`.
- **Cross-Boot Telemetry Freshness & Previous-Boot Verification (`PATCH-046`):** Added `previous_boot.rs` (`journalctl --list-boots` cached per `/proc/sys/kernel/random/boot_id`) and `/proc/stat` `btime` pre-boot gating across `load_sys_health_at`, `syspilot-tray`, `syspilot-gui`, and `syspilot -s` (`(PRE-BOOT)` notice).
- **Tray `notify` 9.0 Upgrade (`PATCH-048`):** Upgraded `crates/syspilot-tray` from `notify 8.2` to `9.0.0` configured with `EventKindMask::CORE` to eliminate `IN_OPEN`/`IN_CLOSE_WRITE` watch wakeups while keeping `zbus = "5.19"` aligned with `ksni 0.3.7` and `slint 1.19`.

## [2.1.7] - 2026-11-21

### Added & Fixed / Dashboard Anomaly Surfacing, Slint 1.19 Upgrade & FemtoVG Pixel-Aligned Rendering
- **Dashboard & Tray Anomaly Surfacing (`syspilot-core`, `syspilot-tray`, `syspilot-gui`)**: Added `pacnew_files` and `actionable_remediations` parsing in `SystemSnapshot` and `build_dashboard_anomalies()` in `syspilot-core::view` to surface unmerged `.pacnew` files and structured remediation alerts across LCARS `POD 00`, Classic alert banners, and `syspilot-tray` tooltips/menu headers; added non-clobbering adaptive Tab 0 window sizing (`compute_tab0_window_width` / `compute_tab0_window_height`, clamped `920x620`..`1040x900`).
- **Slint 1.19 Upgrade & FemtoVG Even-Height Alignment (`syspilot-gui`, `dev-tools/smoke-gui.sh`)**: Upgraded workspace GUI dependencies (`slint` / `slint-build` `1.19`) with `slint-project.json` edition config and monolithic `LcarsBottomElbow` path scaling; fixed `0.5px` `GL_NEAREST` glyph baseline jitter across centered single-line Slint `Text` items via even container/text heights (`height: 100%` / `22px` / `44px`) and refreshed `Antonio.ttf`; updated `init_headless_platform()` for per-thread `GLOBAL_CONTEXT` in Slint 1.19; added font autohint table, `.slint` even-height, and glyph-baseline uniformity tests (`149/149` workspace tests) plus live `winit-femtovg` dual-skin checks in `dev-tools/smoke-gui.sh`.

## [2.1.6] - 2026-11-19

### Fixed & Hardened / Non-Blocking Tray Startup, Terminal Reaper Safety & Universalism Gates (`BP-NEON-20261119-TRAY01`, `PATCH-042`, `PATCH-041`)
- **Tray Daemon Non-Blocking SNI Startup & Loop Hardening (`BP-NEON-20261119-TRAY01`)**: Deferred initial update checks to background triage after `spawn_tray_service(tray)` so the `StatusNotifierItem` icon registers immediately even offline or on slow mirrors; replaced `tokio::time::interval` with `interval_at(..., MissedTickBehavior::Delay)` to eliminate `t=0` stampedes and post-suspend tick storms; unified update and telemetry checks via `try_spawn_triage_with` (`TriageGuard` RAII) and a level-triggered `DaemonState::pending_pkg_check` latch; hardened `StatusWatcher` and `drain_fs_signals` against swallowed `FsSignal::Fault` events and late parent directory creation; extracted `run_daemon_loop` and expanded `tests.rs` + isolated `dbus_test.rs` (`144/144` workspace tests, `35` tray tests, `72.30%` line coverage in `syspilot-tray/src/main.rs`, `0` survived mutants).
- **Terminal Reaper Hardening & Parameterized Path Lookup (`PATCH-042`)**: Hardened `syspilot-core::terminal` bounded reaper (`MAX_TERMINALS=8`) with panic-isolated callbacks and waiter fallback, and parameterized `find_program_at` / `resolve_syspilot_at` via `sys_root::sub_path`.
- **Universalism Linter & Core Test Stabilization (`PATCH-041`)**: Enforced `/usr/bin` and `/usr/local/bin` root I/O guards in `dev-tools/lint-universalism.sh` with regression coverage and `shellcheck` self-lint in `dev-tools/test-cli.sh`, and stabilized `check_official_updates_at` timeout diagnostics in `syspilot-core`.

## [2.1.5] - 2026-11-15

### Added & Hardened / LCARS Cockpit Polish, Standalone Tools Integration & SRE Tooling Hardening (`PATCH-040`, `PATCH-039`, `PATCH-038`, `PATCH-036`, `PATCH-035`, `PATCH-034`, `PATCH-033`, `PATCH-032`)
- **Isolated D-Bus Integration Suite & Dual-Skin GUI Smoke Harness (`PATCH-040`)**: Refactored `syspilot-tray::gamemode` proxy construction to disable stale property caching (`CacheProperties::No`), extracted `spawn_tray_service` with `assume_sni_available(true)`, added an isolated `dbus-run-session` integration test (`dbus_test.rs`) covering `GameModeWatcher` restarts and `ksni::Tray` `StatusNotifierWatcher` re-registration, added `--smoke` / `--skin <lcars|classic>` CLI flags to `syspilot-gui` with unit tests, and wired `dev-tools/smoke-gui.sh` (`--gui-smoke`) into `verify-rust.sh` and `test-cli.sh`.
- **Hermetic Root I/O Linter, Async Lock/Future Clippy Gates & Parameterized `/proc` Process Probe (`PATCH-039`)**: Parameterized `updater::is_process_running_at(root, proc_name)` via `sys_root::sub_path`, hardened `dev-tools/lint-universalism.sh` to reject direct unparameterized `fs::*`/`File::open`/`Path::new`/`PathBuf::from` calls on system root literals (`/(proc|sys|etc|boot|efi|var/lib/pacman|usr/lib/modules)`) as well as production `todo!()` macros, enforced `-D clippy::dbg_macro -D clippy::unimplemented -D clippy::await_holding_lock -D clippy::let_underscore_future` in `dev-tools/verify-rust.sh`, and added hermetic unit test coverage in `syspilot-core`.
- **Fast LLVM Coverage Pre-Gate & Mutation-Tight Phase 1 Checklist (`PATCH-038`)**: Added `--cov` / `--coverage` and `--cov-fail-under <PCT>` to `dev-tools/verify-rust.sh` (wrapping `cargo llvm-cov --workspace --locked --json --summary-only` + `report --show-missing-lines` with weighted per-diff region/line metrics in `/tmp/syspilot-cov-report.log`), added hermetic regression Test 15 in `dev-tools/test-cli.sh`, and added the 4-point `MUTATION-TIGHT-RUST` checklist to `eos-admin/SKILL.md`.
- **Untracked Module Coverage in Surgical Mutation Gate (`PATCH-036`)**: Upgraded `dev-tools/verify-rust.sh --mutants-diff` to automatically detect and mutate untracked `crates/*.rs` files (`git ls-files --others --exclude-standard`) alongside `git diff HEAD`, unified package target resolution (`resolve_mutants_pkg`), and added hermetic regression Test 14 in `dev-tools/test-cli.sh`.
- **Native Mirrorlist Discovery, Age & Reachability Probe (`PATCH-035`)**: Added `syspilot-core::mirrors` to parse `/etc/pacman.conf` `Include` directives, evaluate Arch and distribution mirrorlist `mtime` age and server redundancy in pure Rust (`0` forks), and probe primary mirror reachability with control-plane offline protection, populating `StatusJson.mirrors` directly during `run_triage()` without requiring a manual `sys-health --audit` run.
- **LCARS Cockpit UI Polish (`PATCH-034`)**: Removed redundant bordered `ATTENTION` banner in LCARS skin to reclaim `42px` vertical viewport space for `POD 03` (while preserving Classic skin attention banners and `has_attention` view-model bindings), added semantic amber (`#ffb833`) and red-alert (`#ff6b6b`) value text + subtle backlit track gradients in `LcarsTelemetryRow`, and aligned `LcarsTabButton` widths (`128px` inactive / `136px` active) with dimmed Okuda colors (`base-color.mix(#000000, 44%/62%)`).
- **Standalone Developer Tools & Flatpak Upgrades Integration (`PATCH-033`)**:
  - Expanded `UpdateSummary`, `StatusUpdates`, and `SystemSnapshot` with `standalone_count`/`standalone_updates` and `standalone_tools` vector telemetry.
  - Implemented `check_standalone_updates_detailed` in `syspilot-core::updater` and `format_standalone_updates_state` in `syspilot-core::view`.
  - Added non-escalating informational flight status reasons in triage for standalone software updates.
  - Upgraded `syspilot-tray` tooltip with detailed standalone tool breakdown (`Tools: N standalone updates (goose, uv)`) and cache synchronization.
  - Extended dual-skin GUI with LCARS `POD 03` / Classic `Third-Party & Peripherals` telemetry rows, maintenance item 09 (`Standalone Software Updates`), and interactive pre-flight upgrade modal prompting between System + Tools, System Only, and Tools Only scopes.
  - Added `dev-tools/check-deps.sh` non-mutating Cargo dependency dry-run auditor and `.github/dependabot.yml` weekly Cargo security updates.
- **SRE Tooling Hardening (`PATCH-032`)**: Added Vertical Slice Telemetry Parity (`SummaryChecks` and `SystemSnapshot` presentation consumer verification) and `Env Mutation Guard` (`env::set_var` / `remove_var` ban across all crates and tests outside `EnvGuard`) to `dev-tools/lint-universalism.sh`, migrated remaining test env mutations to hermetic `*_at` / `EnvGuard`, and added a cold `summary.json` contractual regression test.

## [2.1.4] - 2026-11-14

### Added & Hardened / SRE Runtime View, Dual-Skin Attention Banners, Tactical Playbooks & Mirrorlist Guard (`PATCH-031`, `PATCH-029`, `PATCH-027`)
- **Repository Mirrorlist Telemetry & Guarded Upgrade Pre-Flight Warning (`ISSUE-20261018T154614949255-DDE9`, `PATCH-031`)**:
  - Expanded `SysHealthMirrors` and `SummaryChecksMirrors` with full telemetry ingestion (`status`, `message`, `arch_primary_alive`, `arch_age_days`, `arch_servers`, `distro_age_days`, `distro_servers`).
  - Added repository mirror status predicates (`is_primary_mirror_dead`, `is_mirrorlist_warning`, `mirror_upgrade_warning_message`, `format_mirrorlist_state`) in `syspilot-core::view`.
  - Integrated mirrorlist telemetry across the entire stack: tray sentinel tooltips and menu headers (`syspilot-tray`), copilot telemetry exports (`syspilot-core`), and dual-skin UI rows (`POD 02` in LCARS, `Card: System Updates` in Classic with `ScrollView` wrapping at 520px min-height).
  - Implemented pre-flight modal warning intercepting Guarded System Upgrade when the primary Arch repository mirror is DEAD, offering 1-click mirror ranking before proceeding.
- **Runtime View & ATTENTION Banners (`PATCH-029`)**:
  - Introduced `core::view` module (`RowSeverity`, `RowDisplayState`, `AttentionView`) providing unified attention banner telemetry and state calculation across LCARS and Classic skins.
  - Implemented `checkupdates` runtime isolation and cold-boot hysteresis closing `ISSUE-20261111T201915171104-C3B4`.
- **Deterministic SRE Tactical Playbooks & Native AI Telemetry Clipboard (`PATCH-027`)**:
  - Redesigned Tab 03 with 5 deterministic SRE tactical playbooks (`proton`, `audio`, `pacnew`, `faf`, `custom`).
  - Added native Slint 1.18 clipboard helper for instant SRE telemetry export to AI assistants without external clipboard dependencies.
  - Implemented user tactical playbooks discovery in `~/.config/syspilot/playbooks/*.sh`.

## [2.1.3] - 2026-11-09

### Fixed / Hotfix UI Telemetry AUR & Headless Unit Tests
- **AUR Telemetry Row Alignment in GUI (`crates/syspilot-gui/src/main.rs`)**:
  - Eliminated placeholder string copied from initial mockup generator (`PACKAGES AUDITED (AUR STREAMS CLEAN)` with `WARN` status).
  - Introduced pure mapping function `format_aur_updates(count: u32) -> (&'static str, (u8, u8, u8), String)` returning `UPDATE` status (amber) with `{count} AUR PACKAGES PENDING` (or `1 AUR PACKAGE PENDING`) when `count > 0`, and `PASS` status (green) with `0 AUR PACKAGES PENDING` when `count == 0`.
- **Headless Unit Tests for Presentation Layer (`crates/syspilot-gui/src/main.rs`)**:
  - Added deterministic unit tests (`test_format_aur_updates_zero`, `test_format_aur_updates_singular`, `test_format_aur_updates_plural`) verifying status, colors, and labels without requiring a display server.

## [2.1.2] - 2026-11-08

### Hardened & Certified / SRE 3-Axis Audit Stages 1–3 (`AUDIT-3AXIS-STAGES-1-3`)
- **Zero-Subprocess Core Probes (Stage 1 / MOD-CORE-06 & MOD-CORE-07)**:
  - Eliminated `systemctl` and `pacman` subprocess invocations in `firewall.rs` and `release.rs` in favor of pure-Rust inspection of `/etc/systemd/system`, `/usr/lib/systemd/system`, `/run/systemd/system`, and `/var/lib/pacman/local/`.
  - Guaranteed `assert_eq!(spawn_count(), 0)` across all telemetry collection paths.
- **Hermetic `*_at(root)` Probes & 5 MockRig Archetypes (Stages 2–3)**:
  - Fully hermetized diagnostic probes with explicit root parameter `root: &Path` across 5 `MockRig` system archetypes in `security.rs`, `orphans.rs`, `firmware.rs`, `services.rs`, `sentinels.rs`, `triage.rs`, `models.rs`, and `syspilot-tray/src/tray.rs`.
  - Complete test isolation eliminating leaks into live host `/proc` and `/sys` across all archetypes (`Arch Linux Minimal`, `EndeavourOS Maxwell Hybrid`, `Immutable/SteamOS`, `Broken Corrupted State`, `Empty/Bare Container`).
- **SRE Verification & Surgical Mutation Testing (0 Surviving Mutants)**:
  - Expanded Cargo workspace test coverage to 82/82 unit and integration tests (`core`: 55, `tray`: 17, `gui`: 10) plus 13/13 CLI router tests.
  - Achieved 0 surviving mutants (`cargo-mutants`) across 10 audited modules (`sentinels.rs`, `firewall.rs`, `release.rs`, `services.rs`, `orphans.rs`, `firmware.rs`, `security.rs`, `triage.rs`, `models.rs`, and `tray.rs`).

## [2.1.1] - 2026-11-08

### Added & Hardened / Mega SRE Verification Tooling, Zero-Root Guard & Killer Features #1–#2 (`PATCH-026`)
- **Killer Feature #1 — Universal Reboot & Kernel/DKMS Module Safety Guard (`crates/syspilot-core/src/reboot_safety.rs`)**:
  - Pure-Rust, zero-subprocess verification of `/usr/lib/modules/<kver>/` (`modules.dep`, `modules.builtin`, and `.ko`/`.ko.zst` module files with 4-byte `zstd` magic header validation) for all active PCI class `0x03` GPU drivers (`nvidia`, `amdgpu`, `i915`, `xe`, `nouveau`).
  - Filters out dead leftover directories from uninstalled kernels (requiring `vmlinuz`, `pkgbase`, `modules.builtin`, or `kernel/`) and detects 0-byte `/boot/initramfs-*.img` files when `/boot` is user-readable.
  - Escalates Flight Status to `ACTION_REQUIRED` (`CRITICAL REBOOT RISK`) before a broken kernel or DKMS upgrade causes a black screen upon reboot.
- **Killer Feature #2 — Zero-Subprocess Gaming & FPS Readiness Probe (`crates/syspilot-core/src/gaming.rs`)**:
  - Pure-Rust, zero-subprocess verification of 64-bit and 32-bit Vulkan ICD manifests (`/usr/share/vulkan/icd.d/*.json`) and shared libraries in `/usr/lib/` and `/usr/lib32/`, matched against the active PCI GPU driver (`icd_matches_active_drivers`).
  - Handles both Arch Linux's shared `nvidia_icd.json` relative library layout (`libGLX_nvidia.so.0`) and Mesa RADV/ANV split `.x86_64.json`/`.i686.json` manifests.
  - Tracks CPU frequency `scaling_governor`, hybrid iGPU+dGPU `power/runtime_status`, and laptop battery throttling (`Discharging`), while gracefully skipping headless VMs.
- **Dual-Skin GUI Binding (`Classic Cyberpunk` & `Star Trek LCARS`) (`crates/syspilot-gui/src/main.rs`)**:
  - Wired `format_kernel_telemetry` and `format_gpu_telemetry` into `update_ui_from_snapshot`, feeding `LcarsTelemetryRow` (`ui/lcars_hud.slint`) and `GridRow` (`ui/dashboard.slint`) with live `REBOOT BLOCKED` / `READY [REBOOT SAFE]` and `VK 64/32 OK | GOV: <gov>` diagnostics.
- **Zero-Subprocess `.pacnew` Scanner & Daemon Heap Trim (`crates/syspilot-core/src/triage.rs`, `crates/syspilot-tray/src/main.rs`)**:
  - Replaced `Command::new("find")` in `check_pacnew_files()` with pure-Rust `find_pacnew_files_at(root)` (max depth 4, symlink-loop safe).
  - Added `libc::malloc_trim(0)` (`trim_heap()`) after background triage runs in `syspilot-tray`, reducing steady-state `Private_Dirty` from `1796 kB` to `~700 kB`.
- **High-Assurance SRE Verification Suite & Arch Trust Triad**:
  - Enforced `libc::getuid() == 0` startup refusal in `syspilot-tray` and `syspilot-gui`.
  - Added compile-time (`clippy.toml`), static (`dev-tools/lint-universalism.sh` including Version Sync Gate), and thread-local runtime (`crates/syspilot-core/src/exec.rs` `spawn_count()`) subprocess gates.
  - Added `crates/syspilot-core/src/sys_root.rs` (`sub_path`), 5-archetype `MockRig` (`crates/syspilot-core/src/mock_rig.rs`), `dev-tools/dump-fixture.sh` (`host_endeavouros_maxwell.json`), and `/proc/<pid>/smaps_rollup` resource budget benchmark (`dev-tools/bench-footprint.sh`). Workspace tests expanded to `72/72 PASS`.

## [2.1.0] - 2026-11-07

### Added & Hardened / Star Trek Okuda 1987 LCARS Dual-Skin Architecture & SRE Universalism (`BP-ARGON-SYSPILOT-UNIVERSALISM-MAINTAIN-H630`)
- **Star Trek Okuda 1987 LCARS Dual-Skin Cockpit (`crates/syspilot-gui/ui`)**:
  - Complete, faithful recreation of Michael Okuda's iconic 1987 Star Trek LCARS interface language alongside the classic modern dark cyberpunk theme.
  - Modular native Slint components: `lcars_top_elbow.slint`, `lcars_bottom_elbow.slint`, `lcars_pod_header.slint`, `lcars_telemetry_row.slint`, `lcars_tab_button.slint`, `lcars_action_button.slint`, and `lcars_maintenance_row.slint`.
  - Bundled condensed typeface `ui/fonts/Antonio.ttf` for authentic LCARS headers, badges, and pod titles.
  - Authentic Okuda color palette with high WCAG AAA contrast ratios: Pumpkin (`#ffaa66`), Gold (`#ffcc00`), Lavender (`#cc99cc`), Ice Blue (`#99ccff`), Alert Red (`#ef4444`), and pure OLED pitch black (`#000000`).
- **Functional Astronomical Stardate Engine (`crates/syspilot-core/src/skin.rs`, `crates/syspilot-gui/src/main.rs`)**:
  - Mathematical UTC Gregorian stardate engine: $STARDATE = YEAR + \frac{\text{day of year}}{\text{days in year}} + \frac{\text{seconds since midnight}}{86400.0}$.
  - Dynamically recalculated on the GUI main event loop every 10 seconds (e.g. `STARDATE 2026.311.64`).
- **Holodeck Skin Switcher & Runtime Persistence**:
  - High-visibility gold capsule button (`HOLODECK ⇄` in LCARS / `🚪 EXIT HOLODECK (LCARS)` in Classic) providing instantaneous runtime skin swapping without process restart.
  - Persistent skin preference stored in `~/.config/syspilot/skin`.
  - Tab state memory stored in `~/.config/syspilot/last_tab`.
- **Content-Aware Dynamic Window Geometry**:
  - SRE-certified formula $H(N) = \text{clamp}(180.0 + N \times 56.0, 590.0, 1200.0)$, dynamically sizing the window to eliminate black voids under telemetry pods ($590\text{px}$ Dashboard, $630\text{px}$ Maintenance for 8 pods, $780\text{px}$ Copilot).
- **SRE Universalism Hardening**:
  - **Dynamic OS Branding**: Replaced hardcoded distribution strings with dynamic OS name and kernel version parsed directly from `/etc/os-release` via `detect_os()`.
  - **Zero-Fork Multi-Vendor GPU Telemetry (`crates/syspilot-core/src/models.rs`)**: Zero-fork sysfs and procfs detection scanning `/proc/driver/nvidia` and `/sys/bus/pci/devices` (PCI class `0x03*`) supporting NVIDIA, AMD/ATI, Intel, and virtualized DRI display adapters.
  - **Universal Storage & Firewall Descriptions**: Neutral, distribution-agnostic labels (`AVAILABLE ON ROOT`, `FIREWALL ACTIVE • PACKET FILTERING ENFORCED`).
  - **Micro-Pulsing & Glow Effects**: Hardware-accelerated glowing pods and pulsating condition indicators with graceful fallbacks.
  - **Strict Paragraph Alignment**: Enforced left-aligned typography ($x = 138\text{px}$) across all maintenance items.
- **Fixed**:
  - Removed redundant numeric prefix in Maintenance pod 8 (`8) SysPilot Suite Self-Update...` -> `SysPilot Suite Self-Update & GitHub Sync`).
  - Fixed Slint layout text centering artifacts by enforcing `horizontal-alignment: left`.

## [2.0.2] - 2026-11-01

### Added & Hardened / GitHub Release Sync & Self-Update Engine (`BP-ARGON-FEAT-SELFUPDATE-001`)
- **Zero-Waste Release Engine (`crates/syspilot-core/src/release.rs`)**:
  - Implemented upstream GitHub release tracking for `Gbur79/SysPilot` with 24-hour TTL caching (`github_release.json`) and sub-4s network timeout using curl.
  - Added robust multi-component semantic version comparison (`parse_version_components`, `is_newer_version`) supporting 3-part (`2.0.2`) and 4-part release versions.
  - Added installation origin auto-detection (`InstallOrigin`: `Pacman`, `GitClone`, `Standalone`) preventing ALPM database conflicts.
- **Telemetry & Models Integration (`crates/syspilot-core/src/models.rs`, `crates/syspilot-core/src/triage.rs`)**:
  - Added `StatusAppUpdate` to `StatusJson` and extended `SystemSnapshot` with `app_update_available`, `app_current_version`, `app_latest_version`, and `app_release_url`.
  - Integrated upstream release checking into `run_triage()` background health evaluation.
- **GUI Cockpit Self-Update Card & HUD Banner (`crates/syspilot-gui`)**:
  - Added Top HUD update banner displaying purple notification badge (`v2.0.2 AVAILABLE 🚀`) when upstream release is detected.
  - Added Maintenance Card #8 (`8) 🚀 SysPilot Suite Self-Update & GitHub Sync`) in the Maintenance tab allowing 1-click self-update with post-triage reload.
- **CLI Router Self-Update & ALPM Dynamic Guard (`bin/syspilot`)**:
  - Added `--check-update` and `--self-update` CLI commands with ALPM dynamic detection (`pacman -Qo`), atomic git fast-forward merges, and safe local binary recompilation via `build-and-install.sh`.
  - Bumped suite version to `2.0.2` across `Cargo.toml`, `PKGBUILD`, `bin/syspilot`, and hermetic CLI test suites (`13/13 PASS`).

## [2.0.1] - 2026-11-01

### Added & Hardened / SRE Audit Plan Completion (Sprints 1–6 Certified)
- **Sprint 6: CLI Routing, Packaging & Distribution Cutover (`BP-ARGON-SPRINT-06-001`)**:
  - Eliminated Shellcheck SC2155 return-code masking in `bin/syspilot` by decoupling variable declaration from subshell command substitution for `SCRIPT_SOURCE`, `SCRIPT_DIR`, and `PROJECT_ROOT`.
  - Added standard `-v, --version` flag handling returning `syspilot 2.0.1` and updated `-h, --help` usage output.
  - Hardened missing engine resilience in `bin/syspilot`: `validate_status()` verifies `have_engine()` dynamically and emits clear, actionable installation guidance if `summary.json` and `sys-health` are missing.
  - Enforced refusal of circular embedded engine copies (`*/sysPilot/bin/sys-health.sh`).
  - Added developer debug fallbacks in `bin/syspilot` probing `target/debug/syspilot-gui` and `target/debug/syspilot-tray`.
  - Certified XDG autostart deduplication in `autostart/syspilot.desktop` (`X-systemd-skip=true`), preventing race conditions with `systemd/syspilot-tray.service`.
  - Added desktop indexing keywords (`Keywords=system;health;sre;arch;monitor;copilot;cockpit;`) to `packaging/syspilot.desktop`.
  - Hardened `dev-tools/build-and-install.sh` with a comprehensive `trap EXIT` cleaning all temporary files (`tmp`, `tmp_gui`, `tmp_cli`) and installing the complete triad (tray, GUI, CLI router).
  - Implemented hermetic, headless test suite `dev-tools/test-cli.sh` with 11 isolated test cases (11/11 PASS) verifying CLI flags, exit codes (0, 1, 2, 3), stale cache warnings, engine forwarding, and packaging metadata.
- **Sprint 5: Slint GUI Runtime & Threading Hardening (`BP-ARGON-SPRINT-05-001`)**:
  - Enforced strict thread-affinity across `crates/syspilot-gui/src/main.rs`: completely eliminated illegal worker-thread `.upgrade()` invocations, standardizing all background cross-thread notifications on canonical `Weak::upgrade_in_event_loop()`.
  - Eliminated Tokio runtime unhandled panic vector (`.unwrap()` on `tokio::runtime::Builder`) in `on_refresh_clicked`, adding resilient error logging and graceful failure recovery.
  - Implemented RAII Drop guard (`CopilotFlightGuard`) guaranteeing `COPILOT_IN_FLIGHT` reset and emergency UI status recovery upon worker thread unwind or inference panic.
  - Hardened Copilot query triggers with whitespace/empty string pre-validation, preventing lockups and wasted LLM token queries.
  - Implemented lock-free monotonic CAS debounce guard (`can_spawn_task()`, 750ms window) preventing duplicate terminal windows upon rapid double-clicking of action buttons.
  - Introduced atomic `REFRESH_IN_FLIGHT` flag with `RefreshFlightGuard` deduplicating telemetry refresh triggers.
  - Enforced Slint UI layout invariants (`vertical-stretch: 0`) in `action_button.slint` and the Dashboard bottom action bar in `appwindow.slint`.
  - Expanded `crates/syspilot-gui/tests/watcher_smoke.rs` to 4 test suites (covering 8-thread concurrent hammer debounce, RAII unwind recovery, snapshot mapping, and mtime watcher lifecycle). GUI tests increased from 1 to 7 (workspace total: 57/57 PASS).

### Fixed / Live Telemetry Watcher Thread Lifetime & Event Loop Dispatch (`BP-ARGON-20261031-SYS-010-WATCHER`)
- **Slint Worker Thread Affinity & Auto-Refresh (`crates/syspilot-gui/src/main.rs`)**:
  - Replaced illegal worker-thread `ui_weak_watcher.upgrade()` check (which returned `None` within 1s due to Slint's thread-affinity constraint) with atomic `gui_running: Arc<AtomicBool>` lifecycle tracking.
  - Switched telemetry updates to `ui_weak_watcher.upgrade_in_event_loop(...)`, safely upgrading the component reference on the UI main thread and tearing down the worker thread gracefully upon event loop termination.
  - Permanently fixed stale GUI dashboard post-upgrade: window immediately syncs to `FLIGHT READY ✔` / 0 pending packages upon external `status.json` write.
- **Headless GUI Integration Test & Per-Crate Quality Gate (`dev-tools/verify-rust.sh`, `crates/syspilot-gui/tests/watcher_smoke.rs`)**:
  - Implemented headless integration fixture `test_watcher_mtime_lifecycle_and_shutdown` in `syspilot-gui`, verifying mtime watcher polling, state transitions, and atomic cooperative shutdown in <200ms without Wayland/X11 display dependencies.
  - Upgraded `verify-rust.sh` to enforce per-crate non-zero test accounting (`core: 20 | tray: 12 | gui: 1`), permanently preventing zero-test crates from silently passing CI.
- **Sprint 1: Process Concurrency, Reaper Battery Optimization & Underflow Immunity (`crates/syspilot-core/src/terminal.rs`, `BP-ARGON-SPRINT-01-TERMINAL-001`)**:
  - Re-architected `syspilot-child-reaper` with `TrackedProcess` enum separating terminal sessions from detached GUI processes, preventing fatal slot underflow to `usize::MAX`.
  - Hardened `release_slot()` with saturating subtraction (`n.saturating_sub(1)`).
  - Eliminated 345,600 daily idle CPU wakeups by replacing 250ms polling with blocking `rx.recv()` when child list is empty, allowing deep CPU C-states.
  - Hardened `spawn_syspilot_task` with POSIX-safe argument array passing (`exec syspilot "$@"`), eliminating shell word-splitting.
  - Added explicit WezTerm terminal emulator support (`wezterm start --`).
  - Added hermetic unit tests `test_terminal_slot_bounds_and_underflow_immunity` and `test_detached_gui_reaper_isolation` (bringing test count to 35/35).
- **Level-Triggered ALPM Persistence & Post-Upgrade Triage (`EOS-SRE-ARCH-P1`, INC-20261101-0851)**:
  - Eliminated the Nyquist-Shannon sampling flaw in `syspilot-tray` where short pacman updates (<10s) were missed by `db.lck` pulse polling, by introducing persistent mtime tracking of `/var/lib/pacman/local` and `summary.json`.
  - Added asynchronous exit callback mechanism (`TerminalWithCallback`) in `syspilot-core::terminal`, ensuring that when an upgrade or maintenance terminal is closed, triage and GUI sync are triggered immediately within <=100ms.
  - Linked GUI 1-second watcher to detect external modifications to `summary.json`, eliminating the state persistence disconnect.
  - Added hermetic unit test `test_terminal_callback_executed_on_exit` (36/36 tests PASS).
- **Sprint 1 Subprocess Engine Hardening & Copilot Anti-Hang Timeout (`BP-ARGON-SPRINT-01-COMPLETION-001`)**:
  - Replaced blocking synchronous execution in `copilot.rs` with `execute_copilot_query_with_timeout` and `execute_copilot_query_async` backed by Tokio runtime and `tokio::process::Command`.
  - Added configurable 90s timeout (overridable via `SYSPILOT_COPILOT_TIMEOUT_SECS`) with `kill_on_drop(true)` and automatic child termination, permanently eliminating indefinite GUI freezes and permanent `COPILOT_IN_FLIGHT = true` lockups.
  - Added `spawn_shell_task_with_callback` in `terminal.rs` for full parity with `spawn_syspilot_task_with_callback` and `spawn_terminal_command_with_callback`.
  - Added hermetic multithreaded unit tests `test_killed_child_reaped_and_slot_freed` and `test_copilot_timeout_enforcement` in `tests.rs`, verifying 0 zombie processes and 100% slot reclamation upon abrupt child SIGKILL (workspace test suite: core 25/25, total 38/38).
- **Sprint 4: 24/7 Tray Sentinel & D-Bus Hardening (`BP-ARGON-SPRINT-04-001`)**:
  - Implemented persistent D-Bus session management and proxy caching in `gamemode.rs` via `GameModeWatcher`, introducing lazy auto-reconnection (500ms timeout) on D-Bus daemon restart or broken socket while distinguishing service absence from I/O socket faults.
  - Hardened inotify filesystem watcher against descriptor leaks in `main.rs` by executing explicit `unwatch(parent)` on `FsSignal::Fault` and verifying `parent.is_dir()` before re-registering, plus explicit unwatch on exit.
  - Implemented atomic deduplication lock `triage_in_flight: Arc<AtomicBool>` with RAII `TriageGuard`, preventing background triage task storms and lock contention on `/tmp/checkup-db-<uid>/db.lck`.
  - Offloaded background triage invocations from the current-thread event loop into `tokio::spawn`, ensuring zero latency spikes for the tray menu and 3-second GameMode pollers.
  - Hardened workstation logout and Wayland exit with 2-second timeout on `handle.shutdown()`, preventing tray hang during D-Bus daemon teardown.
  - Enforced zero silent returns/breaks across event loops and menu actions in compliance with SRE Observability Gate 5.
  - Added 4 headless unit tests (`test_tray_menu_telemetry_error_rendering`, `test_tray_menu_critical_sentinel_states`, `test_triage_deduplication_atomic_flag`, `test_gamemode_resilience_without_dbus`), expanding tray test suite to 16/16 PASS (workspace total: 51/51 PASS).
- **Sprint 3: Telemetry & State Ingestion Hardening (`BP-ARGON-SPRINT-03-001`)**:
  - Implemented clock-skew and NTP step-back resilience in `models.rs` (`CLOCK_SKEW_TOLERANCE_SECS = 60`), preventing false-positive cache degradation alarms (`age > 6h` / `DATA DEGRADED ⚠`) when system time shifts backwards up to 60 seconds.
  - Hardened Serde state deserialization with fallback parsing (`read_system_snapshot_or_fallback`), guaranteeing zero panics on corrupted or truncated JSON telemetry.
  - Hardened atomic state writes in `triage.rs` against concurrent multi-threaded collisions with process-unique nanosecond temp files (`.{name}.tmp.{pid}.{seq}.{nanos}`) and guaranteed on-disk durability via parent directory `sync_all()`.
  - Upgraded systemd failed service detection in `services.rs` to return `Result<Vec<String>, String>`, distinguishing transient/uncontactable user manager sessions (`user_manager_available: false`) from critical system-level service degradation.
  - Enforced `cmd.kill_on_drop(true)` across `services.rs`, `firewall.rs`, and `triage.rs`, preventing orphaned subprocesses in the OS process table.
  - Corrected `find_executable` in `updater.rs` to authoritatively honor `SYSPILOT_BIN_*` environment overrides without falling through to system PATH when an override is explicitly set.
  - Expanded telemetry ingestion in `triage.rs` to ingest `SysHealthMirrors` (`checks.mirrors`) from `summary.json`.
  - Added 5 hermetic unit tests (`test_clock_skew_resilience`, `test_concurrent_atomic_status_writes`, `test_json_fuzz_property_resilience`, `test_sys_health_ingests_mirrors_telemetry`, `test_services_failed_units_differentiation`), bringing workspace test coverage to 47/47 PASS (core: 34, tray: 12, gui: 1).
- **Sprint 2: Network & Pacman I/O Hardening (`BP-ARGON-SPRINT-02-001`)**:
  - Implemented hard timeout enforcement in `updater.rs` via `run_command_with_timeout` (15s for `checkupdates`/`yay`, 10s for `sys-health`) with unconditional `cmd.stdin(Stdio::null())` and `cmd.kill_on_drop(true)`.
  - Added proactive check against active processes in `check_official_updates` auto-heal routine to eliminate race conditions around `/tmp/checkup-db-<uid>/db.lck`.
  - Enforced `cmd.kill_on_drop(true)` across `security.rs`, `firmware.rs`, and `orphans.rs`, guaranteeing zero orphaned child processes in the OS process table upon timeout expiration or cancellation.
  - Eliminated TOCTOU race conditions in `sentinels.rs` (`check_pacman_lock_at`) by pairing ALPM PID parsing with post-scan lockfile re-verification, preventing false-positive orphaned lock alarms.
  - Hardened firmware NVRAM quirk classifier in `firmware.rs` to recognize NVRAM space exhaustion errors and revocation list updates.
  - Added hermetic unit test suite (`test_subprocess_timeout_enforcement_and_kill_on_drop`, `test_updater_offline_mode_resilience`, `test_pacman_lock_toctou_resilience`, `test_fwupd_nvram_quirk_insufficient_space`) expanding core test coverage to 29/29 PASS (workspace test suite: 42/42 PASS).

### Fixed / SysPilot Tray Deduplication, Background Triage & Kernel Ingestion (`BP-ARGON-20261031-INCIDENT-001`)
- **Single-Instance Advisory Locking (`crates/syspilot-tray`, `crates/syspilot-gui`, `crates/syspilot-core`)**:
  - Implemented kernel-level single-instance lock via `libc::flock` (`~/.local/state/syspilot/.tray.lock`), preventing duplicate status icons when started under multiple autostart mechanisms.
  - Re-exported shared `acquire_single_instance_lock()` from `syspilot-core` for unified mutex management across tray and GUI (`.gui.lock`).
- **Autonomous Startup & 15-Minute Background Triage (`crates/syspilot-tray`)**:
  - Implemented unconditional cold-startup / reboot background triage, ensuring telemetry is 100% fresh immediately upon login and eliminating false-positive stale cache warnings (`DATA DEGRADED ⚠` / `age > 6h`).
  - Added periodic 15-minute background triage timer with automatic GameMode freeze and post-update / post-pacman unlock refresh.
- **Proactive UEFI Secure Boot Certificate Quirk Classifier (`crates/syspilot-core/src/firmware.rs`)**:
  - Proactively classified UEFI Secure Boot certificates (`uefi_kek`, `uefi_dbx`, `uefi_db`, `uefi_pk`) as bypassed harmless quirks whenever Secure Boot is disabled (`!secure_boot_active`), without requiring an initial NVRAM write failure (`UpdateState == 3`).
  - Permanently resolved recurring false-positive `PRE-FLIGHT ATTENTION ⚠` and `1 firmware update(s) available via LVFS [UPDATE ⚠]` warnings for Microsoft KEK CA on motherboards with NVRAM write constraints (e.g. Haswell Z97).
- **Live Package Triage & Auto-Refreshing GUI Dashboard (`crates/syspilot-tray`, `crates/syspilot-gui`)**:
  - Fixed frozen update counters in `status.json` by invoking live package triage (`check_pkgs: true`) upon daemon startup, pacman unlock events (`pacman_unlocked`), and the 1-hour periodic updater tick, while preserving fast (<50ms) low-I/O triage during resting 15-minute cycles.
  - Added non-blocking background filesystem watcher in `syspilot-gui` polling `status.json` mtime at 1 Hz, automatically updating the open desktop dashboard in real time upon upgrade completion without manual refresh.
- **Canonical Telemetry Ingestion & Native OS/Kernel Discovery (`crates/syspilot-core`)**:
  - Integrated `load_sys_health()` in `triage.rs` to ingest canonical `~/.local/state/system-health/summary.json` (Schema 2.0).
  - Added zero-fork native fallbacks (`detect_kernel()` via `/proc/sys/kernel/osrelease`, `detect_os()` via `/etc/os-release`), permanently resolving "Kernel unknown" and generic "Linux" labels.
- **XDG Autostart Generator Invariant (`autostart/syspilot.desktop`)**:
  - Added `X-systemd-skip=true` to prevent `systemd-xdg-autostart-generator` from generating duplicate `app-syspilot@autostart.service` on KDE Plasma 6 Wayland and GNOME.
- SRE verification: `dev-tools/verify-rust.sh -q` ➔ 32/32 unit tests PASS, Clippy clean, fmt clean. Certified by Auditor Argon Pro (`BP-ARGON-20261031-INCIDENT-001`).

## [2.0.0-alpha.1] - 2026-10-30

### Fixed / Slint Maintenance Action Grid & Typography Centering (`38de341`)
- **Action Button Grid Standardization (`maintenance_card.slint`)**:
  - Enforced a uniform `width: 175px` across all 7 action buttons in System Maintenance cards, replacing ragged, text-dependent button widths with an aligned right-hand action column.
  - Set `min-height: 68px` on `MaintenanceCard` ensuring uniform card proportions.
- **Pixel-Perfect Typography & Vertical Centering (`action_button.slint`, `status_badge.slint`, `appwindow.slint`)**:
  - Standardized interactive buttons and HUD header badge to a shared `height: 32px`.
  - Added explicit `vertical-alignment: center` and `horizontal-alignment: center` to `ActionButton`, `StatusBadge`, and the Copilot metadata header badge, eliminating upward text shift and optical baseline misalignment.
  - SRE verification: `dev-tools/verify-rust.sh -q` ➔ 31/31 unit tests PASS, Clippy clean, fmt clean.

### Fixed / Slint Navigation Bar & Vertical Stretch Constraint (`9f96ab1`)
- **Slint Layout Engine Optimization (`appwindow.slint`, `tab_button.slint`)**:
  - Enforced `vertical-stretch: 0` and fixed `height: 36px` on `TabButton` and `HorizontalLayout` navigation bar, as well as top HUD header and error banners.
  - Assigned `vertical-stretch: 1` exclusively to active tab view containers (Dashboard, System Maintenance `ScrollView`, and Copilot diagnostic console).
  - Eliminated the UI bug where `TabButton` expanded vertically to ~280px upon switching to System Maintenance or Copilot, pushing cards 4–7 out of the visible screen.
  - SRE verification: `dev-tools/verify-rust.sh -q` ➔ 31/31 unit tests PASS, Clippy clean, fmt clean.

### Added / Phase 4: Packaging Cutover & Legacy Python Retirement (`0aae6c6` ➔ `346390d`)
- **Total Python Runtime Emancipation**:
  - Retired 3,802 lines of legacy Python code: `core/triage.py`, `core/copilot_config.py`, `gui/syspilot_gui.py`, `bin/syspilot-sentinel`, `systemd/syspilot-sentinel.service`, `systemd/syspilot-sentinel.timer`.
  - Upgraded `packaging/PKGBUILD` to v2.0.0 pure Rust release build (`-p syspilot-tray -p syspilot-gui`).
  - Purged runtime dependencies: dropped `python` and `python-pyqt6`; added minimal runtime graphics libraries `fontconfig`, `freetype2`, and `hicolor-icon-theme`.
- **Desktop Launcher & XDG Autostart Decoupling**:
  - Implemented dedicated application launcher `packaging/syspilot.desktop` (`Exec=syspilot --gui`) for desktop application menus (KDE Kickoff, GNOME Dash, rofi/wofi).
  - Preserved `autostart/syspilot.desktop` (`Exec=syspilot --tray`) strictly for background tray autostart.
- **Deterministic FAF Runner & Repair Integration**:
  - Added CLI fast-path routing `--faf-repair|--faf-setup` in `bin/syspilot` resolving project tree, `/usr/lib/syspilot/bin`, and PATH.
  - Installed `bin/syspilot-faf-repair` directly to `/usr/bin/syspilot-faf-repair`.
- **SRE Post-Implementation Audit (`SRE-AUDIT-20261030-PATCH-016-PHASE-4-POST`) by Auditor Argon**:
  - Audited commit `0aae6c6`; rejected initial packaging due to FM-1 (FAF isolation), FM-2 (desktop entry conflation), FM-3 (missing `sys-health` in optdepends), FM-4 (ShellCheck SC1007), and FM-5 (README drift).
  - Designed and certified resilient drop-in blueprint in commit `346390d`.
  - Added `'sys-health: canonical system diagnostics and maintenance engine'` to `PKGBUILD` `optdepends`.
  - Formal certification: **CERTIFIED [Argon]** for `346390d`. Test suite: 31/31 unit tests PASS, Clippy clean, fmt clean.

### Added / Multi-Agent CLI Adapter & Hardened Flag Negotiation (`b85dbf3`)
- **Discrete Token Parsing & Flag Adaptation (`crates/syspilot-core/src/copilot.rs`)**:
  - Implemented token-aware flag negotiation converting `-i` / `--prompt-interactive` to `-p` (`--print`) for non-interactive execution without corrupting agent names (`sys-info`) or colliding with flags like `--project` or `--profile`.
  - Added binary identification engine `is_agy_command` protecting against false positives (`pedagogy`, `strategy-tool`).
  - Added discrete token inspection and shell array safety in `bin/syspilot` using `eval "custom_cmd=($SYSPILOT_COPILOT_CMD)"`.
  - Enforced environment variable precedence over `~/.config/syspilot/config.env` values.
- **SRE Post-Implementation Audit (`SRE-AUDIT-20261030-PATCH-016-MULTI-AGENT-POST`) by Auditor Argon**:
  - Formal audit rejected naive substring replacement in commit `8a28b73`.
  - Architected and certified hardened blueprint in commit `b85dbf3`.
  - Added regression test suite: `test_agy_command_identification`, `test_agy_flag_adaptation_hygiene` (workspace test suite: 31/31 passing).

### Added / System Maintenance Suite & AI Copilot Workspace (PATCH-016 Phase 3)
- **Central Terminal Runner (`crates/syspilot-core/src/terminal.rs`)**:
  - Centralized terminal execution engine across the entire workspace (re-exported in `syspilot-tray`).
  - Dynamic discovery for 7 terminal emulators (`konsole`, `ghostty`, `kitty`, `alacritty`, `gnome-terminal`, `foot`, `xterm`) + universal fallback for custom emulators (`wezterm`, `urxvt`, `terminator`) without panics.
  - Slot reservation (`MAX_TERMINALS = 8`) and background child reaper thread.
- **System Maintenance Suite Tab (`appwindow.slint`)**:
  - Dedicated interactive tab with 7 maintenance actions: 3-tier orphan package triage, regional mirror benchmark/ranking, safe cache maintenance, deep clean, CVE advisory inspection, LVFS firmware upgrade, and pacman package pre-caching.
- **Native AI Copilot Workspace (`crates/syspilot-core/src/copilot.rs` & Slint)**:
  - Zero-dependency configuration parser reading `~/.config/syspilot/config.env` and `~/.config/goose/config.yaml`.
  - Dynamic recipe resolution cascade honoring `SYSPILOT_GOOSE_RECIPE`, user recipe folder, packaged recipe (`copilot-admin.yaml`), and development tree.
  - SRE 1-Click Battle-Tested Playbooks: FAF client repair, Steam / Proton launch fix, .pacnew surgical merging, PipeWire audio reset.
  - Non-blocking asynchronous query dispatching with atomic in-flight debouncing (`AtomicBool`) preventing concurrent process spawns.
- **SRE Post-Implementation Audit (`SRE-AUDIT-20261030-PATCH-016-PHASE-3-POST`) by Auditor Argon**:
  - Resolved FM-1 (Goose CLI 1.57+ argument separation: `--recipe` + `--params` vs `--text` isolation).
  - Resolved FM-2 (universal fallback in `build_terminal` eliminating `unreachable!()` panic).
  - Resolved FM-3 (dynamic recipe cascade eliminating hardcoded `eos-admin.yaml`).
  - Resolved FM-4 (debouncing playbook triggers in Slint UI and Rust runtime).
  - Added unit tests: `test_terminal_custom_fallback`, `test_goose_recipe_resolution` (workspace test suite: 28/28 passing).

### Added / Architectural Migration (PATCH-016 Phases 1 & 2)
- **Cargo Workspace Architecture**:
  - Initialized workspace root managing `crates/syspilot-core`, `crates/syspilot-tray`, and `crates/syspilot-gui`.
  - Migrated legacy `rust-tray` to `crates/syspilot-tray`, reducing background RAM to ~5.7 MB RSS on KDE Plasma Wayland.
- **Headless Core Triage Engine (`syspilot-core`)**:
  - Pure Rust implementation of system triage, CVE security audit (`arch-audit`), hardware firmware LVFS probe (`fwupd`), multi-backend host firewall (`firewalld`, `ufw`, `nftables`), 3-tier orphan package classification, and transient systemd unit filtering.
  - Zero Python dependencies for core diagnostics.
- **Native Slint Desktop GUI (`syspilot-gui`)**:
  - Implemented standalone 14 MB native executable using Slint 1.18.1.
  - Dual renderers (`renderer-femtovg` OpenGL + `renderer-software` fail-safe CPU rasterizer) for Maxwell / Wayland resilience.
  - Single instance locking via non-blocking `libc::flock`.
- **SRE Post-Implementation Audit (`SRE-AUDIT-20261030-PATCH-016-PHASE-1-2-POST`) by Auditor Argon**:
  - Triaged and resolved systray warning vs GUI green state discrepancy.
  - Implemented resilient Serde deserialization for `DiskUsage` and `StatusUpdates` (`#[serde(default)]`, alias `avail_gb`), guaranteeing 100% backward compatibility with `sys-health.sh` Schema 1.0.
  - Converted GUI state machine to fail-closed UI: removed optimistic mock defaults from `appwindow.slint`, added reactive error banner (`has_error`, `error_message`), and neutral initial states (`--` / `CONNECTING...`).
  - Added hermetic unit test `test_deserialize_schema_1_0_disk_compatibility` (workspace test suite: 24/24 passing).

---

## [1.2.1] - 2026-10-30

### Added / Fixed
- **PATCH-015 — Universal Secure Boot Resilience & Harmless NVRAM Quirk Classifier (`fwupd`)**:
  - Implemented zero-cost (<0.05ms) pure Python Secure Boot detection in `core/triage.py` (`is_secure_boot_enabled()`).
  - Added universal hardware quirk classification for UEFI certificate updates (`uefi_kek`, `uefi_dbx`) failing on legacy platforms due to NVRAM buffer limits (`efivarsfs: Invalid argument`).
  - When Secure Boot is disabled on host, harmless failed certificate writes are bypassed from `pending_devices` to prevent infinite update loops.
  - Added GUI dashboard status indicator: `PASS ✔ (Hardware up to date • 1 harmless UEFI quirk bypassed)`.
  - Preserved full alert escalation for systems with active Secure Boot.

---

## [1.2.0] - 2026-10-30

### Added
- **PATCH-011 — Arch Linux Security Advisories & CVE Severity Highlighting (`arch-audit`)**:
  - Added non-blocking CVE telemetry in `core/triage.py` querying `arch-audit -u --json` with 3s timeout.
  - Added `Security Advisories (arch-audit)` row in GUI Dashboard *System Updates* with High/Critical CVE badges.
  - Added interactive `[🔍 INSPECT CVE]` action launching terminal CVE inspection.
  - Extended Rust Sentinel (`state.rs` & `tray.rs`) to escalate status to `NeedsAttention` and icon to `dialog-warning` when fixable High-Risk CVEs are detected.
- **PATCH-012 — Hardware Firmware & Peripherals Telemetry & Upgrade Action (`fwupd` / LVFS)**:
  - Added local firmware status probe via `fwupdmgr get-updates --no-unreported-check --json` in `core/triage.py`.
  - Added `Hardware Firmware (fwupd)` row in GUI Dashboard *Third-Party Updates* monitoring SSDs, UEFI, and peripherals.
  - Added safe, interactive `[⚡ UPGRADE FIRMWARE]` button running `fwupdmgr update` in terminal with user confirmation.
- **PATCH-013 — Multi-Backend Host Firewall & Shield Inspection (`firewalld` / `ufw` / `nftables`)**:
  - Implemented multi-backend host firewall detection in `core/triage.py` reading systemd state and default zone in <5ms.
  - Added `Host Firewall (Shield)` row in GUI Dashboard *System Health & Hygiene*.
  - Universalism & fail-safe: systems relying on perimeter routers (e.g. pfSense) report neutral `INFO ℹ` without false-positive alarms.
- **PATCH-014 — On-Demand Package Pre-Caching (`[⚡ PRE-CACHE PACKAGES]`)**:
  - Added `[⚡ PRE-CACHE PACKAGES]` action button in GUI Dashboard *System Updates* to download pending packages into pacman cache interactively before upgrading.
  - Strictly forbidden background sudo execution in Rust tray daemon to prevent TTY authentication failure.

---

## [1.1.1] - 2026-10-30

### Fixed
- **Post-Upgrade Tray State Desynchronization**:
  - Fixed an issue where the tray icon remained an amber warning triangle (`dialog-warning` / `NeedsAttention`) after upgrades completed until the 3600s updater timer elapsed.
  - Implemented `effective_updates(&self)` in `tray.rs` prioritizing clean `SystemSnapshot` state (`updates_total == 0`) over stale background polling cache.
  - Model cache invalidation: reset internal `tray.updates = None` in `refresh()` whenever authoritative telemetry drops to zero updates.
  - Re-evaluating updater hook: added pacman lock release transition detector (`pacman_unlocked`) in `sentinels_timer` spawning a non-blocking background check upon package manager exit.
  - Added unit test `test_effective_updates_cache_invalidation` verifying state precedence across snapshot and background cache.

---

## [1.1.0] - 2026-10-30

### Added
- **PATCH-009 — High-Performance 24/7 Rust Sentinel (`rust-tray`), Native D-Bus (`zbus 5.19`), IPC Single-Instance & Instant Responsiveness**:
  - Implemented ultra-lightweight Rust StatusNotifierItem daemon (`syspilot-tray`) running 24/7 in KDE Plasma Wayland and X11 sessions consuming only **~1.2 MB RAM and 0.0% CPU**.
  - Migrated D-Bus queries from periodic external `busctl` shell executions to native session bus calls via `zbus 5.19`, eliminating ~28,800 fork/exec calls per day.
  - Implemented `sentinels.rs`:
    - Non-blocking kernel reboot detection via `/proc/sys/kernel/osrelease` and `/usr/lib/modules/<version>`.
    - Intelligent pacman database lock monitor: differentiates running ALPM package managers (`pacman`, `yay`, `paru`, `pamac-daemon`) from orphaned `/var/lib/pacman/db.lck` locks.
    - Native `libc::statvfs` disk capacity measurements for `/` and `/home` directly in memory without shell forks.
  - Implemented `updater.rs`:
    - Async Tokio background worker evaluating official packages (`checkupdates` with isolated temporary DB in `/tmp` and auto-healing of stale locks).
    - Prioritized Core Package classification (`linux`, `systemd`, `nvidia`, `grub`, `dracut`, `glibc`, `pipewire`, `wireplumber`).
    - Async AUR update evaluation (`yay -Qua` / `paru -Qua`) and standalone third-party tools triage (`sys-health --software --json`).
    - **GameMode Freeze:** background disk and network scans are automatically paused during active gaming sessions.
  - Spillage-free context menu: flattened context menu to 5 ergonomic actions and rich multi-line tooltip.
  - Hermetic unit tests in `rust-tray/src/tests.rs` expanded to 10 comprehensive tests (`cargo test --locked`, 10/10 PASS).
- **PATCH-010 — Dynamic Hardware Platform & GPU Row & Universal Decoupled AI Copilot**:
  - Added `Hardware Platform & GPU` telemetry row under *System Health & Hygiene* dynamically querying CPU model and GPU architecture/driver via `/proc/cpuinfo` and `nvidia-smi`/`lspci`/`summary.json` without hardcoding.
  - Introduced configuration resolver for `~/.config/syspilot/config.env` (`SYSPILOT_COPILOT_CMD`, `COPILOT_LABEL`, `SYSPILOT_GOOSE_RECIPE`), allowing private custom copilot agents or terminal runners without modifying public git codebase.
  - Removed hardcoded "Goose SRE" labels from tabs and headers in favor of neutral `SysPilot AI Copilot`.
  - Packaging modernization: updated `packaging/PKGBUILD` to v1.1.0 with cargo release build and `syspilot-tray.service` user unit.

### Fixed
- **BUG-01 (Double Window on rapid clicks)**:
  - Added 1.5s atomic debounce in Rust tray `activate()`.
  - Added atomic `fcntl.flock` on `~/.local/state/syspilot/.gui.lock` and early `QLocalServer` binding in `gui/syspilot_gui.py` before heavy Qt widget hierarchy creation.
- **BUG-02 (Amber vs Green Desync Lag)**:
  - Synchronized `effective_status` between Python and Rust, eliminating lag between tray status and GUI dashboard components.
  - Reduced cold-start autotriage delay from 1000ms to 100ms.
- **Decoupling from embedded engine copy**:
  - Removed obsolete embedded copy of `bin/sys-health.sh` in favor of external canonical engine integration.

---

## [1.0.7] - 2026-10-16

### Fixed
- **PATCH-008 — SysPilot / sys-health Parity (Dual-Tier Orphan Telemetry & Severity Harmonization)**:
  - Eliminated false `PRE_FLIGHT_ATTENTION` (🟡) flight readiness degradation when benign orphan packages exist. In alignment with `sys-health.sh`, orphan presence is now strictly informational (`INFO ℹ`) and preserves `FLIGHT_READY` (🟢).
  - Implemented shared 3-tier classification in `core/triage.py` (`ORPHAN_SENSITIVE_PATTERNS`, `_orphan_sensitive_tag()`) matching `classify_orphan_tier()` in `sys-health.sh`:
    - **Tier 1 (Strict Unreferenced)**: candidates eligible for automatic pruning.
    - **Tier 2 (Optional for Apps)**: reverse optional dependencies.
    - **Tier 3 (Heuristically Sensitive)**: packages flagged as desktop, compositor, display manager, kernel, boot, graphics, or audio (e.g. `kwin-x11`).
  - Differentiated GUI display in `gui/syspilot_gui.py`:
    - When Tier 1 packages are detected: displays `INFO ℹ ({count} strict orphan(s) eligible for pruning)` with amber `🗑 PRUNE ORPHANS`.
    - When only Tier 2 or Tier 3 packages exist: displays `INFO ℹ (0 strict unreferenced • {count} candidates in review)` with cyan `🗑 REVIEW CANDIDATES`.
    - Only pacman query failures or database execution errors degrade readiness to `WARN ⚠`.
  - Aligned CLI scorecard (`syspilot -s`) to report informational cyan status for unrequired candidates rather than yellow warnings.
  - Implemented atomic state persistence (`.status.json.tmp.<pid>` -> `os.replace`) to prevent race conditions during concurrent triage reads.

## [1.0.6] - 2026-10-09

### Added
- **PATCH-007 — Deterministic 1-Click FAF Setup & Dynamic Launcher Resolver (`syspilot --faf-repair`)**:
  - Implemented `bin/syspilot-faf-repair`, an autonomous zero-token repair utility that checks prerequisites (`bwrap`, 32-bit Vulkan ICDs), synchronizes components via `update.sh perform`, and dynamically interrogates Steam libraries (including multi-mount `libraryfolders.vdf`) to sync `Game.prefs` with backup safety.
  - Automatically heals frozen/obsolete versioned shortcuts on `~/Desktop` and `~/.local/share/applications` by repointing them to the dynamic runner wrapper (`$HOME/faf-linux/run`), ensuring upstream background updates (`update.sh autoupdate-notify`) are never bypassed.
  - Added CLI fast-paths `--faf-repair` and `--faf-setup` to `bin/syspilot`.
  - Enhanced the `⚡ Setup / Repair FAF Client` playbook button on the Copilot tab in `gui/syspilot_gui.py`.
  - Updated `copilot/playbooks/faf_setup_guide.md` with 1-click self-healing commands, desktop integration best practices, and Scenario C troubleshooting.

## [1.0.5] - 2026-10-09

### Fixed
- **PATCH-005 — Transient Desktop Application Unit False Positive:** SysPilot now ignores failed user units only when systemd confirms that an `app-*.service` or `app-*.scope` candidate is both transient and assigned to `app.slice`. This prevents KDE/desktop launcher remnants, such as failed one-shot `app-java@….service` units, from incorrectly elevating Flight Readiness status while preserving persistent user daemons, all system failures, and generic transient `run-*.scope` diagnostics.

## [1.0.4] - 2026-10-05

### Added
- **Terminal Lifecycle Waiter & Automatic Dashboard Triage Refresh**: Terminal operations (`run_custom_terminal`, `run_guarded_upgrade_terminal`, etc.) are now monitored by a dedicated background thread. When the terminal window closes, `self.terminal_finished` emits on the Qt thread, triggering an instant, automatic `update_ui_from_state()`.
- **Window Focus Regain Refresh (`changeEvent`)**: Automatically refreshes telemetry when the SysPilot GUI window regains user focus (`ActivationChange`).
- **Konsole `--nofork` Process Isolation**: Configured `konsole --nofork` in `get_terminal_cmd` so that Konsole child processes block cleanly until closed, preventing detached zombie execution.
- **Dual-Tier Dependency Intelligence (Strict Orphans vs Optional Candidates)**:
  - `core/triage.py` now queries both `pacman -Qtdq` (strict unrequired orphans) and `pacman -Qdttq` (reverse optional dependencies like `luit` for `xterm`).
  - Strict orphans show as `WARN ⚠` with amber `🗑 PRUNE ORPHANS`, while optional-only packages display as `INFO ℹ (0 strict orphans • X optional candidate)` with a cyan `🗑 REVIEW CANDIDATES` button, keeping the audit section `ALL CLEAR ✔`.

### Fixed
- **GUM Interactive Selection Abort on Enter (`gum choose --no-limit`)**:
  - In `bin/sys-health.sh`, `gum choose --no-limit` requires pressing **[SPACE]** to mark `[✔]` before pressing **[ENTER]**. If users pressed Enter directly, Gum previously returned an empty selection and silently aborted.
  - Added visual checkbox prefixes (`--cursor-prefix="[ ] "`, `--unselected-prefix="[ ] "`, `--selected-prefix="[✔] "`).
  - Added smart single-candidate confirmation fallback: if only 1 package is in the list and the user presses Enter without Space, `gum confirm` automatically asks `"Did you want to remove '<pkg>'?"` defaulting to Yes.
  - Added warning advice when multiple packages are present without Space toggles.

---

## [1.0.3] - 2026-10-05

### Added
- **GUM & Sys-Health Aesthetic UI Redesign (PATCH-003)**:
  - Replaced amorphous cards with high-contrast, contiguous 2-column grid tables mirroring Charm GUM and `sys-health.sh` (`render_audit_section`).
  - Standardized on fixed-width 270px component column with ANSI delimiter line (`│`) and zebra-striped row backgrounds (`#090d15` / `#0f172a`).
  - **Dynamic Severity HUD Header**: GUM double-border top box that dynamically changes color and glow based on system issue severity:
    - 🔴 Red (`#ef4444` / ANSI 196) for `ACTION_REQUIRED`.
    - 🟡 Amber / Gold (`#ffaf00` / ANSI 214) for `PRE_FLIGHT_ATTENTION`.
    - 🔵 Cyan (`#38bdf8` / ANSI 81) when `GameMode` is active.
    - 🟢 Green (`#4ade80` / ANSI 82) for `FLIGHT_READY`.
  - Added real-time environment telemetry chip directly inside HUD: `kernel`, `uptime`, `root storage`, and active `GPU`.
  - Implemented crisp monospace typography (`Hack`, `DejaVu Sans Mono`, `Noto Sans Mono`) for 100% legibility on high-resolution displays.
  - Redesigned action buttons with GUM terminal palette (`gumBtnGreen`, `gumBtnCyan`, `gumBtnAmber`).

---

## [1.0.2] - 2026-10-05

### Added
- **Orphan Packages Dashboard Indicator & Triage**: Added `check_orphan_packages()` to `core/triage.py` using `pacman -Qtdq` (~100ms execution, zero-root). Unrequired dependencies are surfaced directly on the **🛡 System Health & Disk State** card with an interactive `🗑 Prune Orphans` terminal launcher.
- **Reboot Pending Visibility**: Added dynamic amber warning banner on the Dashboard and desktop notification alerts when running kernel modules on disk are replaced by system updates.
- **Cold-Startup Autotriage**: Initial non-blocking asynchronous background sweep (`QTimer.singleShot(1000, ...)`) on GUI startup to ensure package telemetry is immediately accurate after cold boot or desktop login.
- **Periodic Background Refresh**: Hourly automated package update sweeps during standard desktop operations (respecting GameMode inhibition).
- **Configuration Conflicts (.pacnew) on Dashboard**: Direct `.pacnew` status line on the primary Flight Readiness card.
- **Enhanced CLI Flight Readiness Scorecard (`syspilot -s`)**: Displays real-time orphan package counts and reboot pending status in terminal output.

### Fixed
- **Periodic Cache Erasure (Discrepancy with Terminal Upgrades)**: Fixed a critical issue where 5-minute background watchdog checks with `check_pkgs=False` were clobbering `status.json` with empty update stubs, causing the Dashboard to falsely report 0 pending updates while the terminal upgrade showed pending packages.
- **Stale Lock Auto-Healing in `checkupdates`**: Added automatic recovery from orphaned `/tmp/checkup-db-$UID/db.lck` locks before executing `checkupdates`.
- **Status Classification Semantics**: Pending regular updates and unrequired orphan packages now properly elevate the flight readiness state to `PRE_FLIGHT_ATTENTION` (🟡) with detailed `status_reasons` instead of reporting a false `FLIGHT_READY` (🟢).

---

## [1.0.1] - 2026-10-04

### Added
- **Dynamic AI Model Discovery**: Lightweight, zero-token parser reading `~/.config/goose/config.yaml` to detect active provider, model name, and thinking effort (`get_active_model_details()`).
- **Header AI Model Badge**: Added active AI engine badge (`🤖 <model>`) next to the Refresh button in the GUI header with rich tooltips detailing provider and config file path.
- **Stream-JSON Event Processing**: Refactored `CopilotWorker` to run Goose in event stream mode (`--output-format stream-json --no-session`).
- **Single-Line Diagnostic Indicators**: Formatted `toolRequest` diagnostic actions cleanly (e.g., `⚙️ [Diagnostic Check] shell: ping -c 1 192.168.1.1`) rather than dumping unformatted terminal outputs into the chat view.
- **Execution Telemetry Footer**: Displays execution metrics cleanly at the bottom of copilot answers (model, token count, USD cost).
- **CLI Flag `--skill` Dynamic Reporting**: Reports real-time active model target dynamically.

### Fixed
- **Recipe Model/Provider Conflicts**: Removed hardcoded `goose_provider` and `goose_model` defaults from `copilot/recipe.yaml`, fully respecting user configuration in `~/.config/goose/config.yaml`.
- **Chat Window Log Flooding**: Prevented multi-kilobyte background diagnostic dumps from burying the synthesized AI response.

---

## [1.0.0] - 2026-10-04

### Added
- **Initial Release of SysPilot**: Autonomous, token-lean SRE desktop copilot and health sentinel for Arch Linux & derivatives.
- **5-Tab PyQt6 Desktop Suite**:
  - Tab 1: Lean Flight Readiness Dashboard (updates, third-party apps, system health, disk state).
  - Tab 2: System Maintenance (interactive orphan triage, mirror ranking, safe maintenance, deep clean, `.pacnew` manager).
  - Tab 3: Autonomous AI Copilot (Goose SRE assistant).
  - Tab 4: SRE Skill & Persona Blueprint (`sys-pilot-admin` directives editor, playbook inspector).
  - Tab 5: Settings & XDG Autostart management.
- **Zero-Root Local Triage Engine (`core/triage.py`)**: 0-token diagnostics evaluating systemd failed units, disk thresholds, pacnew files, kernel replacement, and package updates.
- **GameMode Integration**: D-Bus and `gamemoded` lock detection to completely inhibit background telemetry and notifications during gaming sessions.
- **System Tray Sentinel Daemon (`bin/syspilot-sentinel`)**: Background monitor with dynamic colored tray icons and non-intrusive desktop notifications.
- **CLI Fast-Paths**: Terminal scorecard (`syspilot -s`), fast JSON triage (`syspilot -j`), and direct passthroughs to `sys-health.sh` modules (`--audit`, `--upgrade`, `--maintenance`, `--orphans`, `--mirrors`, `--gaming`).
- **Onboarding Wizard**: 30-second layman setup wizard for configuring AI Copilot providers (Google Gemini, OpenAI, Anthropic, Ollama).
