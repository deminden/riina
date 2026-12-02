#!/usr/bin/env python3
"""Assemble the app bundle metadata and executable required by Launch Services."""

from __future__ import annotations

import argparse
import csv
import os
import plistlib
import shutil
import struct
import subprocess
import tempfile
import tomllib
from pathlib import Path
from typing import BinaryIO


ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "config" / "default-file-types.csv"
OPEN_EXTENSIONS = ROOT / "config" / "macos-open-extensions.csv"
BROWSER_EXTENSION = ROOT / "browser" / "open-in-riina"
DOCK_MENU = ROOT / "packaging" / "macos" / "RiinaDockMenu.xib"
APP_ICON = ROOT / "assets" / "branding" / "macos" / "Riina.icns"
PLUGIN_PACKAGE_UTI = "io.iina.iinaplgz"
CATEGORY_PARENT = {
    "video": "public.movie",
    "audio": "public.audio",
    "playlist": "public.text",
}

MACH_HEADER = struct.Struct("<8I")
MACH_O_64 = 0xFEEDFACF
MACH_EXECUTABLE = 2
MACOS = 1
ARCHITECTURES = {0x01000007: "x86_64", 0x0100000C: "arm64"}
UNIVERSAL_TABLES = {
    b"\xca\xfe\xba\xbe": struct.Struct(">5I"),
    b"\xca\xfe\xba\xbf": struct.Struct(">IIQQII"),
}
MINIMUM_VERSION_PLATFORMS = {0x24: MACOS, 0x25: 2, 0x2F: 3, 0x30: 4}
BUILD_VERSION = 0x32


def executable_slice(stream: BinaryIO, offset: int, size: int) -> tuple[tuple[int, int], int]:
    stream.seek(offset)
    magic, cpu, subtype, file_type, count, command_size, _, _ = MACH_HEADER.unpack(
        stream.read(MACH_HEADER.size)
    )
    if magic != MACH_O_64 or file_type != MACH_EXECUTABLE or cpu not in ARCHITECTURES:
        raise ValueError("expected a 64-bit macOS executable")
    if count > command_size // 8 or MACH_HEADER.size + command_size > size:
        raise ValueError("invalid Mach-O load command size")

    end = offset + MACH_HEADER.size + command_size
    platforms = set()
    minimum = 0
    for _ in range(count):
        start = stream.tell()
        command, length = struct.unpack("<2I", stream.read(8))
        if length < 8 or length % 8 or start + length > end:
            raise ValueError("invalid Mach-O load command")
        if command == BUILD_VERSION:
            if length < 24:
                raise ValueError("incomplete Mach-O build version")
            platform, version = struct.unpack("<2I", stream.read(8))
            platforms.add(platform)
            minimum = max(minimum, version)
        elif command in MINIMUM_VERSION_PLATFORMS:
            if length < 16:
                raise ValueError("incomplete Mach-O minimum version")
            platforms.add(MINIMUM_VERSION_PLATFORMS[command])
            minimum = max(minimum, struct.unpack("<I", stream.read(4))[0])
        stream.seek(start + length)
    if stream.tell() != end or platforms != {MACOS}:
        raise ValueError("expected a Mach-O image linked for macOS")
    if minimum == 0:
        raise ValueError("missing Mach-O minimum macOS version")
    return (cpu, subtype), minimum


def executable_deployment(path: Path) -> dict[tuple[int, int], int]:
    try:
        size = path.stat().st_size
        with path.open("rb") as stream:
            table = UNIVERSAL_TABLES.get(stream.read(4))
            if table is None:
                target, minimum = executable_slice(stream, 0, size)
                return {target: minimum}
            count = struct.unpack(">I", stream.read(4))[0]
            table_end = 8 + count * table.size
            if not 1 <= count <= len(ARCHITECTURES) or table_end > size:
                raise ValueError("invalid universal Mach-O table")
            entries = [table.unpack(stream.read(table.size)) for _ in range(count)]
            targets = {}
            previous_end = table_end
            for cpu, subtype, offset, length, *_ in sorted(entries, key=lambda entry: entry[2]):
                if offset < previous_end or length < MACH_HEADER.size or offset + length > size:
                    raise ValueError("invalid universal Mach-O slice bounds")
                target, minimum = executable_slice(stream, offset, length)
                if target != (cpu, subtype) or any(existing[0] == cpu for existing in targets):
                    raise ValueError("invalid universal Mach-O architecture entry")
                targets[target] = minimum
                previous_end = offset + length
            return targets
    except (ValueError, struct.error) as error:
        raise ValueError(f"{path.name} is not a supported macOS executable: {error}") from error


def macos_version(value: int) -> str:
    return f"{value >> 16}.{(value >> 8) & 0xFF}.{value & 0xFF}"


def deployment_metadata(application: Path, launcher: Path) -> dict:
    app_versions = executable_deployment(application)
    cli_versions = executable_deployment(launcher)
    if app_versions.keys() != cli_versions.keys():
        raise ValueError("riina and riina-cli must have matching macOS architectures")
    minimums = {
        ARCHITECTURES[target[0]]: max(app_version, cli_versions[target])
        for target, app_version in app_versions.items()
    }
    metadata = {"LSMinimumSystemVersion": macos_version(min(minimums.values()))}
    if len(minimums) > 1:
        metadata["LSMinimumSystemVersionByArchitecture"] = {
            architecture: macos_version(version) for architecture, version in minimums.items()
        }
    return metadata


def file_types() -> list[tuple[str, str, list[str]]]:
    records = []
    with MANIFEST.open(encoding="utf-8", newline="") as source:
        for row in csv.reader(source, delimiter="|"):
            if not row or row[0].startswith("#"):
                continue
            if len(row) != 3 or row[0] not in CATEGORY_PARENT:
                raise ValueError(f"Invalid media type row: {row!r}")
            category, identifier, extensions = row
            records.append((category, identifier, extensions.split(",")))
    if not records:
        raise ValueError("The media type manifest is empty")
    return records


def document_extensions() -> dict[str, list[str]]:
    result = {}
    with OPEN_EXTENSIONS.open(encoding="utf-8", newline="") as source:
        for row in csv.reader(source, delimiter="|"):
            if not row or row[0].startswith("#"):
                continue
            if len(row) != 2 or row[0] not in CATEGORY_PARENT:
                raise ValueError(f"Invalid document extension row: {row!r}")
            if row[0] in result:
                raise ValueError(f"Duplicate document type category: {row[0]}")
            result[row[0]] = row[1].split(",")
    if set(result) != set(CATEGORY_PARENT):
        raise ValueError("The document extension manifest must define every media category")
    return result


def make_info_plist(
    version: str,
    records: list[tuple[str, str, list[str]]],
    extensions_by_category: dict[str, list[str]],
    browser_links: bool = False,
) -> dict:
    document_types = [{
        "CFBundleTypeName": "Folder",
        "CFBundleTypeRole": "Viewer",
        "LSHandlerRank": "Alternate",
        "LSItemContentTypes": ["public.folder"],
    }]
    for category, name in (("video", "Video"), ("audio", "Audio"), ("playlist", "Playlist")):
        selected = [row for row in records if row[0] == category]
        document_types.append(
            {
                "CFBundleTypeName": f"Riina {name}",
                "CFBundleTypeRole": "Viewer",
                "LSHandlerRank": "Alternate",
                "LSItemContentTypes": [row[1] for row in selected],
                "CFBundleTypeExtensions": extensions_by_category[category],
            }
        )
    imported_types = [
        {
            "UTTypeIdentifier": identifier,
            "UTTypeDescription": f"Riina supported {category} type",
            "UTTypeConformsTo": [CATEGORY_PARENT[category]],
            "UTTypeTagSpecification": {"public.filename-extension": extensions},
        }
        for category, identifier, extensions in records
    ]
    document_types.append(
        {
            "CFBundleTypeName": "IINA Plugin Package",
            "CFBundleTypeRole": "Viewer",
            "LSHandlerRank": "Alternate",
            "LSItemContentTypes": [PLUGIN_PACKAGE_UTI],
            "CFBundleTypeExtensions": ["iinaplgz"],
        }
    )
    imported_types.append(
        {
            "UTTypeIdentifier": PLUGIN_PACKAGE_UTI,
            "UTTypeDescription": "IINA Plugin Package",
            "UTTypeConformsTo": ["com.pkware.zip-archive"],
            "UTTypeTagSpecification": {"public.filename-extension": ["iinaplgz"]},
        }
    )
    info = {
        "AppleDockMenu": DOCK_MENU.stem,
        "CFBundleDevelopmentRegion": "en",
        "CFBundleExecutable": "riina",
        "CFBundleIconFile": APP_ICON.name,
        "CFBundleIdentifier": "org.riina.player",
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleName": "Riina",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": version,
        "CFBundleVersion": version,
        "LSApplicationCategoryType": "public.app-category.video",
        "NSHighResolutionCapable": True,
        "NSServices": [
            {
                "NSMenuItem": {"default": "Riina: Open URL"},
                "NSMessage": "riinaOpenSelectedURL",
                "NSSendTypes": ["public.utf8-plain-text"],
            }
        ],
        "CFBundleDocumentTypes": document_types,
        "UTImportedTypeDeclarations": imported_types,
    }
    if browser_links:
        info["CFBundleURLTypes"] = [
            {
                "CFBundleURLName": "org.riina.player.links",
                "CFBundleTypeRole": "Viewer",
                "CFBundleURLSchemes": ["riina"],
            }
        ]
    return info


def package_bundle(executable: Path, destination: Path, browser_links: bool) -> None:
    cli = executable.with_name("riina-cli")
    if destination.suffix != ".app":
        raise ValueError("app_bundle must end in .app")
    if not executable.is_file():
        raise ValueError("executable must be a file")
    if not cli.is_file():
        raise ValueError(f"the matching riina-cli executable is missing beside {executable.name}")
    if destination.exists():
        raise ValueError(f"refusing to replace existing app bundle: {destination}")

    with (ROOT / "Cargo.toml").open("rb") as source:
        version = tomllib.load(source)["workspace"]["package"]["version"]
    records = file_types()
    extensions_by_category = document_extensions()
    destination.parent.mkdir(parents=True, exist_ok=True)
    staging = Path(
        tempfile.mkdtemp(prefix=f".{destination.stem}-", dir=destination.parent)
    )
    staged_bundle = staging / destination.name
    try:
        contents = staged_bundle / "Contents"
        macos = contents / "MacOS"
        resources = contents / "Resources"
        macos.mkdir(parents=True)
        app_copy = Path(shutil.copy2(executable, macos / "riina"))
        cli_copy = Path(shutil.copy2(cli, macos / "riina-cli"))
        for binary in (app_copy, cli_copy):
            if os.name == "posix" and not os.access(binary, os.X_OK):
                raise ValueError(f"{binary.name} must have executable permissions")
        info = make_info_plist(version, records, extensions_by_category, browser_links)
        info.update(deployment_metadata(app_copy, cli_copy))
        shutil.copytree(BROWSER_EXTENSION, resources / "browser-extension")
        shutil.copyfile(APP_ICON, resources / APP_ICON.name)
        nib = resources / DOCK_MENU.with_suffix(".nib").name
        try:
            subprocess.run(["xcrun", "ibtool", "--compile", nib, DOCK_MENU], check=True)
        except FileNotFoundError as error:
            raise ValueError("xcrun is required to compile the macOS Dock menu") from error
        if not nib.exists():
            raise ValueError("Interface Builder did not generate the Dock menu")
        with (contents / "Info.plist").open("wb") as output:
            plistlib.dump(info, output, sort_keys=False)
        staged_bundle.rename(destination)
    finally:
        shutil.rmtree(staging, ignore_errors=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path, help="built macOS riina executable")
    parser.add_argument("app_bundle", type=Path, help="new .app output path")
    parser.add_argument("--browser-links", action="store_true", help="enable riina: browser links")
    arguments = parser.parse_args()
    destination = arguments.app_bundle.resolve()
    try:
        package_bundle(arguments.executable.resolve(), destination, arguments.browser_links)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.error(str(error))
    print(destination)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
