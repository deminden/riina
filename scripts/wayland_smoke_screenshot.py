"""Verify that another Wayland client can read a clipboard-only screenshot."""

from hashlib import sha256
import json
from pathlib import Path
import shutil
import struct
import subprocess
import time

from wayland_smoke_accessibility import Accessibility


class ScreenshotClipboardCheck(Accessibility):
    def __init__(self, workspace):
        super().__init__()
        if not shutil.which("wl-paste"):
            raise RuntimeError("The screenshot check requires wl-paste on PATH")
        self.saved = workspace / "saved-captures"
        self.temporary = workspace / "temporary-captures"
        self.temporary.mkdir(mode=0o700)
        self.player_environment = {"TMPDIR": str(self.temporary)}
        preferences = workspace / "config/riina/preferences.json"
        settings = json.loads(preferences.read_text())
        settings["screenshot"] = {
            "directory": str(self.saved),
            "destinations": {"save_to_file": False, "copy_to_clipboard": True},
            "encoding": {"format": "jxl"},
            "include_subtitles": False,
            "show_preview": True,
        }
        preferences.write_text(json.dumps(settings))

    def verify(self, check, library):
        self.enable()
        view = check.position_player(check.verify_fixture(library))
        media, paused, _ = check.playback("filename", "pause", "time-pos")
        if not paused:
            raise RuntimeError("Expected paused playback before screenshot capture")
        previous = b""
        for index, timestamp in enumerate((0.2, 1.1), start=1):
            check.mpv_command("seek", timestamp, "absolute+exact")
            observed = None
            stable_since = time.monotonic()

            def at_frame():
                nonlocal observed, stable_since
                filename, pause, position, seeking = check.playback(
                    "filename", "pause", "time-pos", "seeking")
                if (filename != media or pause is not True or seeking is not False
                        or position is None or abs(position - timestamp) >= 0.11):
                    observed = None
                    return None
                if position != observed:
                    observed = position
                    stable_since = time.monotonic()
                if time.monotonic() - stable_since >= 0.3:
                    return position
                return None

            position = check.wait(f"paused video near {timestamp}s", at_frame)
            if index == 1:
                self.activate(check, "Playback", "button", "menu item")
                self.activate(check, "Take a Screenshot", "button", "menu item")
            else:
                check.key("s", control=True)

            def configured_destination():
                format_name, directory = check.playback("screenshot-format", "screenshot-directory")
                return format_name == "jxl" and directory and Path(directory).parent == self.temporary

            check.wait("JPEG XL with the private destination", configured_destination)
            source = "Playback menu" if index == 1 else "Ctrl+S"
            print(f"{source} selected JPEG XL and the private output directory", flush=True)

            def clipboard():
                paste = subprocess.run(
                    ["wl-paste", "--no-newline", "--type", "image/png"],
                    env=check.env, capture_output=True, timeout=3,
                )
                if paste.returncode == 0 and paste.stdout != previous:
                    return paste.stdout
                return None

            image = check.wait(f"new clipboard image for screenshot {index}", clipboard)
            if image[:16] != b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR":
                raise RuntimeError("Clipboard did not provide a PNG image")
            if struct.unpack(">II", image[16:24]) != (320, 180):
                raise RuntimeError("Clipboard image did not match the video dimensions")
            after = check.playback("filename", "pause", "time-pos")
            if after != (media, True, position):
                raise RuntimeError(f"Screenshot moved playback from {(media, True, position)} to {after}")
            if self.saved.exists() or any(self.temporary.glob("riina-captures-*/*")):
                raise RuntimeError("Clipboard-only capture left a screenshot file")
            (check.evidence / f"clipboard-{index}.png").write_bytes(image)
            print(f"Captured JPEG XL at {position:.3f}s: 320 x 180 clipboard PNG "
                  f"{sha256(image).hexdigest()}", flush=True)
            previous = image
        view = check.player_view() or view
        check.close_player(view)
        if any(self.temporary.glob("riina-captures-*")):
            raise RuntimeError("The player's temporary screenshot directory survived shutdown")
