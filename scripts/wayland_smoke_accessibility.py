"""Exercise Quick Settings and Playback History on the private Linux desktop."""

import json
import shutil
import subprocess


HISTORY_TITLE = "Playback History"
CATEGORIES = ("Layout", "Audio", "Subtitles", "Video")


class Accessibility:
    def __init__(self):
        try:
            import dbus
            import gi

            gi.require_version("Atspi", "2.0")
            from gi.repository import Atspi, GLib
        except (ImportError, ValueError) as error:
            raise RuntimeError("The accessibility check needs the Python D-Bus and AT-SPI bindings") from error
        self.dbus = dbus
        self.atspi = Atspi
        self.glib = GLib

    def enable(self):
        try:
            bus = self.dbus.SessionBus()
            status = self.dbus.Interface(bus.get_object("org.a11y.Bus", "/org/a11y/bus"),
                                         "org.freedesktop.DBus.Properties")
            for name in ("ScreenReaderEnabled", "IsEnabled"):
                status.Set("org.a11y.Status", name, self.dbus.Boolean(True), timeout=5)
        except self.dbus.DBusException as error:
            raise RuntimeError("Could not enable accessibility on the private session bus") from error
        self.atspi.init()

    def find(self, pid, label, roles):
        return self.find_matching(pid, roles, lambda name: name == label)

    def find_matching(self, pid, roles, label_matches, *, window_title=None):
        desktop = self.atspi.get_desktop(0)
        try:
            pending = [application for index in range(desktop.get_child_count())
                       if (application := desktop.get_child_at_index(index)) and application.get_process_id() == pid]
            while pending:
                item = pending.pop()
                role = item.get_role_name()
                if window_title is not None and role == "frame" and window_title not in item.get_name():
                    continue
                if role in roles and label_matches(item.get_name()):
                    return item
                pending.extend(child for index in range(item.get_child_count())
                               if (child := item.get_child_at_index(index)))
        except self.glib.Error:
            return None
        return None

    def activate(self, check, label, *roles):
        def request():
            item = self.find(check.process.pid, label, roles)
            if item is None:
                return False
            item.clear_cache()
            action = item.get_action_iface()
            # A menu can expose a newly opened pane before its modal focus clears.
            return action is not None and action.get_n_actions() > 0 and action.do_action(0)

        check.wait(f"usable AT-SPI action on {label!r}", request)


class AccessibilityCheck(Accessibility):
    def __init__(self, workspace, fixture, *, open_from_menu=False, settings_at_leading=False):
        super().__init__()
        self.open_from_menu = open_from_menu
        self.settings_at_leading = settings_at_leading
        profile = workspace / "config/riina"
        preferences = profile / "preferences.json"
        values = json.loads(preferences.read_text())
        values["control_bar"] = {"auto_hide_enabled": False}
        values["unlock_window_aspect_ratio"] = True
        values["music_mode_show_playlist"] = True
        values["settings_at_leading"] = settings_at_leading
        preferences.write_text(json.dumps(values))

        self.recording = workspace / "History clip.avi"
        shutil.copyfile(fixture, self.recording)
        self.other_recording = workspace / "History preview.avi"
        shutil.copyfile(fixture, self.other_recording)
        self.playlist_titles = (workspace / "Étoile One.avi", workspace / "Étoile Two.avi")
        for path in self.playlist_titles:
            shutil.copyfile(fixture, path)
        self.archive = profile / "playback-history.json"
        self.archive.write_text(json.dumps({
            "schema_version": 1,
            "entries": [
                {"path": path.as_uri(), "date_ms": 1700000000000 + index, "duration": 5.0}
                for index, path in enumerate((self.recording, self.other_recording))
            ],
        }))

    def selected(self, check, label, role):
        item = self.find(check.process.pid, label, (role,))
        return item is not None and self.row_selected(item)

    def verify_aspect_preset_resize(self, check):
        preset_role = ("toggle button", "push button", "button")
        wide = check.player_view()
        wide_x, wide_y, wide_width, wide_height = check.geometry(wide)
        short_width, short_height = 285, 180
        side = "leading" if self.settings_at_leading else "trailing"

        def sidebar_on_requested_side():
            item = self.find(check.process.pid, "Layout", ("page tab",))
            component = item.get_component_iface() if item is not None else None
            if component is None:
                return False
            rect = component.get_extents(self.atspi.CoordType.WINDOW)
            center = rect.x + rect.width / 2
            return (rect.width > 0 and 0 <= center < wide_width
                    and (center < wide_width / 2) == self.settings_at_leading)

        check.wait(f"visible Quick Settings on the {side} edge", sidebar_on_requested_side)
        # A leading pane can cover the fixture's marker while the video stays paused.
        (check.evidence / "accessible-video-pane.ppm").write_bytes(check.desktop_frame())

        def aspect_matches(expected):
            value, = check.playback("video-aspect-override")
            if value is None or value == "no":
                return False
            if isinstance(value, str) and ":" in value:
                left, right = map(float, value.split(":"))
                value = left / right
            return abs(float(value) - expected) < 0.0001

        def preset_within(label, width, height):
            item = self.find(check.process.pid, label, preset_role)
            if item is None:
                return None
            component = item.get_component_iface()
            if component is None:
                return None
            rect = component.get_extents(self.atspi.CoordType.WINDOW)
            if (rect.width > 0 and rect.height > 0
                    and 0 <= rect.x <= width - rect.width and 0 <= rect.y <= height - rect.height):
                return rect.x, rect.y, rect.width, rect.height
            return None

        self.activate(check, "Aspect ratio Default", *preset_role)
        check.key("End")
        check.wait("End selects the last aspect preset", lambda: aspect_matches(5 / 4))
        check.wait("visible 5:4 preset before resize", lambda: (
            preset_within("Aspect ratio 5:4", wide_width, wide_height)
        ))
        check.resize_client(wide, short_width, short_height)
        check.wait("same player at the short viewport size", lambda: (
            (view := check.player_view()) and check.window_id(view) == check.window_id(wide)
            and check.is_focused(view)
            and check.geometry(view)[2:] == (short_width, short_height)
        ))
        try:
            bounds = check.wait("visible 5:4 preset after resize", lambda: (
                preset_within("Aspect ratio 5:4", short_width, short_height)
            ))
        finally:
            (check.evidence / "aspect-preset-after-resize.ppm").write_bytes(check.desktop_frame())
        if not aspect_matches(5 / 4):
            raise RuntimeError("Resizing activated a different aspect preset")
        check.key("Left")
        check.wait("Left selects the preceding preset", lambda: aspect_matches(21 / 9))
        check.key("Home")
        # Explicit Default sets mpv's -1 override even when startup left it at -2.
        check.wait("Home selects the default aspect", lambda: aspect_matches(-1))
        check.resize_client(wide, wide_width, wide_height)
        check.move_client(wide, wide_x, wide_y)
        check.wait("restored player viewport", lambda: (
            check.view_at(wide, (wide_x, wide_y, wide_width, wide_height), False)
        ))
        print(f"Video preset stayed visible at {bounds} and retained arrow focus on the {side} side",
              flush=True)

    def reopen_history_rows(self, check):
        def find_row(path):
            return self.find(check.process.pid, path.name, ("list item",))

        check.wait("both History rows", lambda: find_row(self.recording) and find_row(self.other_recording))
        self.activate(check, "Collapse All", "button")
        check.wait("collapsed History group", lambda: not find_row(self.recording) and not find_row(self.other_recording))
        self.activate(check, "Expand All", "button")
        check.wait("restored History rows", lambda: find_row(self.recording) and find_row(self.other_recording))

    def verify_playlist_keyboard(self, check):
        state = check.playback("filename", "pause", "time-pos")
        if state[:2] != (self.recording.name, True) or state[2] is None:
            raise RuntimeError("The playlist check requires the paused History fixture")
        for path in self.playlist_titles:
            check.mpv_command("loadfile", str(path), "append")

        def find_row(path):
            return self.find_matching(check.process.pid, ("list item",), lambda name: name.endswith(str(path)))

        def selected_titles():
            return [path for path in (self.recording, *self.playlist_titles)
                    if (item := find_row(path)) and self.row_selected(item)]

        def type_text(value):
            subprocess.run(["wtype", "-s", "200", "-d", "75", value], env=check.env, check=True, timeout=5)

        def verify_surface(surface, text):
            current = check.wait(f"{surface} playlist rows", lambda: (
                find_row(self.recording) if all(find_row(path) for path in self.playlist_titles) else None
            ))
            self.activate(check, current.get_name(), "list item")
            check.wait(f"{surface} focuses the first file", lambda: selected_titles() == [self.recording])
            type_text(text)
            check.wait(f"{surface} selects the second title", lambda: selected_titles() == [self.playlist_titles[1]])
            if check.playback("filename", "pause", "time-pos") != state:
                raise RuntimeError(f"Typing in the {surface} changed the paused playhead")
            (check.evidence / f"playlist-keys-{surface.lower().replace(' ', '-')}.ppm").write_bytes(check.desktop_frame())
            check.key("Escape")
            print(f"{surface} selected the second Unicode title with the original clip paused", flush=True)

        self.activate(check, "Playback", "button", "menu item")
        self.activate(check, "Show Playlist Panel", "button", "menu item")
        verify_surface("Sidebar", "étoile t")
        self.activate(check, "Video", "button", "menu item")
        self.activate(check, "Enter Music Mode", "button", "menu item", "toggle button")
        verify_surface("Music Mode", "éé")

    def row_selected(self, row):
        row.clear_cache()
        return row.get_state_set().contains(self.atspi.StateType.SELECTED)

    def verify(self, check, library):
        self.enable()
        player = check.position_player(check.verify_fixture(library))
        state = check.playback("filename", "pause", "time-pos")
        archive_before = self.archive.read_bytes()
        history = None
        try:
            if self.open_from_menu:
                self.activate(check, "Video", "button", "menu item")
                self.activate(check, "Show Video Panel", "button", "menu item")
            else:
                self.activate(check, "Quick Settings", "button", "push button")
            for category in CATEGORIES:
                self.activate(check, category, "page tab")
                check.wait(f"{category} selected", lambda: self.selected(check, category, "page tab"))
            self.verify_aspect_preset_resize(check)
            if check.playback("filename", "pause", "time-pos") != state:
                raise RuntimeError("Changing Quick Settings tabs disturbed the paused fixture")
            print("AT-SPI selected all four Quick Settings categories", flush=True)

            self.activate(check, "File", "button")
            self.activate(check, HISTORY_TITLE, "button", "menu item")
            history = check.wait(HISTORY_TITLE, lambda: check.player_view(HISTORY_TITLE))
            check.focus_window(history)
            check.wait("focused History window", lambda: (
                (view := check.player_view(HISTORY_TITLE)) and check.window_id(view) == check.window_id(history)
                and check.is_focused(view)
            ))
            self.reopen_history_rows(check)
            self.activate(check, self.recording.name, "list item")
            check.wait("History row selected", lambda: self.selected(check, self.recording.name, "list item"))
            check.key("Return")
            check.wait("History clip playing in the same paused player", lambda: (
                check.playback("filename", "pause") == (self.recording.name, True)
            ))
            (check.evidence / "accessible-history.ppm").write_bytes(check.desktop_frame())
            print("AT-SPI selected a restored History row and Return opened it in the same paused player", flush=True)
            check.dismiss_window(history)
            check.wait("History closed", lambda: check.player_view(HISTORY_TITLE) is None)
            history = None
            self.verify_playlist_keyboard(check)
        finally:
            if check.process.poll() is None:
                if history is not None and check.player_view(HISTORY_TITLE):
                    check.dismiss_window(history)
                    check.wait("History closed", lambda: check.player_view(HISTORY_TITLE) is None)
                check.close_player(player)
                print(f"Closed exact PID {check.process.pid}", flush=True)
        if self.archive.read_bytes() != archive_before:
            raise RuntimeError("History selection changed the test archive")
