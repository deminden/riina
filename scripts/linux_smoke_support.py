"""Shared setup, playback probes and evidence for isolated Linux desktop checks."""

from contextlib import contextmanager
from hashlib import file_digest
import json
import os
from pathlib import Path
import re
import shutil
import socket
import subprocess
import sys
import time


FIXTURE = Path(__file__).resolve().parents[1] / "tests/fixtures/moving-square.avi"
FIXTURE_SIZE = (320, 180)


def wait_for(description, check, process, *, timeout=30):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"Process {process.pid} exited with {process.returncode} during {description}")
        if result := check():
            return result
        time.sleep(0.10)
    raise RuntimeError(f"Timed out waiting for {description}")


@contextmanager
def launch(args, env, log):
    with log.open("wb") as stream:
        process = subprocess.Popen(args, env=env, stdin=subprocess.DEVNULL,
                                   stdout=stream, stderr=subprocess.STDOUT)
        try:
            yield process
        finally:
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()


def configure_workspace(workspace, *, desktop, scale=1):
    env = os.environ.copy()
    for key in ("WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DISPLAY", "SWAYSOCK", "I3SOCK",
                "XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"):
        env.pop(key, None)
    for key in ("config", "cache", "data", "state", "runtime"):
        directory = workspace / key
        directory.mkdir(mode=0o700)
        variable = "XDG_RUNTIME_DIR" if key == "runtime" else f"XDG_{key.upper()}_HOME"
        env[variable] = str(directory)
    env.update(
        GDK_BACKEND="wayland", WINIT_UNIX_BACKEND="wayland",
        XDG_CURRENT_DESKTOP=desktop, XDG_SESSION_TYPE="wayland", SLINT_SCALE_FACTOR=str(scale),
        WLR_BACKENDS="headless", WLR_HEADLESS_OUTPUTS="1", WLR_RENDERER="pixman",
        WLR_LIBINPUT_NO_DEVICES="1", LIBGL_ALWAYS_SOFTWARE="1", GALLIUM_DRIVER="llvmpipe",
        LANG="C.UTF-8", LANGUAGE="en", XKB_DEFAULT_LAYOUT="us",
    )
    config = workspace / "config/riina"
    config.mkdir()
    (config / "software-update.json").write_text('{"permission":"disabled","seen_launch":true}')
    (config / "preferences.json").write_text(json.dumps({
        "pause_when_open": True,
        "window_resize": {"timing": "never"},
        "unlock_window_aspect_ratio": True,
        "key_bindings": {"use_system_media_controls": False},
        "record_recent_files": False,
        "record_playback_history": False,
        "playlist_auto_add": False,
        "quit_when_no_opened_window": True,
        "thumbnail_preview": {"enabled": False},
        "advanced": {"enabled": True, "user_options": [
            {"name": "ao", "value": "null"},
            {"name": "input-ipc-server", "value": str(workspace / "mpv.sock")},
        ]},
    }))
    return env


def read_ppm(frame):
    header = re.match(rb"P6\s+(\d+)\s+(\d+)\s+255\s", frame)
    if header is None:
        raise RuntimeError("The desktop capture is missing its RGB header")
    width, height = map(int, header.groups())
    pixels = frame[header.end():]
    if width == 0 or height == 0 or len(pixels) != 3 * width * height:
        raise RuntimeError(f"Incomplete {width}x{height} desktop capture")
    return width, height, pixels


class PlaybackProbe:
    def __init__(self, process, env, ipc, evidence):
        self.process = process
        self.env = env
        self.ipc = ipc
        self.evidence = evidence

    def wait(self, description, check, *, timeout=30):
        return wait_for(description, check, self.process, timeout=timeout)

    def key(self, key, *, control=False):
        # Give the compositor time to attach each virtual keyboard before the key arrives.
        command = ["wtype", "-s", "200"]
        if control:
            # Slint tracks physical modifier presses as well as Wayland modifier state.
            command += ["-P", "Control_L", "-M", "ctrl", "-s", "60"]
        command += ["-P", key, "-s", "35", "-p", key]
        if control:
            command += ["-m", "ctrl", "-p", "Control_L"]
        subprocess.run(command + ["-s", "100"], env=self.env, check=True, timeout=5)

    def type_text(self, text):
        subprocess.run(["wtype", "-s", "200", "-d", "75", text],
                       env=self.env, check=True, timeout=5)

    def playback(self, *properties):
        # Query the exact player's private socket even when multiple windows are visible.
        try:
            return tuple(reply.get("data") for reply in self.mpv_requests(
                [("get_property", name) for name in properties], timeout=1))
        except OSError:
            return (None,) * len(properties)

    def mpv_command(self, *arguments):
        reply, = self.mpv_requests([arguments], timeout=4)
        if reply.get("error") != "success":
            raise RuntimeError(f"The private player rejected {arguments[0]!r}: {reply}")

    def mpv_requests(self, commands, *, timeout):
        with socket.socket(socket.AF_UNIX) as connection:
            connection.settimeout(timeout)
            connection.connect(str(self.ipc))
            requests = [json.dumps({"command": command, "request_id": index})
                        for index, command in enumerate(commands, start=1)]
            connection.sendall(("\n".join(requests) + "\n").encode())
            replies = {}
            with connection.makefile() as stream:
                for line in stream:
                    reply = json.loads(line)
                    request_id = reply.get("request_id", 0)
                    if 1 <= request_id <= len(requests):
                        replies[request_id] = reply
                        if len(replies) == len(requests):
                            break
            return tuple(replies.get(index, {}) for index in range(1, len(requests) + 1))

    def require_decoded_fixture(self, library):
        def decoded_fixture():
            filename, paused, video = self.playback("filename", "pause", "video-params")
            return ((filename, paused) == (FIXTURE.name, True) and video
                    and (video.get("w"), video.get("h")) == FIXTURE_SIZE)

        # A cold software renderer can take longer to start than an input or window action.
        self.wait("paused fixture to decode", decoded_fixture, timeout=60)
        self.require_engine(library)

    def require_engine(self, library):
        mappings = Path(f"/proc/{self.process.pid}/maps").read_text().splitlines()
        if not any(len(fields := line.split(maxsplit=5)) == 6 and fields[5] == str(library)
                   for line in mappings):
            raise RuntimeError(f"The player did not load the requested engine at {library}")


def stage_player(binary, library, workspace, evidence, *, media=FIXTURE):
    for path in (binary, library, media):
        if not path.is_file():
            raise RuntimeError(f"Missing file: {path}")
    fixture = workspace / media.name
    shutil.copyfile(media, fixture)
    player = workspace / "riina"
    try:
        os.link(binary, player)
    except OSError:
        shutil.copy2(binary, player)
    (workspace / "libmpv.so.2").symlink_to(library)
    with (evidence / "identity.txt").open("w") as record:
        print(" ".join(os.uname()), file=record)
        for path, label in ((player, binary), (library, library), (fixture, media)):
            with path.open("rb") as stream:
                print(f"{file_digest(stream, 'sha256').hexdigest()}  {label}", file=record)
    return player, fixture


def run_on_private_bus(script, arguments):
    if os.environ.get("RIINA_PRIVATE_WAYLAND_BUS") == "1":
        return None
    env = dict(os.environ, RIINA_PRIVATE_WAYLAND_BUS="1")
    env.pop("XDG_RUNTIME_DIR", None)
    return subprocess.call(["dbus-run-session", "--", sys.executable, script, *arguments], env=env)
