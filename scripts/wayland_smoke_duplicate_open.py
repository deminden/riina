"""Repeat a desktop document open while its loopback stream is still pending."""

from contextlib import ExitStack, contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import shlex
import subprocess
import threading


class HeldDocument:
    def __init__(self, path):
        self.path = path
        self._changed = threading.Condition()
        self._count = 0
        self._ready = threading.Event()

    @property
    def request_count(self):
        with self._changed:
            return self._count

    def wait_for_extra_request(self, previous, timeout):
        with self._changed:
            return self._changed.wait_for(lambda: self._count > previous, timeout=timeout)

    def release(self):
        self._ready.set()

    def receive(self):
        with self._changed:
            self._count += 1
            self._changed.notify_all()
        return self._ready.wait(25)


@contextmanager
def hold_document(workspace, clip, filename="Delayed clip.url"):
    document = HeldDocument(workspace / filename)

    class HeldClip(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_GET(self):
            if self.path != "/delayed.avi":
                self.send_error(404)
                return
            if not document.receive():
                self.send_error(504)
                return
            self.send_response(200)
            self.send_header("Content-Length", str(len(clip)))
            self.end_headers()
            try:
                self.wfile.write(clip)
            except (BrokenPipeError, ConnectionResetError):
                # The application can close while the held response is released.
                pass

    with ThreadingHTTPServer(("127.0.0.1", 0), HeldClip) as server:
        address = f"http://127.0.0.1:{server.server_port}/delayed.avi"
        document.path.write_text(f"[InternetShortcut]\nURL={address}\n")
        worker = threading.Thread(target=server.serve_forever)
        worker.start()
        try:
            yield document
        finally:
            document.release()
            server.shutdown()
            worker.join()


class DuplicateOpenCheck:
    def __init__(self, workspace, player, fixture):
        self.workspace = workspace
        self.player = player
        self.clip = fixture.read_bytes()
        preferences = workspace / "config/riina/preferences.json"
        values = json.loads(preferences.read_text())
        values.update(allow_multiple_windows=True, allow_duplicate_players=False,
                      group_simultaneous_opens_in_playlist=False)
        preferences.write_text(json.dumps(values))

    def submit(self, check, path, count):
        with ExitStack() as stack:
            clients = []
            try:
                for _ in range(count):
                    clients.append(stack.enter_context(
                        subprocess.Popen([self.player, "--desktop-open", path], env=check.env)))
                if any(client.wait(timeout=7) != 0 for client in clients):
                    raise RuntimeError("The desktop launcher did not acknowledge a selection")
            finally:
                for client in clients:
                    if client.poll() is None:
                        client.kill()

    def submit_from_desktop(self, check, path):
        status = self.workspace / "desktop-open-status"
        status.unlink(missing_ok=True)
        launcher = self.workspace / "desktop-open.sh"
        command = shlex.join([str(self.player), "--desktop-open", str(path)])
        launcher.write_text(
            f'[ -n "$XDG_ACTIVATION_TOKEN" ] && {command}\n'
            f'printf "%s\\n" "$?" > {shlex.quote(str(status))}\n'
        )
        reply = check.sway(f"exec sh {shlex.quote(str(launcher))}")
        if not reply or not all(result["success"] for result in reply):
            raise RuntimeError(f"Sway did not launch the desktop command: {reply}")
        result = check.wait("the compositor launch to exit",
                            lambda: status.is_file() and status.read_text().strip())
        if result != "0":
            raise RuntimeError("The desktop command failed or did not receive an activation token")

    def set_activation_policy(self, check, policy):
        reply = check.sway(f"focus_on_window_activation {policy}")
        if not reply or not all(result["success"] for result in reply):
            raise RuntimeError(f"Sway did not apply the test focus policy: {reply}")

    def verify(self, check, library):
        primary = check.verify_fixture(library)
        primary_id = check.window_id(primary)

        def player_ids():
            return {check.window_id(view) for view in check.player_views()
                    if view.get("name") != "Open URL"}

        with hold_document(self.workspace, self.clip) as document:
            try:
                self.submit(check, document.path, 2)
                check.wait("the pending HTTP request", lambda: document.request_count)
                if document.wait_for_extra_request(1, timeout=6):
                    raise RuntimeError("Two desktop activations started two loads of the same stream")
                pending = player_ids()
                if len(pending) != 2 or primary_id not in pending:
                    raise RuntimeError(f"Expected the original and one opening player, found {pending}")
                print("Two desktop opens shared one pending HTTP request and player", flush=True)

                document.release()
                opening_id, = pending - {primary_id}
                check.wait("the opening player to decode the clip",
                           lambda: check.capture(check.window_by_id(opening_id), "opened"), timeout=60)
                check.wait("stream progress window to close", lambda: check.player_view("Open URL") is None)
                check.focus_window(primary)
                check.wait("the original player to take focus", lambda: (
                    (view := check.window_by_id(primary_id)) and check.is_focused(view)))
                previous_requests = document.request_count
                self.set_activation_policy(check, "urgent")
                self.submit_from_desktop(check, document.path)
                check.wait("the decoded player's urgency hint under Sway's default policy", lambda: (
                    (view := check.window_by_id(opening_id)) and view["urgent"]))
                if not check.is_focused(check.window_by_id(primary_id)):
                    raise RuntimeError("The desktop open bypassed Sway's focus policy")
                print("The compositor marked the reused player urgent under its default policy", flush=True)

                self.set_activation_policy(check, "smart")
                self.submit_from_desktop(check, document.path)
                check.wait("the decoded player's desktop activation", lambda: (
                    (view := check.window_by_id(opening_id)) and check.is_focused(view)))
                if document.wait_for_extra_request(previous_requests, timeout=6):
                    raise RuntimeError("Reopening the decoded stream issued another HTTP request")
                if player_ids() != pending:
                    raise RuntimeError("Reopening the decoded stream created another player")
                print("The compositor activated the same player after decode", flush=True)
            finally:
                document.release()
                if check.process.poll() is None:
                    for view in check.player_views():
                        if check.window_id(view) != primary_id:
                            check.dismiss_window(view)
                    check.close_player(primary)
