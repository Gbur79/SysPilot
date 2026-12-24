# ✈️ SysPilot

> **The Token-Lean SRE Desktop Copilot & Sentinel for Arch Linux & Derivatives**  
> *Ultra-lightweight 24/7 Rust Sentinel (~3.2 MB RAM) • Dual-Skin Cockpit (Classic & Star Trek LCARS) • Functional Stardate Engine • Zero token waste • Native D-Bus.*

---

<img width="902" height="751" alt="image" src="https://github.com/user-attachments/assets/c2720ce8-8bef-4d11-83d2-cac23b243281" />

<img width="904" height="783" alt="image" src="https://github.com/user-attachments/assets/1739eb87-c309-481f-9f3a-261410d3d579" />

LCARS UI

<img width="1009" height="714" alt="image" src="https://github.com/user-attachments/assets/af8af5a1-9540-47aa-8aca-a586793d9e1c" />

<img width="931" height="649" alt="image" src="https://github.com/user-attachments/assets/1c92e4ef-6710-46b9-9fbf-c36b842fadd4" />

## 🌟 Overview

**SysPilot** bridges the gap between passive Linux command-line diagnostics and everyday desktop operations. Instead of waiting for the system to break or running heavy scripts, **SysPilot** employs a decoupled two-tier architecture:

1. **Ultra-Lightweight 24/7 Rust Sentinel (`syspilot-tray`):** Runs continuously in the background consuming only **~3.2 MB RAM and 0.0% CPU**. Communicates directly with the system and user session bus via native D-Bus (`zbus 5.19`, zero `busctl` fork/exec), tracks pending kernel reboots, pacman database locks, disk capacity, and queries pending updates with automatic GameMode freeze.
2. **On-Demand Graphical Dashboard (`syspilot --gui`):** Native Slint 1.19 desktop dashboard with kernel-level single-instance enforcement (`libc::flock`), dynamic Hardware Platform & GPU telemetry, 1-click guarded system upgrades, orphan cleanup, mirror ranking, and an interactive **AI Copilot** console.

Unlike generic AI assistants that hallucinate or blindly execute destructive shell commands, SysPilot pairs an execution runner with the specialized **`copilot-admin` SRE skill** (built upon battle-tested token-lean Linux systems engineering).

---

## 💡 The Token-Lean & Decoupled Philosophy

Most AI agents on Linux waste tens of thousands of tokens by indiscriminately dumping raw system logs (`dmesg`, `journalctl`), asking random questions, and trying out obsolete Ubuntu fixes.

**SysPilot flips this model on its head:**

```
                  ┌───────────────────────────────────────────────┐
                  │          STEP 0: Local Triage Engine          │
                  │     (0 tokens / 0 cost / 100% Determinism)    │
                  │  Discovers updates, failed units, disk, pacnew│
                  └───────────────────────┬───────────────────────┘
                                          │
                                          ▼
                  ┌───────────────────────────────────────────────┐
                  │       STEP 1: Embedded SRE Playbooks          │
                  │   (0 tokens / Instant Battle-Tested Knowledge)│
                  │   FAF runner, Proton GE, PipeWire, .pacnew    │
                  └───────────────────────┬───────────────────────┘
                                          │
                      Only when complex reasoning is required
                                          ▼
                  ┌───────────────────────────────────────────────┐
                  │     STEP 2: SysPilot AI Copilot               │
                  │    (Surgical context: ~400 - 900 tokens)      │
                  │    Model receives pre-filtered root causes    │
                  │       Cost: $0.0001 | Latency: ~1.5s          │
                  └───────────────────────────────────────────────┘
```

By having the local Rust sentinel and triage engine perform 100% of the heavy lifting for free, the AI Copilot receives only the exact surgical slice of telemetry needed to resolve the fault.

---

## 🛡️ Core Features

- **Ultralight 24/7 Rust Sentinel (`syspilot-tray`):**
  - Native StatusNotifierItem (SNI) implementation (`ksni 0.3`) and kernel-filtered `inotify` watcher (`notify 9.0`, `EventKindMask::CORE`) for KDE Plasma Wayland and X11 desktops (~3.2 MB RSS).
  - Native D-Bus client (`zbus 5.19`) for zero-fork GameMode queries.
  - Immediate detection of un-rebooted kernel upgrades by monitoring `/usr/lib/modules/<version>`.
  - Non-blocking disk space queries using `libc::statvfs` directly without invoking external shell binaries.
  - Intelligent pacman lock monitor: distinguishes active package manager operations from orphaned `/var/lib/pacman/db.lck` files.
- **Native Rust CLI Fast-Path (`crates/syspilot-cli`):** Zero-fork Rust `syspilot` entrypoint handles `-s`/`--status`, `-j`/`--json`, `--tray`, `--gui`, `-v`, and `-h` directly via `syspilot-core::models` (`O_NOFOLLOW | O_NONBLOCK` + `fstat`, SIGHUP-isolated `--gui` spawn), delegating heavy/interactive operations (`--audit`, `--upgrade`, `--copilot`, `--self-update`) to `bin/syspilot` fallback (`lib/syspilot/bin/syspilot`).
- **Zero-Subprocess `systemd1` D-Bus & ALPM Local DB Probes (`services.rs`, `orphans.rs`, `updater.rs`):** Queries failed system/user units natively over `zbus` (`org.freedesktop.systemd1`), classifies orphan packages directly from `/var/lib/pacman/local/*/desc` without `pacman` forks, and checks standalone tool update caches via `btime`-gated local JSON (`spawn_count() == 0`).
- **Cross-Boot Telemetry Freshness & Previous-Boot GPU/PCIe Forensics (`previous_boot.rs`):** Gates cached pre-boot `summary.json` against `/proc/stat` `btime`, verifies previous boot shutdown status and GPU/PCIe hardware faults (`NVRM: Xid` decoding, PCIe AER fatal/nonfatal errors, `nvidia-drm` modeset failures) via bounded unprivileged `journalctl` probes (`boot_id`-cached), and flags stale caches (`(PRE-BOOT)`) while keeping unclean-shutdown and GPU fault alerts visible.
- **Universal Post-Update Reboot, Kernel/DKMS & PCIe Link Safety Guard (`reboot_safety.rs`):** Zero-subprocess inspection of `/usr/lib/modules/<version>` (`modules.dep`, `modules.builtin`, `.ko`/`.ko.zst` zstd header verification), DMI SMBIOS BIOS metadata, and sysfs PCIe link width/speed negotiation for active PCI `0x03` GPUs (`nvidia`, `amdgpu`, `i915`, `xe`), escalating to `ACTION_REQUIRED` (`CRITICAL REBOOT RISK`) on broken modules or surfacing degraded PCIe links across Dashboard, Tray, and Copilot telemetry.
- **Zero-Subprocess Gaming & Vulkan Readiness Probe (`gaming.rs`):** Instant verification of driver-matched 64-bit and 32-bit Vulkan ICDs (`/usr/lib` and `/usr/lib32` for Steam/Proton), CPU `scaling_governor`, hybrid GPU `runtime_status`, and battery power state with zero external subprocesses.
- **Arch Trust Triad (Zero-Root Invariant):** Hard `libc::getuid() == 0` refusal in both `syspilot-tray` and `syspilot-gui`; all mutating maintenance operations run transparently in the user's interactive terminal.
- **Asynchronous Package Update Intelligence:**
  - Evaluates pending official repository updates (`checkupdates` isolated via `CHECKUPDATES_DB` under `$XDG_RUNTIME_DIR/syspilot/checkupdates` and inter-process `flock` synchronization) and AUR packages (`yay`/`paru`).
  - Distinguishes **Core System Updates** (kernel, systemd, glibc, dracut, grub, mesa, nvidia) from regular packages.
  - Auto-heals stale lockfiles, enforces graceful process-group termination (`SIGTERM` -> `SIGKILL`), and applies cold-boot failure hysteresis (`UpdateCheckState`).
  - Suspends all background update and disk checks during active gaming sessions (GameMode Freeze).
  - **On-Demand Package Pre-Caching (`[⚡ PRE-CACHE PACKAGES]`):** Interactively pre-downloads multi-gigabyte package archives into `/var/cache/pacman/pkg` prior to initiating the full upgrade, minimizing system lock times.
  - **Native Repository Mirrorlist Health & Pre-Flight Guard (`mirrors.rs`):** Natively parses `/etc/pacman.conf` `Include` directives, evaluates Arch and distro mirrorlist `mtime` age and server redundancy in pure Rust (`0` forks), and probes primary mirror reachability with network control-plane offline protection (with backward-compatible `sys-health` `checks.mirrors` fallback). Telemetry surfaces across the Dashboard (`LCARS` & `Classic`), Tray Sentinel tooltip/menu, and SRE Telemetry export. When the primary Arch repository mirror is unreachable (`primary DEAD`), clicking **Guarded System Upgrade** displays a pre-flight warning modal offering 1-click mirror ranking before proceeding.
- **Security & Vulnerability Intelligence (`arch-audit`):**
  - Instant, non-blocking CVE tracking parsing official Arch Linux Security Tracker data (`security.archlinux.org`).
  - Distinguishes benign utility updates from High/Critical remote code execution or privilege escalation zero-days.
  - Automatically escalates Rust Tray Sentinel status and tooltip when actionable security advisories are detected, paired with an interactive `[🔍 INSPECT CVE]` terminal audit.
- **Wireless Peripheral Battery Monitoring (`syspilot-core::peripheral_power`):**
  - **Tier 1 (Zero-Config `sysfs`):** Automatically monitors wireless keyboards, mice, and gamepads exposed under `/sys/class/power_supply/*` (`scope == "Device"`, e.g. Logitech Unifying/Bolt, Bluetooth HOGP) in the Tray Sentinel tooltip and low-battery (`<= 10%`) `POD 00` / `Exception Telemetry` alerts.
  - **Tier 2 (OpenRazer `sysfs` + Isolated Razer HyperSpeed DualLink & Wired Mode):** Queries `0x00/0xBF` (`GET_MULTIDEVICE_STATUS_V2`) on Razer wireless `1532:0290`/`00b7` control `hidraw` interface `02` (never keyboard input `00`/`01`/`03`/`04`) on a `60s` `Tier1Link` cadence with zero RF wakeup, escalating immediately to a `Full` probe on wake or wired/dongle topology edges (`613s` periodic `Full` cadence). Supports wired USB mode (`1532:0292` DeathStalker V2 Pro, `1532:00b6` DeathAdder V3 Pro) via OpenRazer `razerkbd`/`razermouse` `sysfs` (`charge_level`, `charge_status`, `poll_rate`, `dpi`, `firmware_version`) or `tx 0x1f` `hidraw` fallback, syncs wireless sibling LKG caches across cable unplugs, deduplicates mixed-mode offline wireless ghosts, retains cached state on contention/transient misses, and preserves Last-Known-Good offline percentages (`offline (last X%)`) keyed by `pid{:04x}`.
- **Hardware Firmware & Peripherals Telemetry (`fwupd` / LVFS):**
  - Full visibility into firmware status for NVMe/SATA SSDs, wireless dongles (Logitech Unifying), TPMs, and motherboard UEFI.
  - **12h Clean-Only Probe Cache (`firmware_cache.json`):** Caches verified clean (`updates_count == 0`) `fwupdmgr` results in an atomic `0600`, symlink-safe sidecar under `$XDG_STATE_HOME/syspilot/` gated by host `btime` and 12h TTL (`43_200s`) to eliminate redundant cold-start D-Bus waits; bypassed unconditionally by GUI `04 REFRESH DATA` and post-task triage.
  - Interactive, guarded `[⚡ UPGRADE FIRMWARE]` action running LVFS updates in an isolated terminal.
  - **Universal NVRAM Resilience:** Smart hardware-quirk classification that bypasses oversized UEFI certificates (KEK/dbx) on platforms with legacy BIOS NVRAM buffer limits when Secure Boot is disabled, eliminating false-positive warning loops.
- **Endpoint Host Firewall Inspection (Shield):**
  - High-speed (<5ms) multi-backend inspector verifying `firewalld`, `ufw`, or `nftables` state and active zones.
  - Follows the SRE Universalism Standard: machines relying on upstream perimeter routers (e.g. pfSense) report neutral `INFO ℹ` without false alerts.
- **Native Slint Desktop Cockpit (`syspilot-gui`):**
  - Ultra-fast native GUI built with Slint 1.19 and dual renderers (FemtoVG OpenGL + software CPU rasterizer fallback).
  - Single instance locking via non-blocking `libc::flock`.
  - Dynamic **Hardware Platform & GPU** telemetry row detecting CPU architecture, GPU model, active driver stack, and PCIe link width/speed negotiation (`DOWNGRADED` alert on link degradation) without hardcoded assumptions.
  - Responsive status synchronization & dual-skin `ATTENTION` / `RED ALERT` warning banners driven by the semantic `syspilot-core::view` layer (`RowSeverity`, `AttentionView`).
- **🖖 Star Trek Okuda 1987 LCARS Dual-Skin Cockpit:**
  - **Authentic LCARS 1987 Architecture:** Faithful recreation of Michael Okuda's iconic Star Trek interface design, featuring curved 2D structural elbows, segmented pill pods, authentic color accents (Pumpkin `#ffaa66`, Gold `#ffcc00`, Lavender `#cc99cc`, Ice Blue `#99ccff`, Alert Red `#ef4444`), and typography powered by the embedded Antonio condensed font.
  - **Dynamic Astronomical Stardate Engine:** Built-in real-time mathematical stardate calculator based on the Gregorian UTC calendar ($STARDATE = YEAR + \frac{\text{day of year}}{\text{days in year}} + \frac{\text{seconds since midnight}}{86400.0}$), generating authentic stardates (e.g. `STARDATE 2026.311.64`) updated dynamically every 10 seconds.
  - **1-Click Holodeck Runtime Switching (`HOLODECK ⇄`):** Switch instantly between the modern Classic Cyberpunk theme and the Star Trek LCARS Cockpit. The active skin choice is persistently saved to `~/.config/syspilot/skin` and restored on cold starts.
  - **Content-Aware Dynamic Window Geometry ($H(N)$):** Eliminated static window dimensions and empty black space. The window height scales proportionally based on active tab and pod count ($590\text{px}$ Dashboard, $630\text{px}$ Maintain for 8 items, $780\text{px}$ AI Copilot), preserving snug 36px OLED breathing margins.
  - **SRE Universalism Hardening:** Zero hardcoded distribution or hardware assumptions. Distribution branding is parsed dynamically from `/etc/os-release`, GPU telemetry is queried with zero-fork sysfs/drm detection across NVIDIA, AMD, Intel, and virtualized DRI, root storage reports universal root capacity, and firewall inspection uses neutral multi-backend telemetry.
  - **OLED Glassmorphism & High-Contrast Readability:** Hardware-accelerated glowing pods, breathing status indicator, subtle depth effects, and strict left-aligned typography ($x = 138\text{px}$) compliant with WCAG AAA contrast ratios.
- **Universal & Configurable AI Copilot:**
  - Seamlessly configured via `~/.config/syspilot/config.env` (`SYSPILOT_COPILOT_CMD`, `SYSPILOT_GOOSE_RECIPE`, `COPILOT_LABEL`).
  - Supports private agent profiles or native terminal runners without modifying public codebase.
  - 30-second layman graphical onboarding wizard for Google Gemini Flash, OpenAI, Claude, or local Ollama.
- **Dedicated System Maintenance Suite:**
  - 1) **Orphan Package Triage & Prune:** Interactive 3-tier orphan purger preserving optional dependencies (`optdepends`).
  - 2) **Refresh & Rank Regional Mirrors:** Benchmarks and ranks fastest regional mirrors with atomic fallback safety.
  - 3) **Safe Maintenance:** Trims pacman cache (retains last 2), vacuums journal logs, and cleans temporary artifacts.
  - 4) **Deep Clean:** Purges user Trash, browser caches, thumbnail caches, and legacy diagnostic runs.
  - 5) **Security Advisories (CVE Triage):** Deep CVE inspection powered by `arch-audit`.
  - 6) **Hardware Firmware Upgrade (LVFS):** Upgrades firmware for NVMe, UEFI, and attached peripherals via `fwupdmgr`.
  - 7) **Pre-Cache Packages:** Interactively pre-downloads large packages ahead of maintenance without locking pacman.
  - 8) **SysPilot Suite Self-Update & GitHub Sync:** Displays installed version (`vX.Y.Z`) and upstream release status across CLI, Tray Sentinel, and Dual-Skin GUI (`Classic` & `LCARS`), with origin-aware guidance (`Pacman`/`AUR`, `GitClone`, `Standalone`) and 1-click atomic `--release-only` rebuild for source installs.
- **Deterministic 1-Click FAF (Forged Alliance Forever) Setup (`syspilot --faf-repair`):**
  - Verifies 32-bit Vulkan ICDs, syncs `Game.prefs` across Steam libraries, and generates dynamic launcher wrappers.

---

## 🖥️ Graphical Dashboard Layout

The SysPilot native Slint GUI features a **dual-skin architecture** (switchable on the fly via the `HOLODECK ⇄` button, with persistent preference in `~/.config/syspilot/skin`):
- **🖖 Star Trek LCARS 1987 Skin:** Faithful Okuda 2D layout with dynamic Stardate HUD, curved structural elbows, glowing pods, and high-contrast WCAG AAA typography.
- **✈ Classic Cyberpunk Skin:** Modern dark minimalist cockpit with high-density card containers and direct action buttons.

The cockpit is organized into 3 streamlined, high-density tabs with proportional dynamic height ($590\text{px}$ Dashboard, $630\text{px}$ Maintenance, $780\text{px}$ AI Copilot):

1. **✈ Dashboard (01 DASHBOARD):** Real-time operational cockpit categorized into 3 synchronized telemetry pods/cards:
   - **System Health & Hygiene:** Kernel & modules sync, root storage (`/`), host firewall shield, failed systemd units, and dynamic Hardware Platform & GPU telemetry.
   - **System Updates:** Core system packages (kernel/drivers), official repository updates, AUR packages, security advisories (CVE tracking), and repository mirrorlist health (with pre-flight warning modal before guarded upgrades when primary mirror is dead).
   - **Third-Party & Peripherals:** Hardware firmware (LVFS / `fwupd`) and orphan package detection, paired with quick action triggers (`RUN GUARDED UPGRADE`, `DIAGNOSTIC AUDIT`, `PRUNE ORPHANS`).
2. **🛠 System Maintenance (02 MAINTAIN):** 8 atomic, battle-tested maintenance pods/cards:
   - 1) **Orphan Package Triage & Prune:** Interactive 3-tier orphan purger preserving optional dependencies (`optdepends`).
   - 2) **Refresh & Rank Regional Mirrors:** Benchmarks and ranks fastest regional mirrors with atomic backup.
   - 3) **Safe Maintenance & Cache Trimming:** Trims pacman cache (retains last 2), vacuums journal logs (>14 days), and cleans old run logs.
   - 4) **Deep Clean:** Purges user Trash, browser caches, and thumbnail caches.
   - 5) **Security Advisories (CVE Triage):** Deep CVE inspection powered by `arch-audit`.
   - 6) **Hardware Firmware Upgrade (LVFS):** Upgrades firmware for NVMe, UEFI, and attached peripherals via `fwupdmgr`.
   - 7) **Pre-Cache Packages:** Interactively pre-downloads large packages ahead of maintenance without locking pacman.
   - 8) **SysPilot Suite Self-Update & GitHub Sync:** Shows installed suite version (`vX.Y.Z`), detects install origin (`Pacman`, `GitClone`, `Standalone`), and performs atomic `--release-only` rebuilds for source installs.
3. **🛡 Tactical Playbooks & AI Telemetry (03 PLAYBOOKS):** Deterministic SRE diagnostic hub featuring:
   - 1-click battle-tested playbooks: **GPU & Crash Triage**, **FAF Client Repair**, **Steam / Proton Readiness**, **Reconcile .pacnew**, **PipeWire Audio Fix**, and **Custom User Playbooks** auto-discovered from `~/.config/syspilot/playbooks/*.sh`.
   - **Passive SRE Telemetry & Sanitized Bundle Export (`Copy SRE Telemetry for AI` / `Export Sanitized Bundle`):** Generates zero-subprocess Markdown diagnostics enriched with ALPM kernel/GPU driver versions, PCIe link state, BIOS version, and previous-boot GPU/Xid anomalies, scrubs home paths, usernames, IPs, and MAC addresses in pure Rust, and exports atomic `0600` (`<= 64 KiB`) crash bundles to `~/.local/state/syspilot/exports/`.
   - Pluggable multi-agent CLI launcher (`--copilot-shell`): Seamlessly routes interactive sessions to Google Antigravity CLI (`agy`), Goose, or custom local runners.

---

## 🔨 Installation & Building from Source

### Prerequisites
On Arch Linux / EndeavourOS:
```bash
sudo pacman -S --needed base-devel rust cargo fontconfig freetype2
```

### Build & Deploy
```bash
git clone https://github.com/Gbur79/SysPilot.git
cd SysPilot

# Recommended: build, verify, install to ~/.local/{bin,lib}, register source_repo for --self-update,
# and restart syspilot-tray.service if active (use --release-only to skip clippy/tests):
./dev-tools/build-and-install.sh

# Manual release install (note: run build-and-install.sh at least once to register source_repo):
cargo build --release --locked
cp target/release/syspilot target/release/syspilot-tray target/release/syspilot-gui bin/syspilot-faf-repair ~/.local/bin/
install -Dm755 bin/syspilot ~/.local/lib/syspilot/bin/syspilot

# Optional (source installs with Razer 1532:0290/0292/00b6/00b7 devices; packaged builds install this automatically):
# If upgrading from an older source install with the legacy 60- rule, remove it first:
# sudo rm -f /etc/udev/rules.d/60-razer-hyperspeed-uaccess.rules
sudo install -Dm644 packaging/65-razer-hyperspeed-uaccess.rules /etc/udev/rules.d/65-razer-hyperspeed-uaccess.rules
sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=hidraw
```

---

## 🚀 Quick Start & CLI Reference

### 1. Launching SysPilot
```bash
# Launch the Graphical Dashboard & Tray Icon
syspilot

# Launch minimized to system tray (used for autostart)
syspilot --tray

# Print instant terminal flight readiness scorecard (0 tokens)
syspilot -s

# Output machine-readable JSON triage
syspilot -j
```

### 2. Maintenance Operations via CLI
```bash
# Run Guarded System Upgrade (pre-flight checks -> upgrade -> post-audit)
syspilot -u

# Audit and update standalone applications (AUR, Flatpak, UV, Goose)
syspilot --software

# Interactive 3-tier orphan package resolver
syspilot -o

# Benchmark and rank fastest regional mirrors
syspilot --mirrors

# Run safe maintenance (pacman cache trim & journal vacuum)
syspilot -m

# Run deep clean (trash, thumbnails, browser caches)
syspilot -d

# Check gaming & Steam/Proton readiness
syspilot -g

# Setup or repair Forged Alliance Forever (FAF) & fix desktop shortcuts
syspilot --faf-repair
```

### 3. Asking the AI Copilot from CLI
```bash
# Ask Copilot to diagnose a specific issue
syspilot --copilot "Why is my sound crackling on headphones?"

# Launch an interactive SRE Copilot terminal session
syspilot --copilot-shell

# Inspect active SRE skill directives, guardrails, and loaded playbooks
syspilot --skill
```

### 4. Enabling Autostart on Login
```bash
syspilot --enable-autostart
```
*(Manages `~/.config/autostart/syspilot.desktop` pointing to `syspilot --tray`).*

---

## 📦 Directory Structure

```text
sysPilot/
├── Cargo.toml                   # Cargo Workspace root (syspilot-core, syspilot-cli, syspilot-tray, syspilot-gui)
├── bin/
│   ├── syspilot                 # Shell fallback router for heavy/interactive & root-prompt workflows
│   └── syspilot-faf-repair      # Deterministic FAF runner & shortcut repair tool
├── crates/
│   ├── syspilot-core/           # Headless triage engine, zbus systemd1, ALPM orphan parser, btime/previous-boot gates, semantic view, mirrors, CVE, LVFS, firewall, terminal & playbooks
│   ├── syspilot-cli/            # Native Rust CLI fast-path (`syspilot -s/-j/--tray/--gui/-v/-h`)
│   ├── syspilot-tray/           # High-performance 24/7 Rust StatusNotifierItem Tray Sentinel (~3.2 MB RAM)
│   └── syspilot-gui/            # Native Slint Desktop Cockpit (Dashboard, Maintenance Suite & SRE Playbooks)
├── copilot/
│   ├── recipe.yaml              # Public AI SRE recipe definition
│   ├── skills/
│   │   └── sys-pilot-admin/     # Token-Lean Copilot system instructions (SKILL.md)
│   ├── playbooks/               # Battle-tested recipes (FAF, Proton, Audio, Pacnew)
│   └── quirks/                  # Generic hardware & architecture quirks
├── dev-tools/
│   ├── bench-footprint.sh       # SRE /proc/<pid>/smaps_rollup footprint & resource benchmark
│   ├── build-and-install.sh     # One-step test, compile & install helper
│   ├── check-deps.sh            # Non-mutating Cargo dependency dry-run & pinning auditor
│   ├── dump-fixture.sh          # SRE host telemetry & mock rig fixture dumper
│   ├── lint-universalism.sh     # Zero-subprocess & zero-root universalism linter
│   ├── smoke-gui.sh             # Dual-Skin (LCARS & Classic) headless/FemtoVG GUI smoke harness
│   ├── test-cli.sh              # SRE hermetic CLI & packaging test suite
│   └── verify-rust.sh           # SRE hermetic verification script (fmt, clippy, tests, --cov, --mutants-diff)
├── autostart/
│   └── syspilot.desktop         # XDG autostart entry for background tray sentinel
├── packaging/
│   ├── 65-razer-hyperspeed-uaccess.rules # Control-interface-only uaccess rule for Razer HyperSpeed hidraw
│   ├── PKGBUILD                 # Pure Rust Arch Linux / AUR package specification (v2.1.25)
│   └── syspilot.desktop         # Application menu desktop launcher (Exec=syspilot --gui)
└── systemd/
    └── syspilot-tray.service    # User systemd service for 24/7 Rust Sentinel
```

---

## 📜 Case Study: The FAF (Forged Alliance Forever) Miracle

Setting up Forged Alliance Forever on Arch Linux is notoriously difficult: the AUR package only ships the Java frontend, requiring manual orchestration of Steam Linux Runtime containers (`pressure-vessel`), custom Proton GE wine prefixes, 32-bit Vulkan drivers, and cross-copying configuration files from Windows directories.

With **SysPilot Copilot**, a user simply clicks **„Setup / Repair FAF Client”** or types *„Setup FAF”*. The Copilot:
1. Verifies multilib and 32-bit NVIDIA/AMD driver stacks locally via `syspilot` telemetry.
2. Deploys the isolated `faf-linux` runner inside `~/faf-linux`.
3. Automatically syncs `Game.prefs` from the Steam Proton compatdata directory into the FAF prefix.
4. Generates dynamic desktop and application menu shortcuts pointing to the runner wrapper (`~/faf-linux/run`), preventing version-freeze and preserving automatic background updates (`syspilot --faf-repair`).
5. Completes in seconds, saving hours of manual debugging and ensuring game night with family is never cancelled.

---

## 📄 License & Community Independence

SysPilot is open-source software licensed under the **Apache License 2.0**.
*SysPilot is an independent community project and is not officially affiliated with EndeavourOS, Arch Linux, or Block Inc. (Goose).*
