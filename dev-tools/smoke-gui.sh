#!/usr/bin/env bash
# [SRE-TOOLING: Deterministic Dual-Skin Runtime Smoke Test for SysPilot GUI]
# Validates LCARS and Classic Slint skin initialization, single-frame rendering,
# and clean exit (0) using SLINT_BACKEND=winit-software + LIBGL_ALWAYS_SOFTWARE=1.
set -Eeuo pipefail
IFS=$'\n\t'

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
project_root="${SYSPILOT_PROJECT_ROOT:-$(cd -- "$script_dir/.." && pwd -P)}"

quiet=0
gui_bin="${SYSPILOT_GUI_BIN:-}"

while (( $# > 0 )); do
    case "$1" in
        -q|--quiet)
            quiet=1
            shift
            ;;
        --bin)
            gui_bin="${2:?--bin requires a path to syspilot-gui}"
            shift 2
            ;;
        *)
            echo "Usage: $0 [-q|--quiet] [--bin <path>]" >&2
            exit 1
            ;;
    esac
done

fail_smoke() {
    local step="$1"
    local reason="$2"
    if (( quiet )); then
        echo "GUI_SMOKE: FAIL | STEP=${step} | SUMMARY=${reason} | TARGET=syspilot-gui"
    else
        echo "Error (${step}): ${reason}" >&2
    fi
    exit 1
}

target_base="${CARGO_TARGET_DIR:-$project_root/target}"
if [[ "$target_base" != /* ]]; then
    target_base="$project_root/$target_base"
fi

probe_target_space() {
    local probe="$1"
    while [[ ! -d "$probe" && "$probe" != "/" ]]; do
        probe=$(dirname -- "$probe")
    done
    df -PkT "$probe" 2>/dev/null | awk 'NR==2 {printf "%s\t%s\t%s\n", $2, $5, $7}' || true
}

low_space_reason() {
    local log_file="${1:-}"
    local fs_info fstype avail_kb mount_pt avail_mb
    fs_info=$(probe_target_space "$target_base")
    IFS=$' \t\n' read -r fstype avail_kb mount_pt <<< "$fs_info"
    if [[ -n "$avail_kb" && "$avail_kb" =~ ^[0-9]+$ ]]; then
        avail_mb=$((avail_kb / 1024))
        if (( avail_kb < 1048576 )) || { [[ -n "$log_file" && -f "$log_file" ]] && grep -qiE 'No space left on device|ENOSPC|file truncated' "$log_file"; }; then
            printf 'insufficient %s space on %s (%sMiB free at %s; use disk-backed CARGO_TARGET_DIR=/var/tmp/syspilot-target)' "${fstype:-fs}" "$target_base" "$avail_mb" "${mount_pt:-/}"
            return 0
        fi
    fi
    return 1
}

if [[ -z "$gui_bin" ]]; then
    IFS=$' \t\n' read -r _pre_fs _pre_kb _pre_mp <<< "$(probe_target_space "$target_base")"
    if [[ -n "${_pre_kb:-}" && "$_pre_kb" =~ ^[0-9]+$ ]] && (( _pre_kb < 262144 )); then
        fail_smoke "disk_space" "insufficient ${_pre_fs:-fs} space on ${target_base} ($((_pre_kb / 1024))MiB free at ${_pre_mp:-/}; use disk-backed CARGO_TARGET_DIR=/var/tmp/syspilot-target)"
    fi
    if ! (cd -- "$project_root" && cargo build --locked -p syspilot-gui >/tmp/syspilot-gui-smoke-build.log 2>&1); then
        space_msg=$(low_space_reason /tmp/syspilot-gui-smoke-build.log || true)
        if [[ -n "$space_msg" ]]; then
            fail_smoke "build" "cargo build -p syspilot-gui failed: ${space_msg} (see /tmp/syspilot-gui-smoke-build.log)"
        fi
        fail_smoke "build" "cargo build -p syspilot-gui failed (see /tmp/syspilot-gui-smoke-build.log)"
    fi
    gui_bin="$target_base/debug/syspilot-gui"
fi

[[ -x "$gui_bin" ]] || fail_smoke "binary" "syspilot-gui binary not executable at $gui_bin"

tmp_dir=$(mktemp -d "${TMPDIR:-/tmp}/syspilot-gui-smoke.XXXXXX")
trap 'rm -rf "$tmp_dir"' EXIT

if [[ "${SYSPILOT_GUI_SMOKE_NO_LOCK:-0}" != "1" ]] && command -v flock >/dev/null 2>&1; then
    smoke_lock_file="${SYSPILOT_GUI_SMOKE_LOCK:-${TMPDIR:-/tmp}/syspilot-gui-smoke-${EUID:-0}.lock}"
    exec 9>"$smoke_lock_file"
    flock -w 30 9 || fail_smoke "lock" "timed out waiting for GUI smoke serialization lock (${smoke_lock_file})"
fi

mkdir -p "$tmp_dir/home" "$tmp_dir/state/system-health" "$tmp_dir/config/syspilot"
now_iso=$(date -u +"%Y-%m-%dT%H:%M:%SZ")
cat > "$tmp_dir/state/system-health/summary.json" <<EOF
{
  "schema_version": "2.0.0",
  "status": "FLIGHT_READY",
  "timestamp": "$now_iso",
  "counts": { "errors": 0, "warnings": 0 },
  "environment": { "kernel": "6.12.1-arch1-1" },
  "gaming": { "detected": false }
}
EOF

has_dri_render_node() {
    local dev
    for dev in /dev/dri/renderD*; do
        if [[ -r "$dev" && -w "$dev" ]]; then
            return 0
        fi
    done
    return 1
}

run_skin_smoke() {
    local skin="$1"
    local backend="$2"
    local gl_env=()
    if [[ "$backend" == "winit-software" ]]; then
        gl_env=(LIBGL_ALWAYS_SOFTWARE=1)
    fi
    if [[ -n "${WAYLAND_DISPLAY:-}" || -n "${DISPLAY:-}" ]]; then
        env HOME="$tmp_dir/home" XDG_STATE_HOME="$tmp_dir/state" XDG_CONFIG_HOME="$tmp_dir/config" \
            SLINT_BACKEND="$backend" "${gl_env[@]}" \
            timeout 10s "$gui_bin" --smoke --skin "$skin"
    elif [[ "$backend" == "winit-software" ]] && command -v cage >/dev/null 2>&1; then
        env HOME="$tmp_dir/home" XDG_STATE_HOME="$tmp_dir/state" XDG_CONFIG_HOME="$tmp_dir/config" \
            WLR_BACKENDS=headless LIBGL_ALWAYS_SOFTWARE=1 SLINT_BACKEND=winit-software \
            timeout 10s cage -s -- "$gui_bin" --smoke --skin "$skin"
    elif [[ "$backend" == "winit-software" ]] && command -v xvfb-run >/dev/null 2>&1; then
        env HOME="$tmp_dir/home" XDG_STATE_HOME="$tmp_dir/state" XDG_CONFIG_HOME="$tmp_dir/config" \
            SLINT_BACKEND=winit-software LIBGL_ALWAYS_SOFTWARE=1 \
            timeout 10s xvfb-run -a "$gui_bin" --smoke --skin "$skin"
    else
        return 42
    fi
}

is_transient_femtovg_egl_oom() {
    local backend="$1"
    local log_file="$2"
    [[ "$backend" == "winit-femtovg" && -f "$log_file" ]] || return 1
    grep -qiE 'FemtoVG Renderer:.*(\[3003\] out of memory|EGL_BAD_ALLOC)' "$log_file"
}

gpu_vram_hint() {
    command -v nvidia-smi >/dev/null 2>&1 || return 1
    local line
    line=$(nvidia-smi --query-gpu=memory.used,memory.total,memory.free --format=csv,noheader,nounits 2>/dev/null | head -n 1 || true)
    [[ -n "$line" ]] || return 1
    local used total free
    IFS=',' read -r used total free <<< "$line"
    used="${used//[[:space:]]/}"
    total="${total//[[:space:]]/}"
    free="${free//[[:space:]]/}"
    [[ "$used" =~ ^[0-9]+$ && "$total" =~ ^[0-9]+$ && "$free" =~ ^[0-9]+$ ]] || return 1
    printf 'VRAM %s/%sMiB (%sMiB free)' "$used" "$total" "$free"
}

backends=("winit-software")
if [[ -n "${WAYLAND_DISPLAY:-}" || -n "${DISPLAY:-}" ]] && has_dri_render_node; then
    backends+=("winit-femtovg")
fi

egl_max_retries="${SYSPILOT_GUI_SMOKE_EGL_RETRIES:-2}"
[[ "$egl_max_retries" =~ ^[0-9]+$ ]] || egl_max_retries=2
settle_secs="${SYSPILOT_GUI_SMOKE_SURFACE_SETTLE_SECS:-0.2}"
total_egl_retries=0
femtovg_ran=0

for backend in "${backends[@]}"; do
    for skin in lcars classic; do
        if [[ "$backend" == "winit-femtovg" ]]; then
            if (( femtovg_ran )) && [[ "$settle_secs" != "0" ]]; then
                sleep "$settle_secs"
            fi
            femtovg_ran=1
        fi
        smoke_log="$tmp_dir/smoke-${backend}-${skin}.log"
        attempt=0
        rc=0
        while true; do
            rc=0
            run_skin_smoke "$skin" "$backend" >"$smoke_log" 2>&1 9>&- || rc=$?
            if (( rc == 42 )); then
                if (( quiet )); then
                    echo "GUI_SMOKE: SKIP | no display server (WAYLAND_DISPLAY/DISPLAY), cage, or xvfb-run"
                else
                    echo "GUI_SMOKE: SKIP (no display server, cage, or xvfb-run available)"
                fi
                exit 0
            elif (( rc == 0 )); then
                break
            elif (( attempt < egl_max_retries )) && is_transient_femtovg_egl_oom "$backend" "$smoke_log"; then
                attempt=$((attempt + 1))
                total_egl_retries=$((total_egl_retries + 1))
                backoff="${SYSPILOT_GUI_SMOKE_BACKOFF_SECS:-}"
                if [[ -z "$backoff" ]]; then
                    if (( attempt == 1 )); then
                        backoff="0.5"
                    else
                        backoff="1.0"
                    fi
                fi
                [[ "$backoff" == "0" ]] || sleep "$backoff"
                continue
            else
                cp -f "$smoke_log" /tmp/syspilot-gui-smoke-err.log 2>/dev/null || true
                first_err=$(grep -m1 '[^[:space:]]' "$smoke_log" | tr '|' '_' || true)
                extra_diag=""
                if is_transient_femtovg_egl_oom "$backend" "$smoke_log"; then
                    vram_info=$(gpu_vram_hint || true)
                    extra_diag="; persisted after ${attempt} EGL retry(s)${vram_info:+; ${vram_info}}"
                    if [[ -n "$vram_info" ]]; then
                        printf 'DIAG_VRAM: %s\n' "$vram_info" >> /tmp/syspilot-gui-smoke-err.log 2>/dev/null || true
                    fi
                fi
                fail_smoke "render-${backend}-${skin}" "syspilot-gui --smoke --skin ${skin} (${backend}) failed (rc=${rc}: ${first_err:-non-zero exit}${extra_diag}; log: /tmp/syspilot-gui-smoke-err.log)"
            fi
        done
    done
done

backends_csv=$(IFS=,; echo "${backends[*]}")
retry_tag=""
if (( total_egl_retries > 0 )); then
    retry_tag=" | EGL_RETRIES: ${total_egl_retries}"
fi
if (( quiet )); then
    echo "GUI_SMOKE: PASS | SKINS: lcars,classic | BACKENDS: ${backends_csv}${retry_tag} | TARGET: syspilot-gui"
else
    echo "✔ Dual-Skin Runtime Smoke Test passed (skins: lcars, classic; backends: ${backends_csv}${retry_tag})."
fi
exit 0
