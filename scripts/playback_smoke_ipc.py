"""Use the JSON IPC socket belonging to an isolated playback test."""

from contextlib import contextmanager
import json
import socket
import time


class MpvCommandError(RuntimeError):
    def __init__(self, error):
        self.error = error
        super().__init__(f"mpv command failed: {error}")


class MpvIpc:
    def __init__(self, stream):
        self.stream = stream
        self.request_id = 0

    def command(self, *args):
        self.request_id += 1
        request = {"command": args, "request_id": self.request_id}
        self.stream.write((json.dumps(request) + "\n").encode())
        self.stream.flush()
        while True:
            line = self.stream.readline()
            if not line:
                raise RuntimeError("mpv IPC closed before replying")
            reply = json.loads(line)
            if reply.get("request_id") == self.request_id:
                if reply.get("error") != "success":
                    raise MpvCommandError(reply.get("error"))
                return reply.get("data")


@contextmanager
def connect_mpv(endpoint, deadline):
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as connection:
        connection.settimeout(5)
        while True:
            try:
                connection.connect(str(endpoint))
                break
            except (FileNotFoundError, ConnectionRefusedError):
                if time.monotonic() >= deadline:
                    raise RuntimeError("mpv IPC did not become ready") from None
                time.sleep(0.1)
        with connection.makefile("rwb") as stream:
            yield MpvIpc(stream)
