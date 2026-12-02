"""Exercise the macOS smoke check's document and window observations."""

from pathlib import Path
from runpy import run_path
import sys
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import patch


SCRIPTS = Path(__file__).resolve().parents[1]
with patch.object(sys, "path", [str(SCRIPTS), *sys.path]):
    VERIFY = run_path(str(SCRIPTS / "smoke-macos-app.py"))["verify_document_open"]


class MacOSDocumentSmokeTests(unittest.TestCase):
    def exercise(self, root, *, reverse=False, window=42, changes_during_capture=False):
        fixture = root / "moving-square.avi"
        fixture.write_bytes(b"video fixture")
        first = root / "01 Native # file.avi"
        second = root / "02 Native % file.avi"
        playlist = [{"filename": str(document)} for document in (first, second)]
        if reverse:
            playlist.reverse()
        player = SimpleNamespace(pid=1234)
        engine = SimpleNamespace(command=lambda _operation, key: {
            "playlist": playlist, "filename": first.name, "pause": True,
        }[key])
        capture = root / "capture-macos-player"
        observation = {"restored": {"window_number": 42}}

        def wait_for(description, exact_player, observe):
            self.assertIs(exact_player, player)
            if not observe():
                raise RuntimeError(description)

        def display(ipc, exact_player, media, helper, output):
            self.assertIs(ipc, engine)
            self.assertIs(exact_player, player)
            self.assertEqual((media, helper, output), (first, capture, root / "native-documents"))
            if changes_during_capture:
                playlist.reverse()
            return {"window_number": window, "capture": "capture-01"}

        with patch.dict(VERIFY.__globals__, {"wait_for": wait_for, "displayed_frame": display}):
            with patch.object(VERIFY.__globals__["subprocess"], "run") as native_open:
                VERIFY(engine, player, fixture, capture, root, root, observation)
        native_open.assert_called_once_with(
            [capture, "--open-riina", "1234", first, second], check=True, timeout=15,
        )
        self.assertEqual(first.read_bytes(), fixture.read_bytes())
        self.assertEqual(second.read_bytes(), fixture.read_bytes())
        return observation["native_documents"]

    def test_records_the_ordered_queue_in_the_existing_window(self):
        with TemporaryDirectory() as work:
            observation = self.exercise(Path(work).resolve())
        self.assertEqual(observation["window_number"], 42)
        self.assertEqual(observation["queue"], ["01 Native # file.avi", "02 Native % file.avi"])

    def test_rejects_reordered_files_a_new_window_and_a_stale_capture(self):
        for options, message in (
            ({"reverse": True}, "two native documents in the paused player"),
            ({"window": 43}, "opened a different window"),
            ({"changes_during_capture": True}, "queue changed during capture"),
        ):
            with self.subTest(**options), TemporaryDirectory() as work:
                with self.assertRaisesRegex(RuntimeError, message):
                    self.exercise(Path(work).resolve(), **options)
