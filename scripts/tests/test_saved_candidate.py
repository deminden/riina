"""Reuse a built binary without accepting failed build gates or foreign artifacts."""
import copy
import hashlib
import importlib.util
import io
from pathlib import Path
import shutil
import tarfile
import tempfile
import unittest

from workflow_reader import action_step, named_step, workflow
from unittest.mock import patch


def module(name, filename):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).parents[1] / filename)
    result = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(result)
    return result


candidate = module("candidate", "select-windows-candidate.py")
graphics = module("graphics", "prepare-windows-ci-graphics.py")


class SavedCandidateTests(unittest.TestCase):
    def inputs(self):
        return [
            {"id": 42, "status": "completed", "event": "workflow_dispatch",
             "path": ".github/workflows/release.yml", "head_sha": "a" * 40,
             "repository": {"full_name": "owner/riina"},
             "head_repository": {"full_name": "owner/riina"}},
            [{"name": "windows-package", "conclusion": "failure", "steps": [
                {"name": name, "conclusion": "success"} for name in candidate.REQUIRED_STEPS
            ] + [{"name": "Exercise the extracted application and native controls", "conclusion": "failure"}]}],
            [{"id": 7, "name": "windows-package", "expired": False,
              "workflow_run": {"id": 42, "head_sha": "a" * 40}}],
        ]

    def select(self, inputs):
        return candidate.select(*inputs, "owner/riina", 42)

    def test_successful_build_can_be_retested_after_gui_failure(self):
        self.assertEqual(self.select(self.inputs()), {
            "source_sha": "a" * 40, "artifact_id": 7, "candidate_run_id": 42})

    def test_saved_installer_requires_build_but_retries_failed_lifecycle(self):
        inputs = self.inputs()
        steps = inputs[1][0]["steps"]
        steps.extend([
            {"name": "Build installer from the same portable payload", "conclusion": "success"},
            {"name": "Verify installed application, reinstall and uninstall", "conclusion": "failure"},
        ])
        self.assertEqual(self.select(inputs)["candidate_run_id"], 42)
        steps[-2]["conclusion"] = "failure"
        with self.assertRaises(ValueError):
            self.select(inputs)

    def test_every_required_original_build_gate_must_succeed(self):
        for name in candidate.REQUIRED_STEPS:
            for conclusion in ("failure", "skipped", None):
                with self.subTest(step=name, conclusion=conclusion):
                    inputs = self.inputs()
                    next(s for s in inputs[1][0]["steps"] if s["name"] == name)["conclusion"] = conclusion
                    with self.assertRaises(ValueError):
                        self.select(inputs)

    def test_missing_or_duplicate_job_step_and_artifact_are_rejected(self):
        for index in (1, 2):
            for duplicate in (False, True):
                inputs = self.inputs()
                inputs[index] = inputs[index] * 2 if duplicate else []
                with self.subTest(index=index, duplicate=duplicate), self.assertRaises(ValueError):
                    self.select(inputs)
        for duplicate in (False, True):
            inputs = self.inputs()
            steps = inputs[1][0]["steps"]
            steps.append(copy.deepcopy(steps[0])) if duplicate else steps.pop(0)
            with self.assertRaises(ValueError):
                self.select(inputs)

    def test_other_repository_workflow_revision_or_incomplete_run_is_rejected(self):
        for field, value in (("id", 99), ("status", "in_progress"), ("event", "pull_request"),
                             ("path", ".github/workflows/other.yml"), ("head_sha", "main"),
                             ("repository", {"full_name": "foreign/riina"}),
                             ("head_repository", {"full_name": "foreign/riina"})):
            inputs = self.inputs()
            inputs[0][field] = value
            with self.subTest(field=field), self.assertRaises(ValueError):
                self.select(inputs)

    def test_expired_and_mismatched_artifacts_are_rejected(self):
        for field, value in (("id", True), ("id", 0), ("expired", True), ("expired", "false"),
                             ("workflow_run", {"id": 99, "head_sha": "a" * 40}),
                             ("workflow_run", {"id": 42, "head_sha": "b" * 40})):
            inputs = self.inputs()
            inputs[2][0][field] = value
            with self.subTest(field=field, value=value), self.assertRaises(ValueError):
                self.select(inputs)


@unittest.skipUnless(shutil.which("tar"), "Requires the CI archive extractor")
class CiGraphicsTests(unittest.TestCase):
    def test_only_reviewed_dlls_are_staged_and_application_is_unchanged(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            app = root / "app"
            app.mkdir()
            (app / "riina.exe").write_bytes(b"unchanged application")
            archive = root / "mesa.tar"
            with tarfile.open(archive, "w") as output:
                for name in (*graphics.FILES, "unrelated.dll"):
                    data = name.encode()
                    item = tarfile.TarInfo("x64/" + name)
                    item.size = len(data)
                    output.addfile(item, io.BytesIO(data))
            digest = hashlib.sha256(archive.read_bytes()).hexdigest()
            with self.assertRaisesRegex(ValueError, "checksum"):
                graphics.prepare(archive, app)
            self.assertEqual(list(app.iterdir()), [app / "riina.exe"])
            with patch.object(graphics, "ARCHIVE_SHA256", digest):
                graphics.prepare(archive, app)
                with self.assertRaisesRegex(ValueError, "replace"):
                    graphics.prepare(archive, app)
            self.assertEqual((app / "riina.exe").read_bytes(), b"unchanged application")
            self.assertEqual({p.name for p in app.iterdir()}, {"riina.exe", *graphics.FILES})
            for name in graphics.FILES:
                self.assertEqual((app / name).read_bytes(), name.encode())
            tests = root / "deps"
            tests.mkdir()
            with patch.object(graphics, "ARCHIVE_SHA256", digest):
                graphics.prepare_tests(archive, tests)
                # A restored cache that already holds the same files is accepted.
                graphics.prepare_tests(archive, tests)
                (tests / graphics.FILES[0]).write_bytes(b"other driver")
                with self.assertRaisesRegex(ValueError, "replace"):
                    graphics.prepare_tests(archive, tests)
            self.assertEqual({p.name for p in tests.iterdir()}, set(graphics.FILES))


class ReverificationWorkflowTests(unittest.TestCase):
    def test_reverification_has_no_build_and_publishes_only_after_smoke(self):
        job = workflow("verify-windows-package.yml")["jobs"]["verify"]
        steps = job["steps"]
        for step in steps:
            run = step.get("run", "")
            self.assertNotIn("cargo build", run)
            self.assertNotIn("build-windows.sh", run)
            self.assertNotIn("release create", run)
        checkout = action_step(job, "actions/checkout", path="candidate-source")
        self.assertEqual(checkout["with"]["ref"], "${{ steps.candidate.outputs.source_sha }}")
        download = action_step(job, "actions/download-artifact")
        self.assertEqual(download["with"]["artifact-ids"], "${{ steps.candidate.outputs.artifact_id }}")
        audit = named_step(job, "Verify original archive and exact corresponding source")
        self.assertIn("check-release-artifacts.py package", audit["run"])
        self.assertIn("--source candidate-source", audit["run"])
        graphics = named_step(job, "Supply software OpenGL for the hosted test only")
        self.assertIn("prepare-windows-ci-graphics.py", graphics["run"])
        self.assertLess(steps.index(audit), steps.index(graphics))
        smoke = named_step(job, "Exercise the unchanged application binary")
        self.assertIn("smoke-windows-package.ps1", smoke["run"])
        assets = named_step(job, "Preserve verified original release assets")
        self.assertEqual(assets["with"]["name"], "verified-release-assets")
        self.assertLess(steps.index(smoke), steps.index(assets))
        self.assertNotIn("always()", assets.get("if", ""))


if __name__ == "__main__":
    unittest.main()
