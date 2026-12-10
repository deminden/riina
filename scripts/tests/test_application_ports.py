"""Keep the full Linux app's native dependencies in the port build gate."""
import importlib.util
import os
import plistlib
from pathlib import Path
import re
import struct
import tempfile
import unittest
from unittest.mock import patch
import xml.etree.ElementTree as ET

from workflow_reader import named_step, workflow

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("macos_bundle", ROOT / "scripts/package-macos-app.py")
macos_bundle = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(macos_bundle)

ARM64 = (0x0100000C, 0)
X86_64 = (0x01000007, 3)


def macho(target, *, platform=1, file_type=2, minimum=0x0E0000, legacy=False):
    if legacy:
        version = struct.pack("<4I", 0x24, 16, minimum, 0x1A0000)
    else:
        version = struct.pack("<6I", 0x32, 24, platform, minimum, 0x1A0000, 0)
    return struct.pack("<8I", 0xFEEDFACF, *target, file_type, 1, len(version), 0, 0) + version


def binary(path, content):
    path.write_bytes(content)
    path.chmod(0o755)
    return path


class ApplicationPortsTests(unittest.TestCase):
    def test_linux_build_provisions_and_probes_both_webview_libraries(self):
        job = workflow("application-ports.yml")["jobs"]["application"]
        setup = named_step(job, "Linux GUI build prerequisites")
        self.assertEqual(setup["if"], "runner.os == 'Linux'")
        packages = re.search(r"apt-get install -y (.+)", setup["run"]).group(1).split()
        self.assertTrue({"libgtk-3-dev", "libwebkit2gtk-4.1-dev", "pkg-config"} <= set(packages))
        self.assertIn("pkg-config --modversion gtk+-3.0 webkit2gtk-4.1", setup["run"])
        lint = named_step(job, "Full application lint")
        self.assertLess(job["steps"].index(setup), job["steps"].index(lint))

    def test_ports_build_and_test_the_application_as_well_as_libraries(self):
        job = workflow("application-ports.yml")["jobs"]["application"]
        for name, command in (
            ("Full application lint", "cargo clippy --workspace --all-targets --locked -- -D warnings"),
            ("Application and shared unit tests", "cargo test --workspace --locked --no-fail-fast"),
            ("Full application build", "cargo build -p riina --locked"),
        ):
            self.assertEqual(named_step(job, name)["run"], command)
        bundle = named_step(job, "Assemble and validate the macOS app bundle")
        self.assertEqual(bundle["if"], "runner.os == 'macOS'")
        self.assertIn("package-macos-app.py", bundle["run"])
        self.assertIn("plutil -lint", bundle["run"])
        self.assertIn("plutil -extract LSMinimumSystemVersion raw -expect string", bundle["run"])
        self.assertIn('sips -s format png "$RUNNER_TEMP/Riina.app/Contents/Resources/Riina.icns"', bundle["run"])
        self.assertIn('-verify_arch "$(uname -m)"', bundle["run"])

    def test_linux_player_runs_its_start_up_smoke_from_the_built_application(self):
        keep = named_step(workflow("application-ports.yml")["jobs"]["application"],
                          "Keep the Linux application for the start-up smoke")
        self.assertEqual(keep["if"], "runner.os == 'Linux'")
        self.assertEqual(keep["with"]["path"], "target/debug/riina")
        job = workflow("application-ports.yml")["jobs"]["linux-startup-smoke"]
        self.assertEqual(job["needs"], "application")
        self.assertRegex(job["container"]["image"], r"^ubuntu@sha256:[0-9a-f]{64}( # 26\.04)?$")
        smoke = named_step(job, "Player start-up smoke on X11")["run"]
        self.assertIn("runuser -u smoke --", smoke)
        self.assertIn("--startup-smoke", smoke)
        self.assertIn("libmpv2", named_step(job, "Start-up smoke prerequisites")["run"])
        evidence = named_step(job, "Preserve start-up smoke evidence")
        self.assertEqual(evidence["if"], "always()")

    def test_apple_targets_are_linted_from_linux_and_windows_on_its_own_runner(self):
        job = workflow("application-ports.yml")["jobs"]["cross-target-lint"]
        self.assertEqual(job["runs-on"], "ubuntu-24.04")
        toolchain = named_step(job, "Pinned Rust toolchain with lint targets")["run"]
        for target in ("aarch64-apple-darwin", "x86_64-apple-darwin"):
            self.assertIn(target, toolchain)
        # Windows is linted on its own runner: its resource compiler and
        # MSVC-only C build flags do not run on Linux.
        self.assertNotIn("x86_64-pc-windows-msvc", toolchain)
        windows = workflow("windows.yml")["jobs"]["windows"]
        self.assertIn("windows", windows["runs-on"])
        self.assertTrue(any(
            step.get("run") == "cargo clippy --workspace --all-targets --locked -- -D warnings"
            for step in windows["steps"]
        ))
        self.assertIn("--component clippy", toolchain)
        zig = named_step(job, "Pinned Zig C compiler for foreign build scripts")["run"]
        self.assertIn("ziglang==0.15.2 --hash=sha256:", zig)
        self.assertIn("--require-hashes", zig)
        self.assertIn("RIINA_ZIG=", zig)
        lint = named_step(job, "Cross-target strict lint")
        self.assertEqual(lint["run"], "cargo xtask check --targets")
        self.assertLess(job["steps"].index(named_step(job, "Pinned Rust toolchain with lint targets")),
                        job["steps"].index(lint))

    def test_packager_includes_the_dock_menu_and_optional_browser_link_registration(self):
        def ibtool(command, *, check):
            self.assertTrue(check)
            self.assertEqual(command[:3], ["xcrun", "ibtool", "--compile"])
            self.assertEqual(command[4], macos_bundle.DOCK_MENU)
            command[3].write_bytes(b"compiled Dock menu fixture")

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            executable = binary(root / "riina", macho(ARM64) + b"application fixture")
            launcher = binary(root / "riina-cli", macho(ARM64, minimum=0x0E0201) + b"terminal fixture")
            extension = ROOT / "browser" / "open-in-riina"
            for opt_in in (False, True):
                with self.subTest(browser_links=opt_in):
                    bundle = root / f"Riina-{int(opt_in)}.app"
                    with patch.object(macos_bundle.subprocess, "run", side_effect=ibtool):
                        macos_bundle.package_bundle(executable, bundle, opt_in)
                    contents = bundle / "Contents"
                    self.assertEqual((contents / "MacOS" / "riina").read_bytes(), executable.read_bytes())
                    self.assertEqual(
                        (contents / "MacOS" / "riina-cli").read_bytes(), launcher.read_bytes()
                    )
                    with (contents / "Info.plist").open("rb") as info:
                        metadata = plistlib.load(info)
                    self.assertEqual(metadata["AppleDockMenu"], "RiinaDockMenu")
                    self.assertEqual(metadata["LSMinimumSystemVersion"], "14.2.1")
                    self.assertNotIn("LSMinimumSystemVersionByArchitecture", metadata)
                    self.assertEqual(metadata["CFBundleIconFile"], "Riina.icns")
                    self.assertEqual(
                        (contents / "Resources" / metadata["CFBundleIconFile"]).read_bytes(),
                        macos_bundle.APP_ICON.read_bytes(),
                    )
                    self.assertEqual(
                        (contents / "Resources/RiinaDockMenu.nib").read_bytes(),
                        b"compiled Dock menu fixture",
                    )
                    self.assertEqual(metadata["NSServices"], [{
                        "NSMenuItem": {"default": "Riina: Open URL"},
                        "NSMessage": "riinaOpenSelectedURL",
                        "NSSendTypes": ["public.utf8-plain-text"],
                    }])
                    packages = [
                        item for item in metadata["CFBundleDocumentTypes"]
                        if "iinaplgz" in item.get("CFBundleTypeExtensions", ())
                    ]
                    self.assertEqual(len(packages), 1)
                    self.assertEqual(packages[0]["LSItemContentTypes"], ["io.iina.iinaplgz"])
                    self.assertEqual(packages[0]["LSHandlerRank"], "Alternate")
                    imported_package = next(
                        declaration for declaration in metadata["UTImportedTypeDeclarations"]
                        if declaration["UTTypeIdentifier"] == "io.iina.iinaplgz"
                    )
                    self.assertEqual(imported_package["UTTypeConformsTo"], ["com.pkware.zip-archive"])
                    folders = [
                        item for item in metadata["CFBundleDocumentTypes"]
                        if "public.folder" in item["LSItemContentTypes"]
                    ]
                    self.assertEqual(folders, [{
                        "CFBundleTypeName": "Folder", "CFBundleTypeRole": "Viewer",
                        "LSHandlerRank": "Alternate", "LSItemContentTypes": ["public.folder"],
                    }])
                    if opt_in:
                        self.assertEqual(metadata["CFBundleURLTypes"][0]["CFBundleURLSchemes"], ["riina"])
                    else:
                        self.assertNotIn("CFBundleURLTypes", metadata)
                    resources = contents / "Resources" / "browser-extension"
                    self.assertEqual(
                        {item.name: item.read_bytes() for item in resources.iterdir()},
                        {item.name: item.read_bytes() for item in extension.iterdir()},
                    )

    def test_packager_rejects_mismatched_and_non_macos_inputs_before_running_ibtool(self):
        cases = [
            (macho(X86_64), "matching macOS architectures"),
            (macho(ARM64, platform=2), "linked for macOS"),
            (macho(ARM64, file_type=6), "64-bit macOS executable"),
            (macho(ARM64)[:-1], "load command size"),
            (macho(ARM64, minimum=0), "missing Mach-O minimum macOS version"),
            (b"MZ" + bytes(60), "64-bit macOS executable"),
        ]
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            executable = binary(root / "riina", macho(ARM64))
            launcher = root / "riina-cli"
            bundle = root / "Riina.app"
            with patch.object(macos_bundle.subprocess, "run") as ibtool:
                for content, message in cases:
                    with self.subTest(message=message):
                        binary(launcher, content)
                        with self.assertRaisesRegex(ValueError, message):
                            macos_bundle.package_bundle(executable, bundle, False)
                        self.assertEqual(set(root.iterdir()), {executable, launcher})
                if os.name == "posix":
                    launcher.write_bytes(macho(ARM64))
                    launcher.chmod(0o644)
                    with self.assertRaisesRegex(ValueError, "executable permissions"):
                        macos_bundle.package_bundle(executable, bundle, False)
                ibtool.assert_not_called()

    def test_packager_removes_staging_when_xcode_tools_are_unavailable(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            executable = binary(root / "riina", macho(ARM64))
            launcher = binary(root / "riina-cli", macho(ARM64))
            with patch.object(macos_bundle.subprocess, "run", side_effect=FileNotFoundError):
                with self.assertRaisesRegex(ValueError, "xcrun is required"):
                    macos_bundle.package_bundle(executable, root / "Riina.app", False)
            self.assertEqual(set(root.iterdir()), {executable, launcher})

    def test_universal_executables_validate_every_slice_and_report_each_minimum(self):
        arm, intel = macho(ARM64, minimum=0x0E0000), macho(X86_64, minimum=0x0D0200)
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "universal"
            launcher = Path(temporary) / "launcher"
            for magic, record, final_fields in [
                (0xCAFEBABE, struct.Struct(">5I"), (3,)),
                (0xCAFEBABF, struct.Struct(">IIQQII"), (3, 0)),
            ]:
                with self.subTest(magic=magic):
                    arm_start = 8 + 2 * record.size
                    intel_start = arm_start + len(arm)
                    header = struct.pack(">2I", magic, 2)
                    arm_record = record.pack(*ARM64, arm_start, len(arm), *final_fields)
                    intel_record = record.pack(*X86_64, intel_start, len(intel), *final_fields)
                    # Table entries need not follow the order of the slices on disk.
                    table = header + intel_record + arm_record
                    binary(path, table + arm + intel)
                    binary(launcher, table + macho(ARM64, minimum=0x0E0201)
                           + macho(X86_64, minimum=0x0D0000))
                    self.assertEqual(macos_bundle.deployment_metadata(path, launcher), {
                        "LSMinimumSystemVersion": "13.2.0",
                        "LSMinimumSystemVersionByArchitecture": {
                            "arm64": "14.2.1",
                            "x86_64": "13.2.0",
                        },
                    })
                    binary(path, header + intel_record + arm_record + arm + macho(X86_64, platform=7))
                    with self.assertRaisesRegex(ValueError, "linked for macOS"):
                        macos_bundle.executable_deployment(path)
                    overlapping = record.pack(*X86_64, arm_start, len(intel), *final_fields)
                    binary(path, header + arm_record + overlapping + arm + intel)
                    with self.assertRaisesRegex(ValueError, "slice bounds"):
                        macos_bundle.executable_deployment(path)

    def test_executable_deployment_reads_legacy_macos_version_command(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = binary(Path(temporary) / "riina", macho(X86_64, minimum=0x0A0F07, legacy=True))
            self.assertEqual(macos_bundle.executable_deployment(path), {X86_64: 0x0A0F07})

    def test_apple_dock_menu_connects_the_application_to_two_launch_actions(self):
        dock_menu = ET.parse(macos_bundle.DOCK_MENU).getroot()
        menu = dock_menu.find("./objects/menu[@customClass='RiinaDockMenu']")
        connection = dock_menu.find("./objects/customObject[@customClass='NSApplication']"
                                    "/connections/outlet[@property='dockMenu']")
        self.assertEqual(connection.get("destination"), menu.get("id"))
        self.assertEqual(
            [(item.get("tag"), item.get("title")) for item in menu.findall("./items/menuItem")],
            [("1", "Open…"), ("2", "Open URL…")],
        )

    def test_application_jobs_share_no_duplicate_core_workflow(self):
        self.assertFalse((ROOT / ".github/workflows/core.yml").exists())
        for name, key, unit_tests in (
            ("windows.yml", "windows", "Domain tests"),
            ("application-ports.yml", "application", "Application and shared unit tests"),
        ):
            job = workflow(name)["jobs"][key]
            restore = named_step(job, "Restore Rust dependency and compiler outputs")
            save = named_step(job, "Preserve compiler outputs")
            self.assertTrue(restore["uses"].startswith("actions/cache/restore@"))
            self.assertTrue(save["uses"].startswith("actions/cache/save@"))
            self.assertIn("hashFiles('rust-toolchain.toml', 'Cargo.lock'", restore["with"]["key"])
            self.assertIn("cargo test --workspace --locked", named_step(job, unit_tests)["run"])

    def test_windows_native_push_job_uses_the_verified_development_archive(self):
        job = workflow("windows.yml")["jobs"]["native"]
        self.assertEqual(job["if"], "github.event_name == 'push'")
        cache = named_step(job, "Restore the pinned development runtime archive")
        self.assertIn("hashFiles('scripts/fetch-mpv.ps1')", cache["with"]["key"])
        unpack = named_step(job, "Verify and unpack the pinned development DLL")
        tests = named_step(job, "Native engine tests with null output")
        self.assertIn("./scripts/fetch-mpv.ps1", unpack["run"])
        self.assertIn("cargo xtask native", tests["run"])
        self.assertLess(job["steps"].index(unpack), job["steps"].index(tests))
        scope = named_step(job, "Verification scope")
        self.assertIn("GUI, HDR, hardware decoding and audible output require separate evidence", scope["run"])

    def test_windows_checks_settings_routes_before_rust_compilation(self):
        job = workflow("windows.yml")["jobs"]["windows"]
        integrity = named_step(job, "Reference integrity and traceability")
        self.assertIn("python scripts/check-settings-navigation.py", integrity["run"].splitlines())
        lint = named_step(job, "Lint")
        self.assertLess(job["steps"].index(integrity), job["steps"].index(lint))


if __name__ == "__main__":
    unittest.main()
