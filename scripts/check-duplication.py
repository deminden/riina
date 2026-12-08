"""Report repeated source windows in Rust and Slint files under crates/.

Exact mode hashes every window of eight consecutive significant lines. Structural
mode replaces identifiers, literals and numbers with placeholders and uses a
twelve-line window, so it also shows code that repeats with different names.
`--max-share` enforces a ceiling on the exact clone share of production Rust.
"""

import argparse
from collections import defaultdict
from dataclasses import dataclass, field
from hashlib import blake2b
from pathlib import Path
import re
import sys


ROOT = Path(__file__).resolve().parent.parent
EXCLUSIONS = "scripts/duplication-exclusions.txt"
EXACT_WINDOW = 8
STRUCTURAL_WINDOW = 12
EXTENSIONS = (".rs", ".slint")

COMMENT_PREFIXES = ("//", "/*", "*")
CLOSER = re.compile(r"^[\s})\];,]*$")
USE_LINE = re.compile(r"^(pub(\([^)]*\))?\s+)?use\s")
STRING = re.compile(r'(?:b|c)?r(#*)"(?:.|\n)*?"\1|"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])\'')
NUMBER = re.compile(r"\b\d[\d_]*(?:\.\d[\d_]*)?(?:[eE][+-]?\d+)?[A-Za-z0-9_]*\b")
IDENTIFIER = re.compile(r"\b[A-Za-z_][A-Za-z0-9_-]*\b")
KEYWORDS = frozenset(
    """as async await break const continue crate dyn else enum extern false fn for if impl in
    let loop match mod move mut pub ref return self Self static struct super trait true type
    unsafe use where while property in-out out callback component export global import from
    inherits animate states transitions function pure private public root parent""".split()
)
TEST_ATTRIBUTE = re.compile(r"^#\[cfg\((?:all\()?test\b")


@dataclass
class SourceFile:
    path: str
    lines: list[tuple[int, str]]
    production: bool


@dataclass
class Report:
    window: int
    clones: dict[str, list[tuple[str, int]]] = field(default_factory=dict)
    covered: dict[str, set[int]] = field(default_factory=lambda: defaultdict(set))
    totals: dict[str, int] = field(default_factory=dict)

    def share(self, paths: list[str]) -> float:
        total = sum(self.totals.get(path, 0) for path in paths)
        covered = sum(len(self.covered.get(path, ())) for path in paths)
        return 100.0 * covered / total if total else 0.0


def is_test_path(path: str) -> bool:
    parts = path.split("/")
    name = parts[-1]
    return (
        "tests" in parts[:-1]
        or name in ("tests.rs", "test.rs")
        or name.endswith(("_tests.rs", "_test.rs"))
        or path.startswith("crates/test-support/")
        or "/glue_tests/" in path
    )


def significant_lines(source: str, drop_test_modules: bool) -> list[tuple[int, str]]:
    """Return (line number, normalised text) for lines that carry code."""
    result = []
    skip_depth = None
    pending_test = False
    in_block = False
    for number, raw in enumerate(source.splitlines(), start=1):
        text = " ".join(raw.split())
        if in_block:
            if "*/" in text:
                in_block = False
            continue
        if skip_depth is not None:
            skip_depth += raw.count("{") - raw.count("}")
            if skip_depth <= 0:
                skip_depth = None
            continue
        if drop_test_modules and TEST_ATTRIBUTE.match(text):
            pending_test = True
            continue
        if pending_test:
            if text.startswith("#["):
                continue
            pending_test = False
            depth = raw.count("{") - raw.count("}")
            if depth > 0:
                skip_depth = depth
            continue
        if not text:
            continue
        if text.startswith("/*") and "*/" not in text:
            in_block = True
            continue
        if text.startswith(COMMENT_PREFIXES) or USE_LINE.match(text) or CLOSER.match(text):
            continue
        result.append((number, text))
    return result


def structural(text: str) -> str:
    text = STRING.sub("S", text)
    text = NUMBER.sub("0", text)
    return IDENTIFIER.sub(lambda match: match.group() if match.group() in KEYWORDS else "I", text)


def load_exclusions(root: Path) -> set[str]:
    path = root / EXCLUSIONS
    excluded = set()
    if not path.exists():
        return excluded
    for line in path.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        name, separator, reason = line.partition("\t")
        if not separator or not reason.strip():
            raise ValueError(f"{EXCLUSIONS}: '{name}' needs a tab and a reason")
        excluded.add(name.strip())
    return excluded


def collect(root: Path, excluded: set[str]) -> list[SourceFile]:
    files = []
    for path in sorted((root / "crates").rglob("*")):
        if path.suffix not in EXTENSIONS or not path.is_file():
            continue
        relative = path.relative_to(root).as_posix()
        if relative in excluded or "/target/" in relative:
            continue
        source = path.read_text(encoding="utf-8", errors="replace")
        production = not is_test_path(relative)
        files.append(SourceFile(relative, significant_lines(source, production), production))
    return files


def analyse(files: list[SourceFile], window: int, transform=None) -> Report:
    report = Report(window)
    occurrences: dict[bytes, list[tuple[str, int, int]]] = defaultdict(list)
    for source in files:
        report.totals[source.path] = len(source.lines)
        texts = [transform(text) if transform else text for _, text in source.lines]
        for start in range(len(texts) - window + 1):
            digest = blake2b("\n".join(texts[start:start + window]).encode(), digest_size=12).digest()
            occurrences[digest].append((source.path, start, source.lines[start][0]))
    for digest, places in occurrences.items():
        if len(places) < 2:
            continue
        report.clones[digest.hex()] = [(path, line) for path, _, line in places]
        for path, start, _ in places:
            report.covered[path].update(range(start, start + window))
    return report


def merged_clone_groups(report: Report) -> list[list[tuple[str, int]]]:
    """Collapse overlapping windows so a long clone is listed once."""
    seen = set()
    groups = []
    for places in sorted(report.clones.values(), key=lambda places: places[0]):
        key = tuple(sorted({path for path, _ in places}))
        first = places[0]
        if any((key, first[0], line) in seen for line in range(first[1] - 40, first[1])):
            seen.add((key, first[0], first[1]))
            continue
        seen.add((key, first[0], first[1]))
        groups.append(places)
    return groups


def print_report(report: Report, files: list[SourceFile], label: str, limit: int, out) -> None:
    rust = [source.path for source in files if source.path.endswith(".rs") and source.production]
    slint = [source.path for source in files if source.path.endswith(".slint")]
    print(f"{label} ({report.window}-line windows)", file=out)
    print(f"  production Rust: {report.share(rust):.2f}%", file=out)
    print(f"  Slint: {report.share(slint):.2f}%", file=out)
    ranked = sorted(
        (path for path in report.totals if report.covered.get(path)),
        key=lambda path: -len(report.covered[path]),
    )
    for path in ranked[:limit]:
        share = 100.0 * len(report.covered[path]) / report.totals[path]
        print(f"  {len(report.covered[path]):5d} lines {share:5.1f}%  {path}", file=out)


def print_clones(report: Report, limit: int, out) -> None:
    for places in merged_clone_groups(report)[:limit]:
        print("  " + ", ".join(f"{path}:{line}" for path, line in places), file=out)


def main(argv: list[str] | None = None, root: Path = ROOT) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--max-share", type=float, help="fail above this exact production Rust share")
    parser.add_argument("--structural", action="store_true", help="also report structural repetition")
    parser.add_argument("--clones", type=int, default=0, help="list this many clone groups")
    parser.add_argument("--files", type=int, default=15, help="list this many files per mode")
    arguments = parser.parse_args(argv)
    try:
        files = collect(root, load_exclusions(root))
    except ValueError as error:
        print(error, file=sys.stderr)
        return 2
    exact = analyse(files, EXACT_WINDOW)
    print_report(exact, files, "Exact clones", arguments.files, sys.stdout)
    if arguments.clones:
        print_clones(exact, arguments.clones, sys.stdout)
    if arguments.structural:
        repeated = analyse(files, STRUCTURAL_WINDOW, structural)
        print_report(repeated, files, "Structural repetition", arguments.files, sys.stdout)
        if arguments.clones:
            print_clones(repeated, arguments.clones, sys.stdout)
    if arguments.max_share is not None:
        rust = [source.path for source in files if source.path.endswith(".rs") and source.production]
        share = exact.share(rust)
        if share > arguments.max_share:
            print(
                f"Exact clone share for production Rust is {share:.2f}%, above the "
                f"{arguments.max_share:.2f}% limit. Remove the new clone or extract a helper.",
                file=sys.stderr,
            )
            return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
