"""Catch catalog entries that lost their Unicode text before compilation."""

from pathlib import Path
import re
import unittest


CATALOGS = Path(__file__).resolve().parents[2] / "crates/ui/translations"
TRANSLATION = re.compile(r'^msgstr(?:\[\d+\])? "(.*)"$')
DAMAGED = re.compile(r"[?{}\s]+")


class TranslationCatalogTests(unittest.TestCase):
    def test_catalogs_do_not_contain_question_mark_replacement_text(self):
        failures = []
        for path in sorted(CATALOGS.glob("*/LC_MESSAGES/riina-ui.po")):
            for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                match = TRANSLATION.fullmatch(line)
                if match is None:
                    continue
                message = match[1]
                if "???" in message and DAMAGED.fullmatch(message):
                    failures.append(f"{path.relative_to(CATALOGS)}:{number}")
        self.assertEqual(failures, [], "Replace damaged catalog entries with readable text")
