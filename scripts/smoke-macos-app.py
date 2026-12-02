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


def write_profile(home, endpoint):
    profile = home / "Library/Application Support/riina"
    profile.mkdir(parents=True)
    (profile / "software-update.json").write_text(
        '{"permission":"disabled","seen_launch":true}', encoding="utf-8"
    )
    (profile / "preferences.json").write_text(
        json.dumps({
            "pause_when_open": True,
            "record_recent_files": False,
            "record_playback_history": False,
            "allow_multiple_windows": False,
            "playlist_auto_add": False,
            "thumbnail_preview": {"enabled": False},
            "advanced": {"enabled": True, "user_options": [
                {"name": "ao", "value": "null"},
                {"name": "input-ipc-server", "value": str(endpoint)},
            ]},
        }),
        encoding="utf-8",
    )


def same_bounds(left, right):
    return all(abs(left[axis] - right[axis]) <= 2.0 for axis in ("X", "Y", "Width", "Height"))


def displayed_frame(ipc, player, fixture, capture, output, minimum_x=0.0, *, bounds_match=None):
    command = ipc.command
    frame = 0

    def observe():
        nonlocal frame
        position = command("get_property", "time-pos")
        if command("get_property", "pause") is not True:
            return None
        frame += 1
        attempt = output / f"capture-{frame:02}"
        subprocess.run(
            [capture, attempt, fixture.stem, "--riina-pid", str(player.pid)],
            check=True,
            timeout=20,
        )
        metadata = json.loads((attempt / "capture-metadata.json").read_text(encoding="utf-8"))
        marker = metadata.get("video_marker")
        captured_window = metadata["selected_window"]
        bounds = captured_window["kCGWindowBounds"]
        if bounds_match is not None and not bounds_match(bounds, metadata["display_bounds"]):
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


def verify_document_open(ipc, player, fixture, capture, evidence, work, observation):
    documents = (work / f"01 Native # file{fixture.suffix}", work / f"02 Native % file{fixture.suffix}")
    for path in documents:
        shutil.copyfile(fixture, path)
    subprocess.run([capture, "--open-riina", str(player.pid), *documents], check=True, timeout=15)

    command = ipc.command

    def observe():
        playlist = command("get_property", "playlist")
        if not isinstance(playlist, list) or len(playlist) != len(documents):
            return None
        queued = tuple(Path(item["filename"]).resolve() for item in playlist)
        return (queued == documents and command("get_property", "filename") == documents[0].name
                and command("get_property", "pause") is True)

    wait_for("two native documents in the paused player", player, observe)
    frame = displayed_frame(ipc, player, documents[0], capture, evidence / "native-documents")
    if frame["window_number"] != observation["restored"]["window_number"]:
        raise RuntimeError("Native document delivery opened a different window")
    if not observe():
        raise RuntimeError("The document queue changed during capture")
    observation["native_documents"] = {"queue": [document.name for document in documents], **frame}


def verify_playback(executable, capture, fixture, evidence, work):
    endpoint = work / "mpv.sock"
    home = work / "home"
    write_profile(home, endpoint)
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
                    initial = displayed_frame(ipc, player, fixture, capture, evidence / "initial")
                    observation["initial"] = initial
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
    args = parser.parse_args()
    executable = args.bundle.resolve() / "Contents/MacOS/riina"
    capture = args.capture.resolve()
    fixture = args.fixture.resolve()
    evidence = args.evidence.resolve()
    evidence.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="riina-macos-smoke-", dir="/tmp") as work:
        verify_playback(executable, capture, fixture, evidence, Path(work).resolve())


if __name__ == "__main__":
    main()
