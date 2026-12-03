"""Check an existing Riina binary on an isolated, software-rendered Wayland desktop."""

import argparse
from contextlib import contextmanager, ExitStack
from hashlib import file_digest
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
from tempfile import TemporaryDirectory
import time


FIXTURE = Path(__file__).resolve().parents[1] / "tests/fixtures/moving-square.avi"
FIXTURE_SIZE = (320, 180)
OUTPUT = (1280, 800)
WINDOW = (720, 440)
POSITION = (280, 180)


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


def configure(workspace, *, scale=1):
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
        XDG_CURRENT_DESKTOP="sway", XDG_SESSION_TYPE="wayland", SLINT_SCALE_FACTOR=str(scale),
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
    sway_config = workspace / "sway.conf"
    sway_config.write_text(
        f'xwayland disable\noutput HEADLESS-1 mode 1280x800 position 0 0 scale {scale}\n'
        'default_border none\ndefault_floating_border none\nfor_window [app_id=".*"] floating enable\n'
    )
    return env, sway_config


def player_geometry(view):
    outer, client = view["rect"], view["window_rect"]
    return outer["x"] + client["x"], outer["y"] + client["y"], client["width"], client["height"]


def ppm_pixels(frame):
    magic, size, maximum, pixels = frame.split(b"\n", 3)
    width, height = (int(value) for value in size.split())
    if (magic, maximum, (width, height)) != (b"P6", b"255", OUTPUT) or len(pixels) != width * height * 3:
        raise RuntimeError("Expected a complete 1280 × 800 RGB desktop capture")
    return pixels


def amber_centroid(frame, geometry):
    pixels = ppm_pixels(frame)
    width, height = OUTPUT
    left, top, w, h = geometry
    if not (w > 0 and h > 0 and 0 <= left <= width - w and 0 <= top <= height - h):
        return None
    absolute_x = count = 0
    for y in range(top + h // 3, top + h * 2 // 3, 5):
        for x in range(left + w // 12, left + w * 11 // 12, 5):
            offset = (y * width + x) * 3
            red, green, blue = pixels[offset:offset + 3]
            if red >= 205 and 125 <= green <= 220 and blue <= 123:
                count += 1
                absolute_x += x
    if count >= max(24, int(w * h * 0.00032)):
        return (absolute_x / count - left) / w
    return None


class DesktopCheck:
    geometry = staticmethod(player_geometry)

    def __init__(self, process, env, ipc, evidence):
        self.process = process
        self.env = env
        self.ipc = ipc
        self.evidence = evidence

    def wait(self, description, check, *, timeout=30):
        return wait_for(description, check, self.process, timeout=timeout)

    def sway(self, *args):
        return json.loads(subprocess.check_output(["swaymsg", "-r", *args], env=self.env, timeout=5))

    def player_views(self):
        pending = [self.sway("-t", "get_tree")]
        while pending:
            view = pending.pop()
            if view.get("pid") == self.process.pid and view.get("shell") == "xdg_shell":
                yield view
            pending.extend(view["nodes"] + view["floating_nodes"])

    def player_view(self, title=None):
        return next((view for view in self.player_views()
                     if title is None or view.get("name") == title), None)

    def window_by_id(self, window_id):
        return next((view for view in self.player_views() if self.window_id(view) == window_id), None)

    def manage(self, view, action):
        results = self.sway(f"[con_id={view['id']}] {action}")
        if not results or not all(result["success"] for result in results):
            raise RuntimeError(f"Sway command {action!r} failed: {results}")

    def window_id(self, view):
        return view["id"]

    def window_title(self, view):
        return view["name"]

    def is_focused(self, view):
        return view["focused"]

    def resize_client(self, view, width, height):
        self.manage(view, f"resize set width {width} px height {height} px")

    def move_client(self, view, x, y):
        self.manage(view, f"move position {x} px {y} px")

    def focus_window(self, view):
        self.manage(view, "focus")

    def dismiss_window(self, view):
        self.manage(view, "kill")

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
        # Query through the exact player's private socket; keyboard input still goes through Wayland.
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

    def capture(self, view, name, accepts=None):
        if view is None:
            return None
        frame = self.desktop_frame()
        centroid = amber_centroid(frame, self.geometry(view))
        if centroid is not None and (accepts is None or accepts(centroid)):
            (self.evidence / f"{name}.ppm").write_bytes(frame)
            print(f"{name}: 1280 × 800 desktop, video marker at x={centroid:.3f}", flush=True)
            return centroid
        return None

    def desktop_frame(self):
        return subprocess.check_output(["grim", "-o", "HEADLESS-1", "-t", "ppm", "-"],
                                       env=self.env, timeout=8)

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

    def verify_fixture(self, library):
        self.require_decoded_fixture(library)
        initial = self.wait("native Wayland player window", self.player_view)
        self.manage(initial, "focus")

        # Wait for the startup configure to reach the fixture's normal window,
        # so the first input and capture do not target the provisional bounds.
        since = time.monotonic()

        def settled():
            nonlocal since
            view = self.player_view()
            now = time.monotonic()
            if not (view and view["id"] == initial["id"] and view["focused"]
                    and player_geometry(view)[2:] == FIXTURE_SIZE):
                since = now
                return None
            return view if now - since >= 1.0 else None

        return self.wait("focused player at the fixture's initial size", settled)

    def position_player(self, initial):
        self.resize_client(initial, *WINDOW)

        def sized_player():
            view = self.player_view()
            return view if view and view["id"] == initial["id"] and player_geometry(view)[2:] == WINDOW else None

        resized = self.wait("resized player client", sized_player)
        self.move_client(resized, *POSITION)
        self.focus_window(resized)
        return self.wait("positioned and focused player", lambda: self.view_at(resized, (*POSITION, *WINDOW), False))

    def view_at(self, initial, geometry, fullscreen):
        view = self.player_view()
        if (view and view["id"] == initial["id"] and view["focused"]
                and bool(view["fullscreen_mode"]) == fullscreen and player_geometry(view) == geometry):
            return view
        return None

    def close_player(self, view):
        self.dismiss_window(view)
        if self.process.wait(timeout=10) != 0:
            raise RuntimeError(f"Riina exited with status {self.process.returncode}")
        if self.player_view() is not None:
            raise RuntimeError("The compositor retained a player surface after application exit")

    def verify(self, library):
        initial = self.verify_fixture(library)
        before = self.wait("first visible frame", lambda: self.capture(self.player_view(), "initial"))
        start, = self.playback("time-pos")
        if start is None:
            raise RuntimeError("The decoded fixture has no playback position")
        self.key("space")

        def playing_ahead():
            paused, position = self.playback("pause", "time-pos")
            return paused is False and position is not None and position > start + 1.0

        self.wait("keyboard playback and advancing time", playing_ahead)
        self.key("space")

        def paused_position():
            paused, position = self.playback("pause", "time-pos")
            return position if paused is True else None

        position = self.wait("keyboard pause", paused_position)
        after = self.wait("visibly advanced frame",
                          lambda: self.capture(self.player_view(), "advanced", lambda x: x > before + 0.06))

        # A startup resize can arrive after the first decoded frame. Drive the
        # desktop resize after confirming playback has advanced on this window.
        normal = self.position_player(initial)
        windowed = self.geometry(normal)
        windowed_x = self.wait("visible resized frame",
                               lambda: self.capture(normal, "windowed", lambda x: abs(x - after) < 0.10))

        def matches_frame(x):
            return abs(x - windowed_x) < 0.05

        self.key("f")
        full = self.wait("fullscreen bounds on the same player",
                         lambda: self.view_at(initial, (0, 0, *OUTPUT), True))
        self.wait("fullscreen frame", lambda: self.capture(full, "fullscreen", matches_frame))
        self.key("Escape")
        restored = self.wait("restored position and size", lambda: self.view_at(initial, windowed, False))
        self.wait("restored frame", lambda: self.capture(restored, "restored", matches_frame))
        if self.playback("filename", "pause", "time-pos") != (FIXTURE.name, True, position):
            raise RuntimeError("Fullscreen round trip changed the paused media or position")
        self.close_player(restored)
        print(f"Playback, fullscreen restoration and normal close passed for PID {self.process.pid}")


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


def smoke(binary, library, evidence, *, contrast=None, system_theme=False, accessibility=None,
          recent_privacy=None, desktop_artwork=False, music_reference=None, screenshot_clipboard=False,
          key_profile=False, live_timeline=False, timeline_bounds=False, duplicate_open=False,
          playlist_end=None):
    for executable in ("sway", "swaymsg", "wtype", "grim"):
        if not shutil.which(executable):
            raise RuntimeError(f"Missing tool on PATH: {executable}")
    with TemporaryDirectory(prefix="riina-wayland-") as directory, ExitStack() as processes:
        workspace = Path(directory)
        player, fixture = stage_player(binary, library, workspace, evidence, media=music_reference or FIXTURE)
        env, sway_config = configure(workspace, scale=2 if music_reference else 1)
        appearance = None
        scenario = None
        player_env = {}
        if contrast or system_theme:
            from wayland_smoke_contrast import AppearanceCheck

            theme = "system" if system_theme else contrast
            appearance = AppearanceCheck(workspace, env, evidence, processes, launch, wait_for, theme)
        elif accessibility:
            from wayland_smoke_accessibility import AccessibilityCheck

            scenario = AccessibilityCheck(workspace, fixture, open_from_menu=True,
                                          settings_at_leading=accessibility == "leading")
        elif recent_privacy:
            from wayland_smoke_recent_privacy import RecentPrivacyCheck

            scenario = RecentPrivacyCheck(workspace, fixture, env, recent_privacy)
            player_env = scenario.player_environment
        elif desktop_artwork:
            from wayland_smoke_desktop_artwork import DesktopArtworkCheck

            scenario = DesktopArtworkCheck(workspace, env, fixture, FIXTURE.parent)
        elif music_reference:
            from wayland_smoke_music_reference import MusicReferenceCheck

            scenario = MusicReferenceCheck(workspace, fixture)
        elif screenshot_clipboard:
            from wayland_smoke_screenshot import ScreenshotClipboardCheck

            scenario = ScreenshotClipboardCheck(workspace)
            player_env = scenario.player_environment
        elif key_profile:
            from wayland_smoke_key_profile import KeyProfileCheck

            scenario = KeyProfileCheck(workspace)
        elif live_timeline:
            from wayland_smoke_live_timeline import LiveTimelineCheck

            scenario = LiveTimelineCheck(fixture)
        elif timeline_bounds:
            from linux_smoke_timeline_bounds import TimelineBoundsCheck

            scenario = TimelineBoundsCheck(workspace, ppm_pixels, OUTPUT[0])
        elif duplicate_open:
            from wayland_smoke_duplicate_open import DuplicateOpenCheck

            scenario = DuplicateOpenCheck(workspace, player, fixture)
        elif playlist_end:
            from linux_smoke_playlist_end import PlaylistEndCheck

            scenario = PlaylistEndCheck(workspace, fixture, policy=playlist_end)

        compositor = processes.enter_context(launch(["sway", "-c", sway_config], env, evidence / "sway.log"))

        def compositor_sockets():
            runtime = workspace / "runtime"
            wayland = next((path for path in runtime.glob("wayland-*") if path.is_socket()), None)
            ipc = next((path for path in runtime.glob("sway-ipc.*.sock") if path.is_socket()), None)
            return (wayland.name, str(ipc)) if wayland and ipc else None

        env["WAYLAND_DISPLAY"], env["SWAYSOCK"] = wait_for("private Wayland and Sway sockets",
                                                          compositor_sockets, compositor)
        if scenario is not None:
            # Keep a keyboard on the headless seat between individual wtype commands.
            processes.enter_context(launch(["wtype", "-s", "900000"], env, evidence / "keyboard.log"))
        process = processes.enter_context(launch([player, "--no-stdin", fixture],
                                                 env | player_env, evidence / "riina.log"))
        check = DesktopCheck(process, env, workspace / "mpv.sock", evidence)
        try:
            if appearance is not None:
                appearance.verify(check, library, ppm_pixels, OUTPUT[0], player_geometry)
            elif scenario is not None:
                scenario.verify(check, library)
            else:
                check.verify(library)
        except (RuntimeError, ValueError, subprocess.SubprocessError):
            with (evidence / "failure.ppm").open("wb") as frame:
                try:
                    subprocess.run(["grim", "-o", "HEADLESS-1", "-t", "ppm", "-"], env=env,
                                   stdout=frame, check=False, timeout=8)
                except (OSError, subprocess.SubprocessError) as error:
                    print(f"Diagnostic capture failed: {error}", file=sys.stderr)
            raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="already-built Linux Riina executable")
    parser.add_argument("libmpv", type=Path, help="exact libmpv shared library to use")
    parser.add_argument("evidence", type=Path, help="new directory for captures, hashes and logs")
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--contrast", nargs="?", const="dark", choices=("dark", "light"),
                       help="check the menu, controller and settings portal restart in the chosen theme")
    modes.add_argument("--system-theme", action="store_true",
                       help="check the System theme on live settings changes and portal restart")
    modes.add_argument("--accessibility", nargs="?", const="trailing", choices=("trailing", "leading"),
                       help="exercise Quick Settings and History with AT-SPI, optionally on the leading side")
    modes.add_argument("--recent-privacy", choices=("keyfile", "dconf"),
                       help="verify live desktop recent-file privacy on the selected settings backend")
    modes.add_argument("--desktop-artwork", action="store_true", help="verify MPRIS transport and artwork")
    modes.add_argument("--music-reference", type=Path, metavar="GIF",
                       help="capture the REF-22 compact window with matching frame and clock labels")
    modes.add_argument("--screenshot-clipboard", action="store_true",
                       help="verify clipboard-only screenshot decoding and temporary file cleanup")
    modes.add_argument("--key-profile", action="store_true",
                       help="verify custom playback shortcuts and fixed application commands")
    modes.add_argument("--live-timeline", action="store_true",
                       help="verify playback and timeline controls around a non-seekable stream")
    modes.add_argument("--timeline-bounds", action="store_true",
                       help="compare painted and accessible timeline bounds across client resizing")
    modes.add_argument("--duplicate-open", action="store_true",
                       help="verify that repeated desktop opens share a pending load")
    modes.add_argument("--playlist-end", choices=("advance", "hold", "close"),
                       help="verify the final frame, Play restart and playlist end policy")
    args = parser.parse_args()
    if sys.platform != "linux" or os.geteuid() == 0:
        parser.error("run as a non-root Linux user")
    try:
        if os.environ.get("RIINA_PRIVATE_WAYLAND_BUS") != "1":
            env = dict(os.environ, RIINA_PRIVATE_WAYLAND_BUS="1")
            env.pop("XDG_RUNTIME_DIR", None)
            return subprocess.call(["dbus-run-session", "--", sys.executable, __file__, *sys.argv[1:]], env=env)
        evidence = args.evidence.resolve()
        evidence.mkdir(parents=True)
        music_reference = args.music_reference.resolve(strict=True) if args.music_reference else None
        smoke(args.binary.resolve(strict=True), args.libmpv.resolve(strict=True), evidence,
              contrast=args.contrast, system_theme=args.system_theme, accessibility=args.accessibility,
              recent_privacy=args.recent_privacy, desktop_artwork=args.desktop_artwork,
              music_reference=music_reference, screenshot_clipboard=args.screenshot_clipboard,
              key_profile=args.key_profile, live_timeline=args.live_timeline,
              timeline_bounds=args.timeline_bounds, duplicate_open=args.duplicate_open,
              playlist_end=args.playlist_end)
    except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(1, f"{error}\nEvidence directory: {args.evidence}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
