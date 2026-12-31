#!/usr/bin/env bash
# [SRE-TOOLING: Rust Verification Engine for SysPilot]
# Supports quiet 1-line NO_CHATTER mode for AI Hands / CI (-q)
set -Eeuo pipefail
IFS=$'\n\t'

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
script_repo_root=$(cd -- "$script_dir/.." && pwd -P)
project_root="${SYSPILOT_PROJECT_ROOT:-$script_repo_root}"

if [[ -f "$project_root/Cargo.toml" ]]; then
    target_dir="$project_root"
elif [[ -d "$project_root/crates/syspilot-tray" ]]; then
    target_dir="$project_root/crates/syspilot-tray"
elif [[ -d "$project_root/rust-tray" ]]; then
    target_dir="$project_root/rust-tray"
else
    target_dir="$project_root"
fi

real_cargo=$(command -v cargo 2>/dev/null || printf 'cargo')

quiet=0
mutants_target=""
mutants_filter="${SYSPILOT_MUTANTS_FILTER:-}"
mutants_pkgs=()
mutants_diff=0
mutants_list=0
test_timeout_secs="${SYSPILOT_TEST_TIMEOUT_SECS:-180}"
run_cov=0
cov_diff_only="${SYSPILOT_COV_DIFF:-0}"
gui_smoke=0
skip_footprint=0
mutants_only="${SYSPILOT_MUTANTS_ONLY:-0}"
prune_only=0
cov_fail_under="${SYSPILOT_COV_FAIL_UNDER:-}"
while (( $# > 0 )); do
    case "$1" in
        -q|--quiet)
            quiet=1
            shift
            ;;
        --gui-smoke)
            gui_smoke=1
            shift
            ;;
        --skip-footprint)
            skip_footprint=1
            shift
            ;;
        --mutants-only|--skip-prechecks)
            mutants_only=1
            shift
            ;;
        --prune-targets)
            prune_only=1
            shift
            ;;
        --cov|--coverage)
            run_cov=1
            shift
            ;;
        --cov-diff)
            run_cov=1
            cov_diff_only=1
            shift
            ;;
        --cov-fail-under)
            run_cov=1
            cov_fail_under="${2:?--cov-fail-under requires a percentage (0-100)}"
            shift 2
            ;;
        --mutants)
            mutants_target="${2:?--mutants requires a file path (e.g. crates/syspilot-core/src/firewall.rs)}"
            shift 2
            ;;
        --mutants-filter)
            mutants_filter="${2:?--mutants-filter requires a regex}"
            shift 2
            ;;
        --mutants-filter=*)
            mutants_filter="${1#*=}"
            if [[ -z "$mutants_filter" ]]; then
                echo "Error: --mutants-filter requires a non-empty regex" >&2
                exit 2
            fi
            shift
            ;;
        --mutants-diff)
            mutants_diff=1
            shift
            ;;
        --mutants-list)
            mutants_list=1
            shift
            ;;
        -p|--pkg)
            raw_pkg_list="${2:?$1 requires a crate package name (e.g. syspilot-core)}"
            IFS=',' read -ra _split_pkgs <<< "$raw_pkg_list"
            for _sp in "${_split_pkgs[@]}"; do
                if [[ -z "$_sp" ]]; then
                    echo "Error: empty package name in $1 '$raw_pkg_list'" >&2
                    exit 2
                fi
                mutants_pkgs+=("$_sp")
            done
            shift 2
            ;;
        --pkg=*)
            raw_pkg_list="${1#*=}"
            if [[ -z "$raw_pkg_list" ]]; then
                echo "Error: --pkg requires a non-empty crate package name" >&2
                exit 2
            fi
            IFS=',' read -ra _split_pkgs <<< "$raw_pkg_list"
            for _sp in "${_split_pkgs[@]}"; do
                if [[ -z "$_sp" ]]; then
                    echo "Error: empty package name in --pkg='$raw_pkg_list'" >&2
                    exit 2
                fi
                mutants_pkgs+=("$_sp")
            done
            shift
            ;;
        *)
            shift
            ;;
    esac
done
if [[ ! "$test_timeout_secs" =~ ^(0|[1-9][0-9]*)$ ]]; then
    echo "Error: SYSPILOT_TEST_TIMEOUT_SECS must be a non-negative integer (got: $test_timeout_secs)" >&2
    exit 2
fi
if (( ${#mutants_pkgs[@]} > 0 )) && [[ -z "$mutants_target" && -z "$mutants_filter" ]] && (( !mutants_diff && !mutants_list )); then
    echo "Error: -p/--pkg requires --mutants, --mutants-filter, --mutants-diff, or --mutants-list" >&2
    exit 2
fi
if (( mutants_list )) && [[ -z "$mutants_target" && -z "$mutants_filter" ]]; then
    mutants_diff=1
fi
if [[ "$mutants_only" != "0" && "$mutants_only" != "1" ]]; then
    echo "Error: SYSPILOT_MUTANTS_ONLY must be 0 or 1 (got: $mutants_only)" >&2
    exit 2
fi
allow_cross_root="${SYSPILOT_ALLOW_CROSS_ROOT:-0}"
if [[ "$allow_cross_root" != "0" && "$allow_cross_root" != "1" ]]; then
    echo "Error: SYSPILOT_ALLOW_CROSS_ROOT must be 0 or 1 (got: $allow_cross_root)" >&2
    exit 2
fi
if (( mutants_only )); then
    if [[ -z "$mutants_target" && -z "$mutants_filter" ]] && (( !mutants_diff && !mutants_list )); then
        echo "Error: --mutants-only requires --mutants, --mutants-filter, or --mutants-diff" >&2
        exit 2
    fi
    if (( run_cov || gui_smoke )); then
        echo "Error: --mutants-only cannot be combined with --cov or --gui-smoke" >&2
        exit 2
    fi
fi

if [[ ! -d "$target_dir" || (! -f "$target_dir/Cargo.toml" && ! -d "$target_dir/crates") ]]; then
    if (( quiet )); then
        echo "RUST_VERIFY: FAIL | TESTS: 0/0 | CLIPPY: SKIP | FMT: SKIP | TARGET: syspilot-workspace"
        echo "DIAG_1: STEP=init;EXIT=1;TARGET=$target_dir"
        echo "DIAG_2: SUMMARY=crate directory not found"
    else
        echo "Error: Target directory '$target_dir' not found or invalid." >&2
    fi
    exit 1
fi

canon_script_root=$(readlink -f -- "$script_repo_root" 2>/dev/null || printf '%s' "$script_repo_root")
canon_project_root=$(readlink -f -- "$project_root" 2>/dev/null || printf '%s' "$project_root")
if [[ -n "${SYSPILOT_PROJECT_ROOT:-}" && "$canon_project_root" != "$canon_script_root" ]] && (( !mutants_list )) && [[ "$allow_cross_root" != "1" ]]; then
    if (( quiet )); then
        echo "RUST_VERIFY: FAIL | TESTS: 0/0 | CLIPPY: SKIP | FMT: SKIP | TARGET: syspilot-workspace"
        echo "DIAG_1: STEP=cross_root;EXIT=2;TARGET=$canon_project_root"
        echo "DIAG_2: SUMMARY=SYSPILOT_PROJECT_ROOT differs from script root ($canon_script_root); unset it or pass SYSPILOT_ALLOW_CROSS_ROOT=1"
    else
        echo "Error: SYSPILOT_PROJECT_ROOT ($canon_project_root) differs from script root ($canon_script_root)." >&2
        echo "Run $canon_project_root/dev-tools/verify-rust.sh, unset SYSPILOT_PROJECT_ROOT, or pass SYSPILOT_ALLOW_CROSS_ROOT=1." >&2
    fi
    exit 2
fi

cd -- "$target_dir"
err_log="/tmp/syspilot-build-err.log"

cargo_target_base="${CARGO_TARGET_DIR:-$target_dir/target}"
if [[ "$cargo_target_base" != /* ]]; then
    cargo_target_base="$target_dir/$cargo_target_base"
fi
cur_ws=$(readlink -f -- "$target_dir" 2>/dev/null || printf '%s' "$target_dir")

probe_target_space() {
    local probe="$1"
    while [[ ! -d "$probe" && "$probe" != "/" ]]; do
        probe=$(dirname -- "$probe")
    done
    df -PkT "$probe" 2>/dev/null | awk 'NR==2 {printf "%s\t%s\t%s\n", $2, $5, $7}' || true
}

low_space_hint() {
    local log_file="${1:-}"
    local fs_info fstype avail_kb mount_pt avail_mb
    fs_info=$(probe_target_space "$cargo_target_base")
    IFS=$' \t\n' read -r fstype avail_kb mount_pt <<< "$fs_info"
    if [[ -n "$avail_kb" && "$avail_kb" =~ ^[0-9]+$ ]]; then
        avail_mb=$((avail_kb / 1024))
        if (( avail_kb < 1048576 )) || { [[ -n "$log_file" && -f "$log_file" ]] && grep -qiE 'No space left on device|ENOSPC|file truncated' "$log_file"; }; then
            printf 'low %s space on %s (%sMiB free at %s; use disk-backed CARGO_TARGET_DIR=/var/tmp/syspilot-target)' "${fstype:-fs}" "$cargo_target_base" "$avail_mb" "${mount_pt:-/}"
            return 0
        fi
    fi
    return 1
}

hygiene_prune_targets() {
    [[ "${SYSPILOT_SKIP_HYGIENE:-0}" == "1" ]] && return 0
    local max_gib="${SYSPILOT_TARGET_MAX_GIB:-28}"
    [[ "$max_gib" =~ ^[1-9][0-9]*$ ]] || max_gib=28
    local max_kb=$((max_gib * 1024 * 1024))

    local stray_target real_base real_stray
    real_base=$(readlink -f -- "$cargo_target_base" 2>/dev/null || printf '%s' "$cargo_target_base")
    for stray_target in "$target_dir"/crates/*/target; do
        [[ -d "$stray_target" ]] || continue
        real_stray=$(readlink -f -- "$stray_target" 2>/dev/null || printf '%s' "$stray_target")
        if [[ "$real_stray" != "$real_base" ]]; then
            rm -rf -- "$stray_target" 2>/dev/null || true
        fi
    done

    if [[ -d /var/tmp && "$target_dir" != /tmp/* ]]; then
        local cur_user vt_dir real_vt lock_f is_locked
        cur_user=$(id -un 2>/dev/null || printf '%s' "${USER:-}")
        if [[ -n "$cur_user" ]]; then
            while IFS= read -r -d '' vt_dir; do
                real_vt=$(readlink -f -- "$vt_dir" 2>/dev/null || printf '%s' "$vt_dir")
                [[ "$real_vt" == "$real_base" ]] && continue
                if [[ -n "$(find "$vt_dir" -maxdepth 2 -mmin -240 -print -quit 2>/dev/null || true)" ]]; then
                    continue
                fi
                is_locked=0
                if command -v flock >/dev/null 2>&1; then
                    for lock_f in "$vt_dir/.cargo-lock" "$vt_dir/debug/.cargo-lock"; do
                        if [[ -f "$lock_f" ]] && ! flock -n "$lock_f" true 2>/dev/null; then
                            is_locked=1
                            break
                        fi
                    done
                fi
                (( is_locked )) && continue
                rm -rf -- "$vt_dir" 2>/dev/null || true
            done < <(find /var/tmp -maxdepth 1 -mindepth 1 -user "$cur_user" -type d \
                \( -name '*-target' -o -name 'syspilot-mutants-*' -o -name 'cargo-mutants-*' \) \
                -mmin +240 -print0 2>/dev/null || true)
        fi
    fi

    [[ -d "$cargo_target_base" ]] || return 0

    local dirty_stamp="$cargo_target_base/.syspilot-mutants-dirty"
    if [[ -f "$dirty_stamp" ]]; then
        local dirty_pkg
        while IFS= read -r dirty_pkg; do
            [[ -n "$dirty_pkg" ]] || continue
            "$real_cargo" clean --target-dir "$cargo_target_base" -p "$dirty_pkg" >/dev/null 2>&1 || true
        done < "$dirty_stamp"
        rm -f -- "$dirty_stamp" 2>/dev/null || true
    fi

    local rustc_ver="" stamp_file="$cargo_target_base/.syspilot-rustc-version"
    if command -v rustc >/dev/null 2>&1; then
        rustc_ver=$(rustc -V 2>/dev/null || true)
    fi
    if [[ -n "$rustc_ver" ]]; then
        local prev_ver=""
        if [[ -f "$stamp_file" ]]; then
            IFS= read -r prev_ver < "$stamp_file" || prev_ver=""
        fi
        if [[ -n "$prev_ver" && "$prev_ver" != "$rustc_ver" ]]; then
            rm -rf -- "$cargo_target_base/debug" "$cargo_target_base/llvm-cov-target" 2>/dev/null || true
        fi
        printf '%s\n' "$rustc_ver" > "$stamp_file" 2>/dev/null || true
    fi

    local lock_sha="" lock_stamp="$cargo_target_base/.syspilot-lock-sha256" lock_changed=0 prev_lock=""
    if [[ -f "$target_dir/Cargo.lock" ]] && command -v sha256sum >/dev/null 2>&1; then
        lock_sha=$(sha256sum "$target_dir/Cargo.lock" 2>/dev/null | awk '{print $1}' || true)
        if [[ -n "$lock_sha" ]]; then
            if [[ -f "$lock_stamp" ]]; then
                IFS= read -r prev_lock < "$lock_stamp" || prev_lock=""
            fi
            if [[ -n "$prev_lock" && "$prev_lock" != "$lock_sha" ]]; then
                lock_changed=1
                rm -rf -- "$cargo_target_base/debug/incremental" 2>/dev/null || true
            fi
            printf '%s\n' "$lock_sha" > "$lock_stamp" 2>/dev/null || true
        fi
    fi

    local ws_target_stamp="$cargo_target_base/.syspilot-target-workspace" prev_target_ws=""
    if [[ -d "$cargo_target_base/debug" ]]; then
        if [[ -f "$ws_target_stamp" ]]; then
            IFS= read -r prev_target_ws < "$ws_target_stamp" || prev_target_ws=""
        fi
        if [[ -z "$prev_target_ws" || "$prev_target_ws" != "$cur_ws" ]]; then
            local clean_lock_args=()
            [[ -f "$target_dir/Cargo.lock" ]] && clean_lock_args+=(--locked)
            if "$real_cargo" clean --target-dir "$cargo_target_base" --workspace --profile dev ${clean_lock_args[@]+"${clean_lock_args[@]}"} >/dev/null 2>&1; then
                rm -rf -- "$cargo_target_base/debug"/syspilot* 2>/dev/null || true
                printf '%s\n' "$cur_ws" > "$ws_target_stamp" 2>/dev/null || true
            fi
        fi
    fi

    local cov_target="$cargo_target_base/llvm-cov-target"
    if (( !run_cov )) && [[ -d "$cov_target" ]]; then
        local prune_cov=0
        if (( lock_changed )) || { [[ -z "$lock_sha" || -z "$prev_lock" ]] && [[ -f "$target_dir/Cargo.lock" && "$target_dir/Cargo.lock" -nt "$cov_target" ]]; }; then
            prune_cov=1
        elif [[ -z "$(find "$cov_target" -maxdepth 2 -mmin -1440 -print -quit 2>/dev/null || true)" ]]; then
            prune_cov=1
        else
            local cur_kb
            cur_kb=$(du -sk "$cargo_target_base" 2>/dev/null | awk '{print $1}' || echo 0)
            if [[ "$cur_kb" =~ ^[0-9]+$ ]] && (( cur_kb > max_kb )); then
                prune_cov=1
            fi
        fi
        if (( prune_cov )); then
            rm -rf -- "$cov_target" 2>/dev/null || true
        fi
    fi

    local cur_kb cov_kb=0
    cur_kb=$(du -sk "$cargo_target_base" 2>/dev/null | awk '{print $1}' || echo 0)
    if (( run_cov )) && [[ -d "$cov_target" && "$cov_target" == "$cargo_target_base"/* ]]; then
        cov_kb=$(du -sk "$cov_target" 2>/dev/null | awk '{print $1}' || echo 0)
        if [[ "$cur_kb" =~ ^[0-9]+$ && "$cov_kb" =~ ^[0-9]+$ ]] && (( cur_kb >= cov_kb )); then
            cur_kb=$((cur_kb - cov_kb))
        fi
    fi
    if [[ "$cur_kb" =~ ^[0-9]+$ ]] && (( cur_kb > max_kb )); then
        rm -rf -- "$cargo_target_base/debug/incremental" 2>/dev/null || true
        cur_kb=$(du -sk "$cargo_target_base" 2>/dev/null | awk '{print $1}' || echo 0)
        if (( run_cov )) && [[ -d "$cov_target" && "$cov_target" == "$cargo_target_base"/* ]] && [[ "$cur_kb" =~ ^[0-9]+$ && "$cov_kb" =~ ^[0-9]+$ ]] && (( cur_kb >= cov_kb )); then
            cur_kb=$((cur_kb - cov_kb))
        fi
        if [[ "$cur_kb" =~ ^[0-9]+$ ]] && (( cur_kb > max_kb )); then
            rm -rf -- \
                "$cargo_target_base/debug/deps" \
                "$cargo_target_base/debug/build" \
                "$cargo_target_base/debug/.fingerprint" \
                "$cargo_target_base/debug/examples" 2>/dev/null || true
        fi
    fi
}

if (( prune_only )); then
    hygiene_prune_targets
    if (( quiet )); then
        echo "HYGIENE_PRUNE: PASS | TARGET: $cargo_target_base"
    else
        echo "✔ Cargo target & sandbox hygiene prune complete ($cargo_target_base)."
    fi
    exit 0
fi

if (( ! mutants_list )); then
    hygiene_prune_targets
fi

if (( ! mutants_list )); then
IFS=$' \t\n' read -r _pre_fs _pre_kb _pre_mp <<< "$(probe_target_space "$cargo_target_base")"
if [[ -n "${_pre_kb:-}" && "$_pre_kb" =~ ^[0-9]+$ ]] && (( _pre_kb < 262144 )); then
    _pre_mb=$((_pre_kb / 1024))
    if (( quiet )); then
        echo "RUST_VERIFY: FAIL | TESTS: UNTESTED | CLIPPY: UNTESTED | FMT: UNTESTED | TARGET: syspilot-workspace"
        echo "DIAG_1: STEP=disk_space;EXIT=1;TARGET=$cargo_target_base"
        echo "DIAG_2: SUMMARY=insufficient ${_pre_fs:-fs} space on ${cargo_target_base} (${_pre_mb}MiB free at ${_pre_mp:-/}; use disk-backed CARGO_TARGET_DIR=/var/tmp/syspilot-target)"
    else
        echo "Error: insufficient ${_pre_fs:-fs} space on ${cargo_target_base} (${_pre_mb}MiB free at ${_pre_mp:-/}; use disk-backed CARGO_TARGET_DIR=/var/tmp/syspilot-target)." >&2
    fi
    exit 1
fi
if (( ! mutants_only )); then
# 1. Formatting
fmt_out=""
if ! fmt_out=$(cargo fmt --check 2>&1); then
    echo "$fmt_out" > "$err_log"
    if (( quiet )); then
        echo "RUST_VERIFY: FAIL | TESTS: UNTESTED | CLIPPY: UNTESTED | FMT: FAIL | TARGET: syspilot-workspace"
        echo "DIAG_1: STEP=fmt;EXIT=1;TARGET=syspilot-workspace"
        first_line=$(echo "$fmt_out" | head -n 1 | tr '|' '_')
        echo "DIAG_2: SUMMARY=${first_line:-cargo fmt mismatch}"
        echo "FULL_LOG: $err_log"
    else
        echo "cargo fmt failed:" >&2
        echo "$fmt_out" >&2
    fi
    exit 1
fi

# 2. Clippy
clippy_out=""
if ! clippy_out=$(cargo clippy --locked --all-targets -- -D warnings -D clippy::dbg_macro -D clippy::unimplemented -D clippy::await_holding_lock -D clippy::let_underscore_future 2>&1); then
    echo "$clippy_out" > "$err_log"
    space_hint=$(low_space_hint "$err_log" || true)
    if (( quiet )); then
        echo "RUST_VERIFY: FAIL | TESTS: UNTESTED | CLIPPY: FAIL | FMT: PASS | TARGET: syspilot-workspace"
        echo "DIAG_1: STEP=clippy;EXIT=1;TARGET=syspilot-workspace"
        first_line=$(grep -m1 "error:" <<< "$clippy_out" | tr '|' '_' || true)
        echo "DIAG_2: SUMMARY=${first_line:-cargo clippy failed}${space_hint:+ (${space_hint})}"
        echo "FULL_LOG: $err_log"
    else
        echo "cargo clippy failed${space_hint:+ (${space_hint})}:" >&2
        echo "$clippy_out" >&2
    fi
    exit 1
fi

# 2b. Universalism Linter
lint_out=""
if ! lint_out=$(SYSPILOT_PROJECT_ROOT="$project_root" "$script_dir/lint-universalism.sh" -q 2>&1); then
    echo "$lint_out" > "$err_log"
    if (( quiet )); then
        echo "RUST_VERIFY: FAIL | TESTS: UNTESTED | CLIPPY: PASS | FMT: PASS | LINT: FAIL | TARGET: syspilot-workspace"
        echo "DIAG_1: STEP=lint;EXIT=1;TARGET=syspilot-workspace"
        first_line=$(echo "$lint_out" | head -n 1 | tr '|' '_')
        echo "DIAG_2: SUMMARY=${first_line:-lint-universalism failed}"
        echo "FULL_LOG: $err_log"
    else
        echo "lint-universalism failed:" >&2
        echo "$lint_out" >&2
    fi
    exit 1
fi

# 3. Tests
test_log_tmp=$(mktemp "${TMPDIR:-/tmp}/syspilot-test-out.XXXXXX")
test_rc=0
if (( test_timeout_secs > 0 )) && command -v timeout >/dev/null 2>&1; then
    timeout -k 10 "$test_timeout_secs" cargo test --locked >"$test_log_tmp" 2>&1 || test_rc=$?
else
    cargo test --locked >"$test_log_tmp" 2>&1 || test_rc=$?
fi
if (( test_rc != 0 )); then
    cp -f -- "$test_log_tmp" "$err_log" 2>/dev/null || cat -- "$test_log_tmp" > "$err_log"
    rm -f -- "$test_log_tmp"
    if (( test_timeout_secs > 0 && (test_rc == 124 || test_rc == 137) )); then
        last_line=$(grep -E 'Running |test result:|test ' "$err_log" | tail -n 1 | tr '|' '_' || true)
        if [[ -z "$last_line" ]]; then
            last_line=$(grep '[^[:space:]]' "$err_log" | tail -n 1 | tr '|' '_' || true)
        fi
        if (( quiet )); then
            echo "RUST_VERIFY: FAIL | TESTS: TIMEOUT | CLIPPY: PASS | FMT: PASS | TARGET: syspilot-workspace"
            echo "DIAG_1: STEP=test_timeout;EXIT=${test_rc};TARGET=syspilot-workspace"
            echo "DIAG_2: SUMMARY=cargo test timed out after ${test_timeout_secs}s (last: ${last_line:-none}; rerun: cargo test --locked -- --test-threads=1)"
            echo "FULL_LOG: $err_log"
        else
            echo "cargo test timed out after ${test_timeout_secs}s (rc=${test_rc}, last: ${last_line:-none}):" >&2
            tail -n 40 "$err_log" >&2 || true
            echo "Hint: rerun with 'cargo test --locked -- --test-threads=1' to identify the hanging test." >&2
            echo "Full log: $err_log" >&2
        fi
        exit 1
    fi
    space_hint=$(low_space_hint "$err_log" || true)
    if (( quiet )); then
        echo "RUST_VERIFY: FAIL | TESTS: FAIL | CLIPPY: PASS | FMT: PASS | TARGET: syspilot-workspace"
        echo "DIAG_1: STEP=test;EXIT=${test_rc};TARGET=syspilot-workspace"
        failed_test=$(grep -m1 "FAILED" "$err_log" | tr '|' '_' || true)
        echo "DIAG_2: SUMMARY=${failed_test:-cargo test assertions failed}${space_hint:+ (${space_hint})}"
        echo "FULL_LOG: $err_log"
    else
        echo "cargo test failed${space_hint:+ (${space_hint})}:" >&2
        cat -- "$err_log" >&2
    fi
    exit 1
fi
test_out=$(cat -- "$test_log_tmp")
rm -f -- "$test_log_tmp"

core_count=0
cli_count=0
tray_count=0
gui_count=0
eval "$(echo "$test_out" | awk '
/Running/ {
    cur=""
    if ($0 ~ /syspilot_core/) cur="core"
    else if ($0 ~ /\/syspilot-[0-9a-f]+/) cur="cli"
    else if ($0 ~ /syspilot_tray/) cur="tray"
    else if ($0 ~ /(syspilot_gui|watcher_smoke)/) cur="gui"
}
/test result: ok\./ {
    match($0, /([0-9]+) passed/, m)
    cnt = m[1] + 0
    if (cur == "core") core += cnt
    else if (cur == "cli") cli += cnt
    else if (cur == "tray") tray += cnt
    else if (cur == "gui") gui += cnt
    cur=""
}
END {
    print "core_count=" core+0 "; cli_count=" cli+0 "; tray_count=" tray+0 "; gui_count=" gui+0
}')"

total_tests=$((core_count + cli_count + tray_count + gui_count))

if (( gui_count == 0 )); then
    if (( quiet )); then
        echo "RUST_VERIFY: FAIL | TESTS: ZERO_GUI | CLIPPY: PASS | FMT: PASS | TARGET: syspilot-gui"
        echo "DIAG_1: STEP=test;EXIT=1;TARGET=syspilot-gui"
        echo "DIAG_2: SUMMARY=crates/syspilot-gui has 0 tests (Anti-Green-Test-Illusion Gate violated)"
    else
        echo "Error: crates/syspilot-gui has 0 passing tests. Anti-Green-Test-Illusion Gate violated." >&2
    fi
    exit 1
fi
if [[ -d "$cargo_target_base/debug" && ! -f "$cargo_target_base/.syspilot-target-workspace" ]]; then
    printf '%s\n' "$cur_ws" > "$cargo_target_base/.syspilot-target-workspace" 2>/dev/null || true
fi

# 4. Footprint Benchmark
footprint_out=""
footprint_tag=""
footprint_rc=0
if (( skip_footprint )); then
    if [[ "${SYSPILOT_STRICT_FOOTPRINT:-0}" == "1" ]]; then
        if (( quiet )); then
            echo "RUST_VERIFY: FAIL | TESTS: PASS | CLIPPY: PASS | FMT: PASS | FOOTPRINT: FAIL | TARGET: syspilot-workspace"
            echo "DIAG_1: STEP=footprint;EXIT=1;TARGET=syspilot-workspace"
            echo "DIAG_2: SUMMARY=--skip-footprint is forbidden when SYSPILOT_STRICT_FOOTPRINT=1"
        else
            echo "Error: --skip-footprint cannot be used while SYSPILOT_STRICT_FOOTPRINT=1." >&2
        fi
        exit 1
    fi
    footprint_tag=" | FOOTPRINT: SKIP"
else
    release_tray_bin="$cargo_target_base/release/syspilot-tray"
    stale_release=0
    no_release=0
    if [[ ! -x "$release_tray_bin" ]]; then
        no_release=1
    else
        watch_paths=()
        for p in \
            "$target_dir/crates/syspilot-tray" \
            "$target_dir/crates/syspilot-core" \
            "$target_dir/Cargo.toml" \
            "$target_dir/Cargo.lock"; do
            if [[ -e "$p" ]]; then
                watch_paths+=("$p")
            fi
        done
        if (( ${#watch_paths[@]} > 0 )); then
            stale_hit=$(find "${watch_paths[@]}" \( -name target -o -name '*.orig' \) -prune -o -type f \( -name '*.rs' -o -name 'Cargo.toml' -o -name 'Cargo.lock' \) -newer "$release_tray_bin" -print -quit 2>/dev/null || true)
            if [[ -n "$stale_hit" ]]; then
                stale_release=1
            fi
        fi
    fi

    if (( !stale_release && !no_release )); then
        footprint_out=$(SYSPILOT_PROJECT_ROOT="$project_root" "$script_dir/bench-footprint.sh" --smoke -q 2>&1) || footprint_rc=$?
        if [[ "$footprint_out" == *"STALE_RELEASE: YES"* ]]; then
            stale_release=1
        elif (( footprint_rc != 0 )) && [[ "$footprint_out" == *"binary not found"* ]]; then
            no_release=1
        fi
        if (( footprint_rc != 0 && !stale_release && !no_release )); then
            echo "$footprint_out" > "$err_log"
            if (( quiet )); then
                echo "RUST_VERIFY: FAIL | TESTS: PASS | CLIPPY: PASS | FMT: PASS | FOOTPRINT: FAIL | TARGET: syspilot-workspace"
                echo "DIAG_1: STEP=footprint;EXIT=1;TARGET=syspilot-workspace"
                first_line=$(echo "$footprint_out" | head -n 1 | tr '|' '_')
                echo "DIAG_2: SUMMARY=${first_line:-bench-footprint failed}"
                echo "FULL_LOG: $err_log"
            else
                echo "bench-footprint failed:" >&2
                echo "$footprint_out" >&2
            fi
            exit 1
        fi
    fi
    if (( stale_release || no_release )); then
        reason_tag="STALE_RELEASE"
        if (( no_release )); then
            reason_tag="NO_RELEASE"
        fi
        if [[ "${SYSPILOT_STRICT_FOOTPRINT:-0}" == "1" ]]; then
            printf '%s\n' "${footprint_out:-FOOTPRINT: FAIL | ${reason_tag}}" > "$err_log"
            if (( quiet )); then
                echo "RUST_VERIFY: FAIL | TESTS: PASS | CLIPPY: PASS | FMT: PASS | FOOTPRINT: ${reason_tag} | TARGET: syspilot-workspace"
                echo "DIAG_1: STEP=footprint;EXIT=1;TARGET=syspilot-tray"
                echo "DIAG_2: SUMMARY=${reason_tag} detected with SYSPILOT_STRICT_FOOTPRINT=1 (run ALLOW_LTO_RELEASE=1 cargo build --release --locked -p syspilot-tray)"
                echo "FULL_LOG: $err_log"
            else
                echo "Error: ${reason_tag} detected while SYSPILOT_STRICT_FOOTPRINT=1." >&2
                echo "DIAG_1: STEP=footprint;EXIT=1;TARGET=syspilot-tray" >&2
                echo "DIAG_2: SUMMARY=run ALLOW_LTO_RELEASE=1 cargo build --release --locked -p syspilot-tray" >&2
            fi
            exit 1
        fi
        debug_build_out=""
        if ! debug_build_out=$(cargo build --locked -p syspilot-tray --bin syspilot-tray 2>&1); then
            echo "$debug_build_out" > "$err_log"
            space_hint=$(low_space_hint "$err_log" || true)
            if (( quiet )); then
                echo "RUST_VERIFY: FAIL | TESTS: PASS | CLIPPY: PASS | FMT: PASS | FOOTPRINT: FAIL | TARGET: syspilot-tray"
                echo "DIAG_1: STEP=footprint_debug_build;EXIT=1;TARGET=syspilot-tray"
                first_line="${debug_build_out%%$'\n'*}"
                first_line="${first_line//|/_}"
                echo "DIAG_2: SUMMARY=${first_line:-cargo build debug syspilot-tray failed}${space_hint:+ (${space_hint})}"
                echo "FULL_LOG: $err_log"
            else
                echo "cargo build --locked -p syspilot-tray --bin syspilot-tray failed${space_hint:+ (${space_hint})}:" >&2
                echo "$debug_build_out" >&2
            fi
            exit 1
        fi
        debug_tray_bin="$cargo_target_base/debug/syspilot-tray"
        struct_out=""
        if ! struct_out=$(SYSPILOT_PROJECT_ROOT="$project_root" "$script_dir/bench-footprint.sh" --smoke -q --bin "$debug_tray_bin" --structural-only 2>&1); then
            echo "$struct_out" > "$err_log"
            if (( quiet )); then
                echo "RUST_VERIFY: FAIL | TESTS: PASS | CLIPPY: PASS | FMT: PASS | FOOTPRINT: FAIL | TARGET: syspilot-tray"
                echo "DIAG_1: STEP=footprint_structural;EXIT=1;TARGET=syspilot-tray"
                first_line="${struct_out%%$'\n'*}"
                first_line="${first_line//|/_}"
                echo "DIAG_2: SUMMARY=${first_line:-structural footprint failed}"
                echo "FULL_LOG: $err_log"
            else
                echo "bench-footprint --structural-only failed:" >&2
                echo "$struct_out" >&2
            fi
            exit 1
        fi
        footprint_tag=" | FOOTPRINT: ${reason_tag}(STRUCTURAL_PASS)"
    fi
fi

# 4a. GUI Dual-Skin Smoke Test (--gui-smoke)
gui_smoke_tag=""
if (( gui_smoke )); then
    smoke_out=""
    smoke_rc=0
    smoke_out=$(SYSPILOT_PROJECT_ROOT="$project_root" "$script_dir/smoke-gui.sh" -q 2>&1) || smoke_rc=$?
    if (( smoke_rc != 0 )); then
        echo "$smoke_out" > "$err_log"
        if (( quiet )); then
            echo "RUST_VERIFY: FAIL | TESTS: PASS | CLIPPY: PASS | FMT: PASS | GUI_SMOKE: FAIL | TARGET: syspilot-gui"
            echo "DIAG_1: STEP=gui-smoke;EXIT=${smoke_rc};TARGET=syspilot-gui"
            first_line=$(echo "$smoke_out" | head -n 1 | tr '|' '_')
            echo "DIAG_2: SUMMARY=${first_line:-smoke-gui failed}"
            echo "FULL_LOG: $err_log"
        else
            echo "smoke-gui failed:" >&2
            echo "$smoke_out" >&2
        fi
        exit 1
    fi
    gui_smoke_tag=" | GUI_SMOKE: PASS"
fi

# 4b. Optional Fast LLVM Coverage Pre-Gate (--cov / --coverage)
emit_cov_cmd_fail() {
    local step="$1" rc="$2" out="$3" target_lbl="$4"
    echo "$out" > "$err_log"
    local hint=""
    if [[ "$out" == *"no such command"* ]]; then
        hint=" (Hint: sudo pacman -S cargo-llvm-cov)"
    elif [[ "$out" == *"llvm-tools-preview"* ]]; then
        hint=" (Hint: install llvm or set LLVM_COV/LLVM_PROFDATA)"
    fi
    if (( quiet )); then
        echo "RUST_VERIFY: FAIL | TESTS: PASS | COV: FAIL | TARGET: ${target_lbl}"
        echo "DIAG_1: STEP=${step};EXIT=${rc};TARGET=${target_lbl}"
        local first_line
        first_line=$(echo "$out" | { grep -m1 "error:" || true; } | tr '|' '_')
        if [[ -z "$first_line" ]]; then
            first_line=$(echo "$out" | head -n 1 | tr '|' '_')
        fi
        echo "DIAG_2: SUMMARY=${first_line:-cargo llvm-cov failed}${hint}"
        echo "FULL_LOG: $err_log"
    else
        echo "cargo llvm-cov failed${hint}:" >&2
        echo "$out" >&2
    fi
    exit 1
}

cov_tag=""
if (( run_cov )); then
    export PATH="$HOME/.local/bin:$PATH"
    if [[ -z "${LLVM_COV:-}" ]] && command -v llvm-cov >/dev/null 2>&1; then
        LLVM_COV="$(command -v llvm-cov)"
        export LLVM_COV
    fi
    if [[ -z "${LLVM_PROFDATA:-}" ]] && command -v llvm-profdata >/dev/null 2>&1; then
        LLVM_PROFDATA="$(command -v llvm-profdata)"
        export LLVM_PROFDATA
    fi
    cov_scope_args=(--workspace)
    cov_report_args=()
    cov_target_label="syspilot-workspace"
    if (( cov_diff_only )); then
        mapfile -t cov_changed_all < <(
            { git diff --name-only HEAD 2>/dev/null || true; git ls-files --others --exclude-standard 2>/dev/null || true; } | sort -u
        )
        cov_fallback_ws=0
        cov_pkgs=()
        if (( ${#cov_changed_all[@]} == 0 )); then
            cov_fallback_ws=1
        else
            cov_rs_changed=()
            for cp in "${cov_changed_all[@]}"; do
                [[ -n "$cp" ]] || continue
                case "$cp" in
                    Cargo.toml|Cargo.lock|*/Cargo.toml|.cargo/*|rust-toolchain|rust-toolchain.toml)
                        cov_fallback_ws=1
                        break
                        ;;
                    *.rs)
                        cov_rs_changed+=("$cp")
                        ;;
                esac
            done
            if (( !cov_fallback_ws && ${#cov_rs_changed[@]} > 0 )); then
                cov_pkgs_raw=$(
                    PYTHONDONTWRITEBYTECODE=1 python3 -B - "$target_dir" "${cov_rs_changed[@]}" <<'PY'
import json, pathlib, subprocess, sys
root = pathlib.Path(sys.argv[1]).resolve()
changed = [(root / rel).resolve() for rel in sys.argv[2:]]
meta = json.loads(subprocess.check_output(["cargo", "metadata", "--offline", "--no-deps", "--format-version", "1"], cwd=root))
pdirs = sorted(((p["name"], pathlib.Path(p["manifest_path"]).resolve().parent) for p in meta["packages"]), key=lambda x: len(x[1].parts), reverse=True)
out = {n for f in changed if (n := next((n for n, d in pdirs if f == d or d in f.parents), None))}
if out:
    print("\n".join(sorted(out)))
PY
                )
                if [[ -n "$cov_pkgs_raw" ]]; then
                    mapfile -t cov_pkgs <<< "$cov_pkgs_raw"
                fi
            fi
        fi
        if (( !cov_fallback_ws && ${#cov_pkgs[@]} > 0 )); then
            cov_scope_args=()
            cov_report_args=()
            cov_target_label=""
            for cpkg in "${cov_pkgs[@]}"; do
                cov_scope_args+=(-p "$cpkg")
                cov_report_args+=(-p "$cpkg")
                cov_target_label="${cov_target_label:+${cov_target_label},}${cpkg}"
            done
        fi
    fi

    cov_target="$cargo_target_base/llvm-cov-target"
    ws_stamp="$cov_target/.syspilot-cov-workspace"
    prev_ws=""
    if [[ -d "$cov_target" ]]; then
        if [[ -f "$ws_stamp" ]]; then
            IFS= read -r prev_ws < "$ws_stamp" || prev_ws=""
        fi
        if [[ -z "$prev_ws" || "$prev_ws" != "$cur_ws" ]]; then
            cov_clean_out=""
            cov_clean_rc=0
            cov_clean_out=$(CARGO_TARGET_DIR="$cargo_target_base" cargo llvm-cov clean --workspace --locked 2>&1) || cov_clean_rc=$?
            if (( cov_clean_rc != 0 )); then
                emit_cov_cmd_fail "cov_clean" "$cov_clean_rc" "$cov_clean_out" "$cov_target_label"
            fi
            rm -rf -- \
                "$cov_target"/*.profraw \
                "$cov_target"/*.profdata \
                "$cov_target"/*-profraw-list \
                "$cov_target/debug"/syspilot* 2>/dev/null || true
            printf '%s\n' "$cur_ws" > "$ws_stamp" 2>/dev/null || true
            prev_ws="$cur_ws"
        fi
    fi

    cov_json=$(mktemp "/tmp/syspilot-cov.XXXXXX")
    cov_log="${SYSPILOT_COV_LOG:-/tmp/syspilot-cov-report.log}"
    cov_out=""
    cov_rc=0
    cov_out=$(CARGO_TARGET_DIR="$cargo_target_base" cargo llvm-cov "${cov_scope_args[@]}" --locked --no-cfg-coverage --json --summary-only --output-path "$cov_json" 2>&1) || cov_rc=$?
    if (( cov_rc != 0 )); then
        rm -f "$cov_json"
        emit_cov_cmd_fail "cov" "$cov_rc" "$cov_out" "$cov_target_label"
    fi
    if [[ -d "$cov_target" && "$prev_ws" != "$cur_ws" ]]; then
        printf '%s\n' "$cur_ws" > "$ws_stamp" 2>/dev/null || true
    fi

    missing_out=$(CARGO_TARGET_DIR="$cargo_target_base" cargo llvm-cov report ${cov_report_args[@]+"${cov_report_args[@]}"} --show-missing-lines 2>&1 || true)
    mapfile -t cov_changed_rs < <(git diff --name-only HEAD -- '*.rs')
    mapfile -t cov_untracked_rs < <(git ls-files --others --exclude-standard -- 'crates/*.rs')

    cov_parse_rc=0
    cov_summary=$(python3 - "$cov_json" "$target_dir" "$cov_log" "${cov_fail_under:-}" "$cov_target_label" "${cov_changed_rs[@]}" "${cov_untracked_rs[@]}" <<'PY'
import json
import os
import sys

cov_json_path = sys.argv[1]
target_dir = os.path.realpath(sys.argv[2])
cov_log_path = sys.argv[3]
fail_under_str = sys.argv[4].strip()
cov_target_label = sys.argv[5].strip() or "syspilot-workspace"
diff_files = []
for p in sys.argv[6:]:
    if p and p not in diff_files:
        diff_files.append(p)

try:
    fail_under = float(fail_under_str) if fail_under_str else None
    if fail_under is not None and (fail_under < 0.0 or fail_under > 100.0):
        print("INVALID_THRESHOLD: must be between 0 and 100")
        sys.exit(2)
except ValueError:
    print(f"INVALID_THRESHOLD: {fail_under_str}")
    sys.exit(2)

with open(cov_json_path, "r", encoding="utf-8") as fh:
    payload = json.load(fh)

data0 = (payload.get("data") or [{}])[0]
totals = data0.get("totals") or {}
lines_pct = float((totals.get("lines") or {}).get("percent", 0.0))
regions_pct = float((totals.get("regions") or {}).get("percent", 0.0))
funcs_pct = float((totals.get("functions") or {}).get("percent", 0.0))

files_entries = data0.get("files") or []
diff_reg_cov = 0
diff_reg_cnt = 0
diff_line_cov = 0
diff_line_cnt = 0
diff_rows = []

for entry in files_entries:
    raw_fn = entry.get("filename", "")
    real_fn = os.path.realpath(raw_fn) if os.path.isabs(raw_fn) else os.path.realpath(os.path.join(target_dir, raw_fn))
    try:
        rel_fn = os.path.relpath(real_fn, target_dir)
    except ValueError:
        rel_fn = raw_fn
    matched = False
    for df in diff_files:
        if rel_fn == df or (not os.path.isabs(raw_fn) and raw_fn == df):
            matched = True
            break
    if matched:
        s = entry.get("summary") or {}
        l_obj = s.get("lines") or {}
        r_obj = s.get("regions") or {}
        f_obj = s.get("functions") or {}
        l_c, l_n, l_p = int(l_obj.get("covered", 0)), int(l_obj.get("count", 0)), float(l_obj.get("percent", 0.0))
        r_c, r_n, r_p = int(r_obj.get("covered", 0)), int(r_obj.get("count", 0)), float(r_obj.get("percent", 0.0))
        f_p = float(f_obj.get("percent", 0.0))
        diff_reg_cov += r_c
        diff_reg_cnt += r_n
        diff_line_cov += l_c
        diff_line_cnt += l_n
        diff_rows.append(f"  {rel_fn}: L:{l_p:.1f}% ({l_c}/{l_n}) R:{r_p:.1f}% ({r_c}/{r_n}) F:{f_p:.1f}%")

diff_suffix = ""
gate_metric = regions_pct
gate_label = f"workspace R:{regions_pct:.1f}%"
if diff_rows:
    diff_r_pct = (100.0 * diff_reg_cov / diff_reg_cnt) if diff_reg_cnt > 0 else 100.0
    diff_l_pct = (100.0 * diff_line_cov / diff_line_cnt) if diff_line_cnt > 0 else 100.0
    diff_suffix = f" DIFF_L:{diff_l_pct:.1f}% DIFF_R:{diff_r_pct:.1f}%"
    gate_metric = diff_r_pct
    gate_label = f"diff R:{diff_r_pct:.1f}%"

cov_header = "WORKSPACE COVERAGE" if cov_target_label == "syspilot-workspace" else f"SCOPED COVERAGE ({cov_target_label})"
with open(cov_log_path, "w", encoding="utf-8") as logf:
    logf.write(f"=== {cov_header}: L:{lines_pct:.1f}% R:{regions_pct:.1f}% F:{funcs_pct:.1f}% ===\n")
    if diff_rows:
        logf.write("=== DIFF FILE COVERAGE ===\n")
        for r in diff_rows:
            logf.write(r + "\n")
    logf.write("\n")

summary_str = f"L:{lines_pct:.1f}% R:{regions_pct:.1f}% F:{funcs_pct:.1f}%{diff_suffix}"
if fail_under is not None and gate_metric < fail_under:
    print(f"{summary_str} | {gate_label} < {fail_under:.1f}%")
    sys.exit(3)

print(summary_str)
PY
    ) || cov_parse_rc=$?
    rm -f "$cov_json"
    printf '%s\n' "$missing_out" >> "$cov_log"

    if (( cov_parse_rc != 0 )); then
        cp -f "$cov_log" "$err_log" 2>/dev/null || echo "$cov_summary" > "$err_log"
        if (( quiet )); then
            echo "RUST_VERIFY: FAIL | TESTS: PASS | COV: FAIL (${cov_summary}) | TARGET: ${cov_target_label}"
            echo "DIAG_1: STEP=cov;EXIT=${cov_parse_rc};TARGET=${cov_target_label}"
            echo "DIAG_2: SUMMARY=coverage threshold check failed (${cov_summary})"
            echo "FULL_LOG: $cov_log"
        else
            echo "Coverage gate failed (${cov_summary}). Full report: $cov_log" >&2
        fi
        exit 1
    fi
    cov_tag=" | COV: PASS (${cov_summary})"
fi
fi
fi

# 5. Optional Surgical Mutation Testing (--mutants <file>, --mutants-filter <regex>, --mutants-diff, or --mutants-list)
mutants_tag=""
if [[ -n "$mutants_target" ]] || [[ -n "$mutants_filter" ]] || (( mutants_diff )) || (( mutants_list )); then
    export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"
    mut_out=""
    mut_rc=0
    summary_line=""
    filter_args=()
    if [[ -n "$mutants_filter" ]]; then
        filter_args=(-F "$mutants_filter")
    fi
    mutants_pkg_filter_csv=""
    if (( ${#mutants_pkgs[@]} > 0 )); then
        _dedup_pkgs=()
        for _mp in "${mutants_pkgs[@]}"; do
            if [[ ! "$_mp" =~ ^[A-Za-z0-9_-]+$ || ! -d "$target_dir/crates/$_mp" ]]; then
                echo "Error: unknown crate package '$_mp' for -p/--pkg" >&2
                exit 2
            fi
            _seen_mp=0
            for _existing_mp in ${_dedup_pkgs[@]+"${_dedup_pkgs[@]}"}; do
                if [[ "$_existing_mp" == "$_mp" ]]; then
                    _seen_mp=1
                    break
                fi
            done
            if (( !_seen_mp )); then
                _dedup_pkgs+=("$_mp")
                mutants_pkg_filter_csv="${mutants_pkg_filter_csv:+${mutants_pkg_filter_csv},}${_mp}"
            fi
        done
        mutants_pkgs=("${_dedup_pkgs[@]}")
    fi
    mutants_pkg_allowed() {
        local needle="$1" p
        (( ${#mutants_pkgs[@]} == 0 )) && return 0
        for p in "${mutants_pkgs[@]}"; do
            [[ "$p" == "$needle" ]] && return 0
        done
        return 1
    }
    resolve_mutants_pkg() {
        local path="$1"
        mut_pkg=""
        mut_test_args=()
        case "$path" in
            crates/syspilot-core/*|*syspilot-core*)
                mut_pkg="syspilot-core"
                mut_test_args=(--lib)
                ;;
            crates/syspilot-cli/*|*syspilot-cli*)
                mut_pkg="syspilot-cli"
                mut_test_args=(--bin syspilot)
                ;;
            crates/syspilot-tray/*|*syspilot-tray*)
                mut_pkg="syspilot-tray"
                mut_test_args=(--bin syspilot-tray)
                ;;
            crates/syspilot-gui/*|*syspilot-gui*)
                mut_pkg="syspilot-gui"
                mut_test_args=(--tests)
                ;;
        esac
    }
    is_test_only_rs() {
        case "$1" in
            */tests/*|*/tests.rs|*/mock_rig.rs|*_test.rs) return 0 ;;
            *) return 1 ;;
        esac
    }

    core_stage0_filter="${SYSPILOT_CORE_STAGE0_FILTER:-}"
    core_stage0_preset=0
    if [[ "${SYSPILOT_CORE_STAGE0_FILTER+x}" == "x" ]]; then
        core_stage0_preset=1
    fi
    resolve_core_stage0_filter() {
        (( core_stage0_preset )) && return 0
        core_stage0_filter=""
        local -a stems=()
        local p stem seen s cand
        for p in "$@"; do
            case "$p" in
                crates/syspilot-core/src/*.rs|*/crates/syspilot-core/src/*.rs)
                    stem="${p##*/}"
                    stem="${stem%.rs}"
                    case "$stem" in
                        lib|tests|mock_rig|*_test) continue ;;
                    esac
                    seen=0
                    for s in ${stems[@]+"${stems[@]}"}; do
                        if [[ "$s" == "$stem" ]]; then
                            seen=1
                            break
                        fi
                    done
                    (( seen )) || stems+=("$stem")
                    ;;
            esac
        done
        if (( ${#stems[@]} == 1 )); then
            cand="${stems[0]}::tests::"
            local list_chk
            list_chk=$("$real_cargo" test --locked -p syspilot-core --lib "$cand" -- --list 2>/dev/null || true)
            if grep -qE "^${stems[0]}::tests::.*: test$" <<< "$list_chk"; then
                core_stage0_filter="$cand"
            fi
        fi
    }

    mut_err_tmp=""
    diff_tmp=""
    mut_work_tmp=""
    mut_out_tmp=""
    mut_shim_dir=""
    mut_dirty_pkgs=()
    mark_mutants_dirty_pkg() {
        local pkg="$1"
        local p already=0
        for p in ${mut_dirty_pkgs[@]+"${mut_dirty_pkgs[@]}"}; do
            if [[ "$p" == "$pkg" ]]; then
                already=1
                break
            fi
        done
        if (( !already )); then
            mut_dirty_pkgs+=("$pkg")
        fi
        mkdir -p "$cargo_target_base" 2>/dev/null || true
        if [[ -d "$cargo_target_base" ]]; then
            printf '%s\n' ${mut_dirty_pkgs[@]+"${mut_dirty_pkgs[@]}"} > "$cargo_target_base/.syspilot-mutants-dirty" 2>/dev/null || true
        fi
        "$real_cargo" clean --target-dir "$cargo_target_base" -p "$pkg" >/dev/null 2>&1 || true
    }
    cleanup_mutants() {
        local pkg clean_failed=0
        for pkg in ${mut_dirty_pkgs[@]+"${mut_dirty_pkgs[@]}"}; do
            if ! "$real_cargo" clean --target-dir "$cargo_target_base" -p "$pkg" >/dev/null 2>&1; then
                clean_failed=1
            fi
        done
        if (( !clean_failed )); then
            mut_dirty_pkgs=()
            rm -f -- "$cargo_target_base/.syspilot-mutants-dirty" 2>/dev/null || true
        fi
        rm -rf -- "${mut_err_tmp:-}" "${diff_tmp:-}" "${mut_work_tmp:-}" "${mut_out_tmp:-}" "${mut_shim_dir:-}" \
            "$target_dir/mutants.out" "$target_dir/mutants.out.old" 2>/dev/null || true
    }
    trap cleanup_mutants EXIT
    trap 'exit 130' INT
    trap 'exit 143' TERM
    mut_err_tmp=$(mktemp "${TMPDIR:-/tmp}/syspilot-mutants-err.XXXXXX")

    init_mutants_exec_env() {
        local work_base="${SYSPILOT_MUTANTS_TMPDIR:-/var/tmp}"
        [[ -d "$work_base" ]] || work_base="/var/tmp"
        if [[ -z "$mut_work_tmp" ]]; then
            mut_work_tmp=$(mktemp -d "${work_base}/syspilot-mutants-work.XXXXXX")
        fi
        if [[ -z "$mut_out_tmp" ]]; then
            mut_out_tmp=$(mktemp -d "${work_base}/syspilot-mutants-out.XXXXXX")
        fi
        if [[ -z "$mut_shim_dir" ]]; then
            mut_shim_dir=$(mktemp -d "${TMPDIR:-/tmp}/syspilot-mutants-shim.XXXXXX")
            cat > "$mut_shim_dir/cargo" <<'SHIM_EOF'
#!/usr/bin/env bash
set -Eeuo pipefail
real_cargo="${SYSPILOT_REAL_CARGO:?}"
export CARGO="$real_cargo"
if [[ "${1:-}" == "test" ]]; then
    has_no_run=0
    has_tray=0
    has_core=0
    has_dashdash=0
    after_dashdash_has_filter=0
    for a in "$@"; do
        if (( has_dashdash )); then
            if [[ "$a" != -* ]]; then
                after_dashdash_has_filter=1
            fi
            continue
        fi
        case "$a" in
            --no-run) has_no_run=1 ;;
            --package=syspilot-tray|--package=syspilot-tray@*|syspilot-tray|syspilot-tray@*) has_tray=1 ;;
            --package=syspilot-core|--package=syspilot-core@*|syspilot-core|syspilot-core@*) has_core=1 ;;
            --) has_dashdash=1 ;;
        esac
    done
    if (( !has_no_run && has_tray )); then
        if (( has_dashdash )); then
            "$real_cargo" "$@" --skip dbus_test:: || exit $?
            exec "$real_cargo" "$@" dbus_test::
        else
            "$real_cargo" "$@" -- --skip dbus_test:: || exit $?
            exec "$real_cargo" "$@" -- dbus_test::
        fi
    elif (( !has_no_run && has_core && !after_dashdash_has_filter )); then
        stage0="${SYSPILOT_CORE_STAGE0_FILTER:-}"
        if [[ -n "$stage0" ]]; then
            sep=()
            (( has_dashdash )) || sep=(--)
            "$real_cargo" "$@" ${sep[@]+"${sep[@]}"} "$stage0" || exit $?
            exec "$real_cargo" "$@" ${sep[@]+"${sep[@]}"} --skip "$stage0"
        fi
    fi
fi
exec "$real_cargo" "$@"
SHIM_EOF
            chmod +x "$mut_shim_dir/cargo"
        fi
    }

    is_temp_cargo_stub() {
        local cargo_dir
        cargo_dir=$(dirname -- "$real_cargo")
        case "$real_cargo" in
            /tmp/*|/var/tmp/*)
                [[ ! -x "$cargo_dir/cargo-mutants" ]]
                return $?
                ;;
        esac
        if [[ -n "${TMPDIR:-}" && "$real_cargo" == "${TMPDIR%/}"/* ]]; then
            [[ ! -x "$cargo_dir/cargo-mutants" ]]
            return $?
        fi
        return 1
    }

    run_cargo_mutants_exec() {
        init_mutants_exec_env
        local mutants_bin="${SYSPILOT_CARGO_MUTANTS_BIN:-}"
        if [[ -z "$mutants_bin" ]] && ! is_temp_cargo_stub; then
            mutants_bin=$(command -v cargo-mutants 2>/dev/null || true)
        fi
        if [[ -n "$mutants_bin" ]]; then
            TMPDIR="$mut_work_tmp" \
            CARGO_TARGET_DIR="$cargo_target_base" \
            SYSPILOT_REAL_CARGO="$real_cargo" \
            SYSPILOT_CORE_STAGE0_FILTER="$core_stage0_filter" \
            CARGO="$mut_shim_dir/cargo" \
            "$mutants_bin" mutants \
                --copy-target=false --copy-vcs=false \
                -o "$mut_out_tmp" "$@"
        else
            TMPDIR="$mut_work_tmp" \
            CARGO_TARGET_DIR="$cargo_target_base" \
            SYSPILOT_REAL_CARGO="$real_cargo" \
            SYSPILOT_CORE_STAGE0_FILTER="$core_stage0_filter" \
            CARGO="$mut_shim_dir/cargo" \
            "$real_cargo" mutants \
                --copy-target=false --copy-vcs=false \
                -o "$mut_out_tmp" "$@"
        fi
    }
    if [[ -n "$mutants_target" ]]; then
        if [[ "$mutants_target" != *[\*\?\[]* && "$mutants_target" != *\]* && ! -f "$mutants_target" ]]; then
            rm -f -- "$mut_err_tmp"
            if (( mutants_list )); then
                printf 'MUTANTS_LIST_ERROR: target file not found: %s\n' "$mutants_target" >&2
                exit 2
            fi
            mut_rc=1
            summary_line="target file not found: ${mutants_target//|/_}"
            mut_out="target file not found: ${mutants_target}"
        else
            resolve_mutants_pkg "$mutants_target"
            if [[ -z "$mut_pkg" ]]; then
                mut_pkg="syspilot-core"
                mut_test_args=(--lib)
            fi
            if ! mutants_pkg_allowed "$mut_pkg"; then
                echo "Error: -p/--pkg '${mutants_pkg_filter_csv}' does not include package '${mut_pkg}' of '${mutants_target}'" >&2
                exit 2
            fi
            est_list_out=""
            est_list_rc=0
            est_list_out=$(cargo mutants --list -p "$mut_pkg" -f "$mutants_target" ${filter_args[@]+"${filter_args[@]}"} 2>"$mut_err_tmp") || est_list_rc=$?
            if [[ -n "$mutants_filter" && -n "$est_list_out" ]]; then
                est_list_out=$(printf '%s\n' "$est_list_out" | grep -E -- "$mutants_filter" || true)
            fi
            est_cnt=$(printf '%s\n' "$est_list_out" | grep -c '[^[:space:]]' || true)
            if (( mutants_list )); then
                if (( est_list_rc != 0 )); then
                    printf 'MUTANTS_LIST_ERROR: cargo mutants --list failed (rc=%d) for %s:%s\n' "$est_list_rc" "$mut_pkg" "$mutants_target" >&2
                    cat "$mut_err_tmp" >&2
                    rm -f -- "$mut_err_tmp"
                    exit "$est_list_rc"
                fi
                rm -f -- "$mut_err_tmp"
                if (( !quiet && est_cnt > 0 )); then
                    printf '%s\n' "$est_list_out" | grep '[^[:space:]]' || true
                fi
                printf 'MUTANTS_LIST: %d mutant(s) (%s:%s%s)\n' "$est_cnt" "$mut_pkg" "$mutants_target" "${mutants_filter:+, filter:${mutants_filter}}"
                exit 0
            fi
            if (( est_list_rc != 0 )); then
                mut_rc=$est_list_rc
                mut_out=$(cat "$mut_err_tmp" 2>/dev/null || true)
                summary_line="cargo mutants --list failed (rc=${est_list_rc})"
                rm -f -- "$mut_err_tmp"
            elif [[ -n "$mutants_filter" ]] && (( est_cnt == 0 )); then
                rm -f -- "$mut_err_tmp"
                mut_rc=1
                summary_line="filter matched 0 mutants (${mutants_filter//|/_})"
                mut_out="filter matched 0 mutants in ${mutants_target} for regex: ${mutants_filter}"
            else
                rm -f -- "$mut_err_tmp"
                resolve_core_stage0_filter "$mutants_target"
                init_mutants_exec_env
                mark_mutants_dirty_pkg "$mut_pkg"
                printf 'MUTANTS_ESTIMATE: ~%d mutant(s) (%s:%s%s)\n' "$est_cnt" "$mut_pkg" "$mutants_target" "${mutants_filter:+, filter:${mutants_filter}}" >&2
                mut_out=$(run_cargo_mutants_exec -p "$mut_pkg" -f "$mutants_target" ${filter_args[@]+"${filter_args[@]}"} -- "${mut_test_args[@]}" 2>&1) || mut_rc=$?
            fi
        fi
    elif [[ -n "$mutants_filter" ]] && (( !mutants_diff )); then
        est_total=0
        list_failed_rc=0
        matched_pairs=()
        listed_lines=()
        if (( ${#mutants_pkgs[@]} > 0 )); then
            filter_scan_pkgs=("${mutants_pkgs[@]}")
        else
            filter_scan_pkgs=(syspilot-core syspilot-cli syspilot-tray syspilot-gui)
        fi
        for pkg in "${filter_scan_pkgs[@]}"; do
            [[ -d "$target_dir/crates/$pkg" ]] || continue
            list_rc=0
            list_out=$(cargo mutants --list -p "$pkg" ${filter_args[@]+"${filter_args[@]}"} 2>"$mut_err_tmp") || list_rc=$?
            if (( list_rc != 0 )); then
                list_failed_rc=$list_rc
                if (( mutants_list )); then
                    printf 'MUTANTS_LIST_ERROR: cargo mutants --list failed (rc=%d) for pkg %s\n' "$list_rc" "$pkg" >&2
                    cat "$mut_err_tmp" >&2
                fi
                mut_out="${mut_out}$(cat "$mut_err_tmp" 2>/dev/null || true)"$'\n'
                break
            fi
            filtered_lines=$(printf '%s\n' "$list_out" | grep -E -- "$mutants_filter" || true)
            cnt=$(printf '%s\n' "$filtered_lines" | grep -c '[^[:space:]]' || true)
            if (( cnt > 0 )); then
                est_total=$((est_total + cnt))
                while IFS= read -r mline; do
                    [[ -n "$mline" ]] && listed_lines+=("$mline")
                done <<< "$filtered_lines"
                while IFS= read -r mfile; do
                    [[ -n "$mfile" ]] || continue
                    matched_pairs+=("${pkg}|${mfile}")
                done < <(printf '%s\n' "$filtered_lines" | sed -n 's/^\([^:]*\.rs\):.*/\1/p' | sort -u)
            fi
        done
        rm -f -- "$mut_err_tmp"
        if (( mutants_list )); then
            if (( list_failed_rc != 0 )); then
                exit "$list_failed_rc"
            fi
            if (( !quiet && ${#listed_lines[@]} > 0 )); then
                printf '%s\n' "${listed_lines[@]}"
            fi
            printf 'MUTANTS_LIST: %d mutant(s) (%d file(s), filter:%s%s)\n' "$est_total" "${#matched_pairs[@]}" "$mutants_filter" "${mutants_pkg_filter_csv:+, pkg-filter:${mutants_pkg_filter_csv}}"
            exit 0
        fi
        if (( list_failed_rc != 0 )); then
            mut_rc=$list_failed_rc
            summary_line="cargo mutants --list failed (rc=${list_failed_rc})"
        elif (( est_total == 0 || ${#matched_pairs[@]} == 0 )); then
            mut_rc=1
            summary_line="filter matched 0 mutants (${mutants_filter//|/_})"
            mut_out="filter matched 0 mutants across workspace for regex: ${mutants_filter}"
        else
            init_mutants_exec_env
            printf 'MUTANTS_ESTIMATE: ~%d mutant(s) (%d file(s), filter:%s)\n' "$est_total" "${#matched_pairs[@]}" "$mutants_filter" >&2
            for pair in "${matched_pairs[@]}"; do
                pkg="${pair%%|*}"
                mfile="${pair#*|}"
                resolve_mutants_pkg "$mfile"
                [[ -n "$mut_pkg" ]] || resolve_mutants_pkg "$pkg"
                if [[ "$mut_pkg" == "syspilot-core" ]]; then
                    resolve_core_stage0_filter "$mfile"
                fi
                mark_mutants_dirty_pkg "$mut_pkg"
                pkg_rc=0
                pkg_out=$(run_cargo_mutants_exec -p "$mut_pkg" -f "$mfile" ${filter_args[@]+"${filter_args[@]}"} -- "${mut_test_args[@]}" 2>&1) || pkg_rc=$?
                mut_out="${mut_out}${pkg_out}"$'\n'
                if (( pkg_rc != 0 )); then
                    mut_rc=1
                fi
            done
        fi
    else
        diff_tmp=$(mktemp "${TMPDIR:-/tmp}/syspilot-mutants-diff.XXXXXX")
        git diff HEAD -- 'crates/*.rs' > "$diff_tmp"
        mapfile -t changed_rs < <(git diff --name-only HEAD -- 'crates/*.rs')
        mapfile -t untracked_rs_raw < <(git ls-files --others --exclude-standard -- 'crates/*.rs')
        diff_pkgs=()
        for f in "${changed_rs[@]}"; do
            if is_test_only_rs "$f"; then
                continue
            fi
            resolve_mutants_pkg "$f"
            pkg="$mut_pkg"
            if [[ -n "$pkg" ]] && mutants_pkg_allowed "$pkg"; then
                already_in=0
                for p in "${diff_pkgs[@]}"; do
                    if [[ "$p" == "$pkg" ]]; then
                        already_in=1
                        break
                    fi
                done
                if (( !already_in )); then
                    diff_pkgs+=("$pkg")
                fi
            fi
        done
        untracked_rs=()
        for ufile in "${untracked_rs_raw[@]}"; do
            if ! is_test_only_rs "$ufile"; then
                resolve_mutants_pkg "$ufile"
                if [[ -n "$mut_pkg" ]] && mutants_pkg_allowed "$mut_pkg"; then
                    untracked_rs+=("$ufile")
                fi
            fi
        done

        if (( ${#diff_pkgs[@]} == 0 && ${#untracked_rs[@]} == 0 )); then
            rm -f "$diff_tmp" "$mut_err_tmp"
            if (( mutants_list )); then
                echo "MUTANTS_LIST: 0 mutant(s) (clean diff${mutants_pkg_filter_csv:+, pkg-filter:${mutants_pkg_filter_csv}})"
                exit 0
            fi
            summary_line="Found 0 mutants in diff${mutants_pkg_filter_csv:+ (pkg-filter:${mutants_pkg_filter_csv})}"
            mut_rc=0
        else
            est_total=0
            list_failed_rc=0
            active_pkgs=()
            active_untracked=()
            core_diff_files=()
            listed_lines=()
            for pkg in "${diff_pkgs[@]}"; do
                list_rc=0
                list_out=$(cargo mutants --list --in-diff "$diff_tmp" -p "$pkg" ${filter_args[@]+"${filter_args[@]}"} 2>"$mut_err_tmp") || list_rc=$?
                if [[ -n "$mutants_filter" && -n "$list_out" ]]; then
                    list_out=$(printf '%s\n' "$list_out" | grep -E -- "$mutants_filter" || true)
                fi
                cnt=$(printf '%s\n' "$list_out" | grep -c '[^[:space:]]' || true)
                if (( list_rc != 0 )); then
                    list_failed_rc=$list_rc
                    if (( mutants_list )); then
                        printf 'MUTANTS_LIST_ERROR: cargo mutants --list failed (rc=%d) for pkg %s\n' "$list_rc" "$pkg" >&2
                        cat "$mut_err_tmp" >&2
                    fi
                    active_pkgs+=("$pkg")
                elif (( cnt > 0 )); then
                    active_pkgs+=("$pkg")
                    est_total=$((est_total + cnt))
                    while IFS= read -r mline; do
                        [[ -n "$mline" ]] && listed_lines+=("$mline")
                    done <<< "$list_out"
                    if [[ "$pkg" == "syspilot-core" ]]; then
                        while IFS= read -r mfile; do
                            [[ -n "$mfile" ]] && core_diff_files+=("$mfile")
                        done < <(printf '%s\n' "$list_out" | sed -n 's/^\([^:]*\.rs\):.*/\1/p' | sort -u)
                    fi
                fi
            done
            for ufile in "${untracked_rs[@]}"; do
                resolve_mutants_pkg "$ufile"
                if [[ -n "$mut_pkg" ]]; then
                    list_rc=0
                    list_out=$(cargo mutants --list -p "$mut_pkg" -f "$ufile" ${filter_args[@]+"${filter_args[@]}"} 2>"$mut_err_tmp") || list_rc=$?
                    if [[ -n "$mutants_filter" && -n "$list_out" ]]; then
                        list_out=$(printf '%s\n' "$list_out" | grep -E -- "$mutants_filter" || true)
                    fi
                    cnt=$(printf '%s\n' "$list_out" | grep -c '[^[:space:]]' || true)
                    if (( list_rc != 0 )); then
                        list_failed_rc=$list_rc
                        if (( mutants_list )); then
                            printf 'MUTANTS_LIST_ERROR: cargo mutants --list failed (rc=%d) for %s\n' "$list_rc" "$ufile" >&2
                            cat "$mut_err_tmp" >&2
                        fi
                        active_untracked+=("$ufile")
                    elif (( cnt > 0 )); then
                        active_untracked+=("$ufile")
                        est_total=$((est_total + cnt))
                        while IFS= read -r mline; do
                            [[ -n "$mline" ]] && listed_lines+=("$mline")
                        done <<< "$list_out"
                        if [[ "$mut_pkg" == "syspilot-core" ]]; then
                            core_diff_files+=("$ufile")
                        fi
                    fi
                fi
            done

            if (( mutants_list )); then
                rm -f "$diff_tmp" "$mut_err_tmp"
                if (( list_failed_rc != 0 )); then
                    exit "$list_failed_rc"
                fi
                if (( !quiet )); then
                    if (( ${#listed_lines[@]} > 0 )); then
                        printf '%s\n' "${listed_lines[@]}"
                    fi
                    if (( ${#active_pkgs[@]} > 0 || ${#active_untracked[@]} > 0 )); then
                        _pkgs_csv=""
                        for _ap in ${active_pkgs[@]+"${active_pkgs[@]}"}; do
                            _pkgs_csv="${_pkgs_csv:+${_pkgs_csv},}${_ap}"
                        done
                        _untr_csv=""
                        for _au in ${active_untracked[@]+"${active_untracked[@]}"}; do
                            _untr_csv="${_untr_csv:+${_untr_csv},}${_au}"
                        done
                        printf 'MUTANTS_PKGS: %s%s%s\n' "${_pkgs_csv:-none}" "${_untr_csv:+ | untracked:${_untr_csv}}" "${mutants_pkg_filter_csv:+ | pkg-filter:${mutants_pkg_filter_csv}}"
                    fi
                fi
                printf 'MUTANTS_LIST: %d mutant(s) (%d pkg(s), %d untracked file(s)%s%s)\n' "$est_total" "${#active_pkgs[@]}" "${#active_untracked[@]}" "${mutants_filter:+, filter:${mutants_filter}}" "${mutants_pkg_filter_csv:+, pkg-filter:${mutants_pkg_filter_csv}}"
                exit 0
            fi

            if (( list_failed_rc != 0 )); then
                mut_rc=$list_failed_rc
                summary_line="cargo mutants --list failed (rc=${list_failed_rc})"
                mut_out="${mut_out:-$(cat "$mut_err_tmp" 2>/dev/null || printf 'cargo mutants --list failed (rc=%d)' "$list_failed_rc")}"
            elif [[ -n "$mutants_filter" ]] && (( est_total == 0 )); then
                mut_rc=1
                summary_line="filter matched 0 mutants in diff (${mutants_filter//|/_})"
                mut_out="filter matched 0 mutants in git diff for regex: ${mutants_filter}"
            elif (( ${#active_pkgs[@]} == 0 && ${#active_untracked[@]} == 0 )); then
                summary_line="Found 0 mutants in diff"
                mut_rc=0
            else
                if (( ${#core_diff_files[@]} > 0 )); then
                    resolve_core_stage0_filter "${core_diff_files[@]}"
                fi
                init_mutants_exec_env
                printf 'MUTANTS_ESTIMATE: ~%d mutant(s) (%d pkg(s), %d untracked file(s)%s; recommend NotificationTimeoutSeconds>=1500)\n' "$est_total" "${#active_pkgs[@]}" "${#active_untracked[@]}" "${mutants_pkg_filter_csv:+, pkg-filter:${mutants_pkg_filter_csv}}" >&2
                for pkg in "${active_pkgs[@]}"; do
                    resolve_mutants_pkg "$pkg"
                    mark_mutants_dirty_pkg "$mut_pkg"
                    pkg_rc=0
                    pkg_out=$(run_cargo_mutants_exec --in-diff "$diff_tmp" -p "$pkg" ${filter_args[@]+"${filter_args[@]}"} -- "${mut_test_args[@]}" 2>&1) || pkg_rc=$?
                    mut_out="${mut_out}${pkg_out}"$'\n'
                    if (( pkg_rc != 0 )); then
                        mut_rc=1
                    fi
                done
                for ufile in "${active_untracked[@]}"; do
                    resolve_mutants_pkg "$ufile"
                    if [[ -n "$mut_pkg" ]]; then
                        mark_mutants_dirty_pkg "$mut_pkg"
                        u_rc=0
                        u_out=$(run_cargo_mutants_exec -p "$mut_pkg" -f "$ufile" ${filter_args[@]+"${filter_args[@]}"} -- "${mut_test_args[@]}" 2>&1) || u_rc=$?
                        mut_out="${mut_out}${u_out}"$'\n'
                        if (( u_rc != 0 )); then
                            mut_rc=1
                        fi
                    fi
                done
            fi
        fi
        rm -f "$diff_tmp" "$mut_err_tmp"
    fi
    rm -rf "$target_dir/mutants.out" "$target_dir/mutants.out.old"
    if [[ -z "$summary_line" ]]; then
        summary_line=$(echo "$mut_out" | grep -E "mutants tested|Found 0 mutants" | awk '{printf "%s%s", (NR>1?"; ":""), $0}' | tr '|' '_' || true)
    fi
    if (( mut_rc != 0 )); then
        echo "$mut_out" > "$err_log"
        if (( quiet )); then
            echo "RUST_VERIFY: FAIL | TESTS: PASS | MUTANTS: FAIL (${summary_line:-missed mutants}) | TARGET: ${mutants_target:-${mutants_filter:-git-diff}}"
            echo "FULL_LOG: $err_log"
        else
            echo "cargo mutants failed (${summary_line:-survived mutants detected}):" >&2
            echo "$mut_out" >&2
        fi
        exit 1
    fi
    mutants_tag=" | MUTANTS: PASS (${summary_line:-clean})"
fi

if (( mutants_only )); then
    if (( quiet )); then
        echo "RUST_VERIFY: PASS | PRECHECKS: SKIPPED${mutants_tag} | TARGET: syspilot-workspace"
    else
        echo "✔ Mutation checks passed (prechecks skipped via --mutants-only)${mutants_tag}."
    fi
elif (( quiet )); then
    echo "RUST_VERIFY: PASS | TESTS: core: ${core_count} | cli: ${cli_count} | tray: ${tray_count} | gui: ${gui_count} | Total: ${total_tests}/${total_tests} | CLIPPY: CLEAN | FMT: CLEAN | LINT: CLEAN${gui_smoke_tag}${footprint_tag}${cov_tag}${mutants_tag} | TARGET: syspilot-workspace"
else
    echo "✔ All Rust checks passed: fmt, clippy, universalism lint, ${total_tests} tests (core: ${core_count}, cli: ${cli_count}, tray: ${tray_count}, gui: ${gui_count}), and footprint benchmark${gui_smoke_tag}${cov_tag}${mutants_tag}."
    if [[ "$footprint_tag" == *"STALE_RELEASE"* ]]; then
        echo "Warning: target/release/syspilot-tray is older than source files (run 'cargo build --release --bin syspilot-tray' to refresh)." >&2
    elif [[ "$footprint_tag" == *"NO_RELEASE"* ]]; then
        echo "Notice: target/release/syspilot-tray not built yet; structural debug footprint check passed." >&2
    fi
fi
exit 0
