"""Verify that the active profile owns playback shortcuts on Wayland."""

import json

from wayland_smoke_accessibility import Accessibility


class KeyProfileCheck(Accessibility):
    def __init__(self, workspace):
        super().__init__()
        profile = workspace / "config/riina"
        bindings = profile / "input"
        bindings.mkdir()
        (bindings / "Focused Test.conf").write_text("k cycle pause\n")
        preferences = profile / "preferences.json"
        values = json.loads(preferences.read_text())
        values["key_bindings"]["current_profile"] = "Focused Test"
        preferences.write_text(json.dumps(values))

    def verify(self, check, library):
        self.enable()
        player = check.position_player(check.verify_fixture(library))
        initial = check.playback("filename", "pause", "time-pos")
        for key in ("f", "space", "Right"):
            check.key(key)
            view = check.player_view()
            if not view or view["fullscreen_mode"] or check.playback("filename", "pause", "time-pos") != initial:
                raise RuntimeError(f"Unmapped key {key!r} changed the player or playhead")

        check.key("k")
        check.wait("custom key starts playback", lambda: check.playback("pause") == (False,))
        check.key("k")
        check.wait("custom key pauses playback", lambda: check.playback("pause") == (True,))
        print("Unmapped F, Space and Right left the player alone. K played and paused.", flush=True)

        def jump_entry():
            return self.find(check.process.pid, "Playback time", ("text", "entry"))

        check.key("j", control=True)
        check.wait("Ctrl+J opens Jump to", jump_entry)
        check.key("Escape")
        check.wait("Escape closes Jump to", lambda: jump_entry() is None)
        print("Ctrl+J still opened the application dialog with the custom profile active.", flush=True)
        check.close_player(check.player_view() or player)
