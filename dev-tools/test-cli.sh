#!/usr/bin/env bash
# [SRE-TOOLING: Hermetic CLI & Packaging Test Suite for SysPilot]
# Sprint 6 Gate: Verifies CLI flags, exit semantics, engine resilience, and packaging metadata.
# Supports quiet 1-line mode (-q / --quiet).
set -Eeuo pipefail
IFS=$'\n\t'

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
project_root=$(cd -- "$script_dir/.." && pwd -P)
CLI="${SYSPILOT_CLI_BIN:-}"
if [[ -z "$CLI" ]]; then
    (cd -- "$project_root" && cargo build --locked -p syspilot-cli >/tmp/syspilot-cli-test-build.log 2>&1) || {
        echo "Error: cargo build --locked -p syspilot-cli failed (see /tmp/syspilot-cli-test-build.log)" >&2
        exit 1
    }
    target_base="${CARGO_TARGET_DIR:-$project_root/target}"
    if [[ "$target_base" != /* ]]; then
        target_base="$project_root/$target_base"
    fi
    CLI="$target_base/debug/syspilot"
fi

quiet=0
if [[ "${1:-}" == "-q" || "${1:-}" == "--quiet" ]]; then
    quiet=1
fi

sandbox=$(mktemp -d /tmp/syspilot-cli-test.XXXXXX)
trap 'rm -rf "$sandbox"' EXIT

# Isolate environment to sandbox
export HOME="$sandbox/home"
export XDG_STATE_HOME="$sandbox/state"
export XDG_CONFIG_HOME="$sandbox/config"
export XDG_BIN_HOME="$sandbox/bin"
mkdir -p "$HOME" "$XDG_STATE_HOME/system-health" "$XDG_CONFIG_HOME/syspilot" "$XDG_BIN_HOME"

unset CARGO_TARGET_DIR SYSPILOT_PROJECT_ROOT SYSPILOT_GUI_BIN SYSPILOT_COV_LOG SYSPILOT_COV_DIFF SYSPILOT_COV_FAIL_UNDER SYSPILOT_MUTANTS_FILTER SYSPILOT_MUTANTS_ONLY SYSPILOT_MUTANTS_TMPDIR SYSPILOT_STRICT_FOOTPRINT SYSPILOT_SKIP_HYGIENE SYSPILOT_CARGO_MUTANTS_BIN SYSPILOT_UDEV_RULES_DIR SYSPILOT_GUI_SMOKE_LOCK SYSPILOT_GUI_SMOKE_NO_LOCK SYSPILOT_SYS_HEALTH SYSPILOT_MAX_STATUS_AGE SYSPILOT_TERMINAL SYSPILOT_COPILOT_CMD SYSPILOT_GOOSE_RECIPE
export SYSPILOT_SHELL_FALLBACK_BIN="${SYSPILOT_SHELL_FALLBACK_BIN:-$project_root/bin/syspilot}"

tests_passed=0
total_tests=25
current_test=""

fail() {
    local reason=$1
    if (( quiet )); then
        echo "CLI_VERIFY: FAIL | TESTS: ${tests_passed}/${total_tests} | TARGET: syspilot-cli"
        echo "DIAG_1: STEP=${current_test};EXIT=1;TARGET=syspilot-cli"
        echo "DIAG_2: SUMMARY=${reason}"
    else
        printf '  [FAIL] %s: %s\n' "$current_test" "$reason" >&2
    fi
    exit 1
}

pass_step() {
    (( ++tests_passed ))
    if (( ! quiet )); then
        printf '  [PASS] Test %2d/%d: %s\n' "$tests_passed" "$total_tests" "$current_test"
    fi
}

[[ -x "$CLI" ]] || fail "CLI executable not found or not executable at $CLI"

# -----------------------------------------------------------------------------
# Test 1: Help flags (-h, --help)
# -----------------------------------------------------------------------------
current_test="help_flags"
out_h=$("$CLI" -h 2>&1) || fail "-h returned non-zero exit code"
[[ "$out_h" == *"Usage: syspilot [OPTION]"* ]] || fail "-h missing usage header"
[[ "$out_h" =~ "-v, --version" ]] || fail "-h missing version flag"
[[ "$out_h" =~ "--copilot" ]] || fail "-h missing copilot description"
out_help=$("$CLI" --help 2>&1) || fail "--help returned non-zero exit code"
[[ "$out_help" == "$out_h" ]] || fail "-h and --help outputs differ"
pass_step

# -----------------------------------------------------------------------------
# Test 2: Version flags (-v, --version)
# -----------------------------------------------------------------------------
current_test="version_flags"
expected_ver=$(sed -n 's/^version = "\([^"]*\)"/\1/p' "$project_root/Cargo.toml" | head -n1)
out_v=$("$CLI" -v 2>&1) || fail "-v returned non-zero exit code"
[[ "$out_v" == "syspilot $expected_ver" ]] || fail "-v returned '$out_v', expected 'syspilot $expected_ver'"
out_ver=$("$CLI" --version 2>&1) || fail "--version returned non-zero exit code"
[[ "$out_ver" == "syspilot $expected_ver" ]] || fail "--version returned '$out_ver', expected 'syspilot $expected_ver'"
pass_step

# -----------------------------------------------------------------------------
# Test 3: Unknown option rejection
# -----------------------------------------------------------------------------
current_test="unknown_option_rejection"
set +e
out_unk=$("$CLI" --nonexistent-option-xyz 2>&1)
rc=$?
set -e
(( rc == 1 )) || fail "--nonexistent-option-xyz returned rc=$rc, expected 1"
[[ "$out_unk" == *"syspilot: unknown option: --nonexistent-option-xyz (use --help)"* ]] || fail "unexpected unknown option error output: $out_unk"
pass_step

# -----------------------------------------------------------------------------
# Test 4: Missing engine defense & actionable guidance
# -----------------------------------------------------------------------------
current_test="missing_engine_defense"
# 4a. Forwarding command with nonexistent engine override
set +e
out_missing=$(env SYSPILOT_SYS_HEALTH="$sandbox/no-such-engine" "$CLI" --audit 2>&1)
rc=$?
set -e
(( rc == 1 )) || fail "missing engine --audit returned rc=$rc, expected 1"
[[ "$out_missing" =~ "sys-health is not installed" ]] || fail "expected 'sys-health is not installed' message"

# 4b. Status check when no summary exists and sys-health is missing
rm -f "$XDG_STATE_HOME/system-health/summary.json"
mkdir -p "$sandbox/empty-path"
ln -s "$(command -v bash)" "$sandbox/empty-path/bash"
ln -s "$(command -v readlink)" "$sandbox/empty-path/readlink"
ln -s "$(command -v dirname)" "$sandbox/empty-path/dirname"
set +e
out_no_summary=$(env PATH="$sandbox/empty-path" "$CLI" -s 2>&1)
rc=$?
set -e
(( rc == 1 )) || fail "status check with no summary/engine returned rc=$rc, expected 1"
[[ "$out_no_summary" =~ "no readable canonical summary; sys-health is not installed" ]] || fail "expected actionable install message when summary and engine missing, got: $out_no_summary"
pass_step

# -----------------------------------------------------------------------------
# Test 5: Forwarding options to engine
# -----------------------------------------------------------------------------
current_test="forwarding_options"
mock_engine="$sandbox/bin/mock-sys-health"
cat <<'EOF' > "$mock_engine"
#!/usr/bin/env bash
printf 'MOCK_ENGINE_CALLED:%s\n' "$*"
EOF
chmod +x "$mock_engine"

for flag in "--audit" "--upgrade" "--software" "-o" "--mirrors" "-m" "-d" "-g"; do
    out_fwd=$(env SYSPILOT_SYS_HEALTH="$mock_engine" "$CLI" "$flag" 2>&1)
    [[ "$out_fwd" =~ "MOCK_ENGINE_CALLED:" ]] || fail "flag $flag failed to forward to engine: $out_fwd"
done
pass_step

# -----------------------------------------------------------------------------
# Test 6: Refusal of circular embedded engine copies
# -----------------------------------------------------------------------------
current_test="refusal_circular_embedded_engine"
embedded_engine="$sandbox/sysPilot/bin/sys-health.sh"
mkdir -p "$(dirname -- "$embedded_engine")"
cp "$mock_engine" "$embedded_engine"
set +e
out_embed=$(env SYSPILOT_SYS_HEALTH="$embedded_engine" "$CLI" --audit 2>&1)
rc=$?
set -e
(( rc == 1 )) || fail "embedded engine execution returned rc=$rc, expected 1"
[[ "$out_embed" =~ "refusing embedded sys-health copy:" ]] || fail "expected refusal message for embedded engine, got: $out_embed"
pass_step

# -----------------------------------------------------------------------------
# Test 7: Valid summary.json parsing (-j exit 0, -s exit 0)
# -----------------------------------------------------------------------------
current_test="valid_summary_json"
summary_file="$XDG_STATE_HOME/system-health/summary.json"
now_iso=$(date -u +"%Y-%m-%dT%H:%M:%SZ")
cat <<EOF > "$summary_file"
{
  "schema_version": "2.0.0",
  "status": "FLIGHT_READY",
  "timestamp": "$now_iso",
  "counts": { "errors": 0, "warnings": 0 },
  "environment": { "kernel": "6.12.1-arch1-1" },
  "gaming": { "detected": false }
}
EOF
touch "$summary_file"

out_j=$("$CLI" -j) || fail "-j failed on valid summary"
[[ "$out_j" =~ "FLIGHT_READY" ]] || fail "-j output missing FLIGHT_READY"

out_s=$("$CLI" -s) || fail "-s failed on valid summary"
[[ "$out_s" =~ "Status:       FLIGHT_READY" ]] || fail "-s output missing status"
[[ "$out_s" =~ "SysPilot — cached canonical health summary" ]] || fail "-s missing header"
pass_step

# -----------------------------------------------------------------------------
# Test 8: Stale cache detection (-j exit 3, -s exit 3)
# -----------------------------------------------------------------------------
current_test="stale_cache_detection"
# Set mtime back 25000s (> default MAX_STATUS_AGE 21600s)
touch -d "25000 seconds ago" "$summary_file"

set +e
out_stale_j=$("$CLI" -j 2>&1)
rc_j=$?
set -e
(( rc_j == 3 )) || fail "-j on stale cache returned rc=$rc_j, expected 3"
[[ "$out_stale_j" == *"FLIGHT_READY"* ]] || fail "-j on stale cache missing FLIGHT_READY output"

set +e
out_stale_s=$("$CLI" -s 2>&1)
rc_s=$?
set -e
(( rc_s == 3 )) || fail "-s on stale cache returned rc=$rc_s, expected 3"
[[ "$out_stale_s" == *"(STALE)"* ]] || fail "-s missing (STALE) marker"
[[ "$out_stale_s" =~ "cached data is stale" ]] || fail "-s missing stale warning message"
pass_step

# -----------------------------------------------------------------------------
# Test 9: Degraded state handling (ACTION_REQUIRED exit 1)
# -----------------------------------------------------------------------------
current_test="degraded_state_handling"
cat <<EOF > "$summary_file"
{
  "schema_version": "2.0.0",
  "status": "ACTION_REQUIRED",
  "timestamp": "$now_iso",
  "counts": { "errors": 2, "warnings": 1 },
  "environment": { "kernel": "6.12.1-arch1-1" },
  "gaming": { "detected": true }
}
EOF
touch "$summary_file"

set +e
out_action=$("$CLI" -s 2>&1)
rc_action=$?
set -e
(( rc_action == 1 )) || fail "ACTION_REQUIRED returned rc=$rc_action, expected 1"
[[ "$out_action" =~ "Status:       ACTION_REQUIRED" ]] || fail "missing ACTION_REQUIRED in status output"
[[ "$out_action" =~ "Game profile: detected" ]] || fail "missing Game profile detection in status output"
pass_step

# -----------------------------------------------------------------------------
# Test 10: Corrupted JSON resilience
# -----------------------------------------------------------------------------
current_test="corrupted_json_resilience"
# 10a. Malformed JSON syntax
echo '{"schema_version": "2.0.0", "broken_json":' > "$summary_file"
set +e
out_broken=$("$CLI" -s 2>&1)
rc_broken=$?
set -e
(( rc_broken == 1 )) || fail "broken JSON returned rc=$rc_broken, expected 1"
[[ "$out_broken" =~ "syspilot: invalid or incompatible summary schema" ]] || fail "expected invalid schema error, got: $out_broken"

# 10b. Incompatible schema version
echo '{"schema_version": "1.0.0", "status": "FLIGHT_READY", "timestamp": "2026-01-01"}' > "$summary_file"
set +e
out_v1=$("$CLI" -s 2>&1)
rc_v1=$?
set -e
(( rc_v1 == 1 )) || fail "incompatible schema v1 returned rc=$rc_v1, expected 1"
[[ "$out_v1" =~ "syspilot: invalid or incompatible summary schema" ]] || fail "expected invalid schema error for v1, got: $out_v1"
pass_step

# -----------------------------------------------------------------------------
# Test 11: Autostart & packaging metadata audit
# -----------------------------------------------------------------------------
current_test="packaging_and_autostart_metadata"
# 11a. Check autostart desktop entry for duplicate prevention
autostart_file="$project_root/autostart/syspilot.desktop"
[[ -f "$autostart_file" ]] || fail "autostart/syspilot.desktop not found"
grep -q "X-systemd-skip=true" "$autostart_file" || fail "autostart desktop missing X-systemd-skip=true"
grep -q "Exec=syspilot --tray" "$autostart_file" || fail "autostart desktop missing Exec=syspilot --tray"

# 11b. Check packaging desktop entry
app_desktop="$project_root/packaging/syspilot.desktop"
[[ -f "$app_desktop" ]] || fail "packaging/syspilot.desktop not found"
grep -q "Exec=syspilot --gui" "$app_desktop" || fail "packaging desktop missing Exec=syspilot --gui"
grep -q "Keywords=.*system.*health.*copilot.*" "$app_desktop" || fail "packaging desktop missing Keywords metadata"

# 11c. Check systemd service unit
service_file="$project_root/systemd/syspilot-tray.service"
[[ -f "$service_file" ]] || fail "systemd/syspilot-tray.service not found"
grep -q "Slice=app.slice" "$service_file" || fail "systemd service missing Slice=app.slice"

# 11d. Check PKGBUILD syntax
pkgbuild="$project_root/packaging/PKGBUILD"
[[ -f "$pkgbuild" ]] || fail "packaging/PKGBUILD not found"
bash -n "$pkgbuild" 2>&1 || fail "bash -n packaging/PKGBUILD failed"
grep -q "pkgver=$expected_ver" "$pkgbuild" || fail "PKGBUILD pkgver mismatch (expected $expected_ver)"

# 11e. Shellcheck validation if available
shellcheck_status="CLEAN"
if command -v shellcheck >/dev/null 2>&1; then
    shellcheck -s bash -S warning "$project_root/bin/syspilot" >/dev/null 2>&1 || fail "shellcheck failed on bin/syspilot"
    shellcheck -s bash -S warning "$project_root/dev-tools/build-and-install.sh" >/dev/null 2>&1 || fail "shellcheck failed on build-and-install.sh"
    shellcheck -s bash -S warning "$project_root/dev-tools/verify-rust.sh" >/dev/null 2>&1 || fail "shellcheck failed on verify-rust.sh"
    shellcheck -s bash -S warning "$project_root/dev-tools/bench-footprint.sh" >/dev/null 2>&1 || fail "shellcheck failed on bench-footprint.sh"
    shellcheck -s bash -S warning "$project_root/dev-tools/smoke-gui.sh" >/dev/null 2>&1 || fail "shellcheck failed on smoke-gui.sh"
    shellcheck -s bash -S warning "$project_root/dev-tools/test-cli.sh" >/dev/null 2>&1 || fail "shellcheck failed on test-cli.sh"
else
    shellcheck_status="SKIP(not_installed)"
fi
pass_step

# -----------------------------------------------------------------------------
# Test 12: Upstream update check flag (--check-update) in help
# -----------------------------------------------------------------------------
current_test="check_update_flag_help"
[[ "$out_h" =~ "--check-update" ]] || fail "-h missing --check-update flag"
[[ "$out_h" =~ "Check upstream GitHub release for updates" ]] || fail "-h missing --check-update description"
pass_step

# -----------------------------------------------------------------------------
# Test 13: Self-update flag (--self-update) in help
# -----------------------------------------------------------------------------
current_test="self_update_flag_help"
[[ "$out_h" =~ "--self-update" ]] || fail "-h missing --self-update flag"
[[ "$out_h" =~ "Perform safe self-update and atomic build" ]] || fail "-h missing --self-update description"
pass_step

# -----------------------------------------------------------------------------
# Test 14: verify-rust.sh --mutants-diff untracked crate file coverage (PATCH-036)
# -----------------------------------------------------------------------------
current_test="verify_rust_mutants_diff_untracked"
mut_td=$(mktemp -d "/tmp/syspilot-test-mutants.XXXXXX")
mkdir -p "$mut_td/bin" "$mut_td/dev-tools" "$mut_td/crates/syspilot-core/src"
printf '[workspace]\n' > "$mut_td/Cargo.toml"
printf 'pub fn ok() {}\n' > "$mut_td/crates/syspilot-core/src/lib.rs"
printf '#!/usr/bin/env bash\necho "LINT_UNIVERSALISM: PASS"\n' > "$mut_td/dev-tools/lint-universalism.sh"
printf '#!/usr/bin/env bash\necho "FOOTPRINT: PASS"\n' > "$mut_td/dev-tools/bench-footprint.sh"
cp "$project_root/dev-tools/verify-rust.sh" "$mut_td/dev-tools/verify-rust.sh"
chmod +x "$mut_td/dev-tools/lint-universalism.sh" "$mut_td/dev-tools/bench-footprint.sh" "$mut_td/dev-tools/verify-rust.sh"
cat > "$mut_td/bin/cargo" <<EOF
#!/usr/bin/env bash
if [[ "\$1" == "test" ]]; then
    echo "Running unittests (syspilot_core)"
    echo "test result: ok. 1 passed; 0 failed;"
    echo "Running unittests (syspilot_tray)"
    echo "test result: ok. 1 passed; 0 failed;"
    echo "Running unittests (syspilot_gui)"
    echo "test result: ok. 1 passed; 0 failed;"
    exit 0
elif [[ "\$1" == "mutants" ]]; then
    echo "MUTANTS:\$*" >> "$mut_td/calls.log"
    if [[ "\${STUB_MUTANTS_FAIL:-0}" == "1" ]]; then
        if [[ " \$* " == *" --list "* ]]; then
            echo "stub mutants list error" >&2
        else
            echo "1 mutants tested in 1s: 1 missed"
        fi
        exit 2
    fi
    if [[ " \$* " == *" --list "* ]]; then
        echo "crates/syspilot-core/src/lib.rs:1: pub fn ok()"
    else
        echo "1 mutants tested in 1s: 1 caught"
    fi
    exit 0
fi
exit 0
EOF
chmod +x "$mut_td/bin/cargo"
(
    cd "$mut_td"
    git init -q
    git config user.email "test@localhost"
    git config user.name "Test"
    git add .
    git commit -q -m "init"
)
mkdir -p "$mut_td/vt"
out_clean=$(SYSPILOT_MUTANTS_TMPDIR="$mut_td/vt" PATH="$mut_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$mut_td" "$mut_td/dev-tools/verify-rust.sh" --mutants-diff -q 2>&1) || { rm -rf "$mut_td"; fail "verify-rust.sh clean --mutants-diff failed"; }
[[ "$out_clean" == *"Found 0 mutants in diff"* ]] || { rm -rf "$mut_td"; fail "expected Found 0 mutants in diff on clean repo"; }

printf 'pub fn probe() -> bool { true }\n' > "$mut_td/crates/syspilot-core/src/untracked_probe.rs"
out_untracked=$(SYSPILOT_MUTANTS_TMPDIR="$mut_td/vt" PATH="$mut_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$mut_td" "$mut_td/dev-tools/verify-rust.sh" --mutants-diff -q 2>&1) || { rm -rf "$mut_td"; fail "verify-rust.sh untracked --mutants-diff failed"; }
[[ "$out_untracked" == *"MUTANTS: PASS"* ]] || { rm -rf "$mut_td"; fail "expected MUTANTS: PASS on untracked file, got: $out_untracked"; }
grep -q -- "--copy-target=false --copy-vcs=false -o .* -p syspilot-core -f crates/syspilot-core/src/untracked_probe.rs -- --lib" "$mut_td/calls.log" || { rm -rf "$mut_td"; fail "verify-rust.sh did not pass safe out-of-tree flags for untracked_probe.rs"; }
if grep -q -- "--in-place" "$mut_td/calls.log"; then
    rm -rf "$mut_td"
    fail "verify-rust.sh must not pass --in-place to cargo mutants"
fi

if SYSPILOT_MUTANTS_TMPDIR="$mut_td/vt" PATH="$mut_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$mut_td" STUB_MUTANTS_FAIL=1 "$mut_td/dev-tools/verify-rust.sh" --mutants-diff -q >"$mut_td/fail.out" 2>&1; then
    rm -rf "$mut_td"
    fail "verify-rust.sh should fail when untracked file has surviving mutants"
fi
grep -q "MUTANTS: FAIL" "$mut_td/fail.out" || { rm -rf "$mut_td"; fail "expected MUTANTS: FAIL on surviving mutant"; }
[[ -z "$(ls -A "$mut_td/vt")" ]] || { rm -rf "$mut_td"; fail "leaked mutants work/out dirs in Test 14"; }

# Sub-cases for --mutants-list and fail-closed --mutants <target>
rm -f "$mut_td/crates/syspilot-core/src/untracked_probe.rs"
mkdir -p "$mut_td/tmp" "$mut_td/vt"

# 1) --mutants-list on clean repo -> 0 mutant(s), exit 0
out_list_clean=$(SYSPILOT_MUTANTS_TMPDIR="$mut_td/vt" TMPDIR="$mut_td/tmp" PATH="$mut_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$mut_td" "$mut_td/dev-tools/verify-rust.sh" --mutants-list 2>&1) || { rm -rf "$mut_td"; fail "verify-rust.sh --mutants-list on clean repo failed"; }
[[ "$out_list_clean" == *"MUTANTS_LIST: 0 mutant(s)"* ]] || { rm -rf "$mut_td"; fail "expected MUTANTS_LIST: 0 mutant(s), got: $out_list_clean"; }
[[ -z "$(ls -A "$mut_td/tmp")" && -z "$(ls -A "$mut_td/vt")" ]] || { rm -rf "$mut_td"; fail "leaked temp files after clean --mutants-list"; }

# 2) --mutants <existing> --mutants-list -> >0, exit 0
out_list_file=$(SYSPILOT_MUTANTS_TMPDIR="$mut_td/vt" TMPDIR="$mut_td/tmp" PATH="$mut_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$mut_td" "$mut_td/dev-tools/verify-rust.sh" --mutants crates/syspilot-core/src/lib.rs --mutants-list 2>&1) || { rm -rf "$mut_td"; fail "verify-rust.sh --mutants <existing> --mutants-list failed"; }
[[ "$out_list_file" =~ MUTANTS_LIST:\ [1-9][0-9]*\ mutant\(s\) ]] || { rm -rf "$mut_td"; fail "expected >0 mutants in MUTANTS_LIST, got: $out_list_file"; }
[[ -z "$(ls -A "$mut_td/tmp")" && -z "$(ls -A "$mut_td/vt")" ]] || { rm -rf "$mut_td"; fail "leaked temp files after file --mutants-list"; }

# 3) --mutants <nonexistent> --mutants-list -> fail-closed exit != 0, no cargo mutants call
: > "$mut_td/calls.log"
if SYSPILOT_MUTANTS_TMPDIR="$mut_td/vt" TMPDIR="$mut_td/tmp" PATH="$mut_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$mut_td" "$mut_td/dev-tools/verify-rust.sh" --mutants crates/syspilot-core/src/nonexistent_xyz.rs --mutants-list >"$mut_td/miss_list.out" 2>&1; then
    rm -rf "$mut_td"
    fail "verify-rust.sh --mutants <nonexistent> --mutants-list should fail"
fi
grep -q "MUTANTS_LIST_ERROR" "$mut_td/miss_list.out" || { rm -rf "$mut_td"; fail "expected MUTANTS_LIST_ERROR for missing target"; }
[[ ! -s "$mut_td/calls.log" ]] || { rm -rf "$mut_td"; fail "cargo mutants should not be called for nonexistent file"; }
[[ -z "$(ls -A "$mut_td/tmp")" && -z "$(ls -A "$mut_td/vt")" ]] || { rm -rf "$mut_td"; fail "leaked temp files after missing file --mutants-list"; }

# 4) --mutants <nonexistent> (with -q and normal) -> fail-closed exit != 0, MUTANTS: FAIL, no cargo mutants call
if SYSPILOT_MUTANTS_TMPDIR="$mut_td/vt" TMPDIR="$mut_td/tmp" PATH="$mut_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$mut_td" "$mut_td/dev-tools/verify-rust.sh" --mutants crates/syspilot-core/src/nonexistent_xyz.rs -q >"$mut_td/miss_q.out" 2>&1; then
    rm -rf "$mut_td"
    fail "verify-rust.sh --mutants <nonexistent> -q should fail"
fi
grep -q "MUTANTS: FAIL" "$mut_td/miss_q.out" || { rm -rf "$mut_td"; fail "expected MUTANTS: FAIL for missing target (-q)"; }
if SYSPILOT_MUTANTS_TMPDIR="$mut_td/vt" TMPDIR="$mut_td/tmp" PATH="$mut_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$mut_td" "$mut_td/dev-tools/verify-rust.sh" --mutants crates/syspilot-core/src/nonexistent_xyz.rs >"$mut_td/miss_v.out" 2>&1; then
    rm -rf "$mut_td"
    fail "verify-rust.sh --mutants <nonexistent> should fail"
fi
grep -q "target file not found" "$mut_td/miss_v.out" || { rm -rf "$mut_td"; fail "expected target file not found in normal stderr"; }
[[ ! -s "$mut_td/calls.log" ]] || { rm -rf "$mut_td"; fail "cargo mutants should not be called for nonexistent file (non-list)"; }
[[ -z "$(ls -A "$mut_td/tmp")" && -z "$(ls -A "$mut_td/vt")" ]] || { rm -rf "$mut_td"; fail "leaked temp files after missing file non-list"; }

# 5) --mutants <existing> --mutants-list with STUB_MUTANTS_FAIL=1 -> rc != 0 and clean tmp
if SYSPILOT_MUTANTS_TMPDIR="$mut_td/vt" TMPDIR="$mut_td/tmp" PATH="$mut_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$mut_td" STUB_MUTANTS_FAIL=1 "$mut_td/dev-tools/verify-rust.sh" --mutants crates/syspilot-core/src/lib.rs --mutants-list >"$mut_td/list_err.out" 2>&1; then
    rm -rf "$mut_td"
    fail "verify-rust.sh --mutants-list should fail when cargo mutants --list fails"
fi
grep -q "MUTANTS_LIST_ERROR" "$mut_td/list_err.out" || { rm -rf "$mut_td"; fail "expected MUTANTS_LIST_ERROR when cargo mutants --list fails"; }
[[ -z "$(ls -A "$mut_td/tmp")" && -z "$(ls -A "$mut_td/vt")" ]] || { rm -rf "$mut_td"; fail "leaked temp files after --mutants-list error"; }

# 6) --mutants <existing> -q (non-list) with STUB_MUTANTS_FAIL=1 -> rc != 0, MUTANTS: FAIL, zero --in-place calls, clean tmp
: > "$mut_td/calls.log"
if SYSPILOT_MUTANTS_TMPDIR="$mut_td/vt" TMPDIR="$mut_td/tmp" PATH="$mut_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$mut_td" STUB_MUTANTS_FAIL=1 "$mut_td/dev-tools/verify-rust.sh" --mutants crates/syspilot-core/src/lib.rs -q >"$mut_td/nonlist_err.out" 2>&1; then
    rm -rf "$mut_td"
    fail "verify-rust.sh --mutants -q should fail when cargo mutants --list fails"
fi
grep -q "MUTANTS: FAIL" "$mut_td/nonlist_err.out" || { rm -rf "$mut_td"; fail "expected MUTANTS: FAIL when cargo mutants --list fails"; }
if grep -q -- "--in-place" "$mut_td/calls.log"; then
    rm -rf "$mut_td"
    fail "cargo mutants --in-place must not run when --list fails"
fi
[[ -z "$(ls -A "$mut_td/tmp")" && -z "$(ls -A "$mut_td/vt")" ]] || { rm -rf "$mut_td"; fail "leaked temp files after non-list --list error"; }

rm -rf "$mut_td"
pass_step

# -----------------------------------------------------------------------------
# Test 15: verify-rust.sh --cov fast LLVM coverage gate (PATCH-038)
# -----------------------------------------------------------------------------
current_test="verify_rust_cov_gate"
cov_td=$(mktemp -d "/tmp/syspilot-test-cov.XXXXXX")
mkdir -p "$cov_td/bin" "$cov_td/dev-tools" "$cov_td/crates/syspilot-core/src"
printf '[workspace]\n' > "$cov_td/Cargo.toml"
printf 'pub fn ok() {}\n' > "$cov_td/crates/syspilot-core/src/lib.rs"
printf '#!/usr/bin/env bash\necho "LINT_UNIVERSALISM: PASS"\n' > "$cov_td/dev-tools/lint-universalism.sh"
printf '#!/usr/bin/env bash\necho "FOOTPRINT: PASS"\n' > "$cov_td/dev-tools/bench-footprint.sh"
cp "$project_root/dev-tools/verify-rust.sh" "$cov_td/dev-tools/verify-rust.sh"
chmod +x "$cov_td/dev-tools/lint-universalism.sh" "$cov_td/dev-tools/bench-footprint.sh" "$cov_td/dev-tools/verify-rust.sh"
cat > "$cov_td/bin/cargo" <<EOF
#!/usr/bin/env bash
echo "CARGO:\$*" >> "$cov_td/cargo.log"
if [[ "\$1" == "test" ]]; then
    echo "Running unittests (syspilot_core)"
    echo "test result: ok. 1 passed; 0 failed;"
    echo "Running unittests (syspilot_tray)"
    echo "test result: ok. 1 passed; 0 failed;"
    echo "Running unittests (syspilot_gui)"
    echo "test result: ok. 1 passed; 0 failed;"
    exit 0
elif [[ "\$1" == "metadata" ]]; then
    printf '{"packages":[{"name":"syspilot-core","manifest_path":"%s/crates/syspilot-core/Cargo.toml"},{"name":"syspilot-tray","manifest_path":"%s/crates/syspilot-tray/Cargo.toml"},{"name":"syspilot-gui","manifest_path":"%s/crates/syspilot-gui/Cargo.toml"}]}\n' "\$PWD" "\$PWD" "\$PWD"
    exit 0
elif [[ "\$1" == "llvm-cov" ]]; then
    if [[ "\${STUB_COV_MISSING:-0}" == "1" ]]; then
        echo "error: no such command: \`llvm-cov\`" >&2
        exit 101
    fi
    if [[ "\$2" == "clean" ]]; then
        exit 0
    fi
    if [[ "\$2" == "report" ]]; then
        echo "Filename   Regions   Missed Regions     Cover   Functions  Missed Functions  Executed       Lines      Missed Lines     Cover"
        exit 0
    fi
    out_path=""
    while (( \$# > 0 )); do
        if [[ "\$1" == "--output-path" ]]; then
            out_path="\$2"
            shift 2
        else
            shift
        fi
    done
    cat > "\$out_path" <<'JSON'
{
  "data": [
    {
      "files": [
        {
          "filename": "crates/syspilot-core/src/lib.rs",
          "summary": {
            "lines": { "count": 20, "covered": 19, "percent": 95.0 },
            "functions": { "count": 2, "covered": 2, "percent": 100.0 },
            "regions": { "count": 10, "covered": 9, "percent": 90.0 }
          }
        },
        {
          "filename": "crates/syspilot-core/src/new_cov.rs",
          "summary": {
            "lines": { "count": 10, "covered": 5, "percent": 50.0 },
            "functions": { "count": 1, "covered": 1, "percent": 100.0 },
            "regions": { "count": 8, "covered": 4, "percent": 50.0 }
          }
        },
        {
          "filename": "/tmp/stale-foreign-worktree/crates/syspilot-core/src/new_cov.rs",
          "summary": {
            "lines": { "count": 100, "covered": 0, "percent": 0.0 },
            "functions": { "count": 1, "covered": 0, "percent": 0.0 },
            "regions": { "count": 100, "covered": 0, "percent": 0.0 }
          }
        }
      ],
      "totals": {
        "lines": { "count": 30, "covered": 24, "percent": 80.0 },
        "functions": { "count": 3, "covered": 3, "percent": 100.0 },
        "regions": { "count": 18, "covered": 13, "percent": 72.2 }
      }
    }
  ],
  "version": "2.0.1"
}
JSON
    exit 0
fi
exit 0
EOF
chmod +x "$cov_td/bin/cargo"
(
    cd "$cov_td"
    git init -q
    git config user.email "test@localhost"
    git config user.name "Test"
    git add .
    git commit -q -m "init"
)
out_cov_clean=$(PATH="$cov_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$cov_td" SYSPILOT_COV_LOG="$cov_td/cov.log" "$cov_td/dev-tools/verify-rust.sh" --cov -q 2>&1) || { rm -rf "$cov_td"; fail "verify-rust.sh clean --cov failed: $out_cov_clean"; }
[[ "$out_cov_clean" == *"COV: PASS (L:80.0% R:72.2% F:100.0%)"* ]] || { rm -rf "$cov_td"; fail "unexpected clean --cov output: $out_cov_clean"; }
[[ -f "$cov_td/cov.log" ]] || { rm -rf "$cov_td"; fail "expected coverage report log at $cov_td/cov.log"; }

printf 'pub fn uncovered() -> bool { false }\n' > "$cov_td/crates/syspilot-core/src/new_cov.rs"
out_cov_diff=$(PATH="$cov_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$cov_td" SYSPILOT_COV_LOG="$cov_td/cov.log" "$cov_td/dev-tools/verify-rust.sh" --cov -q 2>&1) || { rm -rf "$cov_td"; fail "verify-rust.sh diff --cov failed: $out_cov_diff"; }
[[ "$out_cov_diff" == *"DIFF_L:50.0% DIFF_R:50.0%"* ]] || { rm -rf "$cov_td"; fail "expected DIFF_L:50.0% DIFF_R:50.0% in --cov output, got: $out_cov_diff"; }

# 15b. --cov-diff scopes to changed crates and falls back to --workspace for Cargo.toml/Cargo.lock or clean diff
: > "$cov_td/cargo.log"
out_cov_scoped=$(PATH="$cov_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$cov_td" SYSPILOT_COV_LOG="$cov_td/cov.log" "$cov_td/dev-tools/verify-rust.sh" --cov-diff -q 2>&1) || { rm -rf "$cov_td"; fail "verify-rust.sh --cov-diff failed: $out_cov_scoped"; }
[[ "$out_cov_scoped" == *"DIFF_L:50.0% DIFF_R:50.0%"* ]] || { rm -rf "$cov_td"; fail "expected DIFF_L:50.0% DIFF_R:50.0% in --cov-diff output, got: $out_cov_scoped"; }
grep -qE "^CARGO:llvm-cov -p syspilot-core --locked" "$cov_td/cargo.log" || { rm -rf "$cov_td"; fail "expected --cov-diff to scope cargo llvm-cov to -p syspilot-core"; }
grep -qF "=== SCOPED COVERAGE (syspilot-core):" "$cov_td/cov.log" || { rm -rf "$cov_td"; fail "expected SCOPED COVERAGE header in cov.log"; }

mkdir -p "$cov_td/crates/syspilot-tray/src"
printf 'pub fn tray_cov() {}\n' > "$cov_td/crates/syspilot-tray/src/main.rs"
: > "$cov_td/cargo.log"
PATH="$cov_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$cov_td" SYSPILOT_COV_LOG="$cov_td/cov.log" "$cov_td/dev-tools/verify-rust.sh" --cov-diff -q >/dev/null 2>&1 || { rm -rf "$cov_td"; fail "verify-rust.sh multi-crate --cov-diff failed"; }
grep -qE "^CARGO:llvm-cov -p syspilot-core -p syspilot-tray --locked" "$cov_td/cargo.log" || { rm -rf "$cov_td"; fail "expected multi-crate --cov-diff -p syspilot-core -p syspilot-tray"; }

printf '[workspace]\n# touched\n' > "$cov_td/Cargo.toml"
: > "$cov_td/cargo.log"
PATH="$cov_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$cov_td" SYSPILOT_COV_LOG="$cov_td/cov.log" "$cov_td/dev-tools/verify-rust.sh" --cov-diff -q >/dev/null 2>&1 || { rm -rf "$cov_td"; fail "verify-rust.sh Cargo.toml fallback --cov-diff failed"; }
grep -qE "^CARGO:llvm-cov --workspace --locked" "$cov_td/cargo.log" || { rm -rf "$cov_td"; fail "expected Cargo.toml change to fall back --cov-diff to --workspace"; }
rm -f "$cov_td/crates/syspilot-tray/src/main.rs" "$cov_td/crates/syspilot-core/src/new_cov.rs"
(cd "$cov_td" && git checkout -q -- Cargo.toml)
: > "$cov_td/cargo.log"
PATH="$cov_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$cov_td" SYSPILOT_COV_LOG="$cov_td/cov.log" "$cov_td/dev-tools/verify-rust.sh" --cov-diff -q >/dev/null 2>&1 || { rm -rf "$cov_td"; fail "verify-rust.sh clean fallback --cov-diff failed"; }
grep -qE "^CARGO:llvm-cov --workspace --locked" "$cov_td/cargo.log" || { rm -rf "$cov_td"; fail "expected clean tree --cov-diff to fall back to --workspace"; }
printf 'pub fn uncovered() -> bool { false }\n' > "$cov_td/crates/syspilot-core/src/new_cov.rs"

if PATH="$cov_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$cov_td" SYSPILOT_COV_LOG="$cov_td/cov.log" "$cov_td/dev-tools/verify-rust.sh" --cov-fail-under 80 -q >"$cov_td/fail_thresh.out" 2>&1; then
    rm -rf "$cov_td"
    fail "verify-rust.sh should fail when diff region coverage (50%) is below --cov-fail-under 80"
fi
grep -q "COV: FAIL" "$cov_td/fail_thresh.out" || { rm -rf "$cov_td"; fail "expected COV: FAIL on threshold breach"; }

if PATH="$cov_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$cov_td" SYSPILOT_COV_LOG="$cov_td/cov.log" STUB_COV_MISSING=1 "$cov_td/dev-tools/verify-rust.sh" --cov -q >"$cov_td/fail_missing.out" 2>&1; then
    rm -rf "$cov_td"
    fail "verify-rust.sh should fail when cargo-llvm-cov is missing"
fi
grep -q "cargo-llvm-cov" "$cov_td/fail_missing.out" || { rm -rf "$cov_td"; fail "expected cargo-llvm-cov install hint on missing subcommand"; }

# 15c. Workspace-Stamped Clean across shared CARGO_TARGET_DIR/debug and llvm-cov-target worktrees
shared_tgt="$cov_td/shared-target"
mkdir -p "$shared_tgt/debug/deps" "$shared_tgt/llvm-cov-target/debug/deps"
printf 'ext_dbg' > "$shared_tgt/debug/deps/external_dep.rlib"
printf 'stale_dbg_gui' > "$shared_tgt/debug/syspilot-gui"
printf 'stale_dbg_cli' > "$shared_tgt/debug/syspilot"
printf 'ext' > "$shared_tgt/llvm-cov-target/debug/deps/external_dep.rlib"
printf 'stale_profraw' > "$shared_tgt/llvm-cov-target/foreign-1.profraw"
printf 'stale_profdata' > "$shared_tgt/llvm-cov-target/foreign.profdata"
printf 'stale_list' > "$shared_tgt/llvm-cov-target/foreign-profraw-list"
printf 'stale_gui' > "$shared_tgt/llvm-cov-target/debug/syspilot-gui"
printf 'stale_cli' > "$shared_tgt/llvm-cov-target/debug/syspilot"
printf 'lock_v1\n' > "$cov_td/Cargo.lock"
: > "$cov_td/cargo.log"
CARGO_TARGET_DIR="$shared_tgt" PATH="$cov_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$cov_td" SYSPILOT_COV_LOG="$cov_td/cov.log" "$cov_td/dev-tools/verify-rust.sh" --cov -q >/dev/null 2>&1 || { rm -rf "$cov_td"; fail "verify-rust.sh --cov missing-stamp clean failed"; }
grep -qFx "CARGO:clean --target-dir $shared_tgt --workspace --profile dev --locked" "$cov_td/cargo.log" || { rm -rf "$cov_td"; fail "expected cargo clean --workspace --profile dev on unstamped debug target"; }
grep -qFx "CARGO:llvm-cov clean --workspace --locked" "$cov_td/cargo.log" || { rm -rf "$cov_td"; fail "expected cargo llvm-cov clean on unstamped llvm-cov-target"; }
[[ ! -f "$shared_tgt/debug/syspilot-gui" && ! -f "$shared_tgt/debug/syspilot" ]] || { rm -rf "$cov_td"; fail "stale shared debug/syspilot* binaries were not removed"; }
[[ -f "$shared_tgt/debug/deps/external_dep.rlib" ]] || { rm -rf "$cov_td"; fail "shared debug external dependency cache must be preserved"; }
[[ ! -f "$shared_tgt/llvm-cov-target/foreign-1.profraw" && ! -f "$shared_tgt/llvm-cov-target/foreign.profdata" && ! -f "$shared_tgt/llvm-cov-target/foreign-profraw-list" ]] || { rm -rf "$cov_td"; fail "stale profraw/profdata/profraw-list were not removed on unstamped llvm-cov-target"; }
[[ ! -f "$shared_tgt/llvm-cov-target/debug/syspilot-gui" && ! -f "$shared_tgt/llvm-cov-target/debug/syspilot" ]] || { rm -rf "$cov_td"; fail "stale debug/syspilot* binaries were not removed on unstamped llvm-cov-target"; }
[[ -f "$shared_tgt/llvm-cov-target/debug/deps/external_dep.rlib" ]] || { rm -rf "$cov_td"; fail "external dependency cache must be preserved during workspace-stamped clean"; }
cur_ws_canon=$(readlink -f -- "$cov_td")
[[ "$(cat "$shared_tgt/.syspilot-target-workspace" 2>/dev/null || true)" == "$cur_ws_canon" ]] || { rm -rf "$cov_td"; fail "expected .syspilot-target-workspace to record $cur_ws_canon"; }
[[ "$(cat "$shared_tgt/llvm-cov-target/.syspilot-cov-workspace" 2>/dev/null || true)" == "$cur_ws_canon" ]] || { rm -rf "$cov_td"; fail "expected .syspilot-cov-workspace to record $cur_ws_canon"; }

# Same worktree: zero clean on both debug and llvm-cov-target
: > "$cov_td/cargo.log"
CARGO_TARGET_DIR="$shared_tgt" PATH="$cov_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$cov_td" SYSPILOT_COV_LOG="$cov_td/cov.log" "$cov_td/dev-tools/verify-rust.sh" --cov -q >/dev/null 2>&1 || { rm -rf "$cov_td"; fail "verify-rust.sh --cov same-worktree run failed"; }
if grep -qE "^CARGO:(clean --target-dir .*--workspace|llvm-cov clean)" "$cov_td/cargo.log"; then
    rm -rf "$cov_td"
    fail "verify-rust.sh --cov must not clean target or llvm-cov-target when worktree is unchanged"
fi

# Worktree switch with identical Cargo.lock (newer mtime): non-cov cleans debug workspace + preserves cov cache; --cov cleans cov foreign artifacts
cov_wt2="$cov_td/wt2"
mkdir -p "$cov_wt2/dev-tools" "$cov_wt2/crates/syspilot-core/src"
cp "$cov_td/Cargo.toml" "$cov_wt2/Cargo.toml"
cp "$cov_td/Cargo.lock" "$cov_wt2/Cargo.lock"
cp "$cov_td/crates/syspilot-core/src/lib.rs" "$cov_wt2/crates/syspilot-core/src/lib.rs"
cp "$cov_td/dev-tools/lint-universalism.sh" "$cov_td/dev-tools/bench-footprint.sh" "$cov_td/dev-tools/verify-rust.sh" "$cov_wt2/dev-tools/"
touch -d "+10 seconds" "$cov_wt2/Cargo.lock"
: > "$cov_td/cargo.log"
CARGO_TARGET_DIR="$shared_tgt" PATH="$cov_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$cov_wt2" "$cov_wt2/dev-tools/verify-rust.sh" -q >/dev/null 2>&1 || { rm -rf "$cov_td"; fail "verify-rust.sh non-cov in wt2 failed"; }
grep -qFx "CARGO:clean --target-dir $shared_tgt --workspace --profile dev --locked" "$cov_td/cargo.log" || { rm -rf "$cov_td"; fail "expected debug workspace clean on worktree switch"; }
[[ -f "$shared_tgt/llvm-cov-target/debug/deps/external_dep.rlib" ]] || { rm -rf "$cov_td"; fail "non-cov run in worktree with identical Cargo.lock must preserve llvm-cov-target"; }
wt2_canon=$(readlink -f -- "$cov_wt2")
[[ "$(cat "$shared_tgt/.syspilot-target-workspace" 2>/dev/null || true)" == "$wt2_canon" ]] || { rm -rf "$cov_td"; fail "expected .syspilot-target-workspace to update to $wt2_canon"; }

printf 'wt1_profraw' > "$shared_tgt/llvm-cov-target/wt1.profraw"
printf 'wt1_profdata' > "$shared_tgt/llvm-cov-target/wt1.profdata"
printf 'wt1_list' > "$shared_tgt/llvm-cov-target/wt1-profraw-list"
printf 'wt1_tray' > "$shared_tgt/llvm-cov-target/debug/syspilot-tray"
: > "$cov_td/cargo.log"
CARGO_TARGET_DIR="$shared_tgt" PATH="$cov_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$cov_wt2" SYSPILOT_COV_LOG="$cov_td/cov.log" "$cov_wt2/dev-tools/verify-rust.sh" --cov -q >/dev/null 2>&1 || { rm -rf "$cov_td"; fail "verify-rust.sh --cov worktree switch failed"; }
grep -qFx "CARGO:llvm-cov clean --workspace --locked" "$cov_td/cargo.log" || { rm -rf "$cov_td"; fail "expected cargo llvm-cov clean on worktree switch"; }
if grep -qFx "CARGO:clean --target-dir $shared_tgt --workspace --profile dev --locked" "$cov_td/cargo.log"; then
    rm -rf "$cov_td"
    fail "debug workspace must not re-clean when already stamped to wt2"
fi
[[ ! -f "$shared_tgt/llvm-cov-target/wt1.profraw" && ! -f "$shared_tgt/llvm-cov-target/wt1.profdata" && ! -f "$shared_tgt/llvm-cov-target/wt1-profraw-list" && ! -f "$shared_tgt/llvm-cov-target/debug/syspilot-tray" ]] || { rm -rf "$cov_td"; fail "foreign worktree artifacts were not removed on worktree switch"; }
[[ -f "$shared_tgt/llvm-cov-target/debug/deps/external_dep.rlib" ]] || { rm -rf "$cov_td"; fail "external dependency cache lost on worktree switch"; }
[[ "$(cat "$shared_tgt/llvm-cov-target/.syspilot-cov-workspace" 2>/dev/null || true)" == "$wt2_canon" ]] || { rm -rf "$cov_td"; fail "expected .syspilot-cov-workspace to update to $wt2_canon"; }

# Failed clean must fail closed and keep previous workspace stamp
if CARGO_TARGET_DIR="$shared_tgt" PATH="$cov_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$cov_td" SYSPILOT_COV_LOG="$cov_td/cov.log" STUB_COV_MISSING=1 "$cov_td/dev-tools/verify-rust.sh" --cov -q >"$cov_td/fail_clean.out" 2>&1; then
    rm -rf "$cov_td"
    fail "verify-rust.sh --cov should fail when cargo llvm-cov clean fails"
fi
grep -q "STEP=cov_clean" "$cov_td/fail_clean.out" || { rm -rf "$cov_td"; fail "expected STEP=cov_clean on clean failure: $(cat "$cov_td/fail_clean.out")"; }
[[ "$(cat "$shared_tgt/llvm-cov-target/.syspilot-cov-workspace" 2>/dev/null || true)" == "$wt2_canon" ]] || { rm -rf "$cov_td"; fail ".syspilot-cov-workspace must not change when clean fails"; }
rm -rf "$cov_td"
pass_step

# -----------------------------------------------------------------------------
# Test 16: lint-universalism.sh /usr/bin & /usr/local/bin guard + allow override
# -----------------------------------------------------------------------------
current_test="lint_universalism_usr_bin_guard"
lint_td=$(mktemp -d "/tmp/syspilot-test-lint.XXXXXX")
cat > "$lint_td/sample.rs" <<'EOF'
use std::path::{Path, PathBuf};
pub fn bad_bins() -> (PathBuf, &'static Path) {
    (PathBuf::from("/usr/bin/bash"), Path::new("/usr/local/bin/tool"))
}
EOF
if "$project_root/dev-tools/lint-universalism.sh" --target-dir "$lint_td" -q >"$lint_td/fail.out" 2>&1; then
    rm -rf "$lint_td"
    fail "lint-universalism.sh should reject unparameterized /usr/bin and /usr/local/bin paths"
fi
grep -q "LINT_UNIVERSALISM: FAIL" "$lint_td/fail.out" || { rm -rf "$lint_td"; fail "expected LINT_UNIVERSALISM: FAIL on /usr/bin fixture"; }
"$project_root/dev-tools/lint-universalism.sh" --target-dir "$lint_td" >"$lint_td/detail.out" 2>&1 || true
grep -q "sample.rs:3:" "$lint_td/detail.out" || { rm -rf "$lint_td"; fail "expected sample.rs:3 violation line"; }

cat > "$lint_td/sample.rs" <<'EOF'
use std::path::{Path, PathBuf};
pub fn allowed_bins() -> (PathBuf, &'static Path) {
    (
        PathBuf::from("/usr/bin/bash"), // syspilot-lint:allow
        Path::new("/usr/local/bin/tool"), // syspilot-lint:allow
    )
}
EOF
"$project_root/dev-tools/lint-universalism.sh" --target-dir "$lint_td" -q >"$lint_td/pass.out" 2>&1 || { rm -rf "$lint_td"; fail "lint-universalism.sh should allow lines marked with syspilot-lint:allow"; }
grep -q "LINT_UNIVERSALISM: PASS" "$lint_td/pass.out" || { rm -rf "$lint_td"; fail "expected LINT_UNIVERSALISM: PASS on allowed /usr/bin fixture"; }
rm -rf "$lint_td"
pass_step

# -----------------------------------------------------------------------------
# Test 17: Pre-boot stale summary notice in syspilot -s (PATCH-046)
# -----------------------------------------------------------------------------
current_test="pre_boot_stale_summary_notice"
cat <<EOF > "$summary_file"
{
  "schema_version": "2.0.0",
  "status": "FLIGHT_READY",
  "timestamp": "$now_iso",
  "counts": { "errors": 0, "warnings": 0 },
  "environment": { "kernel": "7.3.5-zen1-1-zen" },
  "gaming": { "detected": false }
}
EOF
touch "$summary_file"
mtime_epoch=$(stat -c %Y -- "$summary_file")
printf 'btime %s\n' "$((mtime_epoch - 600))" > "$sandbox/proc_stat_post"
out_post=$(env SYSPILOT_PROC_STAT="$sandbox/proc_stat_post" "$CLI" -s) || fail "-s failed on post-boot summary"
[[ "$out_post" != *"(PRE-BOOT)"* ]] || fail "-s should not mark post-boot summary as (PRE-BOOT)"

printf 'btime %s\n' "$mtime_epoch" > "$sandbox/proc_stat_eq"
out_eq=$(env SYSPILOT_PROC_STAT="$sandbox/proc_stat_eq" "$CLI" -s) || fail "-s failed on boundary mtime==btime summary"
[[ "$out_eq" != *"(PRE-BOOT)"* ]] || fail "-s should not mark mtime==btime summary as (PRE-BOOT)"

printf 'btime %s\n' "$((mtime_epoch + 600))" > "$sandbox/proc_stat_pre"
out_pre=$(env SYSPILOT_PROC_STAT="$sandbox/proc_stat_pre" "$CLI" -s) || fail "-s failed on pre-boot summary"
[[ "$out_pre" == *"(PRE-BOOT)"* ]] || fail "-s missing (PRE-BOOT) marker when mtime < btime: $out_pre"
[[ "$out_pre" == *"cached summary predates current boot"* ]] || fail "-s missing pre-boot info notice: $out_pre"
pass_step

# -----------------------------------------------------------------------------
# Test 18: Native Rust fast-path (empty PATH zero-fork) & fallback/packaging checks
# -----------------------------------------------------------------------------
current_test="native_rust_fastpath_and_shell_fallback"
touch "$summary_file"
out_empty_v=$(env PATH="" "$CLI" -v) || fail "empty PATH -v failed"
[[ "$out_empty_v" == "syspilot $expected_ver" ]] || fail "empty PATH -v mismatch: $out_empty_v"
out_empty_h=$(env PATH="" "$CLI" -h) || fail "empty PATH -h failed"
[[ "$out_empty_h" == *"Usage: syspilot [OPTION]"* ]] || fail "empty PATH -h missing usage"
out_empty_j=$(env PATH="" "$CLI" -j) || fail "empty PATH -j failed"
[[ "$out_empty_j" == *"FLIGHT_READY"* ]] || fail "empty PATH -j missing status"
out_empty_s=$(env PATH="" "$CLI" -s) || fail "empty PATH -s failed"
[[ "$out_empty_s" == *"Status:       FLIGHT_READY"* ]] || fail "empty PATH -s missing status"

out_fb_v=$(env SYSPILOT_SHELL_FALLBACK=1 "$project_root/bin/syspilot" -v) || fail "shell fallback -v failed"
[[ "$out_fb_v" == "syspilot $expected_ver" ]] || fail "shell fallback -v mismatch: $out_fb_v"
out_fb_audit=$(env SYSPILOT_SHELL_FALLBACK=1 SYSPILOT_SYS_HEALTH="$mock_engine" "$project_root/bin/syspilot" --audit) || fail "shell fallback --audit failed"
[[ "$out_fb_audit" == *"MOCK_ENGINE_CALLED:--audit"* ]] || fail "shell fallback --audit failed to forward"

iso_root="$sandbox/iso"
mkdir -p "$iso_root/bin"
cp "$CLI" "$iso_root/bin/syspilot"
set +e
out_no_gui=$(env -u SYSPILOT_SHELL_FALLBACK_BIN PATH="" HOME="$iso_root/home" "$iso_root/bin/syspilot" --gui 2>&1)
rc_no_gui=$?
out_no_tray=$(env -u SYSPILOT_SHELL_FALLBACK_BIN PATH="" HOME="$iso_root/home" "$iso_root/bin/syspilot" --tray 2>&1)
rc_no_tray=$?
set -e
(( rc_no_gui == 1 )) || fail "missing --gui returned rc=$rc_no_gui, expected 1"
[[ "$out_no_gui" == *"syspilot-gui is not installed or built"* ]] || fail "unexpected missing --gui message: $out_no_gui"
(( rc_no_tray == 1 )) || fail "missing --tray returned rc=$rc_no_tray, expected 1"
[[ "$out_no_tray" == *"syspilot-tray is not installed or built"* ]] || fail "unexpected missing --tray message: $out_no_tray"

grep -q -- "-p syspilot-cli" "$project_root/dev-tools/build-and-install.sh" || fail "build-and-install.sh missing -p syspilot-cli"
grep -q -- "-p syspilot-cli" "$pkgbuild" || fail "PKGBUILD missing -p syspilot-cli"
grep -q -- "/usr/lib/syspilot/bin/syspilot" "$pkgbuild" || fail "PKGBUILD missing /usr/lib/syspilot/bin/syspilot"
udev_rule="$project_root/packaging/65-razer-hyperspeed-uaccess.rules"
[[ -f "$udev_rule" ]] || fail "packaging/65-razer-hyperspeed-uaccess.rules not found"
grep -q 'SUBSYSTEM=="hidraw"' "$udev_rule" || fail "udev rule must scope to SUBSYSTEM==hidraw"
grep -q 'ENV{ID_USB_INTERFACE_NUM}=="02"' "$udev_rule" || fail "udev rule must pin ID_USB_INTERFACE_NUM==02"
grep -q 'TAG+="uaccess"' "$udev_rule" || fail "udev rule missing TAG+=uaccess"
if grep -Eq 'ATTRS\{idVendor\}.*ATTRS\{bInterfaceNumber\}|ATTRS\{bInterfaceNumber\}.*ATTRS\{idVendor\}' "$udev_rule"; then
    fail "udev rule must not mix usb_device and usb_interface ATTRS in one rule"
fi
grep -q -- "/usr/lib/udev/rules.d/65-razer-hyperspeed-uaccess.rules" "$pkgbuild" || fail "PKGBUILD missing /usr/lib/udev/rules.d/65-razer-hyperspeed-uaccess.rules"
pass_step

# -----------------------------------------------------------------------------
# Test 19: bench-footprint.sh --smoke isolation (never attaches to live daemon)
# -----------------------------------------------------------------------------
current_test="bench_footprint_smoke_isolation"
bp_td=$(mktemp -d "/tmp/syspilot-test-bench.XXXXXX")
mkdir -p "$bp_td/bin" "$bp_td/dev-tools" "$bp_td/target/release" "$bp_td/home/.local/bin"
cp "$project_root/dev-tools/bench-footprint.sh" "$bp_td/dev-tools/bench-footprint.sh"
chmod +x "$bp_td/dev-tools/bench-footprint.sh"
cat > "$bp_td/bin/pgrep" <<'EOF'
#!/usr/bin/env bash
if [[ "$1" == "-P" ]]; then
    parent_pid="$2"
    exec /usr/bin/pgrep -P "$parent_pid" 2>/dev/null || true
fi
echo "999999"
EOF
cat > "$bp_td/bin/dbus-run-session" <<EOF
#!/usr/bin/env bash
echo "DBUS_RUN:\$1" >> "$bp_td/calls.log"
"\$@" &
wait \$!
EOF
cat > "$bp_td/target/release/syspilot-tray" <<'EOF'
#!/usr/bin/env bash
exec -a syspilot-tray sleep 5
EOF
cat > "$bp_td/home/.local/bin/syspilot-tray" <<EOF
#!/usr/bin/env bash
echo "LOCAL_BIN_CALLED" >> "$bp_td/calls.log"
sleep 5
EOF
chmod +x "$bp_td/bin/pgrep" "$bp_td/bin/dbus-run-session" "$bp_td/target/release/syspilot-tray" "$bp_td/home/.local/bin/syspilot-tray"

bp_out=$(env -u CARGO_TARGET_DIR PATH="$bp_td/bin:$PATH" HOME="$bp_td/home" SYSPILOT_PROJECT_ROOT="$bp_td" "$bp_td/dev-tools/bench-footprint.sh" --smoke -q 2>&1) || { rm -rf "$bp_td"; fail "bench-footprint.sh --smoke failed: $bp_out"; }
[[ "$bp_out" == *"FOOTPRINT: PASS"* ]] || { rm -rf "$bp_td"; fail "expected FOOTPRINT: PASS, got: $bp_out"; }
grep -q "DBUS_RUN:$bp_td/target/release/syspilot-tray" "$bp_td/calls.log" || { rm -rf "$bp_td"; fail "bench-footprint.sh --smoke did not launch target/release/syspilot-tray via dbus-run-session"; }
if grep -q "LOCAL_BIN_CALLED" "$bp_td/calls.log"; then
    rm -rf "$bp_td"
    fail "bench-footprint.sh --smoke must not fall back to ~/.local/bin/syspilot-tray"
fi

mkdir -p "$bp_td/ext-target/release"
cp "$bp_td/target/release/syspilot-tray" "$bp_td/ext-target/release/syspilot-tray"
: > "$bp_td/calls.log"
bp_ext_out=$(PATH="$bp_td/bin:$PATH" HOME="$bp_td/home" SYSPILOT_PROJECT_ROOT="$bp_td" CARGO_TARGET_DIR="$bp_td/ext-target" "$bp_td/dev-tools/bench-footprint.sh" --smoke -q 2>&1) || { rm -rf "$bp_td"; fail "bench-footprint.sh --smoke with CARGO_TARGET_DIR failed: $bp_ext_out"; }
[[ "$bp_ext_out" == *"FOOTPRINT: PASS"* ]] || { rm -rf "$bp_td"; fail "expected FOOTPRINT: PASS with CARGO_TARGET_DIR, got: $bp_ext_out"; }
grep -q "DBUS_RUN:$bp_td/ext-target/release/syspilot-tray" "$bp_td/calls.log" || { rm -rf "$bp_td"; fail "bench-footprint.sh --smoke did not launch CARGO_TARGET_DIR binary"; }

rm -f "$bp_td/target/release/syspilot-tray"
: > "$bp_td/calls.log"
if env -u CARGO_TARGET_DIR PATH="$bp_td/bin:$PATH" HOME="$bp_td/home" SYSPILOT_PROJECT_ROOT="$bp_td" "$bp_td/dev-tools/bench-footprint.sh" --smoke -q >"$bp_td/miss.out" 2>&1; then
    rm -rf "$bp_td"
    fail "bench-footprint.sh --smoke should fail when target/ binary is missing"
fi
if grep -q "LOCAL_BIN_CALLED" "$bp_td/calls.log"; then
    rm -rf "$bp_td"
    fail "bench-footprint.sh --smoke fell back to ~/.local/bin/syspilot-tray when target/ was missing"
fi

mkdir -p "$bp_td/crates/syspilot-tray/src" "$bp_td/target/release"
cat > "$bp_td/target/release/syspilot-tray" <<'EOF'
#!/usr/bin/env bash
exec -a syspilot-tray sleep 10
EOF
chmod +x "$bp_td/target/release/syspilot-tray"
touch -d "2025-01-01 00:00:00" "$bp_td/target/release/syspilot-tray"
touch -d "2026-01-01 00:00:00" "$bp_td/crates/syspilot-tray/src/main.rs"
bp_stale_out=$(env -u CARGO_TARGET_DIR PATH="$bp_td/bin:$PATH" HOME="$bp_td/home" SYSPILOT_PROJECT_ROOT="$bp_td" "$bp_td/dev-tools/bench-footprint.sh" --smoke -q 2>&1) || { rm -rf "$bp_td"; fail "bench-footprint.sh --smoke failed on stale release: $bp_stale_out"; }
[[ "$bp_stale_out" == *"STALE_RELEASE: YES"* ]] || { rm -rf "$bp_td"; fail "expected STALE_RELEASE: YES, got: $bp_stale_out"; }
touch -d "2026-02-01 00:00:00" "$bp_td/target/release/syspilot-tray"
bp_fresh_out=$(env -u CARGO_TARGET_DIR PATH="$bp_td/bin:$PATH" HOME="$bp_td/home" SYSPILOT_PROJECT_ROOT="$bp_td" "$bp_td/dev-tools/bench-footprint.sh" --smoke -q 2>&1) || { rm -rf "$bp_td"; fail "bench-footprint.sh --smoke failed on fresh release: $bp_fresh_out"; }
[[ "$bp_fresh_out" != *"STALE_RELEASE: YES"* ]] || { rm -rf "$bp_td"; fail "unexpected STALE_RELEASE: YES on fresh release: $bp_fresh_out"; }
rm -rf "$bp_td"
pass_step

# -----------------------------------------------------------------------------
# Test 20: build-and-install.sh sync + systemctl matrix (mocked cargo & systemctl)
# -----------------------------------------------------------------------------
current_test="build_and_install_systemctl_matrix"
unset CARGO_TARGET_DIR
td="$sandbox/install-matrix"
mkdir -p "$td/repo/dev-tools" "$td/repo/bin" "$td/repo/systemd" "$td/mock-bin" "$td/home/.local/bin" "$td/config" "$td/udev-empty"
export SYSPILOT_UDEV_RULES_DIR="$td/udev-empty"
cp "$project_root/dev-tools/build-and-install.sh" "$td/repo/dev-tools/build-and-install.sh"
cp "$project_root/systemd/syspilot-tray.service" "$td/repo/systemd/syspilot-tray.service"
chmod +x "$td/repo/dev-tools/build-and-install.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$td/repo/bin/syspilot"
cat > "$td/mock-bin/cargo" <<'EOF'
#!/usr/bin/env bash
if [[ "${1:-}" == "build" ]]; then
    mkdir -p target/release
    for b in syspilot syspilot-tray syspilot-gui; do
        printf '#!/usr/bin/env bash\nexit 0\n' > "target/release/$b"
        chmod +x "target/release/$b"
    done
fi
exit 0
EOF
cat > "$td/mock-bin/systemctl" <<'EOF'
#!/usr/bin/env bash
echo "$*" >> "$SYSPILOT_MOCK_SYSTEMCTL_LOG"
case "${2:-}" in
    daemon-reload) exit 0 ;;
    is-active) [[ "${SYSPILOT_MOCK_ACTIVE:-0}" == "1" ]] ;;
    is-enabled) [[ "${SYSPILOT_MOCK_ENABLED:-0}" == "1" ]] ;;
    start) [[ "${SYSPILOT_MOCK_START_FAIL:-0}" != "1" ]] ;;
    restart) exit 0 ;;
    *) exit 0 ;;
esac
EOF
chmod +x "$td/repo/bin/syspilot" "$td/mock-bin/cargo" "$td/mock-bin/systemctl"

# Case 1: active without --start -> restart + install user systemd unit
: > "$td/sc.log"
PATH="$td/mock-bin:$PATH" HOME="$td/home" XDG_BIN_HOME="$td/home/.local/bin" XDG_CONFIG_HOME="$td/config" XDG_STATE_HOME="$td/state" SYSPILOT_MOCK_SYSTEMCTL_LOG="$td/sc.log" SYSPILOT_MOCK_ACTIVE=1 SYSPILOT_MOCK_ENABLED=1 "$td/repo/dev-tools/build-and-install.sh" >/dev/null || fail "build-and-install active case failed"
grep -q -- "--user daemon-reload" "$td/sc.log" || fail "expected systemctl --user daemon-reload"
grep -q -- "--user restart syspilot-tray.service" "$td/sc.log" || fail "expected systemctl --user restart for active unit"
[[ -f "$td/config/systemd/user/syspilot-tray.service" ]] || fail "expected installed user syspilot-tray.service"
grep -q '^ExecStart=%h/.local/bin/syspilot-tray$' "$td/config/systemd/user/syspilot-tray.service" || fail "expected %h/.local/bin/syspilot-tray ExecStart in user unit"
[[ -x "$td/home/.local/bin/syspilot-tray" && -x "$td/home/.local/bin/syspilot-gui" && -x "$td/home/.local/bin/syspilot" && -x "$td/home/.local/lib/syspilot/bin/syspilot" ]] || fail "missing installed binaries in active case"

# Case 2: enabled + inactive without --start -> warn stderr, no start/restart, exit 0
: > "$td/sc.log"
bi_err2=$(PATH="$td/mock-bin:$PATH" HOME="$td/home" XDG_BIN_HOME="$td/home/.local/bin" XDG_CONFIG_HOME="$td/config" XDG_STATE_HOME="$td/state" SYSPILOT_MOCK_SYSTEMCTL_LOG="$td/sc.log" SYSPILOT_MOCK_ACTIVE=0 SYSPILOT_MOCK_ENABLED=1 "$td/repo/dev-tools/build-and-install.sh" 2>&1 >/dev/null) || fail "build-and-install enabled+inactive without --start should exit 0"
[[ "$bi_err2" == *"Warning: syspilot-tray.service is enabled but inactive"* ]] || fail "expected inactive warning on stderr, got: $bi_err2"
if grep -qE -- "--user (start|restart)" "$td/sc.log"; then
    fail "enabled+inactive without --start must not call start/restart"
fi

# Case 3: enabled + inactive with --start -> start (and fail-closed when start fails)
: > "$td/sc.log"
bi_out3=$(PATH="$td/mock-bin:$PATH" HOME="$td/home" XDG_BIN_HOME="$td/home/.local/bin" XDG_CONFIG_HOME="$td/config" XDG_STATE_HOME="$td/state" SYSPILOT_MOCK_SYSTEMCTL_LOG="$td/sc.log" SYSPILOT_MOCK_ACTIVE=0 SYSPILOT_MOCK_ENABLED=1 SYSPILOT_MOCK_START_FAIL=0 "$td/repo/dev-tools/build-and-install.sh" --start 2>&1) || fail "build-and-install --start failed: $bi_out3"
grep -q -- "--user start syspilot-tray.service" "$td/sc.log" || fail "expected systemctl --user start with --start"
set +e
PATH="$td/mock-bin:$PATH" HOME="$td/home" XDG_BIN_HOME="$td/home/.local/bin" XDG_CONFIG_HOME="$td/config" XDG_STATE_HOME="$td/state" SYSPILOT_MOCK_SYSTEMCTL_LOG="$td/sc.log" SYSPILOT_MOCK_ACTIVE=0 SYSPILOT_MOCK_ENABLED=1 SYSPILOT_MOCK_START_FAIL=1 "$td/repo/dev-tools/build-and-install.sh" --start >/dev/null 2>&1
rc_bi_fail=$?
set -e
(( rc_bi_fail != 0 )) || fail "build-and-install --start must fail-closed when systemctl start fails"

# Case 4: disabled / missing unit without --start -> install binaries, no start/restart, exit 0
: > "$td/sc.log"
PATH="$td/mock-bin:$PATH" HOME="$td/home" XDG_BIN_HOME="$td/home/.local/bin" XDG_CONFIG_HOME="$td/config" XDG_STATE_HOME="$td/state" SYSPILOT_MOCK_SYSTEMCTL_LOG="$td/sc.log" SYSPILOT_MOCK_ACTIVE=0 SYSPILOT_MOCK_ENABLED=0 "$td/repo/dev-tools/build-and-install.sh" >/dev/null || fail "build-and-install disabled case failed"
if grep -qE -- "--user (start|restart)" "$td/sc.log"; then
    fail "disabled unit without --start must not call start/restart"
fi
[[ -x "$td/home/.local/bin/syspilot-tray" ]] || fail "missing installed syspilot-tray in disabled case"

# Case 4b: disabled / missing unit with --start -> attempts start and fails closed on failure
: > "$td/sc.log"
PATH="$td/mock-bin:$PATH" HOME="$td/home" XDG_BIN_HOME="$td/home/.local/bin" XDG_CONFIG_HOME="$td/config" XDG_STATE_HOME="$td/state" SYSPILOT_MOCK_SYSTEMCTL_LOG="$td/sc.log" SYSPILOT_MOCK_ACTIVE=0 SYSPILOT_MOCK_ENABLED=0 SYSPILOT_MOCK_START_FAIL=0 "$td/repo/dev-tools/build-and-install.sh" --start >/dev/null || fail "build-and-install disabled --start failed"
grep -q -- "--user start syspilot-tray.service" "$td/sc.log" || fail "expected systemctl --user start for disabled unit with --start"
set +e
PATH="$td/mock-bin:$PATH" HOME="$td/home" XDG_BIN_HOME="$td/home/.local/bin" XDG_CONFIG_HOME="$td/config" XDG_STATE_HOME="$td/state" SYSPILOT_MOCK_SYSTEMCTL_LOG="$td/sc.log" SYSPILOT_MOCK_ACTIVE=0 SYSPILOT_MOCK_ENABLED=0 SYSPILOT_MOCK_START_FAIL=1 "$td/repo/dev-tools/build-and-install.sh" --start >/dev/null 2>&1
rc_bi_disabled_fail=$?
set -e
(( rc_bi_disabled_fail != 0 )) || fail "build-and-install disabled --start must fail-closed when systemctl start fails"

# Case 4c: unsupervised tray holding .tray.lock -> warn without --start, stop holder on --start
mkdir -p "$td/state/syspilot"
cat > "$td/mock-bin/syspilot-tray" <<'EOF'
#!/bin/bash
exec 9>"$1"
flock -x 9
sleep 30 &
sp=$!
trap 'kill "$sp" 2>/dev/null || true; exit 0' TERM INT
wait "$sp"
EOF
chmod +x "$td/mock-bin/syspilot-tray"
"$td/mock-bin/syspilot-tray" "$td/state/syspilot/.tray.lock" &
unsupervised_pid=$!
for _ in 1 2 3 4 5 6 7 8 9 10; do
    if ! flock -n "$td/state/syspilot/.tray.lock" true 2>/dev/null; then
        break
    fi
    sleep 0.1
done
bi_err_unsup=$(PATH="$td/mock-bin:$PATH" HOME="$td/home" XDG_BIN_HOME="$td/home/.local/bin" XDG_CONFIG_HOME="$td/config" XDG_STATE_HOME="$td/state" SYSPILOT_MOCK_SYSTEMCTL_LOG="$td/sc.log" SYSPILOT_MOCK_ACTIVE=0 SYSPILOT_MOCK_ENABLED=0 "$td/repo/dev-tools/build-and-install.sh" 2>&1 >/dev/null) || { kill "$unsupervised_pid" 2>/dev/null || true; fail "build-and-install unsupervised tray case failed"; }
[[ "$bi_err_unsup" == *"running outside syspilot-tray.service"* ]] || { kill "$unsupervised_pid" 2>/dev/null || true; fail "expected unsupervised tray warning, got: $bi_err_unsup"; }
PATH="$td/mock-bin:$PATH" HOME="$td/home" XDG_BIN_HOME="$td/home/.local/bin" XDG_CONFIG_HOME="$td/config" XDG_STATE_HOME="$td/state" SYSPILOT_MOCK_SYSTEMCTL_LOG="$td/sc.log" SYSPILOT_MOCK_ACTIVE=0 SYSPILOT_MOCK_ENABLED=0 SYSPILOT_MOCK_START_FAIL=0 "$td/repo/dev-tools/build-and-install.sh" --start >/dev/null || { kill "$unsupervised_pid" 2>/dev/null || true; fail "build-and-install --start unsupervised handoff failed"; }
if kill -0 "$unsupervised_pid" 2>/dev/null; then
    kill "$unsupervised_pid" 2>/dev/null || true
    fail "expected unsupervised tray lock-holder to be stopped before --start"
fi
wait "$unsupervised_pid" 2>/dev/null || true

# Case 5: --release-only skips clippy/test and records .git source_repo
mkdir -p "$td/repo/.git"
: > "$td/cargo.log"
cat > "$td/mock-bin/cargo" <<'EOF'
#!/usr/bin/env bash
echo "$*" >> "$SYSPILOT_MOCK_CARGO_LOG"
if [[ "${1:-}" == "build" ]]; then
    mkdir -p target/release
    for b in syspilot syspilot-tray syspilot-gui; do
        printf '#!/usr/bin/env bash\nexit 0\n' > "target/release/$b"
        chmod +x "target/release/$b"
    done
fi
exit 0
EOF
chmod +x "$td/mock-bin/cargo"
SYSPILOT_MOCK_CARGO_LOG="$td/cargo.log" PATH="$td/mock-bin:$PATH" HOME="$td/home" XDG_BIN_HOME="$td/home/.local/bin" XDG_STATE_HOME="$td/state" SYSPILOT_MOCK_SYSTEMCTL_LOG="$td/sc.log" SYSPILOT_MOCK_ACTIVE=0 SYSPILOT_MOCK_ENABLED=0 "$td/repo/dev-tools/build-and-install.sh" >/dev/null || fail "build-and-install non-release-only cargo log failed"
grep -qE -- "^fmt --check$" "$td/cargo.log" || fail "build-and-install must enforce cargo fmt --check"
: > "$td/cargo.log"
SYSPILOT_MOCK_CARGO_LOG="$td/cargo.log" PATH="$td/mock-bin:$PATH" HOME="$td/home" XDG_BIN_HOME="$td/home/.local/bin" XDG_STATE_HOME="$td/state" SYSPILOT_MOCK_SYSTEMCTL_LOG="$td/sc.log" SYSPILOT_MOCK_ACTIVE=0 SYSPILOT_MOCK_ENABLED=0 "$td/repo/dev-tools/build-and-install.sh" --release-only >/dev/null || fail "build-and-install --release-only failed"
if grep -qE -- "^(fmt|clippy|test)\b" "$td/cargo.log"; then
    fail "--release-only must skip fmt, clippy, and test"
fi
[[ "$(cat "$td/state/syspilot/source_repo")" == "$td/repo" ]] || fail "source_repo mismatch"

# Case 6: bin/syspilot is_newer_version edge cases + source_repo --self-update
bash -Eeuo pipefail -c '
    source <(sed -n "/^is_newer_version()/,/^}/p" "'"$project_root"'/bin/syspilot")
    is_newer_version "2.1.14" "v2.1.15-rc1" || exit 1
    ! is_newer_version "2.1.14" "v2.1.14-rc1" || exit 1
    is_newer_version "2026.07.1" "2026.08.1" || exit 1
    ! is_newer_version "2026.09.1" "2026.08.1" || exit 1
' || fail "is_newer_version edge-case check failed"

# Standalone fallback when no .git and no source_repo
mkdir -p "$td/real-lib/syspilot/bin" "$td/empty-state/syspilot"
cp "$project_root/bin/syspilot" "$td/real-lib/syspilot/bin/syspilot"
chmod +x "$td/real-lib/syspilot/bin/syspilot"
std_out=$(HOME="$td/home" XDG_STATE_HOME="$td/empty-state" PATH="$td/mock-bin:/usr/bin:/bin" "$td/real-lib/syspilot/bin/syspilot" --self-update 2>&1) || fail "standalone --self-update failed"
[[ "$std_out" == *"standalone binary detected"* ]] || fail "expected standalone message, got: $std_out"

# source_repo pointing to non-git directory must fail-closed to standalone
printf '%s\n' "$td/not-a-git-repo" > "$td/empty-state/syspilot/source_repo"
mkdir -p "$td/not-a-git-repo"
std_bad=$(HOME="$td/home" XDG_STATE_HOME="$td/empty-state" PATH="$td/mock-bin:/usr/bin:/bin" "$td/real-lib/syspilot/bin/syspilot" --self-update 2>&1) || fail "bad source_repo --self-update failed"
[[ "$std_bad" == *"standalone binary detected"* ]] || fail "invalid source_repo must fall back to standalone, got: $std_bad"
pass_step

# -----------------------------------------------------------------------------
# Test 21: Source-install autostart & verify-rust.sh pre-release sandbox modes
# -----------------------------------------------------------------------------
current_test="autostart_user_unit_and_verify_rust_sandbox"
as_td="$sandbox/autostart"
mkdir -p "$as_td/bin" "$as_td/home/.local/bin" "$as_td/home/.local/lib/syspilot/bin" "$as_td/config" "$as_td/state/syspilot"
cp "$project_root/bin/syspilot" "$as_td/home/.local/lib/syspilot/bin/syspilot"
chmod +x "$as_td/home/.local/lib/syspilot/bin/syspilot"
printf '#!/usr/bin/env bash\nexit 0\n' > "$as_td/home/.local/bin/syspilot-tray"
chmod +x "$as_td/home/.local/bin/syspilot-tray"
cat > "$as_td/bin/pacman" <<'EOF'
#!/usr/bin/env bash
[[ "${SYSPILOT_MOCK_PACMAN:-0}" == "1" ]] || exit 1
echo "syspilot 2.1.14-1"
EOF
cat > "$as_td/bin/systemctl" <<'EOF'
#!/usr/bin/env bash
echo "$*" >> "$SYSPILOT_MOCK_SC_LOG"
case "${2:-}" in
    cat) [[ -f "$XDG_CONFIG_HOME/systemd/user/syspilot-tray.service" || "${SYSPILOT_MOCK_PKG_UNIT:-0}" == "1" ]] ;;
    is-active) exit 1 ;;
    *) exit 0 ;;
esac
EOF
chmod +x "$as_td/bin/pacman" "$as_td/bin/systemctl"

# GitClone/user-local install auto-creates user unit and enables it
: > "$as_td/sc.log"
PATH="$as_td/bin:/usr/bin:/bin" HOME="$as_td/home" XDG_BIN_HOME="$as_td/home/.local/bin" XDG_CONFIG_HOME="$as_td/config" XDG_STATE_HOME="$as_td/state" SYSPILOT_MOCK_SC_LOG="$as_td/sc.log" "$as_td/home/.local/lib/syspilot/bin/syspilot" --enable-autostart >/dev/null 2>&1 || fail "GitClone --enable-autostart failed"
[[ -f "$as_td/config/systemd/user/syspilot-tray.service" ]] || fail "expected auto-created user syspilot-tray.service"
grep -q '^ExecStart=%h/.local/bin/syspilot-tray$' "$as_td/config/systemd/user/syspilot-tray.service" || fail "expected %h/.local/bin/syspilot-tray in auto-created unit"
grep -q -- "--user enable --now syspilot-tray.service" "$as_td/sc.log" || fail "expected enable --now call"

# Pacman install preserves packaged unit without writing user override
rm -f "$as_td/config/systemd/user/syspilot-tray.service"
: > "$as_td/sc.log"
pacman_as_out=$(PATH="$as_td/bin:/usr/bin:/bin" HOME="$as_td/home" XDG_BIN_HOME="$as_td/home/.local/bin" XDG_CONFIG_HOME="$as_td/config" XDG_STATE_HOME="$as_td/state" SYSPILOT_MOCK_PACMAN=1 SYSPILOT_MOCK_PKG_UNIT=1 SYSPILOT_MOCK_SC_LOG="$as_td/sc.log" "$as_td/home/.local/lib/syspilot/bin/syspilot" --enable-autostart 2>&1) || fail "Pacman --enable-autostart failed: $pacman_as_out"
[[ -z "$pacman_as_out" ]] || fail "Pacman --enable-autostart leaked output: $pacman_as_out"
[[ ! -f "$as_td/config/systemd/user/syspilot-tray.service" ]] || fail "Pacman --enable-autostart must not overwrite user unit"
grep -q -- "--user enable --now syspilot-tray.service" "$as_td/sc.log" || fail "Pacman --enable-autostart did not invoke enable --now"

# verify-rust.sh pre-release sandbox NO_RELEASE structural fallback & --skip-footprint
vr_td="$sandbox/vr-sandbox"
mkdir -p "$vr_td/bin" "$vr_td/dev-tools" "$vr_td/crates/syspilot-core/src" "$vr_td/target/debug"
printf '[workspace]\n' > "$vr_td/Cargo.toml"
printf 'pub fn ok() {}\n' > "$vr_td/crates/syspilot-core/src/lib.rs"
printf '#!/usr/bin/env bash\necho "LINT_UNIVERSALISM: PASS"\n' > "$vr_td/dev-tools/lint-universalism.sh"
cp "$project_root/dev-tools/verify-rust.sh" "$vr_td/dev-tools/verify-rust.sh"
cat > "$vr_td/dev-tools/bench-footprint.sh" <<'EOF'
#!/usr/bin/env bash
if [[ " $* " == *" --structural-only "* ]]; then
    echo "FOOTPRINT: PASS | PRIVATE_DIRTY: 0KB | PSS: 0KB | THREADS: 4 | FDS: 12"
    exit 0
fi
echo "FOOTPRINT: FAIL | syspilot-tray binary not found and no running process"
echo "DIAG_1: STEP=bench;EXIT=1;TARGET=syspilot-tray"
echo "DIAG_2: SUMMARY=binary not found"
exit 1
EOF
chmod +x "$vr_td/dev-tools/lint-universalism.sh" "$vr_td/dev-tools/bench-footprint.sh" "$vr_td/dev-tools/verify-rust.sh"
cat > "$vr_td/bin/cargo" <<'EOF'
#!/usr/bin/env bash
if [[ "$1" == "test" ]]; then
    echo "Running unittests (syspilot_core)"
    echo "test result: ok. 1 passed; 0 failed;"
    echo "Running unittests (syspilot_tray)"
    echo "test result: ok. 1 passed; 0 failed;"
    echo "Running unittests (syspilot_gui)"
    echo "test result: ok. 1 passed; 0 failed;"
fi
exit 0
EOF
chmod +x "$vr_td/bin/cargo"
vr_norel=$(env -u CARGO_TARGET_DIR PATH="$vr_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$vr_td" "$vr_td/dev-tools/verify-rust.sh" -q 2>&1) || fail "verify-rust.sh NO_RELEASE fallback failed: $vr_norel"
[[ "$vr_norel" == *"FOOTPRINT: NO_RELEASE(STRUCTURAL_PASS)"* ]] || fail "expected NO_RELEASE(STRUCTURAL_PASS), got: $vr_norel"
if env -u CARGO_TARGET_DIR PATH="$vr_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$vr_td" SYSPILOT_STRICT_FOOTPRINT=1 "$vr_td/dev-tools/verify-rust.sh" -q >"$vr_td/strict.out" 2>&1; then
    fail "verify-rust.sh with SYSPILOT_STRICT_FOOTPRINT=1 must fail on NO_RELEASE"
fi
grep -q "FOOTPRINT: NO_RELEASE" "$vr_td/strict.out" || fail "expected FOOTPRINT: NO_RELEASE under strict mode"
vr_skip=$(env -u CARGO_TARGET_DIR PATH="$vr_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$vr_td" "$vr_td/dev-tools/verify-rust.sh" --skip-footprint -q 2>&1) || fail "verify-rust.sh --skip-footprint failed: $vr_skip"
[[ "$vr_skip" == *"FOOTPRINT: SKIP"* ]] || fail "expected FOOTPRINT: SKIP, got: $vr_skip"
if env -u CARGO_TARGET_DIR PATH="$vr_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$vr_td" SYSPILOT_STRICT_FOOTPRINT=1 "$vr_td/dev-tools/verify-rust.sh" --skip-footprint -q >/dev/null 2>&1; then
    fail "verify-rust.sh --skip-footprint must fail under SYSPILOT_STRICT_FOOTPRINT=1"
fi

cat > "$vr_td/bin/cargo" <<'EOF'
#!/usr/bin/env bash
if [[ "$1" == "clippy" || "$1" == "build" ]]; then
    echo "error: No space left on device (os error 28)" >&2
    exit 1
fi
exit 0
EOF
chmod +x "$vr_td/bin/cargo"
vr_enospc=$(PATH="$vr_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$vr_td" CARGO_TARGET_DIR="$vr_td/ext-target" "$vr_td/dev-tools/verify-rust.sh" -q 2>&1 || true)
[[ "$vr_enospc" == *"CARGO_TARGET_DIR=/var/tmp/syspilot-target"* ]] || fail "verify-rust.sh ENOSPC diagnostic missing CARGO_TARGET_DIR hint: $vr_enospc"

cp "$project_root/dev-tools/smoke-gui.sh" "$vr_td/dev-tools/smoke-gui.sh"
chmod +x "$vr_td/dev-tools/smoke-gui.sh"
sg_enospc=$(PATH="$vr_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$vr_td" CARGO_TARGET_DIR="$vr_td/ext-target" "$vr_td/dev-tools/smoke-gui.sh" -q 2>&1 || true)
[[ "$sg_enospc" == *"CARGO_TARGET_DIR=/var/tmp/syspilot-target"* ]] || fail "smoke-gui.sh ENOSPC diagnostic missing CARGO_TARGET_DIR hint: $sg_enospc"

cat > "$vr_td/bin/cargo" <<'EOF'
#!/usr/bin/env bash
mkdir -p "${CARGO_TARGET_DIR}/debug"
printf '#!/usr/bin/env bash\nexit 0\n' > "${CARGO_TARGET_DIR}/debug/syspilot-gui"
chmod +x "${CARGO_TARGET_DIR}/debug/syspilot-gui"
exit 0
EOF
chmod +x "$vr_td/bin/cargo"
sg_ok=$(PATH="$vr_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$vr_td" CARGO_TARGET_DIR="$vr_td/ext-target" WAYLAND_DISPLAY="mock-wayland" "$vr_td/dev-tools/smoke-gui.sh" -q 2>&1) || fail "smoke-gui.sh with CARGO_TARGET_DIR failed: $sg_ok"
[[ "$sg_ok" == *"GUI_SMOKE: PASS"* ]] || fail "expected GUI_SMOKE: PASS with CARGO_TARGET_DIR, got: $sg_ok"
pass_step

# -----------------------------------------------------------------------------
# Test 22: Two-stage cargo-mutants shim, hygiene pruning & bench debug fallback (PATCH-059)
# -----------------------------------------------------------------------------
current_test="verify_rust_two_stage_and_hygiene"
p59_td=$(mktemp -d "/tmp/syspilot-test-p59.XXXXXX")
mkdir -p "$p59_td/bin" "$p59_td/dev-tools" "$p59_td/crates/syspilot-tray/src" "$p59_td/crates/syspilot-core/target" "$p59_td/target/llvm-cov-target" "$p59_td/target/debug"
printf '[workspace]\n' > "$p59_td/Cargo.toml"
printf 'pub fn tray_stub() {}\n' > "$p59_td/crates/syspilot-tray/src/main.rs"
printf '#!/usr/bin/env bash\necho "LINT_UNIVERSALISM: PASS"\n' > "$p59_td/dev-tools/lint-universalism.sh"
printf '#!/usr/bin/env bash\necho "FOOTPRINT: PASS | PRIVATE_DIRTY: 0KB | PSS: 0KB | THREADS: 4 | FDS: 12"\n' > "$p59_td/dev-tools/bench-footprint.sh"
cp "$project_root/dev-tools/verify-rust.sh" "$p59_td/dev-tools/verify-rust.sh"
chmod +x "$p59_td/dev-tools/lint-universalism.sh" "$p59_td/dev-tools/bench-footprint.sh" "$p59_td/dev-tools/verify-rust.sh"

# 22a. Hygiene prune removes stray crates/*/target and incompatible rustc artifacts
printf 'rustc 1.99.0 (old)\n' > "$p59_td/target/.syspilot-rustc-version"
printf 'stale' > "$p59_td/target/debug/old.rlib"
printf 'stale' > "$p59_td/target/llvm-cov-target/cov.rlib"
cat > "$p59_td/bin/rustc" <<'EOF'
#!/usr/bin/env bash
echo "rustc 1.100.1 (new)"
EOF
chmod +x "$p59_td/bin/rustc"
prune_out=$(PATH="$p59_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$p59_td" "$p59_td/dev-tools/verify-rust.sh" --prune-targets -q 2>&1) || { rm -rf "$p59_td"; fail "verify-rust.sh --prune-targets failed: $prune_out"; }
[[ "$prune_out" == *"HYGIENE_PRUNE: PASS"* ]] || { rm -rf "$p59_td"; fail "unexpected --prune-targets output: $prune_out"; }
[[ ! -d "$p59_td/crates/syspilot-core/target" ]] || { rm -rf "$p59_td"; fail "stray crates/syspilot-core/target was not pruned"; }
[[ ! -d "$p59_td/target/debug" ]] || { rm -rf "$p59_td"; fail "stale target/debug was not pruned on rustc bump"; }
[[ ! -d "$p59_td/target/llvm-cov-target" ]] || { rm -rf "$p59_td"; fail "stale target/llvm-cov-target was not pruned"; }

# 22a2. Default SYSPILOT_TARGET_MAX_GIB=28 and --cov excludes llvm-cov-target from debug/ pruning
grep -q 'SYSPILOT_TARGET_MAX_GIB:-28' "$p59_td/dev-tools/verify-rust.sh" || { rm -rf "$p59_td"; fail "verify-rust.sh default SYSPILOT_TARGET_MAX_GIB must be 28"; }
mkdir -p "$p59_td/target/debug/incremental" "$p59_td/target/llvm-cov-target"
printf 'keep' > "$p59_td/target/debug/incremental/keep.bin"
cat > "$p59_td/bin/du" <<'EOF'
#!/usr/bin/env bash
target="${!#}"
case "$target" in
    */llvm-cov-target) printf '1500000\t%s\n' "$target" ;;
    */target) printf '2000000\t%s\n' "$target" ;;
    *) printf '0\t%s\n' "$target" ;;
esac
EOF
chmod +x "$p59_td/bin/du"
cat > "$p59_td/bin/cargo" <<'EOF'
#!/usr/bin/env bash
if [[ "$1" == "test" ]]; then
    echo "Running unittests (syspilot_core)"
    echo "test result: ok. 1 passed; 0 failed;"
    echo "Running unittests (syspilot_tray)"
    echo "test result: ok. 1 passed; 0 failed;"
    echo "Running unittests (syspilot_gui)"
    echo "test result: ok. 1 passed; 0 failed;"
elif [[ "$1" == "llvm-cov" ]]; then
    if [[ "$2" == "clean" ]]; then
        exit 0
    fi
    for ((i=1; i<=$#; i++)); do
        if [[ "${!i}" == "--output-path" ]]; then
            j=$((i + 1))
            printf '{"data":[{"totals":{"lines":{"percent":90.0},"regions":{"percent":90.0},"functions":{"percent":90.0}},"files":[]}]}' > "${!j}"
        fi
    done
fi
exit 0
EOF
chmod +x "$p59_td/bin/cargo"
cov_keep_out=$(SYSPILOT_COV_LOG="$p59_td/cov.log" SYSPILOT_TARGET_MAX_GIB=1 PATH="$p59_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$p59_td" "$p59_td/dev-tools/verify-rust.sh" --cov --skip-footprint -q 2>&1) || { rm -rf "$p59_td"; fail "verify-rust.sh --cov with SYSPILOT_TARGET_MAX_GIB=1 failed: $cov_keep_out"; }
[[ -f "$p59_td/target/debug/incremental/keep.bin" ]] || { rm -rf "$p59_td"; fail "verify-rust.sh --cov must not prune debug/incremental due to llvm-cov-target size"; }
nocov_prune_out=$(SYSPILOT_TARGET_MAX_GIB=1 PATH="$p59_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$p59_td" "$p59_td/dev-tools/verify-rust.sh" --skip-footprint -q 2>&1) || { rm -rf "$p59_td"; fail "verify-rust.sh without --cov with SYSPILOT_TARGET_MAX_GIB=1 failed: $nocov_prune_out"; }
[[ ! -f "$p59_td/target/debug/incremental/keep.bin" ]] || { rm -rf "$p59_td"; fail "verify-rust.sh without --cov must prune debug/incremental when target exceeds SYSPILOT_TARGET_MAX_GIB"; }
rm -rf "$p59_td/bin/du" "$p59_td/target/llvm-cov-target" "$p59_td/target/debug"

# 22b. Two-stage fail-fast shim: unit failure skips dbus_test::; unit pass runs dbus_test::
cat > "$p59_td/bin/cargo" <<EOF
#!/usr/bin/env bash
echo "CARGO:\$*" >> "$p59_td/cargo_shim.log"
if [[ "\$1" == "test" ]]; then
    if [[ " \$* " == *" --skip dbus_test::"* && "\${STUB_UNIT_FAIL:-0}" == "1" ]]; then
        exit 101
    fi
    echo "Running unittests (syspilot_core)"
    echo "test result: ok. 1 passed; 0 failed;"
    echo "Running unittests (syspilot_tray)"
    echo "test result: ok. 1 passed; 0 failed;"
    echo "Running unittests (syspilot_gui)"
    echo "test result: ok. 1 passed; 0 failed;"
elif [[ "\$1" == "mutants" && " \$* " == *" --list "* ]]; then
    echo "crates/syspilot-tray/src/main.rs:1: pub fn tray_stub()"
fi
exit 0
EOF
cat > "$p59_td/bin/cargo-mutants" <<EOF
#!/usr/bin/env bash
echo "MUTANTS_BIN:\$*" >> "$p59_td/cargo_shim.log"
[[ "\$1" == "mutants" ]] || exit 2
"\$CARGO" test --no-run --verbose --package=syspilot-tray@2.1.19 --bin syspilot-tray || exit \$?
"\$CARGO" test --verbose --package=syspilot-tray@2.1.19 --bin syspilot-tray || exit \$?
echo "1 mutants tested in 1s: 1 caught"
exit 0
EOF
chmod +x "$p59_td/bin/cargo" "$p59_td/bin/cargo-mutants"
(
    cd "$p59_td"
    git init -q
    git config user.email "test@localhost"
    git config user.name "Test"
    git add .
    git commit -q -m "init"
)
printf 'pub fn tray_stub() { let _ = 1; }\n' > "$p59_td/crates/syspilot-tray/src/main.rs"

: > "$p59_td/cargo_shim.log"
mkdir -p "$p59_td/vt"
if SYSPILOT_MUTANTS_TMPDIR="$p59_td/vt" PATH="$p59_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$p59_td" SYSPILOT_CARGO_MUTANTS_BIN="$p59_td/bin/cargo-mutants" STUB_UNIT_FAIL=1 "$p59_td/dev-tools/verify-rust.sh" --mutants-diff -q >"$p59_td/unit_fail.out" 2>&1; then
    rm -rf "$p59_td"
    fail "verify-rust.sh --mutants-diff should fail when Stage 1 unit tests fail"
fi
[[ -z "$(ls -A "$p59_td/vt")" ]] || { rm -rf "$p59_td"; fail "leaked mutants work/out dirs on Stage 1 fail"; }
grep -q -- "--skip dbus_test::" "$p59_td/cargo_shim.log" || { rm -rf "$p59_td"; fail "Stage 1 did not pass --skip dbus_test::"; }
if grep -qE -- "-- dbus_test::$" "$p59_td/cargo_shim.log"; then
    rm -rf "$p59_td"
    fail "Stage 2 dbus_test:: must NOT run when Stage 1 unit tests fail"
fi

: > "$p59_td/cargo_shim.log"
p59_pass=$(SYSPILOT_MUTANTS_TMPDIR="$p59_td/vt" PATH="$p59_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$p59_td" SYSPILOT_CARGO_MUTANTS_BIN="$p59_td/bin/cargo-mutants" "$p59_td/dev-tools/verify-rust.sh" --mutants-diff -q 2>&1) || { rm -rf "$p59_td"; fail "verify-rust.sh --mutants-diff two-stage pass failed: $p59_pass"; }
[[ -z "$(ls -A "$p59_td/vt")" ]] || { rm -rf "$p59_td"; fail "leaked mutants work/out dirs on Stage 2 pass"; }
[[ "$p59_pass" == *"MUTANTS: PASS"* ]] || { rm -rf "$p59_td"; fail "expected MUTANTS: PASS on two-stage run, got: $p59_pass"; }
grep -q -- "--skip dbus_test::" "$p59_td/cargo_shim.log" || { rm -rf "$p59_td"; fail "Stage 1 missing in two-stage pass"; }
grep -q -- "-- dbus_test::" "$p59_td/cargo_shim.log" || { rm -rf "$p59_td"; fail "Stage 2 dbus_test:: did not run after Stage 1 passed"; }

# 22c. bench-footprint.sh --smoke debug fallback sets structural-only + NO_RELEASE: YES
bp_dbg=$(mktemp -d "/tmp/syspilot-test-bpdbg.XXXXXX")
mkdir -p "$bp_dbg/bin" "$bp_dbg/dev-tools" "$bp_dbg/target/debug"
cp "$project_root/dev-tools/bench-footprint.sh" "$bp_dbg/dev-tools/bench-footprint.sh"
chmod +x "$bp_dbg/dev-tools/bench-footprint.sh"
cat > "$bp_dbg/bin/pgrep" <<'EOF'
#!/usr/bin/env bash
if [[ "$1" == "-P" ]]; then
    exec /usr/bin/pgrep -P "$2" 2>/dev/null || true
fi
exit 1
EOF
cat > "$bp_dbg/bin/dbus-run-session" <<'EOF'
#!/usr/bin/env bash
"$@" &
wait $!
EOF
cat > "$bp_dbg/target/debug/syspilot-tray" <<'EOF'
#!/usr/bin/env bash
exec -a syspilot-tray sleep 5
EOF
chmod +x "$bp_dbg/bin/pgrep" "$bp_dbg/bin/dbus-run-session" "$bp_dbg/target/debug/syspilot-tray"
bp_dbg_out=$(env -u CARGO_TARGET_DIR PATH="$bp_dbg/bin:$PATH" SYSPILOT_PROJECT_ROOT="$bp_dbg" "$bp_dbg/dev-tools/bench-footprint.sh" --smoke -q 2>&1) || { rm -rf "$bp_dbg" "$p59_td"; fail "bench-footprint.sh --smoke debug fallback failed: $bp_dbg_out"; }
[[ "$bp_dbg_out" == *"FOOTPRINT: PASS"* && "$bp_dbg_out" == *"NO_RELEASE: YES"* ]] || { rm -rf "$bp_dbg" "$p59_td"; fail "expected FOOTPRINT: PASS + NO_RELEASE: YES on debug fallback, got: $bp_dbg_out"; }
rm -rf "$bp_dbg" "$p59_td"
pass_step

# -----------------------------------------------------------------------------
# Test 23: verify-rust.sh --mutants-filter, unset-bin shim & smoke-gui.sh EGL retry
# -----------------------------------------------------------------------------
current_test="verify_rust_mutants_filter_shim_and_smoke_egl_retry"
t23_td=$(mktemp -d "/tmp/syspilot-test-t23.XXXXXX")
mkdir -p "$t23_td/bin" "$t23_td/dev-tools" "$t23_td/crates/syspilot-tray/src" "$t23_td/target/debug" "$t23_td/vt" "$t23_td/dri"
printf '[workspace]\n' > "$t23_td/Cargo.toml"
printf 'pub fn tray_stub() {}\n' > "$t23_td/crates/syspilot-tray/src/main.rs"
printf '#!/usr/bin/env bash\necho "LINT_UNIVERSALISM: PASS"\n' > "$t23_td/dev-tools/lint-universalism.sh"
printf '#!/usr/bin/env bash\necho "FOOTPRINT: PASS | PRIVATE_DIRTY: 0KB | PSS: 0KB | THREADS: 4 | FDS: 12"\n' > "$t23_td/dev-tools/bench-footprint.sh"
cp "$project_root/dev-tools/verify-rust.sh" "$t23_td/dev-tools/verify-rust.sh"
cp "$project_root/dev-tools/smoke-gui.sh" "$t23_td/dev-tools/smoke-gui.sh"
chmod +x "$t23_td/dev-tools/lint-universalism.sh" "$t23_td/dev-tools/bench-footprint.sh" "$t23_td/dev-tools/verify-rust.sh" "$t23_td/dev-tools/smoke-gui.sh"

cat > "$t23_td/bin/cargo" <<EOF
#!/usr/bin/env bash
echo "CARGO:\$*" >> "$t23_td/calls.log"
if [[ "\$1" == "test" ]]; then
    echo "Running unittests (syspilot_core)"
    echo "test result: ok. 1 passed; 0 failed;"
    echo "Running unittests (syspilot_tray)"
    echo "test result: ok. 1 passed; 0 failed;"
    echo "Running unittests (syspilot_gui)"
    echo "test result: ok. 1 passed; 0 failed;"
elif [[ "\$1" == "mutants" && " \$* " == *" --list "* ]]; then
    if [[ " \$* " == *"syspilot-tray"* && " \$* " == *"tray_stub"* ]]; then
        echo "crates/syspilot-tray/src/main.rs:1: pub fn tray_stub()"
    fi
fi
exit 0
EOF
cat > "$t23_td/bin/cargo-mutants" <<EOF
#!/usr/bin/env bash
echo "MUTANTS_DIRECT:\$*" >> "$t23_td/calls.log"
[[ "\$1" == "mutants" ]] || exit 2
"\$CARGO" test --no-run --package=syspilot-tray@2.1.19 --bin syspilot-tray || exit \$?
"\$CARGO" test --package=syspilot-tray@2.1.19 --bin syspilot-tray || exit \$?
echo "1 mutants tested in 1s: 1 caught"
exit 0
EOF
chmod +x "$t23_td/bin/cargo" "$t23_td/bin/cargo-mutants"

# 23a. Unset SYSPILOT_CARGO_MUTANTS_BIN + standalone --mutants-filter uses cargo-mutants directly & two-stage shim + cleans pkg
t23_pass=$(env -u SYSPILOT_CARGO_MUTANTS_BIN SYSPILOT_MUTANTS_TMPDIR="$t23_td/vt" PATH="$t23_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$t23_td" "$t23_td/dev-tools/verify-rust.sh" --mutants-filter 'tray_stub' -q 2>&1) || { rm -rf "$t23_td"; fail "verify-rust.sh --mutants-filter failed: $t23_pass"; }
[[ "$t23_pass" == *"MUTANTS: PASS"* ]] || { rm -rf "$t23_td"; fail "expected MUTANTS: PASS for --mutants-filter, got: $t23_pass"; }
grep -q "MUTANTS_DIRECT:" "$t23_td/calls.log" || { rm -rf "$t23_td"; fail "cargo-mutants direct path was bypassed when SYSPILOT_CARGO_MUTANTS_BIN unset"; }
grep -q -- "--skip dbus_test::" "$t23_td/calls.log" || { rm -rf "$t23_td"; fail "two-stage shim Stage 1 missing under --mutants-filter"; }
grep -q -- "-- dbus_test::" "$t23_td/calls.log" || { rm -rf "$t23_td"; fail "two-stage shim Stage 2 missing under --mutants-filter"; }
grep -q "CARGO:clean --target-dir" "$t23_td/calls.log" || { rm -rf "$t23_td"; fail "mutated crate clean did not run"; }
[[ ! -f "$t23_td/target/.syspilot-mutants-dirty" ]] || { rm -rf "$t23_td"; fail "leaked .syspilot-mutants-dirty marker"; }

# 23b. Zero-match --mutants-filter fails closed
if env -u SYSPILOT_CARGO_MUTANTS_BIN SYSPILOT_MUTANTS_TMPDIR="$t23_td/vt" PATH="$t23_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$t23_td" "$t23_td/dev-tools/verify-rust.sh" --mutants-filter 'nonexistent_fn_xyz' -q >"$t23_td/nomatch.out" 2>&1; then
    rm -rf "$t23_td"
    fail "verify-rust.sh --mutants-filter with 0 matches must fail closed"
fi
grep -q "MUTANTS: FAIL" "$t23_td/nomatch.out" || { rm -rf "$t23_td"; fail "expected MUTANTS: FAIL on 0-match filter"; }

# 23c. smoke-gui.sh bounded EGL [3003] retry vs persistent EGL fail vs non-EGL immediate fail
cat > "$t23_td/bin/syspilot-gui-stub" <<'EOF'
#!/usr/bin/env bash
echo "${SLINT_BACKEND:-}" >> "$T23_GUI_LOG"
if [[ "${SLINT_BACKEND:-}" == "winit-femtovg" ]]; then
    cnt_file="$T23_GUI_COUNT"
    cnt=0
    [[ -f "$cnt_file" ]] && cnt=$(cat "$cnt_file")
    cnt=$((cnt + 1))
    printf '%s' "$cnt" > "$cnt_file"
    if [[ "${T23_MODE:-}" == "transient" && "$cnt" -eq 1 ]]; then
        echo "Error: FemtoVG Renderer: Failed to make newly created OpenGL context current: [3003] out of memory" >&2
        exit 1
    elif [[ "${T23_MODE:-}" == "persistent" ]]; then
        echo "Error: FemtoVG Renderer: Failed to make newly created OpenGL context current: [3003] out of memory" >&2
        exit 1
    elif [[ "${T23_MODE:-}" == "other_err" ]]; then
        echo "Error: synthetic widget panic" >&2
        exit 1
    fi
fi
exit 0
EOF
chmod +x "$t23_td/bin/syspilot-gui-stub"
# Wrap smoke-gui.sh with a mock render node only if host has none; if host has renderD*, winit-femtovg already runs.
# To guarantee winit-femtovg runs even in headless CI, check /dev/dri/renderD*; skip 23c femtovg subcheck only if no render node exists.
if compgen -G "/dev/dri/renderD*" >/dev/null; then
    : > "$t23_td/gui.log"
    rm -f "$t23_td/gui.cnt"
    sg_retry=$(T23_MODE=transient T23_GUI_LOG="$t23_td/gui.log" T23_GUI_COUNT="$t23_td/gui.cnt" WAYLAND_DISPLAY="mock-wayland" SYSPILOT_GUI_SMOKE_BACKOFF_SECS=0 SYSPILOT_GUI_SMOKE_SURFACE_SETTLE_SECS=0 SYSPILOT_GUI_SMOKE_LOCK="$t23_td/smoke.lock" "$t23_td/dev-tools/smoke-gui.sh" --bin "$t23_td/bin/syspilot-gui-stub" -q 2>&1) || { rm -rf "$t23_td"; fail "smoke-gui.sh transient EGL retry failed: $sg_retry"; }
    [[ "$sg_retry" == *"GUI_SMOKE: PASS"* && "$sg_retry" == *"EGL_RETRIES: 1"* ]] || { rm -rf "$t23_td"; fail "expected GUI_SMOKE: PASS with EGL_RETRIES: 1, got: $sg_retry"; }

    : > "$t23_td/gui.log"
    rm -f "$t23_td/gui.cnt"
    if T23_MODE=persistent T23_GUI_LOG="$t23_td/gui.log" T23_GUI_COUNT="$t23_td/gui.cnt" WAYLAND_DISPLAY="mock-wayland" SYSPILOT_GUI_SMOKE_EGL_RETRIES=1 SYSPILOT_GUI_SMOKE_BACKOFF_SECS=0 SYSPILOT_GUI_SMOKE_SURFACE_SETTLE_SECS=0 SYSPILOT_GUI_SMOKE_LOCK="$t23_td/smoke.lock" "$t23_td/dev-tools/smoke-gui.sh" --bin "$t23_td/bin/syspilot-gui-stub" -q >"$t23_td/sg_pers.out" 2>&1; then
        rm -rf "$t23_td"
        fail "smoke-gui.sh must fail when EGL [3003] persists past retries"
    fi
    grep -q "persisted after 1 EGL retry" "$t23_td/sg_pers.out" || { rm -rf "$t23_td"; fail "missing EGL retry diagnostic: $(cat "$t23_td/sg_pers.out")"; }

    : > "$t23_td/gui.log"
    rm -f "$t23_td/gui.cnt"
    if T23_MODE=other_err T23_GUI_LOG="$t23_td/gui.log" T23_GUI_COUNT="$t23_td/gui.cnt" WAYLAND_DISPLAY="mock-wayland" SYSPILOT_GUI_SMOKE_EGL_RETRIES=2 SYSPILOT_GUI_SMOKE_BACKOFF_SECS=0 SYSPILOT_GUI_SMOKE_SURFACE_SETTLE_SECS=0 SYSPILOT_GUI_SMOKE_LOCK="$t23_td/smoke.lock" "$t23_td/dev-tools/smoke-gui.sh" --bin "$t23_td/bin/syspilot-gui-stub" -q >"$t23_td/sg_other.out" 2>&1; then
        rm -rf "$t23_td"
        fail "smoke-gui.sh must fail on non-EGL error"
    fi
    [[ "$(cat "$t23_td/gui.cnt")" == "1" ]] || { rm -rf "$t23_td"; fail "smoke-gui.sh must NOT retry non-EGL errors (count=$(cat "$t23_td/gui.cnt"))"; }
fi
rm -rf "$t23_td"
pass_step

# -----------------------------------------------------------------------------
# Test 24: syspilot-core multi-stage shim, --mutants-only, & udev 60- notice
# -----------------------------------------------------------------------------
current_test="verify_rust_core_shim_mutants_only_and_udev_notice"
t24_td=$(mktemp -d "/tmp/syspilot-test-t24.XXXXXX")
mkdir -p "$t24_td/bin" "$t24_td/dev-tools" "$t24_td/crates/syspilot-core/src" "$t24_td/target/debug" "$t24_td/vt" "$t24_td/udev"
printf '[workspace]\n' > "$t24_td/Cargo.toml"
printf 'pub fn core_stub() -> bool { true }\n' > "$t24_td/crates/syspilot-core/src/peripheral_power.rs"
printf '#!/usr/bin/env bash\necho "LINT_UNIVERSALISM: PASS"\n' > "$t24_td/dev-tools/lint-universalism.sh"
printf '#!/usr/bin/env bash\necho "FOOTPRINT: PASS | PRIVATE_DIRTY: 0KB | PSS: 0KB | THREADS: 4 | FDS: 12"\n' > "$t24_td/dev-tools/bench-footprint.sh"
cp "$project_root/dev-tools/verify-rust.sh" "$t24_td/dev-tools/verify-rust.sh"
chmod +x "$t24_td/dev-tools/lint-universalism.sh" "$t24_td/dev-tools/bench-footprint.sh" "$t24_td/dev-tools/verify-rust.sh"

cat > "$t24_td/bin/cargo" <<EOF
#!/usr/bin/env bash
echo "CARGO:\$*" >> "$t24_td/calls.log"
if [[ "\$1" == "test" ]]; then
    if [[ " \$* " == *" --list"* ]]; then
        if [[ " \$* " == *"peripheral_power::tests::"* ]]; then
            echo "peripheral_power::tests::test_stub: test"
        fi
        exit 0
    fi
    if [[ " \$* " == *"-- peripheral_power::tests::"* ]]; then
        if [[ "\${STUB_STAGE0_FAIL:-0}" == "1" ]]; then
            exit 101
        fi
    elif [[ " \$* " == *" --skip peripheral_power::tests::"* ]]; then
        if [[ "\${STUB_STAGE1_FAIL:-0}" == "1" ]]; then
            exit 101
        fi
    fi
    exit 0
elif [[ "\$1" == "mutants" && " \$* " == *" --list "* ]]; then
    echo "crates/syspilot-core/src/peripheral_power.rs:1: pub fn core_stub() -> bool"
fi
exit 0
EOF
cat > "$t24_td/bin/cargo-mutants" <<EOF
#!/usr/bin/env bash
echo "MUTANTS_BIN:\$*" >> "$t24_td/calls.log"
[[ "\$1" == "mutants" ]] || exit 2
"\$CARGO" test --no-run --verbose --package=syspilot-core@2.1.22 --lib || exit \$?
"\$CARGO" test --verbose --package=syspilot-core@2.1.22 --lib || exit \$?
echo "1 mutants tested in 1s: 1 caught"
exit 0
EOF
chmod +x "$t24_td/bin/cargo" "$t24_td/bin/cargo-mutants"
(
    cd "$t24_td"
    git init -q
    git config user.email "test@localhost"
    git config user.name "Test"
    git add .
    git commit -q -m "init"
)
printf 'pub fn core_stub() -> bool { false }\n' > "$t24_td/crates/syspilot-core/src/peripheral_power.rs"

# 24a. --mutants-only fail-closed guards
if PATH="$t24_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$t24_td" "$t24_td/dev-tools/verify-rust.sh" --mutants-only -q >/dev/null 2>&1; then
    rm -rf "$t24_td"
    fail "--mutants-only without --mutants* must fail closed"
fi
if PATH="$t24_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$t24_td" "$t24_td/dev-tools/verify-rust.sh" --mutants-only --mutants-diff --cov-diff -q >/dev/null 2>&1; then
    rm -rf "$t24_td"
    fail "--mutants-only combined with --cov-diff must fail closed"
fi

# 24b. --mutants-only + --mutants-diff + --mutants-filter skips prechecks and runs 2-stage core shim
: > "$t24_td/calls.log"
t24_pass=$(SYSPILOT_MUTANTS_TMPDIR="$t24_td/vt" PATH="$t24_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$t24_td" SYSPILOT_CARGO_MUTANTS_BIN="$t24_td/bin/cargo-mutants" "$t24_td/dev-tools/verify-rust.sh" --mutants-only --mutants-diff --mutants-filter 'core_stub' -q 2>&1) || { rm -rf "$t24_td"; fail "verify-rust.sh --mutants-only --mutants-diff --mutants-filter failed: $t24_pass"; }
[[ "$t24_pass" == *"PRECHECKS: SKIPPED"* && "$t24_pass" == *"MUTANTS: PASS"* ]] || { rm -rf "$t24_td"; fail "unexpected --mutants-only output: $t24_pass"; }
if grep -qE "^CARGO:(fmt|clippy)" "$t24_td/calls.log"; then
    rm -rf "$t24_td"
    fail "--mutants-only must skip cargo fmt and clippy"
fi
grep -q -- "-- peripheral_power::tests::" "$t24_td/calls.log" || { rm -rf "$t24_td"; fail "syspilot-core Stage 0 peripheral_power::tests:: missing"; }
grep -q -- "--skip peripheral_power::tests::$" "$t24_td/calls.log" || { rm -rf "$t24_td"; fail "syspilot-core Stage 1 --skip peripheral_power::tests:: missing"; }
if grep -q -- "test_firmware_cache_probe_and_triage_bypass" "$t24_td/calls.log"; then
    rm -rf "$t24_td"
    fail "legacy core_slow_tests split must not run"
fi

# 24c. Stage 0 failure short-circuits Stage 1
: > "$t24_td/calls.log"
if SYSPILOT_MUTANTS_TMPDIR="$t24_td/vt" PATH="$t24_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$t24_td" SYSPILOT_CARGO_MUTANTS_BIN="$t24_td/bin/cargo-mutants" STUB_STAGE0_FAIL=1 "$t24_td/dev-tools/verify-rust.sh" --mutants-only --mutants-diff --mutants-filter 'core_stub' -q >"$t24_td/s0.out" 2>&1; then
    rm -rf "$t24_td"
    fail "Stage 0 fail should propagate failure"
fi
if grep -q -- "--skip peripheral_power::tests::" "$t24_td/calls.log"; then
    rm -rf "$t24_td"
    fail "Stage 1 must not run when Stage 0 fails"
fi

# 24d. 1-stage fallback when SYSPILOT_CORE_STAGE0_FILTER="" (single cargo test call, no core_slow_tests split)
: > "$t24_td/calls.log"
t24_1stage=$(SYSPILOT_CORE_STAGE0_FILTER="" SYSPILOT_MUTANTS_TMPDIR="$t24_td/vt" PATH="$t24_td/bin:$PATH" SYSPILOT_PROJECT_ROOT="$t24_td" SYSPILOT_CARGO_MUTANTS_BIN="$t24_td/bin/cargo-mutants" "$t24_td/dev-tools/verify-rust.sh" --mutants-only --mutants-diff --mutants-filter 'core_stub' -q 2>&1) || { rm -rf "$t24_td"; fail "1-stage fallback failed: $t24_1stage"; }
if grep -qE -- "--skip |test_firmware_cache_probe_and_triage_bypass" "$t24_td/calls.log"; then
    rm -rf "$t24_td"
    fail "1-stage fallback must run single cargo test without --skip slow tests"
fi

# 24e. build-and-install.sh legacy 60-razer-hyperspeed-uaccess.rules migration notice
mkdir -p "$t24_td/repo/dev-tools" "$t24_td/repo/bin" "$t24_td/home/.local/bin" "$t24_td/config" "$t24_td/state"
cp "$project_root/dev-tools/build-and-install.sh" "$t24_td/repo/dev-tools/build-and-install.sh"
chmod +x "$t24_td/repo/dev-tools/build-and-install.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$t24_td/repo/bin/syspilot"
chmod +x "$t24_td/repo/bin/syspilot"
cat > "$t24_td/bin/cargo" <<'EOF'
#!/usr/bin/env bash
if [[ "${1:-}" == "build" ]]; then
    mkdir -p target/release
    for b in syspilot syspilot-tray syspilot-gui; do
        printf '#!/usr/bin/env bash\nexit 0\n' > "target/release/$b"
        chmod +x "target/release/$b"
    done
fi
exit 0
EOF
cat > "$t24_td/bin/systemctl" <<'EOF'
#!/usr/bin/env bash
exit 1
EOF
chmod +x "$t24_td/bin/cargo" "$t24_td/bin/systemctl"
udev_clean_err=$(PATH="$t24_td/bin:$PATH" HOME="$t24_td/home" XDG_BIN_HOME="$t24_td/home/.local/bin" XDG_CONFIG_HOME="$t24_td/config" XDG_STATE_HOME="$t24_td/state" SYSPILOT_UDEV_RULES_DIR="$t24_td/udev" "$t24_td/repo/dev-tools/build-and-install.sh" --release-only 2>&1 >/dev/null) || { rm -rf "$t24_td"; fail "build-and-install clean udev failed"; }
[[ "$udev_clean_err" != *"60-razer-hyperspeed-uaccess.rules"* ]] || { rm -rf "$t24_td"; fail "unexpected 60- udev notice when absent"; }
touch "$t24_td/udev/60-razer-hyperspeed-uaccess.rules"
udev_warn_err=$(PATH="$t24_td/bin:$PATH" HOME="$t24_td/home" XDG_BIN_HOME="$t24_td/home/.local/bin" XDG_CONFIG_HOME="$t24_td/config" XDG_STATE_HOME="$t24_td/state" SYSPILOT_UDEV_RULES_DIR="$t24_td/udev" "$t24_td/repo/dev-tools/build-and-install.sh" --release-only 2>&1 >/dev/null) || { rm -rf "$t24_td"; fail "build-and-install legacy udev failed"; }
[[ "$udev_warn_err" == *"legacy $t24_td/udev/60-razer-hyperspeed-uaccess.rules detected"* ]] || { rm -rf "$t24_td"; fail "missing legacy 60- udev migration notice: $udev_warn_err"; }

rm -rf "$t24_td"
pass_step

# -----------------------------------------------------------------------------
# Test 25: CARGO_TARGET_DIR / SYSPILOT_PROJECT_ROOT isolation & shellcheck -S warning
# -----------------------------------------------------------------------------
current_test="env_isolation_and_shellcheck_consistency"
if [[ "${SYSPILOT_TEST_CLI_INNER:-0}" != "1" ]]; then
    ext_td=$(mktemp -d "/tmp/syspilot-test-extenv.XXXXXX")
    mkdir -p "$ext_td/ext-target/debug" "$ext_td/ext-ws/crates/bad_mod/src" "$ext_td/clean-ws/crates/ok_mod/src"
    printf '/tmp/foreign-canonical-workspace\n' > "$ext_td/ext-target/.syspilot-target-workspace"
    printf 'foreign-cli-bin\n' > "$ext_td/ext-target/debug/syspilot"
    printf 'foreign-tray-bin\n' > "$ext_td/ext-target/debug/syspilot-tray"
    printf 'foreign-gui-bin\n' > "$ext_td/ext-target/debug/syspilot-gui"
    cli_inode=$(stat -c '%i' "$ext_td/ext-target/debug/syspilot")
    tray_inode=$(stat -c '%i' "$ext_td/ext-target/debug/syspilot-tray")
    gui_inode=$(stat -c '%i' "$ext_td/ext-target/debug/syspilot-gui")

    inner_out=$(SYSPILOT_TEST_CLI_INNER=1 SYSPILOT_CLI_BIN="$CLI" CARGO_TARGET_DIR="$ext_td/ext-target" SYSPILOT_PROJECT_ROOT="$ext_td/ext-ws" "$project_root/dev-tools/test-cli.sh" -q 2>&1) || {
        rm -rf "$ext_td"
        fail "inner test-cli.sh under external CARGO_TARGET_DIR/SYSPILOT_PROJECT_ROOT failed: $inner_out"
    }
    [[ "$inner_out" == *"CLI_VERIFY: PASS"* ]] || { rm -rf "$ext_td"; fail "inner test-cli.sh missing CLI_VERIFY: PASS: $inner_out"; }
    [[ "$(cat "$ext_td/ext-target/.syspilot-target-workspace" 2>/dev/null || true)" == "/tmp/foreign-canonical-workspace" ]] || {
        rm -rf "$ext_td"
        fail "test-cli.sh overwrote external .syspilot-target-workspace"
    }
    [[ -f "$ext_td/ext-target/debug/syspilot" && -f "$ext_td/ext-target/debug/syspilot-tray" && -f "$ext_td/ext-target/debug/syspilot-gui" ]] || {
        rm -rf "$ext_td"
        fail "test-cli.sh deleted external target/debug/syspilot* binaries"
    }
    [[ "$(stat -c '%i' "$ext_td/ext-target/debug/syspilot")" == "$cli_inode" \
        && "$(stat -c '%i' "$ext_td/ext-target/debug/syspilot-tray")" == "$tray_inode" \
        && "$(stat -c '%i' "$ext_td/ext-target/debug/syspilot-gui")" == "$gui_inode" ]] || {
        rm -rf "$ext_td"
        fail "test-cli.sh modified external target/debug/syspilot* binaries"
    }

    # Verify lint-universalism.sh honors SYSPILOT_PROJECT_ROOT
    mkdir -p "$ext_td/clean-ws/crates/syspilot-core/src" "$ext_td/clean-ws/crates/syspilot-tray/src" "$ext_td/clean-ws/crates/syspilot-gui/src"
    printf 'pub fn leak() -> std::path::PathBuf { std::path::PathBuf::from("/etc/passwd") }\n' > "$ext_td/ext-ws/crates/bad_mod/src/lib.rs"
    printf 'pub struct SummaryChecks {}\n' > "$ext_td/clean-ws/crates/syspilot-core/src/triage.rs"
    printf 'pub struct SystemSnapshot {}\n' > "$ext_td/clean-ws/crates/syspilot-core/src/models.rs"
    printf '// clean view\n' > "$ext_td/clean-ws/crates/syspilot-core/src/view.rs"
    printf 'fn main() { if unsafe { libc::getuid() == 0 } { return; } }\n' > "$ext_td/clean-ws/crates/syspilot-tray/src/main.rs"
    printf 'fn main() { if unsafe { libc::getuid() == 0 } { return; } }\n' > "$ext_td/clean-ws/crates/syspilot-gui/src/main.rs"
    printf 'pub fn clean() -> u8 { 1 }\n' > "$ext_td/clean-ws/crates/ok_mod/src/lib.rs"
    git -C "$ext_td/clean-ws" init -q 2>/dev/null || true
    if SYSPILOT_PROJECT_ROOT="$ext_td/ext-ws" "$project_root/dev-tools/lint-universalism.sh" -q >/dev/null 2>&1; then
        rm -rf "$ext_td"
        fail "lint-universalism.sh ignored SYSPILOT_PROJECT_ROOT on violation fixture"
    fi
    lint_clean_out=$(SYSPILOT_PROJECT_ROOT="$ext_td/clean-ws" "$project_root/dev-tools/lint-universalism.sh" -q 2>&1) || {
        rm -rf "$ext_td"
        fail "lint-universalism.sh failed on clean SYSPILOT_PROJECT_ROOT: $lint_clean_out"
    }
    [[ "$lint_clean_out" == *"LINT_UNIVERSALISM: PASS"* ]] || { rm -rf "$ext_td"; fail "unexpected lint-universalism.sh output: $lint_clean_out"; }

    # Verify shellcheck -s bash -S warning passes trap cleanup without SC2329 suppression
    if command -v shellcheck >/dev/null 2>&1; then
        cat > "$ext_td/trap_cleanup.sh" <<'EOF'
#!/usr/bin/env bash
set -Eeuo pipefail
cleanup() {
    rm -f /tmp/nonexistent_probe
}
trap cleanup EXIT
exit 0
EOF
        shellcheck -s bash -S warning "$ext_td/trap_cleanup.sh" >/dev/null 2>&1 || {
            rm -rf "$ext_td"
            fail "shellcheck -s bash -S warning unexpectedly failed on trap cleanup without SC2329 suppression"
        }
    fi
    rm -rf "$ext_td"
fi
pass_step

# -----------------------------------------------------------------------------
# Final Reporting
# -----------------------------------------------------------------------------
if (( quiet )); then
    echo "CLI_VERIFY: PASS | TESTS: ${tests_passed}/${total_tests} | SHELLCHECK: ${shellcheck_status} | METADATA: AUDITED | TARGET: syspilot-cli"
else
    printf '\n✔ All %d CLI & packaging tests passed successfully (Shellcheck: %s).\n' "$tests_passed" "$shellcheck_status"
fi
exit 0
