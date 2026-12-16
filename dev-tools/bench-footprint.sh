#!/usr/bin/env bash
# [SRE-TOOLING: Footprint Benchmark Engine for SysPilot Tray]
# Reads /proc/$pid telemetry (smaps_rollup, status, fd, task status) and validates resource budgets.
set -Eeuo pipefail

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
project_root="${SYSPILOT_PROJECT_ROOT:-$(cd -- "$script_dir/.." && pwd -P)}"

quiet=0
smoke=0
forced_bin=""
structural_only=0

while [[ $# -gt 0 ]]; do
    case "$1" in
        -q|--quiet)
            quiet=1
            shift
            ;;
        --smoke)
            smoke=1
            shift
            ;;
        --bin)
            if [[ -z "${2:-}" ]]; then
                echo "Usage: $0 [--smoke] [-q|--quiet] [--bin <path>] [--structural-only]" >&2
                exit 1
            fi
            forced_bin="$2"
            shift 2
            ;;
        --bin=*)
            forced_bin="${1#--bin=}"
            if [[ -z "$forced_bin" ]]; then
                echo "Usage: $0 [--smoke] [-q|--quiet] [--bin <path>] [--structural-only]" >&2
                exit 1
            fi
            shift
            ;;
        --structural-only)
            structural_only=1
            shift
            ;;
        *)
            echo "Usage: $0 [--smoke] [-q|--quiet] [--bin <path>] [--structural-only]" >&2
            exit 1
            ;;
    esac
done

spawned_pid=""
tmp_state=""
# shellcheck disable=SC2329
cleanup() {
    if [[ -n "$spawned_pid" ]]; then
        pkill -TERM -P "$spawned_pid" 2>/dev/null || true
        kill -TERM "$spawned_pid" 2>/dev/null || true
        wait "$spawned_pid" 2>/dev/null || true
    fi
    if [[ -n "$tmp_state" && -d "$tmp_state" ]]; then
        rm -rf "$tmp_state"
    fi
}
trap cleanup EXIT

pid=""
tray_bin=""
stale_release=0
no_release=0
if (( ! smoke )) && [[ -z "$forced_bin" ]]; then
    pid=$(pgrep -x syspilot-tray | head -n 1 || true)
fi

if [[ -z "$pid" ]]; then
    target_base="${CARGO_TARGET_DIR:-$project_root/target}"
    if [[ "$target_base" != /* ]]; then
        target_base="$project_root/$target_base"
    fi
    # Locate candidate binary
    candidates=()
    if [[ -n "$forced_bin" ]]; then
        if [[ -f "$forced_bin" && -x "$forced_bin" ]]; then
            tray_bin="$forced_bin"
        fi
    elif (( smoke )); then
        candidates=(
            "$target_base/release/syspilot-tray"
            "$target_base/debug/syspilot-tray"
        )
    else
        candidates=(
            "$target_base/release/syspilot-tray"
            "$target_base/debug/syspilot-tray"
            "$HOME/.local/bin/syspilot-tray"
        )
    fi
    for candidate in "${candidates[@]}"; do
        if [[ -x "$candidate" ]]; then
            tray_bin="$candidate"
            break
        fi
    done

    if [[ "$tray_bin" == "$target_base/release/syspilot-tray" ]]; then
        watch_paths=()
        for p in \
            "$project_root/crates/syspilot-tray" \
            "$project_root/crates/syspilot-core" \
            "$project_root/Cargo.toml" \
            "$project_root/Cargo.lock"; do
            if [[ -e "$p" ]]; then
                watch_paths+=("$p")
            fi
        done
        if (( ${#watch_paths[@]} > 0 )); then
            stale_hit=$(find "${watch_paths[@]}" \( -name target -o -name '*.orig' \) -prune -o -type f \( -name '*.rs' -o -name 'Cargo.toml' -o -name 'Cargo.lock' \) -newer "$tray_bin" -print -quit 2>/dev/null || true)
            if [[ -n "$stale_hit" ]]; then
                stale_release=1
            fi
        fi
    fi

    if (( smoke )) && [[ -z "$forced_bin" && "$tray_bin" == "$target_base/debug/syspilot-tray" ]]; then
        structural_only=1
        no_release=1
    fi

    if [[ -z "$tray_bin" ]]; then
        if (( quiet )); then
            echo "FOOTPRINT: FAIL | syspilot-tray binary not found and no running process"
            echo "DIAG_1: STEP=bench;EXIT=1;TARGET=syspilot-tray"
            echo "DIAG_2: SUMMARY=binary not found"
        else
            echo "Error: syspilot-tray binary not found and no active instance running." >&2
        fi
        exit 1
    fi

    tmp_state=$(mktemp -d "${TMPDIR:-/tmp}/syspilot-bench-state.XXXXXX")
    for fd_path in "/proc/$$/fd/"*; do
        fd="${fd_path##*/}"
        if [[ "$fd" =~ ^[0-9]+$ ]] && (( fd > 2 )); then
            eval "exec ${fd}>&-" 2>/dev/null || true
        fi
    done
    used_dbus_session=0
    if command -v dbus-run-session >/dev/null 2>&1; then
        XDG_STATE_HOME="$tmp_state" dbus-run-session "$tray_bin" >/dev/null 2>&1 &
        spawned_pid=$!
        used_dbus_session=1
    elif (( smoke )); then
        if (( quiet )); then
            echo "FOOTPRINT: FAIL | dbus-run-session required for --smoke isolation"
            echo "DIAG_1: STEP=bench;EXIT=1;TARGET=syspilot-tray"
            echo "DIAG_2: SUMMARY=dbus-run-session not found"
        else
            echo "Error: dbus-run-session is required for --smoke isolation." >&2
        fi
        exit 1
    else
        XDG_STATE_HOME="$tmp_state" "$tray_bin" >/dev/null 2>&1 &
        spawned_pid=$!
    fi

    # Allow daemon to settle
    sleep 1.2
    if (( used_dbus_session )); then
        child_pid=$(pgrep -P "$spawned_pid" -x syspilot-tray | head -n 1 || true)
        spawned_comm=""
        if [[ -r "/proc/$spawned_pid/comm" ]]; then
            IFS= read -r spawned_comm < "/proc/$spawned_pid/comm" || spawned_comm=""
        fi
        if [[ -n "$child_pid" ]]; then
            pid="$child_pid"
        elif [[ "$spawned_comm" == "syspilot-tray" ]]; then
            pid="$spawned_pid"
        else
            if (( quiet )); then
                echo "FOOTPRINT: FAIL | syspilot-tray exited or failed to start inside dbus-run-session"
                echo "DIAG_1: STEP=bench;EXIT=1;TARGET=syspilot-tray"
                echo "DIAG_2: SUMMARY=syspilot-tray child PID not found"
            else
                echo "Error: syspilot-tray child process not found under dbus-run-session (PID $spawned_pid)." >&2
            fi
            exit 1
        fi
    else
        pid="$spawned_pid"
    fi
fi

if [[ ! -d "/proc/$pid" ]]; then
    if (( quiet )); then
        echo "FOOTPRINT: FAIL | PID $pid disappeared"
        echo "DIAG_1: STEP=bench;EXIT=1;TARGET=syspilot-tray"
        echo "DIAG_2: SUMMARY=process exited prematurely"
    else
        echo "Error: Process $pid terminated prematurely." >&2
    fi
    exit 1
fi

# Telemetry extraction
if [[ ! -f "/proc/$pid/smaps_rollup" ]]; then
    if (( quiet )); then
        echo "FOOTPRINT: FAIL | /proc/$pid/smaps_rollup not accessible"
        echo "DIAG_1: STEP=bench;EXIT=1;TARGET=syspilot-tray"
        echo "DIAG_2: SUMMARY=smaps_rollup missing"
    else
        echo "Error: /proc/$pid/smaps_rollup unreadable." >&2
    fi
    exit 1
fi

if [[ -n "$tray_bin" ]]; then
    sync "$tray_bin" 2>/dev/null || true
else
    sync "/proc/$pid/exe" 2>/dev/null || true
fi

private_dirty=$(grep -m1 '^Private_Dirty:' "/proc/$pid/smaps_rollup" | awk '{print $2}')
pss=$(grep -m1 '^Pss:' "/proc/$pid/smaps_rollup" | awk '{print $2}')
threads=$(grep -m1 '^Threads:' "/proc/$pid/status" | awk '{print $2}')
fds=$(find "/proc/$pid/fd" -mindepth 1 -maxdepth 1 2>/dev/null | wc -l || true)
voluntary_switches=$(awk '/voluntary_ctxt_switches:/ { sum += $2 } END { print sum+0 }' /proc/"$pid"/task/*/status 2>/dev/null || echo 0)

private_dirty=${private_dirty:-0}
pss=${pss:-0}
threads=${threads:-0}
fds=${fds:-0}

# Budget enforcement:
# Private_Dirty <= 2048 kB
# Pss <= 5500 kB (baseline ~5100 kB on isolated release launch post-ksni 0.3.8)
# Threads <= 8
# FDs <= 22
budget_pass=1
failures=()

if (( ! structural_only )); then
if (( private_dirty > 2048 )); then
    budget_pass=0
    failures+=("Private_Dirty: ${private_dirty}kB > 2048kB")
fi

if (( pss > 5500 )); then
    budget_pass=0
    failures+=("Pss: ${pss}kB > 5500kB")
fi
fi

if (( threads > 8 )); then
    budget_pass=0
    failures+=("Threads: ${threads} > 8")
fi

if (( fds > 22 )); then
    budget_pass=0
    failures+=("FDs: ${fds} > 22")
fi

stale_tag=""
if (( stale_release )); then
    stale_tag=" | STALE_RELEASE: YES"
elif (( no_release )); then
    stale_tag=" | NO_RELEASE: YES"
fi

if (( budget_pass )); then
    if (( quiet )); then
        echo "FOOTPRINT: PASS | PRIVATE_DIRTY: ${private_dirty}KB | PSS: ${pss}KB | THREADS: ${threads} | FDS: ${fds}${stale_tag}"
    else
        echo "✔ SysPilot Tray Footprint Benchmark Passed:"
        echo "  - Private_Dirty: ${private_dirty} kB (budget: <= 2048 kB)"
        echo "  - Pss:           ${pss} kB (budget: <= 5500 kB)"
        echo "  - Threads:       ${threads} (budget: <= 8)"
        echo "  - Open FDs:      ${fds} (budget: <= 22)"
        echo "  - Context Sw.:   ${voluntary_switches}"
        if (( stale_release )); then
            echo "Warning: target/release/syspilot-tray is older than source files (run 'cargo build --release --bin syspilot-tray' to refresh)." >&2
        fi
    fi
    exit 0
else
    if (( quiet )); then
        echo "FOOTPRINT: FAIL | PRIVATE_DIRTY: ${private_dirty}KB | PSS: ${pss}KB | THREADS: ${threads} | FDS: ${fds}${stale_tag}"
        echo "DIAG_1: STEP=bench;EXIT=1;TARGET=syspilot-tray"
        echo "DIAG_2: SUMMARY=${failures[*]}"
    else
        echo "Error: SysPilot Tray exceeded memory/thread footprint budget:" >&2
        for fail in "${failures[@]}"; do
            echo "  ✖ $fail" >&2
        done
        if (( stale_release )); then
            echo "Warning: target/release/syspilot-tray is older than source files (run 'cargo build --release --bin syspilot-tray' to refresh)." >&2
        fi
    fi
    exit 1
fi
