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
    FUNCTIONS = run_path(str(SCRIPTS / "smoke-macos-app.py"))
    VERIFY = FUNCTIONS["verify_document_open"]
    VERIFY_PEER = FUNCTIONS["verify_peer_document"]


class MacOSWorkAreaSmokeTests(unittest.TestCase):
    def test_requires_a_centered_frame_with_one_axis_at_the_work_area_limit(self):
        area = {"X": -2770, "Y": 40, "Width": 2770, "Height": 1500}
        centered = {"X": -2647, "Y": 40, "Width": 2524, "Height": 1500}
        fits = FUNCTIONS["fills_work_area"]
        self.assertTrue(fits(centered, [area]))
        for bounds in (
            {**centered, "Y": 10},
            {**centered, "X": -2760},
            {**centered, "Height": 1580},
            {"X": -2285, "Y": 240, "Width": 1800, "Height": 1100},
        ):
            with self.subTest(bounds=bounds):
                self.assertFalse(fits(bounds, [area]))


class MacOSDocumentSmokeTests(unittest.TestCase):
    def exercise(self, root, *, reverse=False, window=42, changes_during_capture=False, include_text=False):
        fixture = root / "moving-square.avi"
        fixture.write_bytes(b"video fixture")
        first = root / "01 Native # file.avi"
        second = root / "02 Native % file.avi"
        folder = root / "Native # folder %20"
        clips = (folder / "Clip 2.avi", folder / "Clip 10.avi")
        playlist = []
        player = SimpleNamespace(pid=1234)
        engine = SimpleNamespace(command=lambda _operation, key: {
            "playlist": playlist, "filename": Path(playlist[0]["filename"]).name, "pause": True,
        }[key])
        capture = root / "capture-macos-player"
        observation = {"restored": {"window_number": 42}}
        cases = {
            (first, second): ((first, second), "native-documents"),
            (folder,): (clips, "native-folder"),
        }
        launched = []

        def native_open(arguments, *, check, timeout):
            self.assertEqual(arguments[:3], [capture, "--open-riina", "1234"])
            self.assertEqual((check, timeout), (True, 15))
            selection = tuple(arguments[3:])
            launched.append(selection)
            queue, _ = cases[selection]
            if selection == (folder,) and include_text:
                queue += (folder / "notes.txt",)
            playlist[:] = [{"filename": str(document)} for document in queue]
            if reverse:
                playlist.reverse()

        def wait_for(description, exact_player, observe):
            self.assertIs(exact_player, player)
            if not observe():
                raise RuntimeError(description)

        def display(ipc, exact_player, media, helper, output):
            self.assertIs(ipc, engine)
            self.assertIs(exact_player, player)
            queue, review = cases[launched[-1]]
            self.assertEqual((media, helper, output), (queue[0], capture, root / review))
            if changes_during_capture:
                playlist.reverse()
            return {"window_number": window, "capture": "capture-01"}

        with patch.dict(VERIFY.__globals__, {"wait_for": wait_for, "displayed_frame": display}):
            with patch.object(VERIFY.__globals__["subprocess"], "run", side_effect=native_open):
                VERIFY(engine, player, fixture, capture, root, root, observation)
        self.assertEqual(launched, list(cases))
        for document in (first, second, *clips):
            self.assertEqual(document.read_bytes(), fixture.read_bytes())
        return observation

    def test_records_the_ordered_queue_in_the_existing_window(self):
        with TemporaryDirectory() as work:
            observation = self.exercise(Path(work).resolve())
        self.assertEqual(observation["native_documents"]["window_number"], 42)
        self.assertEqual(observation["native_documents"]["queue"], ["01 Native # file.avi", "02 Native % file.avi"])
        self.assertEqual(observation["native_folder"]["window_number"], 42)
        self.assertEqual(observation["native_folder"]["queue"], ["Clip 2.avi", "Clip 10.avi"])

    def test_rejects_reordered_files_a_new_window_and_a_stale_capture(self):
        for options, message in (
            ({"reverse": True}, "ordered native selection in the paused player"),
            ({"window": 43}, "opened a different window"),
            ({"changes_during_capture": True}, "queue changed during capture"),
            ({"include_text": True}, "ordered native selection in the paused player"),
        ):
            with self.subTest(**options), TemporaryDirectory() as work:
                with self.assertRaisesRegex(RuntimeError, message):
                    self.exercise(Path(work).resolve(), **options)


class MacOSPeerDocumentSmokeTests(unittest.TestCase):
    def exercise(self, root, *, peer=43, original_visible=True, original_paused=True, marker=0.21):
        fixture = root / "moving-square.avi"
        fixture.write_bytes(b"video fixture")
        document = root / "03 Native # peer.avi"
        player = SimpleNamespace(pid=1234)
        engine = SimpleNamespace(command=lambda _operation, key: {
            "filename": fixture.name, "pause": original_paused, "time-pos": 0.0,
        }[key])
        capture = root / "capture-macos-player"
        observation = {"initial": {
            "window_number": 42, "position_seconds": 0.0, "marker": {"x_fraction": 0.21},
        }}
        captures = []

        def observe_window(helper, output, media, exact_player):
            self.assertEqual((helper, media, exact_player), (capture, document, player))
            captures.append(output.name)
            visible = [42, peer] if original_visible else [peer]
            return {
                "selected_window": {"kCGWindowNumber": peer},
                "candidate_windows": [{"kCGWindowNumber": number} for number in visible],
                "video_marker": {"x_fraction": 0.21 if len(captures) == 1 else marker},
            }

        def wait_for(description, exact_player, observe):
            self.assertIs(exact_player, player)
            result = observe()
            self.assertIsNotNone(result, description)
            return result

        overrides = {
            "wait_for": wait_for, "capture_window": observe_window, "time": SimpleNamespace(sleep=lambda _: None),
        }
        with patch.dict(VERIFY_PEER.__globals__, overrides):
            with patch.object(VERIFY_PEER.__globals__["subprocess"], "run") as native_open:
                VERIFY_PEER(engine, player, fixture, capture, root, root, observation)
        native_open.assert_called_once_with(
            [capture, "--open-riina", "1234", document], check=True, timeout=15,
        )
        self.assertEqual(captures, ["capture-01", "capture-02"])
        self.assertEqual(document.read_bytes(), fixture.read_bytes())
        return observation["native_peer"]

    def test_records_both_visible_players_and_the_stable_peer_frame(self):
        with TemporaryDirectory() as work:
            observed = self.exercise(Path(work).resolve())
        self.assertEqual(observed["original_window_number"], 42)
        self.assertEqual(observed["initial_frame"]["window_number"], 43)
        self.assertEqual(observed["stable_frame"]["window_number"], 43)

    def test_rejects_reuse_a_hidden_original_and_changed_playback(self):
        for options, message in (
            ({"peer": 42}, "distinct and visible"),
            ({"original_visible": False}, "distinct and visible"),
            ({"original_paused": False}, "changed the original paused player"),
            ({"marker": 0.33}, "did not stay at its first frame"),
        ):
            with self.subTest(**options), TemporaryDirectory() as work:
                with self.assertRaisesRegex(RuntimeError, message):
                    self.exercise(Path(work).resolve(), **options)
