# Riina

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/branding/svg/riina-logo-horizontal-dark.svg">
  <img src="assets/branding/svg/riina-logo-horizontal-light.svg" alt="Riina" width="420">
</picture>

**An independent Rust media player for Windows 11 x64.**

Riina uses libmpv for playback and Slint for its interface. It targets the
behavior and interface of **IINA 1.5.0**. macOS and Linux ports are in development.

[**Download Riina for Windows**](https://github.com/deminden/riina/releases/latest) ·
[What's new in 0.9.2](docs/release-notes/0.9.2.md) ·
[Project status](docs/status.md) ·
[Build from source](#build-from-source) ·
[Documentation](docs/README.md)

## What Riina can do

- **Play files, folders and URLs.** Use playlists, chapters, playback history and
  resume to pick up where you left off.
- **Keep playback controls close.** Seek, change speed, repeat a section, or open
  Quick Settings from the player. Music Mode and Picture in Picture provide
  alternative ways to keep media playing.
- **Choose your tracks.** Select audio and subtitles, load external tracks, adjust
  timing, and change subtitle appearance.
- **Tune the picture and sound.** Adjust aspect ratio, crop, rotation, video
  filters and audio equalization. Save screenshots to a file, copy them to the
  clipboard, and preview the timeline.
- **Find media quickly.** Type the start of a title in the playlist or Music Mode
  to select it, reopen recent media from Welcome, the File menu or the taskbar
  Jump List, and drag files between players.
- **Control playback from Windows.** Media keys and the Windows media controls
  show artwork and handle play, pause, seeking, speed and repeat. The taskbar
  preview has previous, play and next buttons.
- **Make it fit your workflow.** Configure shortcuts, input profiles and sidebars
  in Settings. Volume defaults to 0–100%, with an optional boost up to 200%.
- **Open from anywhere.** Use `riina-cli` from a terminal or the **Open in Riina**
  browser extension. See [command-line playback](docs/development.md#command-line-playback)
  and [browser links](docs/development.md#browser-links).

Plugin support, online subtitles and online-media helpers are implemented, with
compatibility and service coverage still in progress. See the
[feature inventory](docs/parity.csv) and [plugin compatibility](docs/plugin-compatibility.csv)
for individual requirements and limitations.

## Download and run

1. Choose the **Windows installer** or **portable ZIP** on the
   [0.9.2 release page](https://github.com/deminden/riina/releases/tag/v0.9.2).
2. Run Setup and open Riina from Start, or extract the whole ZIP and run `riina.exe`.
3. Open a media file through the player or drag it onto the window.

Keep the executable beside the libraries and other files supplied in the archive.
Both packages include the same application and playback engine. Available formats
depend on the bundled engine.

Setup installs for your Windows account without administrator rights. It adds a
Start menu shortcut and offers an optional desktop shortcut. Uninstall through
Windows Settings → Apps. Your preferences, history and media files are preserved.

The release page includes checksums and verification reports. Read the
[0.9.2 release notes](docs/release-notes/0.9.2.md) for what changed.

Settings, playback history and plugins are kept in your profile at
`%LOCALAPPDATA%\riina`. After the first launch, Riina asks whether it may
check GitHub for new releases.

## Platform support

| Platform | Status |
|---|---|
| **Windows 11 x64** | Supported. Installer and portable ZIP use native D3D11 video by default |
| macOS | Apple Silicon port in development. A bundle built from source plays video, enters fullscreen, opens files and folders from Finder and quits cleanly on macOS 26.3.1. No download yet. [Desktop checks](docs/verification.md#apple-silicon-playback-and-document-opens-2026-12-26) |
| Linux x64 | Port in development. Isolated X11 and Wayland runs cover visible playback, fullscreen, playlist transfers and shutdown. Desktop document opens were verified on Sway and Labwc. [Desktop checks](docs/port-development.md#isolated-wayland-playback-check) |
| Other Windows versions and Windows on ARM64 | Verification pending |

Full IINA feature, behavior and visual parity remain active goals. The
[current status](docs/status.md) lists what is verified on each platform and
the remaining acceptance work.

## Build from source

On Windows, install **Rust 1.99.0**, **MSVC C++ build tools**, the **Windows SDK**,
and **7-Zip**. Use **Git**, **Python 3.11+**, and **Node.js 22+** for the full check suite.
The Rust toolchain and dependencies are pinned in the repository.

From the repository root:

```powershell
./scripts/fetch-mpv.ps1
cargo build --workspace --locked
cargo run -p riina --locked -- "C:\media\movie.mkv"
```

The setup script downloads the pinned development engine. Run
`./scripts/fetch-reference.ps1` before the full check suite or when inspecting
the pinned IINA reference for compatibility work.

Use `cargo xtask check --fast` after a group of related changes. Run
`cargo xtask check` for the full source gate and `cargo xtask native` separately
for the pinned playback engine. See [check selection](docs/development.md#checks)
for focused checks and [desktop verification](docs/verification.md#running-checks)
for playback and lifecycle checks.

See [Development](docs/development.md) for workspace-local tools and packaging,
and [Port development](docs/port-development.md) for macOS and Linux.
On Windows, the optional `--shared-gl` flag selects the shared SDR renderer.

## Help improve Riina

[Report a bug or request a feature](https://github.com/deminden/riina/issues).
For a playback or interface problem, include the Riina version, Windows version,
steps to reproduce and the expected result. If Riina closed unexpectedly, look for
a file from that time in `%LOCALAPPDATA%\riina\crashes`. Crash files stay on your
computer, and can include file names and other private data, so attach one only if
you are happy to share it. Screenshots are useful for layout
issues. Check them for private information before sharing.

Contributions are welcome. Start with the [development guide](docs/development.md)
and [project instructions](AGENTS.md). Record reproducible behavior and visual
comparisons against the pinned IINA 1.5.0 baseline.

## Privacy and security

Riina has no accounts or telemetry and connects only for features you use or
allow. Read the [privacy page](docs/privacy.md) and how to
[report a security problem](SECURITY.md).

## Code signing policy

Current releases are not signed. Riina is applying to the SignPath Foundation.
For signed releases: Free code signing provided by
[SignPath.io](https://about.signpath.io), certificate by
[SignPath Foundation](https://signpath.org).
[Roles, signed files and privacy](docs/code-signing.md)

## License and credits

Riina's independently written source is [MIT licensed](LICENSE). The combined
application package is distributed under [GPLv3 terms](LICENSE-GPL-3.0.txt).
Third-party components retain their own licenses and
[notices](THIRD_PARTY_NOTICES.md).

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)

Each release identifies its application source through an immutable Git tag.
The packaged `SOURCE-MANIFEST.tsv` and `SOURCE-ACCESS.md` identify native sources
and rebuild instructions. `Cargo.lock` pins Rust dependencies. See
[licensing](docs/licensing.md) and [source access](docs/SOURCE-ACCESS.md) for details.
