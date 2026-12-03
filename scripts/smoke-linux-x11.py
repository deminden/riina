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

    def player_view(self):
        windows = self.x11("xdotool", "search", "--onlyvisible", "--all", "--pid",
                           self.process.pid, "--name", desktop.FIXTURE.stem, check=False).split()
        return windows[0] if windows else None

    def geometry(self, window):
        info = self.x11("xwininfo", "-id", window)
        fields = ("Absolute upper-left X", "Absolute upper-left Y", "Width", "Height")
        return tuple(int(re.search(rf"{name}:\s+(-?\d+)", info).group(1)) for name in fields)

    def view_at(self, initial, bounds, fullscreen):
        view = self.player_view()
        if view != initial or self.geometry(view) != bounds:
            return None
        active = self.x11("xdotool", "getactivewindow", check=False).strip()
        states = self.x11("xprop", "-id", view, "_NET_WM_STATE")
        if active == view and ("_NET_WM_STATE_FULLSCREEN" in states) == fullscreen:
            return view
        return None

    def key(self, key):
        self.x11("xdotool", "key", key)

    def desktop_frame(self):
        return subprocess.check_output([self.capture_tool], env=self.env, timeout=5)

    def verify_fixture(self, library):
        self.require_decoded_fixture(library)
        player = self.wait("visible X11 player", self.player_view)
        self.x11("xdotool", "windowactivate", "--sync", player)
        return self.wait("focused player at the fixture's initial size", lambda: (
            self.player_view() == player and self.geometry(player)[2:] == desktop.FIXTURE_SIZE
            and self.x11("xdotool", "getactivewindow", check=False).strip() == player and player
        ))

    def position_player(self, initial):
        self.x11("xdotool", "windowsize", "--sync", initial, *desktop.WINDOW)
        self.x11("xdotool", "windowmove", "--sync", initial, *desktop.POSITION)
        return self.wait("resized X11 player", lambda: (
            self.player_view() == initial and self.geometry(initial)[2:] == desktop.WINDOW
            and self.x11("xdotool", "getactivewindow", check=False).strip() == initial and initial
        ))

    def close_player(self, view):
        self.x11("xdotool", "windowactivate", "--sync", view)
        self.key("Alt_L+F4")
        if self.process.wait(timeout=10) != 0 or self.player_view() is not None:
            raise RuntimeError("The X11 player did not close normally")


def run_on_private_display(binary, library, evidence, workspace):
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
        process = processes.enter_context(desktop.launch(
            [player, "--no-stdin", fixture], env, evidence / "riina.log"))
        check = X11Check(process, env, workspace / "mpv.sock", evidence, workspace / "capture")
        try:
            check.verify(library)
        except (RuntimeError, ValueError, subprocess.SubprocessError):
            try:
                (evidence / "failure.ppm").write_bytes(check.desktop_frame())
            except (OSError, subprocess.SubprocessError) as error:
                print(f"X11 diagnostic capture failed: {error}", file=sys.stderr)
            raise


def smoke(binary, library, evidence):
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
        subprocess.run(["dbus-run-session", "--", "xvfb-run", "-a", "-f", authority,
                        "-e", evidence / "xvfb.log", "-s", "-screen 0 1280x800x24 -nolisten tcp",
                        sys.executable, SCRIPT, binary, library, evidence, "--private-display", workspace],
                       env=env, check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="already-built Linux Riina executable")
    parser.add_argument("libmpv", type=Path, help="exact libmpv shared library to use")
    parser.add_argument("evidence", type=Path, help="new directory for captures, hashes and logs")
    parser.add_argument("--private-display", type=Path, help=argparse.SUPPRESS)
    args = parser.parse_args()
    binary, library, evidence = (path.resolve() for path in (args.binary, args.libmpv, args.evidence))
    try:
        if args.private_display is None:
            smoke(binary, library, evidence)
        else:
            run_on_private_display(binary, library, evidence, args.private_display)
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        parser.exit(1, f"X11 smoke check failed: {error}\n")


if __name__ == "__main__":
    main()
