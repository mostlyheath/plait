#!/usr/bin/env bash
# Exercise install_app's file operations without macOS signing or ditto.
# A fake ditto copies with cp, or fails on request, so this runs on Linux too.
set -euo pipefail

root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)
script="$root/scripts/update-installed-macos.sh"
work=$(/usr/bin/mktemp -d "${TMPDIR:-/tmp}/plait-install-app-test.XXXXXXXX")
trap '/bin/rm -rf "$work"' EXIT

fail() { printf 'not ok - %s\n' "$*" >&2; exit 1; }
pass() { printf 'ok - %s\n' "$*"; }

make_fixture() {
    fixture="$work/$1"
    applications="$fixture/Applications"
    source_bundle="$fixture/source/Plait.app"
    /bin/mkdir -p "$applications/Plait.app/Contents" \
        "$applications/Plait.app.previous/Contents" \
        "$applications/Plait.app.next/Contents" \
        "$source_bundle/Contents"
    printf 'old app\n' > "$applications/Plait.app/Contents/marker"
    printf 'old backup\n' > "$applications/Plait.app.previous/Contents/marker"
    printf 'user next\n' > "$applications/Plait.app.next/Contents/marker"
    printf 'new app\n' > "$source_bundle/Contents/marker"
}

run_install() {
    MODE="$1" APP="$applications/Plait.app" SOURCE="$source_bundle" SCRIPT="$script" \
        /bin/bash --noprofile --norc <<'CHILD'
set -euo pipefail
source "$SCRIPT"
app=$APP
/usr/bin/codesign() { return 0; }
/usr/bin/ditto() {
    if [[ $MODE == copy-fails ]]; then
        return 42
    fi
    /bin/mkdir -p "$2"
    /bin/cp -R "$1/." "$2"
}
if [[ $MODE == swap-fails ]]; then
    /bin/mv() {
        if [[ $2 == "$app" && $1 == */.plait-install.*/"${app##*/}" ]]; then
            return 75
        fi
        command /bin/mv "$@"
    }
fi
install_app "$SOURCE"
CHILD
}

assert_marker() {
    local path=$1 expected=$2 actual
    [[ -f $path ]] || fail "$path is missing"
    actual=$(<"$path")
    [[ $actual == "$expected" ]] || fail "$path contains '$actual', expected '$expected'"
}

assert_no_staging() {
    local paths=("$applications"/.plait-install.*)
    [[ ! -e ${paths[0]} ]] || fail "staging was left behind: ${paths[0]}"
}

test_failed_copy_preserves_existing_bundles() {
    make_fixture "failed copy"
    local status=0
    run_install copy-fails || status=$?
    [[ $status == 42 ]] || fail "copy failure returned $status, expected 42"
    assert_marker "$applications/Plait.app/Contents/marker" 'old app'
    assert_marker "$applications/Plait.app.previous/Contents/marker" 'old backup'
    assert_marker "$applications/Plait.app.next/Contents/marker" 'user next'
    assert_no_staging
    pass 'a failed copy keeps the app, an existing backup, and a user .next'
}

test_failed_swap_restores_existing_bundles() {
    make_fixture "failed swap"
    local status=0
    run_install swap-fails || status=$?
    [[ $status == 75 ]] || fail "swap failure returned $status, expected 75"
    assert_marker "$applications/Plait.app/Contents/marker" 'old app'
    assert_marker "$applications/Plait.app.previous/Contents/marker" 'old backup'
    assert_marker "$applications/Plait.app.next/Contents/marker" 'user next'
    assert_no_staging
    pass 'a failed swap puts the app and original backup back'
}

test_successful_copy_replaces_app_and_backup() {
    make_fixture "successful copy"
    local status=0
    run_install copy-succeeds || status=$?
    [[ $status == 0 ]] || fail "successful copy returned $status"
    assert_marker "$applications/Plait.app/Contents/marker" 'new app'
    assert_marker "$applications/Plait.app.next/Contents/marker" 'user next'
    assert_marker "$applications/Plait.app.previous/Contents/marker" 'old backup'
    assert_no_staging
    pass 'a successful copy installs the new app and keeps backups the person made'
}

test_refresh_cli_link_follows_only_managed_symlinks() {
    local home="$work/cli-home"
    local host_base="$home/Library/Application Support/Plait/Host"
    local old_id='0.1.0-0000000000000000000a'
    local new_id='0.1.0-0000000000000000000b'
    local no_cli_id='0.1.0-0000000000000000000c'
    /bin/mkdir -p \
        "$host_base/releases/$old_id/bin" \
        "$host_base/releases/$new_id/bin" \
        "$host_base/releases/$no_cli_id/bin" \
        "$home/.local/bin"
    printf '#!/bin/sh\n' > "$host_base/releases/$old_id/bin/plait"
    printf '#!/bin/sh\n' > "$host_base/releases/$new_id/bin/plait"
    /bin/chmod 0755 "$host_base/releases/$old_id/bin/plait" "$host_base/releases/$new_id/bin/plait"

    HOME="$home" HOST_BASE="$host_base" SCRIPT="$script" OLD_ID="$old_id" NEW_ID="$new_id" NO_CLI_ID="$no_cli_id" \
        /bin/bash --noprofile --norc <<'CHILD'
set -euo pipefail
source "$SCRIPT"
host_base=$HOST_BASE

# Absent link is never created.
refresh_cli_link "$NEW_ID"
[[ ! -e "$HOME/.local/bin/plait" && ! -L "$HOME/.local/bin/plait" ]]

# Managed symlink follows the newly activated release.
/bin/ln -s "$host_base/releases/$OLD_ID/bin/plait" "$HOME/.local/bin/plait"
refresh_cli_link "$NEW_ID"
[[ $(/usr/bin/readlink "$HOME/.local/bin/plait") == "$host_base/releases/$NEW_ID/bin/plait" ]]

# Release without bin/plait removes a managed symlink.
refresh_cli_link "$NO_CLI_ID"
[[ ! -e "$HOME/.local/bin/plait" && ! -L "$HOME/.local/bin/plait" ]]

# Foreign symlink and regular file are untouched.
/bin/ln -s /usr/local/bin/custom-plait "$HOME/.local/bin/plait"
refresh_cli_link "$NEW_ID"
[[ $(/usr/bin/readlink "$HOME/.local/bin/plait") == /usr/local/bin/custom-plait ]]

/bin/rm -f "$HOME/.local/bin/plait"
printf 'custom\n' > "$HOME/.local/bin/plait"
refresh_cli_link "$NEW_ID"
[[ ! -L "$HOME/.local/bin/plait" && $(<"$HOME/.local/bin/plait") == custom ]]
CHILD
    pass 'macOS host activation updates ~/.local/bin/plait only when it already links into Plait releases'
}

test_failed_copy_preserves_existing_bundles
test_failed_swap_restores_existing_bundles
test_successful_copy_replaces_app_and_backup
test_refresh_cli_link_follows_only_managed_symlinks
