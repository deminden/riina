"""Check desktop recent-file privacy while a player registration is queued."""

import json
from pathlib import Path
import shutil
import socket
import subprocess
import xml.etree.ElementTree as ET

from wayland_smoke_accessibility import Accessibility


SCHEMA = "org.gnome.desktop.privacy"
REMEMBER = "remember-recent-files"
BOOKMARK = "http://www.freedesktop.org/standards/desktop-bookmarks"
OTHER = "file:///fixtures/other-player.avi"


class RecentPrivacyCheck:
    def __init__(self, workspace, fixture, env, backend):
        self.accessibility = Accessibility()
        self.backend = backend
        self.fixture = fixture
        self.held = workspace / "Queued #50%.avi"
        self.later = workspace / "Recording resumed.avi"
        self.preferences = workspace / "config/riina/preferences.json"
        self.desktop = workspace / "data/recently-used.xbel"
        self.resolving = workspace / "privacy.resolving"
        self.release = workspace / "privacy.release"
        self.rechecked = workspace / "privacy.rechecked-off"

        values = json.loads(self.preferences.read_text())
        values.update(record_recent_files=True, track_all_files_in_recent_open_menu=True)
        self.preferences.write_text(json.dumps(values))
        self.seed_desktop_list()
        self.configure_provider(workspace, env)

        hook = workspace / "hold-recent-registration.so"
        subprocess.run(["cc", "-std=gnu11", "-Wall", "-Wextra", "-Werror", "-shared", "-fPIC",
                        Path(__file__).with_name("hold-recent-registration.c"), "-o", hook, "-ldl"],
                       env=env, check=True, timeout=15)
        self.player_environment = {"LD_PRELOAD": str(hook), "RIINA_RECENT_TEST_PATH": str(self.held)}

    def seed_desktop_list(self):
        ET.register_namespace("bookmark", BOOKMARK)
        root = ET.Element("xbel", version="1.0")
        when = "2026-01-01T00:00:00Z"
        entry = ET.SubElement(root, "bookmark", href=OTHER, added=when, modified=when, visited=when)
        metadata = ET.SubElement(ET.SubElement(entry, "info"), "metadata", owner="http://freedesktop.org")
        apps = ET.SubElement(metadata, f"{{{BOOKMARK}}}applications")
        ET.SubElement(apps, f"{{{BOOKMARK}}}application", name="OtherPlayer", exec="'other-player %u'",
                      count="1", modified=when)
        ET.ElementTree(root).write(self.desktop, encoding="utf-8", xml_declaration=True)

    def configure_provider(self, workspace, env):
        schemas = workspace / "privacy-schema"
        schemas.mkdir()
        (schemas / f"{SCHEMA}.gschema.xml").write_text(
            f'<schemalist><schema id="{SCHEMA}" path="/org/gnome/desktop/privacy/">'
            f'<key name="{REMEMBER}" type="b"><default>true</default></key></schema></schemalist>',
            encoding="utf-8",
        )
        subprocess.run(["glib-compile-schemas", "--strict", schemas], env=env, check=True, timeout=5)
        env.update(GSETTINGS_SCHEMA_DIR=str(schemas), GSETTINGS_BACKEND=self.backend)
        if self.backend == "dconf":
            profile = workspace / "dconf-profile"
            profile.write_text("user-db:riina_recent_smoke\n", encoding="utf-8")
            env["DCONF_PROFILE"] = str(profile)
            # The writer activated on this private bus must use the same test profile as its clients.
            subprocess.run(["dbus-update-activation-environment", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR",
                            "DCONF_PROFILE"], env=env, check=True, timeout=5)
        self.set_recording(env, True)

    def set_recording(self, env, enabled):
        value = "true" if enabled else "false"
        subprocess.run(["gsettings", "set", SCHEMA, REMEMBER, value], env=env, check=True, timeout=5)
        actual = subprocess.check_output(["gsettings", "get", SCHEMA, REMEMBER], env=env,
                                         text=True, timeout=5).strip()
        if actual != value:
            raise RuntimeError(f"The private {self.backend} provider returned {actual!r}, expected {value}")

    def desktop_entries(self):
        try:
            root = ET.parse(self.desktop).getroot()
        except ET.ParseError:
            return {}
        return {entry.attrib["href"]: [app.attrib["name"] for app in entry.iter(f"{{{BOOKMARK}}}application")]
                for entry in root.findall("bookmark")}

    def open_media(self, check, path):
        shutil.copyfile(self.fixture, path)
        with socket.socket(socket.AF_UNIX) as connection:
            connection.settimeout(3)
            connection.connect(str(check.ipc))
            request = {"command": ["loadfile", str(path), "replace"], "request_id": 88}
            connection.sendall((json.dumps(request) + "\n").encode())
            with connection.makefile() as stream:
                reply = json.loads(stream.readline())
        if reply.get("error") != "success":
            raise RuntimeError(f"The private player could not open {path.name}: {reply}")

    def verify(self, check, library):
        check.position_player(check.verify_fixture(library))
        initial = self.fixture.as_uri()
        held = self.held.as_uri()
        retained = {OTHER: ["OtherPlayer"]}
        check.wait("initial desktop registration", lambda: self.desktop_entries() == {**retained, initial: ["Riina"]})
        try:
            self.open_media(check, self.held)
            check.wait("queued path reaches the private resolution gate", self.resolving.is_file)
            check.wait("profile keeps the queued file in Open Recent", lambda: any(
                row["path"] in (str(self.held), held)
                for row in json.loads(self.preferences.read_text()).get("recent_open_documents", [])
            ))
            self.set_recording(check.env, False)
        finally:
            self.release.touch()

        original_entries = {**retained, initial: ["Riina"]}

        def rechecked_policy():
            entries = self.desktop_entries()
            if held in entries:
                raise RuntimeError("The queued file reached the desktop list after recording was disabled")
            return self.rechecked.is_file() and entries == original_entries

        check.wait("desktop writer rechecks the disabled setting", rechecked_policy)
        self.accessibility.enable()
        self.accessibility.activate(check, "File", "button")
        self.accessibility.activate(check, "Open Recent", "button", "menu item")
        self.accessibility.activate(check, "Clear Menu", "button", "menu item")
        check.wait("Clear Menu preserves the other application's entry", lambda: self.desktop_entries() == retained)
        self.set_recording(check.env, True)
        self.open_media(check, self.later)
        check.wait("desktop recording resumes", lambda: self.desktop_entries() == {**retained, self.later.as_uri(): ["Riina"]})
        check.wait("new media stays paused", lambda: check.playback("filename", "pause") == (self.later.name, True))
        (check.evidence / "recently-used-after-policy-change.xbel").write_bytes(self.desktop.read_bytes())
        check.close_player(check.wait("player for the resumed recording", check.player_view))
        print(f"{self.backend}: queued registration kept out of the desktop list, Clear Menu worked, recording resumed")
