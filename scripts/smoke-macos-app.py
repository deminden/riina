"""Verify visible playback, fullscreen, document delivery and macOS bundle shutdown."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory
import time

from playback_smoke_ipc import MpvCommandError, connect_mpv


def wait_for(description, player, observe, timeout=20):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if player.poll() is not None:
            raise RuntimeError(f"Riina exited before {description} (status {player.returncode})")
        try:
            if result := observe():
                return result
        except MpvCommandError as error:
            if error.error != "property unavailable":
                raise
        time.sleep(0.1)
    raise RuntimeError(f"Timed out waiting for {description}")


def write_profile(home, endpoint, *, open_in_new_window=False, check_work_area=False):
    profile = home / "Library/Application Support/riina"
    profile.mkdir(parents=True)
    (profile / "software-update.json").write_text(
        '{"permission":"disabled","seen_launch":true}', encoding="utf-8"
    )
    settings = {
        "pause_when_open": True,
        "record_recent_files": False,
        "record_playback_history": False,
        "allow_multiple_windows": open_in_new_window,
        "playlist_auto_add": False,
        "thumbnail_preview": {"enabled": False},
        "advanced": {"enabled": True, "user_options": [
            {"name": "ao", "value": "null"},
            {"name": "input-ipc-server", "value": str(endpoint)},
        ]},
    }
    if check_work_area:
        settings["window_resize"] = {"initial_geometry": {
            "size": {"axis": "height", "value": 100, "unit": "screen_percent"},
        }}
    (profile / "preferences.json").write_text(json.dumps(settings), encoding="utf-8")


def same_bounds(left, right):
    return all(abs(left[axis] - right[axis]) <= 2.0 for axis in ("X", "Y", "Width", "Height"))


def fills_work_area(bounds, work_areas):
    width, height = bounds["Width"], bounds["Height"]
    if width <= 0 or height <= 0:
        return False
    for area in work_areas:
        horizontal_gap = area["Width"] - width
        vertical_gap = area["Height"] - height
        if min(horizontal_gap, vertical_gap) < -2.0 or min(horizontal_gap, vertical_gap) > 2.0:
            continue
        expected = {
            "X": area["X"] + horizontal_gap / 2.0, "Y": area["Y"] + vertical_gap / 2.0,
            "Width": width, "Height": height,
        }
        if same_bounds(bounds, expected):
            return True
    return False


def capture_window(capture, output, fixture, player):
    subprocess.run(
        [capture, output, fixture.stem, "--riina-pid", str(player.pid)],
        check=True,
        timeout=20,
    )
    return json.loads((output / "capture-metadata.json").read_text(encoding="utf-8"))


def displayed_frame(
    ipc, player, fixture, capture, output, minimum_x=0.0, *,
    bounds_match=None, use_work_area=False,
):
    command = ipc.command
    frame = 0

    def observe():
        nonlocal frame
        position = command("get_property", "time-pos")
        if command("get_property", "pause") is not True:
            return None
        frame += 1
        attempt = output / f"capture-{frame:02}"
        metadata = capture_window(capture, attempt, fixture, player)
        marker = metadata.get("video_marker")
        captured_window = metadata["selected_window"]
        bounds = captured_window["kCGWindowBounds"]
        if bounds_match is not None:
            region_key = "display_work_areas" if use_work_area else "display_bounds"
            if not bounds_match(bounds, metadata[region_key]):
                return None
        if marker is not None and marker["x_fraction"] >= minimum_x:
            if (
                position != command("get_property", "time-pos")
                or command("get_property", "pause") is not True
            ):
                raise RuntimeError("The playhead moved during a paused capture")
            return {"position_seconds": position, "marker": marker, "capture": attempt.name,
                    "window_bounds": bounds, "window_number": captured_window["kCGWindowNumber"]}
        return None

    return wait_for("the paused fixture in the player capture", player, observe)


def verify_fullscreen(ipc, player, fixture, capture, evidence, observation):
    windowed = observation["advanced"]

    def fills_display(bounds, displays):
        return any(same_bounds(bounds, display) for display in displays)

    def restores_window(bounds, _displays):
        return same_bounds(bounds, windowed["window_bounds"])

    for label, enabled, matches in (
        ("fullscreen", True, fills_display), ("restored", False, restores_window),
    ):
        ipc.command("set_property", "fullscreen", enabled)
        frame = displayed_frame(ipc, player, fixture, capture, evidence / label, bounds_match=matches)
        observation[label] = frame
        if frame["position_seconds"] != windowed["position_seconds"]:
            raise RuntimeError(f"The paused playhead changed during the {label} transition")
        if label == "fullscreen" and restores_window(frame["window_bounds"], []):
            raise RuntimeError("The fullscreen capture already matches the windowed bounds")


def open_in_existing_window(ipc, player, capture, output, selection, queue, window_number):
    subprocess.run([capture, "--open-riina", str(player.pid), *selection], check=True, timeout=15)

    command = ipc.command

    def observe():
        playlist = command("get_property", "playlist")
        if not isinstance(playlist, list) or len(playlist) != len(queue):
            return None
        queued = tuple(Path(item["filename"]).resolve() for item in playlist)
        return (queued == queue and command("get_property", "filename") == queue[0].name
                and command("get_property", "pause") is True)

    wait_for("the ordered native selection in the paused player", player, observe)
    frame = displayed_frame(ipc, player, queue[0], capture, output)
    if frame["window_number"] != window_number:
        raise RuntimeError("Native document delivery opened a different window")
    if not observe():
        raise RuntimeError("The document queue changed during capture")
    return {"queue": [document.name for document in queue], **frame}


def verify_document_open(ipc, player, fixture, capture, evidence, work, observation):
    documents = (work / f"01 Native # file{fixture.suffix}", work / f"02 Native % file{fixture.suffix}")
    for path in documents:
        shutil.copyfile(fixture, path)
    window_number = observation["restored"]["window_number"]
    observation["native_documents"] = open_in_existing_window(
        ipc, player, capture, evidence / "native-documents", documents, documents, window_number,
    )

    folder = work / "Native # folder %20"
    folder.mkdir()
    clips = (folder / f"Clip 2{fixture.suffix}", folder / f"Clip 10{fixture.suffix}")
    for path in reversed(clips):
        shutil.copyfile(fixture, path)
    (folder / "notes.txt").write_text("Skip this file\n", encoding="utf-8")
    observation["native_folder"] = open_in_existing_window(
        ipc, player, capture, evidence / "native-folder", (folder,), clips, window_number,
    )


def verify_peer_document(ipc, player, fixture, capture, evidence, work, observation):
    document = work / f"03 Native # peer{fixture.suffix}"
    shutil.copyfile(fixture, document)
    original = observation["initial"]
    command = ipc.command
    subprocess.run([capture, "--open-riina", str(player.pid), document], check=True, timeout=15)

    attempts = 0

    def observe():
        nonlocal attempts
        attempts += 1
        output = evidence / f"capture-{attempts:02}"
        metadata = capture_window(capture, output, document, player)
        marker = metadata.get("video_marker")
        if marker is None:
            return None
        peer = metadata["selected_window"]["kCGWindowNumber"]
        visible = {window["kCGWindowNumber"] for window in metadata["candidate_windows"]}
        if peer == original["window_number"] or original["window_number"] not in visible:
            raise RuntimeError("The original and peer player windows are not distinct and visible")
        if (
            command("get_property", "filename") != fixture.name
            or command("get_property", "pause") is not True
            or command("get_property", "time-pos") != original["position_seconds"]
        ):
            raise RuntimeError("Opening the peer changed the original paused player")
        return {"window_number": peer, "marker": marker, "capture": output.name}

    first = wait_for("the first frame in the new native player", player, observe)
    time.sleep(0.35)
    second = wait_for("the same frame in the new native player", player, observe)
    if first["window_number"] != second["window_number"]:
        raise RuntimeError("Capturing the native peer found a different window")
    if (
        abs(first["marker"]["x_fraction"] - original["marker"]["x_fraction"]) > 0.04
        or abs(second["marker"]["x_fraction"] - first["marker"]["x_fraction"]) > 0.01
    ):
        raise RuntimeError("The new player's visible fixture did not stay at its first frame")
    observation["native_peer"] = {
        "document": document.name, "original_window_number": original["window_number"],
        "initial_frame": first, "stable_frame": second,
    }


def verify_playback(
    executable, capture, fixture, evidence, work, *, open_in_new_window=False, check_work_area=False,
):
    endpoint = work / "mpv.sock"
    home = work / "home"
    write_profile(
        home, endpoint, open_in_new_window=open_in_new_window, check_work_area=check_work_area,
    )
    evidence.mkdir(parents=True, exist_ok=True)
    observation = {}
    with (evidence / "riina.log").open("wb") as log:
        with subprocess.Popen(
            [executable, "--no-stdin", fixture], env={**os.environ, "HOME": str(home)},
            stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
        ) as player:
            observation["pid"] = player.pid
            try:
                with connect_mpv(endpoint, time.monotonic() + 30) as ipc:
                    command = ipc.command
                    wait_for(
                        fixture.name, player,
                        lambda: command("get_property", "filename") == fixture.name
                        and isinstance(command("get_property", "time-pos"), (int, float)),
                    )
                    observation["mpv_version"] = command("get_property", "mpv-version")
                    initial = displayed_frame(
                        ipc, player, fixture, capture, evidence / "initial",
                        bounds_match=fills_work_area if check_work_area else None,
                        use_work_area=check_work_area,
                    )
                    observation["initial"] = initial
                    if check_work_area:
                        observation["initial_fits_work_area"] = True
                    if open_in_new_window:
                        verify_peer_document(ipc, player, fixture, capture, evidence, work, observation)
                    else:
                        command("set_property", "pause", False)
                        wait_for(
                            "the advancing playback clock", player,
                            lambda: command("get_property", "pause") is False
                            and command("get_property", "time-pos") > initial["position_seconds"] + 1.0,
                        )
                        command("set_property", "pause", True)
                        observation["advanced"] = displayed_frame(
                            ipc, player, fixture, capture, evidence / "advanced",
                            minimum_x=initial["marker"]["x_fraction"] + 0.06,
                        )
                        verify_fullscreen(ipc, player, fixture, capture, evidence, observation)
                        if command("get_property", "filename") != fixture.name:
                            raise RuntimeError("Playback switched fixtures")
                        verify_document_open(ipc, player, fixture, capture, evidence, work, observation)
            finally:
                observation["normal_exit"] = False
                try:
                    if player.poll() is None:
                        result = subprocess.run([capture, "--quit-riina", str(player.pid)], timeout=5)
                        observation["normal_exit"] = result.returncode == 0 and player.wait(timeout=10) == 0
                except (OSError, subprocess.TimeoutExpired) as error:
                    observation["quit_error"] = str(error)
                finally:
                    if player.poll() is None:
                        player.kill()
                        player.wait(timeout=5)
                    (evidence / "playback-observation.json").write_text(
                        json.dumps(observation, indent=2) + "\n", encoding="utf-8"
                    )
    if not observation["normal_exit"]:
        raise RuntimeError("Riina did not complete normal AppKit shutdown")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for argument in ("bundle", "capture", "fixture", "evidence"):
        parser.add_argument(argument, type=Path)
    parser.add_argument("--check-work-area", action="store_true",
                        help="Start with a 100 percent height and verify the decorated window fits")
    args = parser.parse_args()
    executable = args.bundle.resolve() / "Contents/MacOS/riina"
    capture = args.capture.resolve()
    fixture = args.fixture.resolve()
    evidence = args.evidence.resolve()
    evidence.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="riina-macos-smoke-", dir="/tmp") as work:
        root = Path(work).resolve()
        verify_playback(
            executable, capture, fixture, evidence, root / "reuse",
            check_work_area=args.check_work_area,
        )
        verify_playback(
            executable, capture, fixture, evidence / "new-window", root / "new",
            open_in_new_window=True,
        )


if __name__ == "__main__":
    main()
