#!/usr/bin/env python3
"""Decide what a CI run does.

A change is tested on its pull request and again when it reaches main. A
merge releases nothing: a person starts a release by hand. `pull-request
<base>` says whether the request needs the tests at all; `merged <before>`
requests tests for every push to main. `main` plans the next preview when
main holds unreleased code that ships. `main --final` plans the plain Cargo
version, including when the last preview already contains the shipping code.

Prints `key=value` lines for `$GITHUB_OUTPUT`.
"""
import fnmatch
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# Prose changes nothing a test reads.
PROSE = ("*.md", "docs/*", "LICENSE")

# Paths that never reach an installed app or host. Anything else ships.
UNSHIPPED = PROSE + (
    ".github/*",
    "runtime/test/*",
    "crates/plait-client/tests/preview_83.rs",
    "tests/fixtures/preview-83/*",
    "scripts/acceptance/*",
    "scripts/acceptance-macos.sh",
    "scripts/bench-*.sh",
    "scripts/changelog.py",
    "scripts/check.sh",
    "scripts/check-installed-changes.sh",
    "scripts/installed-*.mjs",
    "scripts/probe-*.mjs",
    "scripts/readme-screenshots.sh",
    "scripts/release_plan.py",
    "scripts/release_reuse.py",
    "scripts/snapshots.sh",
    "scripts/test_*.py",
)


def only(paths, patterns):
    """Whether every path matches one of the patterns. `*` crosses folders."""
    return all(any(fnmatch.fnmatchcase(path, pattern) for pattern in patterns) for path in paths)


def needs_tests(paths):
    """A pull request is tested unless it is known to change only prose."""
    return paths is None or not paths or not only(paths, PROSE)


def ships(paths):
    """Whether these changes reach an installed app. Unknown changes do."""
    return paths is None or (bool(paths) and not only(paths, UNSHIPPED))


def previews(version, tags):
    """The preview numbers already used for this version, dead tags included."""
    pattern = re.compile(rf"^v{re.escape(version)}-preview\.(\d+)$")
    return sorted(int(match[1]) for match in map(pattern.match, tags) if match)


def last_tag(version, tags):
    used = previews(version, tags)
    return f"v{version}-preview.{used[-1]}" if used else None


def release_key(tag):
    """Sort key for vX.Y.Z and vX.Y.Z-preview.N; a final sorts after its previews."""
    match = re.match(r"^v(\d+)\.(\d+)\.(\d+)(?:-preview\.(\d+))?$", tag)
    if not match:
        return None
    major, minor, patch, preview = match.groups()
    return (int(major), int(minor), int(patch), int(preview) if preview else float("inf"))


def notes_base(version, tags):
    """The tag a release's notes start after: this version's last preview, or
    else the newest tag of an earlier version, so a new version's first release
    does not repeat notes already published."""
    if (tag := last_tag(version, tags)) is not None:
        return tag
    current = release_key(f"v{version}")
    earlier = [tag for tag in tags if (key := release_key(tag)) and current and key[:3] < current[:3]]
    return max(earlier, key=release_key, default=None)


def next_tag(version, tags):
    used = previews(version, tags)
    return f"v{version}-preview.{used[-1] + 1 if used else 1}"


def git(*args):
    return subprocess.run(["git", "-C", str(ROOT), *args], check=True, capture_output=True, text=True).stdout


def changed(since):
    """Paths that differ between `since` and HEAD, or None when that is unknown."""
    try:
        return [line for line in git("diff", "--name-only", since, "HEAD").splitlines() if line]
    except subprocess.CalledProcessError:
        return None


def cargo_version(path=ROOT / "crates/plait/Cargo.toml"):
    # Resolve once: Cargo echoes the spelling it was given, and macOS reaches
    # temporary folders through /var, a link to /private/var.
    path = Path(path).resolve()
    output = subprocess.check_output([
        "cargo", "metadata", "--no-deps", "--format-version", "1", "--manifest-path", str(path),
    ], text=True)
    return next(package["version"] for package in json.loads(output)["packages"]
                if Path(package["manifest_path"]).resolve() == path)


def main(argv):
    if argv[:1] == ["pull-request"] and len(argv) == 2:
        print(f"test={str(needs_tests(changed(argv[1]))).lower()}")
        print("release=false")
        return 0
    if argv[:1] == ["merged"] and len(argv) == 2:
        # This push can replace a pending check of an earlier code merge.
        print("test=true")
        print("release=false")
        return 0
    if argv in (["main"], ["main", "--final"]):
        version = cargo_version()
        tags = git("tag", "--list").splitlines()
        previous = last_tag(version, tags)
        final_tag = f"v{version}"
        if final_tag in tags:
            print(f"{final_tag} already exists; bump the Cargo version before releasing again.", file=sys.stderr)
            return 1
        final = "--final" in argv
        release = final or previous is None or ships(changed(previous))
        print("test=false")
        print(f"release={str(release).lower()}")
        print(f"tag={final_tag if final else next_tag(version, tags)}")
        print(f"previous={notes_base(version, tags) or ''}")
        return 0
    print("Usage: release_plan.py pull-request <base> | merged <before> | main [--final]", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
