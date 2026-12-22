"""Open files in Riina the way Explorer does and check which windows result.

Explorer starts one process for each selected file. Each scenario runs the real
application on a private Windows desktop with a disposable profile, so it neither
takes focus nor reads the user's settings.
"""

import argparse
import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time


KERNEL = ctypes.WinDLL("kernel32", use_last_error=True)
USER = ctypes.WinDLL("user32", use_last_error=True)
GENERIC_ALL = 0x10000000
CREATE_UNICODE_ENVIRONMENT = 0x400
WAIT_TIMEOUT = 0x102
WM_CLOSE = 0x10
ENUM_WINDOW = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

USER.CreateDesktopW.restype = wintypes.HANDLE
USER.CreateDesktopW.argtypes = [
    wintypes.LPCWSTR, wintypes.LPCWSTR, ctypes.c_void_p, wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p
]
USER.CloseDesktop.argtypes = [wintypes.HANDLE]
USER.EnumDesktopWindows.argtypes = [wintypes.HANDLE, ENUM_WINDOW, wintypes.LPARAM]
USER.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
USER.GetWindow.argtypes = [wintypes.HWND, wintypes.UINT]
USER.GetWindow.restype = wintypes.HWND
USER.IsWindowVisible.argtypes = [wintypes.HWND]
USER.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
USER.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
KERNEL.WaitForSingleObject.argtypes = [wintypes.HANDLE, wintypes.DWORD]
KERNEL.TerminateProcess.argtypes = [wintypes.HANDLE, wintypes.UINT]
KERNEL.CloseHandle.argtypes = [wintypes.HANDLE]
KERNEL.GetProcessTimes.argtypes = [wintypes.HANDLE] + [ctypes.POINTER(wintypes.FILETIME)] * 4


class StartupInfo(ctypes.Structure):
    _fields_ = [
        ("cb", wintypes.DWORD), ("lpReserved", wintypes.LPWSTR), ("lpDesktop", wintypes.LPWSTR),
        ("lpTitle", wintypes.LPWSTR), ("dwX", wintypes.DWORD), ("dwY", wintypes.DWORD),
        ("dwXSize", wintypes.DWORD), ("dwYSize", wintypes.DWORD), ("dwXCountChars", wintypes.DWORD),
        ("dwYCountChars", wintypes.DWORD), ("dwFillAttribute", wintypes.DWORD), ("dwFlags", wintypes.DWORD),
        ("wShowWindow", wintypes.WORD), ("cbReserved2", wintypes.WORD), ("lpReserved2", ctypes.c_void_p),
        ("hStdInput", wintypes.HANDLE), ("hStdOutput", wintypes.HANDLE), ("hStdError", wintypes.HANDLE),
    ]


class ProcessInformation(ctypes.Structure):
    _fields_ = [
        ("hProcess", wintypes.HANDLE), ("hThread", wintypes.HANDLE),
        ("dwProcessId", wintypes.DWORD), ("dwThreadId", wintypes.DWORD),
    ]


class Process:
    def __init__(self, information):
        self.handle = information.hProcess
        self.pid = information.dwProcessId
        KERNEL.CloseHandle(information.hThread)

    def running(self):
        return KERNEL.WaitForSingleObject(self.handle, 0) == WAIT_TIMEOUT

    def cpu_seconds(self):
        created, exited, kernel, user = (wintypes.FILETIME() for _ in range(4))
        if not KERNEL.GetProcessTimes(self.handle, created, exited, kernel, user):
            raise ctypes.WinError(ctypes.get_last_error())
        return sum((part.dwHighDateTime << 32 | part.dwLowDateTime) / 1e7 for part in (kernel, user))


class Session:
    """One disposable profile and private desktop."""

    def __init__(self, executable, preferences):
        self.executable = executable
        self.root = Path(tempfile.mkdtemp(prefix="riina-documents-"))
        profile = self.root / "riina"
        profile.mkdir()
        settings = {
            "pause_when_open": False,
            "playlist_auto_add": False,
            "quit_when_no_opened_window": True,
            "advanced": {
                "enabled": True,
                "user_options": [{"name": "ao", "value": "null"}, {"name": "loop-file", "value": "inf"}],
            },
            **preferences,
        }
        (profile / "preferences.json").write_text(json.dumps(settings), encoding="utf-8")
        self.name = f"RiinaDocuments{os.getpid()}-{time.monotonic_ns()}"
        self.desktop = USER.CreateDesktopW(self.name, None, None, 0, GENERIC_ALL, None)
        if not self.desktop:
            raise ctypes.WinError(ctypes.get_last_error())
        self.processes = []

    def __enter__(self):
        return self

    def __exit__(self, *_):
        for frame in self.frames():
            USER.PostMessageW(frame[0], WM_CLOSE, 0, 0)
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline and any(process.running() for process in self.processes):
            time.sleep(0.1)
        for process in self.processes:
            if process.running():
                # Only processes this session started are ended.
                KERNEL.TerminateProcess(process.handle, 1)
                KERNEL.WaitForSingleObject(process.handle, 5000)
            KERNEL.CloseHandle(process.handle)
        USER.CloseDesktop(self.desktop)
        shutil.rmtree(self.root, ignore_errors=True)

    def launch(self, *arguments):
        environment = {**os.environ, "LOCALAPPDATA": str(self.root)}
        block = ctypes.create_unicode_buffer(
            "\0".join(f"{name}={value}" for name, value in sorted(environment.items())) + "\0\0"
        )
        startup = StartupInfo(cb=ctypes.sizeof(StartupInfo), lpDesktop=self.name)
        information = ProcessInformation()
        command = ctypes.create_unicode_buffer(
            subprocess.list2cmdline([str(self.executable), *map(str, arguments)])
        )
        if not KERNEL.CreateProcessW(
            None, command, None, None, False, CREATE_UNICODE_ENVIRONMENT, block, None,
            ctypes.byref(startup), ctypes.byref(information),
        ):
            raise ctypes.WinError(ctypes.get_last_error())
        process = Process(information)
        self.processes.append(process)
        return process

    def frames(self):
        """Return visible player frames. Control surfaces and other Riina windows are left out."""
        found = []

        def visit(window, _):
            title = ctypes.create_unicode_buffer(512)
            USER.GetWindowTextW(window, title, len(title))
            owner = 4
            if USER.IsWindowVisible(window) and not USER.GetWindow(window, owner) and title.value.endswith("riina"):
                pid = wintypes.DWORD()
                USER.GetWindowThreadProcessId(window, ctypes.byref(pid))
                found.append((window, title.value, pid.value))
            return True

        USER.EnumDesktopWindows(self.desktop, ENUM_WINDOW(visit), 0)
        ours = {process.pid for process in self.processes}
        return [frame for frame in found if frame[2] in ours]

    def titles(self):
        return sorted(title for _, title, _ in self.frames())

    def running(self):
        return sum(process.running() for process in self.processes)

    def settle(self, processes, names, timeout=25):
        """Wait for the expected players, then make sure no extra one follows."""
        def ready():
            titles = self.titles()
            return (
                self.running() == processes
                and len(titles) == len(names)
                and all(any(name in title for title in titles) for name in names)
            )

        deadline = time.monotonic() + timeout
        while not ready():
            if time.monotonic() > deadline:
                raise AssertionError(
                    f"expected {processes} process and windows {names}, "
                    f"found {self.running()} and {self.titles()}\n{self.log()}"
                )
            time.sleep(0.1)
        time.sleep(1.5)
        if not ready():
            raise AssertionError(f"windows changed after opening: {self.running()} and {self.titles()}")

    def log(self):
        path = self.root / "riina" / "riina.log"
        return path.read_text(encoding="utf-8", errors="replace")[-3000:] if path.exists() else ""


def separate_windows(executable, files):
    first, second, third = files
    with Session(executable, {}) as session:
        session.launch(first)
        session.settle(1, [first.stem])
        for file in (second, third):
            session.launch(file)
        session.settle(1, [file.stem for file in files])
        # A file that is already open and a launch without files add nothing.
        session.launch(first)
        session.launch()
        session.settle(1, [file.stem for file in files])


def simultaneous_cold_start(executable, files):
    with Session(executable, {}) as session:
        for file in files:
            session.launch(file)
        session.settle(1, [file.stem for file in files])


def grouped_selection(executable, files):
    with Session(executable, {"group_simultaneous_opens_in_playlist": True}) as session:
        for file in files:
            session.launch(file)
        deadline = time.monotonic() + 25
        while time.monotonic() < deadline and (session.running() != 1 or len(session.titles()) != 1):
            time.sleep(0.1)
        time.sleep(1.5)
        if session.running() != 1 or len(session.titles()) != 1:
            raise AssertionError(f"expected one grouped player, found {session.titles()}\n{session.log()}")


def single_window(executable, files):
    first, second, _ = files
    with Session(executable, {"allow_multiple_windows": False}) as session:
        session.launch(first)
        session.settle(1, [first.stem])
        session.launch(second)
        session.settle(1, [second.stem])


def idle_cost(executable, files, seconds):
    """Report the CPU time one player uses while its controls are hidden."""
    with Session(executable, {}) as session:
        process = session.launch(files[0])
        session.settle(1, [files[0].stem])
        time.sleep(5)
        before = process.cpu_seconds()
        time.sleep(seconds)
        return (process.cpu_seconds() - before) / seconds * 100


SCENARIOS = [separate_windows, simultaneous_cold_start, grouped_selection, single_window]


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    parser.add_argument("fixture", type=Path, help="a short video; copies stand in for the selected files")
    parser.add_argument("--cpu", type=float, metavar="SECONDS", help="only measure one player's CPU time")
    arguments = parser.parse_args()
    executable = arguments.executable.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="riina-documents-media-") as media:
        files = [Path(media) / f"{name} clip{arguments.fixture.suffix}" for name in ("alpha", "beta", "gamma")]
        for file in files:
            shutil.copyfile(arguments.fixture, file)
        if arguments.cpu:
            print(f"{idle_cost(executable, files, arguments.cpu):.1f}% of one core")
            return 0
        failures = 0
        for scenario in SCENARIOS:
            try:
                scenario(executable, files)
                print(f"passed {scenario.__name__}")
            except AssertionError as error:
                failures += 1
                print(f"FAILED {scenario.__name__}: {error}")
        return int(failures != 0)


if __name__ == "__main__":
    sys.exit(main())
