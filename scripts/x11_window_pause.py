"""Exercise automatic playback pause on the private X11 desktop."""

import json
import shutil
import time

from linux_smoke_support import launch, wait_for
from wayland_smoke_accessibility import Accessibility


class WindowPauseCheck:
    def __init__(self, workspace, fixture):
        if not shutil.which("xmessage"):
            raise RuntimeError("The window pause check requires xmessage on PATH")
        self.accessibility = Accessibility()
        self.accessibility.enable()
        self.fixture = fixture
        self.replacement = workspace / "replacement.avi"
        shutil.copyfile(fixture, self.replacement)
        self.preferences = workspace / "config/riina/preferences.json"
        values = json.loads(self.preferences.read_text())
        values.update(pause_when_inactive=True, pause_when_minimized=True)
        self.preferences.write_text(json.dumps(values))

    def verify(self, check, library):
        player = check.verify_fixture(library)
        check.mpv_command("set_property", "loop-file", "inf")
        check.mpv_command("set_property", "pause", False)
        check.wait("playing fixture", lambda: check.playback("pause") == (False,))

        settings = self.focus_settings(check)
        self.require_playing(check, self.fixture.name)
        check.dismiss_window(settings)
        check.wait("return from Settings", lambda: check.is_focused(player))
        print("Focus on Settings left playback running", flush=True)

        title = "Window pause focus probe"
        with launch(["xmessage", "-title", title, "-center", title], check.env,
                    check.evidence / "focus-probe.log") as probe:
            def peer_window():
                windows = check.x11("xdotool", "search", "--onlyvisible", "--name",
                                    f"^{title}$", check=False).split()
                return windows[0] if windows else None

            peer = wait_for("independent focus probe", peer_window, probe)
            check.focus_window(peer)
            check.wait("pause after another application received focus", lambda: (
                check.is_focused(peer) and check.playback("pause") == (True,)))
            position, = check.playback("time-pos")
            self.require_paused(check, self.fixture.name, position)
            check.focus_window(player)
            check.wait("resume on return to the same player", lambda: (
                check.is_focused(player) and check.playback("pause") == (False,)))
            print("A separate application paused the player and focus return resumed it", flush=True)

            settings = self.focus_settings(check)
            self.accessibility.activate(check, "Pause/resume when", "button", "push button", "toggle button")
            self.accessibility.activate(check, "Window becomes inactive/active", "toggle button", "switch", "check box")
            check.wait("inactive-window pause preference disabled", lambda: (
                json.loads(self.preferences.read_text()).get("pause_when_inactive") is False))
            check.dismiss_window(settings)
            check.wait("return from the pause preferences", lambda: check.is_focused(player))
            self.minimize(check, player)
            check.focus_window(player)
            check.wait("resume from minimizing the player", lambda: (
                check.is_focused(player) and check.playback("pause") == (False,)))
            print("Minimize and restore paused and resumed the same file", flush=True)

            self.minimize(check, player)
            check.mpv_command("loadfile", str(self.replacement), "replace")
            check.wait("decoded replacement in the minimized player", lambda: (
                (state := check.playback("filename", "video-params"))[0] == self.replacement.name and state[1]))
            check.mpv_command("set_property", "pause", True)
            position, = check.playback("time-pos")
            check.focus_window(player)
            check.wait("focus restored to the replacement player", lambda: check.is_focused(player))
            self.require_paused(check, self.replacement.name, position)
            print("Restoring after replacement preserved the new file's pause and position", flush=True)

        check.close_player(player)
        print(f"Exact Riina PID {check.process.pid} exited normally", flush=True)

    @staticmethod
    def focus_settings(check):
        check.key("ctrl+comma")
        return check.wait("focused Settings window", lambda: (
            (view := check.player_view("Settings")) and check.is_focused(view) and view))

    @staticmethod
    def minimize(check, player):
        check.x11("xdotool", "windowminimize", player)
        check.wait("iconified player with a paused decoder", lambda: (
            "_NET_WM_STATE_HIDDEN" in check.x11("xprop", "-id", player, "_NET_WM_STATE")
            and check.playback("pause") == (True,)))

    @staticmethod
    def require_playing(check, filename):
        initial, = check.playback("time-pos")
        deadline = time.monotonic() + 0.5
        while time.monotonic() < deadline:
            name, paused = check.playback("filename", "pause")
            if (name, paused) != (filename, False):
                raise RuntimeError("The player paused while Settings owned keyboard focus")
            time.sleep(0.06)
        current, = check.playback("time-pos")
        if current == initial:
            raise RuntimeError("Playback did not progress with Settings focused")

    @staticmethod
    def require_paused(check, filename, position):
        if position is None:
            raise RuntimeError("The paused player has no reported position")
        deadline = time.monotonic() + 0.5
        while time.monotonic() < deadline:
            if check.playback("filename", "pause", "time-pos") != (filename, True, position):
                raise RuntimeError("Paused playback changed file, pause state, or position")
            time.sleep(0.06)
