"""The start-up smoke run on Linux: the player drives its own checks and writes
the same report that the Windows package smoke validates."""

import json
from pathlib import Path
from runpy import run_path


validate = run_path(str(Path(__file__).with_name("check-gui-smoke.py")))["validate"]


class StartupSmokeCheck:
    def __init__(self, workspace, fixture, env):
        self.player = workspace / "riina"
        self.fixture = fixture
        self.report = workspace / "gui-smoke.json"
        # The run needs playback to start by itself and to continue until it quits.
        preferences = workspace / "config/riina/preferences.json"
        settings = json.loads(preferences.read_text())
        settings["pause_when_open"] = False
        settings["advanced"]["user_options"].append({"name": "loop-file", "value": "inf"})
        preferences.write_text(json.dumps(settings))
        env["RIINA_GUI_SMOKE_REPORT"] = str(self.report)

    def verify(self, check, library):
        # The player quits itself; its own deadline is 40 seconds after start-up.
        if check.process.wait(timeout=90) != 0:
            raise RuntimeError(f"The player exited with {check.process.returncode}")
        if not self.report.is_file():
            raise RuntimeError("The player wrote no start-up smoke report")
        report = json.loads(self.report.read_text(encoding="utf-8"))
        (check.evidence / "gui-smoke.json").write_text(json.dumps(report, indent=2))
        validate(report, self.player, check.process.pid, self.fixture)
        print(f"Linux start-up smoke accepted: {len(report['checks'])} checks in {report['elapsed_ms']} ms")
