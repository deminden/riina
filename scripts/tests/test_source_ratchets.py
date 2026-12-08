"""Exercise the duplication report and the platform-boundary ratchet."""

from collections import Counter
from contextlib import redirect_stdout, redirect_stderr
from importlib.util import module_from_spec, spec_from_file_location
from io import StringIO
from pathlib import Path
import tempfile
import unittest


def load(name, file):
    spec = spec_from_file_location(name, Path(__file__).resolve().parents[1] / file)
    module = module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


DUPLICATION = load("check_duplication", "check-duplication.py")
BOUNDARY = load("check_platform_boundary", "check-platform-boundary.py")


def body(name, count=10):
    return "\n".join(f"    let {name}_{index} = compute({index});" for index in range(count))


class DuplicationTests(unittest.TestCase):
    def test_comments_imports_closers_and_blank_lines_are_not_significant(self):
        source = "\n".join([
            "use std::fmt;",
            "pub(crate) use crate::x;",
            "// note",
            "/* block",
            "   still block */",
            "",
            "fn a() {",
            "    call();",
            "    });",
            "}",
        ])
        self.assertEqual(
            [text for _, text in DUPLICATION.significant_lines(source, True)],
            ["fn a() {", "call();"],
        )

    def test_test_modules_are_dropped_from_production_files(self):
        source = "fn kept() {\n}\n#[cfg(test)]\nmod tests {\n    fn dropped() {\n    }\n}\nfn after() {\n}"
        lines = [text for _, text in DUPLICATION.significant_lines(source, True)]
        self.assertEqual(lines, ["fn kept() {", "fn after() {"])

    def test_structural_mode_hides_names_and_literals(self):
        self.assertEqual(
            DUPLICATION.structural('let width = item.size("left", 12);'),
            DUPLICATION.structural('let height = other.bound("top", 7);'),
        )

    def test_exact_share_counts_every_line_in_a_repeated_window(self):
        files = [
            DUPLICATION.SourceFile("crates/a/src/one.rs", list(enumerate(body("x").split("\n"), 1)), True),
            DUPLICATION.SourceFile("crates/a/src/two.rs", list(enumerate(body("x").split("\n"), 1)), True),
            DUPLICATION.SourceFile("crates/a/src/three.rs", list(enumerate(body("y").split("\n"), 1)), True),
        ]
        report = DUPLICATION.analyse(files, 8)
        self.assertAlmostEqual(report.share([file.path for file in files]), 200 / 3)
        self.assertEqual(len(report.covered["crates/a/src/one.rs"]), 10)
        self.assertNotIn("crates/a/src/three.rs", report.covered)

    def test_limit_fails_above_the_share_and_exclusions_need_reasons(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "crates/a/src").mkdir(parents=True)
            (root / "scripts").mkdir()
            for name in ("one.rs", "two.rs"):
                (root / "crates/a/src" / name).write_text("fn f() {\n" + body("z") + "\n}\n")
            with redirect_stdout(StringIO()), redirect_stderr(StringIO()):
                self.assertEqual(DUPLICATION.main(["--max-share", "50"], root), 1)
                self.assertEqual(DUPLICATION.main(["--max-share", "100"], root), 0)
            (root / DUPLICATION.EXCLUSIONS).write_text("crates/a/src/two.rs\n")
            with redirect_stdout(StringIO()), redirect_stderr(StringIO()):
                self.assertEqual(DUPLICATION.main([], root), 2)
            (root / DUPLICATION.EXCLUSIONS).write_text("crates/a/src/two.rs\tgenerated table\n")
            with redirect_stdout(StringIO()), redirect_stderr(StringIO()):
                self.assertEqual(DUPLICATION.main(["--max-share", "0"], root), 0)

    def test_test_paths_are_not_production(self):
        for path in (
            "crates/app/tests/widgets/a.rs",
            "crates/app/src/x/tests.rs",
            "crates/app/src/x_tests.rs",
            "crates/test-support/src/lib.rs",
        ):
            self.assertTrue(DUPLICATION.is_test_path(path), path)
        self.assertFalse(DUPLICATION.is_test_path("crates/app/src/x/latest.rs"))


class BoundaryTests(unittest.TestCase):
    def write_source(self, root, path, text):
        file = root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text)

    def test_only_conditionals_outside_platform_are_sites(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.write_source(root, "crates/app/src/platform/mod.rs", '#[cfg(target_os = "windows")]\n')
            self.write_source(root, "crates/app/src/player.rs", '#[cfg(any(target_os = "linux"))]\nfn a() {}\n'
                              '#[cfg(not(target_os = "macos"))]\n')
            sites = BOUNDARY.collect_sites(root)
            self.assertEqual([(name, number) for name, number, _ in sites], [("crates/app/src/player.rs", 1)])

    def test_entries_need_a_reason(self):
        with self.assertRaises(ValueError):
            BOUNDARY.parse_entries("crates/app/src/a.rs\tabc\t \n", "list")
        self.assertEqual(
            BOUNDARY.parse_entries("# comment\ncrates/app/src/a.rs\tabc\tterminal handle\n", "list"),
            Counter({"crates/app/src/a.rs\tabc": 1}),
        )

    def test_new_unlisted_and_unused_entries_fail(self):
        key = BOUNDARY.site_key("crates/app/src/a.rs", '#[cfg(target_os = "linux")]')
        sites = [("crates/app/src/a.rs", 3, key)]
        quiet = StringIO()
        self.assertEqual(BOUNDARY.compare(Counter({key: 1}), Counter({key: 1}), sites, quiet), 0)
        self.assertEqual(BOUNDARY.compare(Counter(), Counter(), sites, quiet), 1)
        self.assertEqual(BOUNDARY.compare(Counter({key: 2}), Counter({key: 2}), sites, quiet), 1)
        self.assertEqual(BOUNDARY.compare(Counter({key: 1}), Counter(), sites, quiet), 1)

    def test_renamed_files_keep_their_entries(self):
        renames = BOUNDARY.parse_renames(
            "R100\tcrates/app/src/windows/a.rs\tcrates/app/src/auxiliary_windows/a.rs\n"
            "M\tcrates/app/src/b.rs\n"
        )
        self.assertEqual(renames, {"crates/app/src/windows/a.rs": "crates/app/src/auxiliary_windows/a.rs"})
        old = Counter({"crates/app/src/windows/a.rs\tabc": 2, "crates/app/src/b.rs\tdef": 1})
        self.assertEqual(
            BOUNDARY.renamed(old, renames),
            Counter({"crates/app/src/auxiliary_windows/a.rs\tabc": 2, "crates/app/src/b.rs\tdef": 1}),
        )


if __name__ == "__main__":
    unittest.main()
