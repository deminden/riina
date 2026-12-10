"""Check an existing Riina binary on an authenticated, isolated X11 desktop."""

import argparse
from contextlib import ExitStack
import os
from pathlib import Path
import re
from runpy import run_path
import shlex
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
from types import SimpleNamespace


SCRIPT = Path(__file__).resolve()
desktop = SimpleNamespace(**run_path(str(SCRIPT.with_name("smoke-linux-wayland.py"))))


class X11Check(desktop.DesktopCheck):
    def __init__(self, process, env, ipc, evidence, capture_tool):
        super().__init__(process, env, ipc, evidence)
        self.capture_tool = capture_tool

    def x11(self, *args, check=True):
        return subprocess.run(list(map(str, args)), env=self.env, check=check,
                              capture_output=True, text=True, timeout=5).stdout

    def player_view(self, title=None):
        name = desktop.FIXTURE.stem if title is None else title
        windows = self.x11("xdotool", "search", "--onlyvisible", "--all", "--pid",
                           self.process.pid, "--name", re.escape(name), check=False).split()
        return windows[0] if windows else None

    def player_views(self):
        return self.x11("xdotool", "search", "--onlyvisible", "--pid", self.process.pid,
                        check=False).split()

    def window_id(self, view):
        return view

    def window_title(self, view):
        return self.x11("xdotool", "getwindowname", view, check=False).strip()

    def is_focused(self, view):
        return self.x11("xdotool", "getactivewindow", check=False).strip() == view

    def resize_client(self, view, width, height):
        if self.geometry(view)[2:] != (width, height):
            self.x11("xdotool", "windowsize", "--sync", view, width, height)

    def move_client(self, view, x, y):
        if self.geometry(view)[:2] == (x, y):
            return
        properties = self.x11("xprop", "-id", view, "_NET_FRAME_EXTENTS")
        left, _, top, _ = map(int, properties.split("=", 1)[1].split(","))
        self.x11("xdotool", "windowmove", "--sync", view, x - left, y - top)

    def focus_window(self, view):
        self.x11("xdotool", "windowactivate", "--sync", view)

    def dismiss_window(self, view):
        self.focus_window(view)
        self.key("Alt_L+F4")

    def geometry(self, window):
        info = self.x11("xwininfo", "-id", window)
        fields = ("Absolute upper-left X", "Absolute upper-left Y", "Width", "Height")
        return tuple(int(re.search(rf"{name}:\s+(-?\d+)", info).group(1)) for name in fields)

    def view_at(self, initial, bounds, fullscreen):
        view = self.player_view()
        if view != initial or self.geometry(view) != bounds:
            return None
        states = self.x11("xprop", "-id", view, "_NET_WM_STATE")
        if self.is_focused(view) and ("_NET_WM_STATE_FULLSCREEN" in states) == fullscreen:
            return view
        return None

    def key(self, key):
        self.x11("xdotool", "key", key)

    def type_text(self, text):
        self.x11("xdotool", "type", "--clearmodifiers", "--delay", 75, text)

    def desktop_frame(self):
        return subprocess.check_output([self.capture_tool], env=self.env, timeout=5)

    def verify_fixture(self, library):
        self.require_decoded_fixture(library)
        player = self.wait("visible X11 player", self.player_view)
        self.focus_window(player)
        return self.wait("focused player at the fixture's initial size", lambda: (
            self.player_view() == player and self.geometry(player)[2:] == desktop.FIXTURE_SIZE
            and self.is_focused(player) and player
        ))

    def position_player(self, initial):
        self.resize_client(initial, *desktop.WINDOW)
        self.x11("xdotool", "windowmove", "--sync", initial, *desktop.POSITION)
        return self.wait("resized X11 player", lambda: (
            self.player_view() == initial and self.geometry(initial)[2:] == desktop.WINDOW
            and self.is_focused(initial) and initial
        ))

    def close_player(self, view):
        self.dismiss_window(view)
        if self.process.wait(timeout=10) != 0 or self.player_view() is not None:
            raise RuntimeError("The X11 player did not close normally")


def run_on_private_display(binary, library, evidence, workspace, scenario_name, playlist_end):
    expected_authority = workspace / "xauthority"
    if not os.environ.get("DISPLAY") or os.environ.get("XAUTHORITY") != str(expected_authority):
        raise RuntimeError("An authenticated private Xvfb display is required")

    with ExitStack() as processes:
        env = os.environ.copy()
        manager = processes.enter_context(desktop.launch(
            ["openbox"], env, evidence / "window-manager.log"))

        def manager_ready():
            try:
                result = subprocess.run(["xprop", "-root", "_NET_SUPPORTING_WM_CHECK"], env=env,
                                        capture_output=True, text=True, timeout=2)
            except subprocess.TimeoutExpired:
                return False
            return result.returncode == 0 and "window id" in result.stdout

        desktop.wait_for("X11 window manager", manager_ready, manager)
        player, fixture = desktop.stage_player(binary, library, workspace, evidence)
        media = [fixture]
        scenario = None
        if scenario_name == "accessibility":
            from wayland_smoke_accessibility import AccessibilityCheck

            scenario = AccessibilityCheck(workspace, fixture)
        elif scenario_name == "playlist-transfer":
            from x11_playlist_transfer import PlaylistTransfer

            scenario = PlaylistTransfer(workspace, fixture)
            media = scenario.arguments
        elif scenario_name == "timeline-bounds":
            from linux_smoke_timeline_bounds import TimelineBoundsCheck

            scenario = TimelineBoundsCheck(workspace, desktop.ppm_pixels, desktop.OUTPUT[0])
        elif scenario_name == "window-pause":
            from x11_window_pause import WindowPauseCheck

            scenario = WindowPauseCheck(workspace, fixture)
        elif scenario_name == "startup-smoke":
            from linux_smoke_startup import StartupSmokeCheck

            scenario = StartupSmokeCheck(workspace, fixture, env)
        elif playlist_end:
            from linux_smoke_playlist_end import PlaylistEndCheck

            scenario = PlaylistEndCheck(workspace, fixture, policy=playlist_end)
        process = processes.enter_context(desktop.launch(
            [player, "--no-stdin", *media], env, evidence / "riina.log"))
        check = X11Check(process, env, workspace / "mpv.sock", evidence, workspace / "capture")
        try:
            if scenario is not None:
                scenario.verify(check, library)
            else:
                check.verify(library)
        except (RuntimeError, ValueError, subprocess.SubprocessError):
            try:
                (evidence / "failure.ppm").write_bytes(check.desktop_frame())
            except (OSError, subprocess.SubprocessError) as error:
                print(f"X11 diagnostic capture failed: {error}", file=sys.stderr)
            raise


def smoke(binary, library, evidence, scenario_name, playlist_end):
    for tool in ("dbus-run-session", "xvfb-run", "Xvfb", "xauth", "openbox", "xprop",
                 "xdotool", "xwininfo", "cc", "pkg-config"):
        if not shutil.which(tool):
            raise RuntimeError(f"Missing X11 smoke tool on PATH: {tool}")
    if not binary.is_file() or not library.is_file():
        raise RuntimeError("The existing Riina executable and libmpv library are required")
    evidence.mkdir()
    with TemporaryDirectory(prefix="riina-x11-") as temporary:
        workspace = Path(temporary)
        env, _ = desktop.configure(workspace)
        env.pop("XAUTHORITY", None)
        env.update(GDK_BACKEND="x11", WINIT_UNIX_BACKEND="x11",
                   XDG_CURRENT_DESKTOP="Openbox", XDG_SESSION_TYPE="x11")
        authority = workspace / "xauthority"
        authority.touch(mode=0o600)
        flags = subprocess.check_output(["pkg-config", "--cflags", "--libs", "x11"],
                                       env=env, text=True, timeout=10)
        subprocess.run(["cc", "-O2", "-Wall", "-Wextra", "-Werror",
                        SCRIPT.with_name("capture-x11-smoke.c"), "-o", workspace / "capture",
                        *shlex.split(flags)], env=env, check=True, timeout=30)
        arguments = ["dbus-run-session", "--", "xvfb-run", "-a", "-f", authority,
                     "-e", evidence / "xvfb.log", "-s", "-screen 0 1280x800x24 -nolisten tcp",
                     sys.executable, SCRIPT, binary, library, evidence, "--private-display", workspace]
        if scenario_name is not None:
            arguments.append(f"--{scenario_name}")
        if playlist_end is not None:
            arguments.extend(("--playlist-end", playlist_end))
        subprocess.run(arguments, env=env, check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="already-built Linux Riina executable")
    parser.add_argument("libmpv", type=Path, help="exact libmpv shared library to use")
    parser.add_argument("evidence", type=Path, help="new directory for captures, hashes and logs")
    scenarios = parser.add_mutually_exclusive_group()
    scenarios.add_argument("--accessibility", action="store_const", const="accessibility", dest="scenario",
                           help="check Quick Settings and Playback History")
    scenarios.add_argument("--playlist-transfer", action="store_const", const="playlist-transfer", dest="scenario",
                           help="drag playlist rows between two windows in one process")
    scenarios.add_argument("--timeline-bounds", action="store_const", const="timeline-bounds", dest="scenario",
                           help="compare painted and accessible timeline bounds across client resizing")
    scenarios.add_argument("--window-pause", action="store_const", const="window-pause", dest="scenario",
                           help="check focus, minimize, and media replacement while automatically paused")
    scenarios.add_argument("--startup-smoke", action="store_const", const="startup-smoke", dest="scenario",
                           help="run the player's own start-up smoke and validate its report")
    scenarios.add_argument("--playlist-end", choices=("advance", "hold", "close"),
                           help="verify the final frame, Play restart and playlist end policy")
    parser.add_argument("--private-display", type=Path, help=argparse.SUPPRESS)
    args = parser.parse_args()
    binary, library, evidence = (path.resolve() for path in (args.binary, args.libmpv, args.evidence))
    try:
        if args.private_display is None:
            smoke(binary, library, evidence, args.scenario, args.playlist_end)
        else:
            run_on_private_display(binary, library, evidence, args.private_display, args.scenario, args.playlist_end)
    except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(1, f"X11 smoke check failed: {error}\n")


if __name__ == "__main__":
    main()
