"""Verify visible end-of-file behavior and playlist policy on a private desktop."""

import json
import shutil
import time


class PlaylistEndCheck:
    def __init__(self, workspace, fixture, *, policy):
        self.policy = policy
        self.clip = fixture
        self.next_clip = workspace / "Queued clip.avi"
        shutil.copyfile(fixture, self.next_clip)
        if policy != "advance":
            path = workspace / "config/riina/preferences.json"
            preferences = json.loads(path.read_text())
            # Auto Play Next takes precedence over Keep Window Open.
            preferences.update(playlist_auto_play_next=policy == "close", keep_open_on_file_end=False)
            path.write_text(json.dumps(preferences))

    def queue_next(self, check):
        check.mpv_command("loadfile", str(self.next_clip), "append")
        check.wait("the queued clip", lambda: check.playback("playlist-count") == (2,))

    def verify(self, check, library):
        view = check.position_player(check.verify_fixture(library))
        try:
            if self.policy == "close":
                self.queue_next(check)
                check.mpv_command("set_property", "speed", 2)
                check.key("space")
                self.verify_advance(check, view)
                check.key("space")
                if check.process.wait(timeout=20) != 0 or check.player_view() is not None:
                    raise RuntimeError("The exhausted playlist did not close its player normally")
                print("With Keep Window Open off, the exhausted playlist closed the exact player",
                      flush=True)
            else:
                self.verify_end_and_restart(check, view)
                if self.policy == "advance":
                    self.queue_next(check)
                    self.verify_advance(check, view)
        finally:
            if check.process.poll() is None:
                check.close_player(view)

    def verify_end_and_restart(self, check, view):
        initial = check.wait("the first visible frame", lambda: check.capture(view, "before-eof"))
        if self.policy == "hold":
            self.queue_next(check)
        check.mpv_command("set_property", "speed", 2)
        check.key("space")

        def ended():
            name, eof, paused, position, duration = check.playback(
                "filename", "eof-reached", "pause", "time-pos", "duration")
            if ((name, eof, paused) == (self.clip.name, True, True)
                    and position is not None and duration and position > duration - 0.15):
                return position, duration
            return None

        ended_at, duration = check.wait("the fixture to reach EOF and remain paused", ended)
        final = check.wait("the last frame to stay visible", lambda: (
            check.capture(view, "at-eof", lambda x: x > initial + 0.55)))
        hold_until = time.monotonic() + 1.0
        check.wait("the final frame to remain visible without playback", lambda: (
            time.monotonic() >= hold_until
            and check.capture(view, "held-eof", lambda x: abs(x - final) < 0.02)))
        if ended() != (ended_at, duration):
            raise RuntimeError("The retained video changed before Play")
        expected_count = 2 if self.policy == "hold" else 1
        if check.playback("playlist-pos", "playlist-count") != (0, expected_count):
            raise RuntimeError("Reaching EOF changed the current playlist entry")
        print(f"Final frame visible and paused at {ended_at:.3f}s of {duration:.3f}s", flush=True)

        check.mpv_command("set_property", "speed", 1)
        check.key("space")

        def restarted():
            name, eof, paused, position = check.playback("filename", "eof-reached", "pause", "time-pos")
            return ((name, eof, paused) == (self.clip.name, False, False)
                    and position is not None and position < 1.5)

        check.wait("Play to restart the current clip", restarted)
        check.wait("a visible frame from the beginning", lambda: (
            check.capture(view, "restarted", lambda x: x < initial + 0.25)))
        print("Play restarted the same clip and presented a frame near its beginning", flush=True)

    def verify_advance(self, check, view):
        def advanced():
            name, paused, index, position = check.playback("filename", "pause", "playlist-pos", "time-pos")
            if ((name, paused, index) == (self.next_clip.name, True, 1)
                    and position is not None and position < 0.25):
                return (position,)
            return None

        position, = check.wait("the queued clip to open and honor Pause When Open", advanced)
        window_id = check.window_id(view)

        def titled_player():
            successor = check.window_by_id(window_id)
            if successor and self.next_clip.stem in check.window_title(successor):
                return successor
            return None

        successor = check.wait("the queued clip's title on the same player", titled_player)
        check.wait("the queued clip's first visible frame", lambda: (
            check.capture(successor, "auto-advanced", lambda x: x < 0.3)))
        print(f"Automatic advance kept the same player and paused the next clip at {position:.3f}s",
              flush=True)
