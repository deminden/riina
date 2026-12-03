# Verification

Results apply to the named revision, environment and test type. A unit test,
a native decode test and a desktop playback check establish different things.
This guide records the scope and limits of evidence used by the
[current status](status.md) and acceptance inventories. Attach new
measurements to the relevant feature or artifact.

## Running checks

### Portable and workspace checks

```powershell
cargo xtask check --fast
cargo xtask check
cargo build --workspace --locked
```

Use the fast gate after a batch and the full gate at integration points. See
[check selection](development.md#checks) and the [Windows setup](development.md#windows-setup)
for the checkout-local wrapper. Run `python scripts/check-assets.py --staged`
after staging asset changes and before publishing. Launch long checks
asynchronously and record their exact revisions.
The Windows source gates default to at most four concurrent Rust tests.
Set `RUST_TEST_THREADS` to override that limit.

The headless player check shares one isolated Slint test process across
startup, input bindings, transport, timeline, recents and playlist scenarios.
Run it on its own with
`cargo test -p riina --lib --locked player_callbacks_and_playback_projection_work_headlessly`.

Run `cargo xtask ui` for a batch of interface changes. It exercises widget
interaction and Windows pixel comparisons in one Cargo invocation with shared
dependencies. The standalone `cargo test -p riina-ui --test headless_visual --locked`
is useful for render-only checks. Cargo can build a separate Slint dependency
configuration the first time that target runs on its own.

### Native playback

```powershell
cargo xtask native
```

The suite exercises real decoding and commands with null audio output. Verify
visible presentation, audible output, pass-through audio and HDR luminance
separately. Set `RIINA_TEST_MPV_LIBRARY` to use another provisioned engine.
See [port development](port-development.md) for other-platform library paths.

On Windows, all 101 libmpv integration tests passed at `00a6a284` after
the worker event and client paths moved into separate modules. The run covered
window commands, file transitions, seeking, artwork and frame extraction with
the reused development engine. Its SHA-256 was
`a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`.

The regrouped Windows playlist suite passed all 20 tests at `5d304325` with
the same engine. The run covered catalog actions, queue ordering, repeat,
shuffle and export reopening relative media from a different directory.

### Screenshot delivery

The Windows fast gate and all 101 pinned-engine integration tests passed at
`6951ab0b`. The worker and application tests cover multiple screenshot replies
in one event drain, delivery across a media change, clipboard work retained
while the decoder is busy, and preview supersession. The native screenshot
tests cover successful and failed writes, six configured output formats and
pixel decoding for JPEG XL and AVIF.

The Windows app and UI gate passed again at `7150c1d7`. The full Linux x64 build
at that revision passed the isolated Sway clipboard check with the same paused
playhead before and after each capture. A separate Wayland client read distinct
320 × 180 PNGs from JPEG XL screenshots taken at 0.208 and 1.125 seconds.
Clipboard-only output left no saved files, and normal shutdown removed the
private capture directory and closed the player.

- Linux application SHA-256 `a5755d6a63c274080c44b9de2b468a116ed40c1aead9d0402a213a7435494c07`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Reused Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Extracted application and desktop checks

```powershell
./scripts/smoke-windows-package.ps1 `
  -Executable C:\package\riina.exe `
  -Fixture tests/fixtures/moving-square.avi `
  -ReportPath C:\evidence\fresh-smoke.json `
  -CaptureDesktop
```

Use a new absolute report path. The runner creates a disposable profile and
isolated media folder, launches the exact executable, enforces a deadline,
validates its report and waits for normal exit. It checks persisted settings
after shutdown and cleans up only its own process on failure.

For local lifecycle checks, use `-PrivateDesktop` in place of
`-CaptureDesktop`. The driver runs the native player on a separate Win32
desktop while the active desktop stays unchanged. A Job Object bounds the
driver and its child processes. It uses the PowerShell executable of the
calling process and retains a handle to check the player's exit code. The
JSON report and driver log remain available for inspection.

The application driver checks native menu availability, volume geometry,
fullscreen/controller reveal, surface alignment and restoration. It invokes the
same deferred action as double-click fullscreen; it does not inject a physical
OS double-click. Captures and geometry cannot certify physical-display pixels.

For manual testing, follow [the GUI session procedure](development.md#gui-sessions)
and [the regression sweep](implementation-plan.md#regression-gates). Verify the
actual display, sound and HDR separately. Close the test instance and confirm
no stale Riina process remains before rebuilding.

### Windows playlist pointer transfer

Open two non-overlapping players in one process on an isolated profile. Set
each playlist to a different paused clip and keep the order of the queued
rows visible. Select two local clips in the source, including a filename
with a space or `#`, and drag them to the receiving player's right edge with
its playlist closed. Wait for the playlist to appear and release between two
rows. Verify the inserted order and location, the original source selection,
and both paused playheads.

Repeat with a mixed local and stream selection. During a third drag, move
over an insertion gap and press Escape. Start another drag, leave the source
window and return to a different gap in its own playlist. Cancellation keeps
both queues intact. The return moves the existing rows in the source and
keeps the peer queue intact. Repeat across displays with different scale
factors when available. Record both windows' queues, media and positions
and confirm that closing the players ends the exact test process.

Drag a media URL offered as plain Unicode text over the receiving player's
right edge with its playlist closed. Check that the playlist appears before
release and that the URL is inserted at the indicated row. Repeat with
unrelated text and check that the playlist stays closed.

The grouped Windows application suite exercises native OLE receivers in an
isolated test process. Use a Windows desktop session with pointer input for
the full gesture. Repeat with the primary mouse button mapped to the right
button in the test session. [Callback evidence](#windows-playlist-drag-handoff)

### Windows taskbar Jump List

Run the installer smoke in a separate Windows profile. Confirm the Start menu
and opt-in desktop shortcuts target the installed player and use
`org.riina.player`. Reopen the installed app on that profile's Explorer
desktop with Windows recent items and Riina's Open Recent menu enabled.
Open a file with spaces, Unicode, `#` and
`%` in its name. Select it from the player's taskbar Jump List and verify that
the installed executable opens the exact file. Clear Open Recent and check
that the entry disappears. Verify normal exit before uninstalling the test
package. [Windows shortcut identity](https://learn.microsoft.com/en-us/windows/win32/properties/props-system-appusermodel-id)

### Native playlist composition

On a desktop with an input method installed, pause a file and queue two files
whose titles start with characters that can be composed. Focus a playlist
row and start composing one of those titles. Resize the player while the
candidate window is open. Check that the candidate window follows the row and
that only committed text changes the playlist selection. The original file
and paused position must stay in place.

Repeat at both sidebar placements and in Music Mode. Move focus from the
playlist to an editable Quick Settings field and compose text there. Check
that the field keeps the text and the playlist selection stays put. Switch
away from the application and back, then repeat composition on the refocused
playlist row. Record which native input method and window platform were used.

### Native Quick Settings track composition

Pause a file with several named tracks, including captions whose names can
be composed. Focus a track row in Video, Audio, or Subtitles. Type a prefix
and check that the focused list selects the matching track. During native
composition check that preedit leaves the active track in place and that
committing the prefix selects the requested lane. In Subtitles, check the
primary and secondary selections separately. Compare the paused filename
and playhead before and after the change.

Repeat at both sidebar placements. Check a modified player shortcut while
the list owns focus. Move focus to an editable field, compose there and check
that the track selection stays in place. Record the input method, window
platform and track IDs.

## Evidence index

- [Exact Windows release](#current-windows-release)
- [Application and desktop integration](#application-and-desktop-integration)
- [Files and playlists](#files-and-playlists)
- [Player controls and menus](#player-controls-and-menus)
- [Settings, accessibility and plugins](#settings-accessibility-and-plugins)
- [Video output](#video-output)

The [implementation plan](implementation-plan.md) lists outstanding acceptance
checks. The [visual ledger](visual-reference-audit.csv) identifies the measured
states and links to the original evidence. Use the same fixture, playback frame,
client size and display scale for a matched comparison.

## Current Windows release

### 0.5.1 Windows release (2026-11-27)

The published Windows installer and portable ZIP use source
`3113ad0a140a878f3a80570707465e88cb453897`. The release workflow passed readiness,
packaging and exact extracted package verification. It reused the verified
native engine. Its playback and lifecycle tests passed, and the installer
verification confirmed that the installed payload matches the portable payload.
The hosted software-graphics smoke passed, along with same-version reinstall,
profile preservation, shortcuts and uninstall. [Release workflow](https://github.com/deminden/riina/actions/runs/46049295083)
[Package audit](https://github.com/deminden/riina/releases/download/v0.5.1/RELEASE-VERIFICATION.json)
[Installer smoke](https://github.com/deminden/riina/releases/download/v0.5.1/INSTALLER-SMOKE.json)

The published checksum file matches the asset digests reported by GitHub.
[Published checksums](https://github.com/deminden/riina/releases/download/v0.5.1/SHA256SUMS.txt)

- Installer SHA-256 `38856ffc86ed5593b27bc9f511c3cc4d616f1735411117acdfdd3bb36b0fdbbc`
- Portable ZIP SHA-256 `780b2559ff77b4cde3e821b3e98466922717c50e264c9f34f18580dab59326a2`
- Packaged libmpv SHA-256 `08b95b3edfa98b1f95a1d3eeebadb4d59ea2f4236464b480eb2235775cb0d934`

The release installer smoke checked the installed Start menu shortcut target
and opt-in desktop shortcut. The development smoke also reads both shortcut
targets and their Jump List app ID. Pass `-PrivateDesktop` to run its application
replay on a separate Windows desktop.

The packaged engine passed runtime inventory, imports, license and
source-manifest checks. With `RIINA_REQUIRE_FIELD_ORDER=1`, all 77 native
Windows tests passed, including cadence and the field pattern in all 72 saved
frames from the interlaced fixtures.

## Application and desktop integration

### Automatic pause during window transitions

The Windows source gate at `2cc86b28` passed 906 app tests and seven rendered
comparisons. Playback tests covered a replacement open queued before the next
decoder generation, a rejected automatic pause, and an existing manual pause.
The same build ran on a private Win32 desktop with the pinned engine. Minimizing
the native player frame paused the fixture. Restoring it resumed playback and
kept the native surfaces aligned. The exact process exited normally.

The locked Linux x64 build ran the [X11 window pause check](port-development.md#isolated-x11-playback-check)
under Openbox in an authenticated Xvfb desktop. Settings kept the current
file playing. A separate X11 application took focus and paused playback, and
returning focus resumed it. After disabling pause on inactive windows in
Settings, minimize and restore still paused and resumed the same file. A
replacement opened while minimized kept its paused state and position after
restore. The exact process exited normally.

- Windows application SHA-256 `fe7a0e31ff9e3242e3b3f2d41518c6a4ca2d9af1c64c07ab6f4b00b89c07ecff`
- Reused Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Windows smoke report SHA-256 `db194f51f82eaf4e6dbc2f4a77c5ad93238d8ed6694cce25d9aa71d10d6f633a`
- Linux application SHA-256 `4c0d01e54139d8318257a7e109e5a8e46c58a1b5f64a7118688818822a29c03a`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### X11 playback and fullscreen smoke (2026-12-03)

The checked-in [X11 smoke procedure](port-development.md#isolated-x11-playback-check)
ran the locked Linux x64 build at `bb4cadcd` in an authenticated Xvfb session
with Openbox. It captured the first decoded frame, started and paused playback
with Space, resized the same window and entered fullscreen. Escape restored
the measured windowed client bounds. The two 1280 × 800 captures showed the
same paused frame, and the player exited normally on Alt+F4.

- Linux application SHA-256 `ac3d599a1ecb440fc844bf68ddc3665d5bc881ecfee4e80e86f223bbf0944814`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- X11 fullscreen capture SHA-256 `0b3bfe2d8d2cf883c2b9b22c89048cbb8f92e9c63d9ab25e3fab1475b063070b`
- X11 restored capture SHA-256 `41c2990a957dac948d5e04f091618b207ad85fa387749cb33e414167f9e77602`

### Wayland smoke check and file-open preferences (2026-12-02)

The [repeatable Wayland smoke check](port-development.md#isolated-wayland-playback-check)
ran on the X11 work-area candidate using the same Linux engine. It captured
the 1280 × 800 desktop before and after the fixture advanced through keyboard
play and pause. With the window resized to 720 × 440 and positioned at
(280, 180), the video marker was at 0.313 of its client width. F entered
fullscreen and the marker appeared at 0.311. Escape restored the size,
position and paused frame, with the marker back at 0.313. The compositor
closed the window and the exact application process exited successfully.

Separate controlled-portal runs on the same candidate exercised both window
opening preferences. In each run the first modal picker belonged to the
original player, and cancelling kept the original paused file and position.
The second picker opened the selected media paused. With new windows enabled,
the original player remained open after the second was closed. With reuse
enabled, the original window played the new media. Each run restored the
positioned window from fullscreen and ended with clean application shutdown.

- Linux application SHA-256 `6335a9f85d47d71f3c8bd7e6c2b8eec2a98d74aa1e5b505afbfc2f0945a88afd`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Welcome recent file checks (2026-12-02)

The grouped Windows gate at `65611b6b` passed strict Clippy, 874 app library
tests, 135 widget tests and six rendered comparisons. It exercised Welcome's
asynchronous resume check, aliases, unavailable files and retirement of stale
lookups on close and reopen.

The Apple Silicon check at `2027dd4e` passed locked Clippy for all Riina targets
and linked the app and launcher. This build moves startup AppKit bookmark recovery
off the main thread. The packager confirmed that both Mach-O executables are
arm64 and declare macOS 13.0. Native bookmark recovery, Welcome behavior and
bundle playback still need a Mac run.

- Apple Silicon application SHA-256 `63909f488161bcb754fd3f0f4ac366d0869874fd316f3ca6b3055d870bd95c55`
- Apple Silicon launcher SHA-256 `4d95c04f73137e0c453cd21f0ac9990812367340eb0924e9b28196e1d0e1fec5`

### macOS development bundle smoke workflow (2026-12-02)

At `8694d72b`, strict Apple Silicon cross-Clippy and locked linking passed for
Riina and its launcher. The build includes the macOS speech adapter and the
shared rate and repeat command path. Both executables are arm64 and declare
macOS 13.0. Playback, Now Playing and speech still need a native bundle run.

- Apple Silicon application SHA-256 `a6c8c61196cb5bdc674582bf5bfd74041e5aeec5fb1fed80881b362966baaea5`
- Apple Silicon launcher SHA-256 `d29037bc27e5887980b4c7508ac02442055c1f33dccb1832db148a8f3fdbf522`

The [native bundle smoke procedure](port-development.md#native-macos-bundle-smoke-check)
checks visible playback, fullscreen and AppKit quit. The Launch Services cases
require ordered file and folder opens in the existing player and a separate
profile with the new-window preference. Python tests exercised simulated capture
and IPC, including rejection of stale fullscreen geometry, reordered queues,
replacement windows and moving playheads. The workflow and shell commands
passed syntax checks. Native bundle execution remains open.

### Desktop Open Recent registration (2026-12-02)

Isolated Wayland and X11 replays at `bb4cadcd` paused the conditional desktop
write after it read the bookmark store. Another application then registered
the same file. Clear Menu removed Riina's registration, preserved both of the
other application's entries and accepted the file opened after the clear.
Keyboard input stayed responsive, the new file was visible and paused, and
normal shutdown finished a second pending clear.

- Linux application SHA-256 `ac3d599a1ecb440fc844bf68ddc3665d5bc881ecfee4e80e86f223bbf0944814`
- Wayland desktop capture SHA-256 `500c28ae8c3934b740ef031076868639db0fb3628909a44d919cd7f5c7ccf520`
- X11 desktop capture SHA-256 `f445905d617b05a482364ba2ee42bff12339806b83ed6843d29243f012619f7f`

At `bbc1cc95`, a native COM test verified picker options and resolved a folder
containing `#` and `%` from its canonical path. A separate Shell probe resolved
the matching file from its ordinary absolute path. The current Jump List
adapter uses links that target Riina directly. A native probe registered a
file with spaces, Unicode, `#` and `%` under an isolated app ID. The Shell's
Recent list returned the exact file argument, and clearing removed the item.
The next installed-package check must verify the shortcut's app ID and launch
the media from the taskbar Jump List.
[Shell registration API](https://learn.microsoft.com/en-us/windows/win32/api/shlobj_core/ns-shlobj_core-shardappidinfolink)

The locked Linux x64 build at `5f70980b` passed strict Clippy and 17 focused
recent-file tests. The [Wayland privacy check](port-development.md#isolated-wayland-playback-check)
disabled desktop recording while a path was queued. The writer rechecked the
policy, kept the file out of XBEL and preserved the profile's own recent list.
Clear Menu retained the other application's entry, and re-enabling recording
allowed a later file to register. Isolated runs verified the GSettings keyfile
and dconf backends on the same binary and engine.

- Linux application SHA-256 `15c121b149866a62167be2f9c2b57c9d0e9364e9ff40db247636716d4b6669fe`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Keyfile replay final XBEL SHA-256 `a4e8c984584c4254c65cda22193f397fba3b0979d0e9f94694a3a063f686e411`
- dconf replay final XBEL SHA-256 `6ff5e48b4b440c8d65253f090be1cea8ba48cc5800700faf41c7f638f3cd93d5`

### Windows fullscreen Layout and folder ownership (2026-12-02)

The private Windows desktop replay at `3664c27a` moved the Layout placement
control to the leading sidebar and entered fullscreen through libmpv. Right
Arrow moved the focused control to the trailing sidebar. Leaving fullscreen
restored the same short window and kept the control visible. Left Arrow moved
it back to the leading sidebar. The file stayed paused at its original
position, and the same process exited normally.

On the same binary, two players opened in one process. A native folder picker
disabled its owner and left the other player available. The owner survived a
close request while the picker was active. The other player kept its paused
playhead until it closed, while the picker stayed attached to its owner.
Cancel restored the same window. Selecting a folder in the next picker
opened a new player, and closing both remaining windows ended the process.
Both checks left the active desktop in place.

- Windows application SHA-256 `c1fc939ab8ea7a95cd3d2b791654a1388f374297d31a559125532494341a4445`
- Reused Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### macOS video activation click (2026-12-01)

Strict Apple Silicon cross-target Clippy passed for the application and its
test targets. The AppKit content view reads the receiving player's current
first-click preference. The shared scene supplies the current bounds of the
title bar, controller, sidebars, floating pin and Music Mode actions.
Clicks outside the video target return to Winit's standard activation
policy.

The full Windows workspace gate passed, including 1,328 Rust tests and
the headless activation test. The test lays out the conditional overlays
before it checks video, the title and controller, the floating pin, a
sidebar, a modal dialog, and visible or hidden Music Mode artwork. Native
background-window input and focus behavior still need a macOS desktop run.

### macOS application menu composition 2026-10-14

The native adapter consolidates application actions in an AppKit menu and
retains Services and visibility actions. The Apple-target probe passed strict
Clippy for the platform modules. Exact order, shortcuts and native menu
interaction still need a Mac desktop run.

### Desktop media key profiles

The grouped source gate checks that Windows routes a shell skip through the
installed profile before using its default 15-second seek. The profile tests
check interval derivation, a transport edit with unchanged intervals, rapid
changes, and disable and re-enable during a pending refresh. The private
Windows desktop check verified native metadata, artwork, rate, repeat and
withdrawal on the app-owned WinRT registration. The Windows workspace gate
passed with 905 application library tests, 137 Quick Settings tests and seven
rendered comparisons. The pinned-engine null-output suite passed all 101 tests.

At `f4fdecac`, the Apple Silicon app and launcher passed the all-targets Clippy
check and cross-linked as arm64 Mach-O executables with macOS 13.0 as their
minimum deployment version. Shell-client transport and
[native macOS Control Center](port-development.md#macos-now-playing-key-profiles)
remain open.

### Windows desktop artwork stream

At `8694d72b`, strict Clippy and 898 application tests passed on Windows. The
desktop-media tests covered rate and repeat requests reaching typed playback
commands. A separate private-desktop check read the live WinRT properties
through a track-to-playlist repeat change, a rate change and session shutdown.
[Windows media transport controls](https://learn.microsoft.com/en-us/windows/apps/develop/media-playback/system-media-transport-controls)

A desktop-client probe on the prior `56dd92ce` application build verified
decoder playback on an isolated Win32 desktop. The Windows media-session
broker reported zero entries to clients on the private and input desktops.
Its end-to-end remote commands still need an ordinary desktop session.

The Windows artwork adapter returned a complete 635-byte JPEG through WinRT
after the input buffer was released. At `c7bbdbc8`, an isolated native Windows
registration published a cover and cleared it on the next file. The pinned
engine accepted a desktop seek on the original paused file and kept replacement
media unchanged when it received stale absolute and relative seeks. The grouped
Windows gate passed strict Clippy, 883 app tests, 136 widget tests and six rendered
comparisons. Thirteen app tests were ignored in the grouped run.

- Application test executable SHA-256 `e522bdd6644372c193828d6932e5778c30e9e45e899e0dbf6c968521a5576d97`
- Reused Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Linux desktop artwork

The locked Linux x64 application at `56dd92ce` passed strict Clippy and 875
application tests. Using a private Sway and D-Bus session, the artwork
check read a JPEG from the video's timeline, replaced it with an attached
cover, and withdrew the cover on a plain audio track. Disabling media controls
in Settings removed both the MPRIS session and the image while the file stayed
paused. Re-enabling restored the image. Stop removed it again and the exact
test process exited normally.

The same build accepted a queued path containing spaces, `#` and `%` over
MPRIS. Changing rate to 1.5× and back to 1× updated both the paused decoder
and the rate published to the desktop client. Next, Previous and a seek past
the end moved through the repeating playlist while playback stayed paused. The
desktop client checked valid absolute and relative seeks against libmpv, then
sent stale, negative and past-end absolute positions while checking that the
paused playhead stayed in place. Play and Pause reached the current decoder.
[Wayland procedure](port-development.md#isolated-wayland-playback-check)

- Linux application SHA-256 `20445e708e67d234ceee2c23a85b18e5ced6144d39eca28a27041c5c381c1234`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Timeline JPEG SHA-256 `9fd6dee2d1da17d31b6cc4585b1c6b957d5abab38429cc826561ef731c06fc5d`
- Attached cover JPEG SHA-256 `986b037bd390e08a58c542578b5daa1385e0f1ce59028257fc4348993b9009a8`
- Transport report SHA-256 `3a0ad8558e03ac8053aa0c4aba24b0e0a5fdec37cb5f81cfb6eafb5c6053fd48`

## Files and playlists

### Repeated desktop document opens

With separate players enabled and duplicates disabled, the isolated Sway
runner submitted the same `.url` shortcut twice while a loopback server held
its response. The original paused player remained open and one other player
made a single request. After the server released the clip, the runner observed
decoded video and reopened the shortcut twice through the desktop entry that
Settings generated. GIO requested the Sway launch token and passed it with the
selection. The reused player became urgent under the default policy and received
focus under `smart`. The player count and HTTP request count stayed the same,
and both players closed normally. [Sway focus policy](https://raw.githubusercontent.com/swaywm/sway/1.11/sway/sway.5.scd)

The locked Linux x64 build at `2956cf4d` passed the Sway replay and a native
Wayland run on Labwc 0.9.3 with wlroots 0.19.2. Two shortcut opens during loading
shared one stream player and one HTTP request. With the stream decoded, a
focused GTK launcher obtained a token from a keyboard event and opened the
shortcut through the desktop entry that Settings generated. Labwc focused the
existing stream player, which showed the fixture in a 1280 × 720 desktop capture.
Riina then submitted the consumed token to the same Wayland surface. Labwc
rejected it and kept focus on the launcher. The player set and server request
count stayed the same. Both player windows closed and the process exited normally.
[Labwc activation implementation](https://github.com/labwc/labwc/blob/0.9.3/src/xdg.c)

On a private Windows desktop, the locked build received two Open Recent
commands while the response was held. The original frame and one stream frame
remained visible, and the server received one request. Another selection after
load kept the same stream frame and HTTP request count. Both frames closed
normally and the active desktop stayed in place.

The Windows source gate includes a regression that submits both opens before
the event loop creates the target HWND. It verifies that the same player owns
both requests and that startup retains the focus request. Foreground activation
still needs a replay in an ordinary Windows desktop session.

The full Windows source gate passed with 906 app library tests, 138 widget
tests and seven rendered comparisons. Linux all-targets Clippy and 879 app
tests covered token delivery and rejected malformed packets. The refactored
Apple Silicon app and launcher passed all-targets Clippy and cross-linked with
a macOS 13 minimum. Native macOS playback and window lifecycle remain open.

- Linux application for the Sway and Labwc replays SHA-256 `4c5ac152f5dff9dbfa667bcf590b70a7eeeb9782506b7cac8310dbeba3852b55`
- Labwc desktop capture SHA-256 `7968e52497f0a2eece6398f005e7a3b2ae1c60f35606077ede6787e55a797e1f`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Windows application SHA-256 `42186323391c10934d336a200d4de92764fcd0fd6d6415ef55172e75aadada75`
- Reused Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- [Isolated Wayland procedure](port-development.md#isolated-wayland-playback-check)
- [Isolated Labwc procedure](port-development.md#isolated-labwc-desktop-activation-check)

### Linux filename ordering

The comparator at `04ad206f` was compiled against the locked GLib bindings
and tested with private German and Swedish locale data. The same accented
filenames changed order with `LC_COLLATE`. Both runs preserved numeric order
for long digit runs, treated canonically equivalent Unicode spellings alike,
and restored the calling thread's locale. [GLib filename collation](https://docs.gtk.org/glib/func.utf8_collate_key_for_filename.html)

### Windows playlist drag handoff

The grouped application suite exercises the native OLE receivers in an
isolated Winit process. A URI list and a media URL offered as Unicode text
start the playlist preview. An absolute path offered as text enters the local
file eligibility path. Unrelated text is rejected on entry and when offered
at release. Modifier changes select supported effects, and returning to a
second source HWND uses its DPI-scaled coordinates. A hidden peer's stationary
hover timer fires inside the nested Windows message loop. The
[pointer procedure](#windows-playlist-pointer-transfer) remains open on two
visible players.

The Windows source gate passed with 902 app library tests, 137 Quick Settings
tests and seven rendered comparisons. The separate null-output suite passed
all 101 tests with the existing pinned Windows libmpv.

### Windows Layout and playlist callbacks (2026-12-02)

The grouped Windows check at `2bd5ad8e` passed strict Clippy, 874 app library
tests, 135 widget tests and six rendered comparisons. Thirteen app library
tests were marked ignored in the outer harness. The isolated player worker
ran through the app tests and passed.

The Layout widget test moved the focused placement control to the opposite
sidebar after shrinking the client to 285 × 310 logical points. The control
was visible on arrival. Left and Right Arrow moved it between the two
sidebars and did nothing when it was already on the requested side.

The locked Windows app build passed a private desktop replay. UI Automation
moved Layout to the leading side. Right Arrow returned the focused control
to the trailing side, and Left Arrow moved it back. The paused file and position
were unchanged. The exact app exited normally and the active desktop stayed
in place.

- Windows application SHA-256 `d2352765f6105bbf59da6b7e14ca8d8e7910d58461b8d426917847d9af4c7087`
- Reused Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The isolated app worker exercised native OLE drop callbacks on two hidden
windows. A URI-list offer reported a playable preview. A mixed file and URL
selection reached only the receiving window with its order and logical
coordinates intact. Cancellation produced no insertion. Returning to the
source reported its position once without copying rows. The
[pointer procedure](#windows-playlist-pointer-transfer) covers the remaining
visible-window drag check.

### Apple Silicon playlist drag build

The Apple Silicon application and launcher at `c7bbdbc8` passed strict Clippy
and linked with a macOS 13 minimum. Native testing still needs to exercise
AppKit's copy modifier, cancellation and return to the source playlist.

- Apple Silicon application SHA-256 `7a2d89d536756ed718655944dd8f3809750d65ee953bdae338509bb0e29f9b13`
- Apple Silicon launcher SHA-256 `d647d955c4eb91f8dae48d0cbd1bc1cb11f894ef79c5668efaa1cb142f1b1000`

### X11 playlist transfer

The [isolated X11 runner](port-development.md#isolated-x11-playback-check)
passed `--playlist-transfer` on the locked `e07f2e59` build. Escape closed
the peer's temporary playlist while the button was down and kept both queues
intact. A second drag copied two selected entries before the peer playlist's
second row. Leaving and returning to the source playlist reordered the original
entries. Typing a title prefix selected only the matching row in the source.
Both playheads stayed paused, and closing both windows ended the one Riina
process. Separate Xvfb protocol checks cover
proxy discovery, ordered URI data, final-position acknowledgement and native
button-grab negotiation.

- Linux application SHA-256 `2909122637c7e01da00c6cd6835fe30bbcae9909968198d7765b9be9e2ee5557`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- X11 after-insertion capture SHA-256 `313f1e87c3b8ba793696cbe30581388fcecc949ed58b696503d02fecee9ebdbc`

The isolated Xvfb replay at `ac8c636b` also used X11 keyboard input to select
an accented title in the playlist sidebar and cycle accented matches in
Music Mode. Both selections left the same file and position paused. The
same run checked the Video preset at 285 × 180 logical points, reopened the
paused History fixture and closed the exact player process normally.

- X11 Unicode sidebar capture SHA-256 `b6c8ca4fea10ca880482e5f651425897320ca462d80ff0d92547a29a4e70fb90`
- X11 Unicode Music Mode capture SHA-256 `2a27c04f4b34f416cb65faadde77444e9111d9d153070cea65a22d3d38199a5f`

The Windows source gate at the same revision passed strict Clippy, 885
application library tests, 136 widget tests and six rendered comparisons.
The widget suite covered title selection in both playlist surfaces and
preserved the application menu shortcut after Shift+F10. Thirteen app
library tests were ignored in the grouped run.

The Windows source gate at `8dedd195` also passed strict Clippy, 886 app
library tests, 136 widget tests and six rendered comparisons. The app tests
covered a composed title prefix, focus remaining within the playlist and
playback feedback clearing the compact controller.

On the private Windows desktop, a Unicode keyboard event selected the
accented sidebar title while the same file and playhead stayed paused.
A separate replay on the same binary repeated an accented key to cycle
Music Mode selection. It preserved the paused file and playhead, then
closed normally. Native Windows input-method composition remains open.

- Windows application SHA-256 `80dc25132c473d2ec7c9dd2fd2aeadf07e0ff8e767ad2a52a18ca041b2a6bbbb`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Wayland playlist keyboard selection

The locked Linux x64 application at `ac8c636b` selected a row by typing a
Unicode title prefix in the sidebar. In Music Mode, repeating the accented
first character cycled to the second matching title. The same file and
playhead stayed paused, and the player exited normally. The same isolated
session checked all four Quick Settings categories, resized the Video preset
rail and reopened a Playback History entry by keyboard.
[Wayland procedure](port-development.md#isolated-wayland-playback-check)

- Linux application SHA-256 `3ae493ada75a39ccda1b18cf7af171406603be0a4101473241003ef35c3c13a8`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Playlist composition and focus ownership

In isolated Sway, a test input method sent preedit and committed text through
the Wayland protocol in the sidebar and Music Mode. Preedit left selection
where it was. Committing an accented prefix selected the matching row, and
the original paused file and playhead stayed in place. The compositor trace
showed candidate rectangles following the selected row while the player used
the shared text-input object. The process exited normally. A second run of
the same binary verified contextual replacement, preedit cancellation,
password privacy and focus changes in the embedded browser.

The Windows widget check resized both sidebar placements, restored the playlist
input context after window activation and verified that focus transferred to
the Quick Settings text field. The workspace gate passed 905 application
library tests, 138 widget tests and seven rendered comparisons.
[Native desktop procedure](#native-playlist-composition)

- Linux application SHA-256 `7f71fb527f1c698ea0170235ddd00e03090a78963b8b8a80ed1c34e3aae2115f`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Wayland playlist transfer (2026-12-02)

The isolated Sway replay at `3664c27a` opened the receiving playlist by holding
the pointer at the player's edge. Releasing between windows closed the temporary
playlist and preserved both queues. A second drag copied two selected rows
before the receiving queue's second item. A return drag reordered the existing
source rows. Both paused playheads stayed in place and the two windows closed
normally in one process. A separate GTK receiver read `text/uri-list` in source
queue order with escaped local filenames, CRLF delimiters and the original
stream URL escapes.

- Linux application SHA-256 `af06d1782c801dd196850349a6abff71d91aef4d84a1c5ccd957ff1506351587`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland before-release capture SHA-256 `65516ccddf15746b1c473cb67226fa2b5288fc9e465f98e6c6a6751ed5ed1bf0`
- Wayland after-insertion capture SHA-256 `3eec1751e3b7586a253ff739c93490fd3500e87a707ec01b9da7b01c1c651c3e`
- GTK receiver check used Linux application SHA-256 `9d0cda6af65d579dcbbef55110f9a762e680b3ba6515acd06e82937bba178d0b`

### X11 media link and file drops (2026-11-26)

The locked Linux application build and strict application Clippy passed.
Five focused tests covered URI and plain-text parsing, and the separate
player and Welcome routes. On isolated X11 desktops, real GTK text drags
opened a paused loopback stream
from Welcome and inserted a stream URL in the visible playlist without
changing its active item. An Xdnd client canceled one selection and sent
two URI-list files in a second incremental transfer. Release preceded
completion, and the files arrived in order, including the Unicode filename.
Holding a file at the right edge revealed the temporary playlist and let the
user insert the file without resuming playback.

An expired selection was rejected without changing the playlist. GTK then
dropped a plain-text stream URL and an escaped local file URI onto the video.
Both played in the receiving window with the default multi-window setting.
The window kept playback paused and closed normally after the second drop.

The same Linux build passed a native Wayland regression. A GTK source
inserted two files at row 27 in a scrolled playlist, leaving its active
item paused. The Linux test players exited normally.

The locked Windows workspace build, full source gate and all 72 native
playback tests passed. Locked workspace source checks passed for Apple
Silicon and Intel.

- Linux application SHA-256 `55b92d7b6b7fe63037d277d7fac233186cf0e792f87909114cda781390c50cc6`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Files dropped into the playlist 2026-11-23

The playlist sidebar resolves the visible insertion gap at drop time, including
the current scroll offset. Folder scanning runs in the background. The mpv
worker resolves the captured playlist item ID against the current order before
inserting. A removed target produces an unavailable-position error. Drops
below the final row append. The video surface retains its media-open action.

On Ubuntu 26.04 in WSL, a GTK drag inserted a folder before the second playlist
entry. The engine reported `Clip 2 — café.avi` followed by `Clip 10.avi`, with
the original video still paused at the same position. Dropping beneath the
rows appended another video, a subtitle-only drop left the list and tracks
alone, and a drop onto the video opened the new file. The two 1280 × 800 desktop
captures showed the list before and after insertion. Quit exited normally and
left no Riina process. The Linux executable SHA-256 was
`decf995355140df5c46ef956961d4d3670f527f55446467e57aad3bd1849f135`.

The Windows workspace gate passed 873 Rust and 78 Python tests, including
left- and right-sidebar hit testing, scroll offsets and stale insertion IDs.
The locked Windows build passed ten native playback and shutdown checks on an
isolated desktop in 9.227 s. The pinned libmpv playlist group passed four tests.
The locked Linux build, strict workspace Clippy and 836 Rust tests passed.
Strict workspace Clippy passed the Apple Silicon source check with Zig 0.15.2.
Native drag-and-drop verification in this batch covers X11. Raw URL and text
drops remain open.

### Wayland file and URL drops 2026-11-23

Riina negotiates the Wayland data offer on Winit's display. It reads URI lists
and plain-text media references off the UI thread. It uses compositor coordinates
for hover and playlist insertion. During the first Welcome test the compositor
delivered the drop, but the player stayed unmapped until it received an explicit
first-frame redraw. Riina now requests that redraw when it shows a Wayland
toplevel.

On Ubuntu 26.04 in WSL, Sway ran with XWayland disabled and no X11 display.
A native GTK file drag opened the fixture from Welcome and presented video.
A folder drag revealed the playlist, appended both files and closed the
temporary playlist. Playback stayed paused at 1.25 s. A plain-text HTTP URL
drop opened a second fixture served over loopback. The 1280 × 800 desktop
captures showed video and the revealed playlist. Quit closed Riina, and the
isolated compositor shut down. The verified Linux executable SHA-256 was
`9b8c7576ed925d776f28e2c1455d082722fa2686ef4bf8089fe7cae7d4b70ec1`.

The Windows workspace gate passed 875 Rust and 78 Python tests, and the locked
build passed. The Linux locked build, strict workspace Clippy and 839 Rust
tests passed. On X11, the same executable opened a mixed media and subtitle
drop from Welcome, attached the subtitle and quit normally.

### macOS file and URL drops 2026-11-23

The AppKit destination reads modern and legacy file lists, browser URLs and
plain-text media references. File lists take priority. The destination supplies
the release position to the shared playlist target resolver before the
temporary playlist closes.

Strict workspace Clippy passed for `aarch64-apple-darwin` from Windows. The
Windows workspace gate passed 878 Rust and 78 Python tests. A linked macOS
build and desktop verification of Finder and Safari drops, playlist insertion
and cancellation remain open.

### X11 playlist clipboard formats 2026-11-25

Linux passed strict Clippy, 616 application unit tests and 67 widget tests.
X11 and Wayland use the same file URL encoding, with regression coverage for
escaped carriage returns, line feeds, Unicode and special punctuation.

In isolated X11, a GTK consumer read `text/uri-list`, Unicode text and the
file-manager format after choosing Copy from the Edit menu. The sampled
filename contained spaces, `%` and `#`. A native `MULTIPLE` request preserved
both supported results and rejected an unsupported target in the same request.
An external GTK folder offer remained usable after Riina owned the selection.
Cut removed the playlist row and kept its file available as Copy for external
consumers. An isolated test clipboard manager retained all three formats
after Riina exited.

The same application binary passed the Sway Wayland playlist workflow with
XWayland disabled. File-list and text export, native GTK folder Paste,
focused row editing and normal shutdown all passed on both displays.

- Linux application SHA-256 `83d39c032ddc366198f187fc2b1bf1dae5801c1895c75300a8fb7a24d86326f3`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Mixed media and subtitle drops 2026-10-12

The typed open intent defers subtitle attachment until replacement media loads;
a later open/stop cancels it. The native test
`opening_dropped_media_with_subtitles_attaches_them_to_the_new_file` passed.
Bounded Windows `.url` parsing rejects malformed/out-of-section targets and
unsupported schemes. OS drag/drop, raw text/URL payloads and playlist insertion
remain separate GUI checks.

### Manual-open repeat mode

`media_open` tests cover default-off behavior, playlist/file loop mapping and
validation only when enabled. Live preference interaction and exact native loop
behavior require their own evidence.

## Player controls and menus

### Playlist end policy and visible restart

Both X11 and Wayland replays start a paused five-second clip and play it through
EOF. The amber marker moves from about 15% to 84% of the client width and stays
there while the clip is paused. The Wayland capture shows frame 119 with both
clocks at `00:05`. Play returns to the same entry, and the next capture shows
frame 3 with elapsed time at `00:00`. With Auto Play Next enabled, the next
clip opens at 0.000 seconds in the same window and honors Pause When Open. With
Auto Play Next disabled, the first clip stays open with the next item queued
even when Keep Window Open is off. With Auto Play Next on and Keep Window Open
off, the player closes when the queue ends. The isolated profile enables Quit
After All Windows Are Closed, so the exact process exits normally.

On a private Windows desktop, the Win32 Playback menu's Resume action advanced
to the queued clip, paused at 0.000 seconds, and restarted the ended clip at
0.042 seconds. The native frame was the same throughout. The seven Windows
native navigation tests passed. Final-frame pixel evidence comes from the
Linux desktops.
[Desktop replay procedure](port-development.md#isolated-wayland-playback-check)

- Linux application SHA-256 `21505b325b437f30a5b1c738e35cbac7f3b745a07455f11090261d20dc0b5e15`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland held-frame capture SHA-256 `c8fc2ead4972da3f083fd474985a038eea704da44072af223fcc222b3719e8c8`
- Wayland restart capture SHA-256 `9d3c6ed48d9ebba935d34e6d049d2ecdd8a6b75a1bd09fd690e878a3560436ab`
- Windows application SHA-256 `9ccfe8f4d596408331fabe6a7764a6f2f25f2ec094bea06da8a5c6b2c66030fb`
- Reused Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Timeline drag pause ownership

IINA v1.5.0's `PlaySliderCell` starts a temporary pause during pointer tracking
and resumes only if playback was running before the gesture. Riina applies
that policy to both player surfaces. The Windows fast gate at `68e430f0`
passed 900 app tests, 136 widget tests and seven software-rendered comparisons.
The gesture regression covers pointer and finger-scroll input in the
seeking and buffering phases, with and without a pre-existing pause.
The pinned Windows libmpv passed all six native seek tests.

The Linux x64 build at `68e430f0` replayed native pointer presses and drags in
the video controller and Music Mode. Each gesture moved the local file's
playhead and held it near 1.667 seconds until release. The player then kept
paused playback paused and resumed playback that had been running. The
[live stream replay](#live-stream-and-timeline-recovery) also passed. Both
sessions closed normally.

The same Wayland build exposed a transient accessibility bounds offset after
resizing the floating controller to 720 × 440. AT-SPI initially reported its
timeline's window-relative left edge at x=57. The rail was near x=187, and
the later AT-SPI measurement was x=186. The pointer replay used rendered
geometry. See [the resize replay](#floating-controller-resize-and-accessibility)
for the follow-up.

- Linux app SHA-256 `cbaad2c751ffa891a84051e31d27e7358d11ebb4e827721aa3b438a3c506854a`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Floating controller resize and accessibility

The Wayland baseline at `68e430f0` resized the paused client from 320 × 180
to 720 × 440 with animations enabled. The native regression measured the
timeline's reported left edge at x=135 while the filled rail began at
x=152 during repositioning. A separate passive observation found the bounds
and rail aligned by the sample at 0.6 seconds without a click or seek.
With animations disabled, they aligned by the 0.25-second sample.

IINA updates the floating layout constraints directly from the viewport in
its resize callback. Riina uses the current layout for the controller's
width and position and keeps its visibility and content fades.
[IINA v1.5.0 floating controller](https://github.com/iina/iina/blob/v1.5.0/iina/OSCFloatingView.swift#L91)

The Windows widget check at `e0b9b27f` went from compact to wide and back
with animations enabled. It checked the controller width and timeline
center before advancing the animation clock. The grouped gate passed all
137 widget tests and seven software-rendered comparisons.

The Linux x64 build at the same revision ran `--timeline-bounds` on Wayland
and X11. The accessible left edge and the start of the painted fill were
x=43 and x=46 in the 320 × 180 client, x=186 and x=188 in the 720 × 440
client, and x=43 and x=46 after restoring the initial size. The small
difference is the inset of the filled rail within the slider. Both runs
retained the paused fixture at 1.25 seconds.

A separate Wayland replay moved the floating controller 79 pixels right
and 45 pixels up with a native pointer. The AT-SPI slider moved by the same
amount while held, and the painted fill stayed two pixels inside its left
edge. Releasing the controller preserved both bounds and the paused frame.
All three desktop checks closed their player normally.

- Linux app SHA-256 `a5c48e83c10fd9dc413900c5fd1e42bbc4f33927652028c42061ae222802ec19`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Live stream and timeline recovery

The Windows fast gate at `d52ea948` passed 900 app tests, 136 widget tests
and seven software-rendered comparisons. The headless player check covered
unknown duration, a known duration without seeking, and a range that disappears
during a drag. Finishing that drag released its pause. The pinned Windows
engine passed all six focused seek tests, including media replacement while a
seek or pause was queued. Run them with `cargo xtask native seeking::`.

The Linux x64 build at the same revision passed the
[Wayland live timeline scenario](port-development.md#isolated-wayland-playback-check).
File → Open URL played the loopback video, AT-SPI exposed a disabled timeline
and the visible elapsed clock reached `00:02`. The engine supplied a growing
duration estimate for this stream. The smoke used private test IPC to restore
the local file in the same window. The timeline re-enabled, Ctrl+J sought to
1.250 seconds while paused, and the player closed normally.

- Linux app SHA-256 `e009ba32d9b9a7bf9ee7bcf9999994bcd695b9273c3db195ad820a8b9ece34f4`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Timeline preview with an unpressed pointer (2026-12-02)

The pinned Windows libmpv test at `ac8c636b` decoded all 101 timeline
samples, including the final paused frame. The independent extractor waits
for libmpv's first playback restart before requesting pixels.
[Native check procedure](#native-playback)

In an isolated Wayland baseline, a native pointer entered the seek slider a quarter
of the way across the five-second fixture. AT-SPI exposed a `0:01` preview,
and the full 1280 × 800 desktop capture recorded the state. Moving to the
three-quarter point without leaving the slider or pressing a button timed out
waiting for `0:03`. The test closed its exact player normally. In pinned Slint
1.19.1, the slider's `moved` callback runs only while the touch area holds a
pointer grab. The replay distinguishes ordinary motion from a new entry or a
seek drag.

- First timeline hover capture SHA-256 `4829eb2861ad431e9021a08263bb254f272520f4539952722b39e632b02713fd`

The Windows software renderer at `1b704fe7` passed all six pixel tests after
the intentional timeline baseline refresh. Decoded comparisons found changes
in 29 player images, confined to their timeline regions. In the 1000 × 640
dark paused-player image, the filled rail at x=380 moved from rows 554–555 to
558–561 and the playhead moved with it. The regenerated baselines also cover
compact and docked controllers and both themes.

The Windows widget executable on the same source passed all 132 tests,
including the 14 selected by the timeline filter. Its gesture test kept the
rail and clocks on the same centerline and checked
that two unpressed moves on the rail reported different preview times in the
main player and Music Mode. It also checked that dragging the playhead hid the
preview and that dragging a loop point sent no seek request.

The locked Linux build at `a4a414c6` passed the same native hover replay with
the existing engine. The preview changed from `0:01` to `0:03` when the pointer
moved within the rail without pressing. Moving away dismissed the preview.
The media, paused playhead and player bounds stayed fixed. Both preview states
were captured at 1280 × 800, and the exact player exited normally.

The same Linux build replayed REF-20 on a 2940 × 1898 Wayland desktop at 2×
scale. The same green fixture was paused at 9.75 seconds. At x=1306, the
rail grew from four rows (1655–1658) in the preceding capture to eight rows
(1664–1671). The pinned IINA rail occupies rows 1667–1674. The replay matched
its eight-pixel thickness with a three-pixel upward offset. The track color
and other controller appearance differences remain open. The player exited
normally after the capture.

- REF-20 replay capture SHA-256 `06a00c42332c1d96b1387e5ddfde2a97670bdab85a90bf139a40ee6244a55b02`
- Linux application SHA-256 `72d490244c7108cab59b50d6ea04d59d9037ef94f3045087864fb7d32ec07943`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Quick Settings speed draft through client resize (2026-12-02)

The grouped Windows gate at `1ad14b74` passed strict Clippy, 135 widget tests
and six rendered comparisons. The shared speed and delay editor reveals its
focused field when the page height changes. The widget regression checks that
the speed draft stays inside the scroll viewport and remains unsubmitted until
Return, alongside the check for cancelling an edit after a playback observation.

The private Windows desktop replay used native Select All and Delete on the
speed draft and reduced the player height. UI Automation could still locate
the visible `1.5` draft. Return applied it once. The same file stayed paused
at the original playhead, the player exited normally, and the active desktop
stayed in place.

- Windows application SHA-256 `8e8601bcc9d67b26468d40fde773bbad84e41b593d932543d2d16e75ccb42021`
- Reused Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Quick Settings slider and preset focus through client resize

The December 2 grouped Windows gate at `7e07cd73` passed strict Clippy,
136 widget tests and six rendered comparisons. The widget cases cover keyboard
steps after shrinking the focused speed slider, an equalizer band revealed in
both directions, and a Video preset rail that keeps its focused item visible
without firing a selection when the window narrows. The custom aspect field
stays visible with its draft intact when both viewports shrink.

A private desktop replay on the linked Windows application repeated the speed
edit with native Select All, Delete and Return. The draft survived the resize
and Return applied `1.5×` while playback stayed paused at the same position. A
separate replay kept the speed slider reachable in the resized client, and a
Right Arrow press increased playback speed without replacing the paused file or
moving its playhead. Both test processes exited normally. The slider's UI
Automation rectangle extended below the controls window in that run.

A follow-up on the same binary measured both native clients at 288 DPI. At the
proposed narrow width, menu wrapping consumed 57 additional physical pixels of
height. After resizing to the measured 855 × 360 physical client, the declared
285 × 120 logical minimum, the entire UI Automation rectangle fit within the
aligned controls client. Right Arrow still adjusted the paused clip, and the
test player exited normally on the private desktop. This check measured native
bounds and keyboard input. A matched visual capture remains open.

A separate replay at the same DPI and minimum client size exposed the custom
aspect field at the end of the Video rail. The `2.39:1` draft stayed inside the
controls client as the player narrowed and shortened. The native aspect value
stayed unchanged until Return committed the draft. The same file stayed paused
at its original position, and the test process exited normally.

- Windows application SHA-256 `18dc2c00bbbad20a593fd93db52c9e31b9c9b63f1ac2950289150f013503fbf1`
- Reused Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The isolated Wayland replay at `5f70980b` kept a virtual keyboard connected
while shrinking the client from 720 × 440 to 285 × 180 logical points. Both
edges of the selected `5:4` segment painted the same selection color in the wide
and compact clients. Left and Home still changed the native aspect option.
This verifies the rail change through actual Wayland input and rendered pixels.
[Linux application and engine identity](#desktop-open-recent-registration-2026-12-02)

- Wayland compact capture SHA-256 `89e3e6a2d9a5d6485e9dd534eba6aee0097a682ba6b0547a60e1719f9e1c218d7`

The checked-in Wayland smoke check with the persistent keyboard and settled
menu actions passed on the `0ba2a38c` binary. It selected all four Quick Settings
pages, kept the `5:4` segment in view through resize, handled Left and Home,
and reopened a Playback History row in the same paused player before normal quit.

The isolated X11 accessibility replay retained the whole `5:4` control
in the short client. Left selected `21:9`, and Home selected Default. AT-SPI
selected all four Quick Settings categories, collapsed and expanded Playback
History and reopened the restored row in the same paused player. After the
new playhead position became available, both the sidebar and Music Mode
selected the second Unicode title without disturbing playback. The test
process closed normally.

- Wayland accessibility application SHA-256 `9ad3a258e2d49097f6760a1cd853f91e5053cce335d1df71a3ac15d89306f2c0`
- X11 accessibility application SHA-256 `93ae838a97c2bd6aeb1ce8a9e34f56afa4d6189ccdd2a7477e14bf0d362220f4`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

The Windows app at `bbc1cc95` passed the private desktop sizing check at
288 DPI. A bottom-right `WM_SIZING` request at the menu-wrap boundary produced
an 855 × 360 client with free sizing and 855 × 481 with the 16:9 lock enabled.
In both runs the controls aligned with the video client, the visible slider
accepted Right Arrow, and the exact process shut down. The replay exercises
native sizing messages and keyboard input.

- Windows application SHA-256 `6b52f83cd5aeb16f36dfb7b0e6366d0793d506c2d17c0c992be932ef85bd8798`
- Reused Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Quick Settings track prefix selection

Windows widget tests exercised the track list on both sidebar edges. A
typed prefix and a committed match moved the focused row through the existing
track selection callback. A modified shortcut still reached playback input,
and the selected-track indicator remained tied to the engine observation.
Focus transfer to the Audio delay field released the track input context.
The full Windows gate passed with 907 app tests, 139 widget tests and seven
rendered comparisons. [Native procedure](#native-quick-settings-track-composition)

On isolated Sway, typing a prefix selected primary subtitle track 1. After
the secondary row reported focus, preedit kept the existing tracks in place.
Committing a decomposed accented prefix selected secondary track 3 and kept
primary track 1. With the track list still focused, Ctrl+2 resized the client
from 720 × 440 to 640 × 360. Composition then selected a row in the playlist.
The original file and position stayed paused throughout and the app exited
normally. A second run of the same build verified playlist composition in
both the sidebar and Music Mode.

- Linux application SHA-256 `4c5ac152f5dff9dbfa667bcf590b70a7eeeb9782506b7cac8310dbeba3852b55`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Subtitle focus capture SHA-256 `83a5e82c770ab8c747ded9d875b098f7faa1fb6e214e113845ec559a568d2642`
- Playlist focus capture SHA-256 `a654ff834cfd84b15190c0920f3706bf424e9d778bcc16f93e77b8fd4afcbec8`

### Quick Settings Edit on Wayland (2026-12-02)

The locked Linux build at `a4a414c6` passed a native replay on an isolated
1280 × 800 Wayland desktop. The replay opened the Video tab, clicked the
custom playback speed field and used a persistent virtual keyboard for
Control+A and the draft `1.5`. It invoked Select All, Cut and Paste through
the player Edit menu. Cut cleared the draft and Paste restored it. Escape
dismissed the menu and restored field focus and the intact draft. The same
player stayed paused at 0.0 seconds and 1× until Return applied 1.5×. The
final player client measured 720 × 440, and the exact process exited normally.
The application and engine match the hashes in the timeline hover record.

- Open Edit menu capture SHA-256 `a5b37d6bcb8021eb61b83e7574e31ed049caf1b3de41f21754d46db494630722`
- Returned draft capture SHA-256 `2893b6a58849aaed13d580ba493a6ef15782ac0da85c1a7cebc70aadd69d5f6e`

The same build also replayed Layout, Audio, Video and Subtitles on the same
paused REF-20 fixture used for the rail comparison. Each page exposed its
expected accessible control. Across all four 2940 × 1898 captures, the first
abrupt edge was one physical pixel right of the pinned reference. On REF-24,
the video at (1800, 700) converts from Display P3 (101, 196, 102) to sRGB
approximately (53, 199, 89). Wayland sampled (52, 199, 89) in the same spot.
The pane at (2925, 700) retained approximately 31% of the adjacent linear
luminance on Wayland and 52% in IINA. The process exited normally.
[Reference color spaces](visual-reference-audit.md#reference-defects-and-privacy)

- Layout capture SHA-256 `662715f4c385a4371a7402fdc7aa74c38790d8cd0ce23612650a8ee8196d764e`
- Audio capture SHA-256 `2fd30c6a4fdcb6041cf5562bed10daf0c0c110a2742e41cfc58f0fbfa1e941a1`
- Video capture SHA-256 `ffa02237f28deffdb6e4b6bb6ef22ecc9889019769868538e63f3c19374d3cfe`
- Subtitles capture SHA-256 `ae68cc0f7a6414712aa1e74540e2425cbc8eae1c937a7bc3dbc7091df07553d7`

The Linux build at `ac8c636b` ran the accessibility suite from separate
leading and trailing sidebar profiles. At 285 × 180 logical points, the
selected Video aspect preset stayed visible and retained arrow focus on both
sides. Both runs also reopened a restored History row and selected Unicode
titles in the sidebar and Music Mode. The relevant file and playhead stayed
paused, and each process exited normally.

- Leading full-desktop capture SHA-256 `e998c44c30902288d2c3da74fe76ab6546ca23fff9242de09411f2dd2169e533`
- Trailing full-desktop capture SHA-256 `89e3e6a2d9a5d6485e9dd534eb6aee0097a682ba6b0547a60e1719f9e1c218d7`

### Wayland Layout relocation (2026-12-02)

The locked Linux x64 app at `2bd5ad8e` played the paused fixture on an
isolated Wayland desktop. The replay waited for the Layout tab's position
to settle before clicking it, then scrolled the placement control into view.
It switched to the leading side and shrank the client from 720 × 650 to
720 × 320 logical points. Right Arrow moved Layout to the trailing side.
Left Arrow moved it back. Both captures show the placement control visible
with its focus border. Playback stayed paused at the same position, and the
exact test app exited normally.

The viewport reflow change at `3664c27a` passed strict Windows Clippy,
135 widget tests and six rendered comparisons. The Layout regression shrinks
the viewport after fullscreen on both sides and checks that the same control
stays visible and responds to the arrow keys.

The isolated Sway replay of the locked Linux x64 build at `3664c27a` repeated
the short-window sequence. It entered fullscreen with the focused placement
control visible on the leading side and used Right Arrow to move it to the
trailing side. Escape restored the 720 × 320 client, and both arrow keys
continued to move the visible control between sides. The same video stayed
paused at its original position, and the exact process exited normally.

- Linux application SHA-256 `07330db2e40fbc9da9dc41b196f79383ba48f407d08730a30ec7fdfde8f9b5a5`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland leading capture SHA-256 `1b9bb12e0983e5e43966d5569c1496e66653cda4ac2d9c105ba3e86c338aed02`
- Wayland trailing capture SHA-256 `cb8c949dd09bb605954020197ac63c91a1745ad923aa9e5e1dedfd36c023fbad`
- Linux fullscreen reflow application SHA-256 `af06d1782c801dd196850349a6abff71d91aef4d84a1c5ccd957ff1506351587`
- Wayland fullscreen trailing capture SHA-256 `11cf7b7284776ea073d2815f1bdfb3b93d6372ffac03db6c1b87a75bb0f390e3`
- Wayland windowed restoration capture SHA-256 `cb8c949dd09bb605954020197ac63c91a1745ad923aa9e5e1dedfd36c023fbad`

### Floating controller reference replay on Wayland (2026-12-01)

The isolated Wayland player opened the REF-20 test GIF on a 2940 × 1898 Wayland output
at 2× and displayed its final green frame, paused at 9.75 seconds. The
floating controller and both `00:10` clocks were visible. A preliminary
black capture was discarded. [Pinned reference state](visual-reference-audit.md#capture-map)

At the center of the controller body, the threshold scan measured a
horizontal span of 1010–1930 pixels in the reference and 1010–1928 on
Wayland. Its vertical span at x=1150 was 1554–1716 and 1560–1714. A single
flat-frame sample gave about 73% of the adjacent video's linear-sRGB
luminance in the reference and 22% on Wayland. The video color also differed
between display pipelines. The Linux client menu occupied 40 points at the
top of the fullscreen viewport. The REF-20 image shows the video area
without an application menu there. Material, menu presentation and glyph
rendering remain open.

Separate Video, Audio and Subtitles captures kept the same frame and output
size. A horizontal scan at y=500 found each pane's leading edge at x=2220 on
Wayland and x=2208 in its reference, about six logical points apart. The
Layout click retained the Video pane. The pane checks used the floating
controller's Quick Settings button and the process exited normally.

### Fullscreen application menu and Quick Settings on Wayland (2026-12-01)

The locked Linux x64 build at `ed698d9d` opened the same REF-20 test GIF in
an isolated native Wayland session at 2940 × 1898 and 2× scale. The full-screen
capture kept the green frame paused at 9.75 seconds with both clocks reading
`00:10`. The menu was hidden in the idle state. Moving to the top edge revealed
the 40-point menu, and moving down into the Playback caption kept it visible.
Clicking Playback exposed the A-B Loop entry. Escape and pointer departure hid
the bar. F10 opened the keyboard menu from the hidden state and Escape closed
it. The green frame began at pixel row 122 both before and after the reveal.

The floating controller opened Quick Settings. Accessibility activation selected
each of Layout, Video, Audio and Subtitles. Each capture confirmed a control
specific to the selected page and showed the same paused green frame. The
first abrupt green-channel drop at y=500 occurred at x=2220 on all four Riina
panes and x=2219 in the paired references. The reference has a soft edge leading
into that drop. The material, text, glyphs and focus details still differ. The
isolated test process exited normally.

A second measurement of these captures compared each panel with the exposed
video in the same image. The floating controller retained 71% of the adjacent
video's linear-sRGB luminance in IINA and 22% on Wayland. The Audio, Video and
Subtitles panes retained 52% in IINA and 31% on Wayland. The controller sample
covered x=1145–1219 and y=1575–1592. Each sidebar sample covered x=2227–2236
and y=360–579. The video itself was RGB (101, 196, 102) in IINA and
(52, 199, 89) on Wayland. These measurements establish one flat green target.

At `56dd92ce`, the Windows software renderer verified the updated sidebar
against that green target. The test exercised a blurred video sample, the
fallback without a sample, and the opaque appearance setting. The grouped
Windows check passed strict Clippy, 896 app library tests, 136 widget tests
and seven rendered tests.

The locked `56dd92ce` Linux build repeated the fullscreen check on Wayland.
The Audio, Video and Subtitles samples retained 52.3% of the adjacent video's
linear luminance in Riina and 52.1% in IINA after accounting for the two color
spaces. Menu reveal, pane selection and normal app exit passed. Bright, dark
and detailed footage still need separate comparisons, along with text, icons,
focus and materials on each host platform.

- Linux application SHA-256 `20445e708e67d234ceee2c23a85b18e5ced6144d39eca28a27041c5c381c1234`
- Wayland Video capture SHA-256 `4cad8f97a5e0eb58ba6ca625550c1fa0140f733fce762a518e3c01c2cbd483b8`

A rail cross-section at x=1306 found eight pixels of track centered at
y=1671 in REF-20 and four centered at y=1657 in the same Wayland capture.
The reference rail and thumb line up with the clocks. The Wayland rail and
thumb sit above them. The thumb itself is 30 pixels high in both captures.
Both clocks round to `00:10`, which provides no evidence that the underlying
positions match closely enough to compare horizontal thumb placement.

The paired Layout capture (REF-21) has a 52-pixel black strip above the sidebar.
The Wayland sidebar starts at the top of the output. At x=2370, the first card
border begins 114 pixels below the reference sidebar's top and 112 below the
Wayland sidebar's top. At x=2610, the tab capsule spans approximately 72 pixels
in the reference and 68 on Wayland, with its midpoint six pixels lower on
Wayland relative to the sidebar. Compare the next layout capture from the
visible sidebar origin and record fullscreen insets separately. The capture
pair still differs in material, tab shape, symbols and typography.

- Linux application SHA-256 `d5f9ac6f7af9dea403c8fe8d78bb8756edea94a0d368a7243617862753102418`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland Layout capture SHA-256 `40b40fadd66c0b34212657762c19dd30efe448974e83614be3dbcb2ed088e195`

### Compact playback controls and idle feedback 2026-11-25

An isolated Linux Slint check at `e80cbf87` exercised a Russian audio-delay
caption at a 285-point client width. It measured a 35-point caption in the
short floating layout and a 105-point wrapped caption in the two docked
layouts. The progress track cleared the controller in all three positions.

The compact controller keeps its title and timeline when the main controller's
idle timer runs. Its transport appears when the pointer is over artwork or the
controls, and keyboard focus can reveal the corresponding actions. Wheel input
on the control strip and catalog stays in those surfaces. On Linux the compact
menu button and F10 open the player menu without reserving a separate strip.

The supplied REF-22 resting frame is 600 × 518 pixels. The timeline center is
about 73 points below the artwork at the inferred 2× scale. The Windows software
rendering comparisons cover resting, transport and Chapters in light and dark
themes. The 80 grouped widget tests include idle timeline placement, first-click
transport and wheel routing. The application tests exercise the compact menu
with F10 and pointer activation.

The full Windows gate passed formatting, strict Clippy, 1,078 Rust tests,
79 Python tests and four browser-extension tests. The workspace gate left 78
Rust tests ignored, including the native integration suite. All 65 native
tests passed separately with the pinned null-output libmpv.

The locked Windows workspace build opened the REF-22 GIF on a private Windows
11 desktop. It decoded 960 × 540 video, settled at a 300 × 259-point client and
kept the playlist closed. The first pointer click after 3.5 seconds at idle
resumed playback. A second click paused it, and the exact test process exited
normally. The desktop capture returned an invalid handle, leaving Windows
compositor pixels unverified for this run.

The locked Linux x64 build preserved paused playback through the X11 resize,
catalog and Music Mode handoffs. The original 850 × 580 client returned after
the second exit from Music Mode, and the exact X11 process exited normally.

In a private 1280 × 800 Sway session, the 300 × 410 compact client kept its
title and clocks visible with the catalog open. Native pointer events revealed
transport over the control strip and restored the title over the catalog.
Both the ellipsis and F10 opened the player menu, and Escape closed it. The
main client returned to 850 × 580 with the same paused media. The exact
Wayland process exited normally.

Strict Apple Silicon cross-Clippy passed for the application and test targets.
Native macOS playback and window behavior remain open.

- Windows application SHA-256 `c3913742a36c3ac0b3781079c36d8b6dbe59dcc293f4012dfa728c9e0164150a`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `dcd99112d356f0eed9d994456a860d9c97deb2bcfaa44bc8a61c8364b5276d3d`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### REF-22 Music Mode with matching clock labels

Run the [isolated Wayland Music Mode check](port-development.md#isolated-wayland-playback-check)
with the supplied `sample-test-pattern.gif`. It runs for 10 seconds across 40
frames. The reference image shows its sixth frame and both clocks read `00:01`.
The runner keeps the first six frames and their original 25-centisecond delays,
appends the GIF trailer and retains the original filename in a temporary
folder. It pauses the 1.5-second clip at 1.25 seconds in dark Music Mode with
artwork visible, the catalog closed and the pointer outside the client.

The 2× Sway replay produced a 600 × 518 pixel crop of a 300 × 259 point client.
The title and both `00:01` labels were visible. Accessibility exposed the same
labels. The timeline center differed by less than one point at the reference's
inferred 2× scale. The visible title spans 342 pixels in Riina and 306 in IINA.
The elapsed label spans 60 and 47 pixels respectively. Both thumbs are 30 pixels
high. The derived seek positioned Riina's thumb 70 pixels left of the reference
because libmpv reports the start of the final GIF frame. Insets, strip material
and corner shape still differ. The exact Riina process exited normally.

- Linux application SHA-256 `3ae493ada75a39ccda1b18cf7af171406603be0a4101473241003ef35c3c13a8`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Derived GIF SHA-256 `88e95168170c9bb05eed8fabd7ce38984162a5d3e7b2f1f9584d1ef1a012a9c7`
- Compact client capture SHA-256 `c2bf144069e02d0941a0a7275f0bc49497ddf2a6121d63e3d784e7ba93c54739`

### Artwork-hidden Music Mode (2026-12-02)

The focused Windows source gate for `3277c060` passed strict Clippy and 973
tests, with 13 ignored. The widget checks cover a compact timeline with both
the chapter and time visible above the seek control and a scaled thumbnail
inside the client. The software-rendered light and dark volume states matched
their 300 × 72 baselines. IINA's pinned minimum window height is 72 points.
The supplied artwork-visible capture has separate geometry and materials
that still need a matched native comparison.

The private Windows desktop run reached a 300 × 72 logical client at 300% DPI.
Opening the playlist increased the height to 372 points. Showing artwork then
increased it to 559 points. Closing the playlist and hiding artwork returned
through 259 and 72 points. The expanded volume slider stayed above the timeline
and responded to the wheel. The original fixture stayed paused across those
transitions. After playback started, toggling artwork preserved the clip and
play state. The exact test process exited normally.

The locked Linux build repeated the 300 × 72, 372, 559, 259 and 72-point
states on an isolated X11 desktop. Keyboard and pointer input drove the
transitions. The original clip stayed paused and the exact process exited
normally. The artwork-visible window grew downward on this build, which
provided a baseline for the subsequent window placement change.

The same Linux binary passed the compact size sequence on native Wayland.
AT-SPI confirmed that the expanded volume slider stayed above the timeline,
and the wheel changed volume from 53 to 59. Playlist and artwork changes kept
the original clip paused. After playback started, artwork changes preserved
the clip and play state. The exact process closed normally. An initial run
lost player focus before entering Music Mode. The passing run explicitly
focused the player before sending the shortcut and reused the same binary.

- Windows application SHA-256 `915c6e6927a85f2b251936276180f3bab72fcaddae04e67856351faa06c9c396`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `41c621c58f49a9f3ea1708c379af4e30626dd0a7c303729f0bce38a5c3e887d7`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Music Mode catalog in a constrained client (2026-12-02)

A private Windows run at 300% DPI reproduced the lost controls. A native
bottom-edge resize opened the catalog in a 300 × 637.7 logical client.
Showing artwork then applied the 589.7-point work-area limit. The older layout
put the seek control and Hide Playlist outside the visible client.

The catalog layout follow-up repeated the same native sequence. UI Automation
reported both controls fully inside the constrained client, and libmpv
reported a 900 × 506 target for the artwork. Hiding the catalog restored the
300 × 259 artwork client. Hiding artwork restored the 300 × 72 strip. The
original clip stayed paused and the exact process closed normally.
The focused Windows source gate passed strict Clippy and 974 Rust tests,
with 13 ignored. The normal Music Mode screenshot fixtures specify the
artwork height so the existing light and dark baselines compare the same
states. The constrained widget case checks the available catalog space and
the retained preferred height with artwork visible and hidden.

On isolated X11 and Wayland outputs 500 points tall, the window-placement
build requested and retained a 559-point client after opening artwork and the
catalog. X11 placed the top at zero and the remaining 59 points extended below
the output. Wayland also retained the taller window after its configure events
settled. Both baseline runs closed normally.

The updated Linux application capped both clients at 300 × 500. Hiding artwork
restored the 300 × 372 client, and showing it again returned to 300 × 500. A
separate desktop resize below the catalog minimum hid the catalog and settled
at 300 × 259. The standard-height X11 and Wayland runs retained the earlier
Music Mode dimensions and live aspect-ratio behavior. All four exact test
processes closed normally.

- Windows application SHA-256 `bab2a53a1a3d68f6a0dc4f76a5c0f36b383f6025b1bd9f7b17fdf912845c9eb0`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux window-placement baseline SHA-256 `fb29463859f88173ce09e2c9c360c02df6f6b74e550772ba85b91ebe1073c830`
- Linux constrained-client application SHA-256 `794129d0bc742839e818147a085ccce398887159974d748205256aed54e04010`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

The constrained-client changes passed strict Clippy for the Apple Silicon
application and its test targets. The AppKit limit uses the screen's visible
frame. Native placement with the Dock and menu bar still needs a macOS run.

### Wayland playback menu state after activation (2026-12-02)

An isolated Wayland player at `c29eaabc` applied 4:3 and restored the fixture's
960 × 540 display geometry with Default. The native aspect override changed
from the engine's initial sentinel of −2 to the explicit Default value of −1.
The 90° and 0° choices changed the native rotation. Cancelling the decoder
prompt kept automatic hardware decoding and the original filter chain.
Accepting the prompt selected software decoding and added the mirror. Both
axes could be active together. After removing the mirror, the engine retained
only the vertical flip, while the reopened menu still displayed both checks.

The menu adapter now presents checkboxes whose values remain bound to observed
playback and window state. The action callback requests an edit. The confirmed
state supplies subsequent checks. A headless regression covers activation
while the state is unchanged, confirmation of each axis, and removal of the
mirror while the vertical flip stays active. The grouped Windows gate at
`bad1e01a` passed strict Clippy, 869 app library tests, 131 widget tests and six
software-rendered visual tests. Thirteen app library tests were ignored. The
same gate covered background window dragging, playback click ownership and
edge-to-edge sidebar dismissal.

The locked Linux build of `bad1e01a` passed the Video menu actions on a private
1280 × 800 Wayland desktop. Cancelling the decoder prompt left Mirror unchecked.
Accepting it switched to software decoding and added the mirror. Both axes could
be active at once. Each check cleared independently when its filter was removed.
Named crop and custom crop both applied and cleared. Cancelling the custom
editor kept the filter chain unchanged. The replay confirmed 4:3 and Default,
90° and 0°, and the same paused media at 9.75 seconds throughout. The original
filters and visible green frame were restored and the test player exited.

The earlier build also displayed the Open Recent submenu at 2× scale over a
paused GIF. The accessibility tree showed the current clip, `Session #2%20`,
another standalone clip and Clear Menu. The test stopped at a frame-sampling
assertion before reopening the folder or exercising Edit. The capture showed
both File panels. The sampler now scales only the compositor window origin
because the accessibility bounds already use physical pixels.

Both captures use a 2940 × 1912 desktop and show the green test pattern. The
Wayland File panel spans about 660 physical pixels, with a 392-pixel recent
submenu. REF-27 measures about 522 and 392 pixels, respectively. Linux exposes
the alternative open commands directly and includes Open Folder. The reference
shows the primary open commands, the Finder action and recent-document icons.
The different layouts and material colors remain visible.

The replay captured File and Open Recent, then captured all seven Edit commands
disabled while playback had focus. Open Recent reopened `Session #2%20` in the
original player with `Clip 2.gif` before `Clip 10.gif`. Clear Menu preserved
Playback History and the paused playhead. After focusing the playlist, Edit Cut
removed the second clip, Paste inserted it before the surviving entry, and
Select All selected both. The first clip stayed paused in the same window.
[File and Edit capture measurements](../tests/visual/wayland-file-edit-menu-2026-12-02.json)

The same build held the opened Rotation submenu through changes from the desktop
settings portal. Light and dark translucent menu samples were RGB `(189, 233,
202)` and `(44, 84, 58)` over the same green frame. Higher contrast switched the
surface to opaque in both themes. Turning it off restored translucency, and the
highlighted row kept white text. The 2× captures still show platform material
differences from the pinned AppKit menu.

Native pointer events verified that two separated clicks within the double-click
interval toggled pause twice. At one position, a double-click entered fullscreen
without sending either pause command. Both gestures completed within 290 ms.
Dragging the video background moved the 720 × 440 window from `(280, 180)` to
`(368, 234)` without changing the paused playhead. A separate click resumed
playback. Clicking the video dismissed edge-to-edge Quick Settings while keeping
playback paused. With docked Quick Settings, the same click left the panel open
and resumed playback. These tests closed their exact player processes normally.
The controller re-entry check hid the controller on an ordinary click, then
timed out while waiting for the controller to become visible again.
Full-desktop captures at 1280 × 800 confirmed that ordinary motion and leaving
and re-entering the same player both left the controller hidden. The profile's
idle timeout was ten seconds. A Wayland protocol trace recorded motion, leave,
and enter on the player's own surface after the hide, with no controller redraw.
Slint 1.19.1 calls the video area's `moved` callback only while it holds a press.

- Previous Wayland application SHA-256 `8f59bdc00c6bc2b0b624db79cf37a471fd4127647a12f7b5562e1285c5382f1c`
- Retested Wayland application SHA-256 `ef788de09c699d46ca346ba8575ec5e765b605b2018071d4d2760a0fc5c59a9b`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland File and Open Recent capture SHA-256 `2f9a2a7cc0ac51a502f41a8acf7e3e6347368381d1bce32e592b6a3b7fad286c`

### Custom input profiles

The Windows app and UI gate passed at `9af0c220` with 900 app tests,
136 widget tests and seven rendered checks. The profile-switch test exercises
removing the default playback shortcuts, using the custom ones, keeping Jump to
available and switching back to the default profile.

On the full Linux x64 build at `9af0c220`, isolated Wayland input left playback
and fullscreen unchanged on F, Space and Right Arrow with a custom profile.
K played and paused the fixture, and Ctrl+J opened Jump to. The player closed
normally. With the default profile, the Playback menu and Ctrl+S each sent a
JPEG XL screenshot to a separate clipboard client without moving the playhead.
A combined run timed out waiting for the screenshot player to exit. The
standalone retry confirmed normal shutdown, the libmpv worker joining and
temporary-file cleanup.

- Linux application SHA-256 `5f4da19bedf3bdae3ca816439088884df5f416a0a7da8bd23d14dee6c69ff661`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

The Apple Silicon source gate passed strict Clippy including the Control and
Command mapping used by the profile recorder and AppKit menus. The app and
launcher linked for arm64 with a macOS 13 minimum. Native macOS keyboard
interaction remains open.

- Apple Silicon application SHA-256 `872616a1301b1bbf7d6124b1639f7ab5eac08dc570ed138f97918415f1b22464`
- Apple Silicon launcher SHA-256 `54100faffa8ccccd951b5faeaed60a329cc179abe5ec6e22fb3e0564b95fc20c`

### Playback menu shortcut captions on Wayland (2026-12-02)

A private Wayland run displayed Playback over the pinned reference GIF's
paused green frame. Startup resized the client after the first capture, so the
menu was clipped and the Playlist submenu could not be compared with REF-29.
The visible menu showed `Control+Shift?+]` for Speed Up and box glyphs for
the arrow shortcuts. AT-SPI also reported the optional modifiers and the
unmapped arrow codes. The full desktop was 2940 × 1912 at scale 2.

A second capture waited for the green frame before setting the client to
1468 × 882 logical pixels. It displayed both menu panels and the checkmark
beside `sample-test-pattern.gif`. At 2×, both Wayland panels were 720 pixels
wide. The reference panels span about 486 and 376 pixels respectively at its
inferred 2× scale. Each ordinary menu row is about 48 pixels high in both
captures. The harness waited for a button role, while the checked row was
exposed as a toggle button. The capture supplies the geometry comparison.

REF-29 and the pinned menu definition place a separate rule between Previous
Media and Show Chapters Panel. The portable and native Windows definitions
both previously omitted that rule.

The caption changes preserve the shortcut values used for dispatch. A
widget regression verifies the displayed Space label, arrow glyphs, Ctrl+J,
punctuation and an explicit Shift plus function-key chord. It also checks the
new divider in the generated Playback menu. Strict Windows Clippy, 130
widget tests and all four visual tests passed. A native Wayland retest of the
updated captions and panel geometry remains open.

On a private Windows desktop, the loaded player's native Playback menu
reported a separator between Previous Media and Show Chapters Panel. The
same refreshed menu opened Jump To. Escape closed the prompt at the
unchanged paused position, and the exact application process exited normally.

- Windows application SHA-256 `773c46cdfad9937608f93df5313b6b1813e569ed45a4de5682a358ae4af91863`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `e61976042d24cdff8d98cde740d74ed3ef1205fde887fa1faea762c177d99178`
- Wayland diagnostic desktop PPM SHA-256 `f83f05dcf0f27206bf7d584ccdea8c69f6eb4e45caffbc6f76307a55cd593f63`
- Settled Wayland menu desktop PPM SHA-256 `3d0ed9e50f3fa998988ed804f9f4a9f069c62420fee3bddf607f383928a68cdb`

### Video menu reference widths (2026-12-02)

REF-30 through REF-34 show the same paused green GIF in a 2940 × 1912
desktop capture. Horizontal samples through the selected Video submenu
rows put the approximate submenu widths at 480 pixels for Video Track,
180 for Aspect Ratio, 210 for Crop, 150 for Rotation and 290 for Flip.
The submenu boundary follows the end of the blue selection in the parent
menu. These measurements include the translucent surface edges. At the
inferred 2× scale, the smallest submenu spans about 75 logical pixels.

The earlier Wayland application replayed all five menus on a private Sway
desktop at scale 2. Each capture used the same GIF at 9.75 seconds, a
1468 × 882 logical player and a 2940 × 1912 desktop. Both visible panels
were 720 pixels wide in every case. The AT-SPI menu lists measured 704
pixels inside the outer padding. The Rotation capture shows 0° checked,
four rotation choices and the selected parent row. The captures also
show an opaque menu surface and a neutral selection over the green frame.
AT-SPI returned the visible item order, the RGB probes confirmed the
fixture remained displayed, and the player exited normally after the last
menu closed.

REF-30 labels the checked video track `#1 No Title (gif, 960×540, 4fps)`.
The paired Wayland menu exposes `No Title (gif, 960×540, 4fps)`. The pinned
menu definition places the track ID and any known localized language ahead
of its description. Riina uses that format for the controller's subtitle
menu. Its application menus currently use the Quick Settings row captions.

- Baseline Linux application SHA-256 `e61976042d24cdff8d98cde740d74ed3ef1205fde887fa1faea762c177d99178`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Video Track PPM SHA-256 `e1e67d7eae845463d6a20a1c638d7781d4f9ee0c95433c0dec0392d3b5977229`
- Aspect Ratio PPM SHA-256 `8f3613374d8fda51983e97608e9099cf3db478b0a9d2cad87fe8faaad034e599`
- Crop PPM SHA-256 `a57a6b35529b33ec80c38e38c4518babb9f4b524b1cb42f0f8b6c7b6e907e877`
- Rotation PPM SHA-256 `daa3d52dc631b357f4529b56fd83ba6149b8aa0eb4bd3068fea10fdd6d424f5c`
- Flip PPM SHA-256 `048b500d6489effadd8c54d2764e90916300041d9923196e585867921870dd57`

### Audio equalizer profile menu 2026-10-14

Core/native coverage checks gains and the dedicated filter. Profile identity
separates user names from built-in presets and migrates older saved selections.
macOS native prompts, localized labels and matched rendering remain open.

### Localized delay entry 2026-10-12

ICU tests cover localized decimal/grouping symbols, malformed grouping and
Arabic digits/bidi round trips. Values preserve entered precision while display
uses three significant digits. Runtime locale changes and matched field geometry
remain unverified.

## Settings, accessibility and plugins

### Wayland menu caption contrast and filtered History action (2026-12-02)

The locked Linux x64 candidate used the native palette for the wide player
menu. On 1280 × 800 desktop captures of the same 720 × 440 paused player,
the first caption measured 17.04:1 in dark mode and 16.84:1 in light mode.
The earlier light capture measured 1.10:1. The controller and Video Quick
Settings still switched between solid and translucent fills while the same
frame stayed paused. Both test players closed normally.
The reusable contrast check waited for a resized buffer with visible captions
before sampling. Both themes passed that check, and the same application
passed the regular visible playback, fullscreen and shutdown run.

The same candidate repeated the Turkish search sequence and exposed one
AT-SPI action on the filtered local row. Invoking it selected the row, and
Return opened the expected clip in the same paused player. The archive stayed
identical and both the History window and the player closed normally.
The reusable accessibility smoke separately selected all four Quick Settings
pages, collapsed and expanded the History outline, and opened a restored row
through AT-SPI selection and Return. It also checked the paused playhead,
archive and normal shutdown.

The focused Windows source gate passed strict Clippy, 120 player and Settings
widget tests, four software-rendered visual tests and 84 script tests, with
two script tests skipped. A separate Windows pass ran all 20 Playback History
tests, including accessible selection and pointer input on virtualized rows.

- Linux application SHA-256 `aac27ad3df9da6505fb976bb9b1836b62ba78e0927dcb23790bb2cbfe57f50d3`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Confirmation-sheet accessibility and localized Playback History (2026-12-02)

The grouped Windows gate passed strict Clippy, 861 app library tests, 126
widget tests and four software-rendered visual tests. Thirteen app library
tests were ignored. The Default Application sheet matched its existing pixel
baseline after the covered actions were disabled for input.

The Settings regression attempted to switch to General, edit Settings search
and open another Utilities action while a sheet was open. The active sheet
kept ownership and returned keyboard focus to the opening action. In
Playback History, the regression checked covered grouping, collapse and
column-resize actions, then confirmed that the covered controls work again
after cancellation. A separate widget check verified English, Russian and
Arabic confirmation wording, including plurals and an unaltered mixed-script
filename in both platform trash prompts.

On a private Windows desktop, UI Automation reported the covered General,
search and Clear Playback History controls as disabled. It also reported the
covered History grouping, search and Progress column controls as disabled.
Cancelling the confirmations preserved the two seeded records. Confirming Remove
from History removed only the selected record, with its media file and the
paused playhead unchanged. The exact test process exited normally.

- Windows application SHA-256 `cb4a57c656587086f8863bf2338ebdb31b29a0c187cf1f8a0f944d518ed983e4`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

In an isolated Wayland session, the Default Application sheet blocked a
pointer click on General Settings. AT-SPI also delivered a default action to
the covered navigation item while the sheet was open. Utilities stayed
selected. Keyboard confirmation registered only Video in the temporary
profile. A separate Russian Playback History run confirmed that covered
controls were disabled, Escape preserved both seeded records, and Tab and
Return removed only the selected record. Both test processes exited normally.

- Linux application SHA-256 `7908d20cfb1bb43f89e5885de6ea78a96c5e488f995445f5df724c50ac46e218`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Utilities layout baseline (2026-12-02)

The Wayland confirmation run also captured the light Utilities page before
opening the sheet. The 600 × 500 client at scale 1 was cropped from a
1280 × 800 desktop capture. REF-19 shows the corresponding page in a
1200 × 1000 client. The reference capture has no recorded scale, so the
comparison normalizes by client width.

The navigation/content divider sits one third of the way across both clients.
At a normalized width of 600 pixels, the candidate cards start at x=220 and
the reference cards at about x=212. The reference aligns the Restore and
described Cache row icons and actions with their titles. The candidate
centers them vertically across each row. The reference Cache dividers start
at the title column. The candidate rules span the card.

- REF-19 SHA-256 `7b659eee584cef14dd38146b5e7026aabb3dafdb934b16f7b3c9477ef919b16e`
- Wayland Utilities crop SHA-256 `bd6ae7b29826fff0940665a603a2083841613bbc131b405f72e05d01fd3f80d2`

The software-rendered Windows retest placed the cards at x=212. The Cache
dividers start at the title column at y=377 and y=451. The five action
backgrounds occupy rows 90–113, 177–200, 298–321, 386–409 and 460–483 in
the 750 × 670 frame. Those vertical spans agree with the width-normalized
reference to within one pixel. Only the Utilities and Default Application
sheet baselines changed. All four visual tests passed against the inspected
baselines. Native matched captures, typography and materials remain open.

On a private Windows desktop, pointer clicks on the updated buttons opened
Default Application, Clear Playback History and Restore Suppressed Alerts.
The first two sheets were cancelled. Restore Alerts ran and acknowledged
completion. UI Automation reported the covered Settings controls disabled,
the seeded history archive kept its original bytes, and the exact process
exited normally.

A follow-up on the same binary also passed the separate History window
checks. The earlier probe treated a zero window handle as ready. The retest
waited for the actual History window, confirmed the covered grouping, search
and Progress controls were disabled, and cancelled without changing the
archive. Confirming Remove then removed only the selected entry while its
media file and the paused playhead stayed intact. The exact process closed
normally.

- Windows application SHA-256 `4918ffdf152cb7f0224ad93a48e97c4399279604aa6c7cdb684c644fddf78254`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The later Wayland capture checks the corrected light Utilities layout in a
600 × 500 client. The REF-19 window starts at (112, 76) in its source image
and measures 1200 × 1000 pixels. Sampling both clients at width 600 puts
the card edges at x=212. The candidate Cache rules run from x=248 to x=587
at y=377 and y=451, leaving the icon column clear. Both captures put the
five action backgrounds at rows 90–113, 177–200, 298–321, 386–409 and 460–483.
The Wayland navigation starts closer to the top of the client and shows a
neutral selection, while the reference shows the toolbar inset and a blue
selection. Typography, platform materials and other display scales remain open.

- Wayland application SHA-256 `f62bfb0da3bf266aa6eef9f95679a4a4bbe4076b8f05e147a382115d2a4c544d`
- Wayland full desktop PPM SHA-256 `7e0d7d8c50484e834a7c60ae08f95edef90bb1714e875553f103b537a26a778e`
- Wayland Utilities crop SHA-256 `5327bbd6e98874d892401cce7900dfa1025b59c929ba6812af5fc955974da1d9`

### Advanced Settings configuration directory (2026-12-01)

The Windows locked workspace build passed at `74bbc5634180`. On an isolated
Windows desktop at 300% scale, the path field, Choose button and switch stayed
on the same row. Escape restored the saved path. Opening Choose saved the long
draft first, and canceling the picker preserved it. The path could be saved while
the switch was off. Enabling it left the active paused engine unchanged. The next
player read `osd-duration=690` from the selected directory's `mpv.conf` and
remained paused. Both players closed normally.

- Windows application SHA-256 `29936e492c401764f049af4392272b3d358ccc9adab2170be490023a5f6dfd7c`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

In an isolated Linux X11 session, Settings found the config row through
search. The folder portal returned a path containing spaces, which was
saved with the activation switch still off and playback paused. This build
preceded the Windows-verified explicit commit before opening Choose.

- Linux application SHA-256 `87480899fe77bec9280f32e3ef86590e2419f2f4fa489818ec78cd877146957e`
- Linux libmpv SHA-256 `84813585bde6083eed5b6fd03934cf3537eca4852cabd4f37436a885a93b1cb`

The 750 × 670 Windows software frame was compared with REF-17 for placement
of the config row and Advanced help. All four Windows software visual tests
passed against the reviewed frame. Wider theme coverage, the complete
scrolled page and matched macOS rendering remain open.
[Advanced Settings frame](../tests/visual/headless/windows/settings-advanced.png)

### Contextual edit followed by Wayland composition (2026-12-02)

On the Linux build at `b23301fd`, WebKitGTK 2.54.3 received trusted
key input, preserved paused playback and accepted contextual replacement on
both sides of a caret. A transaction that deleted around a selected range and
started new preedit then timed out waiting for the trusted composition update.
The recorded browser event was the empty end of the preceding composition.
The isolated replay cleaned up the exact player on failure. The same replay
passed on the locked `a4a414c6` build once it selected the exact Wayland
window by process and confirmed the fixture through playback. WebKit received
a trusted composition update before commit. Committing replaced the selected
text and one character on either side, leaving `b 仮AXF` with caret and anchor
both at UTF-8 byte offset 7. A subsequent contextual replacement cleared
active preedit without exposing the interim text as surrounding context.

The same run passed trusted input in a rich-text field, Unicode composition
and cancellation, password context privacy, sidebar resize and retained form
state, and paused playback. The exact Riina process exited normally. The Linux
application and reused engine match the hashes in the timeline hover record.

### Native Windows plugin Settings

The opt-in test at `c3a318d5` ran on a private Windows desktop. It opened a
plugin form in the native WebView, checked its imported IINA preferences and
edited the form bindings. Switching to General saved the edited JSON and kept
the original plist intact. The test process exited normally and the input
desktop stayed in place. [Run the plugin Settings check](development.md#checks)

- Application test executable SHA-256 `6b99a3f416147baadcbe1d12a120c11843f36d8881cb4a4873bdc3e8d734a02b`

### Plugin sidebar manifest discovery 2026-10-14

At `00a6a284`, nine focused Windows plugin UI tests passed. The sidebar test
covered preferred placement, renaming a tab in place, keeping the selection
when an earlier tab is removed, and clearing it when the selected tab is
removed. Keyboard and pointer routing also passed in the same group.

Manifest tests cover bounded localized labels. Runtime tests cover scoped
documents, messages, visibility, late activation and lifecycle delivery. A Windows
smoke displayed a package-owned sidebar page. Isolated X11 runs checked late
load on both sides, a bidirectional message exchange, removal and reopening
without resizing. With a plugin text field focused, typing stayed in the field
and Ctrl+Q closed both players and their WebKit helpers. See also the separate
[native Wayland composition check](#contextual-edit-followed-by-wayland-composition-2026-12-02).

- X11 sidebar app at `a6c1062` SHA-256 `a9e8939d6a47e17fbf541d0959e6c57840cb9c734525b23ad322ed74c396863c`
- X11 keyboard app at `0dc5222` SHA-256 `f6ed04be4c8bec1404f21ff8695e84a1b24836a5165cf0249d8a16bbf8aa1997`

## Video output

### HDR display lifecycle review 2026-11-09

Windows native output passed paused HDR switching and restored the same
12 measured color patches through controller show, hide and reveal. The native
HDR path preserves its scRGB target while SDR keeps ICC processing. Headless
regressions cover redraw policy when a paused player moves to SDR, manual HDR
disable and failed native commands. Desktop captures establish composition and
contrast behavior. Physical highlight clipping and calibrated HDR remain open.

[Display state](../tests/visual/windows-hdr-display-review-2026-11-09.json) ?
[Overlay composition](../tests/visual/windows-hdr-overlay-review-2026-11-09.json) ?
[Contrast](../tests/visual/windows-hdr-contrast-review-2026-11-09.json) ?
[Paused playback comparison](../tests/visual/windows-hdr-vlc-comparison-2026-11-09.json)

### Linux tone-mapping default 2026-11-23

Direct libmpv calls isolated the failure to parsing `default` for the float
option. The affected Linux build accepted the numerical override and rejected
the reset both at startup and during playback. A local 0.41.0 rebuild added
the upstream float-option fix alongside the existing scaler-padding fix.
The rebuilt library accepted both reset paths, and all 57 native cases passed
with null audio output in 32.62 s. The checked revision was `e0a9cb6`.
This verifies option handling and playback state. Physical HDR is separate.
The tested libmpv SHA-256 was
`84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`.
[Upstream float-option fix](https://github.com/mpv-player/mpv/commit/ae119448b2c388f4fdee30e59bb1ab84f2cde428).
