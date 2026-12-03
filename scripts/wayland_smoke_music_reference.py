"""Capture the REF-22 Music Mode frame and verify the labels through AT-SPI."""

from hashlib import sha256
import json
import subprocess
import time

from wayland_smoke_accessibility import Accessibility


def first_frames(data, count):
    if data[:6] not in (b"GIF87a", b"GIF89a"):
        raise ValueError("Expected the REF-22 animated GIF")

    def color_table_bytes(flags):
        return 3 * (2 << (flags & 7)) if flags & 0x80 else 0

    try:
        position = 13 + color_table_bytes(data[10])
        images = 0
        while images < count:
            kind = data[position]
            if kind == 0x21:
                position += 2
            elif kind == 0x2C:
                # Skip the image descriptor, local color table and LZW code size.
                position += 11 + color_table_bytes(data[position + 9])
                images += 1
            else:
                raise ValueError(f"Expected another GIF frame at byte {position}")
            while data[position]:
                position += 1 + data[position]
            position += 1
    except IndexError as error:
        raise ValueError("The REF-22 GIF ends before the capture frame") from error
    return data[:position] + b";"


class MusicReferenceCheck(Accessibility):
    def __init__(self, workspace, fixture):
        super().__init__()
        self.fixture = fixture
        clip = first_frames(fixture.read_bytes(), 6)
        fixture.write_bytes(clip)
        self.fixture_digest = sha256(clip).hexdigest()
        directory = workspace / "config/riina"
        preferences = directory / "preferences.json"
        values = json.loads(preferences.read_text())
        values.update(auto_switch_to_music_mode=False, music_mode_show_album_art=True,
                      music_mode_show_playlist=False, music_mode_width=300)
        values["key_bindings"]["current_profile"] = "Reference"
        preferences.write_text(json.dumps(values))
        bindings = directory / "input"
        bindings.mkdir()
        (bindings / "Reference.conf").write_text("#@iina m toggle-music-mode\n")
        self.enable()

    def verify(self, check, library):
        paused_clip = (self.fixture.name, True, 1.5)
        check.wait("paused six-frame clip", lambda: check.playback("filename", "pause", "duration") == paused_clip)
        check.require_engine(library)
        check.focus_window(check.wait("visible original player", check.player_view))
        check.key("m")

        def compact_view():
            view = check.player_view()
            return view if view and check.geometry(view)[2:] == (300, 259) else None

        view = check.wait("300 by 259 point music-mode client", compact_view)
        x, y = 10, 20
        check.move_client(view, x, y)
        geometry = (x, y, 300, 259)
        check.wait("positioned compact window", lambda: (
            (view := compact_view()) and check.geometry(view) == geometry))
        check.mpv_command("seek", 1.499, "absolute+exact")

        def paused_state():
            state = check.playback("filename", "pause", "duration", "time-pos", "seeking")
            return state if state == (*paused_clip, 1.25, False) else None

        state = check.wait("paused on the final magenta frame", paused_state)
        # Capture the resting controls after the seek and focus indication settle.
        time.sleep(2.8)
        clocks = ("Elapsed time: 00:01", "Total duration: 00:01")
        for label in clocks:
            check.wait(label, lambda: self.find(check.process.pid, label, ("button", "push button")))
        (check.evidence / "desktop.ppm").write_bytes(check.desktop_frame())
        subprocess.run(["grim", "-g", f"{x},{y} 300x259", check.evidence / "music-mode.png"],
                       env=check.env, check=True, timeout=15)
        view = compact_view()
        if paused_state() != state or view is None or check.geometry(view) != geometry:
            raise RuntimeError("The compact playback state changed during capture")
        check.close_player(view)
        proof = dict(fixture_sha256=self.fixture_digest, window_points=geometry, scale=2,
                     playback=state, clocks=clocks, normal_exit=True)
        (check.evidence / "comparison.json").write_text(json.dumps(proof, indent=2) + "\n")
        print("REF-22 frame, compact geometry and both clock labels captured")
