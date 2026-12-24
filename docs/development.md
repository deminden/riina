# Development

Run commands from the repository root. Read [AGENTS.md](../AGENTS.md) before
changing behavior; it contains the working, verification and publishing rules.

## Windows setup

Requirements: Windows 11 x64, Rust 1.99.0 (edition 2024), MSVC C++ tools,
Windows SDK and 7-Zip. Versions are pinned in `rust-toolchain.toml`,
`Cargo.toml` and `Cargo.lock`.

```powershell
./scripts/fetch-reference.ps1
./scripts/fetch-mpv.ps1
cargo build --workspace --locked
cargo run -p riina --locked -- "C:\media\movie.mkv"
```

The reference fetch verifies IINA v1.5.0 against
[`reference/upstream-lock.json`](../reference/upstream-lock.json).
The mpv fetch supplies a pinned **development** DLL under `tools/mpv/`;
release packages use the separately identified release engine.

If this checkout uses workspace-local Rust/MSVC tools, use the development
wrapper. Pass an explicit argument array so PowerShell preserves `--`:

```powershell
./scripts/dev.ps1 -CargoArguments @('build', '--workspace', '--locked')
./scripts/dev.ps1 -CargoArguments @('run', '-p', 'riina', '--locked', '--', 'C:\media\movie.mkv')
```

Windows defaults to native D3D11 video. Add `--shared-gl` after `--` to inspect
the shared SDR renderer; `--native-video` explicitly selects the default route.
For macOS/Linux setup, see [port development](port-development.md).

## Repository map

| Path | Responsibility |
|---|---|
| `crates/core/` | Portable commands, state, preferences, catalogs and policies |
| `crates/mpv/` | libmpv FFI, worker, observations and rendering integration |
| `crates/app/src/` | Application orchestration and UI adapters |
| `crates/app/src/preferences/` | Preference loading, persistence, section adapters and settings window |
| `crates/app/src/plugins/` | Plugin installation, execution, permissions and event handling |
| `crates/app/src/subtitles/` | Subtitle discovery, provider adapters and credentials |
| `crates/app/src/player/` | Player composition, input, playback actions and presentation state |
| `crates/app/src/auxiliary_windows/` | Auxiliary windows, including About, history, filters and pickers |
| `crates/app/src/platform/` | OS services, native windows and presentation |
| `crates/ui/ui/` | Slint components and design tokens |
| `crates/test-support/` | Test-only temporary directories, fixture paths and snapshot waits |
| `crates/xtask/` | Local verification, focused native tests and coverage reports |
| `scripts/` | Dependency setup, checks, packaging and capture tools |
| `tests/fixtures/` | Original synthetic media and provenance |
| `tests/visual/` | Capture manifests and presentation evidence |
| `reference/` | Pinned source locks and ignored local reference material |
| `tools/`, `target/` | Local dependencies and generated build output |

The core crate keeps its public types re-exported from `lib.rs`. Their implementations
live in `command/` (intent, argument validation and plans), `playback.rs`,
`media_catalog.rs`, `captured_frame.rs`, `loop_mode.rs` and `preferences.rs`.
Cross-feature regressions are grouped under `tests/` by commands, playback and
preferences. `crates/mpv/src/lib.rs` owns player handles and command senders.
`worker.rs` owns the native core. `properties.rs` and `auto_seek.rs` handle
native observations and per-file Auto seek timing.
The `player_ui/` modules own playback observations, media catalog models, native
material sampling, plugin-window integration and audio/video/subtitle controls.
The root still owns session resources and their teardown order. Plugin callbacks
retain command senders rather than playback owners.
Player input/focus, lifecycle and system-media adapters, OSD/controller feedback,
LiveText capture, media discovery and GL rendering have their own modules.
Both presentation paths construct `UiSession` in one place. Automatic resume is
scoped to the generation the window paused; LiveText serializes frame captures
and validates frame position, seek revision and capture revision before applying
recognition. Discovery readiness uses per-request identities, so a superseded scan
cannot replace a newer scan's completion state.
Native frame capture acknowledges rejected and failed requests separately from
successful pixels, allowing the serialized LiveText capture flow to retry.
The playlist action module owns row selection, reordering and context actions.
Window sizing keeps the media generation in Rust and Slint track callbacks
send typed selection categories with string IDs.

`key_binding_preferences.rs` exposes the shared profile interface. Its modules own
captured defaults/loading, key identity conversion, the compiled effective index,
action dispatch, menu accelerators and editor operations. Native Slint key scalars
are converted at the event boundary. Duplicate keys retain their first menu order
and last action; malformed modifiers do not become bare-key overrides.
`plugin_preferences.rs` owns the window coordinator; inventory, update/recovery
and permission persistence are separate. All grant mutations use the same stable
sidecar file lock before reading and merging the latest JSON, including rollback.

`preferences_window.rs` owns the auxiliary window and its platform dialogs/timers.
Its private modules handle edit validation/commit, key binding actions, live decoder
updates and refresh. `screenshot_preferences.rs` holds screenshot intent only.
Music Mode preferences are persisted before their live callbacks run. OSD queue
ownership stays in `video_osd.rs`; native change detection lives in `observations.rs`.
Disabling a feedback category removes that category's queued messages.

`plugin_files.rs` owns file capabilities and containment. Its `context` module owns
player snapshots/event diffs; `encoding` owns strict text decoding. Ordinary storage
identifiers retain their directory names. Long, uppercase, reserved and otherwise
nonportable names use a SHA-256 key prefixed with `~`, preventing truncation,
replacement and case aliases from merging private storage. Existing ambiguous
legacy directories are not migrated: their ownership cannot be determined safely.

`plugin_runtime.rs` owns session startup, command admission and cancellation. Its
private modules separate the worker loop, execution budget, package loading,
timers, permission review, bounded output, messages and individual host APIs.
Every JavaScript turn includes its Promise jobs under the same execution budget.
Shutdown cancels executing JavaScript before waking and joining the worker;
network workers retain their concurrency slot until result delivery completes.
Ready timers and host commands alternate when both are pending, so continuous
player events and zero-delay timer chains cannot starve one another.

`playback_history.rs` owns shared history and persistence decisions independently
of plugins. `plugin_snapshot.rs` converts playback and owned history entries into
the plugin API view. History and recent-media locks are never held together;
history actions release their lock before publishing a snapshot. Selection removal
persists one batch before changing the in-memory rows and revision.

## Command-line playback

Use `riina-cli` from a terminal. The Windows package includes
`riina-cli.exe` beside `riina.exe`. On macOS the two executables are in
`Riina.app/Contents/MacOS`. A Linux build places both binaries in the Cargo
output directory. Run `riina-cli --help` to see the command-line options.

Pass files or supported stream URLs to either Riina executable. Multiple
arguments open in one playlist. Add `--separate-windows` or `-w` to give
each argument its own player in the same application.

```text
riina-cli --separate-windows "Episode 1.mkv" "Episode 2.mkv"
riina-cli --mpv-pause --mpv-volume=40 "Concert.mkv" -- --speed=1.25
riina-cli --mpv-shuffle "Track 1.flac" "Track 2.flac"
```

`--music-mode` and `--pip` select the presentation of the last launched
player. `--mpv-fullscreen` requests fullscreen. Buffered pipes and redirected
files are detected without consuming input. Use `--stdin` or a lone `-` if the
producer may send its first bytes after startup. Standard input takes
precedence over file arguments. `--no-stdin` disables that input.
[Windows pipe behavior](https://learn.microsoft.com/en-us/windows/win32/api/namedpipeapi/nf-namedpipeapi-peeknamedpipe)

Use `--mpv-name=value`, or place raw mpv switches after `--`. These
switches apply to the players created by that invocation. Riina owns the
video output, window handle and display-sleep policy. The launcher returns
after starting the player by default. With `--keep-running` or standard input,
it waits for the specific player it started. Interrupting that wait stops the
owned player. Invoking the player directly runs its full application session.
Prefix a local filename that looks like a switch with `./`.

To enable IINA's optional **New Window** command, close Riina and set
`"enable_new_window_shortcut": true` in the profile's `preferences.json`.
On Windows the file is `%LOCALAPPDATA%\riina\preferences.json`. See the
[port guide](port-development.md) for macOS and Linux paths. After restart,
File → New Window opens an independent Welcome window with Command+N on macOS
or Control+N on Windows and Linux.

## Browser links

Use `riina://open?url=<percent-encoded media URL>`. The `weblink` action
accepts the same parameters. Set `new_window=1` to open a second player or
`enqueue=1` to add media to the active playlist. `full_screen=1` takes
priority over `pip=1`. Browser links accept supported streams and absolute
local media files. The typed playback options are `mpv_start`, `mpv_pause`,
`mpv_mute`, `mpv_volume`, `mpv_speed`, and `mpv_fullscreen`.

On Windows, select **Open Riina links from the browser** during installation.
For a macOS development bundle, pass `--browser-links` to
`scripts/package-macos-app.py`. On Linux, install the optional desktop
entry `packaging/linux/org.riina.player.browser.desktop` in the user's
applications directory and select it as the handler for
`x-scheme-handler/riina`. Its executable must be on the desktop session's
search path, or set the full executable path in the installed desktop entry.
A development checkout can dispatch the same request with
`riina --riina-browser-link "<link>"`. [Desktop Entry Specification](https://specifications.freedesktop.org/desktop-entry/latest-single/)

The **Open in Riina** extension sends the current page from the toolbar and
individual links, video, and audio from the browser context menu. Its settings
can turn the toolbar button into a menu with playback, fullscreen,
picture-in-picture, playlist, and new-window actions. It stores only those
preferences and accesses the active tab when invoked.

Open a guide from **Settings → Utilities → Browser Extensions** after opting
in to browser links. Install from `browser/open-in-riina` in a checkout, or
`browser-extension` in the Windows package and macOS app resources.
Chrome and Edge load the folder unpacked. Firefox can load the manifest as a
temporary add-on, which lasts until Firefox quits. Safari requires Xcode
packaging and is awaiting native verification.
[Chrome extension installation](https://developer.chrome.com/docs/extensions/get-started/tutorial/hello-world#load-unpacked),
[Firefox add-on installation](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/Your_first_WebExtension.),
[Safari extension packaging](https://developer.apple.com/documentation/safariservices/packaging-a-web-extension-for-safari)

Run the focused extension regressions with Node.js 22 or newer.
`node --test scripts/tests/browser-extension.test.mjs`
The packaging workflow runs the suite once on Linux. The full local gate
requires Node.js, and the fast gate runs these checks for browser changes.

## Interface translations

Slint bundles the `riina-ui.po` catalogs from
`crates/ui/translations/<locale>/LC_MESSAGES/`. At startup the interface selects
a matching system language and falls back to the English message when a translation is
unavailable. Use `@tr` for complete messages and keep placeholders in the
translation so that words and arguments can be reordered. Slint uses the
catalog's plural rules for translated counts.

Russian and Arabic cover interface labels in Welcome, Open URL, Playback
History, Log Viewer, About, the audio and video filter windows, and the player
menus. The idle macOS menus share the application and playback message bundles.
Quick Settings uses the same catalogs for the Layout, Video, Audio, and
Subtitles tabs, their controls, and accessible track and preset descriptions.
Settings uses the catalogs for navigation, headings, and controls and search on
the General, Interface, Video and Audio pages. Localize choice captions without
changing the order of their typed values or persisting translated device
descriptions. Other Settings pages, player controls and some runtime messages
still need translations.
The widget suite checks localized actions, plural
forms, mixed-direction text and a long label in a narrow dialog.

## Checks

Group related edits before running `cargo xtask check --fast`. It checks
formatting and source line lengths, then lints and tests the crates with staged,
unstaged or untracked changes. Source changes in the core or playback engine
also check the workspace crates that use them. Test-only edits stay scoped to
their crate. Slint and Settings search changes check navigation. Edits to
UI source, translation catalogs or headless widget tests run the interaction and
visual tests together. Linting includes the libraries and both test targets.
Batches that also change application source run the app unit tests. Edits limited
to visual tests or their baselines stay scoped to the UI crate. Browser source and test
changes select the JavaScript suite. Packaging scripts and workflow changes
select the Python suite. Shared build inputs, test helpers and media fixtures
select workspace-wide linting and tests. Asset provenance edits run asset
validation, and edits to the assets themselves also select the workspace.
Changes to a parity ledger, the pinned reference, or the parity checker run
ledger validation.
A clean checkout runs the portable core tests. Documentation-only batches stop
after the applicable source and ledger checks.
Use `cargo xtask check --fast --base <revision>` to include a batch of local
commits in the same check. Pass the commit immediately before the batch. The
line-length exceptions are checked against that revision, and test selection
also includes staged, unstaged and untracked changes. The runner resolves the
workspace where it was invoked, so a shared Cargo target can serve multiple
worktrees without reusing an earlier checkout's test scope. Runtime media
fixtures and Windows pixel baselines also use the active worktree.
The fast gate overlaps selected repository scripts with Rust linting and
testing. Cargo runs linting and tests in order to share the target cache.
Use `cargo xtask check` at integration points for the full local gate, including
the browser, Python, parity, fixture and asset checks. This group runs alongside
Rust linting and tests.

For local Linux checks in WSL, keep `CARGO_TARGET_DIR` on the Linux filesystem
and reuse it across batches. Large incremental compiler graphs and linker
inputs take longer to write and read on a mounted Windows drive.
See [Microsoft's WSL file storage guidance](https://learn.microsoft.com/windows/wsl/filesystems).

Run `cargo xtask native` for the native engine suite with null audio output.
It selects the native test target and reuses
the harness built by the workspace gate. When selecting a Cargo build target
explicitly, use the same `CARGO_BUILD_TARGET` for both batches to reuse that
harness. Tests in `crates/mpv/tests/native/` are
grouped by feature. Run `cargo xtask native subtitles::` for the subtitle cases
or substitute another module prefix. On Windows it uses the pinned development
DLL from the setup above unless `RIINA_TEST_MPV_LIBRARY` points to another
provisioned build. Windows runs up to four native tests at a time and other
platforms run them serially by default. `RUST_TEST_THREADS=1` forces a serial
run anywhere. Failed tests show their captured output.

Release candidates set `RIINA_REQUIRE_FIELD_ORDER=1` during the native suite.
The interlacing test then checks decoder field flags and the moving-bar pattern
in all 72 saved frames while exercising the same cadence transitions. Use
`RIINA_TEST_MPV_LIBRARY` to provide the rebuilt engine for a local field-order run.

The regular app suite tests staged plugin moves with disposable directories.
To run the same operation through JavaScript across real volumes, set
`RIINA_TEST_SECOND_VOLUME` to a writable directory on a filesystem different
from the system temp directory and run
`cargo test --workspace --locked cross_volume_plugin_moves -- --ignored`.
This reuses the harness built by the full gate.

Native capture tests use disposable directories by default. To keep files for
the pixel and format checkers, set `RIINA_TEST_ARTIFACT_DIR` to an existing
absolute directory and run the relevant native group. Each capture test creates
a dedicated subdirectory and refuses to reuse an earlier capture directory.
Use a fresh parent directory for another run.

With the checkout-local Windows toolchain, run
`./scripts/dev.ps1 -CargoArguments @('xtask', 'check', '--fast')`. Replace the
argument array with `@('xtask', 'check')` for the full gate or
`@('xtask', 'native')` for native tests. Pass a third argument such as
`'subtitles::'` to select one native group.

Run `cargo xtask ui` or `./scripts/dev.ps1 -CargoArguments @('xtask', 'ui')`
for Slint changes. It checks Settings navigation and runs the headless widget
tests and Windows pixel comparisons in one Cargo invocation.
For a palette or layout adjustment, the Windows-only
`cargo test -p riina-ui --test headless_visual --locked` compares the committed
pixels without compiling the player application or provisioning libmpv.

On a Windows or Linux desktop, the opt-in native plugin settings test uses the
Settings controls to open a package form with imported IINA settings, exercises
its bindings and checks the JSON saved when switching panes. Run
`cargo test -p riina --lib --locked plugin_settings_page_persists_native_form_changes_on_close -- --ignored`.

To bring a plugin's settings across from IINA, copy its
`Plugins/.preferences/<identifier>.plist` into the corresponding directory in
Riina's profile before launching Riina. It reads XML and binary property lists
when there is no saved Riina JSON for that identifier. On the first saved edit,
Riina writes the merged settings to JSON and preserves the original file.
Imported dates become UTC timestamp strings and binary data becomes byte arrays.

For plugin development, place a folder or directory link ending in
`.iinaplugin-dev` in the profile's `Plugins` directory. Open Settings → Plugins
to review any requested permissions and enable it. The actions menu can open
its project folder. For an installed package, the same menu offers Uninstall.
Uninstall closes its plugin windows and keeps the package's saved settings
and data.

The information button for an installed plugin shows its source, permissions
and the author contact links declared in its manifest. A `helpPage` can refer
to a file inside the package or an absolute HTTP(S) URL. The Help button opens
that page in a browser window owned by Settings. GitHub-managed packages can
check for updates from the same information panel.

`cargo xtask coverage` is optional. If `cargo-llvm-cov` and the pinned
toolchain's `llvm-tools` component are installed, it runs the workspace tests
and reports coverage by crate plus the ten largest uncovered function bodies.
It writes the full JSON report under `target/riina-coverage/` (or
`$CARGO_TARGET_DIR/riina-coverage/` when configured).

[Verification](verification.md#running-checks) contains the commands, native
prerequisites, GUI procedure and the latest scoped results. Keep implementation
and verification states separate in the requirement inventories.

Clippy enforces the 150-line function and seven-argument limits, documented
unsafe blocks, and explicit error handling in application code. Existing
exceptions are marked on the relevant item with a reason. The generated
module in `riina-ui` expects the unwrap and panic lints from the generator.
The Rust source line-length exception list shrinks as lines are reformatted
or removed.

Quick Settings input, category navigation and narrow-header geometry regressions
in `crates/app/tests/quick_settings_input.rs` run with the workspace tests. They exercise the generated player controls through
Slint's headless test backend, including pointer/key input and focus changes.
The generated UI crate skips its empty unit-test harness, so the workspace suite
compiles the generated widgets only for their consumers.
Debug builds retain the Slint lookup metadata those tests need. Release-profile
widget tests require `SLINT_EMIT_DEBUG_INFO=1`; normal distribution builds omit
that metadata. Native window/input and physical-display checks remain separate.
On Windows, `cargo test -p riina-ui --test headless_visual --locked` compares
decoded RGBA pixels with the PNGs under `tests/visual/headless/windows/`.
The command compiles the generated UI and software renderer without building
the player executable or the libmpv adapter.
The software renderer uses a fixed clock and dimensions. The corpus covers
playing, paused and stopped states, both player themes, all sidebar panes,
compact and docked controls, Music Mode, on-screen displays, crop geometry,
Live Text, all 11 light Settings pages, and their search and modal overlays.
The test runs on Windows to keep system-font rasterization consistent.
The test reports all mismatched baselines in one run. Set
`RIINA_HEADLESS_MISMATCH_DIR` to save the actual PNGs for review.
Set `RIINA_UPDATE_HEADLESS_BASELINES=1` only when intentionally regenerating
the corpus, then rerun without it and inspect the affected frames. These
are Riina rendering regressions. Native composition and matched IINA
captures have separate verification.

The app also runs its real player callbacks with a bounded recording engine
in an isolated Slint test process. Run that headless regression directly with
`cargo test -p riina --lib --locked player_callbacks_and_playback_projection_work_headlessly`.
The development Cargo profile retains source line information for workspace
code and minimizes dependency debug information. A fresh dependency build can
take longer because dependencies are optimized.

Run `cargo test -p riina-mpv --test snapshot_benchmark --locked -- --ignored --nocapture`
to measure snapshot publication and UI retention without launching a player.
The benchmark publishes 10,000 clock updates against 30 tracks, 500 playlist
entries and 256 retained events, and reports allocations and elapsed time for
the handoff with unchanged collections. Decoder, plugin and rendering work is
measured separately.

Track-list regressions live in `crates/app/tests/quick_settings/track_navigation.rs`
and run through that same generated-player test target. They exercise Audio,
Video and both subtitle lists with delayed observations, model replacement,
keyboard traversal, scrolling, disabled states and narrow language badges.

`quick_settings/equalizer.rs` covers menu traversal, naming validation,
submission/cancellation and focus restoration. `quick_settings/workflows.rs`
checks neutral auxiliary-window acrylic colors, independent page scrolling,
playlist row/footer bounds, quiet paused
Music Mode transitions and first-pointer slider/color input. Transport tests
measure the original triangle's filled-area center as well as its button frame.
Wait for Flickable's overscroll clamp before comparing restored positions; an
intermediate elastic offset is not a stable page position.

The read-only installed-font diagnostic remains available separately from the
player. It reports counts and discovery timing without listing private font paths:

```powershell
cargo run -p riina --bin font-catalog-probe --locked
```

## Repeating timers

The interval is part of the behavior for playback presentation and hover
feedback. Keep it when narrowing a timer's lifetime. The last column records
when each repeating timer or one-shot delay is needed.

Every production repeating timer is a `RepeatingTimer`
(`crates/app/src/repeating_timer.rs`). Debug builds count the running ones; the
debug dump shows the count, and the headless player glue test checks that it
returns to its idle value after auxiliary windows close and after playback
stops. Add a new repeating timer as a `RepeatingTimer` and add its row below.

Pause on minimize follows the owning window's minimize and restore events.

| Owner | Interval | Work | When needed |
|---|---:|---|---|
| Platform material monitor | 500 ms | Refresh native acrylic policy | While registered auxiliary surfaces are alive |
| Video and audio filter window | 300 ms | Refresh live filter rows | Starts after show, stops on close or when a tick finds the window hidden |
| Playback History window | 500 ms | Refresh visible history and grouping | Starts after show, stops on close or when a tick finds the window hidden |
| Log Viewer | 500 ms | Read and append new log records | Starts after show, stops on close or when a tick finds the window hidden |
| Font Picker | 250 ms | Follow the owner's appearance | While Font Picker is visible. Font discovery delivers results when ready |
| About window | 250 ms | Follow the owner's theme and read pending libmpv and FFmpeg versions | Starts after show, stops on close or when a tick finds the window hidden. Version reads stop when both labels are available |
| Online subtitles | 500 ms | Check the automatic subtitle search trigger | While automatic lookup is enabled and media is loaded. Each tick checks media eligibility |
| Player appearance | 500 ms | Apply palette changes and refresh the system reduced-motion policy | While a player window is owned. Explicit themes still follow the system motion policy |
| Settings motion | 500 ms | Refresh the reduced-motion flag | Starts after show, stops on close or when a tick finds Settings hidden |
| Settings audio devices | 750 ms | Read the observed audio device list | Starts after show, stops on close or when a tick finds Settings hidden |
| Settings recovery notice | 250 ms | Wait for the player to show the recovery notice | Until the first visible player status line |
| Fullscreen clock and battery | 60 s | Update local time and battery capacity | While fullscreen controls and the information card are visible |
| Native HDR availability | 2 s | Refresh the display HDR state | While the Windows framed owner is visible and restored |
| macOS picture-in-picture | 100 ms on-screen, 33 ms offscreen | Sync AVKit playback and supply offscreen frames | A presentation request wakes it. It stops when the transition, presentation and sample cleanup finish |
| Timeline thumbnails | 80 ms | Take the thumbnail frames that have arrived | One initial pass and a pass on media or settings changes. The timer repeats while extraction runs. Pointer callbacks update hover previews directly |
| Native video transition | 40 ms | Capture the outgoing frame and reveal the next video once its first picture is shown | While a playlist request waits for its frame, playback approaches a pending outgoing capture, or the outgoing frame still covers an opened file |
| New Windows player | 8 ms | Show the player once the opening media has decided its size and mode | From the end of setup until then, for at most 0.8 s |
| Windows startup material policy | 2 s | Reapply native backdrop settings | While the framed owner is visible and restored |
| Windows surface alignment | 16 ms | Align owner, native video and controls | While the framed owner is visible and restored, including mpv child-window handoffs |
| Playlist metadata | 300 ms | Refresh visible playlist rows | One delayed pass after a lookup completes or the display policy changes |
| Automatic Music Mode | 300 ms | Settle a pending automatic mode switch | One deadline per candidate track catalog while media is loaded, including paused playback |
| Subtitle discovery | 120 ms | Discover sibling media and select a matching subtitle track | One delayed pass at setup and after relevant playback or discovery settings change |
| Windows picture-in-picture | 250 ms | Check automatic enter/exit on minimize or restore and refresh active preview | While PiP is active or the automatic minimize policy applies. Stops at shutdown |
| macOS Now Playing | 50 ms | Sync media controls and drain system actions | Continues while the selected player publishes an item. Focus, playback readiness, the preference and native callbacks wake it for pending work |
| Package smoke | 100 ms | Advance the package verification steps | For the lifetime of the smoke run |
| Live Text | 300 ms | Request and project paused-frame recognition | While recognition is enabled and paused video is eligible, with one cleanup tick after eligibility ends |
| Windows player material policy | 2 s | Follow system material policy and accent colors | While the player displays Windows materials or controls |
| Open URL progress | 60 ms | Show the progress of a stream being checked | While a stream check runs; stops when it finishes or the window closes |
| Desktop media session | 250 ms | Refresh the system media controls on Windows and Linux | Woken by playback or focus changes; stops when nothing has changed |
| Window menu catalog | 220 ms | Follow windows that the window manager hides or restores | While at least one player is registered |
| Window mode confirmation | 100 ms (50 ms on Linux) | Confirm a fullscreen or windowed change before applying its effects | While a mode change waits for confirmation |
| Playlist file-drag hover | 25 ms | Sample a native file drag over the playlist | While a native file drag is over the player |
| Other-monitor blackout | 200 ms | Follow the focused fullscreen player's display | While other monitors are blacked out |
| Plugin dialog | 50 ms | Check whether a plugin cancelled its open dialog | While a native plugin dialog is open |
| Plugin Settings page | 25 ms | Deliver page work for a plugin's Settings page | While that page is open |
| macOS windowless plugins | 50 ms | Deliver plugin web view work with no player window | While an application plugin view is visible without a player |
| Linux playlist menu | 16 ms | Pump plugin web views while the X11 playlist menu is open | While that menu is open |
| Wayland fullscreen geometry | 50 ms | Retry fullscreen when the compositor acknowledges windowed bounds | Up to 1.5 s after a fullscreen request |
| Linux picture-in-picture | 16 ms frames, 160 ms owner watch | Draw preview frames and follow the owning player | While the Linux preview is open |
| Plugin UI | 25 ms active, 500 ms idle | Drain plugin messages, update presenters and sample window properties | The host wakes the fast tick for new work. With no active sessions, retain the window-property tick for plugins enabled later |

The Windows owner monitors native show-state changes and resumes surface
alignment, material policy, and HDR polling at their existing intervals. Winit
still receives its move and size notifications. If the native monitor cannot
attach, the owner logs the failure and retains polling.
[Win32 window-position notification](https://learn.microsoft.com/windows/win32/winmsg/wm-windowposchanged)

The Slint controls also own short presentation delays. Their bindings start
them for the corresponding interaction and stop them after it settles.

| Control | Delay | Work |
|---|---:|---|
| Equalizer profiles | 16 ms | Show the name dialog after the popup releases focus |
| Font Picker | 16 ms | Reveal selected rows once the visible lists have a layout |
| Font and track lists | 32 ms | Hand accessibility focus to a row after its tree is rebuilt |
| Layout sidebar scrollbar | 850 ms | Hide the scrollbar after scrolling |
| Sidebar frame | 260 ms | End the close transition |
| Quick Settings scroll page | 1 ms | Restore a page's scroll position after switching |
| Video controls | 300 ms | Finish a programmatic scroll |
| Timeline slider | 750 ms | Release the drag value when the native seek reply is late |

## GUI sessions

Use an isolated profile and a single short fixture. Confirm the filename,
playback state and selected panel before capture. After each test, close that
Riina instance and confirm it exited before rebuilding or testing another build.
If necessary, terminate only the exact process started for that test.

For flashing, black patches, clipping or composition reports, capture the full
virtual desktop with `scripts/capture-windows-desktop.ps1`. Check its dimensions
and non-black probes, then inspect the full image. Compare before launch and after
exit for a stationary artifact. Window-only captures can supplement control
inspection. Keep unrelated private desktop content out of published evidence.

## Build storage

Follow the [build storage rule](../AGENTS.md#build-storage-and-native-artifact-reuse)
for both the default Cargo output directory and alternate build caches. Keep
reference files outside `target/`.

## Release candidates

1. Choose the exact source revision and version; use the configured GitHub account.
   The Windows workflow resolves the selection to a commit once. Every release
   job uses that commit, and the native builder uses the image digest declared
   by its build recipe.
2. Reuse a successful native artifact only if source revisions, patches, scripts,
   architecture and provenance match the candidate's build identity.
   If its CI artifact has expired, the release workflow's `native_release_tag`
   input can restore the engine from an existing published package. It verifies
   the archive checksum, tag/source identity, unchanged `tools/mpv` tree, runtime
   inventory and native notices in the current source manifest format.
   For a verified local build, stage a native-runtime-only ZIP as a draft
   release asset and pass its asset ID and SHA-256 to `native_runtime_asset`.
   The workflow checks the ZIP before extraction and validates the runtime and
   native source index before running the package gates. Keep this dispatch in
   candidate mode and publish only its verified package assets.
3. Run portable packaging tests, assemble the archive, and verify runtime contents,
   notices, hashes and source/build manifests.
4. Extract the archive and run the actual executable through
   `scripts/smoke-windows-package.ps1`. Keep native engine checks as well.
   Build the installer from that same payload with pinned Inno Setup 6.7.3;
   `smoke-windows-installer.ps1` verifies install/reinstall, all payload hashes,
   Start menu and uninstall registration, installed playback and uninstall.
   The installer test refuses to replace an existing installed Riina.
   If SignPath is configured, the application and the installer are
   [signed](code-signing.md) before their hashes are recorded.
5. Record physical-display, audible-output and HDR checks separately. Publish only
   the verified candidate when a public milestone or explicit request authorizes it.

Use the release workflow's manual dispatch for a candidate. Set
`build_release_candidate=true` and select one native reuse source. Leave
`publish_release=false` when the archive needs a desktop GUI check first; publish
those exact verified assets afterward. `publish_release=true` publishes after the
same run's package checks pass. Creating the version tag does not start another
binary build.

The installer definition is `packaging/windows/riina.iss`. It installs only for
the current user under `%LOCALAPPDATA%\Programs\Riina`, requires Windows 11 x64,
and uses a stable application ID for subsequent upgrades. The default desktop
shortcut is unchecked. No default file association or recursive profile removal
is performed. Every portable payload file, including notices and source-access
records, is installed unchanged. Inno Setup's own generated uninstaller files
are additional installation metadata. Compiler downloads are checksum and
publisher-signature checked by `prepare-windows-installer.ps1`.

### Retest a saved package without rebuilding

If compilation and native checks succeeded but the GUI environment failed, use
**Verify saved Windows package** with the original `candidate_run_id`. It requires
the original release workflow's build/lint/native gates to have passed, checks the
artifact's repository and source identity, downloads the saved ZIP, and verifies
its checksum, runtime, notices and exact corresponding source before running it.
When an installer is present, verification also requires its original build gate
and rechecks install/reinstall, shortcuts, payload identity, installed playback
and uninstall. Successful verification uploads the original ZIP, installer and
checksums with fresh reports; it does not compile or publish anything.

Hosted Windows runners may expose only the system OpenGL 1.1 implementation.
Slint's FemtoVG interface needs a newer OpenGL context even though mpv presents
video with D3D11. Both release workflows stage checksum-pinned Mesa 26.0.3 x64
`opengl32.dll` and `libgallium_wgl.dll` beside the disposable test executable and
select `llvmpipe` for that smoke step. The release ZIP is unchanged. This is a
software-interface test, not physical GPU, compositor or HDR certification.
Normal desktop verification uses the original extracted package and its driver.

The test-only driver comes from the
[Mesa Windows distribution](https://github.com/pal1000/mesa-dist-win/releases/tag/26.0.3).
Its archive hash is pinned in `scripts/prepare-windows-ci-graphics.py`; no system
driver installation or third-party deployment script is used.

The source and package license scopes are settled; see [licensing](licensing.md).
Use the immutable application tag, Cargo lockfile, native manifest and public
upstream sources for [source access](SOURCE-ACCESS.md). Do not duplicate native
or vendored Rust source trees in release assets.
