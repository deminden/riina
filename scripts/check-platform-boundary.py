"""Keep operating-system conditionals inside the application's platform layer.

The project's boundary measure counts `cfg(target_os ...)` and
`cfg(any(target_os ...))` attributes in `crates/app/src` outside `platform/`.
Every remaining site must be listed, with a reason, in the allow-list. The list
may only shrink: with `--baseline`, entries absent at that revision fail.
Files renamed since that revision keep their entries under the new path.
"""

import argparse
from collections import Counter
from hashlib import sha256
from pathlib import Path
import re
import subprocess
import sys


ROOT = Path(__file__).resolve().parent.parent
ALLOW_LIST = "scripts/platform-boundary-allowlist.txt"
SOURCE = "crates/app/src"
PLATFORM = "crates/app/src/platform/"
BOUNDARY = re.compile(r"cfg\((any\()?target_os")


def site_key(path: str, line: str) -> str:
    return f"{path}\t{sha256(line.strip().encode('utf-8')).hexdigest()}"


def parse_entries(contents: str, source: str) -> Counter[str]:
    """Return allow-listed site keys; every entry must give a reason."""
    entries = Counter()
    for number, line in enumerate(contents.splitlines(), 1):
        if not line.strip() or line.startswith("#"):
            continue
        fields = line.split("\t")
        if len(fields) != 3 or not fields[2].strip():
            raise ValueError(f"{source}:{number}: expected path, line hash and reason")
        entries["\t".join(fields[:2])] += 1
    return entries


def collect_sites(root: Path) -> list[tuple[str, int, str]]:
    sites = []
    for path in sorted((root / SOURCE).rglob("*.rs")):
        name = path.relative_to(root).as_posix()
        if name.startswith(PLATFORM):
            continue
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            if BOUNDARY.search(line):
                sites.append((name, number, site_key(name, line)))
    return sites


def compare(entries: Counter[str], previous: Counter[str], sites: list[tuple[str, int, str]], out) -> int:
    failed = False
    for key in sorted(entries - previous):
        print(f"New exception in {ALLOW_LIST}: {key}", file=out)
        failed = True
    remaining = entries.copy()
    for name, number, key in sites:
        if remaining[key]:
            remaining[key] -= 1
        else:
            print(
                f"{name}:{number} has a target_os conditional outside platform/. "
                "Move it behind a platform service or capability.",
                file=out,
            )
            failed = True
    for key in sorted(+remaining):
        print(f"Remove the unused exception from {ALLOW_LIST}: {key}", file=out)
        failed = True
    return int(failed)


def renamed(entries: Counter[str], renames: dict[str, str]) -> Counter[str]:
    """Carry entries for renamed files over to their new paths."""
    moved = Counter()
    for key, count in entries.items():
        path, digest = key.split("\t", 1)
        moved[f"{renames.get(path, path)}\t{digest}"] += count
    return moved


def parse_renames(name_status: str) -> dict[str, str]:
    """Read `git diff --name-status -M` output into old-path to new-path pairs."""
    renames = {}
    for line in name_status.splitlines():
        fields = line.split("\t")
        if len(fields) == 3 and fields[0].startswith("R"):
            renames[fields[1]] = fields[2]
    return renames


def previous_entries(root: Path, revision: str) -> Counter[str] | None:
    exists = subprocess.check_output(["git", "ls-tree", revision, "--", ALLOW_LIST], cwd=root, text=True)
    if not exists:
        return None
    contents = subprocess.check_output(["git", "show", f"{revision}:{ALLOW_LIST}"], cwd=root, text=True)
    name_status = subprocess.check_output(
        ["git", "diff", "--name-status", "-M", revision, "--", SOURCE], cwd=root, text=True
    )
    return renamed(parse_entries(contents, f"{revision}:{ALLOW_LIST}"), parse_renames(name_status))


def main(argv: list[str] | None = None, root: Path = ROOT) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report", action="store_true", help="print the current sites as allow-list keys")
    parser.add_argument("--baseline", help="Git revision against which the allow-list may only shrink")
    arguments = parser.parse_args(argv)
    sites = collect_sites(root)
    if arguments.report:
        for name, number, key in sites:
            print(f"{key}\t{name}:{number}")
        print(f"{len(sites)} sites", file=sys.stderr)
        return 0
    try:
        entries = parse_entries((root / ALLOW_LIST).read_text(encoding="utf-8"), ALLOW_LIST)
        previous = previous_entries(root, arguments.baseline) if arguments.baseline else None
    except ValueError as error:
        print(error, file=sys.stderr)
        return 1
    result = compare(entries, entries if previous is None else previous, sites, sys.stderr)
    if not result:
        print(f"{len(sites)} target_os conditionals outside platform/, all allow-listed")
    return result


if __name__ == "__main__":
    sys.exit(main())
