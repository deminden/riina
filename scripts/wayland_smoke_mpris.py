"""Use the published media service as a desktop client's transport API."""

import shutil
import time


ROOT = "org.mpris.MediaPlayer2"
OBJECT = "/org/mpris/MediaPlayer2"
PLAYER = f"{ROOT}.Player"
TRACK_LIST = f"{ROOT}.TrackList"
PROPERTIES = "org.freedesktop.DBus.Properties"


class MediaClient:
    def __init__(self, check, dbus):
        self.dbus = dbus
        self.bus = dbus.SessionBus()
        prefix = f"{ROOT}.riina.instance{check.process.pid}_"
        self.name = check.wait("the exact player's media session", lambda: next(
            (name for name in self.bus.list_names() if name.startswith(prefix)), None))

    def call(self, method, signature="", arguments=(), interface=PLAYER):
        return self.bus.call_blocking(self.name, OBJECT, interface,
                                      method, signature, arguments, timeout=3)

    def get(self, name, interface=PLAYER):
        return self.call("Get", "ss", (interface, name), PROPERTIES)

    def set(self, name, value):
        self.call("Set", "ssv", (PLAYER, name, value), PROPERTIES)

    def metadata(self):
        try:
            return self.get("Metadata")
        except self.dbus.DBusException as error:
            if error.get_dbus_name() in ("org.freedesktop.DBus.Error.ServiceUnknown",
                                        "org.freedesktop.DBus.Error.NameHasNoOwner"):
                return {}
            raise RuntimeError(f"Unable to read MPRIS metadata: {error}") from error

    def available(self):
        return self.bus.name_has_owner(self.name)


def verify_playlist_transport(check, client, fixture):
    peer = fixture.with_name("Second #50%.avi")
    shutil.copyfile(fixture, peer)

    def first_in_queue():
        track = client.metadata().get("mpris:trackid")
        return track if track in client.get("Tracks", TRACK_LIST) else None

    first = check.wait("the starting track in the published queue", first_in_queue)
    client.call("AddTrack", "sob", (peer.as_uri(), first, False), TRACK_LIST)

    def peer_in_queue():
        tracks = client.get("Tracks", TRACK_LIST)
        if len(tracks) == 2 and tracks[0] == first:
            return tracks[1]
        return None

    second = check.wait("the appended track in the same MPRIS queue", peer_in_queue)
    playback = {}

    def paused_at(file, track):
        return (check.playback("filename", "pause") == (file, True)
                and client.metadata().get("mpris:trackid") == track
                and client.get("PlaybackStatus") == "Paused")

    rates = (1.5, 1.0)
    for rate in rates:
        client.set("Rate", client.dbus.Double(rate))
        check.wait(f"the paused decoder and MPRIS report speed {rate}", lambda: (
            check.playback("speed") == (rate,) and client.get("Rate") == rate
            and paused_at(fixture.name, first)))
    playback["playback_rates"] = rates

    client.set("LoopStatus", "Playlist")
    check.wait("playlist repeat from the engine", lambda: client.get("LoopStatus") == "Playlist")
    client.call("Next")
    check.wait("paused playback on the second queue entry", lambda: paused_at(peer.name, second))
    duration = int(client.metadata()["mpris:length"])
    client.call("Seek", "x", (duration * 2,))
    check.wait("seeking past the end wraps the paused playlist to the first entry",
               lambda: paused_at(fixture.name, first))
    client.call("Previous")
    check.wait("paused playlist repeat wraps backward",
               lambda: paused_at(peer.name, second))
    playback["playlist_repeat"] = [str(first), str(second)]

    def at_position(target):
        position, = check.playback("time-pos")
        return (position is not None
                and abs(position * 1_000_000 - target) < 150_000
                and abs(int(client.get("Position")) - target) < 150_000
                and paused_at(peer.name, second))

    midpoint = duration // 2
    client.call("SetPosition", "ox", (second, midpoint))
    check.wait("a valid absolute seek on the current paused track", lambda: at_position(midpoint))
    offset = -(duration // 4)
    client.call("Seek", "x", (offset,))
    expected = midpoint + offset
    check.wait("a relative seek on the paused track", lambda: at_position(expected))
    playback["seek_position_microseconds"] = int(client.get("Position"))

    client.call("SetPosition", "ox", (first, midpoint))
    client.call("SetPosition", "ox", (second, -1))
    client.call("SetPosition", "ox", (second, duration + 1))
    observe_until = time.monotonic() + 0.6

    def rejected_positions():
        if not at_position(expected):
            raise RuntimeError("A stale or invalid MPRIS position request moved playback")
        return time.monotonic() >= observe_until

    check.wait("playback to remain stable after the rejected positions", rejected_positions)

    client.set("LoopStatus", "Track")
    check.wait("track repeat from the engine", lambda: client.get("LoopStatus") == "Track")
    client.call("Play")
    check.wait("D-Bus Play reaches the current decoder", lambda: (
        client.get("PlaybackStatus") == "Playing"
        and check.playback("filename", "pause") == (peer.name, False)))
    client.call("Pause")
    check.wait("D-Bus Pause reaches the current decoder", lambda: paused_at(peer.name, second))
    playback["play_pause"] = True
    client.set("LoopStatus", "None")
    check.wait("repeat is cleared", lambda: client.get("LoopStatus") == "None")
    client.call("Previous")
    check.wait("the first paused video is current again", lambda: paused_at(fixture.name, first))
    return playback
