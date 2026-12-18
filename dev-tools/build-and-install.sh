#!/usr/bin/env bash
set -Eeuo pipefail
IFS=$'\n\t'

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
project_root="${SYSPILOT_PROJECT_ROOT:-$(cd -- "$script_dir/.." && pwd -P)}"

start_service=0
release_only=0
while (($# > 0)); do
    case "$1" in
        --start)
            start_service=1
            shift
            ;;
        --release-only)
            release_only=1
            shift
            ;;
        -h|--help)
            printf 'Usage: %s [--start] [--release-only]\n' "${0##*/}"
            exit 0
            ;;
        *)
            printf 'Unknown option: %s\n' "$1" >&2
            printf 'Usage: %s [--start] [--release-only]\n' "${0##*/}" >&2
            exit 2
            ;;
    esac
done

dest_dir="${XDG_BIN_HOME:-$HOME/.local/bin}"
config_dir="${XDG_CONFIG_HOME:-$HOME/.config}"
state_dir="${XDG_STATE_HOME:-$HOME/.local/state}/syspilot"
dest="$dest_dir/syspilot-tray"
tmp=''
tmp_gui=''
tmp_cli=''
tmp_fallback=''
tmp_faf=''
tmp_repo=''
tmp_unit=''
trap '[[ -n ${tmp:-} ]] && rm -f -- "$tmp"; [[ -n ${tmp_gui:-} ]] && rm -f -- "$tmp_gui"; [[ -n ${tmp_cli:-} ]] && rm -f -- "$tmp_cli"; [[ -n ${tmp_fallback:-} ]] && rm -f -- "$tmp_fallback"; [[ -n ${tmp_faf:-} ]] && rm -f -- "$tmp_faf"; [[ -n ${tmp_repo:-} ]] && rm -f -- "$tmp_repo"; [[ -n ${tmp_unit:-} ]] && rm -f -- "$tmp_unit"' EXIT

cd -- "$project_root"
target_base="${CARGO_TARGET_DIR:-$project_root/target}"
if [[ "$target_base" != /* ]]; then
    target_base="$project_root/$target_base"
fi
if (( ! release_only )); then
    cargo fmt --check
    cargo clippy --locked --all-targets -- -D warnings
    cargo test --locked
fi
cargo build --release --locked -p syspilot-cli -p syspilot-tray -p syspilot-gui

install -d -m 0755 -- "$dest_dir"
resolved_dest_dir=$(cd -- "$dest_dir" && pwd -P)
lib_bin_dir="$(dirname -- "$resolved_dest_dir")/lib/syspilot/bin"
install -d -m 0755 -- "$lib_bin_dir"

# 1. Install syspilot-tray
tmp=$(mktemp --tmpdir="$dest_dir" .syspilot-tray.XXXXXX)
install -m 0755 -- "$target_base/release/syspilot-tray" "$tmp"
mv -fT -- "$tmp" "$dest"
tmp=''

# 2. Install syspilot-gui
tmp_gui=$(mktemp --tmpdir="$dest_dir" .syspilot-gui.XXXXXX)
install -m 0755 -- "$target_base/release/syspilot-gui" "$tmp_gui"
mv -fT -- "$tmp_gui" "$dest_dir/syspilot-gui"
tmp_gui=''

# 3. Install native Rust syspilot CLI
tmp_cli=$(mktemp --tmpdir="$dest_dir" .syspilot.XXXXXX)
install -m 0755 -- "$target_base/release/syspilot" "$tmp_cli"
mv -fT -- "$tmp_cli" "$dest_dir/syspilot"
tmp_cli=''

# 4. Install bin/syspilot shell fallback router
tmp_fallback=$(mktemp --tmpdir="$lib_bin_dir" .syspilot-fallback.XXXXXX)
install -m 0755 -- bin/syspilot "$tmp_fallback"
mv -fT -- "$tmp_fallback" "$lib_bin_dir/syspilot"
tmp_fallback=''

# 5. Install bin/syspilot-faf-repair when present
if [[ -f bin/syspilot-faf-repair ]]; then
    tmp_faf=$(mktemp --tmpdir="$dest_dir" .syspilot-faf-repair.XXXXXX)
    install -m 0755 -- bin/syspilot-faf-repair "$tmp_faf"
    mv -fT -- "$tmp_faf" "$dest_dir/syspilot-faf-repair"
    tmp_faf=''
fi

# 6. Record canonical git source directory for --self-update and InstallOrigin
if [[ -d "$project_root/.git" ]]; then
    install -d -m 0700 -- "$state_dir"
    tmp_repo=$(mktemp --tmpdir="$state_dir" .source_repo.XXXXXX)
    printf '%s\n' "$project_root" > "$tmp_repo"
    chmod 0600 -- "$tmp_repo"
    mv -fT -- "$tmp_repo" "$state_dir/source_repo"
    tmp_repo=''
fi

# 7. Install/sync user systemd unit for source-installed binary
systemd_user_dir="$config_dir/systemd/user"
if [[ -f "$project_root/systemd/syspilot-tray.service" ]]; then
    resolved_home=$(cd -- "$HOME" 2>/dev/null && pwd -P || printf '%s' "$HOME")
    if [[ "$resolved_dest_dir" == "$resolved_home/.local/bin" ]]; then
        unit_exec='%h/.local/bin/syspilot-tray'
    else
        unit_exec="$resolved_dest_dir/syspilot-tray"
    fi
    install -d -m 0755 -- "$systemd_user_dir"
    tmp_unit=$(mktemp --tmpdir="$systemd_user_dir" .syspilot-tray.service.XXXXXX)
    SYSPILOT_UNIT_EXEC="$unit_exec" awk '/^ExecStart=/ { print "ExecStart=" ENVIRON["SYSPILOT_UNIT_EXEC"]; next } { print }' \
        "$project_root/systemd/syspilot-tray.service" > "$tmp_unit"
    chmod 0644 -- "$tmp_unit"
    mv -fT -- "$tmp_unit" "$systemd_user_dir/syspilot-tray.service"
    tmp_unit=''
fi

sync "$dest" "$dest_dir/syspilot-gui" "$dest_dir/syspilot" "$lib_bin_dir/syspilot" 2>/dev/null || true

is_tray_lock_held() {
    local lock_file=$1
    [[ -f "$lock_file" && ! -L "$lock_file" ]] || return 1
    command -v flock >/dev/null 2>&1 || return 1
    ! flock -n "$lock_file" true 2>/dev/null
}

stop_tray_lock_holders() {
    local lock_file=$1
    local real_lock comm_file comm pid fd_link target
    local -a pids=()
    real_lock=$(readlink -f -- "$lock_file" 2>/dev/null || printf '%s' "$lock_file")
    for comm_file in /proc/[0-9]*/comm; do
        [[ -r "$comm_file" ]] || continue
        IFS= read -r comm < "$comm_file" 2>/dev/null || continue
        [[ "$comm" == "syspilot-tray" ]] || continue
        pid=${comm_file#/proc/}
        pid=${pid%/comm}
        for fd_link in /proc/"$pid"/fd/*; do
            [[ -L "$fd_link" ]] || continue
            target=$(readlink -f -- "$fd_link" 2>/dev/null || true)
            if [[ "$target" == "$real_lock" ]]; then
                pids+=("$pid")
                break
            fi
        done
    done
    (( ${#pids[@]} > 0 )) || return 0
    kill -TERM "${pids[@]}" 2>/dev/null || true
    local i=0
    while (( i < 20 )) && is_tray_lock_held "$lock_file"; do
        sleep 0.1
        (( ++i ))
    done
}

tray_lock="$state_dir/.tray.lock"
if command -v systemctl >/dev/null 2>&1; then
    systemctl --user daemon-reload >/dev/null 2>&1 || true
    if systemctl --user is-active --quiet syspilot-tray.service 2>/dev/null; then
        systemctl --user restart syspilot-tray.service
    elif systemctl --user is-enabled --quiet syspilot-tray.service 2>/dev/null; then
        if ((start_service)); then
            if is_tray_lock_held "$tray_lock"; then
                stop_tray_lock_holders "$tray_lock"
            fi
            systemctl --user start syspilot-tray.service
            printf 'Started syspilot-tray.service\n'
        elif is_tray_lock_held "$tray_lock"; then
            printf 'Warning: syspilot-tray is running outside syspilot-tray.service; restart skipped. Run: syspilot --enable-autostart (or re-run with --start)\n' >&2
        else
            printf 'Warning: syspilot-tray.service is enabled but inactive; restart skipped. Run: systemctl --user start syspilot-tray.service (or re-run with --start)\n' >&2
        fi
    elif ((start_service)); then
        if is_tray_lock_held "$tray_lock"; then
            stop_tray_lock_holders "$tray_lock"
        fi
        systemctl --user start syspilot-tray.service
        printf 'Started syspilot-tray.service\n'
    elif is_tray_lock_held "$tray_lock"; then
        printf 'Warning: syspilot-tray is running outside syspilot-tray.service; restart skipped. Run: syspilot --enable-autostart\n' >&2
    fi
elif ((start_service)); then
    printf 'Error: systemctl not found; cannot satisfy --start\n' >&2
    exit 1
fi
udev_rules_dir="${SYSPILOT_UDEV_RULES_DIR:-/etc/udev/rules.d}"
if [[ -e "$udev_rules_dir/60-razer-hyperspeed-uaccess.rules" ]]; then
    printf 'Notice: legacy %s/60-razer-hyperspeed-uaccess.rules detected; migrate to 65-razer-hyperspeed-uaccess.rules:\n  sudo rm -f %s/60-razer-hyperspeed-uaccess.rules && sudo install -Dm644 packaging/65-razer-hyperspeed-uaccess.rules %s/65-razer-hyperspeed-uaccess.rules && sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=hidraw\n' \
        "$udev_rules_dir" "$udev_rules_dir" "$udev_rules_dir" >&2
fi
printf 'Installed %s, %s/syspilot-gui, %s/syspilot (Rust CLI), and %s/syspilot (fallback)\n' "$dest" "$dest_dir" "$dest_dir" "$lib_bin_dir"
