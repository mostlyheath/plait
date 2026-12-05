#!/usr/bin/env python3
"""Check change notes and write a release's notes from them.

Each pull request with a change people will notice adds one file to
`changes/`, so parallel pull requests never edit the same lines. Its first
line is a category (Added, Changed, Fixed or Removed), and the rest is the
note, in plain words for someone using Plait.

A note belongs to the first release after the commit that added it. Notes
stay in `changes/` after they ship: the release tags decide which release
each one belongs to, so a release needs no commit of its own and `main`
changes only through pull requests.

`changelog.py check` validates every note; pull requests run it.
`changelog.py notes <tag> <previous>` prints the notes added since the
`previous` tag (empty for the first release) for the release `tag`. A preview
with no new notes is refused, so each one says what changed; a final release
with none promotes the last preview and says so.
"""
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CATEGORIES = ("Added", "Changed", "Fixed", "Removed")
TAG = re.compile(r"^v\d+\.\d+\.\d+(-preview\.\d+)?$")


class Invalid(Exception):
    pass


def parse_note(path):
    """A note's category and text; the file name is only for humans."""
    lines = path.read_text(encoding="utf-8").strip().splitlines()
    if len(lines) < 2:
        raise Invalid(f"{path.name}: expected a category line, then the note")
    category = lines[0].strip().rstrip(":")
    if category not in CATEGORIES:
        raise Invalid(f"{path.name}: category must be one of {', '.join(CATEGORIES)}")
    text = " ".join(line.strip() for line in lines[1:] if line.strip())
    if not text:
        raise Invalid(f"{path.name}: the note is empty")
    return category, text


def note_files(directory):
    """Every note file except the README, in a stable order."""
    return sorted(p for p in directory.glob("*.md") if p.name != "README.md")


def git(root, *args):
    return subprocess.run(
        ["git", "-C", str(root), *args], check=True, capture_output=True, text=True
    ).stdout


def added_since(previous, root=ROOT):
    """Note files added after the `previous` tag and still present at HEAD.

    With `--no-renames` a renamed note counts as added, so renaming a shipped
    note ships it again; edits in place do not.
    """
    if previous:
        try:
            git(root, "rev-parse", "--verify", "--quiet", f"{previous}^{{commit}}")
        except subprocess.CalledProcessError as error:
            raise Invalid(f"tag {previous} is not in this checkout; fetch tags first") from error
        names = git(
            root, "diff", "--no-renames", "--diff-filter=A", "--name-only",
            previous, "HEAD", "--", "changes/",
        ).splitlines()
    else:
        names = [str(p.relative_to(root)) for p in note_files(root / "changes")]
    paths = [root / name for name in names if name.endswith(".md")]
    return sorted(p for p in paths if p.name != "README.md" and p.exists())


def render(entries):
    lines = []
    for category in CATEGORIES:
        items = [text for kind, text in entries if kind == category]
        if items:
            lines += [f"### {category}", ""] + [f"- {item}" for item in items] + [""]
    return "\n".join(lines).rstrip()


def notes(tag, previous, root=ROOT):
    if not TAG.match(tag):
        raise Invalid(f"not a release tag: {tag}")
    entries = [parse_note(path) for path in added_since(previous, root)]
    if entries:
        return render(entries)
    if "-preview." in tag:
        raise Invalid(f"no change notes were added since {previous or 'the start'}; add one to changes/")
    return f"Everything in {previous}, now as the release." if previous else "The first release."


def check(root=ROOT):
    files = note_files(root / "changes")
    for path in files:
        parse_note(path)
    return len(files)


def main(argv):
    try:
        if argv[1:2] == ["check"] and len(argv) == 2:
            print(f"{check()} change notes are valid")
        elif argv[1:2] == ["notes"] and len(argv) in (3, 4):
            print(notes(argv[2], argv[3] if len(argv) == 4 else ""))
        else:
            print("usage: changelog.py check | notes <tag> [<previous tag>]", file=sys.stderr)
            return 2
    except Invalid as error:
        print(f"changelog: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
