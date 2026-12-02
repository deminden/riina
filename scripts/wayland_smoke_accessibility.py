"""Exercise Quick Settings and Playback History on the private Wayland display."""

import json
import shutil


HISTORY_TITLE = "Playback History"
CATEGORIES = ("Layout", "Audio", "Subtitles", "Video")


class AccessibilityCheck:
    def __init__(self, workspace, fixture):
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
        profile = workspace / "config/riina"
        preferences = profile / "preferences.json"
        values = json.loads(preferences.read_text())
        values["control_bar"] = {"auto_hide_enabled": False}
        preferences.write_text(json.dumps(values))

        self.recording = workspace / "History clip.avi"
        shutil.copyfile(fixture, self.recording)
        self.other_recording = workspace / "History preview.avi"
        shutil.copyfile(fixture, self.other_recording)
        self.archive = profile / "playback-history.json"
        self.archive.write_text(json.dumps({
            "schema_version": 1,
            "entries": [
                {"path": path.as_uri(), "date_ms": 1700000000000 + index, "duration": 5.0}
                for index, path in enumerate((self.recording, self.other_recording))
            ],
        }))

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
        desktop = self.atspi.get_desktop(0)
        try:
            pending = [application for index in range(desktop.get_child_count())
                       if (application := desktop.get_child_at_index(index)) and application.get_process_id() == pid]
            while pending:
                item = pending.pop()
                if item.get_name() == label and item.get_role_name() in roles:
                    return item
                pending.extend(child for index in range(item.get_child_count())
                               if (child := item.get_child_at_index(index)))
        except self.glib.Error:
            return None
        return None

    def activate(self, check, label, *roles):
        item = check.wait(label, lambda: self.find(check.process.pid, label, roles))
        action = item.get_action_iface()
        if action is None or action.get_n_actions() == 0 or not action.do_action(0):
            raise RuntimeError(f"No usable AT-SPI action on {label!r}")

    def selected(self, check, label, role):
        item = self.find(check.process.pid, label, (role,))
        return item is not None and item.get_state_set().contains(self.atspi.StateType.SELECTED)

    def reopen_history_rows(self, check):
        def find_row(path):
            return self.find(check.process.pid, path.name, ("list item",))

        check.wait("both History rows", lambda: find_row(self.recording) and find_row(self.other_recording))
        self.activate(check, "Collapse All", "button")
        check.wait("collapsed History group", lambda: not find_row(self.recording) and not find_row(self.other_recording))
        self.activate(check, "Expand All", "button")
        check.wait("restored History rows", lambda: find_row(self.recording) and find_row(self.other_recording))

    def verify(self, check, library):
        player = check.position_player(check.verify_fixture(library))
        state = check.playback("filename", "pause", "time-pos")
        archive_before = self.archive.read_bytes()
        history = None
        try:
            self.enable()
            self.activate(check, "Quick Settings", "button", "push button")
            for category in CATEGORIES:
                self.activate(check, category, "page tab")
                check.wait(f"{category} selected", lambda: self.selected(check, category, "page tab"))
            check.wait("visible video pane", lambda: check.capture(player, "accessible-video-pane"))
            if check.playback("filename", "pause", "time-pos") != state:
                raise RuntimeError("Changing Quick Settings tabs disturbed the paused fixture")
            print("AT-SPI selected all four Quick Settings categories", flush=True)

            self.activate(check, "File", "button")
            self.activate(check, HISTORY_TITLE, "button", "menu item")
            history = check.wait(HISTORY_TITLE, lambda: check.player_view(HISTORY_TITLE))
            check.manage(history, "focus")
            check.wait("focused History window", lambda: (
                (view := check.player_view(HISTORY_TITLE)) and view["id"] == history["id"] and view["focused"]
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
        finally:
            if check.process.poll() is None:
                if history is not None and check.player_view(HISTORY_TITLE):
                    check.manage(history, "kill")
                    check.wait("History closed", lambda: check.player_view(HISTORY_TITLE) is None)
                check.close_player(player)
                print(f"Closed exact PID {check.process.pid}", flush=True)
        if self.archive.read_bytes() != archive_before:
            raise RuntimeError("History selection changed the test archive")
