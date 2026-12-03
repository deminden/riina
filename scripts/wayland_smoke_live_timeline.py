"""Exercise the playback clock while switching between a file and a live stream."""

from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import threading
import time

from wayland_smoke_accessibility import Accessibility


WIDTH, HEIGHT = 320, 180
FRAME = (b"FRAME\n" + bytes([145]) * (WIDTH * HEIGHT)
         + bytes([60]) * (WIDTH * HEIGHT // 4) + bytes([180]) * (WIDTH * HEIGHT // 4))


class LiveVideo(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        if self.path != "/live.y4m":
            self.send_error(404)
            return
        # A continuous response has no content length or byte-range support.
        self.send_response(200)
        self.send_header("Content-Type", "application/octet-stream")
        self.end_headers()
        try:
            self.wfile.write(f"YUV4MPEG2 W{WIDTH} H{HEIGHT} F25:1 Ip A1:1 C420jpeg\n".encode())
            while True:
                self.wfile.write(FRAME)
                self.wfile.flush()
                time.sleep(0.04)
        except (BrokenPipeError, ConnectionResetError):
            pass


class LiveTimelineCheck(Accessibility):
    def __init__(self, fixture):
        super().__init__()
        self.fixture = fixture

    def slider_enabled(self, check, enabled):
        slider = self.find(check.process.pid, "Playback position", ("slider",))
        if slider is None:
            return False
        slider.clear_cache()
        return slider.get_state_set().contains(self.atspi.StateType.SENSITIVE) == enabled

    def open_feed(self, check, url):
        self.activate(check, "File", "button", "menu item")
        self.activate(check, "Open URL…", "button", "menu item")
        dialog = check.wait("Open URL window", lambda: check.player_view("Open URL"))
        check.focus_window(dialog)
        check.wait("focused media URL editor", lambda: (
            (view := check.player_view("Open URL")) and check.is_focused(view)
        ))
        check.type_text(url)
        check.key("Return")

        def loaded():
            path, seekable, dimensions = check.playback("path", "seekable", "video-params")
            return (path == url and seekable is False and dimensions
                    and (dimensions["w"], dimensions["h"]) == (WIDTH, HEIGHT))

        check.wait("non-seekable video to decode", loaded, timeout=60)
        check.wait("Open URL dialog closes", lambda: check.player_view("Open URL") is None)

    def verify(self, check, library):
        self.enable()
        player = check.position_player(check.verify_fixture(library))
        check.wait("local file enables timeline", lambda: self.slider_enabled(check, True))
        with ThreadingHTTPServer(("127.0.0.1", 0), LiveVideo) as server:
            worker = threading.Thread(target=server.serve_forever, daemon=True)
            worker.start()
            try:
                url = f"http://127.0.0.1:{server.server_port}/live.y4m"
                self.open_feed(check, url)
                check.wait("stream disables timeline", lambda: self.slider_enabled(check, False))
                check.focus_window(check.player_view())
                if check.playback("pause") == (True,):
                    check.key("space")

                def advancing_clock():
                    clock = self.find_matching(check.process.pid, ("button", "push button"),
                                               lambda name: name.startswith("Elapsed time: "))
                    if clock and clock.get_name() not in ("Elapsed time: 00:00", "Elapsed time: --:--"):
                        return clock.get_name()

                check.wait("stream timestamp advances", lambda: (check.playback("time-pos")[0] or 0) >= 2.0)
                elapsed = check.wait("visible elapsed clock advances", advancing_clock)
                print(f"{elapsed} with the live timeline disabled", flush=True)

                check.mpv_command("set_property", "pause", True)
                check.mpv_command("loadfile", str(self.fixture), "replace")
                check.wait("seekable file returns in the same player", lambda: (
                    check.playback("filename", "seekable", "pause") == (self.fixture.name, True, True)
                ), timeout=60)
                check.wait("local file restores timeline", lambda: self.slider_enabled(check, True))
                view = check.player_view()
                if view is None or check.window_id(view) != check.window_id(player):
                    raise RuntimeError("The live stream replaced the owning player window")
                check.key("j", control=True)
                check.wait("Jump to input", lambda: (
                    self.find(check.process.pid, "Playback time", ("text", "entry"))
                ))
                check.type_text("0:01.250")
                check.key("Return")

                def at_target():
                    position, paused = check.playback("time-pos", "pause")
                    return paused is True and position is not None and abs(position - 1.25) < 0.07

                check.wait("paused Jump to target", at_target)
                print("Local file restored the timeline and accepted Jump to while paused", flush=True)
                check.close_player(view)
            finally:
                server.shutdown()
                worker.join()
