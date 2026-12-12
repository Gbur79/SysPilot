#!/usr/bin/env bash
set -Eeuo pipefail
IFS=$'\n\t'

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
project_root=$(cd -- "$script_dir/.." && pwd -P)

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
state_dir="${XDG_STATE_HOME:-$HOME/.local/state}/syspilot"
dest="$dest_dir/syspilot-tray"
tmp=''
tmp_gui=''
tmp_cli=''
tmp_fallback=''
tmp_faf=''
tmp_repo=''
trap '[[ -n ${tmp:-} ]] && rm -f -- "$tmp"; [[ -n ${tmp_gui:-} ]] && rm -f -- "$tmp_gui"; [[ -n ${tmp_cli:-} ]] && rm -f -- "$tmp_cli"; [[ -n ${tmp_fallback:-} ]] && rm -f -- "$tmp_fallback"; [[ -n ${tmp_faf:-} ]] && rm -f -- "$tmp_faf"; [[ -n ${tmp_repo:-} ]] && rm -f -- "$tmp_repo"' EXIT

cd -- "$project_root"
if (( ! release_only )); then
    cargo clippy --locked --all-targets -- -D warnings
    cargo test --locked
fi
cargo build --release --locked -p syspilot-cli -p syspilot-tray -p syspilot-gui

install -d -m 0755 -- "$dest_dir"
lib_bin_dir="$(dirname -- "$(cd -- "$dest_dir" && pwd -P)")/lib/syspilot/bin"
install -d -m 0755 -- "$lib_bin_dir"

# 1. Install syspilot-tray
tmp=$(mktemp --tmpdir="$dest_dir" .syspilot-tray.XXXXXX)
install -m 0755 -- target/release/syspilot-tray "$tmp"
mv -fT -- "$tmp" "$dest"
tmp=''

# 2. Install syspilot-gui
tmp_gui=$(mktemp --tmpdir="$dest_dir" .syspilot-gui.XXXXXX)
install -m 0755 -- target/release/syspilot-gui "$tmp_gui"
mv -fT -- "$tmp_gui" "$dest_dir/syspilot-gui"
tmp_gui=''

# 3. Install native Rust syspilot CLI
tmp_cli=$(mktemp --tmpdir="$dest_dir" .syspilot.XXXXXX)
install -m 0755 -- target/release/syspilot "$tmp_cli"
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

sync "$dest" "$dest_dir/syspilot-gui" "$dest_dir/syspilot" "$lib_bin_dir/syspilot" 2>/dev/null || true

if command -v systemctl >/dev/null 2>&1; then
if systemctl --user is-active --quiet syspilot-tray.service 2>/dev/null; then
    systemctl --user restart syspilot-tray.service
elif systemctl --user is-enabled --quiet syspilot-tray.service 2>/dev/null; then
    if ((start_service)); then
        systemctl --user start syspilot-tray.service
        printf 'Started syspilot-tray.service\n'
    else
        printf 'Warning: syspilot-tray.service is enabled but inactive; restart skipped. Run: systemctl --user start syspilot-tray.service (or re-run with --start)\n' >&2
    fi
elif ((start_service)); then
    systemctl --user start syspilot-tray.service
    printf 'Started syspilot-tray.service\n'
fi
elif ((start_service)); then
    printf 'Error: systemctl not found; cannot satisfy --start\n' >&2
    exit 1
fi
printf 'Installed %s, %s/syspilot-gui, %s/syspilot (Rust CLI), and %s/syspilot (fallback)\n' "$dest" "$dest_dir" "$dest_dir" "$lib_bin_dir"
