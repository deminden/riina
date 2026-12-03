"""Verify MPRIS artwork against the exact player on a private Wayland display."""
import hashlib
import json
from pathlib import Path
import struct
from urllib.parse import unquote, urlsplit

from wayland_smoke_accessibility import Accessibility
from wayland_smoke_mpris import MediaClient, verify_playlist_transport


def audio_with_cover(wav, cover):
    # Put an ID3v2.3 front cover into the synthetic WAV's RIFF container.
    payload = b"\0image/png\0\x03\0" + cover
    frame = b"APIC" + struct.pack(">I", len(payload)) + b"\0\0" + payload
    size = bytes((len(frame) >> shift) & 127 for shift in (21, 14, 7, 0))
    tag = b"ID3\x03\0\0" + size + frame
    chunk = b"id3 " + struct.pack("<I", len(tag)) + tag + b"\0" * (len(tag) % 2)
    return wav[:4] + struct.pack("<I", len(wav) + len(chunk) - 8) + wav[8:12] + chunk + wav[12:]


class DesktopArtworkCheck:
    def __init__(self, workspace, env, fixture, fixtures):
        self.accessibility = Accessibility()
        profile = workspace / "config/riina/preferences.json"
        values = json.loads(profile.read_text())
        values["key_bindings"]["use_system_media_controls"] = True
        values["thumbnail_preview"]["enabled"] = True
        values["auto_switch_to_music_mode"] = False
        profile.write_text(json.dumps(values))
        self.artwork_dir = workspace / "artwork"
        self.artwork_dir.mkdir(mode=0o700)
        env["TMPDIR"] = str(self.artwork_dir)
        self.plain = fixtures / "external-tone.wav"
        self.fixture = fixture
        self.media = workspace / "Cover #50%.wav"
        self.media.write_bytes(audio_with_cover(
            self.plain.read_bytes(), (fixtures / "preview-rgb16.png").read_bytes()))

    def verify(self, check, library):
        self.accessibility.enable()
        digest = hashlib.sha256(self.media.read_bytes()).hexdigest()
        (check.evidence / "cover-fixture.sha256").write_text(digest + "\n")
        check.position_player(check.verify_fixture(library))
        client = MediaClient(check, self.accessibility.dbus)
        transport = verify_playlist_transport(check, client, self.fixture)

        def get_art():
            uri = urlsplit(client.metadata().get("mpris:artUrl", ""))
            path = Path(unquote(uri.path))
            if (uri.scheme == "file" and not uri.netloc and path.parent == self.artwork_dir
                    and path.name.startswith("riina-mpris-") and path.is_file()):
                return path
            return None

        def save_art(label, path):
            data = path.read_bytes()
            if not (data.startswith(b"\xff\xd8") and data.endswith(b"\xff\xd9")):
                raise RuntimeError(f"The published {label} is not a complete JPEG")
            (check.evidence / f"{label}.jpg").write_bytes(data)

        def load_cover(previous=None):
            check.mpv_command("loadfile", str(self.media), "replace")

            def attached_picture():
                filename, tracks = check.playback("filename", "track-list")
                return filename == self.media.name and tracks and any(
                    row["type"] == "video" and row.get("albumart") for row in tracks
                )

            check.wait("the WAV decodes its attached picture", attached_picture)
            return check.wait("the attached artwork is published",
                              lambda: path if ((path := get_art()) and path != previous) else None)

        def withdrawn(path):
            return "mpris:artUrl" not in client.metadata() and not path.exists()

        timeline = check.wait("the video timeline artwork is published", get_art)
        save_art("timeline", timeline)
        cover = load_cover(timeline)
        save_art("front-cover", cover)
        check.wait("the previous timeline artwork is retired", lambda: not timeline.exists())

        check.mpv_command("loadfile", str(self.plain), "replace")
        check.wait("audio without a cover is paused",
                   lambda: check.playback("filename", "pause") == (self.plain.name, True))
        check.wait("the cover is withdrawn on replacement", lambda: withdrawn(cover))

        cover = load_cover()
        self.accessibility.activate(check, "riina", "button")
        self.accessibility.activate(check, "Preferences…", "button", "menu item")
        settings = check.wait("Settings window", lambda: check.player_view("Settings"))
        self.accessibility.activate(check, "Key Bindings", "button", "push button", "toggle button")
        self.accessibility.activate(check, "Use system media control", "check box")
        check.wait("the disabled media session is withdrawn", lambda: not client.available())
        check.wait("the cover file is removed while the player is still open", lambda: not cover.exists())
        if check.playback("filename", "pause") != (self.media.name, True):
            raise RuntimeError("Disabling desktop media controls disturbed paused playback")

        self.accessibility.activate(check, "Use system media control", "check box")
        cover = check.wait("the attached artwork returns when controls are enabled", get_art)
        check.dismiss_window(settings)
        check.wait("Settings closes", lambda: check.player_view("Settings") is None)
        client.call("Stop")
        if check.process.wait(timeout=10) != 0:
            raise RuntimeError(f"Riina exited with status {check.process.returncode} after Stop")
        if cover.exists() or client.available() or check.player_view() is not None:
            raise RuntimeError("The cover, media session or player window survived Stop and shutdown")
        transport["stop_withdrew_session_and_artwork"] = True
        (check.evidence / "desktop-transport.json").write_text(json.dumps(transport, indent=2) + "\n")
        print("MPRIS transport, repeat and artwork lifecycle passed", flush=True)
