"""Verify Linux desktop document activation on an isolated Labwc compositor."""

import argparse
from contextlib import ExitStack
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

from linux_smoke_support import (
    PlaybackProbe, configure_workspace, launch, read_ppm, run_on_private_bus, stage_player, wait_for,
)
from wayland_smoke_accessibility import Accessibility
from wayland_smoke_duplicate_open import DuplicateOpenCheck, hold_document


LAUNCHER = "Desktop document launcher"
STREAM_PLAYER = "delayed.avi — riina"
ACTIVATION = re.compile(r'xdg_activation_v1#\d+\.activate\("([^"\n]+)", (wl_surface#\d+)\)')


def launch_document(desktop, path, status):
    import gi

    gi.require_version("Gtk", "3.0")
    from gi.repository import Gdk, Gio, Gtk

    def open_from_key(_window, event):
        if event.keyval != Gdk.KEY_Return:
            return False
        # GDK derives the compositor token from this launcher and its input serial.
        context = Gdk.Display.get_default().get_app_launch_context()
        context.set_timestamp(event.time)
        context.unsetenv("XDG_ACTIVATION_TOKEN")
        app = Gio.DesktopAppInfo.new_from_filename(str(desktop))
        launched = app.launch([Gio.File.new_for_path(str(path))], context)
        status.write_text("launched" if launched else "failed")
        return True

    window = Gtk.Window(title=LAUNCHER)
    window.set_default_size(360, 140)
    window.add(Gtk.Label(label="Press Enter to open the delayed clip"))
    window.connect("key-press-event", open_from_key)
    window.connect("destroy", Gtk.main_quit)
    window.show_all()
    Gtk.main()


class LabwcProbe(PlaybackProbe):
    def toplevel(self, action, *filters):
        return subprocess.run(["wlrctl", "toplevel", action, *filters],
                              env=self.env, text=True, capture_output=True, timeout=6)

    def window(self, title, *, active=False):
        filters = [f"title:{title}"]
        if active:
            filters.append("state:active")
        return self.toplevel("find", *filters).returncode == 0

    def control(self, action, title):
        result = self.toplevel(action, f"title:{title}")
        if result.returncode:
            raise RuntimeError(f"Could not {action} {title}: {result.stderr}")

    def players(self):
        snapshot = self.toplevel("list")
        if snapshot.returncode:
            raise RuntimeError(snapshot.stderr)
        return sorted(line for line in snapshot.stdout.splitlines()
                      if "riina" in line and "Open URL" not in line)

    def capture_player(self):
        frame = subprocess.check_output(["grim", "-t", "ppm", "-"], env=self.env, timeout=8)
        width, height, pixels = read_ppm(frame)
        amber = sum(red > 208 and 132 < green < 220 and blue < 110
                    for red, green, blue in zip(pixels[::3], pixels[1::3], pixels[2::3]))
        if amber < 400:
            raise RuntimeError(f"Missing the fixture's amber video marker in {width}x{height} capture")
        (self.evidence / "activated-player.ppm").write_bytes(frame)
        print(f"Activated player: {width}x{height}, {amber} amber video pixels", flush=True)

    def register_launcher(self, workspace, accessibility):
        self.key("comma", control=True)
        self.wait("focused Settings window", lambda: self.window("Settings", active=True))
        accessibility.activate(self, "Utilities", "button", "push button", "toggle button",
                               "check box", "page tab", "list item")
        accessibility.activate(self, "Set Riina as the Default Application", "button", "push button")
        accessibility.activate(self, "OK", "button", "push button")
        desktop = workspace / "data/applications/org.riina.player.desktop"
        self.wait("Settings-generated desktop file", desktop.is_file)
        if "StartupNotify=true" not in desktop.read_text().splitlines():
            raise RuntimeError("The generated desktop file must request startup notification")
        self.control("close", "Settings")
        self.wait("closed Settings window", lambda: not self.window("Settings"))
        return desktop


def verify_activation(check, processes, scenario, desktop, document):
    player_trace = check.evidence / "riina.log"
    launcher_trace = check.evidence / "launcher.log"
    status = scenario.workspace / "launcher-status"
    launcher = [sys.executable, __file__, "--launch-document", desktop, document.path, status]
    processes.enter_context(launch(launcher, check.env | {"WAYLAND_DEBUG": "client"}, launcher_trace))
    check.wait("focused GTK launcher", lambda: check.window(LAUNCHER, active=True))
    check.key("Return")
    check.wait("GDK and GIO launched the shortcut",
               lambda: status.is_file() and status.read_text() == "launched")
    check.wait("Labwc focused the reused player", lambda: check.window(STREAM_PLAYER, active=True))
    check.capture_player()

    activations = ACTIVATION.findall(player_trace.read_text())
    if len(activations) != 1:
        raise RuntimeError("Expected one activation request from Riina")
    (token, surface), = activations
    origin = launcher_trace.read_text()
    if not (re.search(r'xdg_activation_token_v1#\d+\.set_serial\([1-9]\d*, wl_seat#', origin)
            and f'.done("{token}")' in origin):
        raise RuntimeError("The GTK launcher did not obtain the token through a real input serial")

    check.control("focus", LAUNCHER)
    check.wait("GTK launcher refocused for token replay", lambda: check.window(LAUNCHER, active=True))
    subprocess.run([scenario.player, "--desktop-open", document.path], check=True,
                   env=check.env | {"XDG_ACTIVATION_TOKEN": token}, timeout=7)
    check.wait("Riina submitted the consumed token to the same surface", lambda: (
        ACTIVATION.findall(player_trace.read_text()) == [(token, surface), (token, surface)]))
    if document.wait_for_extra_request(1, timeout=2):
        raise RuntimeError("Reopening the stream issued another HTTP request")
    if not check.window(LAUNCHER, active=True):
        raise RuntimeError("Labwc transferred focus using the consumed token")
    print("Labwc activated the same player with the GDK token and ignored its reuse", flush=True)


def smoke(binary, library, evidence):
    for executable in ("labwc", "wlrctl", "wtype", "grim"):
        if not shutil.which(executable):
            raise RuntimeError(f"Missing tool on PATH: {executable}")
    with TemporaryDirectory(prefix="riina-labwc-") as temporary, ExitStack() as processes:
        workspace = Path(temporary)
        player, fixture = stage_player(binary, library, workspace, evidence)
        env = configure_workspace(workspace, desktop="labwc")
        scenario = DuplicateOpenCheck(workspace, player, fixture)
        config = workspace / "config/labwc"
        config.mkdir()
        (config / "rc.xml").write_text("<labwc_config/>\n")
        compositor = processes.enter_context(launch(
            ["labwc", "--debug", "-C", config], env, evidence / "labwc.log"))

        def display_socket():
            return next((entry.name for entry in (workspace / "runtime").glob("wayland-*")
                         if entry.is_socket()), None)

        env["WAYLAND_DISPLAY"] = wait_for("Labwc Wayland socket", display_socket, compositor)
        processes.enter_context(launch(["wtype", "-s", "900000"], env, evidence / "keyboard.log"))
        accessibility = Accessibility()
        accessibility.enable()
        app = processes.enter_context(launch(
            [player, "--no-stdin", fixture], env | {"WAYLAND_DEBUG": "client"}, evidence / "riina.log"))
        check = LabwcProbe(app, env, workspace / "mpv.sock", evidence)
        check.require_decoded_fixture(library)
        original = f"{fixture.name} — riina"
        check.wait("original player focused", lambda: check.window(original, active=True))
        desktop = check.register_launcher(workspace, accessibility)

        with hold_document(workspace, scenario.clip, "Delayed # Clip.url") as document:
            scenario.submit(check, document.path, 2)
            check.wait("the held HTTP request", lambda: document.request_count)
            if document.wait_for_extra_request(1, timeout=6):
                raise RuntimeError("Two pending opens started two loads of the same stream")
            check.wait("the second player", lambda: check.window(STREAM_PLAYER))
            players = check.players()
            if len(players) != 2 or not check.window(original):
                raise RuntimeError(f"Expected the original and one opening player, found {players}")
            print("Two pending opens shared one HTTP request and one new player", flush=True)
            document.release()
            check.wait("closed stream progress window", lambda: not check.window("Open URL"))
            verify_activation(check, processes, scenario, desktop, document)
            if check.players() != players:
                raise RuntimeError("Desktop activation changed the set of player windows")

        check.control("close", STREAM_PLAYER)
        check.wait("closed second player", lambda: not check.window(STREAM_PLAYER))
        check.control("close", original)
        if app.wait(timeout=10) != 0:
            raise RuntimeError(f"Riina exited with status {app.returncode}")
        if check.players():
            raise RuntimeError("Labwc retained a Riina surface after shutdown")
        print(f"Both windows closed and exact Riina PID {app.pid} exited normally", flush=True)


def main():
    if sys.argv[1:2] == ["--launch-document"]:
        launch_document(*(Path(item) for item in sys.argv[2:]))
        return 0
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="already-built Linux Riina executable")
    parser.add_argument("libmpv", type=Path, help="exact libmpv shared library to use")
    parser.add_argument("evidence", type=Path, help="new directory for captures, hashes and logs")
    args = parser.parse_args()
    if sys.platform != "linux" or os.geteuid() == 0:
        parser.error("run as a non-root Linux user")
    try:
        status = run_on_private_bus(__file__, sys.argv[1:])
        if status is not None:
            return status
        evidence = args.evidence.resolve()
        evidence.mkdir(parents=True)
        smoke(args.binary.resolve(strict=True), args.libmpv.resolve(strict=True), evidence)
    except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(1, f"{error}\nEvidence directory: {args.evidence}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
