"""List vendor directories and source credits in a pruned release runtime."""

import argparse
import json
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

from runtime_payload import prune_runtime
from third_party_notices import ROOT, npm_notices


DIRECTORIES = {"_vendor", "internal", "third_party", "vendor"}
PHRASES = re.compile(
    rb"\b(?:(?:adapted|derived|pulled|taken|copied|ported|modified|sources?)\s+from"
    rb"|based\s+on|an\s+adaptation\s+of)\b"
    rb"|\b(?:from|see|source:)(?=\s+(?:(?://|\*)[ \t]*)?(?:\{@link\s+)?https?://)", re.I,
)
# Search for headers and unlabelled source links in code. Package manifests,
# license files and documentation routinely contain these words in other roles.
HEADERS = re.compile(
    rb"^[ \t]*(?:(?://|/\*+!?|\*)[ \t]*)?"
    rb"(?P<credit>@?license(?:[ \t]*:|[ \t]+(?=\S))|"
    rb"(?:[^*\n]{1,80}?(?:\|[ \t]*|\.[ \t]+))?(?:(?:the )?MIT\b|CC[ -]BY\b)|"
    rb"copyright\b(?! holders)|(?:this work is |code )?licensed under\b|original\b[^\n]{0,80}(?=https?://)|"
    rb"@[-\w]+/[-\w]+[ \t]+v?\d+\.|"
    rb"(?:[\w -]{1,32}: |optimized )?https?://)", re.I | re.M,
)
SOURCE_EXTENSIONS = {".js", ".mjs", ".cjs", ".css", ".scss", ".ts", ".html"}
CREDIT_END = re.compile(rb"\b(?:from|on|of)(?: the)?[: ]*$|\bby[: ]*$", re.I)
COMMENT_PREFIX = re.compile(rb"^[ \t]*(?://|\*)?[ \t]*")
EXCERPT_LENGTH = 240


def credits(path):
    data = path.read_bytes()
    if b"\0" in data[:8192]:
        return
    starts = {match.start(): match.end() for match in PHRASES.finditer(data)}
    if path.suffix.lower() in SOURCE_EXTENSIONS:
        for match in HEADERS.finditer(data):
            starts[match.start("credit")] = match.end()
    covered = 0
    for start, end in sorted(starts.items()):
        if end <= covered:
            continue
        limit = end + EXCERPT_LENGTH
        newline = data.find(b"\n", end, limit)
        covered = min(limit, len(data)) if newline < 0 else newline
        excerpt = data[start:covered].rstrip()
        if newline >= 0:
            # A comment can end with “derived from the” or name a theme and
            # give its URL on the next line. Keep that line with the credit.
            following = data[newline + 1:newline + 1 + EXCERPT_LENGTH].split(b"\n", 1)[0]
            source = COMMENT_PREFIX.sub(b"", following, count=1).strip()
            if source and not source.startswith(b"/") and (
                CREDIT_END.search(excerpt) or source.startswith((b"http://", b"https://"))
            ):
                covered = newline + 1 + len(following)
        yield data[start:covered].rstrip().decode(errors="replace")


def scan(runtime):
    # Identical credits share a row, retaining every path and occurrence.
    matches = {}
    modules = (runtime / "node_modules").resolve(strict=True)
    for path in sorted(modules.rglob("*")):
        relative = path.relative_to(modules)
        if not path.resolve().is_relative_to(modules):
            raise ValueError(f"File outside node_modules: {relative}")
        if path.is_dir():
            if path.name.lower() in DIRECTORIES:
                yield [str(relative), "directory"]
        elif path.is_file() and not path.is_symlink():
            for credit in credits(path):
                matches.setdefault(credit, []).append(str(relative))
    for credit, paths in matches.items():
        yield [paths[0] if len(paths) == 1 else paths, credit]


def check_release_targets(output):
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as work:
        runtime = Path(work)
        for name in ("package-lock.json", "package.json"):
            shutil.copyfile(ROOT / "runtime" / name, runtime / name)
        for system, cpu in (("darwin", "arm64"), ("linux", "arm64"), ("linux", "x64")):
            target = f"{system}-{cpu}"
            subprocess.run(["npm", "ci", "--omit=dev", "--ignore-scripts", f"--os={system}",
                            f"--cpu={cpu}"], cwd=runtime, check=True)
            prune_runtime(runtime, system, cpu)
            with (output / f"{target}.jsonl").open("w", encoding="utf-8") as report:
                for row in scan(runtime):
                    print(json.dumps(row), file=report)
            (output / f"{target}-npm.txt").write_text("\n\n".join(npm_notices(runtime)), encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    inputs = parser.add_mutually_exclusive_group(required=True)
    inputs.add_argument("runtime", nargs="?", type=Path, help="existing pruned runtime")
    inputs.add_argument("--release-targets", type=Path, metavar="OUTPUT",
                        help="stage each locked production install and write its scan and npm notices")
    args = parser.parse_args()
    if args.release_targets:
        check_release_targets(args.release_targets)
    else:
        for row in scan(args.runtime):
            print(json.dumps(row))
