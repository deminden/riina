# Riina

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/branding/svg/riina-logo-horizontal-dark.svg">
  <img src="assets/branding/svg/riina-logo-horizontal-light.svg" alt="Riina" width="420">
</picture>

**An independent Rust media player bringing the IINA experience to Windows.**

Riina targets the interface and behavior of **IINA 1.5.0**, with libmpv for
playback and Slint for the interface. Windows 11 x64 is the supported platform.
The macOS and Linux application ports are in development.

[**Download Riina 0.5.1 for Windows**](https://github.com/deminden/riina/releases/tag/v0.5.1) ·
[What's working](docs/status.md) ·
[Build from source](#build-from-source) ·
[Documentation](docs/README.md)

## Watch, listen, adjust

- **Play files, folders and URLs.** Use playlists, chapters, playback history and
  resume to pick up where you left off.
- **Keep playback controls close.** Seek, change speed, repeat a section, or open
  Quick Settings from the player. Music Mode and Picture in Picture provide
  alternative ways to keep media playing.
- **Choose your tracks.** Select audio and subtitles, load external tracks, adjust
  timing, and change subtitle appearance.
- **Tune the picture and sound.** Adjust aspect ratio, crop, rotation, video
  filters and audio equalization. Capture screenshots and preview the timeline.
- **Make it fit your workflow.** Configure shortcuts and sidebars in Settings.
  Volume defaults to 0–100%, with an optional boost up to 200%.

Plugin support, online subtitles and online-media helpers are implemented, with
compatibility and service coverage still in progress. See the
[feature inventory](docs/parity.csv) and [plugin compatibility](docs/plugin-compatibility.csv)
for individual requirements and limitations.

## Download and run

1. Open the [Riina 0.5.1 release page](https://github.com/deminden/riina/releases/tag/v0.5.1).
2. Choose **Windows x86_64 Setup EXE** to install Riina, or the **portable ZIP**.
3. Run Setup and open Riina from Start, or extract the whole ZIP and run `riina.exe`.
4. Open a media file through the player or drag it onto the window.

Keep the executable beside the libraries and other files supplied in the archive.
Both packages include the same application and playback engine. Available formats
depend on the bundled engine.

Setup installs for your Windows account without administrator rights. It adds a
Start menu shortcut and offers an optional desktop shortcut. Uninstall through
Windows Settings → Apps. Your preferences, history and media files are preserved.

The release page includes checksums and verification reports. Read the
[0.5.1 release notes](docs/release-notes/0.5.1.md) for package details.

## Where the project stands

Full IINA feature, behavior and visual parity remain active goals.

| Platform | Availability |
|---|---|
| **Windows 11 x64** | Supported installer and portable ZIP. Native D3D11 video by default |
| macOS | Apple Silicon app and launcher cross-link with a macOS 13 minimum. Native bundle testing remains open |
| Linux | Development x64 builds run in isolated X11 and Wayland sessions. Wayland tests cover playback, fullscreen and file selection |
| Other Windows versions and ARM64 | Not verified |

Current work includes matched IINA interface comparisons, remaining player
workflows, plugin compatibility, application ports, accessibility and
localization. HDR and audio hardware, broader DPI and display combinations
still need verification.

[Current status](docs/status.md) summarizes evidence and known gaps. The
[implementation plan](docs/implementation-plan.md) tracks the work, and
[verification](docs/verification.md) records checks by revision and platform.

## Build from source

On Windows, install **Rust 1.99.0**, **MSVC C++ build tools**, the **Windows SDK**
and **7-Zip**. The Rust toolchain and dependencies are pinned in the repository.

From the repository root:

```powershell
./scripts/fetch-mpv.ps1
cargo build --workspace --locked
cargo run -p riina --locked -- "C:\media\movie.mkv"
```

The setup script downloads the pinned development engine. To inspect the pinned
IINA reference for compatibility work, also run `./scripts/fetch-reference.ps1`.

Run `cargo xtask check --fast` during development and `cargo xtask check` for
the full repository gate. Run `cargo xtask native` separately to test the
pinned playback engine.

See [Development](docs/development.md) for workspace-local tool setup, architecture,
checks and release packaging. See [Port development](docs/port-development.md) for
macOS and Linux. The optional `--shared-gl` flag selects the shared SDR renderer.

## Help improve Riina

[Report a bug or request a feature](https://github.com/deminden/riina/issues).
For a playback or interface problem, include the Riina version, Windows version,
steps to reproduce and the expected result. Screenshots are useful for layout
issues. Check them for private information before sharing.

Contributions are welcome. Start with the [development guide](docs/development.md)
and [project instructions](AGENTS.md). Record reproducible behavior and visual
comparisons against the pinned IINA 1.5.0 baseline.

## License and credits

Riina's independently written source is [MIT licensed](LICENSE). The combined
application package is distributed under [GPLv3 terms](LICENSE-GPL-3.0.txt).
Third-party components retain their own licenses and
[notices](THIRD_PARTY_NOTICES.md).

Riina takes its compatibility baseline from IINA and uses libmpv for playback and
[Slint](https://slint.dev) for its interface. It is an independent project.

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)

Each release identifies its application source through an immutable Git tag.
The packaged `SOURCE-MANIFEST.tsv` and `SOURCE-ACCESS.md` identify native sources
and rebuild instructions; `Cargo.lock` pins Rust dependencies. See
[licensing](docs/licensing.md) and [source access](docs/SOURCE-ACCESS.md) for details.
