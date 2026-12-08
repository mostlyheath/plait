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

test_failed_copy_preserves_existing_bundles
test_failed_swap_restores_existing_bundles
test_successful_copy_replaces_app_and_backup
