"""Compare the accessible timeline with the painted rail through Linux client resizing."""

from itertools import groupby
import json

from wayland_smoke_accessibility import Accessibility


def filled_rail(pixels, output_width, client, center_y):
    left, top, width, height = client
    longest = None
    for y in range(max(top, center_y - 3), min(top + height, center_y + 4)):
        offset = (y * output_width + left) * 3
        row = pixels[offset:offset + 3 * width]
        x = 0
        # The dark video controller paints its filled timeline with this solid color.
        for filled, run in groupby(range(0, len(row), 3),
                                   key=lambda i: row[i:i + 3] == b"\xdd\xdd\xe5"):
            length = sum(1 for _ in run)
            if filled and (longest is None or length > longest[1]):
                longest = (x, length)
            x += length
    return longest if longest and longest[1] >= 16 else None


class TimelineBoundsCheck(Accessibility):
    def __init__(self, workspace, frame_pixels, output_width):
        super().__init__()
        self.frame_pixels = frame_pixels
        self.output_width = output_width
        preferences = workspace / "config/riina/preferences.json"
        values = json.loads(preferences.read_text())
        values.update(theme_material="dark", liquid_glass={"osc": False},
                      disable_animations=False, control_bar={"auto_hide_enabled": False})
        preferences.write_text(json.dumps(values))

    def sample(self, check, player, name, size, accepts):
        def capture():
            view = check.player_view()
            if view is None or check.window_id(view) != check.window_id(player):
                return None
            geometry = check.geometry(view)
            if geometry[2:] != size:
                return None
            slider = self.find(check.process.pid, "Playback position", ("slider",))
            if slider is None:
                return None
            box = slider.get_component_iface().get_extents(self.atspi.CoordType.WINDOW)
            if not (box.width > 40 and box.height > 0):
                return None
            frame = check.desktop_frame()
            pixels = self.frame_pixels(frame)
            rail = filled_rail(pixels, self.output_width, geometry, geometry[1] + box.y + box.height // 2)
            if rail is None or not accepts(rail[1]):
                return None
            return (box.x, rail, frame)

        accessible_x, (painted_x, filled), frame = check.wait(f"{name} rendered timeline", capture)
        (check.evidence / f"{name}.ppm").write_bytes(frame)
        print(f"{name}: accessible x={accessible_x}, rail x={painted_x}, fill={filled}px", flush=True)
        if abs(painted_x - accessible_x) > 5:
            raise RuntimeError(f"{name} accessibility bounds miss the painted rail")
        return filled

    def verify(self, check, library):
        self.enable()
        player = check.verify_fixture(library)
        initial_size = check.geometry(player)[2:]
        filename, = check.playback("filename")
        check.mpv_command("seek", 1.25, "absolute+exact")
        expected = (filename, True, 1.25)
        check.wait("paused calibration frame", lambda: check.playback("filename", "pause", "time-pos") == expected)
        try:
            initial = self.sample(check, player, "initial", initial_size, lambda _: True)
            enlarged = check.position_player(player)
            wide_size = check.geometry(enlarged)[2:]
            wide = self.sample(check, player, "enlarged", wide_size, lambda count: count >= initial + 6)
            check.resize_client(enlarged, *initial_size)
            self.sample(check, player, "restored", initial_size, lambda count: count <= wide - 6)
            if check.playback("filename", "pause", "time-pos") != expected:
                raise RuntimeError("Resizing disturbed the paused fixture")
        finally:
            if check.process.poll() is None:
                check.close_player(check.player_view() or player)
