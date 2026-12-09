#!/bin/bash
# Install this checkout or an already-built app as this user's Plait.
# Everything installs into locations the user owns, so updates
# need no administrator access. The one exception is a one-time removal of an
# earlier system-wide (package) installation.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"

app='/Applications/Plait.app'
host_base="$HOME/Library/Application Support/Plait/Host"
agent="$HOME/Library/LaunchAgents/dev.plait.host.plist"
legacy_agent='/Library/LaunchAgents/dev.plait.host.plist'
legacy_host='/Library/Application Support/Plait/Host'
label='dev.plait.host'
bundle_id='dev.plait.desktop'
store="$HOME/.local/share/plait"
uid=$(/usr/bin/id -u)

usage() {
    printf '%s\n' \
        'Usage: update-installed-macos.sh [--app /path/to/Plait.app | --no-build]' \
        '                                 [--stage-host | --activate-host]' \
        '' \
        'Builds Plait from this checkout, including uncommitted changes, and installs' \
        "it as $app with its host in your Library folder. The host is unpacked only" \
        'when its content changed. A new host replaces the running one only while no' \
        'run is active; otherwise it is staged and the script says how to finish.' \
        '' \
        '  --no-build       install the app already built in dist/' \
        '  --app PATH       install a prebuilt app; no source checkout or build tools needed' \
        '  --stage-host     install a new host but leave the running host alone' \
        '  --activate-host  only switch the running host to the installed build'
}

fail() { printf 'Plait update: %s\n' "$*" >&2; exit 1; }
field() { /usr/bin/plutil -extract "$1" raw -o - "$2"; }

# Mirrors the runtime store's recovery query: runs a host restart would interrupt.
# Query-only, not -readonly: a read-only open of a WAL store fails while no host
# is running, because SQLite cannot create the shared-memory file.
active_runs() {
    [[ -f "$store/host.sqlite" ]] || { echo 0; return; }
    /usr/bin/sqlite3 -cmd 'PRAGMA query_only=1' "$store/host.sqlite" \
        "SELECT count(*) FROM threads WHERE json_extract(snapshot,'\$.status') IN ('running','awaiting_approval')"
}

agent_loaded() { /bin/launchctl print "gui/$uid/$label" >/dev/null 2>&1; }

active_program() {
    /bin/launchctl print "gui/$uid/$label" 2>/dev/null | /usr/bin/awk -F' = ' '/^\tprogram = /{print $2; exit}'
}

stop_agent() {
    agent_loaded || return 0
    /bin/launchctl bootout "gui/$uid/$label" || true
    for _ in $(seq 50); do
        agent_loaded || return 0
        /bin/sleep 0.2
    done
    fail 'The running host did not stop.'
}

require_idle() {
    local runs
    # Called from conditions, where errexit is off: check the query explicitly.
    runs=$(active_runs) || fail 'Could not read active runs from the host store.'
    [[ $runs =~ ^[0-9]+$ ]] || fail "Unexpected active-run count: $runs"
    [[ $runs == 0 ]] && return 0
    printf '%s run(s) are in progress or awaiting approval. %s\n' "$runs" "$1"
    return 1
}

# Any process named plait or Plait is a client, wherever it was built, except
# the packaged command, which always runs from a .../bin/plait path.
client_running() {
    /bin/ps -axww -o comm= | /usr/bin/awk '
        { sub(/[[:space:]]+$/, "") }
        $0 ~ /(^|\/)[Pp]lait$/ && $0 !~ /\/bin\/plait$/ { found = 1 }
        END { exit !found }
    '
}

quit_client() {
    client_running || return 1
    # Quitting saves drafts and never stops host work.
    /usr/bin/osascript -e "tell application id \"$bundle_id\" to quit" >/dev/null 2>&1 || true
    for _ in $(seq 75); do
        client_running || return 0
        /bin/sleep 0.2
    done
    fail 'Another Plait client is still running. Quit it and try again.'
}

# Earlier previews installed system-wide with Installer packages. Remove those
# program files once; threads, drafts and credentials are not touched.
migrate_legacy() {
    local owner=''
    [[ -e $app ]] && owner=$(/usr/bin/stat -f %Su "$app")
    [[ -e $legacy_agent || -e $legacy_host || ( -n $owner && $owner != "$USER" ) ]] || return 0
    require_idle 'Finish or Stop them before the one-time move to a per-user install.' || exit 1
    printf 'Moving Plait from the system-wide install to your user folders (one time).\n'
    printf 'Administrator access is needed once to remove the old program files.\n'
    /usr/bin/sudo -v
    stop_agent
    /usr/bin/sudo /bin/rm -f "$legacy_agent"
    /usr/bin/sudo /bin/rm -rf "$legacy_host"
    if [[ -n $owner && $owner != "$USER" ]]; then
        /usr/bin/sudo /bin/rm -rf "$app"
    fi
    local receipt
    for receipt in $(/usr/sbin/pkgutil --pkgs | /usr/bin/grep -E '^dev\.plait\.(client|host\.release\.)' || true); do
        /usr/bin/sudo /usr/sbin/pkgutil --forget "$receipt" >/dev/null
    done
}

install_app() {
    local source=$1 directory staging bundle old status=0
    /usr/bin/codesign --verify --deep --strict "$source" || fail "$source failed its signature check."
    directory=$(/usr/bin/dirname "$app") || return
    # A unique sibling keeps every move on this volume. Plait.app.previous and
    # Plait.app.next may be the person's own, so this never touches them.
    staging=$(/usr/bin/mktemp -d "$directory/.plait-install.XXXXXXXX") || return
    bundle="$staging/${app##*/}"
    old="$staging/old"
    /usr/bin/ditto "$source" "$bundle" || status=$?
    if [[ $status != 0 ]]; then
        /bin/rm -rf "$staging" || true
        return "$status"
    fi
    if [[ -e $app || -L $app ]]; then
        /bin/mv "$app" "$old" || status=$?
        if [[ $status != 0 ]]; then
            /bin/rm -rf "$staging" || true
            return "$status"
        fi
    fi
    /bin/mv "$bundle" "$app" || status=$?
    if [[ $status != 0 ]]; then
        # Put the old app back. If that fails too, keep staging: it holds it.
        if [[ ! -e $old && ! -L $old ]] || /bin/mv "$old" "$app"; then
            /bin/rm -rf "$staging" || true
        else
            printf 'Your previous Plait app is in %s\n' "$old" >&2
        fi
        return "$status"
    fi
    # The swap is committed; failing cleanup must not report the update as failed.
    /bin/rm -rf "$staging" || true
}

# Releases are immutable and content-addressed: a running host keeps its files.
install_host() {
    local metadata="$app/Contents/Resources/host.json" build_id staging release
    build_id=$(field build_id "$metadata")
    [[ $build_id =~ ^[0-9]+\.[0-9]+\.[0-9]+-[0-9a-f]{20}$ ]] || fail 'Invalid host build identity.'
    release="$host_base/releases/$build_id"
    /bin/mkdir -p "$host_base/releases"
    if [[ -e $release ]]; then
        printf 'Host %s is already installed; its content did not change.\n' "$build_id"
    else
        printf 'Installing host %s…\n' "$build_id"
        staging=$(/usr/bin/mktemp -d "$host_base/releases/.staging.XXXXXX")
        /usr/bin/tar -xzf "$app/Contents/Resources/Host.tar.gz" -C "$staging"
        [[ $(field build_id "$staging/$build_id/component.json") == "$build_id" ]] || fail 'Host archive does not match its build identity.'
        /bin/mv "$staging/$build_id" "$release"
        # Read-only after the move: renaming a directory needs write access to it.
        /bin/chmod -R a-w "$release"
        /bin/rmdir "$staging"
    fi
    /bin/cp "$metadata" "$host_base/installed.json.next"
    /bin/mv "$host_base/installed.json.next" "$host_base/installed.json"
}

# Resolve symlinks along a path even when trailing components do not exist.
resolve_path() {
    local path=$1 depth=${2:-0} resolved='' part target candidate
    local -a parts=()
    [[ $path == /* ]] || path="$PWD/$path"
    IFS='/' read -r -a parts <<< "$path"
    for part in "${parts[@]+"${parts[@]}"}"; do
        case "$part" in
            ''|'.') continue ;;
            '..')
                resolved=${resolved%/*}
                continue
                ;;
        esac
        candidate="$resolved/$part"
        if [[ -L $candidate && $depth -lt 40 ]]; then
            target=$(/usr/bin/readlink "$candidate") || { resolved=$candidate; continue; }
            [[ $target == /* ]] || target="${resolved:-/}/$target"
            resolved=$(resolve_path "$target" $((depth + 1)))
            if [[ $resolved == / ]]; then resolved=''; fi
        elif [[ -d $candidate ]]; then
            resolved=$(cd -- "$candidate" 2>/dev/null && pwd -P) || resolved=$candidate
            if [[ $resolved == / ]]; then resolved=''; fi
        else
            resolved=$candidate
        fi
    done
    printf '%s\n' "${resolved:-/}"
}

# If ~/.local/bin/plait is a symlink whose resolved target lies inside
# $host_base/releases, print the resolved release directory; otherwise empty.
# Prints "unknown" when the link cannot be inspected or reaches a release
# indirectly: then any release could be on its path, so nothing is pruned.
cli_linked_release() {
    local link="$HOME/.local/bin/plait" real_releases real_cli rel text
    if [[ ( -e $HOME/.local && ! -x $HOME/.local ) || ( -e $HOME/.local/bin && ! -x $HOME/.local/bin ) ]]; then
        printf 'unknown\n'
        return 0
    fi
    [[ -L $link ]] || return 0
    text=$(/usr/bin/readlink "$link") || { printf 'unknown\n'; return 0; }
    # A relative link could pass through any directory.
    [[ $text == /* ]] || { printf 'unknown\n'; return 0; }
    real_releases=$(resolve_path "$host_base/releases")
    case "$text" in
        "$host_base/releases/"*)
            # Only the exact text <releases>/<id>/bin/plait is a direct link.
            rel=${text#"$host_base/releases/"}
            if [[ $rel =~ ^[^/]+/bin/plait$ && ${rel%%/*} != . && ${rel%%/*} != .. ]]; then
                printf '%s\n' "$real_releases/${rel%%/*}"
            else
                printf 'unknown\n'
            fi
            return 0
            ;;
    esac
    # Elsewhere, it matters only if it reaches the releases another way.
    real_cli=$(resolve_path "$link")
    case "$real_cli" in
        "$real_releases/"*) printf 'unknown\n' ;;
    esac
}

# If the person linked ~/.local/bin/plait to a Plait host release, follow the
# newly activated release before older releases are pruned. Never create it here.
refresh_cli_link() {
    local build_id=$1 link="$HOME/.local/bin/plait" target real_target real_cli staged linked_release
    linked_release=$(cli_linked_release)
    [[ -n $linked_release ]] || return 0
    [[ -L $link ]] || return 0
    target="$host_base/releases/$build_id/bin/plait"
    if [[ -f $target && -x $target && ! -L $target ]]; then
        real_cli=$(resolve_path "$link")
        real_target=$(resolve_path "$target")
        # Only the direct path counts as current; an indirect one is rewritten.
        if [[ $(/usr/bin/readlink "$link") == "$target" ]]; then return 0; fi
        if [[ -d $link ]]; then
            if ! /bin/ln -sfn "$target" "$link" 2>/dev/null; then
                printf 'Warning: could not update %s.\n' "$link" >&2
            fi
            return 0
        fi
        if ! staged=$(/usr/bin/mktemp -d "$HOME/.local/bin/.plait-link.XXXXXXXX" 2>/dev/null); then
            printf 'Warning: could not update %s.\n' "$link" >&2
            return 0
        fi
        if /bin/ln -s "$target" "$staged/plait" 2>/dev/null && /bin/mv -f "$staged/plait" "$link" 2>/dev/null; then
            /bin/rm -rf "$staged" 2>/dev/null || true
        else
            /bin/rm -rf "$staged" 2>/dev/null || true
            printf 'Warning: could not update %s.\n' "$link" >&2
        fi
    else
        if ! /bin/rm -f "$link" 2>/dev/null; then
            printf 'Warning: could not remove stale %s link.\n' "$link" >&2
        fi
    fi
}

# Keep the installed release, the running one, and any release ~/.local/bin/plait resolves into.
prune_hosts() {
    local keep running cli_release release real_release
    keep=$(field build_id "$host_base/installed.json")
    running=$(active_program)
    cli_release=$(cli_linked_release)
    if [[ $cli_release == unknown ]]; then
        printf 'Warning: kept older host releases; could not tell which one ~/.local/bin/plait uses.\n' >&2
        return 0
    fi
    for release in "$host_base"/releases/*; do
        [[ -d $release ]] || continue
        [[ ${release##*/} == "$keep" || $running == "$release/"* ]] && continue
        if [[ -n $cli_release ]]; then
            real_release=$(resolve_path "$release")
            if [[ $real_release == "$cli_release" ]]; then continue; fi
        fi
        /bin/chmod -R u+w "$release" && /bin/rm -rf "$release"
    done
}

write_agent() {
    local program=$1 next="$agent.next"
    /bin/mkdir -p "$(dirname "$agent")"
    /bin/rm -f "$next"
    /usr/bin/plutil -create xml1 "$next"
    /usr/bin/plutil -insert Label -string "$label" "$next"
    /usr/bin/plutil -insert ProgramArguments -array "$next"
    /usr/bin/plutil -insert ProgramArguments.0 -string "$program" "$next"
    /usr/bin/plutil -insert ProgramArguments.1 -string run-user "$next"
    /usr/bin/plutil -insert RunAtLoad -bool true "$next"
    /usr/bin/plutil -insert KeepAlive -dictionary "$next"
    /usr/bin/plutil -insert KeepAlive.SuccessfulExit -bool false "$next"
    /usr/bin/plutil -insert ThrottleInterval -integer 10 "$next"
    /usr/bin/plutil -insert ProcessType -string Standard "$next"
    /usr/bin/plutil -insert EnvironmentVariables -dictionary "$next"
    /usr/bin/plutil -insert EnvironmentVariables.PATH -string /usr/bin:/bin:/usr/sbin:/sbin "$next"
    /usr/bin/plutil -lint "$next" >/dev/null
    /bin/mv "$next" "$agent"
}

activate_host() {
    [[ -f "$host_base/installed.json" ]] || fail 'No installed host was found.'
    local build_id executable
    build_id=$(field build_id "$host_base/installed.json")
    executable="$host_base/releases/$build_id/bin/plait-host"
    write_agent "$executable"
    if [[ $(active_program) == "$executable" ]]; then
        printf 'Host %s is already active.\n' "$build_id"
        refresh_cli_link "$build_id"
        prune_hosts
        return
    fi
    if agent_loaded && ! require_idle 'The new host is staged.'; then
        printf 'Finish or Stop them, then run: scripts/update-installed-macos.sh --activate-host\n'
        return
    fi
    # A run admitted between the check and shutdown is marked interrupted; it is never replayed.
    printf 'Activating host %s…\n' "$build_id"
    stop_agent
    /bin/launchctl bootstrap "gui/$uid" "$agent"
    for _ in $(seq 100); do
        if "$executable" status >/dev/null 2>&1; then
            printf 'Host %s is active.\n' "$build_id"
            refresh_cli_link "$build_id"
            prune_hosts
            return
        fi
        /bin/sleep 0.2
    done
    fail "Host did not answer after activation. Check: \"$executable\" status"
}

main() {
    local build=true prebuilt=false host_mode=activate source="$root/dist/Plait.app"
    while [[ $# -gt 0 ]]; do
        case "$1" in
            --no-build) build=false ;;
            --app)
                [[ $# -ge 2 && $2 == /* ]] || fail '--app requires an absolute bundle path.'
                source=$2; build=false; prebuilt=true; shift ;;
            --stage-host) host_mode=stage ;;
            --activate-host) activate_host; return ;;
            --help|-h) usage; return ;;
            *) usage >&2; fail "Unknown option: $1" ;;
        esac
        shift
    done
    [[ $(/usr/bin/uname -s) == Darwin && $(/usr/bin/uname -m) == arm64 ]] || fail 'This requires an Apple Silicon Mac.'
    [[ $EUID -ne 0 ]] || fail 'Run as your normal user, not with sudo.'
    local os
    os=$(/usr/bin/sw_vers -productVersion)
    [[ ${os%%.*} -ge 15 ]] || fail 'macOS 15 or later is required.'

    if "$build"; then
        PLAIT_BUILD_TIME=$(/bin/date -u '+%Y-%m-%d %H:%M UTC')
        export PLAIT_BUILD_TIME
        bash scripts/build-macos.sh
    fi
    [[ -f "$source/Contents/Resources/host.json" ]] || fail 'The app has no embedded host.'
    /usr/bin/codesign --verify --deep --strict "$source" || fail 'The app failed its signature check.'
    [[ $(field CFBundleIdentifier "$source/Contents/Info.plist") == "$bundle_id" ]] || fail 'The bundle is not Plait.'
    if "$prebuilt" && [[ $host_mode == activate ]]; then
        require_idle 'Finish or Stop them, then run the installer again.' || exit 1
    fi

    quit_client || true
    migrate_legacy
    printf 'Installing %s…\n' "$app"
    install_app "$source"
    install_host
    if [[ $host_mode == activate ]]; then
        activate_host
    else
        printf 'Host left unchanged. Activate later: scripts/update-installed-macos.sh --activate-host\n'
    fi
    /usr/bin/open "$app"
    printf 'Done. Settings → About shows the running desktop build and host protocol.\n'
}

# Sourcing defines the steps without running them, for isolated checks.
if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
    main "$@"
fi
