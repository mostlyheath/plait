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
PHRASES = re.compile(rb"\b(?:adapted\s+from|based\s+on|derived\s+from)\b[^\n]{0,150}", re.I)


def scan(runtime):
    modules = (runtime / "node_modules").resolve(strict=True)
    for path in sorted(modules.rglob("*")):
        relative = path.relative_to(modules)
        if not path.resolve().is_relative_to(modules):
            raise ValueError(f"File outside node_modules: {relative}")
        if path.is_dir():
            if path.name.lower() in DIRECTORIES:
                yield [str(relative), "directory"]
        elif path.is_file() and not path.is_symlink():
            for match in PHRASES.finditer(path.read_bytes()):
                yield [str(relative), match.group().decode(errors="replace")]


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
