# Hardware Quirks: NVIDIA Maxwell (GM204 / GTX 970) & DKMS Management

## 1. Hardware & Driver Architecture
* **Target Architecture:** NVIDIA GeForce GTX 970 (4GB VRAM: 3.5GB fast + 0.5GB segmented, GM204 Maxwell).
* **Official Driver Branch:** `nvidia-580xx-dkms` (along with `nvidia-580xx-utils`, `nvidia-580xx-settings`, and `lib32-nvidia-580xx-utils`).
* **Kernel Drivers in Use:** Proprietary `nvidia` (modules: `nvidia`, `nvidia_modeset`, `nvidia_uvm`, `nvidia_drm`).

---

## 2. Critical Hardware Constraints & Upstream Pitfalls

### A. Driver Packages Incompatible with Maxwell:
* **`nvidia-open` (Open-Source GPU Kernel Modules):**  
  Maxwell architecture (GM204) **lacks the GSP firmware processor** required by modern open-source NVIDIA kernel modules (GSP support begins with Turing: RTX 20xx / GTX 16xx). Attempting to install `nvidia-open` will prevent the display server from initializing.
* **Standard `nvidia` package:**  
  The mainline `nvidia` package in official Arch Linux repositories frequently transitions to newer driver branches that drop legacy architecture support. Maxwell requires the legacy DKMS branch (`580xx`).

### B. Nouveau Limitations (Open-Source Fallback):
* The open-source `nouveau` driver **lacks dynamic reclocking support** for Maxwell GM204 without signed firmware. As a result, GPUs running on `nouveau` remain locked at low base boot clocks (~135 MHz), providing roughly ~10% nominal 3D performance and failing modern Steam/Proton workloads.
* In Dracut or Mkinitcpio configs, nouveau should be explicitly blacklisted or omitted when proprietary drivers are deployed.

### C. Display Server Compatibility: Wayland-Only Plasma & Legacy X11:
* **KDE Plasma 6.8+ is Wayland-only:** `/usr/share/xsessions/` no longer ships by default; only `/usr/share/wayland-sessions/` exists.
* **Xorg 26 ABI `28.0` Pitfall (CRITICAL):** `xorg-server >= 26` bumps Video Driver ABI to `28.0`, which the legacy `nvidia-580xx-utils` branch (final Maxwell branch; `590+` dropped Maxwell/Pascal/Volta) rejects, unloading `nvidia_drv.so` with `module requirement mismatch` / `no screens found`. If SDDM remains at its default `DisplayServer=x11`, boot stalls silently at `Reached target Graphical Interface`.
* **Required SDDM Configuration:** Configure SDDM to run natively on Wayland via `/etc/sddm.conf.d/10-wayland.conf`:
  ```ini
  [General]
  DisplayServer=wayland
  GreeterEnvironment=QT_WAYLAND_SHELL_INTEGRATION=layer-shell

  [Wayland]
  CompositorCommand=kwin_wayland --drm --no-lockscreen --no-global-shortcuts --locale1
  ```
  On multi-monitor or DisplayPort MST setups, also sync the greeter display layout (`/var/lib/sddm/.config/kwinoutputconfig.json`).
* **XWayland vs Xorg:** `xorg-xwayland` runs inside Wayland via EGL/GBM/Vulkan (does **not** load `nvidia_drv.so`) and works cleanly with `nvidia-580xx`. Avoid `Option "IgnoreABI" "true"` as the primary fix on Wayland-only desktops.
* **Historical Wayland Caveats on Maxwell:** Older Maxwell cards on proprietary drivers can occasionally exhibit DPMS wakeup quirks or pacing jitter in specific fullscreen workloads; verify `nvidia-drm.modeset=1` and explicit sync support.

### D. "Fliplock Jitter" in Xorg Logs (Legacy X11 Sessions Only):
* On legacy X11/Xorg sessions, harmless messages such as `Failed to request fliplock` may appear in `/var/log/Xorg.0.log`. These represent display-pipe synchronization negotiation under KWin and can be safely ignored unless accompanied by hard GPU lockup errors (`NVRM: Xid`).

### E. Automated Hardware Detection Helpers & Nouveau Injection:
* Some automated distribution helper tools may map legacy Maxwell GPUs to Nouveau or attempt to inject open drivers into dracut/initramfs configs.
* **SRE DIRECTIVE:** If running the proprietary `nvidia-580xx-dkms` branch, ensure open drivers (`nouveau`) are not forced into initramfs or dracut configurations, as doing so can prevent proprietary module initialization and lock clock speeds.

### F. Display Topology & DP 1.2 MST Daisy-Chain (60 Hz Bandwidth Limits):
* **MST Daisy-Chaining:** When driving dual 2560x1440 (1440p) displays daisy-chained over a single DisplayPort 1.2 link, the combined pixel bandwidth reaches the physical link limit (~17.28 Gbps).
* **Refresh Rate Invariant:** At 1440p in DP 1.2 MST daisy-chain configurations, refresh rates must remain at 60 Hz. Attempting to force higher refresh rates (e.g. 144 Hz) exceeds link bandwidth and results in link drops or black screens.
* **SRE DIRECTIVE:** In MST daisy-chain topologies, 60 Hz per display is standard and intentional; do not treat 60 Hz as an anomaly.
