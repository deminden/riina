"""Verify desktop contrast and System theme settings on a paused player."""

from collections import Counter
import json
from pathlib import Path
import sys


PORTAL_NAME = "org.freedesktop.portal.Desktop"
SETTINGS = "org.freedesktop.portal.Settings"
APPEARANCE = "org.freedesktop.appearance"
SOLID_FILLS = {
    "dark": bytes((32, 32, 37)),
    "light": bytes((242, 242, 242)),
}
FIXTURE_BLUE = (20, 45, 70)
SAVED_SURFACES = {"osc": True, "sidebar": True, "osd": False}


class AppearanceCheck:
    def __init__(self, workspace, env, evidence, processes, launch, wait_for, theme):
        self.theme = theme
        self.profile = workspace / "config/riina/preferences.json"
        prefs = json.loads(self.profile.read_text())
        prefs.update(
            theme_material=theme,
            control_bar={"auto_hide_enabled": False},
            liquid_glass=SAVED_SURFACES,
        )
        self.profile.write_text(json.dumps(prefs))
        self.contrast = workspace / "contrast"
        self.color_scheme = workspace / "color-scheme"
        self.ready = workspace / "portal-ready"
        self.contrast.write_text("1")
        self.color_scheme.write_text("2" if theme in ("system", "dark") else "1")

        def start_portal(log):
            self.ready.unlink(missing_ok=True)
            portal = processes.enter_context(
                launch([sys.executable, __file__, workspace], env, evidence / log)
            )
            wait_for("controlled desktop settings portal", self.ready.exists, portal)
            return portal

        self.start_portal = start_portal
        self.portal = start_portal("settings-portal.log")

    def verify(self, check, library, ppm_pixels, output_width, player_geometry):
        window = check.position_player(check.verify_fixture(library))
        settled = player_geometry(window)
        state = check.playback("filename", "pause", "time-pos")
        background = None
        controller_patch = None
        menu_ratio = None

        def sample(name, opaque, theme, expected=None):
            fill = SOLID_FILLS[theme]

            def capture():
                nonlocal menu_ratio
                view = check.player_view()
                if view is None or view["id"] != window["id"]:
                    return None
                geometry = player_geometry(view)
                if geometry != settled:
                    return None
                frame = check.desktop_frame()
                pixels = ppm_pixels(frame)
                left, top, width, height = geometry
                x = left + width * 3 // 5
                y = top + height * 2 // 5
                video = patch_pixels(pixels, output_width, (x - 6, x + 6, y, y + 4))
                if background is None and not is_fixture_blue(video):
                    return None
                if background is not None and video != background:
                    return None
                patch = controller_patch or find_solid_controller(pixels, output_width, geometry, fill)
                if patch is None:
                    return None
                controller = patch_pixels(pixels, output_width, patch)
                solid = fraction_of(controller, fill)
                if opaque:
                    valid = solid >= 0.90
                else:
                    # A hidden controller would also fail to match the solid
                    # color. Check that the tint differs from the bare video.
                    distance = sum(abs(a - b) for c, v in zip(controller, video) for a, b in zip(c, v))
                    valid = solid <= 0.10 and distance > 12 * len(controller)
                if valid and (expected is None or expected == controller):
                    if background is None:
                        menu_ratio = wide_menu_contrast(pixels, output_width, geometry)
                        # Sway reports the resized geometry before the new client buffer arrives.
                        if menu_ratio is None:
                            return None
                    (check.evidence / f"{name}.ppm").write_bytes(frame)
                    print(f"{name}: {solid:.0%} solid controller pixels at {geometry}", flush=True)
                    return controller, video, patch
                return None

            return check.wait(name, capture)

        initial_theme = "light" if self.theme == "system" else self.theme
        startup = "system-light-at-launch" if self.theme == "system" else "contrast-on-at-launch"
        _, background, controller_patch = sample(startup, True, initial_theme)
        print(f"Wide player menu caption contrast: {menu_ratio:.2f}:1", flush=True)

        def restart_portal(path, value):
            self.portal.terminate()
            self.portal.wait(timeout=5)
            path.write_text(value)
            self.start_portal("replacement-settings-portal.log")

        if self.theme == "system":
            self.color_scheme.write_text("1")
            sample("system-dark-live", True, "dark")
            self.color_scheme.write_text("2")
            sample("system-light-live", True, "light")
            self.color_scheme.write_text("0")
            sample("system-without-preference", True, "dark")
            restart_portal(self.color_scheme, "2")
            sample("system-light-after-restart", True, "light")
        else:
            self.color_scheme.write_text("1" if self.theme == "dark" else "2")
            self.contrast.write_text("0")
            normal, _, _ = sample("contrast-off-live", False, self.theme)
            self.color_scheme.write_text("2" if self.theme == "dark" else "1")
            self.contrast.write_text("1")
            sample("contrast-on-live", True, self.theme)
            self.contrast.write_text("0")
            sample("contrast-off-restored", False, self.theme, normal)
            restart_portal(self.contrast, "1")
            sample("contrast-on-after-restart", True, self.theme)
            self.contrast.write_text("0")
            sample("contrast-off-after-restart", False, self.theme, normal)

        if check.playback("filename", "pause", "time-pos") != state:
            raise RuntimeError("Changing desktop appearance disturbed paused playback")
        check.close_player(window)
        prefs = json.loads(self.profile.read_text())
        if (prefs["liquid_glass"], prefs["theme_material"]) != (SAVED_SURFACES, self.theme):
            raise RuntimeError("Desktop appearance changed the saved surface or theme choice")
        print(f"Desktop appearance, portal replacement and normal close passed for PID {check.process.pid}")
        if menu_ratio < 4.5:
            raise RuntimeError(f"Wide player menu caption contrast {menu_ratio:.2f}:1 is below 4.5:1 at startup")


def wide_menu_contrast(pixels, output_width, geometry):
    left, top, _, _ = geometry

    def colors(x1, x2, y1, y2):
        return Counter(patch_pixels(pixels, output_width, (left + x1, left + x2, top + y1, top + y2)))

    def luminance(rgb):
        def linear(channel):
            value = channel / 255
            return value / 12.92 if value <= 0.04045 else ((value + 0.055) / 1.055) ** 2.4

        return sum(weight * linear(channel) for weight, channel in zip((0.2126, 0.7152, 0.0722), rgb))

    # The smoke check fixes the client at 720 × 440 and scale 1. Sample the
    # first caption and the clear background past the last English menu.
    background_color = colors(610, 640, 9, 27).most_common(1)[0][0]
    if not any(background_color):
        return None
    background = luminance(background_color)
    captions = colors(12, 37, 13, 24)

    def contrast(foreground):
        low, high = sorted((background, luminance(foreground)))
        return (high + 0.05) / (low + 0.05)

    # Require several pixels of a color so one stray pixel cannot pass.
    return max((contrast(color) for color, count in captions.items()
                if color != background_color and count >= 4), default=None)


def fraction_of(pixels, color):
    return pixels.count(color) / len(pixels)


def is_fixture_blue(pixels):
    blue = sum(all(abs(a - b) <= 8 for a, b in zip(pixel, FIXTURE_BLUE)) for pixel in pixels)
    return blue >= 0.90 * len(pixels)


def find_solid_controller(pixels, output_width, geometry, fill):
    # Inspect the lower part of the observed player bounds. The compositor
    # may finish arranging the paused player after the first decoded frame.
    left, top, width, height = geometry
    x = left + width * 3 // 5
    for y in range(top + height * 13 // 20, top + height - 4, 2):
        patch = (x - 6, x + 6, y, y + 4)
        if all(pixel == fill for pixel in patch_pixels(pixels, output_width, patch)):
            return patch
    return None


def patch_pixels(pixels, width, bounds):
    left, right, top, bottom = bounds
    return tuple(
        pixels[offset:offset + 3]
        for y in range(top, bottom)
        for offset in range((y * width + left) * 3, (y * width + right) * 3, 3)
    )


def serve_portal(workspace):
    import dbus
    import dbus.service
    from dbus.mainloop.glib import DBusGMainLoop
    from gi.repository import GLib

    class SettingsPortal(dbus.service.Object):
        def __init__(self, service):
            super().__init__(service, "/org/freedesktop/portal/desktop")
            self.appearance = {key: int((workspace / key).read_text()) for key in ("contrast", "color-scheme")}

        @dbus.service.method(SETTINGS, in_signature="as", out_signature="a{sa{sv}}")
        def ReadAll(self, namespaces):
            if APPEARANCE not in namespaces:
                return {}
            print(f"ReadAll: {self.appearance}", flush=True)
            return {APPEARANCE: {key: dbus.UInt32(value) for key, value in self.appearance.items()}}

        @dbus.service.signal(SETTINGS, signature="ssv")
        def SettingChanged(self, namespace, key, value):
            pass

        def update(self):
            for key, current in self.appearance.items():
                try:
                    value = int((workspace / key).read_text())
                except ValueError:
                    # The check may be writing the next value.
                    continue
                if value != current:
                    self.appearance[key] = value
                    self.SettingChanged(APPEARANCE, key, dbus.UInt32(value))
                    print(f"SettingChanged: {key}={value}", flush=True)
            return True

    DBusGMainLoop(set_as_default=True)
    bus = dbus.SessionBus()
    name = dbus.service.BusName(PORTAL_NAME, bus)
    settings = SettingsPortal(name)
    (workspace / "portal-ready").touch()
    GLib.timeout_add(100, settings.update)
    GLib.MainLoop().run()


if __name__ == "__main__":
    serve_portal(Path(sys.argv[1]))
