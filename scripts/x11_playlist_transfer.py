"""Exercise native playlist dragging between two players on the private X11 display."""

from contextlib import contextmanager
import json
from pathlib import Path
import shutil
import time
from urllib.parse import unquote, urlsplit

from wayland_smoke_accessibility import Accessibility


SOURCE = ("source one.avi", "source two #.avi", "source three %.avi", "source four.avi")
PEER = ("peer one.avi", "peer two.avi")
PLAYER = "org.mpris.MediaPlayer2.Player"
TRACK_LIST = "org.mpris.MediaPlayer2.TrackList"
SHOW_PLAYLIST = "Control_L+Shift_L+p"


def filename(metadata):
    uri = metadata.get("xesam:url")
    if uri:
        return Path(unquote(urlsplit(uri).path)).name
    title = str(metadata.get("xesam:title", ""))
    return f"{title}.avi" if title and not title.endswith(".avi") else title


class MediaControls:
    def __init__(self, check, dbus):
        bus = dbus.SessionBus()
        prefix = f"org.mpris.MediaPlayer2.riina.instance{check.process.pid}_"
        name = check.wait("MPRIS endpoint for the launched player", lambda: next(
            (name for name in bus.list_names() if name.startswith(prefix)), None))
        obj = bus.get_object(name, "/org/mpris/MediaPlayer2")
        self.properties = dbus.Interface(obj, "org.freedesktop.DBus.Properties")
        self.tracks = dbus.Interface(obj, TRACK_LIST)

    def current(self):
        return filename(self.properties.Get(PLAYER, "Metadata", timeout=3))

    def state(self):
        return (self.current(), str(self.properties.Get(PLAYER, "PlaybackStatus", timeout=3)),
                int(self.properties.Get(PLAYER, "Position", timeout=3)))

    def queue(self):
        ids = self.properties.Get(TRACK_LIST, "Tracks", timeout=3)
        return tuple(filename(item) for item in self.tracks.GetTracksMetadata(ids, timeout=3))


class PlaylistTransfer:
    def __init__(self, workspace, fixture):
        self.accessibility = Accessibility()
        self.accessibility.enable()
        preferences = workspace / "config/riina/preferences.json"
        values = json.loads(preferences.read_text())
        values["key_bindings"]["use_system_media_controls"] = True
        values["control_bar"] = {"auto_hide_enabled": False}
        # A shared IPC socket cannot distinguish the two playback workers. MPRIS can.
        values["advanced"]["user_options"] = [{"name": "ao", "value": "null"}]
        preferences.write_text(json.dumps(values))

        self.arguments = ["--separate-windows"]
        for side, names in (("source", SOURCE), ("peer", PEER)):
            folder = workspace / side
            folder.mkdir()
            for name in names:
                shutil.copyfile(fixture, folder / name)
            manifest = folder / "queue.m3u"
            manifest.write_text("#EXTM3U\n" + "".join(f"{folder / name}\n" for name in names), encoding="utf-8")
            self.arguments.append(manifest)

    def row(self, check, playing, name):
        return self.accessibility.find_matching(check.process.pid, ("list item",), lambda label: (
            label == name or label.endswith(f"/{name}") or label.startswith(f"{name}, ")
        ), window_title=playing)

    def row_point(self, check, window, playing, name, vertical_offset=None):
        def visible_point():
            row = self.row(check, playing, name)
            if row is None:
                return None
            row.clear_cache()
            component = row.get_component_iface()
            if component is None:
                return None
            bounds = component.get_extents(self.accessibility.atspi.CoordType.WINDOW)
            x, y, width, height = check.geometry(window)
            local_x = bounds.x + min(45, bounds.width // 2)
            local_y = bounds.y + (bounds.height // 2 if vertical_offset is None else vertical_offset)
            if 0 <= local_x < width and 0 <= local_y < height and bounds.width > 0 and bounds.height >= 8:
                return x + local_x, y + local_y
            return None

        return check.wait(f"visible playlist row {name}", visible_point)

    def selection(self, check):
        return all(self.source_selected(check, name) for name in SOURCE[1:3])

    def source_selected(self, check, name):
        row = self.row(check, SOURCE[0], name)
        if row is None:
            return False
        row.clear_cache()
        return row.get_state_set().contains(self.accessibility.atspi.StateType.SELECTED)

    def place_player(self, check, name, x):
        window = check.wait(f"visible player for {name}", lambda: check.player_view(name))
        check.focus_window(window)
        bounds = (x, 100, 560, 430)
        since = time.monotonic()

        def place():
            nonlocal since
            if check.geometry(window) != bounds:
                check.resize_client(window, *bounds[2:])
                check.move_client(window, *bounds[:2])
                since = time.monotonic()
                return False
            # The first client placement can be followed by a startup resize.
            return time.monotonic() - since >= 0.6

        check.wait(f"stable position for {name}", place)
        return window

    @contextmanager
    def drag(self, check, window, start, gap):
        check.focus_window(window)
        check.x11("xdotool", "mousemove", *start, "mousedown", 1)
        try:
            # Give the native drag loop time to take the pointer grab as it leaves the source.
            check.x11("xdotool", "sleep", "0.15", "mousemove", start[0], start[1] + 8,
                      "sleep", "0.2", "mousemove", *gap, "sleep", "0.25")
            yield
        finally:
            check.x11("xdotool", "mouseup", 1)

    def transfer(self, check, source, peer, media):
        def read(window, current, expected):
            check.focus_window(window)

            def paused_playlist():
                state = media.state()
                return state if state[:2] == (current, "Paused") and media.queue() == expected else None

            return check.wait(f"paused {current} with playlist {expected}", paused_playlist)

        source_before = read(source, SOURCE[0], SOURCE)
        peer_before = read(peer, PEER[0], PEER)
        check.focus_window(source)
        check.key(SHOW_PLAYLIST)
        start = self.row_point(check, source, SOURCE[0], SOURCE[1])
        second = self.row_point(check, source, SOURCE[0], SOURCE[2])
        check.x11("xdotool", "mousemove", *start, "click", 1, "mousemove", *second, "keydown", "Control_L")
        try:
            check.x11("xdotool", "click", 1)
        finally:
            check.x11("xdotool", "keyup", "Control_L")
        check.wait("both source rows selected", lambda: self.selection(check))
        if self.row(check, PEER[0], PEER[1]) is not None:
            raise RuntimeError("The peer playlist must be closed before starting the drag")

        source_x, source_y, source_width, _ = check.geometry(source)
        peer_x, peer_y, peer_width, _ = check.geometry(peer)
        gap = ((source_x + source_width + peer_x) // 2, source_y + 28)

        def reveal_peer():
            check.x11("xdotool", "mousemove", peer_x + peer_width - 18, peer_y + 145)
            return self.row_point(check, peer, PEER[0], PEER[1], vertical_offset=4)

        def verify_queues(expected_source, expected_peer):
            if read(peer, PEER[0], expected_peer) != peer_before:
                raise RuntimeError("The peer drag changed the paused playhead")
            if read(source, SOURCE[0], expected_source) != source_before:
                raise RuntimeError("The source drag changed the paused playhead")
            check.wait("source rows remain selected", lambda: self.selection(check))

        with self.drag(check, source, start, gap):
            reveal_peer()
            (check.evidence / "playlist-revealed.ppm").write_bytes(check.desktop_frame())
            check.key("Escape")
            check.wait("Escape closes the temporary playlist while the button is held",
                       lambda: self.row(check, PEER[0], PEER[1]) is None)
        verify_queues(SOURCE, PEER)
        print("Escape cancelled the native drag after the peer playlist opened")

        with self.drag(check, source, start, gap):
            slot = reveal_peer()
            check.x11("xdotool", "mousemove", *slot, "sleep", "0.2")
        expected_peer = (PEER[0], SOURCE[2], SOURCE[1], PEER[1])
        verify_queues(SOURCE, expected_peer)
        check.wait("successful drop closes the temporary playlist", lambda: self.row(check, PEER[0], PEER[1]) is None)
        check.focus_window(peer)
        check.key(SHOW_PLAYLIST)
        self.row_point(check, peer, PEER[0], PEER[1])
        (check.evidence / "playlist-transferred.ppm").write_bytes(check.desktop_frame())

        last_x, last_y = self.row_point(check, source, SOURCE[0], SOURCE[-1])
        with self.drag(check, source, start, gap):
            check.x11("xdotool", "mousemove", last_x, last_y + 8, "sleep", "0.4")
        verify_queues((SOURCE[0], SOURCE[3], *SOURCE[1:3]), expected_peer)
        print("Native drag copied to the peer and reordered on return with both playheads unchanged")

    def verify_type_selection(self, check, source, media):
        check.focus_window(source)
        before = media.state()
        first = self.row_point(check, source, SOURCE[0], SOURCE[0])
        check.x11("xdotool", "mousemove", *first, "click", 1)
        check.wait("first playlist row selected", lambda: self.source_selected(check, SOURCE[0]))
        check.x11("xdotool", "type", "--clearmodifiers", "--delay", 35, "source thr")
        check.wait("typing selects only the matching playlist row", lambda: [
            name for name in SOURCE if self.source_selected(check, name)
        ] == [SOURCE[2]])
        if media.state() != before:
            raise RuntimeError("Playlist type selection changed the paused playhead")
        print("Typing selected the matching playlist row without starting playback")

    def verify(self, check, library):
        media = MediaControls(check, self.accessibility.dbus)
        source = self.place_player(check, SOURCE[0], 30)
        peer = self.place_player(check, PEER[0], 675)
        if source == peer:
            raise RuntimeError("Expected two distinct windows in the launched process")
        check.require_engine(library)
        check.wait("decoded source frame", lambda: check.capture(source, "playlist-source-frame"))
        check.wait("decoded peer frame", lambda: check.capture(peer, "playlist-peer-frame"))
        self.transfer(check, source, peer, media)
        self.verify_type_selection(check, source, media)
        check.dismiss_window(peer)
        check.wait("peer window is closed", lambda: check.player_view(PEER[0]) is None)
        check.dismiss_window(source)
        if check.process.wait(timeout=10) != 0:
            raise RuntimeError("The playlist transfer player did not exit normally")
        print(f"Both players closed and Riina PID {check.process.pid} exited normally")
