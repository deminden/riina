# Verification

Results apply to the named revision, environment and test type. A unit test,
a native decode test and a desktop playback check establish different things.
Dates, platforms and exact scope are recorded per batch.

## Running checks

### Portable and workspace checks

```powershell
cargo fmt --all -- --check
python scripts/check-line-length.py
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --locked
python -m unittest discover -s scripts/tests -p 'test_*.py'
python scripts/check-parity.py
python scripts/check-fixtures.py
python scripts/check-assets.py
```

Use [the development wrapper](development.md#windows-setup) when the toolchain
is checkout-local. Run the asset check with `--staged` after staging asset changes
and before publishing. Launch long checks asynchronously, continue independent
work and record the revision covered. Do not start duplicate runs for status.

### Native playback

```powershell
$env:RIINA_TEST_MPV_LIBRARY = (Resolve-Path tools/mpv/libmpv-2.dll).Path
$env:RIINA_TEST_MPV_AUDIO_OUTPUT = 'null'
cargo test -p riina-mpv --test native --locked -- --ignored --test-threads=1
cargo test -p riina-mpv --lib --locked -- --ignored --test-threads=1
```

These tests exercise real decoding and commands. Null output does not prove
visible presentation, audible output, pass-through audio or HDR luminance.
See [port development](port-development.md) for other-platform library paths.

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
driver and its child processes. The usual JSON report and driver log remain
available for inspection.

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

The grouped Windows application suite exercises native OLE receivers in an
isolated test process. Use a Windows desktop session with pointer input for
the full gesture. [Callback evidence](#windows-playlist-drag-handoff-2026-12-02)

## Current results

- [Windows 0.5.1 package](#051-windows-release-2026-11-27) covers native playback,
  installer and portable packages, and exact source and engine identity.
- [Windows controller and timeline](#timeline-preview-with-an-unpressed-pointer-2026-12-02)
  covers widget interactions and software-rendered comparisons.
- [Windows Quick Settings and playlist callbacks](#windows-layout-and-playlist-callbacks-2026-12-02)
  covers the Layout position control and ordered OLE transfers.
- [Linux desktop playback](#wayland-smoke-check-and-file-open-preferences-2026-12-02)
  covers playback, fullscreen, file selection and shutdown on isolated Wayland.
  [Playlist transfer](#wayland-playlist-transfer-2026-12-02) and
  [text composition](#contextual-edit-followed-by-wayland-composition-2026-12-02)
  have their own native replays.
- [Apple Silicon app and launcher](#welcome-recent-file-checks-2026-12-02)
  covers linked binaries and the deployment minimum. Native bundle and playback
  checks remain open.

[Current status](status.md) collects the remaining acceptance work.


## HDR display lifecycle review 2026-11-09

The later [controls composition diagnosis](../tests/visual/windows-hdr-overlay-review-2026-11-09.json)
identified a second, independent cause of the remaining contrast difference.
On the same paused frame, showing the transparent controls HWND lifted captured
black from RGB 0 to 4 and reduced HDR white from 255 to 196. Full negative DWM
frame margins remove that client tint; the fix changes window composition without
changing mpv's curve, brightness or saturation. Earlier comparison captures below
include this tint and are retained as historical evidence, not final color acceptance.
The rebuilt binary produced identical values for all 12 color patches with the
controls shown, hidden and restored in both Windows HDR modes. The reported movie
was compared again against VLC near 600 seconds; paused off/on/off/on switching,
native fullscreen/controller reveal, restoration and normal shutdown passed.
Build, formatting, strict Clippy, 723 workspace tests, 54 explicit native tests
and 68 Python tests passed. The native suite used the pinned development DLL and
a null audio sink. Physical HDR calibration and identical VLC tone mapping are
not established by these desktop captures. Windows HDR was restored to off;
the pre-existing installed-player process was left untouched.

The [VLC comparison](../tests/visual/windows-hdr-vlc-comparison-2026-11-09.json)
subsequently tested the fixed binary against VLC 3.0.24 on the reported movie
and original HDR color patches with Windows HDR off and on. Riina also passed
off/on/off/on switching while paused: its reported target peak followed the
desktop from 80 to 1499 nits. Neutral grays and primary/secondary color identities
passed in both players; their tone mapping, brightness and saturation differ.
HDR desktop captures flatten bright patches, so physical highlight clipping and
calibrated accuracy cannot be inferred. Windows HDR was restored to off. Raw
movie/private-desktop images remain local.

The subsequent [HDR contrast review](../tests/visual/windows-hdr-contrast-review-2026-11-09.json)
checks the reported HDR10 movie at the same paused timestamp before and after
the fix. Native Windows HDR conversion now retains the linear scRGB target
instead of applying an automatic SDR ICC profile. The measured shadow region
dropped from 12.929 to 6.485 on the captured 8-bit RGB scale; full-desktop captures
were inspected locally. Those captures contain private desktop context and are
not published. Live PQ, HLG and SDR file transitions confirmed that ICC processing
is excluded for native HDR sources and restored for SDR video. These observations
establish the reported contrast improvement on this SDR desktop; calibrated HDR
output and other display profiles still need hardware acceptance.

HDR output now responds to the native display observer as well as source changes.
Previously the observer updated only UI capability: a paused video could retain
PQ output after Windows HDR was disabled or the window moved to an SDR display.
The shared HDR controller sends the existing mpv reset command on that transition,
retains a manual HDR-off choice across display changes, and renews the default
policy for the next file. UI state changes only after the command is accepted.

Three headless controller regressions cover paused HDR-to-SDR transitions,
restoring requested output, manual disable, SDR-source gating and send failures.
These tests simulate display observations; they do not certify physical HDR
presentation or establish the cause of the reported movie contrast difference.
The [review record](../tests/visual/windows-hdr-display-review-2026-11-09.json)
records checks and remaining runtime acceptance.

## Input and plugin preferences review 2026-10-23

The [input review record](../tests/visual/windows-input-review-2026-10-23.json)
identifies this local batch based on `fc17fed`. The 1616-line key binding module
now separates profile data/loading, event conversion, compiled bindings, typed
dispatch, menus and editing. Each editor operation reads a profile once. The
plugin preferences coordinator separates inventory, update/recovery and permission
review/storage. Existing callbacks and all 18 tests across both modules remain.

Slint sends encoded special-key scalars, while the dispatcher/recorder expected
printable names. The event boundary now maps arrows, navigation, function and
editing keys to portable mpv names and ignores modifier-only events. Keyboard
lookup reuses a compiled normalized index. Menu accelerators use the last mapping
for each key, retaining the first key's menu order as required by IINA v1.5.0;
shadowed entries cannot override a profile through the native menu. Malformed
modifier sequences no longer silently override unmodified keys.

Plugin grant saves now share one read/modify/write path under a stable file lock.
The lock coordinates independent player processes; installation, updates and
rollback preserve other plugins' entries. The old code's concurrent regression
retained only 12 of 72 updates. Existing permission denials remain denied on update,
and malformed persisted state is rejected without being overwritten.

Formatting, strict all-target Clippy and the locked workspace build passed.
The normal parallel workspace suite passed 709 tests with 57 default ignores;
four successful child-helper invocations are excluded. All nine new regressions
passed. All 52 native integration and two native library tests passed explicitly
with the pinned development DLL and null audio. Script tests passed 68 checks.
Traceability passed for 260 requirements, 69 visual identities, 15 evidence links
and 68 local image hashes. Staged asset provenance passed for 74 records.

All ten automated Windows state checks passed in 9432 ms, including encoded Enter
and Escape dispatch through the active profile into native fullscreen and back.
The run used the pinned development DLL, null audio and an isolated profile/fixture;
normal shutdown left no Riina process. No desktop images were captured. These are
callback/state checks: physical keyboard layouts/delivery, interactive profile/plugin
dialogs, visible pixel/HDR parity, shared-GL and macOS/Linux application acceptance
remain separate work. Grant
concurrency is stressed with six independent file handles in threads; the new grant
path was not separately exercised across processes.

## Preferences and feedback review 2026-10-22

The [preferences review record](../tests/visual/windows-preferences-review-2026-10-22.json)
records this local batch based on `e561502`, completed 2026-10-23. The former
1957-line screenshot
preferences module now handles only screenshot intent. Preferences window ownership,
key binding actions, live decoder changes, refresh and edit commit handling have
separate modules. Shared validation routing replaces 21 repeated error branches;
callback-owned saved values no longer use redundant shared reference counts.
All 23 existing preferences callback registrations are retained.

Music Mode's automatic switching, playlist and artwork choices now save immediately.
Their live setters run after successful persistence, so a failed write cannot change
playback policy or resize the Music Mode window. Two persistence regressions failed
against the old save behavior, including a failed-write retry. Queued speed and
pause feedback is now discarded when its category is disabled, preserving unrelated
messages. OSD observation rules and regression coverage have separate modules;
all 20 existing OSD tests are retained, with two queue regressions added.

The plugin file module also separates player snapshots/event diffs, strict encoding
and tests from file capabilities. Accepted identifiers differing beyond character
128 previously shared a private storage directory. A standalone harness compiled
from the original storage-name function demonstrates the collision. Conversion
now hashes the complete identifier instead of truncating/replacing characters;
uppercase and Windows filename aliases are handled too. Ordinary paths stay stable;
ambiguous legacy directories are not migrated. New tests check private file
isolation for accepted long identifiers and non-aliasing portable storage keys.

Formatting, strict all-target Clippy and the locked workspace build passed.
The normal parallel workspace suite passed 700 tests with 57 default ignores;
four successful child-helper invocations are excluded. All six new regressions
passed, along with 68 Python script tests. Traceability passed for 260 requirements,
69 visual identities, 15 evidence links and 68 local image hashes. Staged asset
provenance passed for 74 records. The native integration suite was not rerun:
native/core behavior is unchanged; the preceding batch records 54 native tests.

All eight automated Windows playback/window checks passed in 8109 ms with the
pinned development DLL, null audio and an isolated profile/fixture. Playback,
volume, menus, fullscreen, controls, automatic minimize/restore and clean shutdown
were checked; no Riina process remained. No desktop images were captured. These
checks do not establish visible pixel/compositor/HDR acceptance. The Preferences
editor regressions run headlessly; interactive pane/dialog acceptance remains open.
No shared-GL, macOS or Linux desktop check was run in this batch.

## Player controller review 2026-10-22

The [player-controller record](../tests/visual/windows-player-controller-review-2026-10-22.json)
identifies the exact source and executable based on local commit `af5c906`.
The player root falls from 4826 to 3061 lines. Input/focus, lifecycle/system media,
controller feedback, LiveText, media discovery and rendering now have separate
modules. Both presentation paths use one session constructor, retaining native
presentation/HDR timers, GL ownership and resource teardown order. All 19 existing
player-module tests and the source's 118 direct plus 14 macro callback registrations
are retained.

This batch corrects automatic restore/focus resume, including a restore before its
pause acknowledgement, and polls the framed Windows playback owner for minimization.
LiveText waits for fresh capture results, rejects recognition from earlier paused
positions/seeks and copies pixels only for new jobs. Native captures acknowledge
rejection, success and failure so serial capture can recover. Settings panels now
override stale hover without bypassing controller-hide guards. Subtitle scans use
request identities; older files/settings cannot replace newer completion state,
and disabling/re-enabling discovery starts a fresh scan.

Formatting, strict all-target Clippy and the locked workspace build passed.
The final workspace suite passed 694 tests with 57 default ignores, using two
threads; its normal parallel rerun also passed. Four successful child-helper runs
are excluded from the total. Thirteen regressions were added and existing discovery
and native capture tests expanded. The two resume regressions failed before the
policy fix. All 52 native integration and two native library tests passed explicitly
with the pinned development DLL and null audio; 68 script tests also passed.
Traceability passed for 260 requirements, 69 visual identities, 15 evidence links
and 68 local image hashes.

One earlier default-parallel application test process terminated in `ucrtbase.dll`
with `0xc0000409`. The final runs did not reproduce it; the cause is unestablished
and the failed run remains in the local evidence rather than being counted as passed.

The byte-identical rebuilt application passed eight automated Windows checks in
7879 ms, including minimizing the actual native owner, observing playback pause,
restoring it and observing resume. The isolated fixture/profile used null audio.
Normal shutdown left no Riina process. No desktop captures were taken; visual
parity, audible output and HDR are unverified by this batch. Native macOS lifecycle,
manual OCR interaction and a new shared-GL desktop run remain separate acceptance
work. This focused review does not establish an exhaustive repository audit.

## History and plugin quality review 2026-10-22

The [quality-review record](../tests/visual/windows-quality-review-2026-10-22.json)
identifies the exact source and executable based on local commit `8c713ac`.
This focused review fixes an inverted history/recent-media lock order, expired
plugin timers being postponed by queued events, per-row history saves during
selection removal, and external-file creation races. Plugin text reads now bound
the actual read as well as checking file size. History clear actions serialize
disk and memory changes and preserve plugin-refresh failures in their status.

History persistence and plugin snapshot conversion have separate modules. The
plugin host falls from 2350 to 1023 lines, retaining all 12 existing tests across
the extracted modules. The player and history-window callback registrations and
session resource order are unchanged. Seven new regressions cover scheduling,
lock contention, successful/failed history batches and file-operation limits.
The timer regression failed before the fix, with its callback delayed until all
eight queued player events had run.

Formatting, strict all-target Clippy, the locked workspace build and 681 workspace
tests passed (57 default ignores; four successful child-helper invocations
excluded). Core/native source is unchanged; ignored native tests were not repeated.
Traceability passed for 260 requirements, 69 visual identities, 15 evidence links
and 68 local image hashes. Inventory completeness remains unchanged.

A byte-identical copy of the rebuilt application with the pinned development DLL
passed all six automated playback/settings/fullscreen/shutdown checks in 5989 ms.
The run used an isolated profile and media fixture with null audio, and normal
shutdown left no Riina process. No desktop captures were taken in this batch;
these checks do not establish visual parity, physical audio or HDR acceptance.
Manual history-window interaction, third-party plugin GUI behavior and macOS/Linux
application verification remain separate work. This is not an exhaustive audit.

## Runtime and player review 2026-10-22

The [continuation record](../tests/visual/windows-runtime-review-2026-10-22.json)
identifies the exact source and executable based on local commit `41dda63`.
This batch fixes stalled Promise continuations, the deleted package `require()`
bridge, shutdown waiting behind plugin callbacks, and network workers releasing
their concurrency slots before result delivery. Nine regressions cover these
boundaries; the first five failed against the preceding implementation.

Player observations, media catalogs, materials, plugin integration and
audio/video/subtitle callbacks now have separate modules. The player root falls
from 7416 to 4840 lines, preserving all 130 callback registrations, 13 existing
tests and the exact session resource layout. The plugin-runtime root falls from
4016 to 448 lines, with 24 existing runtime tests retained beside the extracted
APIs and worker. The remaining player setup is still a candidate for further
subsystem extraction; this is not an exhaustive repository audit.

Formatting, strict all-target Clippy, the locked workspace build and 674 workspace
tests passed (57 default ignores; four successful child-helper runs excluded).
The 18 previously verified core/native files are unchanged; the 54 native tests
were not repeated in this continuation. Traceability checks passed for all 260
requirement records and 69 visual identities; inventory completeness is unchanged.

A byte-identical copy of the rebuilt executable with the pinned development DLL
passed all six automated playback/settings/fullscreen/shutdown checks in 5956 ms
using an isolated profile and null audio. Normal shutdown left no Riina process.
The three 3840 × 2160 desktop captures passed non-black probes but showed unrelated
fullscreen content before, during and after the test. They were inspected and
rejected as Riina visual evidence; no visible-playback or compositor acceptance is
claimed. Raw captures stay local. Physical audio/HDR, third-party plugin GUI,
matched IINA pixels and macOS/Linux application acceptance remain unverified.

## Local review 2026-10-22

The [review record](../tests/visual/windows-code-review-2026-10-22.json) identifies
the local source changes based on `0de1be3`, executable and pinned development DLL.
The review fixes premature public shutdown, lost Auto seek decisions, disabled
plugin-menu descendants and stale non-finite clock observations. It separates
core contracts, native property decoding and plugin menus into focused modules;
all 20 exported core types and the 70 extracted tests are retained.

Locked build, formatting and strict all-target Clippy passed. The workspace run
passed 665 tests with 57 ignored entries; 52 native integration and two native
library tests also passed explicitly with null audio. The remaining default
ignores are two clipboard checks and a child-process helper whose parent runs it
four times. All 68 Python tooling tests, 260 requirement records, 69 visual
identities, 16 fixture hashes and 74 asset provenance records passed their checks.

A byte-identical copy of the rebuilt executable, paired with the pinned development
DLL in a fresh test folder, passed the desktop playback/settings/fullscreen/shutdown
smoke in 5896 ms. Full-desktop before/fullscreen/after captures were inspected at
3840 × 2160 with valid non-black probes. Video and the revealed controller were
visible together; normal exit left no Riina window or process. Raw desktop images
remain local. This is development verification, not release-package, physical
audio/HDR, live plugin-menu GUI, matched IINA pixel or macOS/Linux acceptance.

## Linux virtual display 2026-11-21

The x64 application at `f9171e4` passed strict workspace Clippy and 793
workspace tests on Ubuntu 26.04 under WSL. The application linked against
the staged GTK and WebKitGTK libraries. The runtime check used Ubuntu's
libmpv 0.41.0 beside the executable, a private Xvfb display and Mesa
llvmpipe. It opened two isolated copies of the moving-square fixture in
successive sessions. In the first session, a 7,099-pixel video region stayed
identical in both paused comparisons and changed by 187 pixels between two
playing captures. The second session displayed the second fixture. Both quit
through the app shortcut, logged the native worker join and exited.

An archive of `135d0d1` with the system-library search and appearance
adapter changes passed strict Clippy, 794 workspace tests and a locked full
application build in the same Ubuntu environment. A follow-up put libmpv in
the test namespace's `/usr/lib/x86_64-linux-gnu`, leaving the application
directory without a bundled copy. Both process maps confirmed the installed
path. The same 7,099-pixel region changed by 236 pixels during playback and
stayed identical in both paused comparisons. The second fixture rendered and
both test processes quit and joined their native workers.

An archive of `c74bc0b` with the shared framebuffer, dialog dispatch and
platform session changes passed strict Clippy, 796 workspace tests and a
locked application build. The resulting player loaded the installed libmpv
in the same private display. The video sample changed by 373 pixels during
playback and stayed identical during both paused comparisons. Both sessions
again rendered their own fixtures and exited after joining the native worker.

An archive with the PiP platform-session changes from `628186d` passed strict
Clippy, 799 workspace tests and a locked x64 application build. The private
display confirmed the installed libmpv path and worker shutdown. Two runs
with the default logging settings showed a black video region in the second
player even after resuming. The earlier platform-boundary executable also
reproduced black video with logging disabled. With native debug logging enabled,
the PiP candidate rendered in all three sessions, including a relaunch with
the same profile and a launch with a fresh profile. The 7,099-pixel sample
changed by 187, 424 and 407 pixels during playback, respectively, and both
paused comparisons in the first session stayed identical. The cause of the
intermittent rendering failure remains open.

The controller and Layout-sidebar candidate at `3924dc9` passed strict
Clippy, 799 workspace tests and locked application builds on Linux. It also
passed the locked Windows workspace build. A Linux diagnostic using the same
private display, with hardware decoding and debug logging disabled, still
showed black video on its first launch. A relaunch with that profile and a
launch with a fresh profile each changed 224 of 7,099 sampled pixels during
playback. All three sessions joined their native workers and exited. Software
decoding alone did not resolve the rendering failure.

The Settings and session candidate at `2135aa7` passed strict Clippy, 800
workspace tests and a locked x64 application build in the same Linux environment.
With native debug logging enabled, the first session showed black video while
the playback clock advanced. The relaunch and fresh-profile sessions each changed
399 of 7,099 sampled pixels during playback. All three loaded the installed libmpv
and joined their workers on exit. The first session logged that mpv had shown a
frame, although the full virtual display capture still showed black video.

A temporary readback probe based on `fe9115f` sampled the framebuffer directly
after successful mpv render calls. All three sampled pixels stayed opaque black
through frame 128 on the first launch. The relaunch and fresh-profile sessions
returned the fixture's blue background and moving square in the same samples.
The black output was already present before Slint sampled the video texture.
The probe also recorded occasional mpv render timing warnings in both the
failing and working sessions. All three sessions quit and joined their workers.

The startup-stage candidate at `7a81835` passed strict Clippy, 802 workspace
tests and a locked x64 application build. In its private display check, video
remained black during playback in the first two sessions. The fresh-profile
session changed 429 of 7,099 sampled pixels during playback. All three opened
their own fixture, loaded the installed libmpv and joined their workers on exit.

Resetting the GL texture unit and blend state around the mpv call still left
one of three test sessions black. Disabling thumbnail generation also left
one of three sessions black. An explicit zero timing offset rendered all six
sessions across two paused-start runs. A build with that default rendered all
three paused-start sessions, but with ordinary unpaused startup it showed a
black fresh-profile session and a black first capture in the initial session.
The timing changes were evaluated in isolated builds. The default timing in
the application is unchanged.

A separate profile that explicitly selected null audio advanced the playback
clock with a black video surface in the virtual display. That run also exposed
a desktop GLSL version directive in the optional blur shader. The updated
shader linked in both Mesa OpenGL 4.5 and OpenGL ES 3.2 software contexts.
Linux package, visual blur, real display and audio endpoint verification remain
open.

In an isolated unpaused run of `da50ecd`, the first 1280×800 virtual desktop
capture showed the player controls and a black video area at 0.375 s. An mpv
video-only screenshot at that point contained the fixture's moving square.
The desktop showed video at 1.375 s. Relaunch and fresh-profile captures also
showed motion. The fixture filename and playing state were checked through
mpv for each capture. All three players quit and joined their workers. This
narrows the intermittent failure to presentation after decode.

Removing the optional mpv swap notification passed an initial three-session
probe. A paired run covered two ordinary starts and two paused starts for each
build. Each build still showed black video in two late captures while the
decoded screenshots contained the fixture. All eight isolated sessions exited.
The swap notification remains in the shared renderer.

A standalone libmpv client reproduced the symptom in the private Xvfb display
using a GLX context, Mesa llvmpipe and the moving-square fixture. Ten starts
sampled the client-owned 320 × 192 framebuffer between 0.15 and 1.55 seconds.
Two starts stayed black at all four samples. libmpv reported 38 and 36 frames
ready, respectively. Each accompanying video-only screenshot had 57,600
non-black pixels in its 320 × 180 image. This reproduces the rendering failure
with Riina and Slint absent from the process.

A paired follow-up used fresh profiles and caches for twelve starts. All six
default starts and four of six starts with decoder direct rendering disabled
showed a static black or nearly black framebuffer. The decoder setting alone
therefore leaves the failure reproducible.

A separate twelve-start comparison used clean profiles and alternated between
fresh and shared cache directories. Two of six fresh-cache starts stayed
black through the last sample. All six shared-cache starts rendered motion.
The result leaves the role of the cache unresolved.

Two further standalone comparisons each alternated six starts per condition
using libmpv 0.41.0. The cache comparison found a black framebuffer in two
fresh-cache starts, zero starts with only Mesa's shader cache warmed, two
starts with only mpv's cache warmed, and five starts with llvmpipe's worker
threads disabled. The Mesa cache result is limited to this sample.

With fresh caches in every GLX context, the bound llvmpipe framebuffer was
black in three starts and nearly black in one. The default window
framebuffer was black in two starts, and the client framebuffer left
unbound on entry was black in five. All six standalone softpipe starts
rendered motion. The fully black cases also returned a decoded 320 × 180
video-only screenshot with 57,600 non-black pixels. The failure can occur
with either framebuffer target and both client-framebuffer binding states.

An isolated full-app comparison used the locked Linux build from `d8421ed`,
the same libmpv version, and a new profile and Xvfb display per start. Three
llvmpipe starts showed the fixture in both desktop captures. Three softpipe
starts showed a black video area at the first capture, taken at playback
positions between 0.25 and 0.42 seconds. One of those showed the fixture
at the second capture near 1.54 seconds. All six sessions quit normally.
An additional llvmpipe session showed a black video area through 1.5 seconds.
Although 1,440 sampled pixels changed between its captures, both full
1280 × 800 images had zero pixels in the blue range of the fixture's
background. Control changes alone can satisfy a motion check. The app
comparison checked the active fixture and playing state before each capture,
verified the full desktop dimensions, and checked for pixels from the fixture.
Linux startup presentation remains intermittent on this setup.

The earlier standalone probes read playback position synchronously on the
render thread. A follow-up used an asynchronous load request and polled
position from libmpv property events. It alternated eight cold starts per
condition with libmpv 0.41.0 and Mesa 26.0.8 llvmpipe. Three desktop GL
starts, five desktop GL starts with advanced render control, and three
OpenGL ES 3.2 starts stayed black or nearly black at all four samples.
All eight starts that converted video to packed RGB24 before upload rendered
changing frames. The basic desktop and ES cases with dark output also
returned software screenshots with all 57,600 video pixels non-black.
Advanced render control can route screenshots through the same OpenGL
renderer, so the dark screenshots in that condition leave decoded pixels
unverified. [libmpv render threading contract](https://github.com/mpv-player/mpv/blob/v0.41.0/include/mpv/render.h),
[libmpv screenshot dispatch](https://github.com/mpv-player/mpv/blob/v0.41.0/video/out/vo_libmpv.c),
[software screenshot fallback](https://github.com/mpv-player/mpv/blob/v0.41.0/player/screenshot.c).

The locked app at `4f7ee4e` also compared three ordinary
`yuv420p` starts with three RGB24 starts using isolated Linux profiles.
The player reported the requested format and active fixture at each
capture. One ordinary start had zero fixture-blue pixels in the full
1280 × 800 desktop at 0.417 seconds and recovered by 1.5 seconds.
The first capture of each RGB24 start showed the fixture, at playback
positions of 0.375, 0.458 and 0.500 seconds. All six sessions exited through
Quit. The conversion was a diagnostic setting in the test profiles.

A separate standalone run alternated six cold starts for each of five
video formats. Two default `yuv420p` starts stayed dark through 1.5 seconds
and returned software screenshots with 57,600 non-black pixels. All 24
starts using `nv12`, `yuv444p`, `gbrp` or `rgb24` showed changing
framebuffer contents at the sampled positions. NV12 shares the 4:2:0
chroma subsampling with the default format, while YUV444P and GBRP also
use three planes. Converting the input changes the upload data and
processing, so the exact failing OpenGL operation remains unresolved.

A fixed-format comparison kept `yuv420p` for 32 cold GLX starts.
Four of eight default starts, three of eight with FFmpeg's copy filter,
three of eight with pixel-buffer uploads, and four of eight with the full
GPU shader path stayed black at all four sample positions. Every black
start produced a software screenshot with 57,600 non-black video pixels.
In all direct-upload cases, nine samples from each of the three OpenGL
plane textures matched the bytes submitted by the client. The buffer-upload
cases also had nine nonzero samples per plane. The sampled plane contents
therefore survived upload even when the final framebuffer was black.

A second comparison recorded intermediate draw outputs only after the final
unmodified framebuffer sample. Four of eight default starts, two of eight
full-shader starts and six of eight starts that finished GL work after each
plane upload stayed black or nearly black. In all twelve dark starts, the
draw that merged the two chroma planes returned nonzero color samples. The
vertical or horizontal chroma upscaling draw then returned zeros, and the
final video draw was black at the sampled positions. This locates the first
sampled failure before conversion to RGB and presentation to the window.
[libmpv chroma merging and upscaling](https://github.com/mpv-player/mpv/blob/v0.41.0/video/out/gpu/video.c#L2033-L2204).

With `yuv420p` fixed, all eight standalone starts using `cscale=bilinear`
showed moving video. Four of eight starts with inherited chroma scaling,
five of eight with explicit Lanczos scaling and three of eight with
`GALLIVM_PERF=nopt` stayed black or nearly black. In this libmpv build the
inherited scaler is Lanczos. Bilinear uses regular texture sampling and
skips the explicit chroma upscaling draws, providing a diagnostic bypass
on this setup.
[libmpv scaler defaults](https://github.com/mpv-player/mpv/blob/v0.41.0/video/out/gpu/video.c#L337-L357),
[Mesa shader optimization flags](https://gitlab.freedesktop.org/mesa/mesa/-/blob/mesa-26.0.8/src/gallium/auxiliary/gallivm/lp_bld_init_common.c).

The locked Linux app at `4f7ee4e` alternated five default starts with five
bilinear starts on private X11 displays. Each capture verified the active
fixture, playing state, `yuv420p` output and scaler setting. Two default
starts had zero blue fixture pixels in their video region at both
captures, through 1.5 seconds. All five bilinear starts showed the fixture
in both captures, with movement between them. The first bilinear captures
were at 0.667–0.708 seconds. The comparison used full 1280 × 800 desktop
captures and temporary profiles. All ten sessions exited through Quit.

The upstream defect was uninitialized padding in libmpv's scaler lookup
texture. The six Lanczos weights occupy eight float slots per row.
A standalone comparison intercepted only that texture's initial upload.
The six weight values in every row had the same byte signature across all
18 runs. Six of six starts with zeroed padding showed moving video. Six
of six starts with NaN padding stayed black, as did one of six starts with
ordinary allocation. The upstream fix initializes the padding from the
corresponding channels in the first texel and is included in `v0.42.0`.
[Upstream fix](https://github.com/mpv-player/mpv/commit/72d43dc9c999a21d867cdc0f934f3e4cd2195aa9),
[v0.42.0 release source](https://github.com/mpv-player/mpv/blob/v0.42.0/video/out/gpu/video.c#L1750-L1766).

With the upstream fix backported to libmpv `v0.41.0`, all six standalone
starts on Ubuntu 26.04 x64 in WSL showed moving video at the four samples
from 0.15 through 1.5 seconds. Two of six starts with the distribution
library stayed black. The backport initialized the padding in every run
and produced the same six filter weights as the distribution build.

The locked Riina build at `4f7ee4e` loaded the staged libraries through
its default startup route with the inherited scaler. With the backport,
all six app sessions showed black at the first capture at 0.417 seconds
and displayed the fixture at 1.5 seconds. With the distribution library,
one of six sessions stayed black at both captures. Its first captures were
at 0.583–0.708 seconds. Every app session exited through Quit. The backport
library SHA-256 was
`cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`.

With playback positions matched at 0.75 and 1.5 seconds, all four backport
sessions showed the moving fixture in both full 1280 × 800 captures. One of
four distribution-library sessions stayed black at both positions. All eight
sessions exited through Quit, and the private displays stopped. This verifies
the fix for sustained black output on the tested Linux setup and records the
earlier startup blanking separately.

Two Openbox sessions on the same private X11 setup used the locked x64
application at `4f7ee4e` and the backported library above. Keyboard input
paused and resumed playback, sought backward while paused, entered
fullscreen, restored the normal window with Escape, and stopped playback.
An X11 resize request produced a 720 × 405 client and the video filled the
new playback area. The fullscreen and resize checks matched fixture pixels
across the expanded region after the window manager changed the geometry.
Reopening through libmpv IPC restored visible playback. Both sessions
exited through Quit.

A separate private X11 session used the GTK file chooser through the XDG
desktop portal. Ctrl+O opened a dialog with the player as its transient
parent. An EWMH close request left the player active while the dialog was
open. Escape dismissed the chooser and retained the file. After stopping,
selecting that file through the reopened chooser restored visible playback.
The session exited through Quit. The application SHA-256 for these checks was
`f0bd38db347be624413ca42ef72a813b9d033f4edf8baa77d4637f00c5947d7d`.
These checks used null audio and a single 1280 × 800 virtual display.

A follow-up X11 session at `63dfb72` used the same backported library.
The GTK portal chooser loaded and selected an external WAV track and an
external SRT track. Add to Playlist appended a video while the current
file kept playing. Open in New Window opened a second player in the
same process. A window-manager close request closed only the second
player. The first player continued to show advancing video and exited
through Quit.

The same `63dfb72` executable ran on a private 1280 × 800 Sway 1.11
Wayland display with XWayland disabled. A private mount namespace hid
the WSL markers that otherwise select X11 in Slint. Software GL showed
advancing frames in the native Wayland window. Keyboard input paused,
resumed, sought backward, entered and left fullscreen, and quit the
player. A compositor resize produced a 720 × 405 window. Stopping and
reopening through libmpv IPC restored visible playback at that size.
The short-lived virtual keyboard did not deliver the Control modifier.

A follow-up with the same executable held a virtual keyboard and its
modifier state for the entire session. Ctrl+O opened the native GTK file
chooser. The protocol trace matched the parent exported by Riina to the
parent imported by GTK. Escape cancelled the chooser and retained the
playing file. Ctrl+Period unloaded that file. Reopening the chooser and
selecting a second fixture restored visible playback. Ctrl+Q exited
normally. Both sessions used null audio. Wayland plugin embedding and
physical displays remain unverified.

The locked build at `96aa8c3` passed playback, pause, backward seek,
fullscreen, resize, the parented file chooser, Stop and Quit in one
Wayland session. The selected file played in the 720 × 405 window.
The player and private compositor exited normally.

## Windows private-desktop smoke 2026-11-21

The locked Windows x64 development build at `da50ecd` passed the ten native
playback and lifecycle checks in the package smoke driver. The test staged the
executable beside the pinned development DLL and used an isolated profile with
null audio. It exercised native menus, playback progress, fullscreen, controller
reveal, minimize and restore, and settings persisted through normal shutdown.
The test process exited, and the active Windows desktop stayed unchanged.
This run used a temporary Win32 desktop. Physical display pixels, HDR output,
and the release archive still need separate verification.

The locked build at `7000a73` also passed all ten checks in 9.056 s using
the reusable `-PrivateDesktop` driver. Minimize and restore exercised the native
owner's property-change events. The executable and report paths contained
spaces, the input desktop stayed unchanged, and the Riina process exited.

The locked Windows x64 builds at `ee3ce7a` and `8bdb6e3` also passed all ten
checks after extracting host events and then assigning ownership to `NativeApp`.
The separate-desktop runs took 9.149 s and 9.331 s, respectively, and each player
exited. `ee3ce7a` also passed the 53 pinned-libmpv playback tests with null audio.

`d6c0916` and `9929e0a` passed the same ten native-window checks. The locked
`9929e0a` build also started with `--shared-gl` on an isolated Windows desktop.
The fixture's playback position advanced from 0.250 s to 0.583 s, and mpv
saved a 320×180 decoded frame through its test-local IPC pipe. Closing that
exact window exited normally and the engine worker joined. The input desktop
stayed unchanged. The decoded frame is evidence for playback, while physical
presentation remains open.

The shared-video adapter at `9929e0a` passed strict Clippy targeting
`aarch64-apple-darwin` in the isolated source probe. It used the actual renderer,
AVKit Picture-in-Picture code and libmpv crate, with stubs for Slint and native
display-profile access. A full macOS build, presentation and lifecycle check
remain open.

The macOS Now Playing projection from `4684478` and the input and document
adapters from `7226679` also passed strict `aarch64-apple-darwin` source probes.
Those checks used the real AppKit scroll monitor, trackpad dispatch and
represented-document code with stubbed Slint and Winit window access.
Native linking and interactive input on macOS remain open.

## Windows hardening integration 2026-11-23

An exact `47c8f73` checkout passed `cargo xtask check` with 849 Rust tests,
78 Python tests, and all 51 software-rendered reference comparisons. The
separate `cargo xtask native` run passed 53 tests against the pinned development
DLL with null audio output. `cargo build --workspace --locked` completed, and
the resulting executable passed all ten private-desktop playback and window
checks in 9.263 seconds. The test process exited normally.

The follow-up application batch through `1dde0ee` passed strict Clippy
and 548 application and widget tests through `cargo xtask check --fast`.
The updated `cargo xtask native lifecycle::` reused the workspace test
binary and passed all four lifecycle cases.

At `a83c518`, the Windows workspace gate passed 849 Rust tests and 78 Python
tests. The 58 preference change tests covered runtime state saved on close,
concurrent preference writers and the mixed-edit volume rollback sequence.
The locked workspace build passed all ten private-desktop checks in 9.303
seconds. The test process exited normally.

At `845f8c0`, `cargo xtask check --fast` ran strict app linting and passed
549 application and widget tests. The new callback test verified that a
discarded callback releases its queue slot and allows the next delivery.

At `17bd471`, the Windows workspace gate passed 853 Rust tests and 78 Python
tests, including the 51 software-rendered reference comparisons. The headless
timer tests verified that thumbnails wake for relevant changes and that native
transition capture waits for its 80 ms tick and stops after the reply. All 53
pinned native tests passed with null audio output. The locked workspace build
passed all ten private-desktop checks in 9.245 seconds and exited normally.

At `5aff11a`, `cargo xtask check --fast` passed strict app linting and 552
application and widget tests. The thumbnail cache test verified that a cache
hit refreshes the manifest's modification time and preserves its bytes.

At `9871d17`, `cargo xtask check` passed 857 Rust tests and 78 Python tests,
including the 51 software-rendered reference comparisons. The headless tests
checked when online subtitle lookup, subtitle discovery, playlist metadata,
Live Text and Windows video material sampling start and stop. All 53 pinned
native tests passed with null audio output. The locked workspace build passed
all ten private-desktop checks in 9.227 seconds and exited normally.

At `e887960`, `cargo xtask check` passed 858 Rust tests and 78 Python tests.
The new headless PiP case verified that rejecting the UI task releases the
pending entry state. The 53 pinned native tests passed with null audio output.

At `0887a00`, the Windows workspace gate passed 859 Rust tests and 78 Python
tests. A headless PiP regression checked the timer at player initialization,
when automatic minimize handling is enabled and disabled, during PiP display,
and after shutdown. The 51 software-rendered reference comparisons passed.
The locked build passed all ten private-desktop checks in 9.149 seconds,
then the test player exited normally.

At `2df984f`, `cargo xtask check --fast` passed strict app Clippy and all
558 app and widget tests after the native-window and capture cleanup audit.

At `223656d`, the Windows workspace gate passed 860 Rust tests and 78 Python
tests. The native visibility regression covered show, hide, minimize, restore
and teardown, using a controlled Slint clock for alignment ticks. The locked
build passed all ten private-desktop checks in 9.156 seconds and exited normally.

At `63c10a6`, the Windows workspace gate passed strict Clippy, 860 Rust tests,
78 Python tests, and the headless player and Settings pixel comparisons.
This grouped check covers the track language and mouse wheel adapter moves.

At `84fbd90`, `cargo xtask check` passed 861 Rust tests, 78 Python tests,
and the headless pixel comparisons on Windows. The snapshot wait test
verified that a disconnected worker fails immediately. The pinned DLL passed
all 55 `cargo xtask native` tests with null audio in 35.71 seconds. This
batch includes the libavformat field-order and AVIF filename checks that
previously ran separately.

The saved-frame checker passed all 36 explicit libavformat captures. The
default-demuxer comparison reproduced the six known field-pattern mismatches
for the original v210 BFF fixture with deinterlacing enabled. The other 66
default-demuxer frames passed. Separate checkers passed all six native image
formats and confirmed that the hidden-subtitle capture exactly matched the
video-only capture. These tests exercised engine output without launching
Riina's application window.

At `a6e9da3`, the Windows workspace gate passed 861 Rust tests and 78
Python tests, including the headless player and Settings pixel comparisons.
The Win32 visibility test verified that the two-second HDR display timer
pauses when the owner is hidden or minimized, resumes on restore and stops
at teardown. An earlier build of the same timer change, before moving the
shared display update into the platform module, passed the locked workspace
build, all 55 pinned DLL checks and all ten private-desktop smoke checks
in 9.336 seconds. The test process exited normally. Physical HDR output was
outside this run's scope.

At `4f7ee4e`, the Windows workspace gate passed 861 Rust tests and 78
Python tests, including the headless pixel comparisons. Startup tests covered
both explicit renderer switches and file order. The locked workspace build
used the default native launch route for all ten private-desktop smoke checks
in 9.230 seconds. The test process exited normally.

The fast check compared the working tree with the commit before three local
commits and selected the app and test runner. Strict Clippy and 559 app
and widget tests passed. At `4555ff8`, the full workspace gate passed
861 Rust tests and 78 Python tests, including the headless pixel comparisons.
All 55 pinned native engine tests passed with null audio output.

At `47f4380`, the Windows workspace gate passed 862 Rust tests and 78 Python
tests. The new startup regression verifies the name of a required option and
the original native error. All 55 pinned native engine tests passed.

At `caf37b5`, `cargo xtask check` passed 862 Rust tests and 78 Python tests,
including the headless pixel comparisons. `cargo build --workspace --locked`
passed. The Windows private-desktop smoke passed all ten checks in 9.124
seconds and exited normally. The check covered native controls, menu state,
fullscreen entry and exit, minimize and restore after the last function splits.

At `96aa8c3`, `cargo xtask check` passed 862 Rust tests and 78 Python tests,
including the sizing, transition-cover, HDR command and headless pixel
regressions. The locked Windows workspace build passed. The private-desktop
smoke passed all ten checks in 9.147 seconds and exited normally.
`cargo xtask native` passed all 55 cases with the pinned DLL.

At `10d824d`, `cargo xtask check` passed 865 Rust tests and 78 Python tests.
An untracked Slint probe exercised the UI-only `cargo xtask check --fast`
route. It ran the 48 player interaction tests and the Windows pixel suite in
4.61 seconds with the workspace build cache primed. The probe measured
check selection and cache reuse.

At `55fe191`, the Windows workspace gate passed 867 Rust tests and 78 Python
tests. The plugin regressions verified the idle presenter interval, a wake
for queued messages and late activation with the original lifecycle events.
The locked Windows workspace build passed, and the private-desktop smoke
passed all ten checks in 9.154 seconds before the player exited normally.

At `e84cf67`, the Windows workspace gate passed 868 Rust tests and 78 Python
tests. A plugin regression reproduced the loss of the loaded flag and window
frame after a playback update. It passed after the host preserved window
observations across playback snapshots, both at plugin activation and before
the closing callback.

At `7b0ce17`, the Windows workspace gate passed 868 Rust tests and 78 Python
tests. The locked application build passed all ten private-desktop smoke
checks and exited normally in 9.327 seconds.
At `a6c1062`, the Windows workspace gate again passed 868 Rust tests and
78 Python tests.

At `0dc5222`, `cargo xtask check` passed 868 Rust tests and 78 Python tests
on Windows.

On `954d4d6`, separate private-desktop runs reopened and played media after
recovering a profile with an invalid setting type, a non-object JSON document,
or invalid UTF-8. Each run showed the recovery notice, preserved the original
bytes in quarantine, and exited normally. A separate startup with an invalid
DLL recorded the failure, showed the native startup dialog, and exited with
code 1. These runs used the isolated desktop and disposable profiles.

### App-only compilation time

On the Windows development machine, `cargo check -p riina --locked` took
61.70 and 11.33 seconds at `9c7f48c` and 1.95 and 1.83 seconds at `a83c518`
after refreshing the modification time of `seek_osd.rs`. Each checkout used
its own warmed build directory, four build jobs, and the pinned toolchain.
The source bytes were identical before and after each trial. The prep check
took 14.06 seconds for the baseline and 69.07 seconds for the current tree.
These timings measure an app-file edit with built dependencies. Background
builds during the measurements and the baseline's spread limit precision.

The earlier profile comparison used the same `9c7f48c` source for both
configurations and independent empty build directories. A locked application
build took 358.68 seconds and used 7.41 GiB with Cargo defaults. The line-table
profile took 565.16 seconds and used 3.92 GiB. After priming both caches,
repeated app-file checks took 38.89 and 14.99 seconds with Cargo defaults, and
14.67 and 15.91 seconds with the line-table profile. This comparison isolates
the profile change from the later separation of application and UI compilation.

## Linux x64 application checks

### Application-wide Hide Riina 2026-11-23

On Ubuntu 26.04 in WSL, the isolated X11 baseline at `a393255` minimized only
the invoking player. The new build minimized two independent players and the
Settings window in the same process. The window manager restored all three
with their original window IDs. The fixture stayed loaded and its playback
position advanced after restore. Quit ended the process normally.

The same executable issued one `xdg_toplevel.set_minimized` request per
visible toplevel on isolated native Wayland, with a player and Settings open.
Sway left both toplevels visible, the playback clock advanced, and Quit ended
the process normally. This verifies request delivery on Wayland. Desktop
environments that honor the request still need visible minimize/restore checks.

The executable SHA-256 was
`63347838ded3951968891999a3e6e47d967303b07aca3e123a52d1bc1e3b7e5e`.
Both runs used the backported libmpv runtime with SHA-256
`cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8` and null audio.

Strict workspace Clippy and all 830 workspace tests passed on Linux, including
the window registration test for duplicate, hidden and released components.
`cargo xtask check` passed 868 workspace tests and 78 Python tests on Windows.

### Workspace and application builds

At `0dc5222`, strict workspace Clippy, 829 Rust tests and the locked x86-64
application build passed on Ubuntu 26.04 in WSL. The X11 plugin shortcut
check used that executable.

At `7b0ce17`, strict workspace Clippy, 829 Rust tests and the locked x86-64
application build passed on Ubuntu 26.04 in WSL. The executable SHA-256 was
`e8c701a7da28926e982cd75d07ef22baffb7cd7280c11234fd779c814238c6b9`.

At `55fe191`, strict workspace Clippy, 828 Rust tests and the locked x86-64
application build passed on Ubuntu 26.04 in WSL. The executable SHA-256 was
`eff4811dd8c88ee24bfe33e827bb7cc47ac9368d4bb8d85d723ea3f53822b0a2`.

At `96aa8c3`, strict workspace Clippy, 823 Rust tests and the locked x86-64
application build passed on Ubuntu 26.04 in WSL. The executable SHA-256 was
`73d818d1d2f4e0189fa3417ecbd06ad370f2f589ceb2862150aa839deda5c933`.

At `63dfb72`, strict workspace Clippy, 823 Rust tests and a locked x86-64
application build passed on Ubuntu 26.04 in WSL. The executable SHA-256 was
`c5f5c1cb64a2009c5fde4dc1526ca3d8359181817b9a02ca1d18a28c24279f70`.

At `17bd471`, strict workspace Clippy, 818 workspace tests, and the locked
x86-64 application build passed on Ubuntu 26.04 in WSL. This includes the
thumbnail and transition timer tests.

At `5aff11a`, all three thumbnail cache tests passed in WSL, including the
manifest timestamp and byte-preservation checks.

At `9871d17`, Ubuntu 26.04 in WSL passed strict workspace Clippy, 821
workspace tests and the locked x86-64 application build. The timer tests
exercised the portable subtitle, playlist metadata and Live Text scheduling
paths.

At `e887960`, strict workspace Clippy, 821 workspace tests and the locked
x86-64 application build also passed in WSL. The PiP rejection test ran on
Windows because it exercises that platform's window controller.

For `0887a00`, the Linux workspace passed strict Clippy, 821 tests, and the
locked x86-64 build. The source copy used an earlier version of the Windows-only
PiP timer test. Linux compiles the shared Slint bindings and excludes that test.

At `2df984f`, the focused Linux app check passed strict app Clippy and 473
library tests. The earlier workspace check covered the shared widget suite.

At `d8421ed`, the Linux workspace passed strict Clippy, 821 tests and the
locked x86-64 application build.

At `63c10a6`, Ubuntu 26.04 in WSL passed strict workspace Clippy, 821
workspace tests and the locked x86-64 application build with the track
language and mouse wheel adapters.

At `4f7ee4e`, strict application Clippy, all 522 application and widget
tests, and the locked x86-64 application build passed in WSL. An isolated
launch with `--shared-gl` opened the moving-square fixture. Playback was
active in both full 1280 × 800 captures. The first, at 0.417 seconds, showed
black video while the controls were visible. The second, at 1.5 seconds,
showed the fixture. Riina exited through Quit and the virtual display
stopped. First-frame presentation remains intermittent.

At `a83c518`, Ubuntu 26.04 in WSL passed strict workspace Clippy, 814
workspace tests, and the locked x86-64 application build.

The locked x86-64 build at `845f8c0` passed compilation. In a private Xvfb
session it showed black video at 0.375 seconds and visible video at 2.042
seconds. The active fixture and playback state were verified at capture.
Riina exited through Quit and the virtual display stopped.

An exact `47c8f73` source archive passed strict workspace Clippy, 814
workspace tests, and a locked x86-64 Linux application build on November 23
under Ubuntu 26.04 in WSL. An isolated Xvfb run opened the moving-square
fixture with playback active. The desktop capture at 0.375 seconds showed a
black video region, and the capture at 2 seconds showed the decoded fixture.
Riina exited through Quit, and the virtual display shut down. Later comparisons
identified the [upstream scaler defect](#linux-virtual-display-2026-11-21).

On November 21, an exact `da50ecd` checkout in WSL completed strict Clippy,
803 workspace tests, and a locked x86-64 Linux application build. The executable
is a 64-bit ELF and its dynamic dependencies resolved in the disposable test setup.
This cohort verifies the Settings refactor through compilation and tests.

An exact `9929e0a` checkout also completed strict Clippy, 807 workspace tests,
and a locked application build. Its x86-64 ELF had no unresolved dynamic
dependencies in the test setup. Three isolated Xvfb sessions used the same
video fixture with an initial profile, a relaunch, and a fresh profile. Playback
reported `pause=false`, and early and late 1280×800 desktop captures showed
changes in the fixture's video region in all three sessions. Each Riina process
and virtual display exited. The previously reproduced intermittent black-video
failure remains open.

The native session adapter commit `7226679` passed Linux x64 strict Clippy,
808 workspace tests and a locked application build. Three isolated sessions
opened the fixture and exited through Quit. The first session captured a black
video region at 0.083 s and 1.292 s while mpv returned decoded video. The relaunch
and fresh-profile sessions showed motion in 197 and 242 of 7,099 video-region
pixels, respectively. Riina and Xvfb exited after the cohort.

## Regression test design

| Area | What the tests check |
|---|---|
| Preference ownership | 288 deterministic stale-writer saves against an explicit typed-field oracle; nested siblings, no-op saves and resets |
| Process locking | Four gated processes perform 48 contended updates with a 15-second parent deadline; also passed eight consecutive repetitions |
| Failed saves | Cancelled/invalid changes preserve bytes and writer state; a Windows replacement failure can retry the identical candidate |
| Optional/collection fields | Theme removal and history clearing preserve newer unrelated settings; JSON cases cover absent/null, arrays and type changes |
| Playback commands | 36,864 modeled operations across capacities 1, 2 and 64; FIFO admission, rejection, wake coalescing/rearming and disconnection; five-second outer deadline |
| Plugin HTTP | Thirty status/method/transport combinations inspect actual requests; origin reentry, redirect limits and invalid options are checked separately |
| Release evidence | Missing/duplicate checks, wrong identity, malformed types, contradictory results, durations and fixture titles fail; CLI subprocesses are bounded |

An isolated harness using the actual merge/queue functions and tests passed
normally and failed for four deliberate faults: whole-snapshot replacement,
absent/null conflation, silent queue overflow and wake rearming failure.
Inputs and logs are under `target/smarter-tests-sensitivity/`. This is targeted
sensitivity evidence, not exhaustive mutation coverage. No test dependency was added.

### Windows native suite execution 2026-11-23

The 56 null-output libmpv tests passed in 35.17 s with one worker and in
11.03 s with four workers on the same Windows host and pinned DLL. A second
four-worker run passed in 11.01 s with capture retention enabled. Each of the
five capture-producing tests wrote to its own directory. `cargo xtask native`
now caps the Windows default at four, and `RUST_TEST_THREADS` can override it.

## Feature-specific records

These retained records support links from the requirement inventory. Their
native/GUI scope remains narrower than complete interface parity.

### Mixed media and subtitle drops 2026-10-12

The typed open intent defers subtitle attachment until replacement media loads;
a later open/stop cancels it. The native test
`opening_dropped_media_with_subtitles_attaches_them_to_the_new_file` passed.
Bounded Windows `.url` parsing rejects malformed/out-of-section targets and
unsupported schemes. OS drag/drop, raw text/URL payloads and playlist insertion
remain separate GUI checks.

### Dropped 3D LUTs and player input 2026-11-23

IINA v1.5.0 routes a single dropped `.3dl`, `.cube`, `.dat` or `.m3d` file to
its existing video filter chain with nearest interpolation. Riina now uses
the same labeled replacement behavior. The manual preset and drop route
share the filter builder. It escapes the filename at the two FFmpeg parser
levels and quotes the graph by byte length for mpv. [FFmpeg filtergraph escaping](https://ffmpeg.org/ffmpeg-filters.html#Notes-on-filtergraph-escaping), [mpv fixed-length quoting](https://mpv.io/manual/stable/#escaping-spaces-and-other-special-characters)

On Ubuntu 26.04 in WSL, a GTK drag source sent native X11 file drops to the
player. At `9c0f8c7` the drop left the blue fixture unchanged. The first LUT
build had the same result because the separate resize registration replaced
the player's Winit input callback. The verified build combined those routes.
It applied a green LUT, replaced it with a red LUT under the same label,
and kept the active filter and media after a malformed LUT was dropped.
Full 1280 x 800 captures showed both color changes and the confirmed filter
OSD. During playback, a window resize kept the video aspect ratio. Both LUT
drops kept the resulting window geometry. Wheel input changed volume. A
subtitle-only drop kept the existing media, and a mixed drop opened the second
fixture and attached its subtitle. Quit exited normally. The Linux executable
SHA-256 was
`d64fa0c6e79d4a44d8a2c6cef13fa9ecfe8d0a4b3ef5fdb9041e923e077e04d8`.

The pinned Windows `cargo xtask native` suite passed 56 null-output tests,
including a paused-playback test that replaced a LUT with paths containing
Unicode, spaces, brackets, commas and an apostrophe. It kept the loaded media
and the unrelated horizontal flip filter. Native drag-and-drop evidence
in this batch covers X11.

The Windows workspace gate passed 869 Rust and 78 Python tests. The Linux
locked build, strict workspace Clippy and 832 Rust tests passed. Strict
workspace Clippy also passed the `aarch64-apple-darwin` source check with
Zig 0.15.2. Native macOS input and playback still need a desktop run.

### Welcome window file drops 2026-11-23

The Welcome window accepts native file drops through the same batching and
media preparation used by the player. It defers the open until the playback
renderer is ready. Plain media batches use the current window preference.
Mixed media and subtitles stay together in one playlist.

On Ubuntu 26.04 in WSL, a GTK drag source sent a subtitle-only drop to the
Welcome window. The window stayed open and displayed guidance. A second drop
with video and subtitles opened the player, presented the blue video fixture
and attached the dropped subtitle. The Welcome window hid, and Quit exited
normally. The three 1280 × 800 desktop captures showed the original Welcome
window, the error state and the playing fixture. The Linux executable SHA-256
was `2c1b1fa405c002e6eda59a9ac34377a0f4fbd5edb76ea259ea76510732282b0d`.
Dropping the same two video files opened two players with grouping disabled and
one two-entry playlist with grouping enabled. Both configurations exited
normally and left no Riina process.

The Windows workspace gate passed 871 Rust and 78 Python tests. The locked
Windows build passed ten native playback and shutdown checks on an isolated
desktop in 9.094 s. The locked Linux build, strict workspace Clippy and 834 Rust
tests passed. Native Welcome drop verification in this batch covers X11.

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

### Playlist reveal during file drags 2026-11-23

Riina now checks the rightmost fifth of the player during a native file drag.
Winit supplies paths on entry, so Riina samples the cursor during the drag.
The playlist action runs after the cursor holds still for 300 ms with an
eligible file or folder. Directory checks run off the UI thread and check for
cancellation as they scan. The player reads the insertion location before closing the
temporary playlist. Music Mode keeps its own playlist control.

On Ubuntu 26.04 in WSL, a GTK drag confirmed that a subtitle-only payload left
the playlist hidden. Moving away before the delay kept it hidden. Holding a
folder at the edge revealed the playlist, and canceling closed it. A second
drag revealed it again, inserted the folder's videos before the second row
and closed the playlist. The original video stayed paused at 1.25 s. The
1280 × 800 desktop captures showed the video with the playlist hidden,
revealed and closed after cancellation. Quit left no Riina process.
The Linux executable SHA-256 was
`21fb04932fd8d7c18639a0d646d40d9d5670761311f38c93e84e9667aa626380`.

The Windows locked build and workspace gate passed, including 875 Rust and
78 Python tests. The Linux locked build, strict workspace Clippy and 838 Rust
tests passed. Native drag-and-drop verification in this batch covers X11.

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

### Windows file and URL drops 2026-11-23

The Windows OLE target handles Explorer file lists, browser URL formats and
plain Unicode text. File lists take precedence when a source offers both files
and a URL. The framed video window and its aligned controls share the same
playlist hover state. The target uses the release position to capture a playlist
insertion row before closing a temporary playlist.
[Windows Shell transfer formats](https://learn.microsoft.com/en-us/windows/win32/shell/clipboard)

Windows tests used a Shell data object to decode a Unicode file list and both
browser URL and text formats. A hidden HWND test verified registration and
revocation during destruction. A handoff test exercised crossing from video
to controls and capturing the target before closing the hover state. A pointer
drag from a Windows browser remains to be checked on an interactive desktop.

The Windows workspace gate passed 878 Rust and 78 Python tests. The locked
build passed ten playback, window and shutdown checks on an isolated Windows
desktop in 9.216 s. The test process exited normally. The checked Windows
executable SHA-256 was
`3a080c4cf0b985b4d5582c1eeab461a3dfad328d860814282a7ad13eed30aa16`.

The Linux workspace gate passed 839 Rust tests. On isolated native Wayland, a GTK
drag reopened media from Welcome, revealed the playlist and appended a folder
while playback stayed paused at 1.25 s. A plain-text URL opened a loopback
stream, and Quit closed Riina normally.

### macOS file and URL drops 2026-11-23

The AppKit destination reads modern and legacy file lists, browser URLs and
plain-text media references. File lists take priority. The destination supplies
the release position to the shared playlist target resolver before the
temporary playlist closes.

Strict workspace Clippy passed for `aarch64-apple-darwin` from Windows. The
Windows workspace gate passed 878 Rust and 78 Python tests. A linked macOS
build and desktop verification of Finder and Safari drops, playlist insertion
and cancellation remain open.

### Audio equalizer profile menu 2026-10-14

Core/native coverage checks gains and the dedicated filter. Profile identity
separates user names from built-in presets and migrates older saved selections.
macOS native prompts, localized labels and matched rendering remain open.

### Localized delay entry 2026-10-12

ICU tests cover localized decimal/grouping symbols, malformed grouping and
Arabic digits/bidi round trips. Values preserve entered precision while display
uses three significant digits. Runtime locale changes and matched field geometry
remain unverified.

### Manual-open repeat mode

`media_open` tests cover default-off behavior, playlist/file loop mapping and
validation only when enabled. Live preference interaction and exact native loop
behavior require their own evidence.

### Plugin playlist operations 2026-11-23

Player plugins can read the native playlist and queue additions, removals,
moves and playback navigation. QuickJS tests cover row fields, idle reads,
malformed arguments, partial additions and permission checks. The native test
inserts a fourth item and resolves both move IDs against the updated playlist.
Plugin requests used the same engine route as the playlist controls.

An isolated Windows plugin added two files, moved a row, played the next and
previous files, selected a specific row, and removed the other two rows. The
first run exposed that manual playlist transitions resumed playback with Pause
When Media Is Opened enabled. The worker now checks the current preference at
load completion. The repeated workflow kept the last file paused. Native
tests cover both preserving pause and resuming with the preference disabled.
Closing the framed player window ended the isolated Windows process normally.
The tested executable SHA-256 was
`4cee3b306fa3528f09cd27ab453dc46693aa57b8d846b5414d0118c124b69357`.
The separate Windows playback and controls smoke passed all ten checks and
exited normally in 9.066 s.

The Windows workspace gate passed 880 Rust and 78 Python tests. The locked
Windows build passed, and the pinned libmpv suite passed all 57 tests in
10.84 s. Linux x64 passed strict workspace Clippy, the locked application
build and 841 Rust tests. The Linux native loading and playlist group passed
nine of ten cases, including both playlist changes. The same Linux libmpv
build rejected `tone-mapping-param` in the unrelated UI-open regression on
both the current and earlier test binaries. Strict Apple Silicon workspace
Clippy passed from Windows. The playlist context-menu builder and native
macOS execution remain open.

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

### Plugin preferences 2026-11-23

QuickJS tests exercised manifest defaults, shared global and player state,
plugin isolation and explicit persistence. Store tests exercised two
independent writers, lock contention, retry and malformed-file preservation.

On isolated Windows and Linux X11 desktops, a plugin read its manifest defaults
and saw a value from its global entry. It saved an updated setting and a nested
object, then made a second change without syncing. The saved values survived
a complete restart with the same profile and the pending change was absent.
All four player instances exited normally. The executable SHA-256 values were
`c5f89aa2566b8c8007454b508d395733809a219d321f16acd0a0d4b391aaa6a5`
on Windows and `3c34829bd17ae577d84faa6c400095c8e4ea095d6fa688599792de045f1d9887`
on Linux. The Linux run used the rebuilt runtime above.

The locked Windows workspace build, strict Clippy, 882 Rust tests and 78 Python
tests passed. Linux x64 passed the locked application build, strict workspace
Clippy and 843 Rust tests. Strict Apple Silicon workspace Clippy passed from
Windows. The plugin settings WebView and macOS desktop verification remain open.

### Plugin settings pages 2026-11-23

The manifest regression covers unavailable optional pages and external or
traversing paths. A Linux linked-package test verifies that the page serves
resources from the link target and uses the same installed preference store as
the plugin runtime.

The opt-in desktop test invoked the plugin row's Settings callback directly
on Windows, Linux X11 and native Wayland. A package page loaded defaults in
the WebView, changed text, checkbox, integer, decimal and radio fields, and
received its structured value through the preferences bridge. The shared
runtime store saw the edits before the dialog closed, and the persisted JSON
matched after close. The test used isolated desktops and fresh stores.
The follow-up below covers pointer routing. Matched macOS sheet presentation
remains open.

Windows passed its locked workspace build, strict workspace Clippy, 908 Rust
tests and 78 Python tests. Linux passed strict workspace Clippy, 120
plugin-related tests and its locked application build. Strict Apple Silicon
workspace Clippy passed from Windows.

The standalone window regression passed on Windows, X11 and Wayland after
sharing the window shell. The applications loaded their two plugin windows,
retained the reopened page, applied Simple Mode content and exited normally.
The Windows and Linux executable hashes were
`3bb7c9974473f1c53e1818976572ea2b19094272bbb0a992ee77edf8bacfdcff` and
`d591596ff14d708b593a8c6bd761ec8305873883c73fcf55058473c841e7bd70`.

### Settings navigation and plugin form dismissal 2026-11-23

The native Windows test initially failed when it replaced a direct Settings
callback with pointer events. The category's keyboard focus handler consumed
the first press. The category and subsection rows now move focus from their
click handlers. The headless regression clicks History, selects Plugins and
verifies that the Settings button opens the row that declared a form.

The native desktop test passed after the fix on Windows, X11 and native
Wayland. It dispatched pointer events to the Settings controls, verified
edits in the real WebView, then selected General and checked the persisted
JSON. Windows passed its locked workspace build, strict Clippy, 909 Rust
tests and 78 Python tests. Linux passed its locked application build, strict
workspace Clippy and 120 plugin tests. Apple Silicon cross-target Clippy also
passed.

An isolated X11 run clicked Plugins and the installed plugin's Settings button
through the application windows. It verified form values after a process
restart and closed both player instances normally. The Linux executable
SHA-256 was `2412bfdf3876beb714df01622f15df1211e128306a5d77dec8d31fab89a4e5ea`.
The same run found that the General switch for grouping files still needed a
second click to toggle.

### First-click controls and focused widget checks 2026-11-23

Settings switches, choice rows and disclosures now give pointer handling to
their click areas, which also move keyboard focus. The same pattern applies
to the affected Welcome, Quick Settings, crop and screenshot controls. The
headless tests click the General grouping switch and disclosure, open Welcome
actions, and dispatch audio and subtitle commands. Space still toggles the
focused switch, and Return repeats the subtitle search.

The fast gate groups changes to these widget tests with the UI interaction and
pixel comparisons. The scope tests also verify that application source edits
include the app unit tests. The focused Windows run took 26.5 seconds including
linting, 54 widget tests and the software-rendered pixel comparison. The Windows
locked workspace gate and build passed, including 78 Python tests. All 58
native engine tests passed with null audio output. The native Windows plugin
settings test saved WebView form edits when switching panes on a private desktop.

Linux passed the locked application build, strict workspace Clippy and 120
plugin tests. On a private X11 desktop, the production app's grouping switch
read false before the first click, true after it and false after the second.
The plugin form reopened with saved values after restarting the player, and
both player processes exited normally. The Linux executable SHA-256 was
`fa5e6a9052655661a2dcd0306de521f2c32f3021ab6d1ff89757019bff923d42`. The
engine SHA-256 was
`84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`.
Apple Silicon cross-target Clippy passed. Native macOS interaction remains
unverified.

### Plugin console 2026-11-23

The QuickJS tests checked variadic logs, indented objects and arrays, dates,
symbols, null and undefined. Warnings and errors retained their levels and
used the first argument. A circular object produced a bounded fallback message
and the entry continued. The installed player and global entry points use
the same API. The application log follows Riina's existing whitespace and
redaction rules.

The Windows workspace gate and locked build passed. An isolated playback run
recorded DEBUG and ERROR from the player entry and WARN and INFO from the
global entry, then exited normally. The Windows executable SHA-256 was
`bfa9d48d3f3c243468a2af9b39c316be979b91db2572433d1684a89c2850ecfc`.

Linux passed strict workspace Clippy, the locked application build and 121
plugin tests. Isolated X11 playback recorded each of the four messages once per
launch, restored the saved Settings form on the second launch and closed both
player instances. The Linux executable and pinned engine SHA-256 values were
`33a93a58410024b67942be2bb107d67a8a5356bf410e68c2240a133efcdece8f` and
`84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`.
Strict Apple Silicon cross-target Clippy passed. The IINA Developer Tool
console and native macOS behavior remain open.

### Plugin Developer Tool 2026-11-23

The Plugin menu lists live player and global entries under Developer Tool.
Each console owns the window and transcript for one QuickJS entry. Commands
run on that entry's existing worker and use its execution limits and reviewed
permissions. Reopening the window keeps its transcript. Reloading the plugin
closes the previous console and exposes the new entry in the menu.

The runtime regression evaluated commands in separate player and global
entries, received leveled logs and a thrown exception, listed global names,
cleared the console, and confirmed the old console could no longer submit
commands after its entry was replaced.

Windows passed the workspace checks and the compact toolbar follow-up passed
the focused app and UI checks and locked workspace build. On a private desktop,
the native menu opened both named consoles. Their Run buttons sent commands
to separate live entries, which wrote `11` and `101` to the test package's
data directory. The player exited normally with both consoles open. The
executable SHA-256 was
`04935f8af8fcc2a870d49366f61bd422a2c18f6c1f1e6cf59ad89f1d5753c1bd`.

Linux passed strict workspace Clippy, 122 plugin tests and the locked
application build. An isolated X11 run evaluated commands through Ctrl+Enter
in both console windows. Reload closed the old windows, and the replacement
player entry evaluated with fresh state. The compact toolbar follow-up passed
the headless layout regression and the same X11 workflow. The final X11
executable SHA-256 was
`1ee23fa2991ab0f67cd9454e47bee978fccef19a2f4d098c021fbf9552045537`.
It used engine SHA-256
`84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`.
Strict Apple Silicon cross-target Clippy passed before the toolbar follow-up.
Expandable object inspection, transcript spacing and native macOS interaction
remain open.

#### Expandable results and command recall

The follow-up shows numbered commands and compact result rows. Array, object
and global previews capture members on the entry's existing worker. Previews
are shallow and capped at 100 members, with an omitted count when applicable.
New output preserves expanded rows. Up Arrow recalls commands from the current
transcript, and Clear History clears recall.

The grouped Windows source gate passed strict Clippy, 917 Rust tests including
the software-rendered pixel comparison, and 78 Python tests. The locked
workspace build passed. The runtime regression covers both entry scopes,
exception stacks, cyclic and sparse values, a throwing property getter,
global values and reload. The headless widget regression checks row spacing,
expansion, recall and the compact toolbar in the same run.

On a private Windows desktop, the native menu opened both consoles. Windows
UI Automation expanded an object and confirmed it stayed expanded after new
output. Commands reached their respective entries, and the exact player
process exited normally with both consoles open. The executable SHA-256 was
`f06eb5af7693861bf6420a72fa55347d79c2508dd04723b05fce6c6144ec76f0`.

Linux passed strict workspace Clippy, 123 focused plugin tests and the locked
application build. On isolated X11, a pointer click opened the object and
revealed `total: 11` and `nested: [Object]` immediately under its summary.
Up Arrow recalled the command and Ctrl+Enter returned `12`. The global entry
returned `101`. Reload closed both old tools and the replacement player entry
returned `11` with fresh state. The first synthetic close request timed out.
The rerun focused the playback window and synchronized delivery of the X11
close request. Both windows closed and the exact process exited normally.
The Linux executable and engine SHA-256 values were
`11e00b51d5feea0a325fb4725415c3af671ca542855afa2f0fe71463e47cb8c6` and
`84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`.
Strict Apple Silicon cross-target Clippy passed. Native macOS interaction and
matched console appearance remain open.

### Plugin application menu hierarchy 2026-11-23

The Plugin menu preserves each package's global and player item order, with
submenus, nested separators and disabled branches. It places contributions
after the fifth top-level item under More. Slint's menu provider supplies
the same tree to the native menu, the in-window menu and shortcut handling.
The runtime still dispatches leaf actions to the entry that contributed them.

The Windows workspace gate passed 918 Rust and 78 Python tests and the locked
build. The headless regression reached a deepest-level action through its
shortcut, tried a branch's shortcut, replaced the contribution model and
verified that removal retired the old shortcut. The existing console layout
and recall regression now runs in the 56-test widget batch used by UI-only
checks. The software-rendered pixel comparison passed in the workspace gate.

A private Windows desktop run checked the native Plugin submenu order, the
More subtree, a nested separator, a checked leaf and a disabled branch with
its disabled child. It invoked four native menu commands and verified receipts
from the correct player or global entry. The selected state persisted after
activation. The player exited normally. A second isolated run of the same
binary passed all ten playback, native-menu, fullscreen and shutdown checks.
The Windows executable SHA-256 was
`217c79894e0623da7cf184d296bc6d3d492f1e7b490b701772a34c2ce2033812`.

Linux passed strict workspace Clippy, 511 app unit tests, 53 widget tests and
the locked application build. On an isolated X11 desktop, pointer navigation
opened Global tools, Player tools and More and ran a leaf in each. Captures
showed the checkmark and nested separator. The player exited normally. The
Linux executable and engine SHA-256 values were
`049c100df270d6b0fa29c57d129851794c696a1db906597a2d0f87717bc54857` and
`84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`.
Strict Apple Silicon cross-target Clippy passed. Native Wayland and macOS
menu interaction and the matched macOS comparison remain open.

### Plugin menu shortcut conflicts 2026-11-23

The headless profile regression changed the active profile from IINA Default to
mpv Default while nested plugin menu items were present. It verified that the
newly free accelerator was restored, the other conflict stayed visible, and
unloading cleared the count. The grouped Windows app and UI gate passed strict
Clippy, 550 app unit tests, 56 interaction tests and the headless pixel check.

A private Windows player showed two conflicts at the top of its native Plugin
menu. Both actions remained selectable with their accelerators removed. An
unrelated accelerator was still displayed. A player action changed its
shortcut and the warning count dropped to one. The global action removed its
own menu item and the warning cleared. The exact player closed normally. The
locked workspace build's executable SHA-256 was
`c3d3ce4719b377e6eccb524d06012989249b7b3d011954d999594f74c0f36653`.

The locked Linux build passed strict workspace Clippy, 517 app tests and
53 interaction tests. On isolated X11 and native Wayland displays, Space
retained its playback action and F8 reached the nested plugin item. Both menu
captures included the conflict count. Both test players closed normally. The
Linux executable SHA-256 was
`1afabe50aa482a84161de3650a72ff609eef44d5d6b17c520d79f2d9bee0fb86`.
Strict Apple Silicon cross-target Clippy passed. Native macOS interaction and
the matched Plugin menu remain open.

### Multiple native Windows players 2026-11-23

The Windows application owns the native players opened from its windows.
Each frame retains its own engine and playback state. New-window actions use
the application's duplicate policy. Close releases one frame and Quit releases
all remaining frames. The Windows process exits after its last player closes.

The locked Windows workspace build passed, along with strict Clippy, 918 Rust
tests and 78 Python tests. On a private desktop, the native Open in New Window
menu and file picker opened a second video in the same process. The first
video resumed while the second stayed paused. Closing the first left the
second open with quit-on-last enabled. Opening the second file again from a
third player reused the second frame with duplicates disabled. Quit closed
both remaining players. In a separate launch, closing the sole frame exited
normally and left no replacement process.

The same binary passed the native Plugin menu action checks and the ten
private-desktop playback, fullscreen, menu and shutdown checks in 9.295 s.
The executable SHA-256 was
`0c5520fe8411829c651e42a298534232e96d4a6754ff6a366cc88a668ac8a596`.
Application-level global plugin entries and plugin-managed player creation
remain open.

### Application-wide plugin entries 2026-11-23

The application owns one global realm per enabled package. Player realms stay
with their playback sessions. The headless multi-player regression exercises
shared state, both directions of messaging, global menu actions, window close,
reload, update suspension and reactivation. An early-start test covers package
activation while a player is initializing.

On a private Windows desktop, opening a second player left both videos in one
process. The global menu incremented one counter from either player and both
player realms received the broadcasts. The same Developer Tool and standalone
WebView opened from both menus. The WebView answered a page message. Closing
its opening player preserved both auxiliary windows and the surviving player
received the next count. Duplicate detection, application Quit and shutdown
after closing the last frame passed. The exact test processes exited normally.

Windows passed the locked workspace build, strict Clippy, 919 Rust tests and
78 Python tests. The Rust suite included the headless Windows player and Settings
pixel comparisons. The same executable passed all ten private-desktop playback,
menu and fullscreen checks in 9.074 s. Its SHA-256 was
`86484b8d8a5b990e9316fcb9cb9a9fc072ded54efef6bde2dfbf806140337a60`.

Linux passed strict workspace Clippy, 512 app tests, 53 interaction tests and the
locked application build. Its first run exposed a race between package activation
and player registration. Registering the player before exposing its host handle
resolved the failure. An isolated X11 desktop opened Global tools, Player tools
and More, dispatched their leaf actions and closed the exact test player.
Strict Apple Silicon cross-target Clippy also passed.

Plugin-managed player creation and the pinned message routing rules remain
open. The native Windows check used an isolated desktop. macOS runtime and
matched interface evidence remain open.

### Plugin playlist context menus 2026-11-23

The headless player test sent a right click to a playlist row and checked
its stable token and window coordinates. The plugin host test checked
zero-based selections, nested items, separators, checked and disabled states,
player and global entry boundaries, and action delivery. It exercised rejection
of stale requests and replayed commands in the same test session.

On an isolated Windows desktop, UI Automation opened the playlist, and a
right click on the file row delivered `[0]` to the builder. The native popup
contained the contributed title. Posted input on the inactive desktop did
not select that item, so native selection still needs interactive verification.
The test player exited normally. The Windows executable SHA-256 was
`0cb70e2b89e00fdfefe22507423ffab5044e022dae1b5e818acc05cc82bf8ff4`.

### Plugin-managed players 2026-11-23

The grouped host regression covers denied media access, numeric IDs, messages
queued during creation, ordinary player labels, managed broadcasts, child
labels, selective plugin loading and controller retirement. It exercises
reload and update suspension on the same host fixture.
The headless player callback group also checks that an idle managed window
appears during the first load and stays hidden after a later explicit hide.

On a private Windows desktop, the controller opened a paused video and created
an idle player in the same process. Both children received numeric messages
queued during startup. The ordinary player received a string-addressed reply.
The idle child opened through its own core API, and both children received a
broadcast. Closing one child preserved the other. Reload retired the surviving
child and left the ordinary player open. Closing that player exited the exact
process with no replacement. The same executable passed ten private-desktop
playback, menu and fullscreen checks in 9.225 s. Its SHA-256 was
`b58586716de1802933ae5aa40a4179969f648fb9f93b68c362e3be247680c9d2`.

An isolated Linux X11 run verified all three message routes, paused playback
in both children, and independent close behavior. The locked Linux application
build, strict Clippy, 512 app tests and 53 interaction tests passed. Windows
passed the locked workspace build, strict Clippy, 919 Rust tests and 78 Python
tests. The pinned null-output engine passed all 58 native tests in 11.20 s.
Strict Apple Silicon cross-target Clippy passed. Native macOS and managed-player
Wayland interaction remain unverified.

### Shared plugin overlay presentation 2026-11-23

Both Windows renderers loaded a confined test page and switched to Simple
Mode on a private desktop. The WebViews reported the expected opacity, content
and styles. Both documents emitted their load events and returned messages to
the plugin. Each player exited normally. The same binary passed the ten
playback, fullscreen, menu and shutdown checks in 9.215 s. The Windows SHA-256
was `5f5a9e818ae71ffa1e6033c207e25d1ac70dbc59c0de36fb5ae0a3e1ce8c6933`.

The headless tests cover stale document completion, stale replies after plugin
reload and hit-test invalidation after a cursor move. The Windows source gate
passed strict Clippy, 922 Rust tests and 78 Python tests. The failed menu callback
from the first run reproduced in isolation. The callback passed with a 512 KiB
QuickJS stack budget, which includes native host frames. The private desktop
rejected full-screen capture, so pixel and physical pointer evidence remains
open.

Strict Apple Silicon cross-target Clippy passed. The locked Linux build,
513 app tests and 53 interaction tests passed. On X11 and Wayland, the shared
page bridge preserved independent player and global standalone WebViews,
including close, reopen and Simple Mode while paused. Native macOS overlay
interaction and Linux overlay presentation remain open.

### Linux plugin overlay composition 2026-11-23

The Windows workspace build and source gate passed 922 Rust tests, including
the headless interaction and pixel checks, and 78 Python tests. The pinned
null-output engine passed all 58 native tests in 11.51 s. Both Windows renderers
loaded the packaged and Simple Mode overlay documents on a private desktop.
Each document reported its expected content and delivered messages to the
plugin. Both test players exited normally, leaving no Riina process. The
Windows binary SHA-256 was
`b02d9f317c7e0f13e29b91311935da6a3218d53904c73e20f7a4b471f99d5e3e`.
The private desktop denied full-screen capture.

The same locked Linux x64 build passed on a private Xvfb display and a native
Wayland Sway compositor under Ubuntu 26.04 in WSL. Both runs captured the
1280 × 800 desktop with the isolated video paused and verified the overlay's
translucency, color changes after a trusted click, resizing and Simple Mode.
Clicking the non-clickable Simple Mode content resumed playback. Both runs
closed the exact player normally and left no Riina process. The application
and libmpv SHA-256 values were
`be2889db0d76679fa7bb97e73eadad1456ec9729d1820a848e3ddf4a7a896517`
and `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`.

Linux strict workspace Clippy, 516 app tests and 53 headless interaction tests
passed. The Cairo conversion test checks transparent pixels, alpha, row padding
and unchanged-frame detection without starting a display. Strict Apple Silicon
cross-target Clippy passed. Native macOS overlay interaction remains unverified.

The locked Windows workspace build, strict Clippy, 883 Rust tests and 78 Python
tests passed. Linux x64 passed the locked application build, strict workspace
Clippy and 844 Rust tests. Strict Apple Silicon workspace Clippy passed from
Windows. The native popup presentation is implemented for Windows playlist
sidebar rows. Blank-space menus, Music Mode and popup presentation on Linux
and macOS remain open.

The follow-up reused the same headless widget and engine-recording tests to
cover clicks on rows and empty space in the sidebar and Music Mode, and the
Add URL action. Invalid URLs produced no engine command. A valid URL sent
an append command to the current session without replacing playback. A
player-realm builder also received an empty index list in the host test.

Three isolated Windows sessions opened the sidebar below its first row,
a Music Mode row, and the blank space below that row. The plugin received
`[]`, `[0]`, and `[]` respectively. Each native popup contained the contributed
item and Add URL. The player exited normally after the menu was dismissed
in each session. The Windows executable SHA-256 was
`1da782a2840e0302c18562f43bcb97900366f550acf4dcc14902454a02e8be1a`.

The locked Windows workspace build, strict Clippy, 883 Rust tests and 78
Python tests passed. Linux x64 passed the locked application build, strict
workspace Clippy and 844 Rust tests. Strict Apple Silicon workspace Clippy
covered the new AppKit adapter from Windows. AppKit linking and desktop
verification, interactive Windows popup selection, and plugin popup
presentation on Linux remain open.

### X11 plugin playlist menus 2026-11-23

The shared playlist request identifies the current surface and row tokens,
then asks player entries to build their menus. X11 presents the resulting tree
with GTK on the owning Winit window. Selection returns to the shared action
handler and rechecks the request generation, surface and playlist order.
Closing the player invalidates pending requests and dismisses its menu.

An isolated X11 run opened the sidebar's blank-space menu, hovered through two
submenus, and clicked a checked plugin item. It received an empty selection
array. A row right-click sent index `0`, and Escape dismissed its menu. In
Music Mode, the row and blank-space menus sent `[0]` and `[]` respectively.
These checks passed with the default video-surface right-click action and with
that action disabled. The player exited normally with the last menu open.

The Windows workspace checks passed before the close-time invalidation change.
The final code passed the focused Windows app gate, which included 54 widget
tests, and the locked workspace build. Strict Apple Silicon cross-target
Clippy passed. Linux passed the locked application build, strict workspace
Clippy and 121 plugin tests. The tested executable SHA-256 was
`dc69fefeb46d3676285c1510e8f9e54d27c3e4a7886f069e84a83f96de3d1c80`
with engine SHA-256
`84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`.
Wayland plugin menus and native macOS desktop verification remain open.

### Wayland plugin playlist menus 2026-11-23

Wayland uses the shared playlist request and action validation. The player
hosts the contributed menu, with checked and disabled items and a separate
panel for each open submenu. Menu bounds are clamped to the client and
keyboard navigation skips separators and disabled items. The menu can
overlap its parent in a narrow Music Mode window, where Left Arrow returns
to the parent.

The native test exposed a conflict between submenu navigation and the
player's seek shortcuts. Slint processes menu-bar shortcuts before the
focused widget. The player suspends those shortcuts while the playlist popup
is open. The regression verifies that the arrow keys navigate the popup
and resume seeking after it closes.

The Windows workspace checks and locked build passed, including the headless
narrow-window keyboard regression, the 54 existing widget tests and the
software-rendered pixel comparison. A separate Windows playback run loaded both
plugin scopes and exited normally. Its executable SHA-256 was
`c510644debf4f54c3debf056546bd039979cc7fda54b8e7e4a9dc5fbb2ddfb31`.
Strict Apple Silicon cross-target Clippy passed.

The final Linux application passed the locked build and strict workspace
Clippy. On an isolated Sway compositor with XWayland disabled, pointer and
keyboard input both selected a checked item two submenus deep. The sidebar
and Music Mode each delivered `[0]` for a row and `[]` for blank space. Escape
and an outside click dismissed open menus. The player exited normally with
its last menu still open. The same executable also passed the native X11
sidebar and Music Mode popup sweep.

The tested Linux executable SHA-256 was
`e1c720707fc67baf6ec7c19c7546c2f68afe356f04ad135c36ea5c8cab5373cf`
with engine SHA-256
`84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`.

### Plugin mpv property reads 2026-11-23

The existing native observation test also reads the engine version before
loading media, then reads the paused flag, duration, path and track list.
It checks that a missing property returns no value. The plugin host test
covers the four JavaScript defaults and the absence of the player API from
global entries.

In isolated Windows and Linux X11 sessions, a player plugin read the real
mpv version during entry evaluation. During playback of the five-second AVI
it read pause, duration, source path, and the video and audio tracks. A missing
property returned `false`, `0`, `null`, and `null` through the four getters.
Both application processes exited normally. The Windows executable SHA-256
was `67f10fd6208d7c8f6e2c0e437712928810896dd61c6ee5f8f5a79593ae3b9513`
with libmpv SHA-256
`a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`.
The Linux executable SHA-256 was
`9fb5e6262425a3f268b29fb30cba6ee980c5cbafa2f624531d70175d3be0bbcb`.
It used the rebuilt libmpv recorded in the Linux tone-mapping verification.

Windows passed the locked workspace build, strict Clippy, 883 Rust tests,
78 Python tests and all 57 null-output native tests. Linux x64 passed the
locked application build, strict workspace Clippy, 844 Rust tests and all 57
null-output native tests with the provisioned runtime libraries. Strict
Apple Silicon workspace Clippy passed from Windows. macOS playback and the
remaining mpv plugin methods still need verification.

### Plugin mpv property writes 2026-11-23

The native observation test now writes a number, flag, string and language
list and reads each result back. It also checks reply errors and volume
writes while boost is enabled and after it is switched off. The policy test
checks that network options require a separate grant and that scripts and
the IPC server remain under application control.

Isolated Windows and Linux X11 sessions used a plugin with a reviewed
filesystem grant. It changed speed, mute, looping and the language list,
and added a local subtitle path to the external file list. The same plugin
was denied script settings, direct volume-range changes, unreviewed
network options and a remote subtitle URL. An initial Linux run exposed
that its libmpv accepted a direct 150% write with a 100% maximum. After the
worker enforced the active preference range on writes, both platforms
reported 100% and exited normally.

The Windows executable SHA-256 was
`81bfba3385859d5ced16c170f9bf687fd1b1a14fd880683436249e909de95d42`.
The Linux executable SHA-256 was
`de82e8a2ea1c4b2b0b2f47926680fc7b2ca6866f3b06526878a114369666e192`.
Both sessions used the native libraries recorded in the property-read
verification above.

Windows passed the locked workspace build, strict Clippy, 884 Rust tests,
78 Python tests and all 57 null-output native tests. Linux x64 passed the
locked application build, strict workspace Clippy, 845 Rust tests and all
57 null-output native tests. The Linux native batch reused its harness
from the workspace tests with the same Cargo target. Strict Apple Silicon
workspace Clippy passed from Windows.

### Plugin mpv commands 2026-11-23

The command-plan test and native suite cover literal arguments, acknowledged
playback commands and the active volume range. The plugin policy test rejects
unreviewed media loads, process execution, NUL arguments and unsupported
Quit forms.

On isolated Windows and Linux X11 desktops, a plugin appended a second AVI
using its reviewed filesystem grant and read the updated native playlist
immediately. It sought to two seconds and selected the second file. Both
players were paused when the plugin received the second file's loaded
notification. The test also checked that punctuation in a text argument did
not alter playback and that a 150% volume request remained at 100% with
boost off. Both players exited normally after the plugin called
`iina.mpv.command("quit")`.

The Windows executable SHA-256 was
`f99f22fad657a56671f291bccb27861823e590b2d2a3a58f970be97d04fda045`.
The Linux executable SHA-256 was
`d8aabe3b0660db8b5705e9600a5c91b686db4dc5a68546c9d0aa315aca640709`.
Both used the native libraries recorded in the property-read verification.

Windows passed the locked workspace build, strict Clippy, 885 Rust tests,
78 Python tests and all 57 null-output native tests. Linux x64 passed the
locked application build, strict workspace Clippy, 846 Rust tests and all
57 null-output native tests. Strict Apple Silicon workspace Clippy passed
from Windows. macOS playback, native rendering interactions and the
remaining plugin command forms still need verification.

### Plugin mpv hooks 2026-11-23

The native hook regression covers priority and registration order, live property
reads during an active hook, repeated continuation and release on plugin unload.
The plugin-host regression queues the initial media callback before the host starts
and checks that both configured entries have initialized when it runs. A pending
hook has a 15-second playback deadline.

On isolated Windows and Linux X11 desktops, a deliberately delayed entry still
received the first file's `on_load` hook. A second AVI exercised synchronous return,
async continuation, a thrown exception and a rejected promise in native priority
order. `mpv.hook` reached the event listener, and `iina.file-loaded` arrived after
the complete hook sequence. Both players exited normally through the plugin Quit
command.

The Windows executable SHA-256 was
`bcac0960dac38cca91821b6eb45cc444b08ceda3f208a534182bae9e970b6591`.
The Linux executable SHA-256 was
`82e380c35d63195cb54b10a5f2edc1d8f97c27d72d8be4e13042c7f01cf8fd07`.
Both used the pinned native libraries recorded in the property-read verification.

Windows passed the locked workspace build, strict Clippy, 885 Rust tests,
78 Python tests and all 58 null-output native tests. Linux x64 passed the locked
application build, strict workspace Clippy, 846 Rust tests and all 58 null-output
native tests. Strict Apple Silicon workspace Clippy passed from Windows. Native
macOS playback still needs verification.

### Plugin WebSocket servers 2026-11-23

The realm regression uses real TCP sockets and WebSocket clients. It covers
separate permission review, bind failures, duplicate startup, UTF-8 and
non-UTF-8 messages, typed arrays, ping/pong, send completion, unknown connection
IDs, connection callback order, same-port replacement and realm shutdown.

On isolated Windows and Linux X11 desktops, the player loaded a test plugin
with a reviewed listener grant. A localhost client completed a WebSocket
handshake, sent UTF-8 text and received the echoed bytes in a binary frame.
The plugin saw connection readiness and send completion. Both player processes
exited normally through the plugin Quit command.

The Windows executable SHA-256 was
`27b94580c6feafe35b53d5fecf6eea7c4c8a1b547c67c3361d6461871e16aa9b`.
The Linux executable SHA-256 was
`8cf741d5b84af55a88e9cc30c794901db58fa2debad692788abadb8e16969ce7`.
Both used the pinned native libraries recorded in the property-read verification.

Windows passed a locked workspace build, strict Clippy, 888 Rust tests,
78 Python tests and 58 native playback tests. Linux x64 passed a locked app
build, strict workspace Clippy, 849 Rust tests and 58 native playback tests.
Strict Apple Silicon workspace Clippy passed from Windows. Windows packaging
generated the notices for all 431 Rust dependencies. Native macOS playback
and Network.framework-specific event timing remain unverified.

### Plugin subtitle providers 2026-11-23

Manifest tests cover provider names, stable IDs and malformed declarations.
The QuickJS test exercises async search and download, keeps each result's opaque
data in its owning realm, and checks the custom-provider sentinel, aging results,
and denied file paths. The playback plan test checks that a download for a prior
media generation issues no subtitle command.

Isolated Windows and Linux X11 players loaded a test provider from the saved
provider preference. Using a 120-second local AVI derived from the checked-in
frame fixture, each player automatically searched once and attached the single
returned subtitle. In a second run per platform, the provider returned two
items. Selecting the first row and activating Download attached that item's
subtitle. The Windows chooser was exercised at 300% display scaling. The
test plugin verified the attached track through libmpv and closed the exact
player process normally.

The Windows executable SHA-256 was
`4dc4fa912c21aeaa23a856701f78ad49bc8b68910b2ef16a0735393501e5f834`.
The Linux executable SHA-256 was
`f80c265a7f5b7120f65872fc46d275bb7d72e21260e9a59bedb2ae4ec7867fac`.
Both used the pinned native libraries recorded in the property-read verification.

Windows passed the locked workspace build, strict Clippy, 891 Rust tests,
78 Python tests and 58 native playback tests. A follow-up batch of 48 subtitle
tests also passed, including the chooser's row selection and download actions.
Linux x64 passed the locked app build, strict workspace Clippy, 852 Rust tests
and 58 native playback tests. Strict Apple Silicon workspace Clippy passed from
Windows. Native macOS playback, matched chooser pixels and third-party provider
conformance remain open.

### Plugin input 2026-11-23

QuickJS tests cover listener priority, consumption, replacement, removal and
player isolation. They also exercise reading the updated key profile from an
active realm. Headless player tests exercise synchronous profile publication
before the event loop, key delivery around the normal binding, dialog protection,
handled mouse-up and the normal click path.

An isolated Windows player used the saved pause-on-open and click-to-pause
settings. A plugin received F9 press and release as well as left-button press,
drag and release. It consumed mouse-up and confirmed playback stayed paused.
The test player closed normally on the private desktop. Executable SHA-256
`16c76af3ee8646c69c531ecf9e71b871ce1a214ba55074515230a17f0868cdf1`.
The isolated Linux X11 player passed the same workflow and confirmed that its
plugin could read the Space binding during entry initialization. It also
closed normally. Executable SHA-256
`355693ed9394b8559b6814773f6f5cb299e904dfe05eaa3229455e853d3f6d59`.
Both tests used the pinned libmpv libraries recorded under the property-read checks.

The first batch passed 857 workspace Rust tests on Linux x64 and 58 native
playback tests on each platform. After the startup profile fix, Windows passed
the locked workspace build, strict Clippy, 896 workspace Rust tests and 78
Python tests. Linux x64 passed the locked application build, strict workspace
Clippy and 109 plugin-related tests. Strict Apple Silicon workspace Clippy
passed from Windows. Native macOS input, pressure-sensitive devices, native-menu
shortcuts and key sequences remain open.

### Plugin utilities 2026-11-23

The utility regressions check grant review, private path containment, credential
namespacing, picker selection and cancellation, independent stdout and stderr
delivery, nonzero exit status, missing helpers, cancellation and the output cap.
The launcher runs native programs under the user's account with a limited
environment and a direct argument vector.

An isolated Windows player ran a reviewed helper, compared streamed output to
the resolved result and returned cancellation from its native file picker. An
isolated Linux X11 player passed spaces, an ampersand and Unicode as literal
arguments, confirmed a nonzero exit and received the numeric missing-binary
error. Both players stayed paused and closed normally. The Windows executable
SHA-256 was `1198520cbb3e2322ebbcae53284dbd9e78c1a52867f2939dc93b28fda9672cb3`.
The Linux executable SHA-256 was
`c67bc52bad4757f4006f49dc64198def97c840b1c94396ffdb28b82794a41957`.
Both tests used the pinned libmpv libraries recorded under the property-read checks.

Windows passed the locked workspace build, strict Clippy, 901 Rust tests and 78
Python tests. Linux x64 passed the locked application build, strict workspace
Clippy and 114 plugin-related tests. Both platforms passed 58 native playback
tests. Strict Apple Silicon workspace Clippy passed from Windows. Native
credential-store round trips, live file selection and native macOS utility
behavior remain open.

### Plugin confirmations and text prompts 2026-11-23

QuickJS tests exercised startup confirmations, empty and Unicode answers,
cancellation, and dropping a realm with a pending prompt. A host shutdown test
closed the plugin host during startup while the interaction was still pending.
The headless Slint test used the actual prompt controls to enter text, submit
with Enter and cancel with Escape.

The isolated Windows player left a plugin's startup confirmation open beyond
the three-second initialization watchdog. The plugin accepted the confirmation,
read typed text, received cancellation from a second prompt and observed the
paused clip load after its entry resumed. Windows executable SHA-256
`6eb3040d5a40bcef8c99757904ec4d27201f641ec0e4e64ac1e056a39e23f6b8`.
An isolated Linux X11 player passed the same confirmation, typed response and
cancellation sequence. Linux executable SHA-256
`9cfb95eff6be9f209bce2d5d0554d234dbe342d38e57f796e6af81d067932541`.
Both players closed normally and used the pinned libmpv libraries.

A Windows test stored a synthetic credential through the utility API, read it
from a new realm of the same plugin, verified isolation from a second plugin
and deleted the entry. Windows passed its locked workspace build, strict Clippy,
905 Rust tests and 78 Python tests. Linux x64 passed its locked application build,
strict workspace Clippy and 117 plugin-related tests. Both platforms passed 58
native playback tests. Apple Silicon strict workspace Clippy passed from Windows.
Native macOS interaction and Linux and macOS credential-store round trips remain
open.

### Standalone plugin windows 2026-11-23

QuickJS tests exercised distinct player and global documents, window properties,
confined paths, stale message rejection, close state and realm retirement. The
protocol tests checked that each window uses a distinct origin and that similar
hostnames cannot pass the origin check.

On an isolated Windows desktop, two native WebViews in the same Riina process
exchanged messages with their respective player and global entries. Closing
and reopening the player entry's window preserved the page's counter. The
player then switched to Simple Mode, and the page reported the applied CSS and
markup. The clip remained paused throughout the test. Quit closed the exact
Riina process normally while both plugin windows were open.

The Windows application SHA-256 was
`0f06701a54b257c972fc2ea752da151d39ffed20d8f30ded977309f707a9abd1`.
The pinned libmpv DLL SHA-256 was
`a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`.

The isolated Linux X11 check passed the same two-window messaging, native
close and reopen, Simple Mode styling and normal shutdown sequence. The Linux
application SHA-256 was
`5dbb4a5dabc80b03e62ef86dd9c8693c1d3f8ae38c662556f13b77f78245c3a8`.
The pinned libmpv shared library SHA-256 was
`84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`.

The same Linux build passed the standalone lifecycle on Sway with XWayland
disabled. The isolated mount namespace hid WSL's detection markers because
Slint selects X11 when it detects WSL. The compositor sent a native close to
the player plugin window. Reopening kept its page counter, the new Simple Mode
document reported its style and markup, and Riina quit normally.

Windows passed its locked workspace build, strict workspace Clippy, 907 Rust
tests, 78 Python tests and 58 native null-output playback cases. Linux x64
passed strict workspace Clippy, 119 plugin-related tests and its locked
application build, and 58 native null-output playback cases. Strict Apple
Silicon workspace Clippy passed from Windows. Native macOS WebView behavior and
matched window geometry remain open.

### Plugin WebView navigation and close shortcuts 2026-11-23

On a private Windows desktop, the overlay and sidebar each sent a message from
their first package page. The executable from `fefc415` received no messages
after loading the second pages. The updated executable received messages from
both pages in each WebView and exited normally. It also passed the separate
standalone reopen and Simple Mode sequence. The updated executable SHA-256 was
`c05cabdd4b9f6b9da7d49feda7599a5b6b8afb0f7bba2a1c131af08ee3b7894e`.

On isolated Linux X11 and native Wayland, Ctrl+W closed the focused standalone
window. Reopening kept the page counter, Simple Mode applied the requested style
and markup, and the fixture stayed paused. Riina quit normally. The Linux
executable SHA-256 was
`94c860d49e7c60a3716aa349a21a92a3ce8cb24f95b5b4f18ec21ede20ab6497`.
Both platforms used the same pinned engines as the preceding test batch.

Windows passed its locked workspace build, strict workspace Clippy, 907 Rust
tests and 78 Python tests. Linux passed its locked application build, strict
workspace Clippy and 119 plugin tests. Strict Apple Silicon workspace Clippy
passed from Windows.

### Plugin sidebar manifest discovery 2026-10-14

Manifest tests cover bounded localized labels. Runtime tests cover confined
documents, messages, visibility, late activation and lifecycle delivery. A Windows
smoke displayed a package-owned sidebar page.

On the private Linux X11 display, the `63dfb72` executable displayed a local
plugin page using WebKitGTK. The page sent a readiness token to the plugin, and
the plugin's reply changed the page background. The full desktop capture
contained 16,321 pixels of the reply color. A window-manager close request
ended the player and its WebKit helpers. GTK logged frame-clock warnings.
Wayland embedding and native macOS plugin behavior remain unverified.

At `55fe191`, the startup-enabled X11 sidebar again completed the message
round trip and the window-manager close ended the player. In a separate
920-pixel-wide player, enabling the same package through Reload All Plugins
opened the sidebar during playback, but its WebKit surface stayed black.
The same late-load trial at `63dfb72` showed the black surface too. Both
players closed normally.

The X11 window tree isolated the late-load failure at `55fe191`. In the
920-pixel-wide player, the sidebar container was 336 × 417 and its WebKit child
stayed at 1 × 1. Resizing the player allocated the child and revealed the page.
A sidebar loaded at startup resized correctly to the same wide player size.
Forcing WebKitGTK's shared-memory transport did not alter the late-load result.
The control at `0ba7173` reproduced the black WebKit child.

Starting the child with the current viewport at `7b0ce17` restored rendering
while playback continued. At `a6c1062`, replaying the allocation after GTK
shows the child matched the 336 × 417 sidebar on both sides of the player.
Both sessions opened a plugin during playback, completed its bidirectional
message exchange, removed the native child on disable, and reopened it
without resizing the player. Both players and their WebKit helpers exited.
The Linux executable SHA-256 was
`a9e8939d6a47e17fbf541d0959e6c57840cb9c734525b23ad322ed74c396863c`.

With focus in a plugin text field, `a6c1062` accepted typing but Ctrl+Q left
the player open. At `0dc5222`, the field still accepted typing, Ctrl+Shift+Q
left the player open, and Ctrl+Q exited normally through the application's
Quit action. A separate run opened two players in one process. The second
player's plugin text field accepted a bare Q key, and Ctrl+Q closed both
players and exited normally. The Linux executable SHA-256 was
`f6ed04be4c8bec1404f21ff8695e84a1b24836a5165cf0249d8a16bbf8aa1997`.

### X11 sidebar menu shortcuts 2026-11-23

With two players open at `98993b8`, the focused plugin field accepted typing
and Ctrl+A, and Ctrl+Q exited normally. Ctrl+, did not open Settings, and
Ctrl+H left both players visible.

The Linux adapter now forwards fixed menu shortcuts to the player that owns
the WebView. The WebView retains text editing shortcuts. Jump To and Open URL
temporarily hide the native WebView while the player displays its entry dialog.
In the first shortcut build, Ctrl+W left the player's window visible. Slint
holds an extra reference until `hide()` runs. An intermediate build hid the
window and exposed an X11 `BadWindow` error during GTK child teardown. The
close paths now notify the plugin, release its sidebar before the parent
window, and clear the borrowed GL frame before asking Slint to hide the player.
The X11 presenter waits for GTK's queued child requests to finish before
releasing the parent. [GDK display synchronization](https://docs.gtk.org/gdk3/method.Display.sync.html)

The verified X11 build opened Settings, Playback History and both filter
windows from a focused plugin field. Ctrl+M minimized only the owning player,
and Ctrl+H minimized both players and Settings. Jump To and Open URL accepted
Escape and restored the plugin page and its text. The native new-player picker
canceled and reopened, then loaded another fixture. Both Ctrl+W and a window
manager close left the other player running. Ctrl+Q then exited normally.
The plugin recorded one `iina.window-will-close` event per player. The Linux
executable SHA-256 was
`53751550012453736175b5b6a379e41588826d32ca46303d2eff0c28a36f1cf1`.

Strict workspace Clippy, the locked Linux application build and all 831 Linux
workspace tests passed. The Windows `cargo xtask check` passed 868 workspace
tests and 78 Python tests. The pinned Windows `cargo xtask native` run passed
all 55 engine cases with null audio output.

### Wayland plugin sidebar 2026-11-23

The locked Linux build passed strict workspace Clippy, 517 app tests and 54
interaction tests. The shared headless regression checks that Space reaches
the focused sidebar and resumes its usual playback action after focus returns
to the player. The corresponding Windows gate passed 550 app tests, 57
interaction tests, the headless pixel check and 78 Python tests. Strict Apple
Silicon cross-target Clippy passed.

On isolated Ubuntu 26.04 displays, X11 and native Wayland each loaded a plugin
sidebar beside paused video and exchanged messages with its player entry.
Both received trusted clicks and typed text, moved between browser fields with
Tab, and kept Space in the focused text field. Resizing changed the browser
viewport. Hiding and reopening retained the fields. On Wayland, Ctrl+, opened
Settings from browser focus and Settings closed separately. Both players
closed normally. On X11, the browser received the wheel and scrolled. In the
Wayland run, GTK received the routed wheel event but the page did not scroll
or report a wheel event. Native input methods and accessibility remain open.
The same build passed the Wayland video overlay checks for blending, live style
changes, resizing, Simple Mode, click-through and normal shutdown.
The Linux executable SHA-256 was
`d4893b0c458e0bc88a2476e798e7a3792e13b27eb6f6afe6331cea6f770530d3`.

The locked Windows workspace build opened its native sidebar and returned
the plugin message on a private desktop. The exact player exited normally.
Its SHA-256 was
`de8f0647a9480a89f2eb4443adf10fdb0cd5196cbade0a012808151cbed27262`.
Native macOS interaction remains unverified.

### Plugin sidebar document lifecycle 2026-11-23

The host regression verified that a retired sidebar cannot send a delayed
reply to a reloaded plugin, and that the current sidebar can still reply.
The combined Windows gate passed 926 workspace tests and 78 Python tests,
including the Windows headless pixel comparison. Linux passed strict
workspace Clippy and the app and widget test groups.
On isolated Ubuntu 26.04 X11 and Wayland displays, the sidebar exchanged
messages with the player, retained form text when hidden and reopened, and
loaded a replacement package document. The replacement received its own
queued message while the original video stayed open and paused. The X11
scenario also verified wheel scrolling. Both players closed normally.
The tested Linux executable SHA-256 was
`c06ab0f391506d47a759e1a4135715ceb88847cebd38adee8be2d00235999f6f`.

On a private Windows desktop, the sidebar opened and returned the player's
message before the exact player process exited normally. The tested Windows
executable SHA-256 was
`043dda75907de0fde0a862d8d1d61a21fe0a6e979681a5dac26b24cab801d6ec`.
Wayland wheel scrolling and native macOS interaction remain open.

### IINA plugin preferences import 2026-11-23

The Windows workspace gate passed 927 Rust tests and 78 Python tests.
The regression covered XML values in QuickJS player and global entries,
binary values, case-sensitive package identity, and merge-on-save.
Apple Silicon cross-target Clippy passed. The Windows dependency inventory
included the original MIT notice from the locked parser crate.
On a private Windows desktop, the native Settings form displayed the
imported value, applied changes, and switched panes. The saved JSON
retained an untouched setting and the original property list remained
byte-for-byte intact. The test process exited normally. Its SHA-256 was
`74a9f32f00d26c02568c45db5cb8ada7dfbc1ec652c9c43544f5bbc43054de57`.
Linux passed a locked application build, strict workspace Clippy, and
889 workspace tests. The native
Settings form check also passed on isolated X11 and Wayland desktops.
Both used test executable SHA-256
`d884156f56dadab4ec15fb54b78d5506f876cc34611e83c3d19cfe3a05bbfb85`.
Native macOS Settings remains unverified.

### Plugin package removal and development links 2026-11-23

The Windows app and UI gate passed 553 app tests, 57 widget tests, the
software pixel comparison, and the Settings navigation checks. Linux passed
strict workspace Clippy, a locked application build, 520 app tests and 54
widget tests. The lifecycle regression starts installed and development
packages together, retires the installed package, and checks the other
package, grants, enabled state and retained data. Strict Apple Silicon
cross-target Clippy passed.

On isolated X11, the Settings actions menu opened during paused playback.
A controlled confirmation helper returned Cancel and then Yes in two visits.
The first visit preserved the installed folder. The second removed it, stopped
its global and player entries, kept its data, and left the linked development
project running. The exact player exited normally. The executable SHA-256 was
`fb2f0399fc78a493de28c00cca7c080ad590f1da618a2e97ef5b8c3ef77203d6`.
An isolated Windows launch verified the installed and linked development
entries could start together. Native confirmation and menu input on Windows
and macOS remain open.

### Plugin information and help 2026-11-23

The full Windows workspace gate passed, including strict Clippy, 553 app
tests, 271 core tests, 57 widget tests, the software pixel comparison and
Settings navigation. The manifest regression covers bundled documentation,
missing and out-of-package paths, and validated web URLs. All 58 pinned
libmpv null-output tests and strict Apple Silicon cross-target Clippy passed.

Linux also passed strict workspace Clippy, 520 app tests, 259 core tests and
54 widget tests. The isolated X11 session opened plugin information during
paused playback. Help rendered bundled CSS, followed a relative link, and
loaded an HTTP document from a loopback server. Neither page exposed
`window.iina`. Closing Settings also closed its Help window, and the player
exited normally. The executable SHA-256 was
`53c30d8468b39bec0876e67add1ca4ecbaa1c58178fc44726f1d4c5802e590c0`.
Native Windows and macOS Help windows and live third-party repository updates
remain unverified.

### Playlist row reordering 2026-11-23

The pinned IINA MiniPlayer hosts the main window's playlist view. Riina's
sidebar and Music Mode now share row drag handling, insertion geometry and
edge scrolling while retaining their own visual presentations.

The full Windows workspace gate passed, including 553 app tests, 59 widget
tests and the software pixel comparison. The two drag regressions exercise
scrolling in both directions with a simulated clock, then verify release and
pointer cancellation. All 58 pinned libmpv null-output tests passed.

The locked Linux build opened 70 sibling video entries on isolated X11 and
kept playback paused. A stationary edge drag moved the first sidebar entry
to row 33 and the first Music Mode entry to row 16. Both moves occurred on
release and preserved the other entries' order, as observed through the
player's local mpv socket. The test instance exited normally. Its executable
SHA-256 was `75830f3b97c0e19ad52b53928821c5258f71f8f88bdbee68e68fdb8916c63ebb`.
Native Windows, Wayland and macOS drag interaction remain unverified.

### Desktop file drops into a scrolling playlist 2026-11-23

The Windows workspace gate passed, including 553 app tests, 61 widget tests
and the software pixel comparison. Both drop-hover regressions advance a
simulated clock, check forward and reverse scrolling, and verify the cue clears
on exit. They also check the insertion slot for an empty playlist. All 58
pinned libmpv null-output tests passed.

The locked Linux build started with 70 entries and paused playback. A native
Xdnd source inserted two files into the scrolled sidebar at row 30 and one
into Music Mode at row 16. An edge dwell revealed the closed sidebar, which
accepted another file at row 31. Cancelling a separate Xdnd drag preserved
the playlist. A GTK Wayland drag source inserted two files at sidebar row 27
and one at Music Mode row 16. Each drop preserved the relative order of the
existing entries, and each isolated player exited normally. The executable
SHA-256 was `6a8f1cabd837410e102bb729b14d561721d50a402328deb57973461007655767`.
Live Windows and macOS desktop drop interaction for this change remains open.

### Playlist navigation resume timing 2026-11-23

The full Windows workspace gate and all 58 pinned libmpv null-output tests
passed. Worker tests cover outdated replies and restarts, redirects and failed
navigation. The native playback test checks the restart event in the first
running snapshot for both video and audio-only entries. It also verifies that
the pause-on-open preference keeps a manually selected entry paused.

The locked Linux build ran on isolated X11 with shared OpenGL output. A
playlist double-click reloaded a video after seeking into it. The playlist
shortcut then advanced to another video and an audio-only file. For all three,
the mpv socket reported start, file loaded, playback restart, and unpause in
that order. The player exited normally. The executable SHA-256 was
`213827ee4a7510916f7e98819fd70cbd66d8df9ca29e128029219a4bf8977003`.
Live Windows, Wayland and macOS presentation timing remains unverified.

### Folder and playlist window routing 2026-11-23

The full Windows workspace gate and all 58 pinned libmpv null-output tests
passed. The application tests cover folder and standalone playlist routing,
duplicate preferences, and grouped opens that retain a single playable entry.

The locked Linux application build ran in isolated X11 with libmpv and shared
OpenGL output. One desktop drop containing a folder and an M3U opened two
additional players in the existing process. The folder's playlist showed both
clips in natural filename order. The M3U player showed its two relative entries
in playlist order. After grouping was enabled, dropping two clips opened one
additional player with both clips. The original player retained its media.
Closing all four windows ended the exact test process normally. The executable
SHA-256 was `a84f7cffae341a8f0ed87aea74379f7b560de2ebc84753a9dfc70b292caf53f0`.
Live multi-window routing on Windows, Wayland and macOS remains unverified.

### Playback History destinations 2026-11-23

The full Windows workspace gate and all 58 pinned libmpv null-output tests
passed. The application tests cover selection preparation for both History
actions. Native tests confirm that the selected playlist survives a pending
folder scan, an append and manual navigation, and that opening regular media
restores the normal discovery policy.

On isolated Linux X11, Return played a selected row in the existing window.
Ctrl+A selected both history rows and Ctrl+Return opened them in one additional
window, even with grouping and duplicate players disabled. The two playlists
contained only the selected entries with same-folder discovery enabled. Closing
History and both players in sequence ended the test process normally. The X11
executable SHA-256 was
`c9e63fbb02184f50a099c76622d9f773a216bfe092cb0f5d321b511da6e7e414`.
The queued-scan guard was verified separately in the Windows native suite.
Live Windows, Wayland and macOS History input remains unverified.

### Playback History outline and file actions 2026-11-24

The Windows workspace gate and all 59 pinned libmpv null-output tests passed.
The grouped regressions cover older history archives, metadata that arrives after
the first playback snapshot, path search on decoded file URLs, and keyboard
range selection across reordered groups. The locked Apple Silicon workspace
passed strict Clippy from Windows.

In isolated Linux X11, two clips with the same Unicode metadata title each
saved a titled entry. End and Shift+Up selected an available file and a
missing file on the same date. Ctrl+Backspace moved the available file to
the isolated desktop Trash, retained both records and refreshed the row's
availability. Searching for a literal space in the decoded path reopened
the matching group. Delete then removed only the retained record. The test
used a scripted confirmation response and verified normal shutdown. The
Linux executable SHA-256 was
`44865439c19b35a9af2de5147691b92cbe1346df3e2d265e77188995e448aefc`.
Live Windows, Wayland and macOS History interaction remains open.

### Application-owned Playback History 2026-11-24

The Windows workspace gate and all 59 pinned libmpv null-output tests passed
for the window-ownership change. The headless test covers one window with
retained search state, focus routing, removing closed player routes, plugin
history updates and starting playback without a registered player. The final
Windows app and UI group passed strict Clippy, the application tests, the
61 widget interaction checks and the player and Settings pixel comparison.

On a private Windows desktop, the File menu from two native players opened
the same History window. Play loaded the selected media into the second
frame. After both frames closed, History opened a new player in the same
process. Closing the replacement player and then History exited normally
with the quit-on-last-window preference both enabled and disabled in separate
candidate runs. Native Windows exits when its final window closes. The final
executable SHA-256 was
`bcd422d61411a19e0d997e50215863632e86a782e1d8583ecaa00154f77d49d9`.

On isolated Linux X11, Ctrl+Shift+H opened History from Welcome. Play showed
the startup player and loaded the selected clip. Two players shared the same
History window and retained its search. Play followed a change of player
focus, fell back to the remaining player after one closed, and created a
fresh player after both closed. Closing the fresh player and then History
exited normally with quit-on-last-window enabled. The Linux executable
SHA-256 was
`ccf8687ccfac0359772e319df03a88bb65a767f3f38e7253b5e1e70e9c04508e`.
The Windows Welcome handoff and live Wayland and macOS behavior remain open.

### Playlist selection actions 2026-11-23

The full Windows workspace gate and all 58 pinned libmpv null-output tests
passed. The playlist engine scenario inserted a row, queued selected rows
around the playing entry, then moved a selection to an observed destination.
It checked stable IDs, the current entry, and preservation of playback
generation and pause. The portable ordering tests verify that only selected
rows move across all insertion slots of small playlists.

In isolated Linux X11, Play Next moved two rows from opposite sides of the
current entry to immediately after it, preserving order and pause. Dragging
both rows moved them together without changing the playing entry. Play in New
Window created one player whose playlist contained only the two selected clips,
with same-folder discovery enabled. The original player kept its playlist and
both windows closed normally. The Linux executable SHA-256 was
`58d4a765c664c2ed2cd4883c92efb1e3aefc3047ec4e7d04a7b34b5d50b2355d`.
The Linux run preceded the final internal command-dispatch refactor. Live
interaction on Windows, Wayland and macOS and the plugin menu path remain open.

### Playlist file actions 2026-11-23

The full Windows workspace gate and all 58 pinned libmpv null-output tests
passed. The file-action test covers repeated references and partial Trash
failure. The command snapshot checks that the engine skips vanished or changed
entries and removes the current entry after the other completed entries. The
Finder adapter passed source checking and strict Clippy for Apple Silicon.

On isolated Linux X11, Show in File Manager sent both selected file URLs in
one request to a test FileManager1 service. Move to Trash moved two disposable
media files into the test profile's Trash and removed their three selected
playlist entries. The unavailable selected file and the unselected file kept
their rows. Playback advanced to the remaining playable clip and the test
process exited normally. The executable SHA-256 was
`d502cf1a48cbf31be72c678be0317c89920c1a7002246fc9b7a5d3d505215332`.
Live verification remains open for Explorer, Finder, Wayland, Linux desktop
file-manager presentation and the plugin-contributed menu path.

### Playlist durations 2026-11-23

The Windows workspace gate and all 59 pinned libmpv null-output tests passed.
The new native test reads duration from the video and WAV fixtures and checks
cancellation and an unavailable path. The application test covers selected
duration, the complete total, unknown durations and IINA's whole-second rounding.
The default-on prefetch preference is part of the existing settings schema.

The locked Linux build on isolated X11 displayed `0:05`, `0:05` and `0:02`
for two video clips and one WAV. The sidebar showed `0:12 in total` and
changed to `0:07 of 0:12 selected` after selecting two rows. An unavailable
fourth entry left existing row durations visible and cleared the total. Music
Mode showed the durations and selection total again after removing that entry.
The first clip stayed paused at 1.5 seconds throughout, and the test process
exited normally. The executable SHA-256 was
`9af4a3fb6097391c35875f98e145aa6212771c0addc9f1ea768b81ec5c4d1191`.
Live Windows, Wayland and macOS duration presentation remains open.

### Playlist subtitle associations 2026-11-23

The Windows workspace gate and all 59 pinned libmpv null-output tests passed.
The grouped regressions cover multi-row clearing, duplicate manual paths,
deferred loading for the current entry, expired scans and picker responses
after Stop, and playback-generation checks. The discovery fixtures also cover
exact sidecars in the media directory with the default child-directory glob.

After the compact-menu change, the grouped Windows check passed for the app,
core and UI crates, including the widget and pixel tests. The locked Apple
Silicon workspace also passed strict Clippy from Windows.

In isolated Linux X11, a test XDG FileChooser service received the player's
parent window, the media directory and the multiple-file filter. It returned
two external subtitles, including a Unicode filename. Both loaded when the
queued clip started and the first was selected. Wrong Subtitle cleared the
two selected entries' assignments for their next playback. That covered
manual files and an automatically matched sidecar. The compact menu kept
Clear Playlist accessible, and the test player exited normally. The Linux
executable SHA-256 was
`f56b8e03f17db30c03fc4b935fd2ea8441cc5b34fc085336aef385d37d88ed1b`.
Desktop file chooser interaction on Windows, Wayland and macOS remains open.
At the time of this check, automatic matching ran as each entry started.

### Playlist resume positions 2026-11-24

The Windows workspace gate and all 59 pinned libmpv null-output tests passed.
The row projection and saved-position regressions cover media identity across
reordering, changed durations, missing duration, and the engine's
filename-hashing policy.
The pinned Windows DLL and the Linux test engine both wrote a native
watch-later file with an uppercase hash for a Unicode media path.
The locked Apple Silicon workspace passed strict Clippy from Windows.

In isolated Linux X11, libmpv saved a 2.5-second position for a five-second
clip. Its 3-pixel marker covered 168 pixels of the 336-pixel sidebar row and
followed the clip when it moved below an unwatched entry. Music Mode showed
the same fraction across 150 pixels of a 300-pixel row. The first clip
stayed paused while the playlist changed. Returning to the player and
selecting the saved clip restored exactly 2.5 seconds, and the process
exited normally. The Linux executable SHA-256 was
`a3657921080736d098e4319df65fa5c909c68a546e8a36b65fa319fdc6a6d220`.
Live Windows, Wayland and macOS presentation remains open.

### Mixed playlist context menus 2026-11-24

The Windows workspace gate passed with the mixed-selection, stale-target
and partial browser-launch regressions. The widget checks also exercise
row and blank-area requests in the main playlist and Music Mode.
The locked Apple Silicon workspace passed strict Clippy from Windows.

In isolated Linux X11, right-clicking a selected local file offered URL
and local-file actions for a mixed selection of two files and three
streams. Copy URLs returned all three URLs, including RTSP, in playlist
order. The test desktop launcher received both web URLs. The GTK menu
and the in-window fallback both passed these checks. At 300 × 365, the
fallback scrolled a full row menu in Music Mode to reach Clear Playlist.
The action kept the playing local entry and its paused state. Both test
players exited normally. The Linux executable SHA-256 was
`7314d6c419a0926973e0c68d5807fef253e9283703736f2e47c1db22e7be331b`.
Live Win32, Wayland and macOS menu interaction remains open for this batch.

### Playlist series titles 2026-11-24

The Windows workspace gate and all 59 pinned libmpv null-output tests passed.
The workspace tests cover Unicode sibling detection, discovery with folder
auto-add off, and persistence of expanded titles through row projection.
The locked Apple Silicon workspace passed strict Clippy from Windows.

In isolated Linux X11, opening the second of three `Café Stories` episodes
added the neighboring episodes and an unrelated clip in filename order.
The unrelated clip kept its full name. The first episode expanded in the
main sidebar, kept its expanded title after reordering, and folded again in
Music Mode. The second episode stayed paused while the playlist changed.
The test player exited normally. The Linux executable SHA-256 was
`12dcc777127863bfab11afff755e6c9a105b7db6ac5e9b709b32235c328ed216`.
Live Windows, Wayland and macOS interaction remains open for this batch.

### Queued subtitle matches 2026-11-24

The Windows workspace gate passed, including Unicode matching across a folder,
playlist replacement, and clearing manual and automatic matches for selected
rows. All seven tests in the pinned libmpv subtitle group passed. The locked
Apple Silicon workspace passed strict Clippy from Windows.

In isolated Linux X11, opening one clip added three neighbors. Two queued
clips each showed one matched subtitle before playing. The engine held only
the active clip's external track. Moving to the third clip used its cached
match and skipped another sidecar written after the first scan. Wrong Subtitle
cleared the second clip's match before it played and preserved the paused
playlist. The test player exited normally. The Linux executable SHA-256 was
`cf1852260188fff1a6ba7ef0612e1a999f02925445d7246a121ffe4648dcfd26`.
Live Windows, Wayland and macOS interaction remains open for this batch.

### macOS application menu composition 2026-10-14

The AppKit adapter consolidates application actions in one native menu while
retaining Services and visibility actions. A focused Apple-target probe compiled
all eleven macOS platform modules with strict Clippy. The full application check
from Windows stopped in a native dependency before application compilation.
Native menu interaction, exact order/shortcuts and Mac playback remain unverified.

### macOS Picture-in-Picture session 2026-11-21

An isolated `aarch64-apple-darwin` source check and strict Clippy run compiled
the AVKit adapter, frame bridge, and platform session against the pinned
Objective-C dependencies. The probe used stub Slint controls. Windows passed
the full workspace gate after moving the portable PiP bindings. Full macOS
application linking and AVKit playback still need native verification.

The Settings color-panel binding also passed strict Clippy for
`aarch64-apple-darwin` against the real AppKit color panel and stub Slint
controls. Native interaction with the panel remains unverified.

The separated GL rendering notifier passed strict Clippy for
`aarch64-apple-darwin` against the real mpv surface and AVKit renderer. This
probe supplied stub Slint and display-profile access. Render timing and active
display color behavior still need native macOS verification.

### macOS Now Playing session 2026-11-21

Strict Clippy passed for `aarch64-apple-darwin` on the session's playback and
focus policy alongside the real MediaPlayer adapter. The probe supplied stub
Slint controls and focus access. Native media-key interaction and playback
resume across application focus changes still need macOS verification.

At `d8421ed`, strict `aarch64-apple-darwin` Clippy covered the actual generated
Slint UI, the real AVKit and MediaPlayer adapters and both media sessions. The
isolated crate supplied minimal focus, key-binding and presentation adapters.
It verified that the session code type-checks against the current UI and engine
error types. The full application check from Windows still stopped in
`objc2-exception-helper` because the Apple Objective-C compiler was unavailable.
Full application linking and runtime verification require macOS.

### macOS input and locale adapters 2026-11-23

At `63c10a6`, strict `aarch64-apple-darwin` Clippy passed in an isolated
crate with the current wheel and locale adapters, the generated player UI,
AppKit gesture and scroll adapters, and Foundation locale formatting. The
probe supplied default control preferences. In a separate full-workspace
source check, the Objective-C exception helper's documentation mode let
compilation continue to `ring`, which still required an Apple-target C
compiler. Full native application and playback verification remain open.

At `a6e9da3`, the entire locked workspace passed
`cargo clippy --workspace --all-targets --locked --offline --target aarch64-apple-darwin -- -D warnings`
from Windows. The cross-check used the verified Zig 0.15.2 release for C
dependencies, with `CC_aarch64_apple_darwin` pointing to
`zig cc -target aarch64-macos.11.0` and `AR_aarch64_apple_darwin` to
`zig ar`. `CRATE_CC_NO_DEFAULTS=1` avoided cc-rs passing a second target,
and `CFLAGS_aarch64_apple_darwin="-O1 -fPIC"` supplied the C build flags.
The check used the normal Objective-C exception helper and compiled the
application and test sources. Apple framework linking, test execution and
desktop playback still need a native macOS verification run.

At `4f7ee4e`, strict workspace Clippy passed with both
`aarch64-apple-darwin` and `x86_64-apple-darwin` using Rust 1.99.0
and the same Zig toolchain. For Intel, the C compiler target was
`x86_64-macos.10.12` and the C compiler and archive-tool settings used the
`x86_64_apple_darwin` suffix. Both source checks include the platform startup
adapter and application menu observer. Both still require execution on macOS.

### Playback keyboard workflows and History search 2026-11-24

History search folds case and accents and searches decoded local or network paths
in Full Path mode. It stores a bounded list of submitted searches per profile.
Both playlist views share keyboard navigation, range selection and row reveal.
Audio, Video and Subtitles reveal focused controls in their own scroll areas.
Playlist export publishes the completed UTF-8 file using atomic replacement.

The Windows workspace gate passed 951 tests, including 63 headless interaction
tests and the software-rendered pixel comparison. The headless checks cover
playlist range selection and paging in both surfaces and focus-driven Audio
scrolling across a pane round trip. All 78 Python tests and 59 native engine
tests passed.
The Windows private-desktop export probe stopped at the Save As confirmation.
End-to-end export through the Windows dialog remains open.

The full Linux application built against the locked dependencies. An isolated
X11 session submitted and saved searches, recalled a recent search, opened an
accented filename, cleared recents and closed the exact application process.
The complete workspace passed strict Apple Silicon cross-Clippy. Native macOS
execution and matched reference pixels for the updated History toolbar remain open.

### Native playlist export and Music Mode handoff 2026-11-24

Windows Save Current Playlist uses the same window owner and modal lifecycle as
Open File. The export worker reads one ordered playlist snapshot after the
destination is confirmed. It writes the UTF-8 file atomically and serializes
exports from the same player. The Windows private desktop verified cancellation,
reopening and export of a local Unicode media path. A workspace test exercised
replacement of an existing file and rejection of an invalid entry.

A manual Music Mode request checks whether the native owner can leave fullscreen.
It waits for an asynchronous fullscreen exit before resizing the compact player.
The compact window records the normal player's placement and reads the live
window size after exiting fullscreen. The open-in-fullscreen preference accounts
for the current Music Mode state. Headless tests cover rejected and accepted
fullscreen transitions and subsequent automatic switching.

The final Windows private-desktop session switched a paused video from an
880 × 500 frame into 1280 × 720 fullscreen, entered Music Mode with the player
shortcut and returned to its original bounds and paused state. It then
cancelled and completed playlist export and closed the tested process.

The Windows workspace gate passed 954 tests and all 78 Python tests. The pinned
native engine suite passed 59 tests. An isolated Linux X11 session returned from
Music Mode to the same player, media and window size, then exited cleanly.
Apple Silicon workspace cross-Clippy passed. Native macOS testing is still open.

### Confirmed fullscreen transitions 2026-11-24

The Windows workspace gate passed 955 tests and all 78 Python tests. All 59
pinned native engine tests passed. On the Windows private desktop, a paused
video switched from an 880 × 500 frame to 1280 × 720 fullscreen, entered Music
Mode and returned to its original bounds with playback paused. The tested
process closed normally. Apple Silicon workspace cross-Clippy passed.

The locked Linux x64 application built and ran on Ubuntu 26.04.1 LTS under
WSL2 kernel 6.18.58.1. In separate Openbox/X11 and Sway/Wayland sessions,
desktop-initiated fullscreen resumed a paused fixture, Escape left fullscreen
and paused playback, and the player returned from Music Mode with the same
paused media. The Wayland test also checked full-output video samples during
the transitions and confirmed that closing its window exited the process.
The Wayland Music Mode test used a remapped key. The default modifier chord
and toolbar activation still need verification on a native Wayland desktop.
Native macOS fullscreen and the full application remain unverified.

- Linux application SHA-256 `225b58817a071391654aa0555cd277ccd612775c0ce7ffb911fe4b7190ee9254`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Console launcher and input detection 2026-11-24

The companion `riina-cli` executable displays help and argument errors
in the terminal. It returns after a normal launch and supervises the player
for `--keep-running` or standard input. The player and launcher recognize
buffered pipes and unread redirected files. Explicit input switches override
that probe, and the launcher forwards its decision to the GUI process.

A locked Linux application build ran seven isolated Wayland scenarios.
The direct player and the launcher each decoded a redirected audio file.
The launcher decoded an already buffered pipe and an explicitly selected
pipe fed after startup. `--no-stdin` opened a relative video filename and
left the redirected file offset unchanged. With an empty input pipe the
launcher exited while the paused video remained visible. Interrupting
`--keep-running` returned a failure status and stopped its own player.
The ordinary close path returned success and every exact test player exited.

The same seven cases passed with the staged Windows binaries on an
isolated desktop. The interruption case sent a Windows Ctrl+C event to the
test launcher’s console and verified that its own player exited. PE headers
confirmed a console launcher and a windowed player. The Windows workspace
gate, locked build and all 60 native engine tests passed. Strict Apple
Silicon cross-Clippy and the bundle layout regression passed. Native macOS
launcher behavior remains unverified.

- Windows application SHA-256 `3b8677b4fa2adda74a76109997b02a45b346409ba5fd619e33e92d0fee47f7b6`
- Windows launcher SHA-256 `cc6885b86872aec0e91b87eb4a065c9b11109db7d5cff434ea6b74937d253400`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Wayland application SHA-256 `d9161421dd69adf3f5a99492bdbf78fbe64143713d106c3f2022d0035ab76a1b`
- Wayland launcher SHA-256 `9459a4bacf333b4b685ffff61dfc81b02bffcdff3c400b6edd1a6285e6c2020a`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### Plugin presentation events and Wayland Music Mode 2026-11-24

The Windows workspace gate passed 955 tests, including the player and Settings
pixel comparison, and all 78 Python tests. The 59 pinned native-engine tests
passed. The plugin host regression exercises repeated and rapid mode changes,
the matching state read from each callback's Promise jobs, and pending event
delivery before window close.

The Windows private desktop verified the ordered fullscreen, Music Mode and
Picture-in-Picture entry and exit events against a real player plugin. The
player returned to its paused video and original bounds after Music Mode.
The test closed the separate PiP window and observed the exit event. After
the player menu returned, it cancelled and completed a Unicode playlist
export before closing the exact process. PiP video pixels were outside this
check.

An isolated 1280 × 800 Sway session on Ubuntu 26.04.1 verified fullscreen
playback preferences, the default Ctrl+Alt+M shortcut, the fullscreen Music
Mode toolbar action, and the compact Return to player control. Both routes
restored the same paused media and player bounds. Full-output fixtures
confirmed video pixels, and a plugin recorded all ten expected transitions
with matching state. Compositor close exited the tested process.

Strict Apple Silicon workspace cross-Clippy passed. The AVKit delegate's
started, stopped, and failed-start paths still require native macOS execution.

- Windows application SHA-256 `14a37312bf8d1d259f3a3f880d81155312ae330ac493319980c64ed66bf11c29`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `1a285aed3aed5db8645eb0b37b9b3fa6cc237c0ce10f578ceb66ab340e9e3453`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### macOS Picture-in-Picture window lifecycle 2026-11-24

The macOS source applies the configured window action and pause preference
after AVKit confirms PiP entry. It binds AppKit minimize and restore events to
the owning player. The rendering timer borrows the same libmpv surface while
the window is occluded, hidden, or minimized. It uses the context created for
the player renderer and restores the previous context after drawing. AVKit
availability, frame delivery, and window lifecycle on an actual Mac remain open.

Strict Apple Silicon workspace cross-Clippy passed, including compilation of
the new macOS frame-source regression test. That test still needs execution
on macOS. The Windows workspace gate passed 955 tests and 78 Python tests.
The pinned native engine suite passed all 59 tests.

The locked Linux x64 build passed a private Sway playback sweep with pixel
samples, fullscreen preferences, Music Mode shortcut and toolbar input, and
ordered plugin callbacks. The process exited when its compositor window
closed. On the Windows private desktop, the native player returned from
fullscreen and Music Mode, emitted the PiP start and stop events, and exited
normally. The Windows Save As probe timed out immediately after a PiP close
in one run. A subsequent run with a 500 ms settle interval cancelled and
completed Unicode playlist export. Immediate dialog availability remains open.

- Windows application SHA-256 `cb38029878851b0836334d51349c9ecb728c5445dc86c31d968d26538dde1175`
- Linux application SHA-256 `b7cf8f3b1dc8eff0d14c9bf5232a2b487608ad7154da47843ba8147d32164af8`

### Windows Picture-in-Picture and native picker ownership 2026-11-24

A private-desktop baseline intermittently failed on the first Save As action
after Picture-in-Picture. The candidate used the framed player as the native
owner of both Save As and Open File. With the default Hide policy and with
the main window left open, the driver opened Save As immediately after
returning from PiP, cancelled and reopened the picker, exported a Unicode
playlist, cancelled Open File, and repeated four Save As cancellations.

The player kept new window bounds when moved during Picture-in-Picture and
restored entry bounds under the Hide policy. A native minimize opened PiP.
Closing the preview while the player stayed minimized left it closed.
Another minimize after restore opened a new preview, and restoring the
player closed it. These checks covered the window lifecycle and plugin
events. Video motion in the minimized preview remains open. The test
also closed the exact application process while the default Hide policy
had the player parked and the preview open.

The Windows workspace gate passed 955 tests and the 78 Python tests.
All 59 pinned engine tests passed. The locked Linux application built and
passed the private Sway playback, fullscreen, and Music Mode sweep.
Apple Silicon workspace cross-Clippy passed.

- Windows application SHA-256 `a25a9e1b5de0dd3f883ac4742d26cf6d2f856a1c56c73b3a4fc5f6e4f83d41fc`
- Linux application SHA-256 `a17d7b50b2a9db59e2163be874453a063b3628186238f72c1369bfe9d74465c1`

### Linux Picture-in-Picture preview 2026-11-24

The locked x64 application built on Ubuntu 26.04.1. Strict Linux workspace
Clippy and all 538 application unit tests passed. The preview preserves video
orientation and uses the existing playback engine. In a private X11 session
with Xvfb, Openbox and Mesa llvmpipe, the default shortcut opened a preview
above other windows and hid the main player. The test captured moving frames
while the main window was hidden. The preview controls paused, resumed,
paused via Stop, and sought back while remaining paused. Closing the preview
restored the original window with the same media and pause state. With
automatic PiP enabled, a native minimize opened the preview and a native
restore closed it, with no repeat transition. A test plugin observed the
confirmed state in all four callbacks.

A private 1280 × 800 Sway session with no XWayland used compositor-managed
floating windows. The preview showed moving frames, paused and resumed
playback, paused via Stop, and updated after a paused seek. The original
player stayed open and kept its media, bounds, and pause state when the
preview closed. The plugin received one confirmed entry and one confirmed
exit in order. Both backends also reopened PiP and shut down cleanly when
the main window received a native close request with the preview active.
The X11 main window was hidden during that shutdown check.

Adding the shared preview image property preserved the Windows native window
workflow in a private desktop. The player restored its bounds after the
preview closed, opened its native Save As and Open File dialogs immediately,
exported a Unicode playlist, and exited while PiP was active with the main
window hidden. The Windows workspace gate passed 955 Rust and 78 Python tests.
The pinned engine suite passed 59 tests, and the Apple Silicon workspace
passed strict cross-Clippy.

- Windows application SHA-256 `41fee9a1d1eb869a683a586c4369108b83e91581c1dafb79cc725cb25c90be16`
- Linux application SHA-256 `f29ff3c69845b50ba1c8731efccd69a4a4bbbacebaf81b37ab17e14f9c1eade5`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### Compact playback controls and idle feedback 2026-11-25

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

A second 1280 × 800 Sway capture used the REF-22 GIF at 1.25 seconds in a
300 × 259 client. The GIF artwork and title were visible with the catalog
closed and the pointer outside the window. The timeline center was 72.5 points
below the artwork, compared with 72.25 at the inferred reference scale.
The Wayland title spans about 171 pixels at 1×, compared with about 153
points in the reference. Window corners and strip materials also differ.
The two end clocks display different durations, so the comparison establishes
placement and leaves time-display parity open. The test process exited normally.

Strict Apple Silicon cross-Clippy passed for the application and test targets.
Native macOS playback and window behavior remain open.

- Windows application SHA-256 `c3913742a36c3ac0b3781079c36d8b6dbe59dcc293f4012dfa728c9e0164150a`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `dcd99112d356f0eed9d994456a860d9c97deb2bcfaa44bc8a61c8364b5276d3d`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### Quick Settings timing controls 2026-11-24

The IINA v1.5.0 Subtitle pane previews the delay on its indicator and input
field during a drag. It uses half-second ticks and applies the selected lane
on release. The pinned capture shows the indicator and ticks at zero delay
with the reset action hidden. [Reference REF-25](visual-reference-audit.md)

In the X11 baseline, libmpv reported a subtitle delay of −0.645 seconds while
the pointer was held. The candidate kept the native delay at zero through
each held drag. Both subtitle lanes showed their draft and committed 2 seconds
on release. Audio committed 2.1 seconds using its existing 50 ms increments.
The primary delay stayed unchanged while editing the secondary delay. Playback
kept the isolated fixture open and paused, and the exact process exited.

The same binary and fixture passed the three held-drag checks on native
Wayland in a private Sway session with XWayland disabled. That run resized
the window before entering fullscreen. On a private
Windows desktop, UI Automation applied values to both subtitle lanes and the
audio slider. UI Automation also populated the custom speed field. Focus and
Return submitted the edit, and libmpv reported 1.25×. The exact Windows
process exited normally.

The Windows full gate passed, including the grouped widget tests for both
subtitle lanes, drag cancellation, keyboard focus and accessibility edits.
Only the two Subtitles player frames changed in the headless pixel baselines.
The light and dark differences were limited to the delay controls. All 78
Python and 59 pinned engine tests passed. Apple Silicon cross-Clippy passed.
Linux strict workspace Clippy, 538 application tests and 63 widget tests passed.

- Windows application SHA-256 `d93a3e69ded787a69b09ee73a6ceec9be38afa5cbc64c90c215210f639c5c292`
- Linux application SHA-256 `63b676b4d41506861b7a20abad3935200d118d046acb773d2b73b36f46bd0d10`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### Paused fullscreen rendering and startup resize on Wayland 2026-11-24

In the unmodified `dce6ff4` run, an external fullscreen request arrived
during the first resize of a paused video. Sway announced a 1280 × 800
fullscreen surface, then announced 320 × 180 while keeping it fullscreen.
The captured video still occupied the small surface. Sway 1.11's floating
toplevel handling uses committed client geometry, and another fullscreen
request arranges the output again. [Sway surface handling](https://github.com/swaywm/sway/blob/1.11/sway/desktop/xdg_shell.c#L278-L374)

The first recovery attempt requested fullscreen before the undersized frame
reached the compositor. That frame arrived afterward and shrank the surface
again. The final change waits for the redraw before requesting fullscreen once
for the current output mode. A confirmed fullscreen transition also redraws a
paused frame and closes an open crop or delogo editor before applying the
configured play/pause preference. A shared test checks this ordering and
ensures the confirmed-window event fires once.

In a private Sway 1.11 session on Ubuntu 26.04.1 x64, a test-only compositor
fixture replaced the first fullscreen configure with 320 × 180. It left the
baseline at that size. The candidate committed the small frame first, then
sent one additional fullscreen request. The next configure restored 1280 × 800,
and a full-output capture showed the paused frame at the restored width. The
fixture ran in the compositor process, and the app and engine were unmodified
binaries. With and without the fixture, app and desktop fullscreen entry and
exit preserved the same media and paused position. Each run reported four
confirmed fullscreen events across two complete transitions and exited cleanly.
The same binary also passed the entry, exit, paused frame and shutdown checks
in a private X11 session. Separate X11 runs checked native folder and playlist
drops, grouping several opens into one player, and reopening a multi-selection
from Playback History in the current and a new player. All test processes
exited. The locked Linux application build and strict workspace Clippy passed.
The application harness passed 540 tests and the widget harness passed 63.

The Windows workspace gate and its 78 Python tests passed. The pinned
Windows engine suite passed 59 tests against the same engine used for a
private-desktop smoke test of playback, controls and shutdown. Strict Apple
Silicon cross-Clippy passed. Native macOS playback remains unverified.

- Windows application SHA-256 `3c9639fc04f93e08ccf73866057f258b32c26796908cd1bf6e6887971b6136e9`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `19b0a509b917d152f582f2eb53c2a28eeab8a237ee80dd59be5ca5144b11fee1`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### Playback History confirmations 2026-11-24

IINA presents clear, remove and trash confirmation from its History window.
Riina's confirmation appears inside the same window. It keeps one pending
action, starts with Cancel focused and discards the action on Escape or
window close. A headless regression exercises Return on Cancel, Tab to the
confirmation button, and delivery of a second answer after the action completes.

On a private Windows desktop, UI Automation found the confirmation inside
Playback History. Cancel and closing the window both preserved the isolated
history. Reopening reused the window. Confirming Clear updated the saved
archive while playback stayed paused. The exact test process exited normally.
The grouped Windows application and UI suite, including the pixel baselines,
passed.

Private X11 and native Wayland sessions exercised all three actions with
temporary data. Cancellation and closing the window preserved the saved
entries and the file. A confirmed trash operation moved the temporary file
while preserving its entry. Remove affected only the selected entry, and
Clear emptied the saved archive. The Linux application harness passed 541
tests and the widget harness passed 63. Apple Silicon cross-Clippy passed
before the confirmation panel spacing adjustment. The final native Wayland
run repeated all three actions. Its full-output capture confirmed both
buttons stayed inside the panel.

- Windows application SHA-256 `9cc4e7c1a58d953873bab17563d2c1e01943756cfbc09bc725fdfdd4e5fe7ad7`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 for the X11 run `d9c56747d7a063f23cbeaef07406c7ec354fa7454a7ee78a4f2e5717edeeaec3`
- Linux application SHA-256 for the final Wayland run `3023b1b96fea6b3a1eadd5ffea39d8048c47c3f1a850894a7186763d19d3cf86`

### Windows system media session 2026-11-24

Windows uses the player's top-level window to register a system media
session. The session sends title and timeline state and routes play, pause,
stop, playlist navigation, skip and position requests through the player.
Button requests use the active input profile when it provides a mapping.
[Microsoft's top-level ownership contract](https://learn.microsoft.com/en-us/windows/win32/api/systemmediatransportcontrolsinterop/nf-systemmediatransportcontrolsinterop-isystemmediatransportcontrolsinterop-getforwindow)

On a private Windows desktop, the native registration test used the
application's Windows adapter with an owned HWND. WinRT returned the expected
title and paused state, then disabled and cleared the registration on drop.
The Riina session and an independently registered WinRT fixture were both
absent from the private desktop's global media-session list. Shell and
hardware media-key interaction remain open. The combined Windows workspace
gate and private-desktop playback, controls and shutdown smoke test passed.

- Windows application SHA-256 `7c49f5de7a226ef291d1f5ffabe65d03f8d5bf10799cc34348d10eb70f8696bd`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Linux system media controls 2026-11-24

Private X11 and native Wayland sessions used the actual MPRIS interface and
pinned libmpv. The runs checked title and track identity, play, pause, seek,
rejection of a stale track ID, the default 100% volume limit, and the native
position and volume after a request. The bus monitor observed playback
property changes and the `Seeked` signal. With multiple windows disabled,
`OpenUri` switched media in the current player. With multiple windows enabled,
Wayland opened the new player and published its track even on a headless seat
without a keyboard. Quit withdrew the service and closed every test window
and exact player process.

The Linux candidate passed strict workspace Clippy, 542 application tests and
63 widget tests before the focus fallback adjustment. The locked application
build and the three desktop runs passed after that adjustment. The Windows
workspace also passed Apple Silicon cross-Clippy. Native macOS runtime
verification remains open.

- Linux application SHA-256 `4cbf64d69a6afd0ea49b5c8710cb2e9e3a31de3bcf2d988d2b14db36f1b600b5`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### Manual software update check 2026-11-24

The Windows native and shared application menus open one Software Update
window. The check reads the project's public stable GitHub release on a
background thread and compares it with the installed version using SemVer.
An available release offers the official release page. Automatic checks,
prerelease selection and installation remain open.

The private Windows desktop used the live release feed. Check for Updates
and Check Again both reported installed and published version 4.2.1.
Repeated invocation reused the window. Close dismissed it, and reopening
reused it. Playback stayed paused, and closing the player exited the exact
test process with Software Update open. The full Windows workspace gate
passed, including the pixel baselines and tests for available, current and
failed results.

The locked Linux application build passed. On an isolated X11 desktop, the
shared menu opened Software Update. It showed the request timeout and offered
Check Again. Escape dismissed the window, and closing the player exited the
exact test process with the update window open. Strict Apple Silicon
cross-Clippy passed. Native macOS activation and playback remain open.

- Windows application SHA-256 `a2f86d45336797da3cb886d9d17f0bb9da8d5f834bf48d6eede1a6761b7ba41`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `0c04ef702447707cf45296a71a556825d9a27d2bd2fc95ace29b87c2ec00d67f`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Shared test cache and worktree fixtures 2026-11-24

A reused native harness failed while looking for the checkout where its test
helper was compiled. Media fixtures and Windows pixel baselines now resolve
from the running test's workspace. The same native executable reported a
missing clip from an alternate checkout directory, then passed once that
directory contained the fixture. It used the same pinned DLL throughout.

The grouped Windows check passed strict Clippy, 576 application tests,
66 widget tests and the headless pixel comparison. The separate native
engine suite passed all 59 tests.

### Automatic update settings 2026-11-24

General settings now store automatic update permission, an hourly, daily,
weekly or monthly interval, and an optional prerelease channel. New profiles
start with automatic checks off, a daily interval and stable releases. An
undecided profile is asked from the second launch. The application records
attempts per channel under the profile lock so a restart can resume the
schedule and another process can detect a check already claimed.

The private Windows desktop ran three launches on one isolated profile. The
first launch stayed quiet. The second asked permission and saved the decline.
General settings then enabled automatic checks, selected a weekly interval
and enabled beta releases. A due check ran without opening Software Update.
The manual menu compared the published release feed and reported version
4.2.1. The third launch retained the settings and the last attempt. The
fixture stayed paused and each exact test process exited normally.

The locked Linux application build passed. On X11 a profile seeded with the
first-launch record showed the permission prompt. Escape persisted the
decline, and the manual menu remained available. An initial synthetic close
left the player running. The repeat returned focus to the player, closed it
during a check and confirmed that the exact process exited. The Wayland
fixture failed during Winit initialization for both this candidate and the
earlier verified History build. Strict Apple Silicon cross-Clippy passed.
Native macOS verification remains open.

The full Windows workspace gate passed. Headless tests exercised release
selection, restart and interval calculation, synchronization between Settings
windows, and silent scheduled failures and current-version results. The
standalone software render matched the updated General and search popup
baselines. All 59 pinned-engine tests passed separately.

The published Windows 4.2.1 installer matched the release API's byte count
and SHA-256. Windows reported the installer as unsigned. In-app package
download and installation remain open.
[Riina 4.2.1 release](https://github.com/deminden/riina/releases/tag/v4.2.1)

- Windows application SHA-256 `1c1f4bb3d95802717493f20e0ef963c929bbc8da49ea47120df92a736640bb78`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `cef017208017faef1c98ff506e34ed1b703f399fae99f5bc222136feee3e8780`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Verified Windows installer download 2026-11-24

Software Update can offer the exact x64 Setup asset to a registered Windows
installation. It streams the bounded download from the project's release,
checks the published byte count and SHA-256, and marks it as an Internet
download. Download and Open Setup are separate actions. The setup worker
rechecks the registered destination and verifies the file while excluding
writes before handing the installer to the Windows shell. Portable copies
and releases without a matching asset retain the release page action.

The Windows workspace gate verified malformed and oversized downloads,
checksum changes, cancellation, and stale completion handling. The live
test fetched the published 4.2.1 installer, verified it and acquired the
launch-time read lock. An isolated Windows test opened a stand-in through
the same shell adapter while its executable was read-locked. It received
the exact Unicode destination and returned its known exit code. The pinned
Inno Setup compiler accepted the setup mutex and built an installer from
the archived 4.2.1 portable payload.

The three-launch Windows check passed against the live release feed. The
candidate retained update preferences and paused playback, and all three
test processes closed normally. The separate pinned-engine suite passed
all 59 tests. Strict Apple Silicon cross-Clippy and the locked Linux
application source check passed.

An installed version-to-version upgrade and the Windows reputation prompt
remain unverified. The live download test exercises the current unsigned
asset against its published digest.

- Windows application SHA-256 `9fad427141e0c08fe565eca7d133244cb69293d5eca43e7ca65720b598f4c46b`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Native Wayland update consent retest 2026-11-24

The earlier fixture failure came from Slint 1.18.1 selecting X11 when it
detected WSL. A Winit-only probe connected to the Wayland compositor, while
the Slint backend reported that it could not connect to an X server.
The repeat hid the WSL markers inside a private mount namespace.

The previous updater build and the current locked Linux build both opened
Software Update on native Wayland. The current run checked the active
filename, decoded video and pause state through libmpv. A full 1280 × 800
desktop capture showed the paused fixture and the consent prompt. Escape
saved the decline without recording a release check. The video stayed
paused and closing the player exited the exact test process normally.

- Linux application SHA-256 `cd6afdb3c13936494a2e11139a07cc844d8d496de96db5562a4f99b17d0e17c8`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### Playback idle requests 2026-11-24

General settings now default to preventing display idle during playback.
The audio exception keeps the system awake while allowing display idle for
audio files and Music Mode. One application-owned request follows the first
playing window in creation order. Pausing or closing that window transfers
the request to the next player if playback continues there.

On Windows 11, the isolated player opened paused without requesting power.
Starting and pausing video acquired and released the display request. Both
General settings were operated through the Settings window while video
played. With the audio exception enabled, switching to Music Mode released
the display request and retained system idle prevention. A second process
loaded an audio file with the saved settings and requested only system idle
prevention. Each test process exited normally and cleared its requests.

The locked Linux application build played video and audio in two native
Wayland windows. Private D-Bus test services recorded the logind idle lock,
portal Idle flag and request disposal. Pause released both requests,
resuming reacquired both, and audio requested only the logind lock. The
fixture verified no inherited mpv screen saver request. Both test processes
closed normally and their requests were released.

The Windows workspace gate, Settings pixel comparisons, all 59 pinned
libmpv native tests and strict Apple Silicon cross-Clippy passed. Physical
sleep, legacy Windows screen saver behavior, a real Linux desktop power
service and native macOS runtime remain unverified.

- Windows application SHA-256 `6571abb938c2a19f8cc38cabe9faff500d6a0936e29cb0eaa3891504add4bbc5`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `e8b67e5e88534dcb08f7713921eed81588763d2a56af5e1b100c2e429fc4a0d0`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### Command-line playback 2026-11-24

The executable accepts separate-window, stdin, Music Mode, PiP and fullscreen
requests, and launch-scoped mpv options. Separate windows share one application
and each owns its engine. Music Mode and PiP target the last player. The
initial playlist shuffle fills the native list before starting its first item.
The presentation request follows the first ready observation, including an
initial seeking observation, and a newer media selection supersedes it.

An isolated Windows 11 run opened two paused videos in one process and entered
Music Mode in the second window. Closing the first left the second available.
Separate launches verified two grouped entries, decoded video, pause, initial
volume and the raw mpv speed override, then decoded PCM from redirected
standard input. The profile preserved its stored pause policy and advanced
options. All three exact test processes exited normally.

A locked Linux build ran five native Wayland scenarios. The first verified
both windows and the final window's Music Mode geometry. The second verified
a shuffled two-file playlist, pause, decoded video, volume and speed. The
compositor confirmed fullscreen and a separate PiP surface in the next two
runs. The last decoded redirected PCM and reported the standard input path.
Each scenario closed the exact process through its window.

The full Windows workspace gate, all 60 pinned engine tests and strict
Apple Silicon cross-Clippy passed. Native macOS runtime, automatic discovery
of piped input, and browser URL activation remain separate work.

- Windows application SHA-256 `475225620481a75154da1abe9467aa0e3e2199df24dd878c7967d6f23461d358`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `f0c4418cef0c497ecec35d3ea219e3babe02a8eb8b16089cd49f3b9c3f2545ad`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### Browser-link activation 2026-11-24

The application accepts the `riina://open` and `riina://weblink` actions
through a dedicated launch argument or a native URL event. Typed playback
options reach the player without entering the ordinary mpv argument parser.
The local handoff tests reject invalid packets and allow a new application
to take ownership after the previous listener closes.

An isolated Windows 11 session decoded the cold-start HTTP fixture and
confirmed pause, volume and speed. Three separate handoff processes appended
to the active playlist, replaced its selection and opened a second native
frame in the original process. The handoff processes exited successfully.
Both frames closed in order and the original test process exited normally.

The locked Linux application passed cold activation and real desktop
dispatch in an isolated native Wayland session. The registered desktop entry
delivered enqueue, replace, new-window and fullscreen requests. The signed
test query stayed out of the window title. The `weblink` action decoded
a local file URI in the existing player after the fullscreen window closed.

The Windows workspace gate, Settings pixel comparisons and all 60 pinned
engine tests passed. The screenshot regression now waits for mpv's initial
playback restart before testing capture. The pinned Inno Setup compiler
built the opt-in handler against the archived portable
payload. The macOS packager verified that URL registration appears only in
opt-in bundle metadata. Strict Apple Silicon cross-Clippy passed. Installing
the Windows handler on a deployed profile and native macOS URL delivery
remain unverified.

- Windows application SHA-256 `0fe2cb15c58ee78be94f82ca2821ddc9b44c256ebd7e63c807f134df5ee528fa`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `9885e6aacad3c7041400bd3a0e8a1d9bd2fa4737b90d95abf7f427990c9e26b5`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### Open in Riina extension 2026-11-24

The extension has a direct toolbar action, a configurable playback menu and
separate page, link, video and audio context actions. Settings → Utilities
opens the bundled browser setup guides. The extension stores the toolbar
preferences and requests access to the active tab when invoked.

In an isolated Linux X11 session, Chrome for Testing 158.0.8127.88 loaded
the extension unpacked. A toolbar click reached the browser's external-link
prompt, then opened Riina and decoded the selected WAV after confirmation.
The link context menu replaced the current media. After enabling the playback
menu in extension settings, **Add to Playlist** appended a third fixture
without changing the current item. The player received the exact signed
query parameters in all three cases. Desktop dispatch used the opt-in
GIO registration and the player from the browser-link activation batch.
The test player closed through its Quit shortcut.

Firefox 160.0.1 loaded the temporary add-on and opened a signed media link
from the context menu through its native external-link confirmation. The
player decoded the selected WAV and closed through its Quit shortcut. The
new Linux build repeated that handoff and both Utilities buttons opened
the correct packaged HTML files through the desktop's registered handler.

The Windows workspace gate and all 60 native engine tests passed, with
updated Utilities and Default Application dialog pixel baselines. The
JavaScript suite exercises all five action encodings, four context targets,
permission scope and rejected URLs. The Windows ZIP assembly and macOS bundle
checks included all 11 extension files, and the setup guides remain available
with URL registration disabled. Strict Apple Silicon cross-Clippy passed.
The grouped fast gate ran the browser and packaging suites with application
and UI tests. Separate Edge and Safari runtime checks and signed extension
packages remain open.

### Shared recent activity and history clearing 2026-11-24

Player menus, Welcome and plugin snapshots share the profile’s Open Recent
list. Welcome resolves the Resume card from the saved local file and uses
the document list for its other rows. The standalone History window and
the File menu keep their independent clear actions. Settings Utilities
clears the archive, Open Recent and the saved Resume entry.

An isolated Linux X11 playback session opened two paused video windows and
a shared History window. Both clips appeared in Open Recent and Playback
History. Escape and closing Settings with the confirmation
open preserved both profile files byte for byte. Reopening Settings left
the previous confirmation closed. Tab and Return accepted the new sheet
and the History window refreshed to its empty state while both videos
remained paused. Closing the first player left the second open. Quitting
the second preserved the empty lists and exited the isolated process.

The headless player regression exercises shared menu and Welcome updates,
independent Open Recent clearing, stale shutdown saves and a new open whose
playlist entry arrives after the ready phase. A separate persistence test
verifies that a writer holding the old revision cannot restore the Resume
entry. The core serialization fixture covers the original preference bytes
before any clear.

The full Windows workspace gate passed with the confirmation changes. The
grouped gate passed with the delayed-playlist follow-up, including the
Windows player and Settings pixel baselines. All 60 pinned native engine
tests and strict Apple Silicon cross-Clippy passed. Native Windows and macOS
dialog interaction remain unverified for this batch.

- Linux application SHA-256 `c5b460b936ab701a6e054234070d20eae9b3b8e0dcc3268401e978c2b5bdc5e2`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Settings Utilities confirmations 2026-11-24

Settings owns the confirmation sheets for restoring alerts and clearing saved
playback progress, history and thumbnails. Restore Alerts shows an acknowledgement,
consistent with IINA v1.5.0 retaining the action without any suppressible alerts.
Progress and history also report the result on the owning Settings window.

An isolated Linux X11 session ran two paused video fixtures. Escape preserved
seeded progress and thumbnail files. Keyboard confirmation cleared progress,
history and thumbnails independently. The thumbnail cache shrank from 17 B
to 0 B, and a symlink and its out-of-cache target were preserved. A regular file
at the progress directory path stayed intact and produced a visible error.
Closing Settings during the thumbnail confirmation preserved a new 18 B entry.
Reopening Settings showed the new size and dismissed the earlier confirmation.
The Quit shortcut exited the isolated player.

The grouped headless regression covers all four actions, including safe initial
focus, Escape, a single callback on confirmation and closing a pending sheet.
The full Windows workspace build and gate, player and Settings pixel baselines,
all 60 pinned native engine tests and strict Apple Silicon cross-Clippy passed.
Native Windows and macOS dialog interaction and matched IINA pixels remain open.

- Linux application SHA-256 `99228dfdf77772fe95bca36ef5b06e4ad6d5082489539eedc58a055c33959aa7`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Shared Log Viewer 2026-11-24

The Window menu and Advanced Settings share one Log Viewer. It reads the
application diagnostic and optional mpv logs, combines subsystem, severity and
case-insensitive message filters, and saves the complete retained log or the
filtered records. Copy preserves the display order of the selected records.
Unchanged polls leave the rows alone and closing the window stops its timer.

The Windows private desktop exercised the native Window menu from two paused
player windows. Both opened the same viewer. Closing and reopening reused that
window, and Quit shut down the isolated process. In Linux X11, the Window
shortcut also reused a single viewer, preserving filters and picking up a log
append on reopen. Control-click and the system clipboard verified two selected
records. A test FileChooser portal exercised full export, filtered export,
cancellation and rejecting a destination that would replace an active log.
The expanded run selected two subsystems, cleared the selections, and appended
76 records to exercise the scrolling list. Follow Latest fully revealed the
newest row, paused while reading older rows and resumed on request. The test
player exited normally.

The two grouped regressions cover record identity across appends, filters,
replacement and partial lines, distinct export snapshots and visibility-bound
polling. The Windows workspace gate and all 60 pinned native engine tests passed
before the viewport adjustment. The final Windows build, grouped app and UI
gate, headless pixel baselines and strict Apple Silicon cross-Clippy passed.
Native macOS interaction, window geometry persistence and matched IINA pixels
remain open. The export run used a test portal. Desktop picker appearance and
interaction remain separate acceptance work.

- Windows application SHA-256 `d3fda4b23129969a3ba31a21810edcb2b84b3b4f9e162b5ffe8893b79c47be1c`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `f5ebaba6f99e3445b1870859d7ea012cb1c2a7b8d463b59a41c98f57703a2b52`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Media Inspector 2026-11-24

Window → Inspector opens one application window for the focused player. The
General, Tracks, File and Status tabs combine playback observations with
read-only libmpv requests. The profile stores watched properties. Closing the
Inspector stops its timer. Switching the player, file or tab discards an
outstanding sample before it can replace newer values.

The grouped regressions cover incomplete requests across tab changes, file
loads and closing the window. Watch edits preserve unrelated settings and
reject a removal if another process changed the list first.

An isolated Linux X11 session started a multilingual Matroska clip and the
moving-square AVI in separate player windows. The Inspector showed the video
details and the English subtitle track without selecting it for playback.
Copying the File tab's path before and after a focus change confirmed that the
same Inspector followed both files. The Status tab's `pause` watch changed from
`yes` to `no` when playback started. Cancelling a watch prompt left the list
intact. Adding and removing another watch, closing and reopening the Inspector,
and quitting preserved the remaining watch in the profile. The isolated player
then exited normally.

A private Windows desktop opened Inspector from the native Window menu of two
players. Both commands reused one window. Closing and reopening it reused the
same window, and Quit exited the test process. The full Windows workspace gate
passed before the final tab and track-label adjustments. The final grouped
app, UI and engine checks, Windows workspace build, all 60 pinned engine tests
and strict Apple Silicon cross-Clippy passed. Native macOS interaction, matched
IINA appearance and keyboard interaction within watch rows remain open.

- Windows application SHA-256 `926354d58e69e4377dac69103756018b3457daef23e9b0813a031181520867fe`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `7f236bd39d9d7cbb5aafa222ba64e9b08e0bb19773bd2c31f0f4454a73d826d8`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Release Highlights and About 2026-11-24

Help opens one Release Highlights window with the bundled notes for the build's
version. On the first release launch the app records that version after the
window opens. The profile regression covers concurrent claims, a dropped claim
and opening the guide for a newer version. About also has one window for the
application and keeps its tab when reopened from another player.

The full Windows workspace gate, the 60 pinned libmpv integration tests and
strict Apple Silicon cross-Clippy passed. An isolated Linux X11 development
build showed the paused moving-square fixture and confirmed the guide stayed
closed at startup. Both player menus reopened the same Release Highlights and
About windows. The guide displayed the bundled 4.2.1 notes, Escape dismissed it,
and About displayed the running libmpv and FFmpeg versions. Quit exited the
test process normally.

A private Windows desktop used a workspace build with debug assertions disabled
for Riina to exercise the release startup policy. On a fresh profile the guide
opened and recorded version 4.2.1. Relaunching with the same profile kept the
guide closed until the Help action. Both players reused the guide and About.
About stayed open when its originating player closed. Both application launches
exited normally.

The bundled notes render inline link labels as text and provide a separate
button for the release page. Matched IINA pixels, native macOS window interaction
and the final Windows release package remain open.

- Windows application SHA-256 `a0cb8cea7e89942fe189d0a71b16711ff301b0850030fe830edd46a82df4228f`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `d93393c0747a72ccdab4c379a4e7dd3c3ae2209aff9c2ddd28eb6e591b8da09b`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Open URL 2026-11-24

The File menu and Welcome share one Open URL window. A typed host and port
receive the default `http://` scheme. A failed load leaves its address ready for
editing. Stop Loading cancels the attempt, and the alternate File action inverts
the preference for using a new player window.

The grouped regressions cover validation, Welcome and menu ownership, and retry
after a cancelled launch. The native engine test uses localhost for an HTTP 401
response, authenticated playback, cancellation and a subsequent load. It checks
that the playlist and both readable transport properties use an address without
credentials. The full Windows workspace gate and all 61 pinned libmpv tests passed.

On a private Windows desktop, two existing players reused the same Open URL
window. Setting the address and invoking Open through Windows accessibility
loaded the localhost clip into the initiating player. The alternate menu action
opened another stream in a third player and kept both existing players open.
Each successful load dismissed the dialog. Quit exited normally.

In an isolated Linux X11 session, a local file URL was rejected before
submission. The keyboard flow showed the implicit scheme, retained the address
after a 404 response, and stopped a request after the server received it. The
next attempt passed an HTTP Basic challenge and played the moving-square
fixture. Reopening from the second player reused the dialog. Escape dismissed
it, and Quit exited normally. The final grouped Windows checks and strict Apple
Silicon cross-Clippy passed after the theme and accessible-input adjustment.

Remembered credentials across application restarts, native macOS interaction,
and matched IINA pixels remain open. The following record covers external
stream loading.

- Windows application SHA-256 `7b22f1ee987287144fee23fcefca0787aa72ce279fb89cd6ff049fa535f92613`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `3987fbfac3b0a001324f20d49a1c5ce292cb3c081ec09be7cd0765185afe58a2`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### External stream loading and Debug Info 2026-11-24

A single URL supplied at startup and an immediately opened browser URL use the
same loading window. A private Windows desktop opened a delayed localhost
stream from the command line. Stop Loading was invoked through Windows
accessibility after the server received the request. The retry and a later
browser activation used the same player. Closing it exited normally.

An isolated Linux X11 session repeated the command-line cancellation and
retried a browser URL after a 404 response. The stream retained the requested
1.5-second start, paused state, 1.25× speed and volume 31. Enqueue added a
playlist item without opening the loading window or requesting the URL. The
new-window browser action opened a second player in the same process.

Help → Dump Debug Info saved both player snapshots in creation order. After
the first player closed, the next report contained only the remaining player.
The session exited normally. The report confirmation dialog was unavailable in
the isolated desktop. The grouped regressions also cover credential removal
from standalone URLs and a closed session whose observations are still retained.

The full Windows workspace gate and all 61 pinned libmpv tests passed. The final
grouped Windows gate and strict Apple Silicon cross-Clippy passed after the
report ownership correction. Native macOS interaction and loading presentation
for mixed or grouped command-line inputs remain open.

- Windows application SHA-256 `e3993a0d1ba67338df7e5b25fda6beeca88104e09566f934f026cdeaf4e0edcf`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `ec1bfaff4873606cca03de4428e100a13841eb894b40cfcf321a60c27096da3d`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Window switching 2026-11-24

The application-owned Window menu follows each player's visible surface, title
and lifetime. The headless regression covers a hidden registration, its
Welcome-to-player transition, stable selection on rename and retirement while
the underlying component is still alive.

A private Windows desktop opened two players in one process. Both native Window
menus listed the players and checked their own entry. A filename containing an
ampersand retained the literal character. Selecting a minimized player restored
its frame and preserved the initiating menu's checkmark. Closing the second
player removed its entry, and closing the first exited normally.

An isolated Linux X11 desktop exercised the actual menu with pointer input.
Selecting the second player restored it and gave it focus. Bring All to Front
also restored it and left the initiating player focused. The desktop captures
showed the second player's checkmark after switching and only the first player's
entry after closing the second. Quit exited normally.

The full Windows workspace gate, all 61 pinned libmpv tests and strict Apple
Silicon cross-Clippy passed. macOS Window and Help menu interaction, Wayland
window activation and comparison with matched IINA pixels still need verification.

- Windows application SHA-256 `b0eab5d5f5629c23730d45536c2cc0f1e1935ea96bdd5e45247adfaeea98984b`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `0ad79bb9d2a8ea18be74ea136832f678b491f3c5452809e204061764e98a37dc`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Grouped startup streams 2026-11-24

The grouped regression checks that a prepared network-first startup selection
retains local filename order and subsequent URLs. The existing native HTTP
test also opens an explicit three-item playlist and verifies the paused first
stream, local file identity and trailing URL.

The private Windows desktop and isolated Linux X11 session each launched a
group containing a delayed HTTP stream, a local clip and a second HTTP stream.
Stop Loading cancelled the first request after it reached the server. Submitting
a replacement address in the same dialog opened the replacement and dismissed
the dialog. The Windows Playlist menu showed all three items in order. Native
Next Media on Windows and the playlist shortcut on Linux advanced through both
remaining items in the same player. The second HTTP stream was first requested
after navigation. Both sessions exited normally.

The Windows workspace gate, all 61 pinned libmpv tests and strict Apple Silicon
cross-Clippy passed. Native macOS interaction remains open. Shuffled startup
continues through the regular playlist path.

- Windows application SHA-256 `69ea4c12840467736759a8b07bf34ddfe99663f3d0ee9197c4b0a9c87cbce1d3`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `6c97ff773b546a6650cedc8d80e9eb11731460992e426e32c90e2b7dcbd33ed7`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Wayland window switching 2026-11-24

An isolated Sway desktop with XWayland disabled opened two tiled players.
The 1280 × 800 desktop capture showed both video fixtures paused. Pointer
selection in the first player's Window menu requested activation for the
second. The protocol trace recorded the compositor's input serial, token
reply and the activation request for the second surface. Sway reported the
second player focused. Closing it removed its menu entry. Closing the final
player exited normally.

The same Linux build passed the isolated X11 checks for minimized-player
restore, Bring All to Front, closed-entry removal and normal shutdown.
The locked Linux application build, strict Linux application Clippy and full
Windows workspace gate passed. The initial floating-window setup did not
produce a stable playback capture. Floating-window transitions and other
Wayland compositors remain open.

- Linux application SHA-256 `6c537f88a3c36ca1989a0da1034933493d2cdd9b2657d1555d7d177a5fa33471`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### macOS launch routing and stdin playback 2026-11-24

The macOS port registers Finder documents, Dock reopen, Quit and browser URLs
alongside Winit's delegate. The deferred initial action lets a cold Finder open
take precedence over Welcome or the Open panel. A folder and a file can be
chosen together in the AppKit Open panel. The windowless menu retains Open
File and Quit. The document-list regression covers order, spaces and Unicode.
It compiled in the Apple Silicon check and still needs a native test run.

The full Windows workspace gate and locked build passed. The windowless
selection regression exercised separate players, grouped playlists and rejected
subtitle-only selections without a GUI. Strict Apple Silicon cross-Clippy and
the locked Linux application build and strict application Clippy passed.

A private Windows desktop fed the fixture through an inherited pipe. An
isolated Linux X11 desktop redirected the same fixture to standard input. Each
application opened one player, decoded the 320 × 180 video, advanced playback
and exited normally. The Finder, Dock and native Open panel workflows still
need a packaged macOS desktop run.

- Windows application SHA-256 `7ed94c9e449e65e1734973198b14fb8339e896e0e0771fab547151051c1276fe`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `22bca8261c8e20af969156c9adc76554332af360d4d8a328994197638e2eaf3c`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Opt-in New Window 2026-11-24

New Window follows IINA v1.5.0's default-off shortcut and opens an independent
Welcome window. The profile regression covers the unset default, the IINA
preference alias and an enabled setting round trip. Existing default profiles
retain their serialized bytes.

A private Windows desktop verified that File hides the command by default.
With the opt-in enabled, two successive File menu activations each opened a
Welcome window and added it to the Window menu. Closing each Welcome removed
its entry while preserving the original playback frame. The saved Open Panel
launch preference did not intercept either New Window command.

An isolated Linux X11 desktop verified that Ctrl+N did nothing by default.
With the opt-in enabled, the same shortcut opened and closed two separate
Welcome windows in succession while keeping the original paused player open.
Both test sessions shut down normally on Windows and Linux.

The full Windows workspace gate, locked Windows and Linux builds, all 61
pinned Windows libmpv tests and strict Apple Silicon cross-Clippy passed.
The native macOS menu and Cmd+N interaction still need a packaged desktop run.

- Windows application SHA-256 `70c28b225201770d021e54134ede8c041bf130226495940ec9f42f3e350094d0`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `fce31d52c0a962f6e096fe643125058c3b980dffa3e6dc74408193d3adf9cc26`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### File and URL open destinations 2026-11-24

The primary File commands follow the saved new-window preference. The modifier
commands invert it, and each label reflects its destination. The windowless
macOS menu opens the shared URL dialog without constructing a player before
submission. Headless regressions cover that dialog route, cancellation, and
the grouping and ordering of files opened without an existing player.

A private Windows desktop exercised both menu entries with the preference on
and off. The four cases each selected a local clip through the native picker
and submitted a loopback stream through Open URL. Each selection played in the
existing frame or opened a second frame as indicated. Changing the preference
in General Settings refreshed both active players’ File and URL labels. Each
test session exited normally.

The isolated Linux X11 desktop passed all four Open URL shortcut combinations
with Ctrl+Shift+O and Ctrl+Alt+Shift+O. Reuse kept the same player and a separate
open kept the original clip available. The four sessions exited normally.

The full Windows workspace gate, all 61 pinned Windows libmpv tests, locked
Windows and Linux application builds, 576 Linux application unit tests and
strict Apple Silicon cross-Clippy passed.
The AppKit Option menu replacements, windowless Open URL on a native Mac, and
the Linux native file picker still need desktop verification.

- Windows application SHA-256 `73c1822ec875147911d32902f0666386145f5d753b1d6a72d40cce692a4dafd3`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `3e8c1d227f2d38e615f1136a908dcc9e3c1f7fad671e1e08f20cda139c80095f`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### History and recent documents without a player 2026-11-24

The macOS File menu can show the shared Playback History archive and open or
clear recent documents when no player is active. Opening through the idle
picker records the selection in one profile update. Finder opens follow the
track-all-played-files preference. Restoring the idle menu keeps commands
available when History outlives the final player.

The regressions open History before attaching players and confirm the same
window retains its search. They also check the persistent archive shared with
later players, Unicode document identity, most-recent ordering and preservation
of resume entries when the document list is cleared.

A private Windows desktop opened History from two players and reused one
window. Clearing Open Recent refreshed both File menus and preserved the
playable History row. History survived closing both players, opened a fresh
player in the same process, and exited normally after the final window closed.
Isolated Linux X11 exercised History from Welcome, focus-based playback
routing, keeping History across player closure and reopening a player from
History. The test process exited normally.

The full Windows workspace gate, locked Windows and Linux builds, 578 Linux
application unit tests, all 61 pinned Windows libmpv tests and strict Apple
Silicon cross-Clippy passed. Finder tracking and the idle AppKit actions and
quit behavior still need a native macOS desktop run.

- Windows application SHA-256 `d506a569e6dd23c6f52b485e97e63eee5072153112f8c42569d6b658f5a5c5c6`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `efdcb0888956ec6b6d4dd84989f4184d1e20ff9d0ef90077a55e0022eefe6639`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### About and Log Viewer without a player 2026-11-24

The idle macOS menus open the application-owned About and Log Viewer windows.
About reads the installed libmpv and FFmpeg versions from a short-lived client
with null output. The AppKit Window menu remains registered while About,
Log Viewer, Playback History or Open URL outlives the final player. Closing
the last visible tool then applies the saved quit policy when appropriate.

Headless tests opened About and Log Viewer before attaching player menus and
verified window reuse. The About test also verified that its close notification
runs after the window hides. The pinned native suite compared the versions
returned by the short-lived client with the values reported by a normal
player before media opened.

The private Windows desktop and isolated Linux X11 session opened both tools
from two players. Both tools remained visible after the opening player closed,
reopened from the remaining player, and closed normally. Both processes exited
after their final player closed. The Linux desktop showed the engine version
labels and log rows while the second clip remained paused.

The Windows workspace gate, all 61 pinned Windows libmpv tests, locked Windows
and Linux application builds, 579 Linux application unit tests and strict Apple
Silicon cross-Clippy passed. The idle menu actions, Window menu registration,
and deferred quit with several tools still need a native macOS desktop run.

- Windows application SHA-256 `7f723d64f8ca9dfaeb2729a37495158aa35a894be3cda1bce0e919bc1f248b0f`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `a33f23f6a59799359eca8082a64945512a9b47577e997deb9cff478698e4c7f1`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Software Update and Help without a player 2026-11-24

The macOS application initializes the per-profile update schedule before opening
a player. The idle menu can open the shared update window and offers the Help
links, Release Highlights and Debug Info. Software Update and Release Highlights
participate in the deferred quit workflow when they outlive the last player.

The headless update regression covers the first and second launches, declining
automatic checks, and a manual check that joins an in-flight request. It asserts
that player and application commands use the same window and preserve the saved
consent choice. Its update result is supplied locally. The release guide regression
opens before a player connects. Debug Info can produce a zero-player report.

A private Windows desktop checked the live release service, retried from the
same window and preserved paused playback. Release Highlights reopened the
same guide from Help. The test process exited normally. An isolated Linux X11
desktop exercised update consent, saved the Escape dismissal as disabled and
opened the manual update window afterwards. A separate isolated Linux run
saved debug reports showing two players and then only the remaining player.
The report confirmation dialog was unavailable in that desktop.

The Windows workspace gate, all 61 pinned Windows libmpv tests, locked Windows
and Linux application builds, 580 Linux application unit tests and strict Apple
Silicon cross-Clippy passed. The idle AppKit actions, Help search, and shutdown
with these windows open still need native macOS verification.

- Windows application SHA-256 `b915def17e721fb123e918a52738b3a9c518ab7868bedc244058a135a71bb323`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `adab5ac9c2cda6b41414f31ddf392c2648f63e0cb3281baca133c41606df5fa6`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Profile-backed Settings initialization 2026-11-24

Settings now projects fields from the saved profile before installing
player-specific actions. The application updater and playback power services
can attach to the form with no player. The main Settings regression tests use
the same form factory as the application. Headless coverage includes a saved
profile and Utilities callback without a player, update and power edits
across two forms, an invalid launch choice alongside a decoder edit, and
screenshot edits that preserve a saved AVIF format and custom filename
template outside the form.

A private Windows desktop opened and reopened the same Settings window during
paused playback. Changing the opening policy updated the native File menu
and persisted across restart. Both test processes exited normally. On isolated
Linux X11, the Utilities workflow exercised defaults, progress, history and
thumbnail actions, cancellation and reopening. The test process exited normally.

The Windows workspace gate, including the software-rendered player and
Settings comparison, passed. All 61 pinned Windows libmpv tests, locked Windows
and Linux application builds, 583 Linux application unit tests and strict
Apple Silicon cross-Clippy passed.
The app-owned Settings window and its AppKit menu entry remain to be connected
and need native macOS verification.

- Windows application SHA-256 `2a2647ddc1413cbe2ff407984179d1748334f3da7bd9494aed131952242560c4`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `5f36224470649363a8e8bd1007b1fb04f1ff12d1cc5992f9ec87ba7b5cd7baaa`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### macOS Settings before playback 2026-11-24

The idle macOS application menu registers Settings with Command-comma. The
application-owned form loads and edits the profile without a player. It uses
the application updater, on-disk history and plugin host, along with the
folder, key binding and subtitle controls shared with player Settings.
Closing the form releases its tools and notifies the application's window
lifecycle. When Welcome already has a configured player, the menu can use
that player's Settings actions.

Headless tests open and reuse the form, edit settings across sections, and
verify that a concurrent save keeps unrelated nested fields. Other cases
cover validation before a profile is written, visible error feedback,
preserving a credential when its keyring write fails, and keeping
credentials out of the profile.

A private Windows desktop opened Settings during paused playback. It
cancelled the screenshot folder picker, reopened it, selected a folder and
verified the saved path. A General setting changed the native File menu,
survived restart and left playback paused. Both processes exited normally.
The isolated Linux X11 Utilities run covered confirmations, cancellation,
history, saved progress and thumbnails, then quit normally. The Windows
workspace gate and software-rendered player and Settings comparisons passed.
Locked Windows and Linux application builds, 586 Linux application tests,
all 61 pinned Windows libmpv tests and strict Apple Silicon cross-Clippy passed.

Native macOS verification still needs to cover the menu shortcut, folder and
subtitle pickers, focus and windowless shutdown. An idle form left open when
playback starts continues to edit defaults for subsequent players.

- Windows application SHA-256 `02c65b8cca07a9acade491635cc94804a7ec86b9e6be7f22b04b4bcd30378655`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `d614aadcb5ddb148d33247ce9597c440246753f554846efcd9e4987582b06d11`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Finder plugin packages and installer review 2026-11-24

The macOS bundle declares the IINA plugin archive type as an alternate
handler. The first archive in a Finder document group opens the Plugins
pane and follows the same review as a package selected in Settings.
Local and GitHub installs validate the package on a worker. The owning
Settings window asks before a new installation or a replacement. An
approved compatible package can start after its grants are saved.

Regression tests cover mixed Finder document groups, invalid archives,
discarded reviews, enabling approved packages, stale replacement
reviews and rollback after a grant write fails. A second writer cannot
reserve the package directory while an earlier placement is rolling back.
Bundle tests validate the file extension and ZIP type declaration.

On a private Windows desktop, cancelling an initial package left it
uninstalled. After approval, the package was installed and enabled.
Cancelling a replacement kept the previous version and grants, and later
approval installed the replacement with its reviewed grants. Playback
stayed paused and the test process exited normally. The Windows workspace
gate, locked Windows and Linux builds, strict Apple Silicon cross-Clippy
and all 61 pinned Windows libmpv tests passed.
On isolated Linux X11, the Utilities confirmations, reopening Settings and
normal shutdown passed. The Linux application suite passed 592 tests.

Native macOS verification still needs Finder delivery for cold and warm
launches, Settings focus, the review sheet and closing it during shutdown.

- Windows application SHA-256 `338fd4b5da0cbe592b8c75357c5956f8de6356c4c566585abad7ab11a3b71c83`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `8f1b90fe164e9381e60535a79d4ef4691a01dc74bb8d47ce2f871881e85a887d`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### macOS global plugins before playback 2026-11-24

macOS startup loads enabled global plugin entries before playback. Global
requests can wake the application to open a standalone tool, create a
player or present a dialog. Changes to plugin tools and application dialog
closure participate in the application's quit policy. The application
checks WebView frames while a standalone tool is visible and uses host
wake notifications while idle.

A host test loads two installed packages with only one enabled and no
player registered. It observes the enabled package opening a standalone
surface and reserving a player, then disables the package and checks that
both resources retire and the application receives a wake.

Private Windows and isolated Linux X11 desktop runs answered a plugin's
startup confirmation, opened separate global and player tools, and closed
the player tool independently. The Windows Plugin menu reopened the same
global window during paused playback. Both test processes exited normally.
The Windows workspace gate, locked Windows and Linux builds, 593 Linux
application tests, 61 pinned Windows libmpv tests and strict Apple Silicon
cross-Clippy passed.

The windowless AppKit routes, native dialog focus and deferred quit still
need a native macOS desktop run.

- Windows application SHA-256 `78aa1a537f35173d80a503b31404551933c51253a48be57cab45e3bad5788a05`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `39b98b751459870e3f0106b0cba9342da13bd6e9ce9d43bae8ff9ec039a342e2`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### macOS Plugin menu before playback 2026-11-24

With no player open, the application menu offers Manage Plugins, global
actions, the global Developer Tool and Reload All Plugins. Manage Plugins
selects the Plugins pane in application Settings. Menu sections use the
profile's package order, with nested items and overflow under More. Menu
updates published during tracking appear after the current menu closes.
Global consoles remain attached to their own realm and close when it stops.

The windowless host regression covers a selected nested action, a disabled
parent, action-driven checkmark changes, and reload with a reused action ID.
An action from the old realm is discarded. Disabling the replacement clears
its menu, player request and standalone window.

The Windows workspace gate and locked Windows and Linux builds passed, with
629 Windows application tests, 593 Linux application tests and 61 tests against
the pinned Windows libmpv. Both isolated desktops answered the startup prompt,
opened separate standalone tools and shut down normally. On Windows the native
menu also opened both developer consoles, which closed independently. The
first immediate standalone-window reopen timed out. After a short interval
following close, the same named action reopened the original window and
playback stayed paused. Apple Silicon cross-Clippy passed. Native macOS menu
tracking, key equivalents, Settings focus, console behavior and shutdown still
need a Mac desktop run.

- Windows application SHA-256 `0880e01b64bc9129de291176ca1a423ac4a06372998340b48919c41252d7fbbf`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `581bb56b6016a0fbf7c9681daedf17aef694a6757d6ef8382fcf4d708e9ee7ec`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Standalone plugin close, reopen and resize 2026-11-24

Standalone window updates retain explicit open requests and the frame axes
supplied by the plugin. The core test covers coalesced updates, repeated
values and invalid frame edits. The host test covers the same document across
close and reopen, pending visibility, and rejected failure notifications
from an older presentation.

On a private Windows desktop, the plugin restored a previously requested
width after a native move and resize, preserving the current X, Y and height.
The global window reopened six times immediately after the native close.
It retained the same window handle. The developer consoles remained
independent, playback stayed paused, and the exact process exited normally.

The Windows workspace gate and locked build passed. The pinned Windows
libmpv suite passed all 61 cases with two test threads after four timeouts
during the run that overlapped the desktop test and Linux compilation.

On isolated Linux X11 and native Sway Wayland with XWayland disabled, the
global WebView kept the same window while the first player closed. Its Settings
and Quit shortcuts routed through the surviving player, and the exact process
exited normally. The locked Linux build and 593 application tests passed.
Apple Silicon cross-Clippy passed. Native AppKit activation, frame geometry
across displays and the pending-window quit policy still need a Mac run.

- Windows application SHA-256 `0611a8f8dabca303b11766ce5b6f25d2bc8ef7ade774b217084863702f86c379`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `84ca70f2738e510d4fb3a701a0a2aa68795d25b36c0ada2ff4ae714952e829f2`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### macOS application Edit and Services menus 2026-11-24

The idle and playback menu bars share Edit, route Close to the key window and
register their Services submenu with AppKit. The idle application menu adds
Hide Others and Show All. The New Window row and shortcut follow changes to the
saved preference while the application is idle.

The headless editor check exercises two real Slint text items. It confirms that
edits require focus, read-only text can be selected and copied, Unicode clipboard
text survives paste and undo/redo, and a retired window cannot accept a command.
The Windows workspace gate and locked build passed, as did 594 Linux application
tests and Apple Silicon cross-Clippy. Native macOS checks still need to cover
shortcut and click delivery to Slint and WebKit, Services across menu changes,
the selected window for Close, and menu enablement when no edit is available.

### macOS playback menus without an open player 2026-11-24

The macOS application bar retains Playback, Video, Audio and Subtitles before
playback and after the last player closes. It reads the same catalog as the
player. Media-dependent commands are unavailable, and shortcuts and submenu
labels follow the saved profile. Playback offers Go to Screenshot Folder,
which uses the same directory opener as the player. The File menu shows
its current-media commands disabled until a player can handle them.

The headless catalog test covers section order, nested choices, saved filter
names and updating shortcut hints. The Windows workspace gate and locked
build passed, along with 595 Linux application tests and 61 pinned Windows
libmpv tests. On a private Windows desktop, the active player retained all
four native menu sections, kept the fixture paused through a plugin workflow,
and exited normally. Apple Silicon cross-Clippy passed. A native Mac run
still needs to check menu navigation, inactive shortcuts and Finder opening.
That batch left Video and Audio Filters tied to playback sessions.

- Windows application SHA-256 `c4b6dc4983d14f669ccddbfe1fb461575a7bca89acb7d60bf2d7f01a6f319a93`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Application-owned audio and video filters 2026-11-24

The Video and Audio Filters commands open one editor of each kind for the
profile. The idle macOS menu can open them before playback. Saving presets and
editing their shortcuts work with no open player. The active filter chain follows
the last active playback window. Closing a player leaves a visible filter editor
available for preset editing.

The Windows workspace gate passed, including the software-rendered player and
Settings baselines. Headless tests saved a preset before playback, routed commands
between two players, rejected an edit after the media generation changed, and
kept the same editor after both player routes closed. Profile-store tests merged
edits from independent profile views and rejected a stale removal. The locked
Linux application build, 597 Linux application tests and strict Apple Silicon
cross-Clippy passed. Native macOS checks still need to cover opening from the
idle menu, adopting a Finder-opened player, the LUT picker and final-window
shutdown.

On a private Windows desktop, the native Video and Audio menus opened separate
editors. Reopening reused the same video window, and a saved video filter became
active while the fixture stayed paused. Both editors stayed open after the
player closed. Closing the final editor shut down the isolated process normally.
The separate pinned libmpv suite passed all 61 tests.

- Windows application SHA-256 `99d96d622d03f36cf5edff582c9f8d4fa82e5da81ac6efd9906d08655c1de567`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Bundled interface languages 2026-11-24

The Russian and Arabic catalogs cover interface labels in Welcome, Open URL,
Playback History, Log Viewer, About, and the audio and video filter windows.
English is the fallback. The catalogs also localize basic URL validation, the
About version status and log counts. Main menus, Settings, player controls,
technical filter labels and some runtime messages still need translations.

The Windows workspace gate passed, including the English player and Settings
software pixel baselines. One headless workflow switched between English,
Russian and Arabic, activated a Russian Welcome button, checked the long
authentication caption against the bounds of a narrow dialog, and verified
plural forms and Arabic text with an existing playback timestamp. The fast
gate selects the same widget and visual group for catalog-only changes.
All 65 Linux widget tests and Apple Silicon cross-Clippy passed. Native
macOS rendering still needs a desktop check.

On a private Windows desktop, the native menus opened Open URL, Playback
History, Log Viewer, About, and both filter windows under their English
titles. The fixture stayed paused through all six windows and Riina exited
normally after closing them and the player.

In isolated Linux Wayland sessions, the Russian and Arabic Welcome windows
opened their localized Open URL dialogs at 380 × 250. The Russian
authentication caption wrapped onto two lines with the complete text visible.
The Arabic caption and footer controls fit on the same client size. Both
processes exited normally after closing the dialog and Welcome.

- Windows application SHA-256 `6a0e8fc8a7dd994449719ce8afa7e8fefbc53fd7e77683e4777d5b18c694459f`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `929f1cbffb02d26aa3b52ebd7de3981e6a2f0bdc9016e84a33b580222c103be2`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Localized playback menus 2026-11-24

The Playback, Video, Audio and Subtitles menus use the bundled Russian and
Arabic messages on the shared player and the framed Windows owner. The idle
macOS catalog supplies the same titles and shortcuts. Its screenshot folder
and filter editor actions use keys from the catalog. Saved preset names,
device names, and provider names remain values supplied by the respective models.

The Windows workspace gate passed, including the player and Settings
software pixel baselines. The catalog test compared menu nesting, shortcut
bindings, separators and idle action identities in English, Russian and
Arabic. It also checked that a preset with the same name as an idle command
remains a preset. The Win32 menu test refreshed English, Russian and Arabic
readouts in place, including a value before its caption, while the menu
handles and video client bounds stayed stable.
The Linux application suite passed 596 tests and the widget suite passed 65.
Apple Silicon cross-Clippy passed. The live AppKit menu still needs a native
macOS check across languages.

On a private Windows desktop, native menu actions on a paused fixture
updated speed to 2×, volume to muted, and both delays to 0.5 seconds.
The player kept its pause state and frame bounds. Video Filters opened
and closed through its native menu action, and the test process exited normally.

In isolated Wayland sessions at 1070 × 640, the four menus displayed Russian
and Arabic titles and shortcuts. The Video Filters shortcut opened its
localized editor in both sessions, and both processes exited normally.
A 320 × 180 Russian capture showed that the in-window menu bar clips the
families at the right edge. The following batch addresses narrow menu access.

- Windows application SHA-256 `2db0858b5a9f480226413914d1d006b6fb26e019e30c233ab4caca0214b8c414`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `e3192bfec9cceb23b4a0528d4c364106c2b29efadb275159d81da00035c3501d`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Compact Linux player menus 2026-11-24

The compact menu regression clicks the Menu button at the top of a 320 × 180
client. It checks all ten families in the scrollable root, a bounded Video
submenu, the Back action, shortcut text and the Video Filters action. Resizing
to 1080 × 660 closes the popup and restores the regular bar.

The Windows locked build and workspace gate passed, including the headless
player and Settings pixel baselines. The null-output engine suite passed 61
tests with the pinned Windows library. Apple Silicon cross-Clippy passed.
The Linux application suite passed 597 tests and the widget suite passed 65.

Private Sway Wayland sessions with XWayland disabled exercised a paused
fixture at 320 × 180 in Russian and Arabic. The compact bar stayed above
the menu. Keyboard traversal revealed Help at the end of the root, and the
pointer Back row reopened the root from Video. Both sessions opened Video
Filters from the scrolled submenu and from the direct shortcut, restored the
wide bar at 1070 × 640 and exited normally.

A private X11 session with Openbox exercised the same Russian compact menu,
opened Video Filters by keyboard, restored the wide bar and exited normally.
Both Linux desktop checks used the same application and libmpv build.

- Linux application SHA-256 `dec7aade65b40d91e95c32a55dd6eb6619daccaa99c3c9ed73d93394018a6305`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Localized application menus 2026-11-24

The application, File, Edit, Plugin, Window and Help menus use the same
English, Russian and Arabic messages on the player surfaces. AppKit uses
the same catalog for its idle application commands. Recent document titles
and plugin-contributed labels come from their own models.

The shared regression checked all ten menu families, translated File
alternates, shortcut hints and command delivery in the three languages.
It opened a localized plugin overflow menu and routed its sixth action
with the original token. The Win32 test sent popup notifications through
each localized Plugin submenu and checked that the adjacent File submenu
did not trigger a plugin refresh. The full Windows workspace gate and
locked build passed, including the player and Settings pixel baselines.
The Linux application suite passed 598 tests and the widget suite passed 65.

On a private Windows desktop, the English native menus opened and closed
About, Playback History, Plugin Settings, Log Viewer and Release Highlights.
The fixture stayed paused, the player frame remained stable and the process
exited normally.

In private Sway Wayland sessions without XWayland, the Russian and Arabic
menus at 320 × 180 opened and closed About, Playback History, Plugin Settings
and Log Viewer. Both restored the localized wide bar at 1070 × 640 and exited
normally.

Apple Silicon cross-Clippy passed. The idle-to-player menu handoff, Services
registration and Edit responder forwarding still need native macOS tests.

- Windows application SHA-256 `05aa59a23b56cb544f0f018035269162ef2e017ebc5154328adf55cc84ed4176`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `167e7aab1add62ac141d2059391d09bb101e87ebe0bdc94025d1fd98cf32a079`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Scrollable regular Linux menus 2026-11-24

A baseline capture from `d46ef93` at 1070 × 180 showed only the first few
Video rows. The popup covered part of the menu bar, and End left the same
rows visible. The candidate presents both the regular bar and the compact
Menu button through the in-client popup.

The widget regressions exercise the compact root at 320 × 180 and the
regular Video menu at 1070 × 180. They check panel bounds, repeated End
requests, a selected saved preset in the adjacent submenu, the Video Filters
action, hover switching to File and dismissal by click or Escape.
The Windows locked build and workspace gate passed, including the
software-rendered player and Settings baselines. Apple Silicon cross-Clippy
passed. The Linux application suite passed 599 tests and the widget suite
passed 65.

In private Sway Wayland sessions, Russian and Arabic exercised Video Filters
and the saved preset submenu at 1070 × 180 and 320 × 180. The direct shortcut
opened Video Filters again after resizing to 1070 × 640. The horizontal
centers of all ten Russian captions matched the baseline capture. A private
X11 session reached the last Video rows with the mouse wheel, switched to
File on hover, and opened Video Filters using the menu and the shortcut.
All test players exited normally.

- Linux application SHA-256 `9fee2299b686a9b0da21c400a1178620ac5dc37b761f18b2defc8bf57e9e6d11`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Localized Settings navigation and General search 2026-11-24

Russian and Arabic cover the Settings title, sidebar, page and section
headings, search labels and the General controls. Search keeps a stable
target for each displayed result and includes General titles alongside the
existing English aliases. Selecting a control inside a General disclosure
opens that disclosure and reads the live scroll target.

The regression used a 600 × 480 Settings client. It selected the localized
History result by keyboard, then activated the localized Music Mode artwork
result found with an English phrase. Both languages reached the expected
controls. The full Windows workspace gate passed, including the English
player and Settings software pixel baselines. Apple Silicon cross-Clippy
passed.

The locked Windows build also passed a private desktop test. The native
accessibility controls selected the History search result and changed
recording off and back on. Both edits persisted, the physical player frame
and pause state stayed stable, and the player exited normally.

The Linux application suite passed 600 tests and the widget suite passed
65. In private Sway Wayland sessions with a 600 × 480 Settings client,
Russian and Arabic search reached History, the Music Mode artwork
disclosure and the screenshot clipboard setting. History changes persisted
in both languages, and the test players exited normally. Follow-up captures
confirmed the shortened captions fit the visible controls.

- Windows application SHA-256 `d20ac9c8e7c081d54608c5bd355133d433106422f681c86cbff71d3e8759ac72`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `50f8015774dd9c8eac35213f68e4c4487af21280f08ca5370c722d6498e7ac16`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Localized Interface, Video and Audio Settings 2026-11-24

Russian and Arabic captions cover the Interface, Video and Audio controls and
their Settings search results. The regression covers translated results,
disclosure expansion, runtime Live Text availability, and the tone-mapping
scroll range at 600 × 480. Choice tests cover tone-mapping order, the
ReplayGain and gapless enums, and preservation of a disconnected audio
device's recorded name and description.

The Windows workspace gate passed before the narrow-window follow-up. The
final focused gate passed with strict Clippy, 639 application tests, the
widget tests and all 51 software-rendered pixel baselines. The longer
Interface card shifted six pixels at the bottom of one scrollbar thumb.
The other 50 baseline files matched exactly.

The locked Windows build passed a private desktop test. Selecting the
English search results through native accessibility reached OSD seek
suppression, HDR target-peak override and the Audio device selector. Both
edited switches saved in each direction. The player retained the same
physical frame and paused state and exited normally. All 61 null-output
libmpv tests passed with the pinned Windows DLL. Strict Apple Silicon
cross-target Clippy passed.

The Linux suite passed 602 application and 65 widget tests. In private
Wayland sessions at 600 × 480, Russian and Arabic searches reached OSD
suppression, the expanded target-peak setting and gapless playback. Both
languages saved and restored the OSD and target-peak switches and displayed
the localized gapless choices. The players kept their original frames and
exited normally. Captures confirmed the fullscreen time-and-battery
caption fits on its own row. The Russian OSD sidebar label and two Audio
captions still truncate at this width. The Arabic target-peak range needs
left-to-right isolation for its digits.

- Windows application SHA-256 `a5f29b44b87648999894850dfcd21633fc8cc6bb0c3cd77cefbee50a434a86af`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `141f1d3be93caa94f86c47381d67ea2cddd0d35e81352ff572b7b9ee798d2d5f`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Controller clocks and center snapping 2026-11-24

The controller displays either duration or remaining time. The elapsed and
right labels share the saved precision. Settings can scale remaining time
by playback speed and disable snapping within five points of center. The
older profile defaults retain the duration display and center snapping.
Tests cover profile migration, precision rounding, paused multi-player
updates and preservation of unrelated saved preferences.

All 62 native Windows null-output tests passed. The added engine regression
changed playback speed to 2× while paused, compared both remaining clocks,
and verified that both became unavailable on stop.

The Windows workspace gate passed with 640 application tests and all 51
software-rendered visual comparisons. The Interface settings baseline changed
only in the scrollbar thumb after adding the controller rows. The Linux
application and widget suites passed 603 and 65 tests during the batch.

The locked Windows executable passed the private desktop scenario. The right
label switched to remaining time, and the native menu listed all four
precisions and checked the saved 10 ms option. At 2× speed, changing Settings
reduced the paused countdown from `-00:05.00` to `-00:02.50`. The center
snap setting and clock options persisted together. The player retained its
original physical frame and exited normally.

The final locked Linux executable opened the same controller options under
Wayland. A pointer click toggled remaining time, and the precision menu
saved the 10 ms option. The paused countdown displayed `-00:02.50` after
enabling speed scaling at 2×. A three-point horizontal drag stayed centered
with snapping on and saved the offset with snapping off. The player retained
its frame and exited normally.

At 600 × 480 under Wayland, the Russian OSD sidebar label and the two wrapped
Audio captions fit. The Russian Key Bindings sidebar label still clips at
that width. In Arabic, the brightness range read `10–10,000` and the saved
400-nit value remained visible.

Strict Apple Silicon cross-target Clippy passed with the AppKit alignment
feedback connected. Physical trackpad feedback and native macOS interaction
remain to be verified.

- Windows application SHA-256 `f8c2fc6accc0547cd99af3afd7e626cda71100163bdd6ad6e3e8d777ff4cd4af`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `d26234beae74eca1b00800de9206c2da2199d01415f5659b80dd79e3290b02fa`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Subtitles, Network and Control Settings localization 2026-11-24

The Russian and Arabic catalogs cover the three pages and their search
results. Searching for the subtitle paths opens the Advanced disclosure.
Search takes the Network feedback results to the switches near the bottom of
Cache and Control results to their input group. The subtitle auto-load and
encoding selectors preserve the same item order and engine values across
languages. The Russian Key Bindings navigation label fits the narrow sidebar.

The Windows workspace gate passed strict Clippy, 641 application tests,
79 Python checks and all 51 software-rendered visual comparisons. Review
updated two baselines. The Subtitles image shows the default auto-load choice,
and the Network image shows the startup buffering switch centered in its row.
Strict Clippy passed for the Apple Silicon application target. Native macOS
rendering and interaction remain to be verified.

The locked Windows workspace built successfully. On a private Windows
desktop, native accessibility search reached the subtitle paths and encoding,
the seeking indicator, and the right-click action. The Windows test saved and
restored the seeking indicator, kept the player paused at the same frame
geometry, and exited normally.

The locked Linux application ran both languages in an isolated Wayland
session at 600 × 480. Search opened the relevant controls. Editing the
subtitle path, choosing an encoding, toggling the seeking indicator and
changing the right-click action all saved the expected values. Both player
windows retained their frames and exited normally. The Arabic capture shows
the encoding identifier and extractor syntax in left-to-right order. The
Picture-in-Picture mouse choice still truncates in both narrow menus.

- Windows application SHA-256 `079725caf9ed9106c42d3489cfe586248bb2235beb98f119c6d2ba6c12d90c3d`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `6ad6d14242db08d34868ab168cab5b9911cdee845f4bb9e2991da6d959739d13`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Key Bindings, Advanced, Plugins and Utilities localization 2026-11-24

The four pages expose localized search results. Activation reveals the
settings group and leaves the choice or command to the user. The Plugins
page scrolls the installed list, and plugin information and permission
reviews translate the application text while preserving package metadata.
The Utilities confirmations keep the current cache size in the message.

The software-rendered comparison reports differing baselines together.
An isolated validation withheld the Advanced and Utilities baselines.
A single run failed with both filenames and saved both actual images.

The final Windows workspace gate passed strict Clippy, 643 application
tests, 79 Python checks and all 51 software-rendered comparisons.
Strict Clippy passed for the Apple Silicon application target. Native macOS
interaction remains to be verified.

The locked Windows workspace built successfully. A private desktop test
used accessibility to find controls on all four pages and saved Display
raw values. A local fixture requested the Show alerts permission. Declining
the native review left the profile without a grant. Both private test players
kept their paused frames and exited normally.

At 600 × 480 on an isolated Wayland desktop, both language runs created and
saved an assigned keyboard profile, changed and saved a log level, scrolled
to the eighth local plugin, and read its translated permission. Both opened
and cancelled the thumbnail confirmation and exited normally. The shorter
Picture-in-Picture labels fit in both menus, and the Arabic confirmation
showed the size as `343.0 KiB`. Some built-in key-binding action descriptions
and runtime messages still appear in English.

- Windows application SHA-256 `70e40aaa8af78aac91466357384941d885b8fcdd73071539ffad2c4040642897`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `6275bca273aa11d0c9cde6345f61f4dafa4c6665e98a5d2a69ad171e07ba5924`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### macOS Touch Bar playback controls 2026-11-24

Each player window owns its own AppKit bar, with playback and time displays,
a timeline using the player's sampled thumbnails, and optional transport and
volume controls. The second clock defaults to remaining time and shares its
saved mode across windows using the same profile. The existing clock precision
and speed scaling apply to both places. The fullscreen Escape replacement
follows the active keyboard profile.

The full Windows workspace gate passed strict Clippy, 643 application tests,
51 software-rendered comparisons, and 79 Python checks. The locked Windows
workspace and Linux x64 application builds passed. The full Apple Silicon
application source passed strict Clippy across all targets in the app crate.

The Windows native engine suite passed all 63 cases. The new null-output
playback test accepted an exact seek on the current file, then retained the
replacement file's position and paused state when the previous file's seek and
resume commands arrived.

Physical Touch Bar layout, customization, gesture delivery, and the handoff
between active macOS windows still need a native desktop session. Rewind and
Fast Forward currently use the app's existing speed controls. The configurable
IINA on-screen arrow actions remain open.

### Configurable controller arrows 2026-11-24

Interface Settings offers playback speed, playlist navigation and 10-second
seeks. The on-screen arrows and Touch Bar share the selected action. The Music
Mode arrows move between playlist entries. The speed tests cover
direction changes, short and long presses, and changes in pressure during a
press. The application test covers all three command routes and keeps the
controller visible while an arrow is held.

The full Windows workspace gate, all 63 native playback tests, the locked
Windows and Linux builds, and the strict Apple Silicon source check passed.
The new Settings row changed eight pixels on the Interface scrollbar in the
software-rendered suite. The updated comparison preserves the 750 × 670 capture
size. Physical macOS Force Touch and Touch Bar delivery remain open.

On a maximized player in a private Windows desktop, a short pointer press
retained 2× speed. A long press on the opposite arrow restored 1× after release.
Settings search reached the arrow selector. The native selection saved Seek
and Playlist modes. Pointer presses in Seek mode moved the paused clock from
0 to 10 seconds and back. Playlist mode moved to the next video and returned.
The Settings and player windows closed, and the test process exited normally.

An isolated Wayland desktop used the saved playlist mode to switch from the
first paused video to the second and back. The 900 × 540 frame and window
identity stayed the same. The tested process exited normally.

- Linux application SHA-256 `a58c129e843434dbb3d98bc5ca4e7233170ac0311c518244206ded752e18a697`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Windows application SHA-256 `31fbfa27eec0f47c869847f31d61bd39a4e2b7a951d04e52265886ca82ef51a3`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Retained final thumbnail 2026-11-24

The pinned Windows engine reproduced a thumbnail extraction failure on a
35-second synthetic clip. The decoder had delivered 100 samples through
34.650 seconds when the final capture hit the Live Text pause check. The same
clip completed all 101 samples through 34.999 seconds using the dedicated
thumbnail capture request.

The native thumbnail test now extends the existing fixture into that 35-second
clip and checks the final timestamp. All 63 native tests passed against the
pinned Windows engine. The scoped Windows source gate, both locked application
builds and the strict Apple Silicon source check passed.

An isolated Wayland application run wrote 101 JPEGs and a manifest for the
same clip in its own cache. The manifest covered the final sample at 34.999
seconds. The test window closed and the application exited normally.

- Linux application SHA-256 `3211a854a947d88f051faaeaa57916b334cbef7e6ae0a4af5b984d08f40e32d1`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Touch Bar and controller platform boundary 2026-11-24

The adapter owns Touch Bar registration, AppKit pressure and alignment
callbacks, and the macOS Settings form connection. The shared timeline cache
supplies both consumers. The cache regression verifies that a snapshot-bound
lookup rejects a replacement file or a file still loading, and that the
timeline still finds the preceding sample.

The full Windows workspace gate and the locked Windows and Linux builds
passed. In a private Windows desktop, Settings saved both arrow modes, the
player sought forward 10 seconds and back, and the playlist returned to the
first video. The isolated process exited normally. In an isolated Wayland
desktop, the cache stored all 101 JPEGs through 34.999 seconds and the player
exited normally. The Apple Silicon and Intel Mac targets passed strict Clippy.
Native macOS playback, Touch Bar delivery, and physical pressure feedback
remain open.

### Now Playing timeline artwork 2026-11-24

Now Playing uses the completed thumbnails of the current media when neither
cover art nor Quick Look is available. The shared cache regression covers
incomplete and superseded media, timestamps between samples, exact timestamp
boundaries, and the first frame. Artwork requests can be cancelled without
joining the extraction worker on the UI thread.

The full Windows workspace gate passed, including the headless player and
Settings pixel comparisons. Strict application Clippy passed for Apple Silicon
and Intel Mac. The locked Linux application build ran in an isolated Wayland
session, persisted all 101 JPEGs through 34.999 seconds, and exited normally.
Native macOS still needs a Control Center check for artwork priority, media
replacement during Quick Look, and window shutdown while extraction is pending.

- Linux application SHA-256 `54abb5f4af62b4cd7e06bf352024417277e988837b4d19516620b7df7123d08d`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### macOS Now Playing window ownership 2026-11-24

The application registers one MediaPlayer endpoint. Switching players changes
the playback state and artwork source together. The focus-selection regression
covers two players, focus moving outside the player windows, and falling back
to the previously focused player after the owner closes. The remote-command
identity regression covers both a window change and a new file in the same
window. Sleep notifications come from the workspace notification center.

Both regressions passed in the full Windows workspace gate, alongside the
headless player and Settings pixel comparisons. Strict application Clippy
passed for Apple Silicon and Intel Mac from Windows.

Native macOS verification still needs two players playing different files,
media keys and Control Center controls during a focus switch and file change,
owner shutdown, app deactivation and reactivation, and a sleep/wake cycle.

### Single-file folder discovery 2026-11-24

The 64 pinned Windows engine tests passed. The folder regression covers one
open versus a grouped open, a manual append that overlaps discovery, a stale
scan after navigation, and an item removed from the same folder. The worker
compares ordinary and verbatim Windows path spellings when excluding duplicates.

An isolated Windows desktop launched the middle of three clips. The native
playlist showed both neighbors in natural order. The test opened the sidebar,
selected the first clip, removed it with Delete, and played the last clip
with Return. The playlist retained the removal and playback remained paused.
The exact test process exited normally.

- Windows application SHA-256 `7e40ca5ccf92a3e18cad580116f76448e86fb1eb8f8a7f3eef23aee97ecf954a`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Playlist keyboard and clipboard 2026-11-24

The main sidebar and Music Mode expose focused Cut, Copy, Paste, Select All
and Delete actions. Paste resolves a destination from the observed playlist,
expands local folder references off the UI thread and inserts before the
selected row. Inserts retain the focused row as its index changes. After Cut
or Delete, keyboard focus can move to an adjacent surviving row. AppKit's
Edit menu checks for a focused text input before routing an edit to the playlist.

The Windows workspace gate passed. Its 69 widget checks include editing keys
in both playlist surfaces and Up Arrow after an insertion shifts the focused
row's index. The headless player and Settings pixel comparisons passed.
Apple Silicon and Intel Mac application source checks passed for the Edit menu
integration before the final shared focus and menu shortcut changes. Native
AppKit clipboard and menu validation still need a macOS session.

The final shared-menu change passed strict Clippy, all 70 widget checks,
and the headless pixel comparisons in the scoped Windows gate. The new
widget check covers a menu accelerator that also serves as a playlist key.
In an isolated Linux X11 desktop, a paused player copied and pasted a row,
inserted a native file-list folder in natural order, cut and restored a row,
and removed the two occurrences of a sibling before advancing. Keyboard focus
stayed usable between edits. Playback stayed paused at the original volume.
The removed sibling stayed out of the playlist and the process exited normally.
The same binary passed an isolated Sway Wayland session with XWayland
disabled. A native GTK window offered a file-list folder. Riina inserted its
clips in natural order before the chosen row. The test also exercised Copy,
Cut, Paste, Delete and Return in the sidebar, kept the original volume and
paused state, and observed normal exit of the exact player process.

- Linux application SHA-256 `4acfc31f3f6ffde736fa4f8f7e502d16653574a128fcd4bf3a5d0077a377fc89`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Native playlist clipboard formats 2026-11-24

Local file selections now publish both a file list and plain text on Wayland
with data-control support. The file list uses CRLF framing and percent-encoded
file URLs. Paste decodes native Wayland data before handing paths to the
playlist worker. Windows publishes `CF_HDROP` alongside `CF_UNICODETEXT` in
one clipboard open. Both send plain text for selections containing network
references. X11 retains plain-text Copy and accepts file-list Paste.

The Windows workspace gate passed, including strict Clippy, 70 widget tests
and the headless pixel comparison. The Apple Silicon application passed a
source cross-check. The host denied creation of a separate Windows window
station for the clipboard test. Live Windows and AppKit clipboard verification
remain open.

In isolated Sway with XWayland disabled, a native GTK consumer read the exact
URI list and plain-text representations of a filename containing spaces,
`%` and `#`. Riina pasted the copied row before the selected row, expanded
a GTK native folder offer in natural order, and completed Cut, Paste, Delete
and Return without changing pause or volume. The same binary passed the X11
playlist workflow. Each test player exited normally. Three focused Linux
tests passed, covering CRLF framing, filenames with encoded line breaks and
special characters, unsupported file authorities, and the X11 fallback.

- Linux application SHA-256 `41a9c8dfd26a3834d9eb3e29401bc024835fe04a142c5b0912c26b4e571dd202`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Edit menu focus and routing 2026-11-24

Edit commands on Windows and Linux use the same text editor or playlist
row as keyboard editing. The Linux menu restores the original focused item
and its text selection when it closes. Native Windows menu activation
preserves the playlist target while the menu owner has keyboard focus.
The framed video owner updates the live Edit submenu in place.

The Windows workspace gate passed strict Clippy, 650 application unit tests,
70 widget checks and the headless player and Settings pixel comparison.
New unit tests cover selection retention during native window activation
and an in-client popup, and dispatch to the restored playlist row. The
Apple Silicon application passed a source cross-check. Native AppKit menu
interaction and matched reference pixels remain open.

The same Linux binary passed isolated X11 and native Sway sessions. The
tests selected Copy and Delete using the Edit menu and continued with
keyboard playlist navigation, folder Paste and Cut. GTK read the file list
and text from the Wayland copy. Playback kept its pause state and volume.
The exact test player exited normally in each session.

Isolated Windows sessions on the shared renderer and the default video
renderer verified that Delete was disabled without a focused editing target.
The native Edit menu enabled Delete after row selection, removed the row,
and allowed Return to start a remaining clip while paused. Both test
processes exited normally. The final native popup change passed the
affected application and UI package gate, including both new unit tests,
all 70 widgets and the headless pixel comparison.

- Linux application SHA-256 `139d08e45d6a049d89bf6481517c6e98640f77ba9e095cddc89dd594212329f9`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Windows shared-renderer application SHA-256 `09a1df16164271ae2da364a485c36ee4150ad186dfb0ff1d7c85217a3b225ccc`
- Windows default renderer application SHA-256 `f46c060b3301a16d1a5b15c3b9055e5b3c6628343d537edaf827f4da9e53d780`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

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

### Windows multi-file opening 2026-11-25

Two isolated sessions used the default video renderer and the native File
menu and picker. With grouping enabled, selecting two videos created one
new player whose playlist contained both entries. The original player
remained open. With grouping disabled, the picker created two independent
players within the same process. Opening one of those files again with
duplicates disabled kept the existing three windows. Each application
exited normally after its windows closed.

- Windows application SHA-256 `f46c060b3301a16d1a5b15c3b9055e5b3c6628343d537edaf827f4da9e53d780`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Playback History file availability 2026-11-25

The History outline checks visible local files on background workers.
Windows UNC shares use a separate worker so an unreachable share cannot
delay checks on the local drive. Filtering or closing the outline discards
obsolete results. Confirmed missing entries hide saved progress. History
keeps the archived reference for search and selection and opens local media
with a decoded path.

The affected Windows application gate passed strict Clippy, 651 application
unit tests and 70 widget checks. The scheduler regression covers obsolete
results after filtering and closing. The outline regression covers pending
and missing files, saved progress and decoded paths.
The full Apple Silicon application passed a source cross-check. Native
macOS interaction and matched visual checks remain open.

An isolated Windows session used the default video renderer. A present file
with spaces, Unicode and a percent sign displayed its saved progress and
played from History. A missing file hid progress and ignored Return.
Restoring that file and reopening History made its progress and playback
available in the same player. The exact test process exited normally.

The full Linux build passed the History confirmation workflow on isolated
X11. Cancel and closing History preserved the file. Confirmed Trash moved
only the selected temporary file and retained its history row. Remove and
Clear then updated the archive as requested. The test process exited normally.

- Windows application SHA-256 `4cdc2c9075866fda09f6fb49459d35a5d8a1610d8c76ab24afca5ba8ffde36f8`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `58c0d1bf26c4901b0245341169a6f5cd3ed885eb6dbac48aff9a5e5fe52184c4`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Playback History saved progress 2026-11-25

One worker per profile reads mpv's watch-later files outside the playback
and outline locks. Opening History schedules a fresh read. Before a player
reports its filename-hashing option, History uses the profile's inline
Advanced option or the default. Confirming Clear Saved Playback Progress
discards in-flight results and clears the displayed positions.

The affected Windows gate passed strict Clippy, 652 application unit tests
and 70 widget checks. The progress tests cover reopening without a player,
refreshing changed positions, the observed engine option taking priority
and rejecting a result read before Settings cleared it. The Apple Silicon
application source check passed. Native macOS interaction remains open.

An isolated Windows session opened History with two archived entries.
History displayed the position in the watch-later file and showed its new
value after reopening. Cancel in Settings Utilities preserved the file
and the displayed position. Confirm removed the file and the progress
label from the still-open History window while keeping both archive entries.
The exact test process exited normally.

The full Linux application build passed the existing isolated X11 Utilities
workflow, including cancellation, separate clearing of progress, history
and thumbnails, an unavailable progress directory, reopening Settings and
normal exit.

- Windows application SHA-256 `689eadcfed168f91b61fe77d53df375302269c9911861388a9f8f62c587be55a`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `2d7fd8f2aa8bd2b4c6ba4fc419a4bacb1e964ea1d41cb441c561f155cb5e861e`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Pause When Open during automatic playlist advancement 2026-11-25

The playback worker applies Pause When Open after a file ends naturally or
fails. It waits for libmpv to acknowledge the pause before releasing the
end-of-file hook. Explicit opens, redirects and manual navigation retain
the pause policy of their own commands.

The affected Windows source gate passed strict Clippy, 652 application
unit tests, 39 engine unit tests and 70 widget checks. All 65 tests in the
pinned Windows libmpv suite passed. The new regression advances from video
to audio, verifies the audio starts paused, then disables the preference
and verifies automatic advancement to video resumes playback. The Apple
Silicon application passed a source cross-check.

Separate Windows and Linux X11 desktop sessions exercised automatic
advancement with the setting enabled and disabled. With it enabled, the
next clip appeared in the same player and stayed paused at 0 seconds.
With it disabled, the next clip continued playing. Each exact test
process exited normally. Native macOS playback remains unverified.

- Windows application SHA-256 `82213355b444362945f46799c8918c75142f252598c2b0ea43f580fc6c52f843`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `0fdd5b4227601bfdc2f62e3afd197591b133c94309f569d98642594f3cb654df`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Playback History regional dates and times 2026-11-25

Date mode groups visits by local day, shows a medium-format heading, and
displays only the time on each media row. Folder & Website mode shows a
localized short date and time. Stable group keys keep collapse and ordering
independent of the displayed labels. macOS uses Foundation date formatters.
Windows and Linux use ICU4X, with the Windows clock preference and Linux
`LC_TIME` selection applied. The operating system and locale data can
produce different separators and year widths.
[ICU4X date and time formatting](https://docs.rs/icu_datetime/2.3.0/icu_datetime/),
[Windows clock preference](https://learn.microsoft.com/en-us/windows/win32/intl/locale-itime).

The grouped Windows gate passed strict workspace Clippy, the workspace
tests including 654 application unit tests and 70 widget checks, and the
headless player and Settings pixel comparison. Deterministic tests cover
12- and 24-hour formatting and grouping independently of row labels.

An isolated Windows desktop using the Irish regional format and a 24-hour
clock showed `6 Nov 2025` and `04:09` in Date mode, and
`06/11/2025, 04:09` in Folder & Website mode. The test exercised
individual collapse, Collapse All, Expand All and changing the grouping.
The exact test process exited normally.

An isolated X11 session used French date formatting and the
`Pacific/Auckland` time zone. Captures showed `6 nov. 2025` and
`5 nov. 2025` as separate local days, including a visit whose UTC date
was the previous day. They showed the expected rows after individual
collapse, Expand All, Collapse All and switching to Folder & Website.
The exact Linux test process exited normally.

The Apple Silicon application and test targets passed source cross-checks.
Native macOS date formatting and matched reference pixels remain open.

- Windows application SHA-256 `6fdc94b007725f0648ec7b98816b67a8ca762430a47707cb01dbe793876af80e`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `272cb652d9bd3db9fe6f443b22702937bff0e0b49addf366ee1f19ca666def08`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Quick Settings keyboard navigation and presets 2026-11-25

Theme is one Tab stop, following the selected segment. Left and Right move
between themes. Home and End select the first and last choices. Keyboard
focus reveals controls in both dimensions of the Layout viewport, including
the actionable end of a switch row that is wider than the pane.

Video's aspect, crop and rotation groups support one Tab stop each. Arrow
keys, Home and End move the focus and reveal it along the preset rail.
The Custom Crop choice opens its editor on explicit activation. Custom
aspect entry shares the other sidebar fields' draft and cancellation behavior.
Subtitle font size and outline width present the observed value separately from
the list of presets. Dismissing a preset menu leaves the displayed value intact.

The shared player gives visible Quick Settings controls first access to plain
navigation and activation keys. Keys a control declines still reach the
player's active binding profile. Modified menu shortcuts keep their existing
dispatch, and the Linux menu popup still lists the configured shortcuts.

The grouped Windows gate passed formatting, strict Clippy and 735 app and UI
tests, including the headless pixel comparison. Its 74 widget tests include theme
navigation with active playback menu bindings, both narrow Layout placements,
Video keyboard traversal while engine observations lag, and Subtitle size
menu dismissal, activation and focus reveal.
The pinned Windows libmpv suite passed all 65 tests with null audio output.

Two isolated Windows 11 sessions exercised the leading and trailing Layout
panes in 285 × 310 logical-pixel clients at 300% scaling. Theme changed through
arrow keys, Home and End. Tab moved from Theme to the first switch and
continued to the lower Plugins placement control, which responded to Right
Arrow. The fixture stayed paused and both test processes exited normally.

A full Linux x64 application build ran the same keyboard sequence in a
551 × 310 X11 client. The saved Theme values followed the keys. Captures
show the lower Plugins control revealed, focused and changed by Right
Arrow. The test process exited normally.

The Apple Silicon application and test targets passed source cross-checks.
Native Video and Subtitle control checks, macOS runtime and matched IINA
pixels remain open.

- Windows application SHA-256 `086763836e98b2b470bb360643bf5f5b59f40dd76ee541ed81ed3a46804d5161`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `47f2fea0590f73371b52c5fd9f8beefe0349ae2b3d1f8ca977c984e115385842`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Subtitle color controls and sidebar shortcuts 2026-11-25

Quick Settings and Settings use AppKit's shared color panel on macOS. The
active well owns updates to text, outline or background. Selecting a new
well detaches the old target before setting the initial color. Closing an
owner dismisses its panel, while closing an earlier owner leaves a newer
owner's panel available.

The portable color editor starts keyboard focus on Red. Tab and Shift+Tab
move between channels, and Escape dismisses it with live edits retained.
While editing a numeric field, unhandled Control or Command shortcuts
reach the player with the numeric draft intact. Alt and AltGr input stays
with the editor.

The grouped Windows gate passed formatting, strict Clippy, and 738 app
and UI tests. The widget group ran 77 tests, including portable color
editing and typed requests for the AppKit panel. The headless pixel
comparison and all seven pinned libmpv subtitle tests passed.

A full Linux x64 build accepted keyboard changes in a 551 × 700 X11
client. The engine reported a 4:3 preset, a custom 2:1 aspect, a managed
crop filter, and 90-degree rotation. The video fixture stayed paused and
the test process exited normally. A second X11 session exercised the
subtitle styles. The color editor started on Red and Tab advanced to
Green. Escape kept both channel changes, preserving the outline color.
The preset menus applied font size 60 and outline width 5. The second
fixture stayed paused and its process exited normally.

Private Windows 11 sessions confirmed that Right Arrow on the aspect rail
applied 4:3. The subtitle editor opened on Red, and Left Arrow changed the
engine color from `#FFFFFFFF` to `#FFFEFFFF` while preserving the outline
color. Escape kept the edit. Keyboard selection in the preset menus applied
font size 25 and outline width 0.25. The exact test processes exited normally.

The Apple Silicon application and test targets passed source checks.
AppKit target switching and panel dismissal still need native macOS checks.

- Windows application SHA-256 `e4e6de4cdad4f60bdafffb2e08d31534ecd1733ef6c7a89c754bcc35047adb54`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `3e239bc9e5f2ff0896c0b9013381c8f6d1c9ab333936581067cf4a406b3564d2`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Playlist and Chapters in Music Mode 2026-11-25

The compact player uses the same Playlist and Chapters tabs as the main
window. The playback menu opens the requested tab, closes it when it is
already active, and switches between tabs without resizing the window. The
toolbar reopens the last active tab. Each list keeps its scroll position
across presentations, including when Music Mode shows taller metadata rows.
Chapter rows show a title and time range, with a
separate marker for the playing chapter. The keyboard moves the selection
through the list, and Enter or a double-click seeks and resumes playback.

The full Windows workspace gate passed formatting, strict Clippy, 1,073
Rust tests, 79 Python tests and four browser-extension tests. The application
tests cover menu routing, the row-height change between surfaces, and
keyboard selection and activation. The software pixel comparison covers
Playlist and Chapters in both themes. The pinned null-output libmpv suite
passed all 65 tests.

On a private Windows 11 desktop, the native Playback menu displayed Hide
Chapters Panel while Chapters was visible. In Music Mode, both a pointer
click and the toolbar accessibility action reopened the remembered tab.
Down Arrow moved the selection with playback paused. Enter sought to the
second chapter and resumed
playback. The tab buttons switched between Playlist and Chapters at the same
frame size. The toolbar hid and restored the active tab. Returning to the
main player kept the same loaded media and the newly paused playback state.
The exact test process exited normally.

The locked Linux x64 application ran the same two-chapter fixture in a
private X11 session. The keyboard switched between Playlist and Chapters
at 300 × 390 and closed the panel to 300 × 90. Enter sought and resumed
playback after Down Arrow moved the selection. Returning to the main player
restored its 850 × 580 frame and retained the paused fixture. The exact
process exited normally.

The Apple Silicon application and test targets passed source checks.
Native macOS playback and matched IINA visuals remain open.

- Windows application SHA-256 `a0a73866801029d204333bbf728f1f4b386025a06c5a6ce8c0b763fc6a6eca7d`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `674410f854581c9776b9bd9de9ab210b6b231df5b45facc84dbdf502483ac631`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Compact player resizing and profile choices 2026-11-25

A resize shows the Playlist or Chapters panel in the space below Music
Mode's artwork and controls. On release, less than 200 points of available
space rolls up the panel. At or above the threshold the panel keeps the
dragged height. Toggling artwork retains that height, and an explicit
reopen uses the 300-point default. The Windows adapter fixes the client
width during the native gesture. The shared adapter restores that width
when settling the window.

Toolbar and Playback menu choices save their visibility preference
immediately. A resize changes the current window's visibility and leaves
that profile value available for the next player.

The full Windows gate passed formatting, strict Clippy, 1,076 Rust tests,
79 Python tests and four browser-extension tests. The grouped widget and
pixel checks passed, and the pinned null-output libmpv suite passed all
65 tests.

On a private Windows 11 desktop the native sizing messages kept the
client 300 points wide, rendered the tabs during the resize and accepted
the panel at exactly 200 points. The panel retained its custom height
when switching tabs or hiding artwork. Showing the video artwork added
169 points. The toolbar saved the choices immediately, and a drag closed
the panel without rewriting the saved value. Returning to the main player
restored the measured 720 × 499 client and retained the paused media.

The locked Linux x64 application passed the isolated X11 workflow. The
configured 289-point client rolled up to 90 points. At 290 points the
panel stayed open, and a larger 440-point client survived a return to
the main window and reentry into Music Mode. An explicit reopen used the
390-point client. The saved visibility survived a subsequent resize, and
the original 850 × 580 main client and paused media returned.

In a private Sway session the same application used native xdg-shell
surfaces. The test kept the floating window on the output and used a
mapped F8 shortcut to switch modes. It confirmed the same threshold, a
300 × 410 custom client and restoration of the 850 × 580 main client.
A full-output capture showed the restored paused video. The compact
capture showed an empty area between the in-client menu and the tabs.
Compact controls and metadata still need a matched Wayland layout check.
The isolated Windows, X11 and Wayland processes exited normally.

Strict Apple Silicon cross-Clippy passed for the application and test
targets. Native macOS behavior remains open.

- Windows application SHA-256 `7e828ed8e8fe75f6d1ce60df458b1da96cf6e7858b25e8796615e3e4e01823d9`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `0c6fb77ea21d2e454200dee74e41a1bde310767c86386366ce502ae1a5237c30`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### Compact volume and audio-only subtitles 2026-11-25

The pinned MiniPlayer expands a slider and numeric readout from the mute
button. Scrolling the artwork opens that control when the configured axis
changes volume. Coarse wheel input uses the OSD timeout, and AppKit supplies
trackpad begin and end phases. Riina keeps these paths in the player's wheel
dispatcher and also uses a timeout when a Linux or Windows input stream
has no distinct gesture phases.

The pinned player sends its on-screen messages through the main window.
Music Mode dismisses active messages and clears queued feedback while
retaining the profile's on-screen display setting.

The pinned player permits subtitle-only frames after its libmpv render
context exists. Riina's shared presenter sends the readiness signal through
the playback queue. D3D11 uses the embedded Windows output at media open.
Audio remains classified by its real tracks, and both paths honor an
explicit force-window option.

The full Windows gate passed formatting, strict Clippy, 1,081 Rust tests,
79 Python tests and four browser-extension tests. The two new software
rendering frames cover the open volume panel in light and dark themes.
All 65 pinned null-output engine tests passed separately. Apple Silicon
cross-Clippy passed for the application and test targets. Native macOS
desktop verification remains open.

The isolated Windows 11 application used the embedded D3D11 output with
no video track and observed both selected cues on the paused audio item.
The artwork control rolled the 300 × 390 client down to 300 × 90 and
restored it with both captions still selected. Next Media returned to
paused video without inheriting the audio item's subtitle tracks. The
first posted pointer click expanded the volume panel. The second posted
click did not mute on the private desktop, so the test verified mute and
unmute through the button's accessibility action. The full Windows
desktop capture returned an invalid handle. Physical Windows pointer
input and rendered caption pixels remain open.

The full-output X11 and native Wayland captures show both caption lanes
on the same paused audio fixture. On X11, hiding both lanes restored the
placeholder. A wheel step raised volume from 72 to 76 and showed the
numeric readout without a separate on-screen message. The readout closed
after the configured timeout. The same pointer button muted after opening
the panel. Artwork toggles kept the caption assignments, and advancing
restored the normal 960 × 600 main client with paused video. The isolated
Windows, X11 and Wayland processes all exited.

- Windows application SHA-256 `2db965cce9b3053e142b80583da0e3ee5d417d63ce379d5205d9813d43938e99`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `ea536e2e2ef9de504a358f9a970a502b58938c61fa53d8ece0b0eb6647fbefae`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### Automatic Music Mode and video window sizing 2026-11-25

Automatic switching uses a single deadline for a pending track catalog
and cancels it when the catalog changes. A replacement file gets its own
deadline even when both files are audio. On return to the main player,
the window owner restores the frame before applying the pending video's
resize policy. Playback targets used solely to draw subtitles on audio
files do not count as decoded video dimensions.

The previous X11 binary did not reach the video's natural client size with
Always resize enabled. The candidate entered a 300 × 390 compact
client on paused audio, retained both caption lanes, and returned to the
first video at 320 × 180. After enlarging the normal window to 720 × 460,
a second audio/video sequence again used a 320 × 180 video client. Native
Wayland kept the same xdg-shell surface and reached the same client size.
The isolated 1280 × 800 X11 and Wayland captures showed visible video on
return, and the player processes exited.

The Windows 11 private desktop run verified both selected captions, the
300 × 90 artwork roll-up and 300 × 390 restoration, and Next Media to the
first paused video at 320 × 180 logical points. The isolated application
closed cleanly. The existing Windows safeguard keeps established D3D11
viewports stable across later automatic playlist changes. A full Windows
desktop capture returned an invalid handle, so Windows composited pixels
and physical-display output remain open.

The locked Windows workspace and Linux x64 application builds passed.
The full Windows gate passed strict Clippy, 1,082 Rust tests including the
headless pixel comparison, 79 Python tests and four browser-extension tests.
All 65 pinned null-output engine tests passed separately. Strict Apple
Silicon cross-Clippy passed for the application and test targets. Native
macOS desktop verification remains open.

- Windows application SHA-256 `af3637d89a32025aedb5caef4eb592a8e1dfa7aa0aed7ea33d9abd5070697637`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `a5457d575f5c3901d48b737b8d8fe31b1010c78cc1e3c4989a640ea9937bb01b`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### macOS media polling and desktop drop routing 2026-11-25

Now Playing schedules its existing 50 ms refresh while the selected player
publishes an item. Focus changes, playback readiness, the system media
preference and native events wake the service when it has no current item.
PiP starts polling after a presentation request and stops when AVKit has
settled and its last sample has been retired. The 100 ms on-screen and 33 ms
offscreen intervals are preserved. Headless tests exercise the timer cadence,
retirement and later restart, as well as the Slint playback and preference
signals.

The player and Welcome window now use the same desktop drop registration
without choosing a backend. Windows attaches its framed owner and controls.
AppKit attaches the content view, Wayland owns a protocol route, and X11
receives drop events through the window loop. The portable player also binds
system media and the fullscreen event observer through common signatures.

The full Windows gate passed formatting, strict Clippy, 1,084 Rust tests
including the software pixel comparison, 79 Python tests and four browser
tests. Windows tests exercised OLE file and URL data objects, registration
revocation and a drag crossing from the video owner to the controls. The
locked workspace build and all 65 pinned null-output tests passed separately.
The isolated Windows application passed ten playback, controls, fullscreen,
minimize and restore checks, then exited. A live Windows drag and physical
display output remain separate checks.

Strict Apple Silicon cross-Clippy passed for the full application and test
targets. AVKit presentation, Control Center integration and macOS shutdown
still need a native desktop run.

The locked Linux application accepted Xdnd file drops into the visible and
temporarily revealed sidebar, and into the Music Mode playlist. Cancelling
an Xdnd drag left the playlist intact. A GTK source on native Wayland inserted
files into the sidebar and Music Mode. Both runs preserved paused playback
and existing row order, then closed the exact player processes. The desktop
probes used the visible playlist rows above the compact footer.

- Windows application SHA-256 `084d41cfa30f2258a546acc0630e15281ea6f8f516e023f71d62b75232583fa1`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `311b9bbccbb9eb4da47a9431f0bafc85ae0464fc5d0da0ec906d99a518274902`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Application plugin platform boundary 2026-11-25

The application coordinator routes actions from both player and windowless
menus. Idle actions still carry the global entry generation and are discarded
after reload. The AppKit presenter opts into the menu snapshot and the
standalone-window change counter. The player-only route uses its existing
menu publications and window state. Native shortcut ownership, close
notifications and windowless alert delivery belong to the platform adapter.

The existing host scenario runs with the windowless presenter disabled and
verifies both player and global actions reach their owning realms. The
windowless host scenario explicitly enables the presenter and checks startup,
menu updates, stale actions after reload and resource retirement. The
standalone-window test enables change tracking to cover closure after a
presentation failure.

The Windows workspace gate passed 1,084 Rust tests including the headless
pixel comparison, 79 Python tests and four browser tests. Strict Clippy, the
locked Windows and Linux builds, and all 65 Windows null-output engine tests
passed. Strict Apple Silicon cross-Clippy passed for the application and test
targets. The application menu, ownerless alerts and quit policy still need a
native macOS desktop run.

On an isolated Windows desktop, the startup prompt and both developer
consoles worked during paused playback. The global window restored its
requested width, retained its other frame axes and reopened six times from
the native Plugin menu. Closing the player tool or console left the global
one open. Closing the player then retired the exact process. On native
Wayland the same global WebView survived closing the first player, opened
Settings through the remaining player and accepted its Quit shortcut.
An X11 rerun waited for native focus before answering the startup prompt.
It kept the same global tool across the first player's close, opened Settings
and quit through the surviving player. Both Linux test processes exited.

- Windows application SHA-256 `121784d5fc9759d44d999d7628106f33cfde50486308a71963f6dae506ab4a9d`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `85ffbf60799cc978b70496c678c49b0dca9337abad0cc999869d64c35d08482d`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Application open and last-window lifecycle 2026-11-25

The platform registration owns AppKit launch events and the native idle
event loop. The shared player manager now defers automatic quit while a
Finder batch, application picker or background file preparation is pending.
Opening a replacement player clears the deferred close. The macOS policy
preserves the idle menu when a hidden plugin player or a tool closes without
a prior visible player close.

The preceding X11 application briefly mapped a replacement Welcome window
with automatic quit disabled, then retired it before it could receive focus.
The shared event loop now waits for the window manager to resolve the close.
The manager explicitly quits after the last Welcome closes and retains the
native idle menu on macOS.

The Windows gate passed strict Clippy, 1,088 Rust tests including the headless
pixel comparison, 79 Python tests and four browser tests. The portable state
tests cover multiple pending opens, picker cancellation, idle tools, hidden
players and late replacement players. The locked Windows and Linux builds
passed. All 65 pinned Windows null-output engine tests passed separately.
The isolated Windows binary passed playback, fullscreen, minimize, restore and
shutdown checks. Apple Silicon cross-Clippy passed. Finder delivery, the
native application picker and quit integration still need a Mac desktop run.

On X11 and native Wayland, the last player closed while Playback History
stayed visible. Closing History then exited with automatic quit enabled.
With automatic quit disabled, the same fixture reopened Welcome and stayed
open until Welcome was closed. On Wayland the probe opened History through
the File menu. All four isolated Linux player processes exited normally.

- Windows application SHA-256 `68a98100618cc9727a7799ce7d51b6c472742b4a09c929fd8ee81bba69c80644`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `e40cf4b3657444a41d443431e7a893f90d2e255e7947949c0e118759310ec68e`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Fullscreen and compact window platform boundary 2026-11-25

The platform adapters now own fullscreen requests, desktop acknowledgements,
Wayland geometry repair and native Music Mode resize observation. The shared
controller still waits for confirmation before changing playback or entering
Music Mode. The existing Winit filter delivers observations for both Linux
window systems.

The fast check now retains the UI pixel suite when a widget edit shares a
batch with another crate. Edits to the parity ledgers select ledger validation
directly. The workspace check passed strict Clippy, 1,090 Rust tests, 79
Python tests and four browser tests. All 65 Windows null-output engine tests
passed during the batch.

The locked Windows build passed the isolated playback and fullscreen smoke
test. That run checked native surface retention, keyboard enter and exit,
minimize, restore and shutdown. Apple Silicon cross-Clippy passed. Native
AppKit fullscreen and Music Mode interactions still need a Mac desktop run.

In the first Wayland run, a second windowed configure arrived after Music
Mode requested its compact size. The 320 × 180 client stayed windowed-sized
while the mode was active. The Linux resize adapter now checks each configure
against the compact target even if the previous event carried the same size.

The locked Linux build passed desktop- and app-initiated fullscreen changes
in private X11 and native Wayland sessions. Both restored the paused video
through a fullscreen-to-Music Mode handoff, expanded and collapsed the
catalog, and returned to the original client dimensions with the same media
and position. The mode events confirmed fullscreen exit before Music Mode
entry. Both processes exited normally.

A separate Sway probe that deliberately replaced the first fullscreen
configure with 320 × 180 left the video small despite one native retry. It
also reproduced on the prior application build. The 1280 × 800 desktop
capture confirmed a small centered surface. Recovery in that case remains
open.

- Windows application SHA-256 `4b36eff79709734108fce1dac650cd13fa1a52a4015334da31da6f918a868cd6`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `0b15425f6d66a6eee9a073f06676f74844bf1c892db4c044def4e45c47cd4db2`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### Wayland fullscreen recovery and update installation 2026-11-25

The Sway fault-injection probe substitutes 320 × 180 for the first
fullscreen configure on a 1280 × 800 output. The previous application
sent one fullscreen request after committing the small frame. Sway could
keep the view small because its transaction already recorded the same
fullscreen dimensions. A compositor exit and reentry restored the frame,
and produced two additional mode events on the previous build.
[Sway 1.11 fullscreen request handling](https://github.com/swaywm/sway/blob/1.11/sway/desktop/xdg_shell.c#L347-L374)
[Sway 1.11 configure suppression](https://github.com/swaywm/sway/blob/1.11/sway/desktop/transaction.c#L721-L753)

Riina still gives the initial retry time to settle. If the same output
remains substantially undersized, the Wayland adapter can request one
native exit and reentry. It observes each acknowledgement with a deadline.
An explicit mode change supersedes recovery. The intermediate state stays
within the adapter so playback preferences and plugin listeners observe the
confirmed user transition.

The Windows adapter now owns release assets, the installer action callback
and all installation stages. The shared updater retains release selection,
schedule and window ownership. Its existing tests cover manual checks,
scheduled results and release versions. The installer tests cover matching
cancellation tokens, exact asset selection and file verification.

The locked Linux build recovered the 1280 × 800 fullscreen client and
full-size video in the injected case while playback stayed paused.
The plugin recorded one fullscreen entry. In a separate injected run,
Escape returned to 320 × 180 during the initial retry. It published one
exit and issued no reentry request. Regular X11 and Wayland runs passed
desktop- and app-initiated fullscreen, Escape, the Music Mode handoff,
catalog resizing and shutdown. All four Linux player processes exited.
The two focused Linux geometry tests and strict application Clippy passed.

The Windows workspace gate passed strict Clippy, 1,090 Rust tests,
79 Python tests and four browser tests. All 65 pinned null-output engine
tests passed. The locked Windows build passed the private-desktop playback
and shutdown smoke test. Apple Silicon cross-Clippy passed for application
and test targets. Native macOS interaction remains open.

- Windows application SHA-256 `fbd162011e74ffa7cb323790fe05089d0d348d60c58e9436a010d33854d7f847`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `48e315b13bc69bc0dfd47a2477a7be69e153671114d81309379fe212cffa5cc3`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### Fullscreen blackout on secondary displays 2026-11-25

IINA 1.5.0 defaults the option off and owns its black windows per fullscreen
player. Changing the preference or the main window updates the covers.
Riina's General setting persists the same default and projects changes to the
player. The Settings transaction test checks persistence and live projection.
[Pinned fullscreen ownership](../reference/iina-upstream/iina/MainWindowController.swift)

The first Wayland prototype bound its own output proxies on the toolkit's
connection. A second display exposed a Winit panic when a window received an
output proxy that lacked Winit's own output data. The cover worker now owns a
separate connection. The toolkit only checks protocol availability.

The locked Linux binary ran under Sway with two native Wayland outputs and
under Openbox with two Xorg dummy outputs. Each output measured 1280 × 800.
The opted-in player left video visible on its own output and blacked out the
one holding a separate GTK test window. A click reached that window through the
cover. Focus loss and Escape restored it, and refocusing the fullscreen player
reapplied the cover. Closing the player also restored the GTK window. The
Wayland run moved playback to the other output and checked that the covered
display switched. A separate Wayland run with the preference off left the GTK
window visible throughout fullscreen. All three player processes exited.
Strict Linux application Clippy passed.

The Windows workspace gate passed 1,091 Rust tests, 79 Python tests and four
browser tests. The General and Settings search popup baselines were reviewed
and regenerated for the added row. All 65 pinned Windows null-output engine
tests and the locked Windows build's private-desktop smoke test passed.
Apple Silicon cross-Clippy passed. The Windows machine had one physical
monitor. Windows and macOS multi-display behavior and macOS GUI tests remain
unverified.

- Windows application SHA-256 `96536c0818f4cbcf3cc7eae705293ddd3ed6855597705058eb628869e7b9cbbc`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `fd6ce5fe3f41f7fea0ca494ac6d555c40553aac37735a995dada09de1ae17e63`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### Legacy fullscreen and player close 2026-11-25

The macOS General preference enables fullscreen in the current Space. The
window owner records the normal frame and appearance, preserves clearance
for the camera housing, and restores its prior state on exit. A shared
presentation owner keeps the Dock and menu bar policy until the last legacy
window exits. Closing a player releases both fullscreen and display covers
before the renderer shuts down. The stored preference defaults off and the
mode in use determines how the player exits fullscreen.

The Windows workspace gate passed strict Clippy, 1,094 Rust tests including
the software-rendered player and Settings comparisons, 79 Python tests and
four browser tests. The new tests covered preference persistence and live
projection, platform selection in Settings search, and a queued fullscreen
completion arriving after close. All 65 pinned null-output engine tests passed.
The locked Windows build passed playback, controls and shutdown in a private
desktop in 9,047 ms. Its player process exited. Apple Silicon cross-Clippy
passed for the application and tests. Current Space behavior, camera-housing
clearance, menu bar and Dock restoration still require a native macOS session.

The locked Linux build passed fullscreen entry from the desktop and player,
Escape, the Music Mode handoff, and close on X11 and Wayland, with the legacy
preference carried in the profile. Wayland also recovered the full screen
frame from an injected 320 × 180 configure while playback stayed paused.
The two-display blackout checks passed on X11 and Wayland, including
restoration of the companion window after the exact player process exited.

- Windows application SHA-256 `dbe4b7ce982d0dee45baa492b962648f95cd9458ba2a4796685a8ed8814fc11b`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `e1d12c578fee672e5c7c0be01ae5e845c13cfe24e302b4359f03a7f94a1a5560`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### Application Settings and Window menu ownership 2026-11-25

Platform adapters now own the Settings form that can open without playback,
its font picker, plugin archive routing, and the Window menu catalog. The
existing headless tests still check profile saves, reopening and pane selection.
The catalog regression now enters through its platform registration API.
The hardening scan counted 62 target annotations outside `platform/`, down
from 78 with the same pattern.

The locked Windows build, full workspace gate with 1,094 Rust tests, and
65 pinned null-output engine tests passed. The two-player private-desktop
test verified that both native Window menus mark their owning player, keep a
minimized player selectable, restore it and remove its entry on close. The
final player exited normally. Cross-Clippy passed for the application and
tests on both Apple Silicon and Intel targets. The macOS Settings, font-picker
and plugin archive routes still need desktop verification.

The locked Linux build passed two-player switching and shutdown on X11 and
Wayland. X11 restored a minimized player through its Window menu and through
Bring All to Front. On Wayland the menu click produced a compositor activation
request and transferred focus to the second player. Both desktop captures
showed only the remaining player after closing the other one. Both test
processes exited normally.

- Windows application SHA-256 `fbf879baf766f78986cbf60333265e41862a36d669378679acbba5ad7693d250`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `9b2c73462efd512082e71043b81754dfefef564a11bd02399d9464270c01787e`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Auxiliary window lifetime and About version discovery 2026-11-25

The platform lifecycle now defines which tools keep an empty application
alive and which windows to close on Quit. Shared tools provide visibility and
cleanup independently of the desktop. The macOS About adapter tracks the idle
window weakly and clears that reference when the player supplies its versions.
The platform scan fell from 62 to 47 target annotations outside `platform/`.

The locked Linux build passed both last-window paths on X11 and native
Wayland. With automatic quit enabled, Playback History stayed open when the
last player closed and closing History ended the process. With automatic quit
disabled, closing the last player reopened Welcome, which stayed until it
was closed. All four tested processes exited normally. Cross-Clippy passed
on Apple Silicon and Intel. Native macOS About and idle-tool interaction
still need desktop verification.

The Windows workspace gate passed strict Clippy, 1,095 Rust tests, 79 Python
tests and four browser tests. The new headless check verifies whether About
participates in the current platform's idle-menu lifetime. All 65 pinned
null-output engine tests passed. The locked Windows build passed playback,
controls and shutdown in a private desktop in 9,316 ms.

- Windows application SHA-256 `217c2c7a7bbd8dbe8f06e41ea707127256fa133a54334608683abb96bcb8303f`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `f506f2fd773427813dc2b90e7847a3f1a7f3ad9824bd6033a105a51f9ae0c239`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Desktop media keys and plugin routing 2026-11-25

The media adapters resolve system buttons and skip intervals through the
shared key profile. The AppKit idle menu uses the same shortcut projection
as the player. The plugin platform presenter chooses a dialog owner and the
runtime retains its bounded overlay message and dialog routes. The scan
counted 28 target annotations outside `platform/`, meeting the limit of 30.

The Windows workspace gate passed strict Clippy, 1,096 Rust tests, 79 Python
tests and four browser tests. The focused cases covered a notice releasing
its dialog slot on dismissal, cancellation on owner stop, stale overlay
replies after reload and profile-derived skip intervals. All 65 pinned
null-output engine tests passed. The locked build passed playback, controls
and shutdown on a private Windows desktop. Apple Silicon and Intel cross-
Clippy passed. Native macOS media keys and dialog presentation remain open.

The locked Linux build passed MPRIS checks on X11 and Wayland. A custom
Play/Pause binding sought forward while the video stayed paused. The probes
also covered the default Play and Pause routes, a stale track identifier,
the volume limit, OpenUri and Quit. The Wayland overlay exchanged messages
with its player, routed a trusted click, resized the page, changed its
opacity and switched to Simple Mode. All three test players exited normally.

- Windows application SHA-256 `8e643a3dd28a77d51895400c7abc4fe3c03025647431f7713404b2c57dd7fa7a`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `dd96fe65ee09c0d04e41ee8062fcb30ac9fc6cb8040e4ee6dd0405edeee68e32`
- X11 and overlay libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland MPRIS libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### Audio startup level and live ReplayGain 2026-11-25

The shared startup path selects the explicit launch volume first, then the
configured initial volume when enabled, then the last saved level. Both
renderers clamp the choice to the active 100% or 200% limit. ReplayGain edits
apply one validated command to the player that owns Settings and persist the
same values for the next player. A profile save failure restores the former
decoder values and form selection. [IINA 1.5.0 engine options](../reference/iina-upstream/iina/MPVController.swift),
[mpv audio option reference](https://mpv.io/manual/stable/#audio)

Three isolated Linux players verified their starting level through the
native decoder. X11 observed the configured 67% and the remembered 42%
with the initial setting off. Wayland clamped a configured 235% to 200%
with boost enabled. Play/Pause, seek, MPRIS volume and shutdown still worked.
All three processes exited normally.

The full Windows gate passed strict Clippy, 1,099 workspace tests, 79 Python
tests and four browser tests. The new Settings regressions exercised live
ReplayGain, durable save and rollback on a failed save. The 66 pinned Windows
native tests and the three Linux native audio tests passed with null audio.
The ReplayGain test observed all four new values and retained the same
paused file, position and mixer volume. The Windows build passed playback,
controls and shutdown on a private desktop in 9,005 ms. Both Apple targets
passed cross-Clippy. Native macOS interaction and live propagation to other
already open players remain open.

- Windows application SHA-256 `80e5b206c315a88bbd6bfde19228fadf058363e88706e09c3c8940fb22832739`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `cba18515503c085018bc934be8ab4df685c88b932b9d016afc6e898bb586f444`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### Shared playback profile 2026-11-25

Committed ReplayGain edits update the decoder and open Settings form for each
player using the profile. Headless tests cover profile isolation, failed commits
and changes from the application-owned Settings form. Null-output native tests
verify all four ReplayGain values without reloading the paused media.

The engine distinguishes acknowledged absolute and relative volume changes from
temporary restores. Tests cover the active cap, out-of-order snapshots across
players, saving after the idle interval and flushing before close. On X11, a
player started at the saved 42%. A system media control changed it to 40%, and
another window opened at 40% while the original file stayed paused. Both windows
closed through the application and the profile kept 40%. On Wayland, the
configured 235% startup level was capped at 200% with boost enabled. Volume
changes reached the decoder, saved before shutdown and survived closing both
windows.

The Windows workspace gate passed strict Clippy, unit and integration tests,
software-rendered player and Settings pixels, and the script and browser
suites. All 67 Windows native tests and four Linux native audio tests passed.
The isolated Windows desktop test checked volume changes during native video,
fullscreen and clean shutdown in 9,098 ms. The Linux tests used isolated
X11 and Wayland sessions. Cross-Clippy passed on both Apple targets. Native
macOS interaction remains unverified.

- Windows application SHA-256 `e815892c0a50b53a9b073018b6aae0920de44ef3316f48d392aca152812d3bef`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `2240e366f5da39f31a6b5540557b850fc91be26a238742ceb7bcf7eff408418b`
- X11 libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland libmpv SHA-256 `cdce854e1811942602587310026306d92d30c0f593f2be676f07659ae43061d8`

### Acknowledged playlist additions and clear 2026-11-25

File and URL adds, browser enqueue, playlist drops and paste share native
edit feedback. The worker counts successful additions in each submitted
group and projects the result to the player that requested it. Folder
selection uses a native picker and the same discovery rules as folder paste.
Direct insertion avoids a separate move that might act on the wrong row
after a rejected add. Clear retains the active file and retires the sibling
scan that belonged to its open request.
[Pinned mpv playlist command contract](https://github.com/mpv-player/mpv/blob/36abaa32d00a7229ee206aae12dc0e97e7962dca/DOCS/man/input.rst#playlist-manipulation)

The Windows workspace gate passed strict Clippy, 1,102 Rust tests including
the player and Settings pixel comparisons, 79 Python tests and four browser
tests. The locked Windows workspace and Linux application builds passed.
All 67 Windows native tests and seven Linux native playlist tests passed.
The native regressions cover acknowledgement counts, stable insertion,
current item identity, pause and position, stale insertion anchors, and
a folder scan delivered after Clear. Apple Silicon and Intel passed
cross-Clippy.

A private Windows desktop verified automatic sibling discovery, Delete and
Return navigation, Clear with the current paused file and position retained,
and normal exit. An additional Windows probe could not activate Add Folder
in the context menu. The native folder picker still needs direct desktop
verification. The isolated X11 and Wayland applications accepted a native
file-list folder in natural order at the selected row and exercised clipboard
edits, keyboard navigation, and Clear. The X11 run also forwarded a browser
add to the existing paused player. Captures show the two-file addition
message on X11 and the Clear message on both Linux desktops. Both exact
test players exited normally. Native macOS interaction remains unverified.

- Windows application SHA-256 `5a855e65f3967055f13448a3b1f9c0a5ccda383e7f8bd805fbfb520a57929014`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `0d47ccb0458edd940207522deb6b9da6365f2e1327843858b31bf1da789ccb5a`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Grouped media open and startup feedback 2026-11-25

The worker counts native-accepted playlist entries and waits for the lead
file to restart playback before publishing the group count. The lead can
redirect to another native entry. A replacement, Stop or Clear retires
the pending group. Playback observations establish a quiet baseline while
the file starts, so initial audio and subtitle selections leave the group
message visible. The portable tests cover partial acceptance, redirect
identity, replacement, and initial feedback suppression.
[Pinned IINA startup feedback](../reference/iina-upstream/iina/PlayerCore.swift)

Interactive selections, startup and explicit playlists can use the shared
progress and retry dialog when their first reference is a network stream.
A newer player request or owner close cancels an in-flight selection scan.
The macOS application keeps the duplicate reference during document
preparation and rechecks the active destination when the results arrive.

The Windows workspace gate, strict all-target Clippy and locked workspace
build passed. All 67 Windows native tests passed. The two HTTP tests also
passed after explicitly selecting the null audio output for headless runs.
The nine Linux HTTP and playlist native tests passed with that setup.
Both Apple targets passed cross-Clippy. The macOS document-open behavior
still needs a native desktop run.

The isolated Windows player exposed the three-file message through
accessibility with the default display timeout. An X11 capture of the
linked Linux application showed the same count over the first decoded
frame with the default timeout. Both probes supplied the files out
of order and confirmed the expected sorted playlist and initial pause.
A fourth file in the same directory stayed out of the explicit group.
Both isolated players exited normally.

- Windows application SHA-256 `b1a3d7fee666ffcdb4b9131f5eacf7b76bc6e6da3b228451039b6bd09b5cdc34`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `6bec9517af77e0863fafd97c68b173a7c61c3546e67cce1237766b1fd8e2d1dd`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Playlist footer in the sidebar and Music Mode 2026-11-25

Both playlist surfaces share six controls. Add opens the file, folder and URL
choices supported by the platform, and Sort offers four filename and path
orders. The client menu restores the focused control on dismissal. The repeat
symbols use the same artwork in both views, including the single-file state.

The Windows workspace gate, locked build, strict Clippy and asset checks passed.
All 67 Windows native playback tests passed. The Linux application built, and
the Apple Silicon and Intel application and test targets passed cross-Clippy.
Headless checks cover the two footers' pointer and keyboard anchors, stale menu
requests, the compact URL dialog, and reopening Sort after Escape. The six
updated light and dark snapshot differences are confined to the playlist
footers. Player and Settings pixel checks passed together.

On a private Windows desktop, the native folder picker appended two files in
natural order. Filename Descending retained the current paused clip, and the
player closed normally. The isolated Windows audio-only probe reported an audio
output initialization error before it could exercise Music Mode.

On Wayland, Escape returned focus to Sort and Return reopened the menu. File
Path Descending retained the paused clip. The 300-point Music Mode window
opened the URL dialog, accepted the typed reference and preserved the current
file, pause and volume. The exact test player exited normally. Native macOS
interaction and matched IINA visual comparisons remain open.

- Windows application SHA-256 `88f13d4caad9091bc128b528a8d480e1d35d73f9cccdb21b7ed72bbf904ce254`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `66bedf3cb6953d6eee04eb73ee97ea6c1c3d890b5e91b1bab79fd7ff218e75e3`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Playback History file checks and keyboard actions 2026-11-25

History checks the selected local files off the UI thread before opening them,
then resolves the visible playback destination. Closing the window or starting
a newer History playback request retires the pending check. A single-entry
open leaves the resume position to mpv when History has no saved position.
Explicit playlist actions retain their selection and discovery rules.

The locked Windows workspace and Linux application builds passed. The Windows
workspace gate passed strict Clippy and the player and Settings pixel
comparisons. The separate native suite passed all 67 playback tests. The
History tests cover file URL decoding, removed files, accessible row
selection, keyboard action dispatch, and routing past hidden player windows.
The Apple Silicon and Intel application and test targets passed cross-Clippy.

A private Windows desktop opened one History window from two player frames.
The keyboard menu showed Play in New Window while media was loaded and hid
it after both players closed. Play reused the second frame, and standalone
History opened a replacement player. Closing the last History window exited
the exact test process normally.

On isolated Linux X11, a double-click reused the current player and read a
two-second mpv watch-later position written after History opened. Play skipped
a file removed after selection and left an unselected sibling out of the
playlist. Play in New Window opened one additional window, and History
started a replacement after both players closed. The inspected keyboard
menu captures show the action list with and without an active player.
The exact test process exited normally.

On isolated Wayland, the File menu opened History over a decoded, paused
video. Shift+F10 anchored the row menu below the selection. Return opened the
selected local file URL in the same player and retained pause. History stayed
open after the player closed, then closing History exited the process normally.
Native macOS History interaction remains unverified.

- Windows application SHA-256 `6aea304b7c554f7ce8df516a9fd19d390fec22f0e69adf6b5b73ab33b3cbe8cb`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `63b8a78a55fc2ba25a1efbcf311ec2b035b960b6f9736473bd3735c8435c8bb8`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Audio device recovery (2026-11-25)

The locked Windows workspace and Linux application builds passed. The Windows
workspace gate passed strict Clippy and the player and Settings pixel
comparisons. The separate Windows native suite passed all 68 playback tests.
The focused Linux native suite passed all five audio tests. Apple Silicon and
Intel application and test targets passed cross-Clippy.

A private Windows desktop opened a paused video with an unavailable WASAPI
device saved in the profile. The engine selected the audio track and reported
Automatic. The exact test process exited normally with the saved device and
description intact. This used the null output driver.

On isolated Linux Wayland, a PulseAudio-enabled test engine opened the video
on a saved software endpoint. Removing that endpoint switched the engine to
Automatic and kept the media, audio track, pause, position and volume. The
exact test process exited normally and retained the saved endpoint. Physical
audio output and native macOS driver switching remain unverified.

- Windows application SHA-256 `2258aa7c6aaeaf50c2d57778efc1208cba788c1c2f716ebf4343250f5b03fa2e`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `aa2367bfc95e64d21ace260269f2296b90ebc87d56c1ac569a0f4f5f9953f53b`
- Linux PulseAudio test libmpv SHA-256 `9194ebd43e8bb0ecb3c1fbffd1838496e1471676552c2188163830825453411e`

### Chapter metadata and timeline hover (2026-11-25)

The Windows workspace gate passed strict Clippy, the headless player callbacks,
and the player and Settings pixel comparisons. The Windows native suite passed
all 69 playback tests. The locked Windows workspace and Linux application
builds passed, as did all six focused Linux native audio tests. The native CUE
test follows two distinct performers and verifies that replacing the file
clears its chapter state. Apple Silicon and Intel application and test targets
passed cross-Clippy.

A private Windows desktop opened the CUE fixture in Music Mode. The native
window title updated from “Introduction” to “Main set” on a paused chapter
change. The same player window closed normally.

On isolated Linux Wayland, Music Mode and MPRIS published the title and
performer of each CUE chapter during a paused chapter change. The same
player window stayed open throughout. With thumbnails disabled, hovering
the video timeline displayed “Moving square” and “0:02” while the decoder
remained paused at chapter zero and 0:00. Moving off the timeline dismissed
the caption. Both exact test processes exited normally.

The Windows system media panel and native macOS playback remain unverified
for chapter updates.

- Windows application SHA-256 `32883f8074fad85ad00a623c6e37943e5f599043aa7ad97b490d7732f32fe9c1`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `1ee1e42e6de90fbe5637e25fdaf88de7491911562d677db4801daf76c5122823`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Subtitle font chooser ownership (2026-11-25)

The Windows workspace gate passed strict Clippy, automated Settings and player
tests, and the software-rendered player and Settings comparisons. The separate
native suite passed all 69 playback tests. The font regressions exercise one
retained chooser across player and Settings owners, cancellation, a temporary
font through unrelated Settings changes and shutdown, and distribution of a
committed default to other players on the same profile.

The locked Windows workspace and Linux application builds passed. Apple
Silicon and Intel application and test targets passed cross-Clippy. Native
macOS sheet interaction remains unverified.

A private Windows desktop verified both chooser entry points. The player
applied Verdana with Settings closed and retained Arial on disk after normal
shutdown. Settings reused its chooser window, stayed disabled while the
chooser was open, and left the player enabled. Cancel restored Settings and
preserved the current font. Confirming Times New Roman updated the paused
player and saved the default through normal shutdown.

On isolated Wayland, Settings opened the chooser over a paused video.
A pointer click on General left the Text Subtitles page selected while the
chooser was open. Enter applied the new font to libmpv and saved it to the
isolated profile. The Settings and player windows closed normally.

- Windows application SHA-256 `dd1f547b42d04aef0deca5b8d041de3e60a8ed4aed47099b0ed9b96ba32fe8ce`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `a7e0ee93a48142c0220ea86061dee55b133de7aca282cf75a302e77fe6e2566b`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Custom application shortcuts (2026-11-26)

The Windows workspace gate passed strict Clippy, the player and Settings
visual baselines, and the application shortcut regressions. A custom profile
round-trips the IINA directives and dispatches them to the same callbacks as
the player actions. The tests cover both reflection directions, matched menu
hints, and repeated presses of either file-removal shortcut. Filesystem tests
verify permanent removal of a disposable file, reject directories and missing
files, and retain playlist entries for files that could not be removed.

The locked Windows workspace and Linux application builds passed. The separate
Windows native suite passed all 69 playback tests. The Apple Silicon and
Intel application and test targets passed cross-Clippy. Native macOS
interaction remains unverified.

A private Windows desktop opened and cancelled the native playlist export
picker, then ran File > Delete Current File.
The first fixture left the filesystem and the same player advanced to the
next paused entry. The exact test process exited normally. The Windows
export check covered opening and cancellation. The export unit test covered
writing ordered UTF-8 paths, including reuse of an existing destination.

On isolated Linux X11, keyboard input from a custom profile opened and
dismissed Open URL, toggled both reflection axes independently, and sent only
the current path to a test FileManager1 service. Permanent deletion removed the
first of three disposable files directly. The Trash shortcut moved the next
file into the isolated Trash. Both actions advanced the same paused player,
leaving the third file intact. The process exited normally. The isolated
Wayland probe did not deliver the profile actions and did not verify this path.

- Windows application SHA-256 `10916de9b16d99d8061df204687fce3dc07896c568711b03860a2f1e4c02d0f9`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `e4093722a2bf3b68e8df4ae3322f0d7cc71850fb06bee3100765e7b256f8c197`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Guided shortcut editing (2026-11-26)

The Windows workspace gate passed. The headless interaction test recorded
an encoded key as soon as the dialog opened, kept the existing raw draft,
wrapped focus across both ends of the dialog, selected Play from the media
keys, and submitted a guided Open URL mapping with its note still attached.
Escape dismissed the editor. The portable builder test exercised signed
seeks, numeric and text values, and rejection of malformed or multi-command
input.

The locked Windows workspace and Linux application builds passed. The
separate Windows native suite passed all 69 playback tests. The Apple Silicon
and Intel application and test targets passed cross-Clippy. All shortcut
editor labels resolve in the bundled Russian and Arabic catalogs.

The Windows software render updated only the Key Mapping dialog baseline.
The captured dialog showed the focused recorder, media-key selector,
command selector, editable command and note, and confirmation buttons.
The baseline is a Riina regression reference. Matched IINA sheet images
and native macOS interaction remain open.

On isolated Linux X11, Settings recorded F8 on opening the editor and
built an Open URL player action. The command selectors remained separate
in the captured dialog. Confirming saved the directive to the test profile.
F8 opened Open URL in the same player without a restart. The Settings
window, Open URL dialog and player closed normally.

- Linux application SHA-256 `253526483d42db9d838ac4df7fdf7c387271f12a7e8cc17c0522f62b8ae92aa3`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Shared shortcut profiles (2026-11-26)

The Windows workspace gate passed, including strict Clippy, the player and
Settings pixel baselines, and the shortcut regressions. The tests cover a
committed profile selection updating existing players and Settings windows
on the same profile, including a different seek interval and media-key setting.
They also cover a Settings window opened before playback, an editor whose form
switches profiles while a draft is open, and a save based on older file contents.

The locked Windows workspace build passed. The separate Windows native suite
passed all 69 playback tests. The Apple Silicon and Intel application and
test targets passed cross-Clippy. Native macOS shortcut interaction remains
unverified.

The locked Linux application build passed. On isolated X11, two paused
players used the same custom profile. An F8 binding saved in the first
Settings window immediately opened Open URL in the second player. On
submission, the earlier F9 draft in the second Settings window reported a
conflict and preserved the saved F8 mapping.

The first probe of this binary timed out waiting for exit after sending the
last close request. The rerun waited for the X server to process each request,
verified both Settings windows and both player windows closed, and confirmed
the exact process exited normally.

- Linux application SHA-256 `4507015d22e885ef233209eaad12e268594187742256961184128e6b85155dea`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Built-in shortcut presets (2026-11-26)

The four alternate preset tables match the pinned setting rows in order,
with whitespace normalized. The mpv preset contains 134 rows, VLC 66,
Movist 79 and Movist v2 81. The IINA preset contains all 91 mappings and keeps
Riina's existing display order. The workspace gate passed strict Clippy, the
player and Settings pixel baselines, and the preset and window-sizing tests.
The tests verify that only Movist's three intentional duplicates share an
effective key, that the shortcut editor can round-trip the source declarations,
and that the alternate media-key skips are 60 seconds.

The locked Windows workspace build and all 69 native playback tests passed.
On a private Windows desktop, the VLC `z` shortcut reached the framed player
and resized its physical client from 960 x 540 to 1920 x 1080. Playback
stayed paused and the exact process exited normally. The smaller fixture
used in the first probe reached the player's minimum size on this display.

The locked Linux build passed. On isolated X11, VLC moved the paused client
between 320 x 180 and 640 x 360 in both directions using its scale cycle.
Alt+Left triggered the reassigned short seek, an unbound `m` left mute
unchanged, and `a` advanced the aspect ratio. Movist resized using
Ctrl+Plus and Ctrl+Minus. Movist v2 resized with Equals and selected 2x speed
with Alt+2. The mpv preset changed brightness and Q saved the observed playback
position even with automatic resume disabled. All four processes exited
normally.

Application and test sources passed strict cross-Clippy for Apple Silicon and
Intel. Embedded mpv console and statistics interaction and native macOS
shortcut interaction still need coverage.

- Windows application SHA-256 `d7822ea733e825301d26cdd45c68c4f049b74728502c37c0f315624a4519637c`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `4c2d24f73c4b04f03dba8ae443b8fa4e19c9ad9d204626d0535d6def6c1b60b7`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Screenshot shortcuts and mpv command prefixes (2026-11-26)

The Windows workspace gate passed, including the command plan snapshots,
strict Clippy, and the player and Settings pixel baselines. The player test
routes the plain, video, window and repeated modes through the same
destination preferences. It checks that key repeat does not issue another
screenshot and that an inactive destination blocks capture. Capture cleanup
removes only paths reported by the native command inside the invoking
player's temporary folder, even if settings change before the reply.

The locked Windows workspace build and the 69-test native suite passed.
The native seek test observed a silent exact seek without a navigation
notification, then a normal notification after a later OSD prefix overrode
silence. It also observed a literal property expression with `raw` and an
expanded filename with the input.conf default. Native subtitle captures
exercised the explicit video and subtitle bindings. Application and test
sources passed strict cross-Clippy for Apple Silicon and Intel.

On a private Windows desktop, two configured shortcuts saved a 960 x 540
window screenshot and a 1920 x 1080 source-frame screenshot under the selected
PNG template. Playback remained paused and the exact process exited normally.

The locked Linux build passed. On isolated X11, the plain and explicit
video shortcuts both saved 640 x 360 frames. The window shortcut gave
320 x 140, matching the native video surface inside the 320 x 180 client.
Repeated capture saved another frame during frame stepping. A second shortcut
press stopped it, and another frame step left the file count unchanged.
The player exited normally.

The Windows engine exposes the built-in console and statistics options.
An engine-only probe observed the console's open property after invoking
its binding. The Linux test engine lacks both options. Console text entry
and interactive statistics remain open.

- Windows application SHA-256 `2a8e00ed8b1af0303f86672ebd8582c90ca53ab653020f24977ec4e03d7b3808`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `1fe74d39c17d0971465847ed098d2e956fe11aac5e326a1c2d5ad4fee1bb172c`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Embedded mpv console and statistics input (2026-11-26)

The Windows workspace gate passed, including strict Clippy, the player and
Settings software-rendered baselines, and the app regression for buffering
text until the console's forced bindings become active. The locked Windows
workspace build passed. The native suite passed all 70 playback tests, with
one scenario covering an edited command, a Unicode media title, console
dismissal and statistics ownership.

On a private Windows desktop, an isolated profile bound F8 to the console
and F7 to statistics. Typed Backspace and Enter submitted `set speed 1.25`
while playback stayed paused. Escape restored the profile's Pause shortcut.
Statistics claimed `4`, left Pause available, and returned `4` to the
profile after Escape. The player closed normally and its exact process exited.

The locked Linux build passed. On isolated X11, the Lua-enabled mpv 0.41.0
build at `41f6a645068483470267271e1d09966ca3b9f413` passed the same console
and statistics workflow. The profile's Pause menu shortcut had consumed
the `p` in `speed` during the first probe. The final window input handler
prevented that activation and restored the shortcut on Escape. With the
engine without Lua, pressing the unavailable console binding left playback
shortcuts active. Both exact processes exited normally.

Apple Silicon and Intel application and test sources passed strict cross-Clippy.
Native macOS interaction and matched console and statistics pixels remain open.

- Windows application SHA-256 `6a966c65be204ea4c25f9566f47e8411923ac9fdddf58ec193fc510c5611623f`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `8c7c6b922298338231f2654de83e110818f10ed42f8b6a18972b3ef32ae0ef88`
- Linux libmpv with Lua SHA-256 `4b4c5d73705aab8628c89653e0000eb68d774a5290ff93efc0ca1222f1e0fd87`
- Linux libmpv without Lua SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Hidden standalone plugin documents (2026-11-26)

The Windows workspace gate, locked workspace build and 70 native playback
tests passed. The app regression exercises a hidden document replying
before Open, retains its document identity on Open, and rejects messages
from a replaced document. Standalone validation keeps typed errors until
the JavaScript boundary, where the existing messages are preserved.

On a private Windows desktop, a package page received a message before
its tool was visible and replied with its page counter. Opening and closing
the tool kept that counter. The plugin loaded a second page and exchanged
messages again while hidden. Reopening reused the same window. A separate
run of that binary exercised independent global and player tools, restored
a scripted width while preserving the other three frame axes, and reopened
the same global tool six times without a settle delay. Playback stayed
paused and both test processes exited normally.

The locked Linux build passed. The hidden message, navigation, close and
reopen sequence also passed on isolated X11 and on native Wayland with
XWayland disabled. X11 preserved the native window ID. On Wayland, the
compositor remapped the tool and the browser kept the second page's counter.
Both test processes exited normally. Apple Silicon and Intel app and test
sources passed strict cross-Clippy. Native macOS standalone WebView and
windowless lifecycle checks remain open.

- Windows application SHA-256 `7ce91965d49f6be7b5774a2d44d584268f7f8223c28ecb26c58e11bf13a95750`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `1d0775f1507e9eff0bfb36dc9b9d2c22ce857495146d6a188dc2c65770ebb2c9`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Linux plugin sidebar input and modal ownership (2026-11-26)

The Windows workspace gate and locked workspace build passed. The gate
included strict Clippy, interaction tests and the player and Settings pixel
baselines. The sidebar widget regression checks Space isolation, two-axis
wheel routing with Shift held, and pointer exit. All 70 native libmpv tests
passed. Apple Silicon and Intel application and test sources passed strict
cross-Clippy.

The locked Linux application build passed. In isolated Wayland with XWayland
disabled, the browser delivered a trusted Ctrl+Shift click and pointer exit.
Tab, text entry and Space stayed in the browser while playback remained paused.
Ctrl+Comma opened Settings from browser focus. X11 delivered a trusted wheel
event and scrolled the page in both directions. On both desktops the page
resized, preserved typed text across hide and reopen, yielded to a plugin
confirmation and reappeared after Escape. Both exact test processes exited
normally.

In an instrumented Wayland run the wheel event reached the offscreen GTK
widget and stopped before reaching the page. Scrolling over the pane left
playback volume and pause unchanged. Wayland browser wheel scrolling and
native macOS verification remain open.

- Windows application SHA-256 `e34ecf973b3dabdc07331060ee8b2cf04d732a6ee58808a44428b459a7b12bf`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `0b2af95bdcf0377cb31644b7ce55920a87abbde02fd0aa838d4b5e2bae982b5d`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Wayland plugin sidebar wheel scrolling (2026-11-26)

The offscreen browser now selects software rendering before its first
navigation. The locked Linux application build passed. On isolated native
Wayland and X11, the page received trusted wheel events and scrolled in both
directions. A page handler canceled scrolling, and a nested pane scrolled
independently of its document. The scenario also exercised text entry,
confirmation dismissal, resize, hide and reopen while playback stayed paused.

The same Linux application exercised plugin overlays on both desktops.
Package content and Simple Mode loaded, CSS updates repainted, and trusted
clicks reached both the overlay and exposed video. The test processes
exited normally. The Windows workspace gate and locked build passed. Apple
Silicon and Intel application and test sources passed strict cross-Clippy.

On a private Windows desktop, a standalone plugin tool exchanged messages
before first opening, navigated while hidden and reopened the same window.
Playback stayed paused and the player exited normally.

- Windows application SHA-256 `7ea8bbb3352e3a432796d73a3adc421e3136ce2139abb2c713266889e2d9f767`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `39b5d379517c465148f091c93d33c15aa76645cf50014c3d0b2d646535c971ba`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Wayland plugin sidebar text composition (2026-11-26)

The locked Linux application build passed. On private Sway with XWayland
disabled, an input method supplied Japanese preedit and a supplementary-plane
character through the compositor. The browser sent trusted composition events,
committed the text once and discarded a second composition when canceled.
The compositor received the password purpose. Clicking noneditable content
released the input method. Returning to the editor reacquired it. Jump to
Time took ownership, accepted a composed time and
seeked the paused clip to one second. The sidebar preserved its form across
hide and reopen. Its wheel, shortcut and confirmation checks also passed, and
the exact player process exited normally.

The same binary passed the X11 sidebar keyboard, wheel, confirmation, resize,
hide and reopen checks and exited normally. The Linux application and test
sources passed strict Clippy. The focused Linux test passed caret conversion
across UTF-8 boundaries and supplementary-plane characters.

The Windows workspace gate and locked build passed, including immediate
sidebar focus handoff and the player and Settings pixel regressions. All 70
Windows native playback tests passed. Apple Silicon and Intel application
and test sources passed strict cross-Clippy.
The private Windows playback run also exercised hidden standalone navigation,
native window reuse and normal shutdown.

- Windows application SHA-256 `24f3cf555ebefc636f4b9e1a966647aa8471491c01163697f30197a504fd9693`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `1bb149d12e8102a49e8aa01d30e6b31b62b8886034f63cf60d30f6c548c7e6df`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Wayland plugin sidebar surrounding-text edits (2026-11-26)

The locked Linux build passed on private Sway with XWayland disabled. WebKitGTK
2.54.3 passed contextual replacements and caret deletion in ordinary fields,
including edits around emoji, over an existing selection and during active
composition. A rich editable field accepted a trusted replacement. The input
method received the password purpose without receiving the synthetic password.
WebKitGTK 2.52.6 kept composition and cancellation working without advertising
surrounding text.

Both Wayland runs passed the combined browser and player scenario. It covered
wheel behavior, modifier and pointer focus, resizing, form retention after hide
and reopen, and plugin confirmation. Opening Jump to Time transferred text
input to the player. Submitting the composed time sought the paused fixture to
one second. Settings opened from the browser shortcut. The X11 run passed the
combined sidebar scenario with a native browser child. All three player
processes exited normally. The Linux application and test sources passed
strict Clippy. Three focused regressions covered UTF-8 range validation,
UTF-16 conversion and composition in a focused writable player field.

Sway sent a Jump to Time composition reply to the disabled browser object.
The guest queue now keeps that reply intact until its matching serial and
hands it to the focused Slint editor. Deleting around a retained browser
selection remains open. [Sway text-input routing](https://github.com/swaywm/sway/blob/master/sway/input/text_input.c)

The grouped Windows workspace gate passed with 1,131 Rust test passes and
79 Python tests, including the player and Settings pixel comparisons. The
locked workspace build passed. A private Windows desktop passed playback,
fullscreen, settings persistence and shutdown. The pinned DLL passed all 70
native engine tests. Apple Silicon and Intel application and test sources
passed strict cross-Clippy. Shortcut presets and the idle-menu refresh now
enter through platform services. The hardening scan counted 30 target
annotations outside the platform directory, down from 34.

- Windows application SHA-256 `5e9408fa7080d830ca4ee13f6d19254c4edea1fd50a60cd7e8a3018e3a910b6d`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `6ff185569d7b30aa108b3fa57baf1411878fef6fc181fa089d50aaedc357a07f`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Plugin playback event order and startup (2026-11-26)

The pinned Windows libmpv suite passed all 70 tests. Its observations group
verified that a subscribed native pause value precedes the generic
property-change event and that three consecutive pause transitions survive.
The shared host regression queued events before enabling the player worker.
It checked callback order, zero-argument signals, an explicit null property
value and a normal file-loaded URL. Reload All replayed file signals during
active playback and omitted them while paused. The same host regression
passed in Linux.

A locked Linux application delivered window-loaded, mpv-initialized and both
file-started events to an installed fixture plugin on private X11 and Wayland.
The plugin reported the file URL and both file-loaded callbacks. Four native
pause transitions each reached the plugin before their generic notification.
The closing callback ran with no argument and both exact processes exited
normally. The Wayland compositor ran with XWayland disabled.

Windows passed the locked workspace build, the full workspace gate with 1,133
Rust test passes and 79 Python tests, and the private desktop playback and
shutdown smoke. Linux passed strict workspace Clippy. Apple Silicon and Intel
application and test sources passed strict cross-Clippy. Exact window-event
timing and desktop delivery on macOS remain open.

- Windows application SHA-256 `7ff9311520d96d719f3eb32849605b577ffb08bc3612c06b727c56033830c25a`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `947d5fc165a048b8124bbb876f3e643a779c5fc6a06242f49380495b7ce1ce76`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Plugin window frame, display and sidebar ownership (2026-11-26)

A private Windows desktop at 300% scaling checked that `window-loaded`
provided a real frame. After the file opened, the plugin requested a
640 × 420 logical outer frame and read it back from the native framed player.
The Win32 rectangle measured 1920 × 1260 physical pixels. The plugin selected
Chapters and Subtitles, then closed the sidebars. Its minimize and restore
requests changed native visibility and delivered both callbacks. The player
closed normally.

On private Linux X11, a 700 × 460 outer-frame request matched native position
and size and delivered the resize event with the player paused. On native
Wayland, the same size was applied and the plugin frame had null coordinates.
Moving the window between two Sway outputs delivered exactly one screen-change
callback with no arguments. Adding a third output changed the screen catalog
without producing a player screen-change event. Both Linux runs checked the
loaded frame and sidebar selection and closed normally.

Windows passed the locked workspace build and full workspace gate with 1,135
Rust test passes, 83 ignored cases and 79 Python tests. The Windows gate also
ran the software-rendered UI comparisons. Linux passed strict application
Clippy with all test targets. Apple Silicon and Intel passed strict cross-Clippy
on those targets. Native macOS window behavior, mixed-DPI positioning and
remaining presentation-event timing still require desktop checks. Wayland
keeps absolute placement and window restoration under compositor control.

- Windows application SHA-256 `a5b925995a89bf1e71012942e47a5ca1e54ecc5f1cfd763394d957be69ed3d63`
- Windows desktop libmpv SHA-256 `1749e6b5519afa383c88442e97026754e4e169bd46107ecc0ab0b08d205ad0af`
- Linux application SHA-256 `64f0aaab984af2c8f3aca10b3ecbff6c79521f114714f373ee8229f3395ef6bd`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Plugin file operations and legacy encodings (2026-11-26)

The workspace tests raced two external file publications and two directory
moves. Only one caller succeeded in each pair. The losing move retained its
source. An already open reader finished reading the original contents after
private replacement. An external symlink move on Linux left the target intact.
Other checks covered private path containment, shallow and recursive list paths,
malformed multibyte input, DOS and EBCDIC decoding, and the JavaScript API.

On isolated X11 and native Wayland, an installed plugin read DOS Russian and
EBCDIC CP037 fixtures, replaced a private file while its old reader was open,
and moved it to a Unicode name. It read the replacement by concatenating the
list entry with `@data` and retained the source of a conflicting move. A test
FileManager1 service received exactly one selection request for the right file.
The isolated Trash contained the disposable file and the corresponding metadata.
Both paused playback fixtures remained selected and both players closed normally.
The locked Linux application build, strict application Clippy and the 20-case
plugin-file test group passed.

Windows passed the locked workspace build and full workspace gate with 1,136
Rust test passes, 83 ignored cases, 79 Python tests and four browser tests. The
gate included the software-rendered player and Settings comparisons. A private
Windows desktop ran the installed plugin workflow with the pinned libmpv DLL.
It passed the decoding, replacement, old reader, listing and collision checks.
The exact application process closed normally. Windows file selection and
Recycle Bin interaction were outside this desktop check. The application and
test targets passed strict cross-Clippy for Apple Silicon and Intel. Native
macOS verification, cross-volume moves and exact handling of the remaining
legacy encodings remain open.

- Windows application SHA-256 `4ef061aee73bb40796beff3e6dd3688fc80af45ac98a8a5aee6e1e50ac0f4f47`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `9f02b64d7a48565101a0a5604815d722c5f70e0a65fc7c06fa4e9d0a45850c5f`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Timeline seeking and repeat menus (2026-11-26)

The Windows workspace gate passed with 1,138 Rust tests, 83 ignored cases,
79 Python tests and four browser tests. The gate included the headless pointer
and software-rendered UI checks. Command tests verified that a slider request
uses an exact percentage and clamps the upper endpoint below 100%. The worker
test checked that consecutive drags coalesce only for the same media, and that
Stop and Shutdown keep their place. The player callback test verified that a
drag already in progress cannot seek a replacement or change its A/B markers.

In isolated X11 playback, the timeline midpoint reached 2.500 seconds of a
five-second fixture. A pointer drag sought from 1.708 to 3.833 seconds without
resuming or replacing the file. Dragging A moved it to 2.266 seconds while the
B point and the paused playhead held their positions. The player closed normally.
Native Wayland reached the same midpoint and two other positions by pointer.
The five-second fixture stayed paused and the player closed normally.
The locked Windows workspace and Linux application builds passed. Strict
Linux Clippy and all seven selected native seeking and repeat tests passed
with null audio output. Full application and test sources passed strict
cross-Clippy for Apple Silicon and Intel. Native macOS timeline interaction
remains open.

On a private Windows desktop with the pinned DLL, the main timeline reached
2.500 and 3.583 seconds while the fixture stayed paused. File Loop took
priority over a finite playlist count, and turning File Loop off cleared both
repeat settings. Playlist Loop turned playlist repeat on and off directly.
The exact framed player exited normally. All 70 pinned Windows native tests
passed, including the percentage-seek sequence, stale media commands, and
the separate raw file-loop shortcut. Live compact timeline and right-edge
behavior on long-keyframe media still need desktop verification.

- Windows application SHA-256 `eff65f8aa152917ad006175353710ef245fabc2e0d2feb83774ed6ca7955c4a3`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `f3a846ef73fbcb344ce89b93bdcf3c72e1123f8ff2e345a320c7e975b8a724c7`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Chapter navigation and feedback (2026-11-26)

The Windows workspace gate passed with 1,139 Rust test passes including the
isolated app subprocesses, 84 ignored cases, 79 Python tests and four browser
tests. It included the software-rendered player and Settings comparisons.
The headless player test verified that the sidebar marker follows the native
chapter, the menu check follows the playhead, and an old menu row cannot seek
in a replacement file. The OSD test verified that a successful menu selection
reports its title once in the active generation. All 71 Windows libmpv tests
passed, and the new chapter-selection case also passed on Linux.

On a private Windows desktop, the native Playback menu listed both formatted
chapter labels, resumed the second chapter at 2.125 seconds, and moved the
checkmark from Opening to Moving square. In isolated Wayland playback, a
single click in the Chapters sidebar preserved the paused playhead and a
double click resumed the second chapter at 2.000 seconds. In Music Mode, the
same actions preserved pause and then resumed the second chapter at 1.006
seconds. The existing compact window updated its title to Main set. All three
processes closed normally. The locked Windows workspace and Linux application
builds, strict Linux Clippy, and strict cross-Clippy for both macOS architectures
passed. Matched reference OSD timing and pixels and native macOS interaction
remain open.

- Windows application SHA-256 `0c090f6a0dcefa9c278801c938e593953f5b6483db36b1b163477e292602e10d`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `4e4bf3d635a1bb43dfa64d0d5ba2a563c86e96b10d7c7e99f8196d6e6f8dad70`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Welcome and Open Recent (2026-11-26)

The Windows workspace gate passed with 1,139 Rust test passes including
isolated app subprocesses, 84 ignored cases, 79 Python tests and four browser
tests. It included the software-rendered player and Settings checks. A widget
test opened recent documents by keyboard and pointer with Resume unavailable,
and checked that the tenth item scrolled into view. The application tests
covered preserving selection across changes from another player, rejecting a
retired selection after Clear Menu, and suppressing a duplicate Resume entry
addressed by file URL.

On a private Windows desktop with Resume disabled, Down and Return in Welcome
opened the second recording paused. The Welcome window disappeared and Open
Recent moved the selected recording to the top. The locked workspace build
and the exact player's normal shutdown passed. All 71 Windows native playback
tests passed.

The Linux bookmark tests preserved other applications on shared entries,
preserved malformed input on a failed read, and reread the store after a
concurrent change before applying the update. The locked Linux build opened
a Unicode path from Welcome on an isolated X11 desktop. GTK's recent manager
read the new Riina registration and the preexisting entry from a different
application. The player closed normally. Apple Silicon and Intel source
checks passed under strict Clippy. Native macOS verification and a clean
matched Welcome capture remain open.

- Windows application SHA-256 `ebe5cf9af1f1d2d726b46008b5b8090d43391d2b7c5e894bc0ba1be7015f6a6e`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `4729c4c05f2c5736d508e9616237bfb1cc96e4e69d61b5dac74510db1a90d14f`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Paused-frame Live Text (2026-11-26)

The Windows workspace gate passed with 1,139 Rust test passes including
isolated app subprocesses, 84 ignored cases, 79 Python tests and four browser
tests. The pixel gate included a selectable Live Text overlay. All 71 Windows
native playback tests and the locked Windows workspace build passed. In a
private Windows desktop, WinRT recognized the first paused line and replaced
it with the second after an exact paused seek to eight seconds. The exact
player process closed normally.

Nine Linux Live Text tests passed with Tesseract 5.5.0 and an installed English
model. The native test recognized two separated lines in a 3,200-pixel-wide
frame and checked their bounds in original frame coordinates after downsampling.
The shared tests covered paused-frame eligibility, stale replies, bounded
capture scheduling, and holding an outstanding capture through replacement.

The locked Linux app build was exercised on isolated X11 and native Wayland
desktops. In each, the user could select and copy the first recognized line,
seek to eight seconds while paused, and select and copy the second line. A
separate X11 run omitted the optional library and played the paused fixture
without publishing an overlay. All three Linux processes closed normally.
Strict application cross-Clippy passed for Apple Silicon and Intel. Native
macOS interaction and matched reference appearance remain open.

- Windows application SHA-256 `53bbd0813bd0ac4438a48a2a4666f2f60168ad376715acbe2bb3046cafc123cf`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `7d64d8baa3faaeccf061fdcc242af15c110de0d8d33374f8bd685842f7254a55`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Linux desktop media queue (2026-11-26)

The locked Windows workspace build, full source gate and 72 native playback
tests passed. The added native test inserted two copies of the same file and
confirmed that only the returned native entry ID became current. The Linux
application build, strict Clippy and three focused projection tests passed.
Locked workspace source checks passed for Apple Silicon and Intel.

A D-Bus client drove the same Linux build in isolated X11 and native Wayland
sessions. It checked TrackList introspection, ordered metadata, distinct IDs
for duplicate files, and queue notifications. It inserted tracks at the start
and after an existing entry, selected and removed entries by ID, and confirmed
that two concurrent removals affected the two addressed entries. SetPosition
accepted the current ID and ignored another entry's ID. OpenUri added both a
local file and a loopback HTTP stream to the queue. Repeated shuffle requests
left shuffle enabled and preserved the current entry. Both players exited
normally through MPRIS Quit.

- Linux application SHA-256 `8e625a0d79b012a3a7089b637a9cf9fad294f2f7e43c7932e1cffbfcab7748d1`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Screenshot preview formats (2026-11-26)

The full Windows workspace gate, locked build and all 72 native playback
tests passed. The native screenshot suite encoded all six settings choices,
including the JPEG spelling alias, and checked opaque pixels and contrast
from the JPEG XL and AVIF preview decoder. AVIF also saved from the 4:2:2
fixture that previously failed with the default encoder.

In two private Windows desktop runs using the normal Playback menu, JPEG XL
and AVIF each saved the paused frame and showed Delete, Edit and Reveal.
Invoking Delete removed the exact generated image and dismissed the preview.
The playhead stayed paused and both player processes closed normally.
The earlier AVIF attempt exposed GPU-generated RGB passed to SVT-AV1. With
the 10-bit 4:2:0 default, the same GPU-rendered fixture saved and previewed.

The locked Linux application build, strict Clippy and 12 screenshot-related
tests passed. On native Wayland, an external clipboard reader received two
distinct 320 x 180 PNG transfers from JPEG XL captures at two paused frames.
Clipboard-only capture left no saved files or temporary images. On X11, the
same Linux build saved two AVIF files and offered two distinct 320 x 180 PNG
transfers. Both players stayed paused through capture and closed normally.
Locked workspace source checks passed for Apple Silicon and Intel.

- Windows application SHA-256 `3641059c3f1219ced5d49882cda121e25da192b5b027451eb333a84247e635ee`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `50f8f92f2d254b54b98a353d5f98acbfef947e2c5569f725375f327b666b2421`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Subtitle chooser menus (2026-11-26)

The locked Windows workspace build, full source gate and 72 native
playback tests passed. The matcher and menu tests covered disabled automatic
loading, natural file ordering and primary track selection. The headless
input test exercised the two entry points. The Windows software-rendered
comparison passed after inspection and updates limited to the Load Subtitle
row in both themes.

In a private Windows desktop, UI Automation opened the controller and
Subtitles panel choosers. Keyboard navigation selected nearby files from
the native popup while automatic loading was disabled. The controller
then cleared the primary subtitle with None. Playback stayed paused and
the exact player process closed normally.

The locked Linux application build, strict Clippy and two focused tests
passed. In an isolated native Wayland session, AT-SPI opened both menus by
name and confirmed that Episode 2 appeared before Episode 10 with automatic
loading disabled. The controller loaded Episode 2, the Subtitles panel
loaded Episode 10, and the controller's None menu item cleared the primary
track without resuming. MPRIS Quit closed the exact player process normally.
Locked workspace source checks passed for Apple Silicon and Intel. Native
macOS interaction and matched IINA appearance remain open.

- Windows application SHA-256 `31bdc0e70eb82fb3d7e0e4e50dffcf7c03a8d3d05b76b1d9180ada9969040fa5`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `aa520dccc84be298c96fa3bb4ce428acf28757426a0165fcb1d8799de39f44e0`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Online subtitle ownership and export (2026-11-26)

The locked Windows workspace build, full source gate and 72 native
playback tests passed. A recording-engine test delivered the same subtitle
download across a changed open request, a changed native generation and
a canceled chooser. It queued one media-scoped attachment when the original
media remained current. The widget test invoked Cancel during a download.
The export test checked the provider filename and byte-for-byte replacement,
and kept the existing destination after a rejected source.

In a private Windows desktop, the built-in chooser reopened with the
replacement file's query. Save Downloaded Subtitle stayed disabled for an
ordinary external subtitle. A cached selection opened the native Save panel
with the provider's Unicode filename. The exported file matched the cached
bytes. Cancel restored the player, which stayed paused and then exited
normally.

The locked Linux application build, strict Clippy and six focused tests
passed. In an isolated native Wayland session, a delayed plugin download
stayed off the replacement file. A new search loaded its selected
translation on that paused file, and MPRIS Quit closed the exact player.

Locked workspace source checks passed for Apple Silicon and Intel. Native
macOS operation and live responses from the subtitle services remain open.

- Windows application SHA-256 `31674fd5d9bdc92a524252974d881d0a450b7d9489516765f970f65655514067`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `e0c9cd06458548708f1d6c6453c9d825d3ab9e9930925c76b9b65f36f01920ba`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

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

### Cross-volume plugin moves and native byte arrays (2026-11-26)

The locked Windows workspace build, full source gate and all 72 native playback
tests passed. The full gate ran repository checks alongside Clippy and workspace
tests. It completed in 57 seconds on the development machine.

The Windows QuickJS test moved a file and a nested directory between C: and D:,
kept an occupied destination intact and moved the file back. In a private
Windows desktop, an installed plugin moved its private files and directory
tree in both directions and preserved a rejected move's source. The first
desktop attempt reached its 15-second startup timeout. The retry verified the
paused fixture and closed the exact app process normally.

The locked Linux application build, strict Clippy and 23 focused tests passed.
Another QuickJS test ran the move workflow across `/tmp` and `/dev/shm`.
The Unix rollback test kept a socket at its original path after rejection,
and the link test verified that a dangling link stayed a link.

The native node decoder fixture covered nested unsigned byte arrays, empty
arrays, missing storage and the cumulative byte limit. Locked workspace source
checks passed for Apple Silicon and Intel. Native macOS filesystem verification
and a live libmpv binary property reply remain open.

- Windows application SHA-256 `d481fc0f734d566357d658479f3be7a427dca7869dbc22188c7dd68c92a72dc5`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `db564ba5e8c9742e32da12415cde9272104b3e26475a504f207876c7fc906496`

### Plugin XML-RPC replies and file selection (2026-11-26)

The locked Windows workspace build and full source gate passed. The unchanged
native engine passed all 72 playback tests. A Windows Shell regression
resolved canonical Unicode file and directory paths to native item IDs and
checked the paths returned from those IDs. It rejected a spelling that Windows
would normalize to a different filesystem entry.

The installed-plugin loopback test verified outgoing byte views, a date,
escaped XML text and an ordinary struct with internal field names. It checked
line-wrapped binary, mixed text and CDATA, null, a plain protocol fault, HTTP
503 and malformed XML replies. Invalid XML input was rejected before sending.

The locked Linux application build, strict Clippy and 12 focused tests passed.
An installed plugin on a private X11 desktop round-tripped a byte view through a Python
XML-RPC server while the fixture was paused. The session's FileManager1 service
received the exact escaped URI for the plugin's Unicode file. The test closed
the player's own X11 window normally and confirmed that its process exited.

The private Windows native-video probe timed out before the file loaded, and
the shared-GL retry exited before the plugin replied. The Windows Shell check
covered item resolution. Interactive Explorer selection and native macOS
runtime remain open. Locked macOS source checks passed for Apple Silicon and
Intel.

- Windows application SHA-256 `e0335fd97c6c6c531d1de96b05f6d76d32a4b7479ffe06a8d0fcd66af524e66d`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `eb73277c615b9971a4e20f83df2c34ed93900733907dabc192f0fce2819dd878`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Last window close on the native Windows player (2026-11-26)

The locked Windows workspace build, full source gate and all 72 native playback
tests passed. Locked source checks passed for Apple Silicon and Intel. The
portable lifecycle tests cover the last-window preference, replacement players
and the origin of a close deferred while another window is open.

The private Windows package smoke passed playback, both fullscreen routes,
controller reveal, minimize and restore, and shutdown on retry. The first run
missed the controller reveal check. The preceding recorded executable also
passed the same smoke.

A private Windows startup matrix loaded media with and without an enabled
plugin on the native backend and loaded the same fixture on the shared backend.
Each exact process closed normally. On the updated build, the installed plugin
also round-tripped binary XML-RPC data through the Python server while playback
was paused. Closing that player with automatic quit enabled ended the process.

With automatic quit disabled, closing the initial Welcome window ended the
process. In a separate run, closing the first of two players left the other
player open. Closing the last player kept Playback History visible. Closing
History returned to Welcome in the same process, even with Open Panel selected
as the startup action. Closing Welcome then exited normally. The first
multi-window probe exceeded its six-second close observation window. The retry
confirmed that both frames were responsive before testing closure and passed.

The locked Linux application build, strict Clippy and eight focused lifecycle
tests passed. A private X11 run closed the last paused player, returned to
Welcome in the same process, and exited normally when Welcome closed.

- Windows application SHA-256 `01e57255f0525c98e16ed6d8ddaae1cd7b30abe288519ddb581dac8841c74ace`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `0f081d742185ae4a3f0ac5706a759e6fb89777f76aa8d2ac2c56f661d5f1fd41`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Playlist menu headings and localization (2026-11-26)

The locked Windows workspace build and full source gate passed, including
711 application unit tests and the headless visual comparison. All 72 pinned
libmpv native tests passed. The menu regressions cover single-row and
mixed-selection headings, conditional groups, stale menu requests, keyboard
traversal around headings, and the four Sort commands. The label test covers
English, Russian and Arabic count forms. A Win32 menu test checked that a
heading is grayed and retains a literal ampersand. The next command still
receives the first available action ID.

On a private Windows desktop, the row menu showed the selected filename,
Playback, Edit, Subtitles, File Operations and Playlist headings for the
paused local clip. The native Sort popup exposed its four commands. Win32
could highlight the disabled heading as the arrow keys moved through the
menu. Selecting Filename Descending reordered the three clips and kept the
current clip paused. The player exited normally.

The locked Linux application build, strict Clippy and seven focused playlist
and menu tests passed. In an isolated Wayland session, the row and Sort
popups showed their headings. Escape returned focus to the Sort control,
Return reopened it, and File Path Descending retained the paused clip.
Music Mode added a URL through the compact dialog and preserved the current
clip, pause and volume. The application exited normally.

In an isolated X11 session, the GTK menu showed both Network Resources and
File Operations for a mixed selection. Copy URLs returned all three stream
URLs in playlist order. Open in Browser delivered both web URLs to the test
launcher. Clear Playlist in Music Mode kept the current paused clip, and the
application exited normally.

Locked macOS workspace source checks passed for Apple Silicon and Intel.
Native macOS menu interaction and matched IINA captures remain open.

- Windows application SHA-256 `71b83a6004249197b7496ca018ba2f1f633c261bd7d410e09ac8ca6c6ac55eaf`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `7f1b6b7dabca103934a10353c259ebfb3117414a9da16b96802d02a152cfd403`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Confirmed playback feedback (2026-11-26)

The locked Windows workspace build and full source gate passed, including
714 application unit tests and the headless visual comparison. The new
regressions cover pause and resume clock details, named filter feedback,
and subtitle-save confirmation while optional messages are disabled.
The latter also checks that an optional progress request leaves the save
confirmation visible until its timeout.

All 73 pinned libmpv native tests passed. The new native test checked that
toggling a saved video filter removes it without changing a neighboring
filter whose graph contains a comma. It also checked successful audio
filter feedback, failed edits and requests from an obsolete media
generation. The native object-list parser has no numeric delete operation.
[Pinned libmpv option parser](https://github.com/mpv-player/mpv/blob/36abaa32d/options/m_option.c#L3272)

On a private Windows desktop, Resume showed the clock below its title.
Pause held the playhead on the current clip. The native Video and
Audio menus added and removed their named filters while the clip stayed
paused. Both additions showed the selected preset name, and removal showed
its own confirmation. The exact player exited normally. A separate pair
of rapid audio toggles left two copies active. Filter edits sent before
the preceding native observation arrives still need ordered handling.

The locked Linux application build, strict Clippy and 28 focused feedback
and filter editor tests passed. In an isolated Wayland session, the Pause
and Resume messages displayed the clock below their title. A saved-filter
shortcut added and removed the named filter while playback stayed paused.
The long title elided at the narrow window width, and the exact player
exited normally. An earlier run also missed removal during a rapid toggle.

Locked workspace source checks passed for Apple Silicon and Intel.
Native macOS runtime and matched IINA visual comparisons remain open.

- Windows application SHA-256 `5207b57f8bd4f743ab60de53cc7f02c33f2775c236e1bb88d9420b290b3da624`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `a153891793751ee55b57fa5ed4309424eb413d2f34af9ac5beb3b2bb98012df3`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Ordered audio and video filter edits (2026-11-26)

The locked Windows workspace build and full source gate passed, including
strict Clippy, 714 application unit tests and the headless visual comparison.
All 75 pinned Windows libmpv tests also passed. The new native tests submit
consecutive audio and video toggles without waiting for property observations,
then verify that each pair restores the empty chain without seeking or changing
media. The editor regression removes the last of two identical filters with a
different filter between them. It rejects an edit from the old row list, then
accepts an edit from the refreshed list.

On the private Windows desktop, single native menu commands first added and
removed each preset. The follow-up posted four rapid pairs each to the Audio
and Video menus. Every pair left its native chain empty and the same clip
paused. The exact player exited normally. An earlier probe that sent menu
commands separately could hit a changing native menu and miss a dispatch.

The locked Linux application build, strict Clippy and all seven pinned native
filter tests passed. In an isolated Wayland session, the virtual keyboard sent
four rapid shortcut pairs. Each left the chain empty with the same clip paused.
The final capture showed Removed Filter, and the exact player exited normally.
This run resumed and paused the clip before the key probe. An attempt without
that step did not observe the first shortcut taking effect.

Locked workspace source checks passed for Apple Silicon and Intel. Native
macOS playback and matched IINA visual comparisons remain open.

- Windows application SHA-256 `2df62c2476f6109ee89aeaa36aff32d7d9b13aa1e2e9f186a176e51b54249288`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `5fab0da2877ad7bd69e8d188b87f8832bc423dad51654cd1e67b72ffe8e8d808`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Open Recent document identity and AppKit recovery (2026-11-26)

The full Windows source gate passed, including strict Clippy, 714 app unit
tests, and the headless visual comparison. The player integration test opens
an existing profile containing a path and its file URL. It checks that only
one menu row appears, that Welcome keeps its selected file when the alias
changes, and that the next recorded open persists one row per document.

The locked Windows workspace build passed. A private desktop test loaded
two recordings and one file URL alias into Welcome. Down and Return opened
the second distinct recording paused. The player exited normally.

Linux application Clippy and the two focused recent-activity tests passed.
The player integration test reused the same Linux test binary and passed the
shared document identity and Welcome selection checks.

Strict workspace cross-Clippy passed for Apple Silicon and Intel. Native
macOS verification still needs the packaged-app recovery sequence in the
[port development guide](port-development.md). This includes ordering,
renaming, unavailable volumes, and clearing the backup through Open Recent.

- Windows application SHA-256 `0d32490b9bed989ab934e29b7d8cf418f5e44518edd3a74d55a40928ab3b130d`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Player plugin pointer details and gesture ownership (2026-11-26)

The full Windows workspace gate passed, including strict Clippy, 716
application unit tests, and the headless visual comparison. The new tests
deliver a buffered native drag and a pending release for different buttons.
They verify that each keeps its own coordinates, pressure, and click count.
They also cover ordinary motion, cancellation, and mismatched button samples.
The QuickJS test reads a triple-click count and fractional pressure from the
listener's event object.

The locked Windows workspace build passed. The private desktop probe opened
the paused fixture and timed out waiting for the plugin's release record.
The shared OpenGL probe timed out on both the new and previous builds. A
probe using the native video controls also timed out on the new build.
The isolated processes were closed after each run.

Linux application Clippy and all 13 focused input tests passed. Strict
workspace cross-Clippy passed for Apple Silicon and Intel. Native AppKit
coordinates, mouse delivery and physical pressure still need the
[macOS desktop checks](port-development.md).

The pinned IINA player dispatches each keystroke separately to plugins. Its
normalization source explicitly defers full key-sequence support.

- Windows application SHA-256 `d416cfc2e882dfe60f8819578c32bfee0e80321097a2445264a4cb0be22abf5e`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Plugin pointer delivery and release ownership (2026-11-26)

The locked Windows workspace build and full source gate passed, including
strict Clippy, 718 application unit tests and the headless visual comparison.
The video-surface regression sends actual Slint pointer events to a QuickJS
entry. It checks event ordering and that a consumed release skips the normal
click action. A separate test retires a button whose release went to another
control, preserving its buffered final drag and the state of another button.

The earlier private desktop fixture multiplied coordinates by the desktop
scale. A diagnostic key callback showed that those clicks landed at or below
the player's video edge. With coordinates inside the video, the native Windows
controls delivered exactly one down and one up for a stationary click. A
second gesture delivered down, two drag updates and up. The plugin recorded
these events after its callbacks returned. Playback stayed paused after the
consumed releases and resumed on the third, unhandled click. The exact test
player exited normally.

Linux application Clippy and all 15 focused input tests passed, including the
video-surface entry and release ownership tests.

Strict workspace cross-Clippy passed for Apple Silicon and Intel. Native
AppKit mouse delivery and physical pressure still need the
[macOS desktop checks](port-development.md).

- Windows application SHA-256 `9d74e027a88db16b99c8a3124be7cd764e5269c6fef2a09e33361225b9e0de61`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Playlist addition order and clipboard formats (2026-11-26)

The locked Windows workspace build and full source gate passed, including
strict Clippy, 717 application unit tests and the software-rendered comparison.
The command-routing scenarios share one isolated Slint process. The new
scenario completes a later drop before an earlier folder and checks that
open, folder, URL and drop reach the engine in submission order. It also
checks that clearing or replacing the playlist discards obsolete work, and
that file and folder picker responses leave a pending media open alone.
All nine tests in the pinned Windows native playlist group passed.

Linux application Clippy, 36 focused playlist tests and the isolated player
command-routing scenario passed. The isolated Windows desktop probes loaded
the paused fixture and observed its sibling queue. The Add popup opened but
the driver could not select its native folder command. Both test processes
were closed. The Windows native picker sequence remains unverified.

Strict workspace cross-Clippy passed for Apple Silicon and Intel. The macOS
clipboard path uses AppKit's change count to detect publication errors and
decodes native clipboard records individually. The native macOS clipboard
sequence remains in the [port checks](port-development.md).

- Windows application SHA-256 `f69f5e863490a2891108f531463ad24904299c680296e68fc19f7745c7ccdfaa`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Quick Settings keyboard and accessibility focus (2026-11-26)

The locked Windows workspace build and full source gate passed. This includes
strict Clippy, 717 application unit tests, 86 widget scenarios and the
software-rendered comparisons. The test for a shortened track list caught
a changed focus target in the first run. The passing group retains the
former row position when a track disappears.

The widget group checks stable focus across track model replacements in Audio,
Video and both subtitle lanes. It also covers speed and delay reset focus,
accessible action reveal during a pane switch, disabled actions, and modified
shortcuts reaching the player.

Linux application Clippy and all 83 widget scenarios passed. Strict workspace
cross-Clippy passed for Apple Silicon and Intel. Native keyboard, accessibility
and matched appearance on macOS remain in the [port checks](port-development.md).

An isolated Windows D3D11 run invoked the four reset controls through native
accessibility. The next Right Arrow changed primary subtitle delay to 0.1 s,
secondary subtitle delay to 0.1 s, audio delay to 0.05 s and speed to 1.19×.
The playback engine confirmed each value with the same fixture paused.
The first profile left automatic quit off and the Close action did not
establish normal exit. Follow-up runs with automatic quit enabled did not
complete the first subtitle delay action. The exact test processes were
ended, and no Riina instance remained.

- Windows application SHA-256 `a134460093675f014d625d1bb13589dc9e9a02106a7ce0f909a1ed6896ebe893`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Saved positions in History and Playlist (2026-11-26)

The native Windows resume test used the pinned libmpv with null output.
Stopping playback wrote a filename comment and a saved position. Reopening
restored that position with resume enabled. Disabling resume prevented the
save and started playback from the beginning. All 75 null-output engine tests
passed in 10.99 seconds.

The locked Windows workspace build and full source gate passed, including
strict Clippy and 718 application unit tests. The group covers stream address
identity, legacy Windows file URL decoding, bounded filename comments and
playlist refresh after a load or stop. Strict workspace cross-Clippy passed
for Apple Silicon and Intel. All 26 focused Linux tests passed. Desktop and
native macOS checks for these changes remain open.

### Playback History window layout (2026-11-26)

The Windows workspace source gate passed with strict Clippy, 720 application
unit tests, and the player and Settings pixel comparisons. The History input
test drags the Progress column divider, adjusts it with the keyboard, sets
Played At through accessibility, and checks that narrow layouts retain the
chosen widths for reopening. The frame tests cover negative monitor
coordinates and a saved position on a disconnected display.

The locked Windows workspace build passed. In a private Windows desktop,
native accessibility set the column widths to 182 and 220 logical pixels.
Closing History saved the window and both widths. A fresh process reopened
History with the same outer position `(72, 135)`, outer size `3696 × 1872`,
client size `3660 × 1769` and column widths. Closing the player and then
History exited that exact process normally. The restart test confirmed the
fix after the first attempt reopened at the default size.

All 14 focused Linux History tests passed for the column changes. The final
Linux application passed strict Clippy. Strict workspace cross-Clippy for the
final changes passed on Apple Silicon and Intel. Native macOS and Wayland
layout restoration still need desktop verification.

- Windows application SHA-256 `3e86dbbb851f4ea2281f36f80fb319113a34beb212b21569aa7202dd22e3c9f7`

### Playback History resume identity (2026-11-26)

The Windows workspace source gate passed with strict Clippy and 724 application
unit tests. The History group covers matching local filenames under both
engine policies, restoring older archive rows, retaining saved keys across
policy changes, and keeping competing player observations on their own visits.
Plugin history continues to expose its established fields.

All 75 native Windows playback engine tests passed in 12.10 seconds. The resume
test checked the basename-derived file and its optional filename comment. It
then reopened the media from another directory and resumed the saved position.

The locked Windows workspace build, 35 focused Linux application tests, and
strict workspace cross-Clippy for both Apple architectures passed. The new
reader accepts archives without resume keys. Entries saved with a key require
the updated reader.

### Profile compatibility cleanup (2026-11-26)

The Windows workspace gate passed with strict Clippy and 721 application unit
tests. History tests cover archive reads, atomic clear and removal, unreadable
archive preservation, and resume progress for rows with a recorded key. Clearing
the archive preserves the exact Settings file bytes. The Windows credential
store test still covers saving, loading and deleting a separate test credential.
The locked Windows build, all 75 native Windows playback tests, and 44 focused
Linux application tests passed. Strict workspace cross-Clippy passed for Apple
Silicon and Intel.

History stored only in old Settings files is outside the standalone archive.
Subtitle credentials load from the system store. The settings parser uses the
current names for the new-window shortcut and seek amount.

### Live saved positions and player close (2026-11-27)

The locked Windows workspace gate and build passed, including strict Clippy,
722 application unit tests and the Windows software-rendered pixel baselines.
The saved-position tests cover coalescing edits in History, rejecting reads
started before an edit, and isolating playlist invalidation by profile.
Windows Settings now opens the current Riina profile directly.

All 75 native Windows tests passed in 12.01 seconds with the pinned DLL and
null output. The resume test writes and deletes the file while paused in the
same media generation. It also checks Save on Stop, resume from a moved file,
consumption of the old position, and close-time saving with the preference
enabled and disabled.

On a private Windows desktop, the locked debug executable passed playback,
volume, fullscreen, minimize/restore, preference saving and shutdown checks.
After the exact process exited, its disposable profile contained a saved
position of 3.0 seconds for the verified fixture. Native video material
capture fell back to mpv sampling on that desktop. History and Playlist
presentation, physical display output and HDR remain separate acceptance checks.

- Windows executable SHA-256 `d2aad338e43b7f08aa8c7a5443bbcccc5379f5112a79cf73fa965763cc83f2bc`

All 36 focused Linux application tests passed. The native resume scenario
also passed with the local backported Linux libmpv build and null output.
Strict workspace cross-Clippy passed for Apple Silicon and Intel.

### Playlist duration and metadata reader lifecycle (2026-11-27)

The locked Windows workspace gate and build passed. The gate includes strict
Clippy, 725 application unit tests and the Windows software-rendered pixel
baselines. The new regressions check stream duration retention across
advancement and distinct URLs, admission of local files to the duration
probe, and preservation of WAV tags with the tag-only reader. Both reader
tests check that the worker reservation is released when the queue drains.
The 75 pinned Windows native tests passed in 11.98 seconds with null output.
They include a standalone local duration probe for video, audio, cancellation
and an unavailable file.

A private Windows desktop smoke run verified playback, fullscreen,
minimize/restore and normal shutdown. The test process exited and the
application log contained no remaining playlist duration reader at shutdown.

- Windows executable SHA-256 `451a6f737055a8f536f32c006693ff11c8e397fc4f91713fe48e719f73c90db5`

All 11 focused Linux application tests passed. Strict workspace cross-Clippy
passed for Apple Silicon and Intel.

The locked Linux application build ran on isolated X11 with llvmpipe and a
loopback fixture server. The playlist initially showed both local durations
and left both stream durations blank. The server recorded the first request
for each stream when playback reached its row. After moving from the
five-second video stream to the two-second audio stream, the video row kept
its duration and the four-row total showed `0:17 in total`. The named playlist
workers had exited when inspected, and closing the player ended the exact
test process.

- Linux executable SHA-256 `ab4e2d91042baeb1413a94161ecb2af165bda25da157e8010c729f4253afeb3f`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Playlist selection, keyboard input and localized summaries (2026-11-27)

The locked Windows workspace gate passed with strict Clippy, 725 application
unit tests, 87 headless widget tests and the Windows software-rendered pixel
baselines. The application callback test selects a row through accessibility,
deselects it, and verifies that Remove sends only the other selected ID. It
also checks the enabled state of Remove, shuffle's checked state and repeated
Enter while a popup is open.

The widget tests cover holding Return on Add and Sort in both Playlist
surfaces as focus moves away, and releasing Shift before F10 while a row
owns focus. The duration test checks totals and selection summaries in
English, Russian and Arabic and covers incomplete row durations. All 75
pinned native Windows tests passed in 11.88 seconds with null output. The
subtitle test rewrites a disposable SRT, opens the same path again and
observes the edited text while playback stays paused and the track count
stays stable.

The locked Windows workspace build passed. On a private desktop, Shift+F10
opened the focused row's native context menu. Windows UI Automation selected
a queued row and invoked Remove. The native queue then contained the two
other items, the original video stayed paused, and the exact process exited.
The same executable passed the separate playback, fullscreen and shutdown
smoke test.

- Windows executable SHA-256 `1cb7314ae7ffabfa86fd1d9c555ecd425d44fea1ad729e3814965f6d02aec262`

All six focused Linux application tests passed, covering the playlist
metadata suite and the headless player callbacks. Strict workspace cross-Clippy
passed for Apple Silicon and Intel.

### Subtitle encoding and independent subtitle lanes (2026-11-27)

The Windows workspace gate passed with strict Clippy, 725 application unit
tests, 87 headless widget tests and the software-rendered pixel baselines.
All 76 pinned native Windows tests passed in 12.03 seconds with null output.
The encoding regression rewrites two external subtitle files during paused
playback and verifies that the refreshed cues return to their original lanes.
It also sends consecutive encoding changes and turns the primary lane off,
checking that the reloaded secondary stays selected and no tracks are added.

All eight native Linux subtitle tests passed using the local backported
libmpv build with null output. The locked Windows workspace build and strict
workspace cross-Clippy for Apple Silicon and Intel also passed.

### Obsolete preference fields and equalizer paths (2026-11-27)

The Windows workspace gate passed with strict Clippy, 725 application unit
tests, 87 headless widget tests and the player and Settings pixel baselines.
The preference tests cover default appearance recovery, typed equalizer
selections, subtitle credentials excluded from JSON, and interleaved writes
that remove an optional subtitle provider without reviving it from an older
snapshot. Linux passed all 288 portable core tests.

Profiles now use the current explicit appearance field. A profile saved
before that field existed uses the current default appearance. The compact
UI setting uses its current field, and saved user equalizer selections
require their type flag.

All 76 pinned Windows native tests passed in 11.82 seconds. The locked
Windows build and strict workspace cross-Clippy for Apple Silicon and
Intel passed. On a private Windows desktop the debug executable passed
all ten playback, fullscreen, preference persistence and lifecycle smoke
checks in 9.06 seconds. The test process exited and no Riina process remained.

- Windows executable SHA-256 `73566f97529f8f90b8a86c7785a122252225ddb3322e2fbbba876df5f7aeb2e9`

### Playback History search and progress (2026-11-27)

The locked Windows workspace gate and build passed with strict Clippy,
725 application unit tests, 87 headless widget tests and the player and
Settings pixel baselines. All 76 pinned native tests passed in 12.01 seconds.
All 31 focused Linux History tests and strict workspace cross-Clippy for
Apple Silicon and Intel passed.

The History tests cover search by decoded local and URL paths, selection
preserved during an in-place progress update, and a single action from held
Return and Delete keys. A private Windows desktop used saved positions of
1.51 and 47.5 seconds to verify the `00:02` and `00:47` labels. The search
matched accented local and stream paths and excluded the URL query. Native
date and folder grouping, individual and bulk expansion, and cleanup of
the exact player process also passed.

- Windows executable SHA-256 `373d61ad0f4eb19e552f5c54409d56c369f221f6d9f7bfd2458179a980c2a1e3`

### Matroska field-order diagnosis (2026-11-27)

The pinned Windows DLL reported both original v210 fixtures as progressive
with automatic demuxer selection. With libavformat forced, it reported both
as interlaced and distinguished their field order. The MPEG-2 companion
fixture reported bottom-first fields on either path. Comparing the 72
default-path saved frames reproduced six out-of-order v210 bottom-first
frames with deinterlacing active. Their frame cadence was correct.

A local Linux experiment passed the Matroska track's interlacing and field
order to the decoder through the native Matroska demuxer. It used mpv
`41f6a645068483470267271e1d09966ca3b9f413` and libavcodec 62.11.100.
Both field orders were observed, and all 72 native saved frames matched the
original moving-field pattern. The experiment used software decoding and
null output. The pinned Windows DLL still has the six-frame failure.
[Matroska field-order specification](https://www.rfc-editor.org/rfc/rfc9559.html#section-5.1.4.1.28.2)

- Experimental Linux libmpv SHA-256 `812c884957aca6d4d77cf861cab248baaf0866a8d58d079b32ca4b40896fb62d`

### Matroska release build and field-order check (2026-11-27)

The Windows build recipe now applies the field-order patch to the pinned mpv
revision `36abaa32d00a7229ee206aae12dc0e97e7962dca`. The source index records
the upstream bytes, the patch and recipe hashes, and the build image digest.
Candidate verification checks this identity before starting native tests.
The registry returned `MANIFEST_UNKNOWN` for the previous build image. Both
layers and the manifest of the replacement amd64 image verified by digest
before a local Windows cross-build began.

The Windows workspace gate, locked build and strict Apple cross-Clippy for
both architectures passed. All 76 native tests passed in 11.90 seconds against
the existing development DLL in the default test mode. The release-mode test
detected missing interlaced field flags in both that DLL and the verified
Riina 4.2.1 release DLL. It passed all 72 saved frame comparisons against the
experimental Linux engine and against a Linux build of the exact mpv revision
and patch selected by the Windows recipe. The latter used libplacebo
`1dd022687b9ac1dd996855b51433bf770ae76aab`, libavcodec 62.11.100, software
decoding and null output.

The Windows candidate DLL, extracted application and installer still require
verification with the rebuilt engine.

- Patched Linux libmpv SHA-256 `9c798805405cc047a29e52059fe7da5d2f89df36cddac6ff84909c1feaa763ea`

### Exact release source selection (2026-11-27)

The Windows release workflow now carries one resolved commit through the native
build, Windows package, verification and publication jobs. The engine uses the
build image pinned in that commit. Selecting an artifact run or published
engine remains an explicit dispatch input.

The fast workspace gate passed all 78 packaging and script tests. A local
exercise ran the workflow's source-selection shell step with separate tagged
and dispatch commits, verified the older tag selected its own image, and
checked both explicit reuse inputs and rejection of conflicting inputs.
The hosted release workflow remains unverified for this change.

### Subtitle track cycling during encoding reload (2026-11-27)

The Windows native regression reproduced a lost Next Subtitle action during
two consecutive encoding changes. The secondary cue returned with the primary
lane still off. The updated worker waits for both restored selections before
cycling. The regression checks that the refreshed primary cue appears, the
secondary cue stays in its lane, and a later explicit primary choice takes
precedence over an earlier cycle.

The Windows workspace gate, locked build and strict Apple cross-Clippy for
both architectures passed. All 76 pinned Windows native tests passed in
10.87 seconds. All eight focused Linux subtitle tests passed with the locally
patched libmpv build and null output.

### Reverse and secondary subtitle cycles during encoding reload (2026-11-27)

The native regression exercises a chained reverse, forward, and reverse
profile binding and a reverse secondary binding across encoding changes. The
worker waits for libmpv to report both restored selections before cycling. Each
cycle follows the current native track order, and the other lane keeps its
refreshed cue.

The Windows workspace gate, locked build, and strict Apple cross-Clippy for
Intel and Apple Silicon passed. All 77 pinned Windows native tests passed in
10.84 seconds. With the exact patched Linux libmpv build and null output, all
nine subtitle tests passed, and the reverse-cycle regression passed three
additional runs.

### Current preferences and package formats (2026-11-27)

Preference loading and saving share the same JSON object parser. The release
verifier accepts the current native source index format, and the Windows smoke
capture reads its controller marker from the test profile log.

The Windows workspace gate, all 78 script tests, the locked build, and strict
Apple cross-Clippy for both architectures passed. A PowerShell exercise checked
the controller marker with absent and unrelated profile log entries and with
the marker present. The freshly rebuilt Windows executable passed playback,
preference writes, fullscreen and minimize/restore using `catalog.mkv` on an
isolated desktop in 9.08 seconds. Its process exited normally.

### Windows native libvpl source pin (2026-11-27)

The native Windows build completed LLVM and the MinGW toolchain, then stopped
at the builder's libvpl patch. The cloned source already included the MinGW
string macro fix in commit `412c5cf`. The recipe now pins libvpl to
`ec718e8ede859f16d29c3cdeba3a3025031bc83d` and disables that patch step. The
release verifier checks libvpl's recorded source revision alongside mpv's.
The source snapshot restore also initializes each repository under the
captured `src_packages` path.

The recipe passed Bash syntax validation, its libvpl hunk applied against the
exact builder checkout, and all ten release artifact tests passed. The rebuilt
Windows DLL and its package checks remain pending.

The dependency sweep also exposed a fontconfig patch that included obsolete
debug logging around the old font scanner. The recipe pins fontconfig at
`9564f0d1d00c46dc32bbbe4abcd6d71200786173`. It retains the Windows font and
cache initialization and the Windows directory-header adjustment. Both
retained patches applied in order to the files from that revision. The two
commit-pinned packages use the builder's detached-checkout configuration.

### Quick Settings translations (2026-11-27)

The narrow-player widget test switches among the Layout, Video, Subtitles and
Audio tabs while using the Russian and Arabic catalogs. The longer Russian
aspect caption increases its segment width. Activating it still sends `Default`
to playback. The Arabic secondary subtitle row keeps its mixed-script media
title and sends the native track token. Changing back to English refreshes the
equalizer's accessible name.

The Windows workspace gate and locked build passed. All 88 widget cases passed,
along with the existing Windows headless player and Settings pixel baselines.
Both localization widget tests passed on Linux x86-64.

### Windows FFmpeg build configuration (2026-11-27)

The resumed Windows build completed libvpl, fontconfig, OpenSSL and SPIRV-Cross.
FFmpeg rejected an OpenGL option removed upstream in `f3aa9ceb4`. The recipe
pins the FFmpeg source used by the candidate to
`64b26fdb5570c8bec3dfe6a84df79362113a3c5e` and removes that option. The full
configuration passed in the pinned build image with the existing dependencies.
The release verifier now checks the pinned FFmpeg revision. All ten release
artifact tests passed. Compilation and the engine playback checks remain open.

### Opening and closing player windows in one process (2026-11-27)

The obsolete process-launch fallback and its private arguments are gone. The
player-manager regression checks readiness before opening media and after
retirement, plus the transfer of Unicode paths, resume time and playlist intent.
The browser launch test checks that a link still carries its requested start time.

The full Windows workspace gate, locked build and 88 widget cases passed. On an
isolated desktop, the native picker opened grouped and separate selections in the
existing process, kept the original player, and reused an already-open file. The
grouped probe passed after it waited for the new frame's Playback menu. Closing
one of two players left the other open. History kept the process alive after the
last player closed, then returned to Welcome. Closing Welcome exited normally.
Strict macOS cross-Clippy passed for Intel and Apple Silicon with the idle
New Window action preserved.

### Rebuilt Windows playback engine (2026-11-27)

The candidate build resumed on disk-backed storage after the temporary
filesystem filled during linking. FFmpeg and mpv compiled, and the corrected
builder cleanup completed with mpv on the pinned detached revision. The
already-linked DLL kept its SHA-256 through the cleanup and packaging.

The complete runtime inventory, imports, notices and source manifest passed.
All 77 native Windows tests passed in 12.44 seconds with
`RIINA_REQUIRE_FIELD_ORDER=1`, including the field flags, cadence and 72 saved
frames from the four raw and MPEG-2 interlaced fixtures. The exact staged
application passed playback, fullscreen, preference writes and shutdown on an
isolated desktop in 9.13 seconds. This run used the development application
binary. Portable release and installer verification have their own checks.

- Windows libmpv SHA-256 `08b95b3edfa98b1f95a1d3eeebadb4d59ea2f4236464b480eb2235775cb0d934`
- Windows application SHA-256 `895ec6a34b8d0b66b2d1fa166c18189472db9c9837f4ffadd837776f73912701`

### Reuse of an idle Welcome player (2026-11-27)

New file requests with default startup options can use a visible session still
waiting for its first file. The request reserves that session before revealing
its playback frame. The focused startup test covers plain and explicit
playlist selections with a resume point and selections with engine options.

Isolated Windows picker tests recorded the hidden Welcome player's window
handle and verified that it became the playback frame for the first selected
file. Grouped opening kept both clips in that player. Separate opening reused
it for the first clip and created another frame for the second clip. The
separate probe changed the grouping preference after opening Welcome and
before starting the picker. The original frame retained its identity, a
duplicate selection reused the existing file window, and both processes
exited normally. The full Windows workspace gate and locked build passed,
including 726 application tests and 88 widget cases. Strict macOS cross-Clippy
passed for Intel and Apple Silicon.

The locked Linux application build, strict Clippy and 32 focused application
tests passed. In an isolated X11 session, closing the last paused player opened
Welcome in the same process. Closing Welcome exited that process. This check
used the Linux application at `93e486ee`.

### Playback History and plugin storage cleanup (2026-11-27)

The Windows workspace gate passed with strict Clippy and the software-rendered
player and Settings pixel test. History tests verify that late metadata updates
preserve the live position while omitting it from the archive. An archive
containing a cached position retains its history row. Reopening History reads
the current position from mpv's saved file.

The plugin preferences test still imports IINA's binary property list using
the exact identifier and checks case-sensitive package identity. A property
list named after Riina's JSON store is ignored. Current Riina JSON files retain
the existing shared write and retry behavior.

### Local Windows package with the rebuilt engine (2026-11-27)

The portable ZIP and setup executable were assembled from source `73f3efa6`
and the rebuilt native runtime. The package passed notice, manifest and import
checks. The extracted release executable passed playback, native controls,
fullscreen, preference writes and shutdown on an isolated desktop in 9.03 seconds.

The live installer test requires a separate Windows profile. Inno used the
fixed Start menu group when a local test supplied a different group. The test
now checks for the default installed executable as well as the uninstall
registration and existing shortcuts. The preflight rejected this installed
profile without changing either shortcut or the installed executable.

### Opening media in a stopped player (2026-11-27)

The Windows native file picker opened a second clip in a new player. Stop and
Clear Playlists left that frame visible. Opening a third clip from the original
player reused the exact stopped frame. The original frame kept its first clip.
Closing both frames ended the isolated application process normally.

The locked Windows build and workspace gate passed with 727 application unit
tests, 88 widget cases and the headless pixel comparison. All 77 native tests
passed with the rebuilt Windows engine and strict field-order checks. The
native Stop regression verified the reply after EOF, a second Stop while
already idle, and retirement of the old reply on a following failed load.
Strict macOS cross-Clippy passed for Intel and Apple Silicon.

Linux strict Clippy and 32 focused application tests passed. The native Stop
regression passed with Linux libmpv. In an isolated X11 session, closing a
paused player returned to Welcome in the same process, and closing Welcome
exited it.

The pinned IINA `PlayerCore.idleActiveChanged` also closes the visible
playback window while retaining the idle core. Riina's current Stop path
keeps its playback frame visible. That window transition remains open.

The Windows picker reproduced a duplicate when the stopped window requested
media already active in another player. After routing separate selections
through the manager, the same request kept the existing player and left the
stopped frame empty. The focused application gate, including all 88 widget
cases, and the locked Windows application build passed.

Welcome's own picker used its original playback frame for a single file.
Grouped selection kept both files in that frame. Separate selection reused
the original frame for the first file and opened a second frame. Both runs
shut down normally. Repeat probes that opened the native File menu through an
isolated desktop were intermittent.

### Stop closes the playback window (2026-11-27)

Stop completion now requires mpv's idle notification, the matching command
reply and an empty playlist. The deferred window action rechecks that request.
The native playback regression checks the idle state and reply together after
EOF and after a second Stop on an already idle engine.

On an isolated Windows desktop, Stop hid one of two playback frames. A local
browser activation for a third file reopened the same native frame in the
original application process. With automatic quit disabled, stopping the last
player returned to Welcome, which closed normally. With it enabled, stopping
the last player ended the process. The automatic-quit probe passed on a retry
after its initial native menu dispatch timed out.

The locked Windows build and workspace gate passed with 726 application unit
tests, 88 widget cases and the headless pixel comparison. All 77 Windows native
tests passed with the rebuilt engine and strict field-order checks. Strict
macOS cross-Clippy passed for Intel and Apple Silicon. Native macOS window
lifecycle, plus Stop in fullscreen, Music Mode and PiP, still need live checks.

The locked Linux application build, strict Clippy, 31 focused application tests
and the native Stop regression passed. An isolated X11 run opened two paused
players, hid one with its Stop shortcut, and reopened the same X11 window with
a third file in the original process. Stopping the remaining player returned
to Welcome. Closing Welcome ended that process.

### Playlist end follows the keep-open policy (2026-11-27)

An isolated Windows player advanced to the second file in the same native
frame with automatic advance enabled. With Keep Window Open off, the second
file returned to Welcome in the same process. With Keep Window Open on, the
second file stayed at EOF. Disabling automatic advance held the first file
at EOF even with Keep Window Open off. Closing Welcome ended each process.

The locked Windows build and workspace gate passed with 727 application unit
tests, 88 widget cases and the headless pixel comparison. All 78 native tests
passed with the rebuilt Windows engine and strict field-order checks. The new
native case checks that an older file generation cannot clear the current
queue and that the final file's idle queue can be cleared. Strict macOS
cross-Clippy passed for Intel and Apple Silicon. Native macOS window behavior
still needs live checks.

The locked Linux application build, strict Clippy, 31 focused application
tests and the native EOF regression passed. In an isolated X11 session the
same playback window advanced to the second file, then closed and returned
to Welcome. Closing Welcome ended the original process.

In a Windows follow-up, an open file picker held its player frame visible
for five seconds after mpv became idle. Canceling the picker closed the
finished player, returned to Welcome and allowed the original process to
exit normally. Selecting a third file from that picker resumed playback in
the original frame and returned to Welcome when the replacement finished.
The workspace gate and locked Windows build passed after the dialog change.
Strict macOS cross-Clippy passed for Intel and Apple Silicon.
The locked Linux application build, strict Clippy and 31 focused tests passed.
The two-file playback and Welcome shutdown probe passed on the updated Linux
build in an isolated X11 session.

The next opening baseline used a deliberately invalid `.mkv` selected from
Welcome. Windows displayed `unrecognized file format` in the playback frame.
The frame stayed open until closed manually. The pinned reference closes the
failed player and presents an opening error separately.

### Failed local opens and URL retry (2026-11-27)

The Windows workspace gate passed with 727 application tests, 88 widget cases
and the software player and Settings pixel comparison. All 79 Windows native
tests passed with the rebuilt engine and strict field-order checks. The native
suite tested playlist continuation after a failed entry, cleanup of the idle
queue after the last entry failed, and the identity of the failed HTTP attempt.

On an isolated Windows desktop, a grouped file selection advanced from an
unreadable entry to a playable clip without an alert. A loopback HTTP 404
closed its player and left the error in Open URL. Editing the address there
played a new stream, dismissed Open URL and allowed normal shutdown.
Opening the unreadable file by itself closed its playback frame and showed a
separate native error. Dismissing the alert returned to Welcome, which closed
normally in the same process. With automatic quit enabled, dismissal ended
the process directly.

The locked Linux application build, strict Clippy and 34 focused tests passed.
In an isolated X11 session, opening an unreadable file from the command line
closed the player and showed a separate alert. Dismissing it returned to
Welcome, which closed normally. Strict macOS cross-Clippy passed for Intel
and Apple Silicon. Native macOS alert and retry behavior still needs live
verification.

A separate Windows baseline sent Stop directly to libmpv while a local clip
was paused. The engine became idle and the player frame remained visible.

### Stop requested by the native engine (2026-11-27)

In an isolated Windows desktop, mpv's playlist-next command loaded the second
paused clip in the same frame. Plain Stop and Stop with `keep-playlist` each
closed the frame and returned to Welcome. Closing Welcome ended the original
process normally.
With another player open, Stop with `keep-playlist` hid the stopped frame.
The same idle engine still reported both entries through its existing native
connection. Closing the remaining player and Welcome ended that process.

The Windows workspace gate, locked build and all 80 native playback tests
passed. The new native case verifies that an older generation cannot finalize
the current clip, that native Stop can preserve the requested queue, and that
the application can subsequently clear it with its own Stop command.

The locked Linux application build, strict Clippy and 34 focused tests passed.
In an isolated X11 session, native playlist-next retained the same playback
window. The probe waited for the second file to finish loading before sending
Stop. The player closed and returned to Welcome, which closed normally in the
same process. Strict macOS cross-Clippy passed for Intel and Apple Silicon.

A separate Windows baseline sent Quit directly to mpv while playback was
paused. The application and its playback frame remained open. The pinned IINA
shutdown handler initiates application termination in this case.

### Quit requested by the native engine (2026-11-27)

An isolated Windows run sent `quit` to a paused engine. Riina closed normally.
A second run opened two players and sent `quit-watch-later` to the first
engine after seeking to two seconds. The resume position reached disk, both
engines shut down and the original application process exited successfully.

The Windows workspace gate, locked build and all 81 native playback tests
passed. The new IPC regression verifies that the worker publishes shutdown,
rejects new requests and waits for the final owner. The same case passed on
Linux, along with the locked build, strict Clippy and 34 focused tests. In
an isolated Linux X11 session, the shared-renderer player closed and released
its engine after receiving `quit`. Strict macOS cross-Clippy passed for Intel
and Apple Silicon. Live macOS shutdown still needs verification.

A Windows stream-cancellation baseline waited for a stalled HTTP request
before activating Stop Loading. Open URL returned to its editor and the idle
playback frame stayed visible. Retrying with a playable URL succeeded and
the application closed normally afterward.

### Canceling Open URL (2026-11-27)

Two isolated Windows runs stalled HTTP playback on a loopback server. Stop
Loading closed the playback frame and left the original URL editable without an
error. Resubmitting a playable URL opened a new frame and started playback.
Closing Open URL during the stalled request also closed its playback frame.
Both runs returned to Welcome when the last playback window closed and
exited normally when Welcome closed.
The isolated Windows regression runs also confirmed the separate alert for a
failed local file, playlist advance past a failed entry, and a successful retry
from Open URL after an HTTP 404.

The workspace gate passed with 728 application tests, 88 widget tests and the
software player and Settings pixel comparison. The locked build and all 82
native Windows playback tests passed. Native tests cover cancellation before
the engine loads a file, cancellation of a running HTTP load and replacement
playback. The application regression checks that an older attempt cannot
retire a newer request.

The locked Linux build, strict Clippy, 35 focused application tests and three
native HTTP tests passed. Closing Open URL during a stalled command-line
stream in an isolated X11 session returned to Welcome. Closing Welcome ended
the original Linux process. Strict macOS cross-Clippy passed for Intel and
Apple Silicon. Live macOS cancellation still needs verification.

### Stream opening, buffering and seeking feedback (2026-11-27)

An isolated Windows run waited for a stalled loopback HTTP request. The
player's accessibility tree exposed Opening stream during the wait. Stop
Loading removed the card and its playback frame. Closing Welcome ended the
original application process.

An isolated Windows seek jumped to 24 seconds in a remote WAV while its
server held the data. The player exposed Seeking without a cache percentage.
Releasing the data resumed playback past the target and cleared the card.
A separate cache wait showed 53% fill, 1.52 MiB buffered and 9.46 KB/s input.
Releasing the bytes started playback and cleared the indicator. Separate
runs disabled each display switch and confirmed the corresponding native
cache pause or seek still occurred. Each isolated process closed normally.

The locked Windows build and workspace gate passed with 730 application
tests, 88 widget tests and the software player and Settings comparison.
All 82 Windows native tests passed. The HTTP playback case observed
forward-buffered bytes while audio was playing. The stream cancellation
case matched a stalled file's active playlist identity before canceling it.
The player test covers the opening, buffering and seeking labels,
the two display switches and removal of feedback when the media stops.
The Settings transaction confirms that changing either display switch leaves
the native cache configuration in place.

The locked Linux application build, strict Clippy, 36 focused app tests and
three native HTTP tests passed. An isolated X11 run exposed Opening stream
through AT-SPI while the server stalled. Closing Open URL canceled the load,
and closing Welcome ended the original process. Strict macOS cross-Clippy
passed for Intel and Apple Silicon. Live macOS behavior and matched pixels
still need verification.

### Pause playback on suspend (2026-11-27)

Two isolated Windows runs delivered suspend and resume messages to the
playback owner without suspending the computer. With the preference enabled,
the pinned engine paused and stayed paused through both resume notifications.
With the preference disabled, it kept playing. Both runs disabled system media
controls, closed via Welcome and left no Riina process.

A third isolated run changed the sleep switch in General Settings while the
same player was open. Disabling it kept playback running through suspend.
Re-enabling it paused that same player on the next notification.
The Windows shared OpenGL player also paused and stayed paused through
simulated resume, then closed normally.

The locked Windows build and workspace gate passed with 731 application
tests, 88 widget tests and the software player and Settings pixel comparison.
The application test checks live, loading, buffering and seeking playback,
already-paused and stopped engines, and engines entering shutdown.

The locked Linux application build, strict Clippy and 14 focused tests passed.
Two isolated X11 runs used a private D-Bus peer to deliver logind suspend and
wake signals. The enabled player paused and stayed paused on wake. The
disabled player kept playing. Both processes closed via Welcome.

Strict macOS cross-Clippy passed on Intel and Apple Silicon targets. Physical
suspend and wake timing and the macOS desktop workflow still need verification.

### Pause playback when inactive (2026-11-27)

Isolated Windows tests sent focus and activation messages to the playback
windows on a private desktop. The enabled preference paused and resumed the
first engine when focus left the application or moved to a second player.
Settings and the video frame-to-controls handoff kept playback running.
A manual pause survived focus loss and return. A separate run confirmed the
disabled preference kept playback running. Both processes closed normally.

On an isolated X11 desktop, moving focus between two playback windows paused
and resumed their respective engines. A separate X11 client caused the same
pause and resume, while Settings preserved playback and a manual pause
survived the focus round trip. Closing Welcome ended the original process.

On an isolated native Wayland session with XWayland disabled, moving focus to
a separate application paused playback and returning focus resumed it.
Settings preserved playback through its focus handoff. Closing the player
ended the same process normally.

The locked Windows build and workspace gate passed with 733 application
tests, 88 widget tests and the software player and Settings comparison.
The locked Linux application build, strict Clippy and 15 focused tests passed.
The application tests cover routing between players and auxiliary windows,
and returning focus before a replacement open reaches the engine. Strict
macOS cross-Clippy passed for Intel and Apple Silicon. Native macOS focus
behavior still needs a desktop run.

### Linux desktop document opens (2026-11-27)

On isolated X11, Utilities registered the generated launcher for video only.
GIO reported Riina as the AVI default while WAV did not gain a default.
With an existing player open, GIO launched two files in their submitted order
into the same window, process and mpv playlist. One filename contained spaces,
a percent sign and Japanese characters. The executable was in a folder with
spaces and a dollar sign. Opening another AVI through the registered default
reused the same player. A cold launch with separate windows enabled opened
two players in one process. Each process exited normally after its last
player closed.

In isolated native Wayland with XWayland disabled, a cold desktop request
started playback. GIO then sent a two-file selection to the existing window
and playlist. The application exited normally on close.

The locked Linux application build, strict Clippy and 17 focused tests passed.
The tests cover ordered activation packets, paths that resemble options, the
launcher with no arguments and the shared document and window lifecycle.
The locked Windows workspace build and full gate passed with 733 app tests,
88 widget tests and the software player and Settings pixel comparison.
Strict macOS source checks passed for Intel and Apple Silicon. Finder runtime
behavior still needs native macOS verification.

### Screenshot format selection and temporary output (2026-11-27)

An isolated Windows Settings session found the Format control by searching for
AVIF. The selector saved AVIF while file output was off and retained it when
file output was enabled. The Playback menu saved an AVIF from the paused
fixture. The preview offered Delete, Edit and Reveal. Delete removed the
exact capture, playback stayed paused, and the player exited normally.

On isolated Linux X11 and native Wayland, clipboard-only captures each had an
absolute saved-file template. AVIF on X11 and JPEG XL on Wayland transferred
two distinct 320 × 180 images apiece to an external clipboard reader.
Each process used an owner-only temporary directory and left the configured
save folder empty. The copied images were removed after decoding, and closing
the player removed the empty temporary directory.

The locked Windows workspace build and full source gate passed with 733
application tests, 88 widget tests and the software player and Settings pixel
comparison. All three focused Windows native screenshot tests passed.
The locked Linux application build, strict Clippy and 12 focused tests passed.
Strict macOS source checks passed for Intel and Apple Silicon. Native macOS
screenshot interaction still needs desktop verification.

### Shared subtitle discovery settings (2026-11-27)

An isolated Windows player started with the advanced mpv option
`sub-auto=exact`. Searching Settings for AVIF and changing the format and
file-saving option preserved that value. The player captured the paused
frame and closed normally.

Regression tests confirm that fullscreen-at-open and subtitle discovery
settings save even when all 64 decoder queue slots are occupied. They also
confirm that a failed save restores the previous encoding and leaves the
discovery policy unchanged, and that a committed policy reaches peers and
their Settings forms on the same profile.

In an isolated Linux X11 session, two paused players using the same profile
started with discovery disabled and no external subtitle tracks. Enabling
filename matching in one Settings window attached each video's own caption
without changing either player's native setting. Disabling matching retained
both attached tracks and prevented discovery on the next file. Closing the
last player ended the tested process normally.

The locked Windows workspace build and full source gate passed with 734
application tests, 88 widget tests and the software player and Settings pixel
comparison. All 12 focused Windows native subtitle tests passed. The locked
Linux application build, strict Clippy and 85 focused tests passed. Strict
macOS source checks passed for Intel and Apple Silicon. Native macOS Settings
and playback interaction still need desktop verification.

### Jump To exact playback position (2026-11-27)

The headless player test opened Jump To with a deliberately stale controller
label and confirmed that the draft used the latest observed playhead with
three fractional digits. It also covered the retained final frame, a file
without a reported time, rejected input, and a draft submitted after playback
changed files. The shared widget test confirmed that typing replaces the
selected value even after hiding the controller and reloading media. Tab and
Shift+Tab stay within the prompt, Return submits or cancels according to
focus, and the accessible OK action submits the draft.

An isolated Windows native-video session opened the prompt from the Playback
menu. Invalid input left the paused clip at 1.250 seconds and Cancel closed
the prompt. A second open showed the new playhead at 2.500 seconds. The
accessible OK action sought to 3.125 seconds and playback stayed paused.
Submitting an earlier draft left a replacement clip at its beginning.
Closing the player ended the tested process normally.

On an isolated Linux X11 display, Ctrl+J selected the millisecond playhead.
Unmodified J left the prompt closed. Typing replaced the selection, invalid
input preserved the current frame, and Escape dismissed the prompt. Tab
navigation and Return reached 3.125 seconds while playback stayed paused.
The field kept focus across replacement. Return closed the old draft and
left the new clip at its beginning. Normal close ended the process.

The Windows locked workspace build and source gate passed with 734 application
tests, 88 widget tests, and the software player and Settings pixel comparison.
All eight focused native seek tests passed. On Linux the locked application
build, strict Clippy, headless player test and 85 widget tests passed. The
strict macOS source check passed for Intel and Apple Silicon. Native macOS
prompt behavior and matched visual comparison remain open.

### External audio and subtitle file pickers (2026-11-27)

In an isolated Windows native-video player, both menu commands opened the
Shell picker in the current clip's Unicode folder. Audio showed WAV and MKV
and filtered out SRT. Subtitles showed SRT and MKV and filtered out WAV.
Selecting the same uppercase-extension MKV in the two pickers added its audio
and embedded subtitle tracks to the paused AVI. A picker submitted after
native file replacement left the new file's tracks unchanged. Closing the
player ended the tested process normally.

On isolated Linux X11, the Audio and Subtitles sidebar actions supplied the
player's parent handle, the Unicode media folder, single-file selection, and
the expected extension filters to a test XDG FileChooser portal. Replies
loaded audio and subtitles from the same MKV in the paused clip. A delayed
subtitle reply left the replacement clip paused without imported tracks.
The player exited normally. This run verified the application's portal
requests and playback, with native chooser rendering still open.

The locked Windows workspace build and full source gate passed with 735
application tests, 88 widgets, and the software player and Settings pixel
comparison. All 82 tests in the native null-output suite passed. The picker regression
covers stale player opens, stale decoder generations, valid file classes,
the active entry's directory and the absence of a local folder for streams.
Linux passed the locked application build, strict Clippy and the picker
regression. Intel and Apple Silicon macOS source checks passed. Native macOS
picker interaction remains open.

### Rejected external track attachments (2026-11-27)

An isolated Windows native-video player selected an invalid Matroska file
from its Audio and Subtitles pickers. The file chooser closed before each
track-specific alert appeared. The audio alert exposed an accessible OK
action. Loading a new clip retired the subtitle alert, and attaching a valid
audio track afterward succeeded without another alert. Playback stayed paused
and the tested process exited normally.

On isolated Linux X11 the same failure path used a test FileChooser portal.
The alert's accessible OK button exposed the track-specific description.
The pause shortcut stayed blocked while the alert owned focus, and Return
closed the audio alert. Replacing the file retired the subtitle alert.
A valid audio attachment on the next paused clip succeeded, and the player
exited normally.

The native null-output suite passed all 83 tests. The new native regression
rejects manual audio, subtitle and video attachments while checking that
track selection, the current clip and pause state stay unchanged.
Rejected automatic matches leave the player alert and status clear.
The widget regression covers deferring until another dialog closes, blocking
playback shortcuts, and dismissing by keyboard or the accessible OK action.
The Windows locked build and full source gate passed with 735 application
tests, 89 widget tests and the player and Settings pixel comparison. The
Linux locked application build and focused widget test passed. Intel and
Apple Silicon macOS source checks passed. Native macOS alert behavior and
matched visual comparison remain open.

### Equalizer settings and History persistence cleanup 2026-11-27

Equalizer settings store Manual, built-in preset and user profile selections
as distinct values. Save and Rename share name validation. The selected
profile controls both Rename and Remove. The old name-and-flag section
uses normal Settings recovery, which restores equalizer defaults and
retains other valid settings. Playback History skips the in-memory position
when reading or writing rows, and obtains current positions from mpv.

The Windows locked build, full source gate and 83 native null-output tests
passed. On a private Windows desktop, the player loaded a named Unicode
profile from the current format and applied its gains to the native filter.
The accessible 32 Hz fader selected Manual, changed the native gain and
persisted the edit on normal exit while preserving the saved profile.
The private-desktop probe could not activate the preset popup item by
injected keystrokes. Save, Rename, and Remove were covered by automated
tests. Linux application Clippy and 43 focused tests passed. Intel and
Apple Silicon macOS application source checks passed.

### Playlist shuffle and queue edits 2026-11-27

The pinned IINA player clears its Shuffle selection when it opens a new
playlist or edits the current queue. Riina now projects the confirmed native
result to the sidebar, Music Mode and Linux desktop controls. A failed edit
leaves Shuffle selected. Successful inserts and removals keep the relative
order that remains, and selecting another entry keeps Shuffle selected.

On a private Windows desktop the accessible Shuffle button applied and
restored a five-entry playlist. The native entry IDs returned to their original
order and the same file stayed paused. On isolated Linux Wayland, MPRIS accepted
repeated Shuffle requests, restored the original track IDs, cleared Shuffle on
insertion without restoring the old order, and kept Shuffle during navigation.
Each test player exited normally. The Windows locked build, full source gate
and all 84 native null-output tests passed. The Linux application build, Clippy
and 13 native playlist tests passed. Intel and Apple Silicon macOS application
source checks passed. Native macOS interaction remains open.

### Controller arrow speed and Play/Pause 2026-11-27

IINA v1.5.0 uses the Playback menu and main play button to return an
arrow-selected speed to 1×. Riina handles the rate and any resume from a
paused or ended clip as one media intent. The worker checks the source of
the current rate before adding a reset to Play/Pause.

On a private Windows desktop, the accessible right arrow resumed a paused
clip at 2×, and Playback > Pause returned it to 1×. The Quick Settings slider
set 1.19×, which survived the on-screen Play and Pause buttons. On isolated
Linux X11, a pointer click resumed at 2×, the on-screen Pause accessibility
action restored 1×, and releasing a long press restored 1× while playback
continued. Both tested players exited normally.

The Windows locked build, full source gate and 85 native null-output tests
passed. The native regression covers a direct speed edit queued before Pause
and a rejected speed request before Play. The Linux application build, Clippy
and 11 native video tests passed. Intel and Apple Silicon macOS application
source checks passed. Physical pressure input and native macOS interaction
remain open.

### Timeline seek type 2026-11-27

The main and Music Mode sliders honor the optional
`timeline_follows_seek_type` profile setting. They remain exact by default.
When enabled, Keyframe uses the native percentage seek, and Exact and Auto
request exact percentages. The Touch Bar requests exact percentages through
the same media-scoped queue.

The private Windows desktop check used a 12-second synthetic clip with one
keyframe at 0 seconds. Moving the paused slider to 6 seconds landed at
6 seconds by default and with the option enabled under Auto. With the option
enabled under Keyframe, the main and Music Mode sliders sought to 0 seconds
and kept playback paused. An isolated Linux X11 player passed the same Keyframe
check. All four test players exited normally.

The Windows locked build, full source gate and all 85 native null-output tests
passed. The Linux application build, Clippy and six native seek tests passed.
Intel and Apple Silicon macOS source checks passed. The Touch Bar still needs
native macOS testing.

### Subtitle border styles and Settings cleanup 2026-11-27

Text Subtitles offers the three IINA v1.5.0 border styles. The profile and
live edit use the same typed value. Outline and Shadow is the default.
Appearance saves the selected mode, while the live window owns its palette.
Settings search routes results through the live section layout.

The Windows and Linux native subtitle tests verified all three values with
the selected text track, colors, and pause state preserved. The Windows
transaction tests exercised the saved appearance and a rejected subtitle
edit. The profile test checked that a committed style reaches the other
player and Settings form using that profile.

The full Windows source gate passed with 737 application unit tests. The
standalone software-rendered comparison passed after updating the one Subtitles
baseline. Its 10 changed pixels were at the bottom of the scroll thumb for the
taller page.

The locked Windows build and all 85 native playback tests passed. In a
private Windows desktop session, choosing Opaque Box and Background Box in
Settings updated the decoder and saved both selections while the same clip
and subtitles stayed paused. Saving removed the obsolete `dark` field from
the test profile. The exact test player exited normally. The executable hash
was `9dcc475c49f2089b9758386574d4965426b054a3276ba6d1d5fde68e94ac7c2d`.
The focused Linux native subtitle suite passed all nine tests. Native macOS
interaction remains open.

### Manual open playback startup 2026-11-27

Manual file opens now use the same native readiness event as playlist
navigation. A libmpv `on_load` hook holds each test file before initialization
and confirms that the engine is paused. The test covers an open with appended
entries, explicit play and pause on a browser command, and a separate pause
issued while an audio file is loading. The resume state also rejects stale
command replies, entry IDs and media generations.
A separate regression opens a playlist with an unreadable first entry and
checks that its playable successor advances with the default policy. The same
test verifies the paused policy and end-of-queue failure cleanup.

The full Windows workspace gate, locked build and all 86 native playback
tests passed. On a private Windows desktop, a default open resumed and the
next playlist item advanced automatically. Pause When Open kept a separate
run paused. An explicit `--mpv-pause=no` overrode the saved Pause When Open
selection in a third run. All three test players exited normally.

The 21 focused Linux loading and playlist tests passed. The updated unreadable
entry regression also passed on Linux. The final Linux build reached active
video playback in an isolated X11 session and exited normally. Intel and Apple
Silicon macOS application source checks passed. Native macOS playback remains
open.

- Windows executable SHA-256 `7a75e6108eab8129c2a200ea4ebe08ceecfff9618360b9866575949e82124f0b`
- Linux X11 executable SHA-256 `3e467897e7a6c1fe052ce2a2ec95d27cb4d601e0b08a71485bd9e7d7877548ae`

### Typed stream addresses (2026-11-27)

The Windows workspace gate, locked build and all 86 native playback tests
passed. The three focused Linux native HTTP tests passed. The shared loopback
fixture received the encoded Unicode filename and literal punctuation with the
original query bytes, including a lowercase escape and a plus sign. Core tests
also covered international hostnames, credentials and IPv6 ports.

On a private Windows desktop, submitting a scheme-less address in Open URL
loaded a paused video. The server received the expected path and query, and
the exact test player exited normally. Native macOS verification remains open.

- Windows executable SHA-256 `7aea2cf95a658495f8d4dcc14f89478069014f867a8fb2dd37ca692be23cc306`

### Desktop media transfers (2026-11-27)

The Windows workspace gate, locked build and 86 native playback tests passed.
The private desktop smoke checked playback, fullscreen, minimize and restore,
and shutdown. The shared transfer regression checks preserved local path
spelling, escaped Unicode stream text, signed query bytes and rejection of
invalid addresses.

The Linux application source checks and nine focused transfer tests passed.
The URI list regression includes percent-encoded filenames with line breaks
and a stream between two local files. Apple Silicon and Intel macOS application
and test targets passed strict cross-Clippy. Native execution of the AppKit
pasteboard regression remains open.

On isolated X11, a GTK text drop on Welcome opened a paused stream with a
video frame. The loopback server received the encoded target and unchanged
query bytes. A native X11 URI-list drop inserted the encoded stream into
the playlist while the current video stayed paused. A separate GTK client
read both X11 clipboard formats for a mixed playlist selection. A Wayland GTK
client read the same two formats. Pasting inserted the mixed selection before
the selected stream and kept the current video paused. The exact test players
exited normally.

- Windows executable SHA-256 `1d0d5ec51a259d86207c99fd188ba928cb0404e8c3bfbf0dbe7e4e86b0f3795d`
- Linux executable SHA-256 `6965ce3fd7cc6dab756fae3e601548bbcc0e16e6e433711b12cde1adb9a8338c`

### Opening internet shortcuts (2026-11-27)

The Windows workspace gate, locked build and 86 native playback tests passed.
Shared tests covered UTF-8 and UTF-16 shortcuts, malformed targets, bounded
reads, resolved duplicate identity and playlist insertion by existing entry ID.
Plugin startup kept the reviewed file source. Strict Linux Clippy, the locked
Linux application build and nine focused selection tests passed. Intel and
Apple Silicon app and test targets passed strict cross-Clippy.

On a private Windows desktop, startup opened a UTF-16 internet shortcut, a
Shell link to it, and a raw Unicode URL in separate runs. The native file
picker and Open Recent opened the same shortcut in a fourth run. Opening it
again through Open in New Window reused the existing player. An isolated
X11 application also opened the UTF-16 shortcut from startup. All five runs
loaded paused video and exited normally. Both loopback servers received the
encoded filename with the original signed query bytes. Native macOS
interaction remains open.

- Windows executable SHA-256 `902ae97cb008f7cbaf30b7f093644264f0269ec7f07b47a8e01804e8e0ec0afe`
- Linux executable SHA-256 `bc8b955340320e3ee197d5ed872d92a791dbb9280d0a8803a7223241e560f717`

### Subtitle drop ownership (2026-11-27)

IINA v1.5.0's drop handler tries the playable selection first. It attaches
supported subtitles to the receiving player only when the selection has no
playable media. Riina now follows that order. Normal subtitle discovery can
still match files beside a video opened by a mixed drop.

For the 0.5.0 source release, the Windows workspace gate, locked build and
86 native playback tests passed with the pinned prebuilt engine. The drop
regression checks that a subtitle can be added with playback paused and that
a queued attachment for that generation cannot affect a replacement video.
The private Windows desktop smoke passed playback, fullscreen, minimize
and restore, and normal shutdown. Intel and Apple Silicon application and
test targets passed strict cross-Clippy. Native macOS desktop interaction
remains open.

The locked Linux application build, strict app Clippy and 25 focused tests
passed. On an isolated X11 desktop, a subtitle-only drop kept the paused
video and playlist, a mixed drop opened the new video without the unrelated
subtitle, and a delayed subtitle payload was ignored after the video changed.
The application closed normally.

- Windows executable SHA-256 `6b27aa054f294f84fce7ef4a41ce56c15d90f934b6873721e27839861c2f79d3`
- Linux executable SHA-256 `f2d998101e6a60b00a8ab4bf5c514fe2e8ad54f0e20bb691e0d7f15efdb33050`

Hosted macOS checks exposed Foundation's coercion of text descriptors into
file URLs. Finder document handling now accepts only file descriptor types.
The pasteboard test uses URL items for signed streams and a filename array
for local paths. The audio caption test selects the system default driver
explicitly so the saved device fixture also works on macOS.
The shared preferences serialization test checks macOS's Core Audio
default against the same byte-for-byte fixture used on Windows and Linux.

### 0.5.1 dependency update (2026-11-27)

The RustSec audit of the updated lockfile reports one vulnerability, down
from twenty. The remaining advisory, RUSTSEC-2021-0119, is on the `nix`
version selected by `battery` for FreeBSD and DragonFly BSD. Windows, macOS
and Linux application dependency graphs exclude that version of `nix`.
The application builds retain `windows-core` 0.62.2 to share the same COM
types as the `windows` and WebView bindings.

Slint 1.19.1 changes glyph rendering and some control edges in the Windows
software renderer. The updated player and Settings baselines preserve the
frame dimensions. Review compared prior and new renders and their pixel
differences. The preset rail measures fixed chevrons so scroll animations
can change direction without re-entering layout.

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

### Playlist subtitle picker (2026-11-30)

The pinned IINA opens a multiple-selection dialog in the selected playlist
item's folder and keeps the chosen subtitles with that item. Riina uses its
platform file picker for this action, with a subtitle-only filter and a check
that the original playlist entry and assignment session still exist when the
selection returns.

The Windows workspace tests, strict Clippy, formatting check and locked
application build passed. The playlist picker regressions verify its initial
folder and filter, whole-selection validation and stale entry rejection. The
external-track regression also passed. The Apple Silicon application and tests
passed strict workspace cross-Clippy. Native macOS interaction remains open.

On a private Windows desktop, the dialog was owned by the video frame and
disabled the frame and the separate controls window. The dialog opened in the
queued video's folder and listed the subtitle files. Canceling reenabled both
windows and kept the first video paused. Reopening and selecting two subtitles,
including a Unicode filename, attached them when the queued video loaded. The
player closed normally.

The locked Linux application build passed. On isolated X11, the FileChooser
portal received the player's X11 parent, the selected video's folder, the
subtitle filter and a multiple-selection request. Two selected subtitles,
including one with a Unicode filename, loaded when the queued video opened.
Wrong Subtitle cleared both selected rows' associations on replay, and the
player closed normally.

### Playback History availability on focus (2026-11-30)

IINA validates the selected History files when preparing playback actions.
Riina rechecks visible files in its existing background workers when History
regains focus. It retains each prior status until a worker observes a change.
Return and double-click ask the playback request to check the file directly.

The 33 focused Windows History tests, strict Windows workspace Clippy and
locked Windows and Linux application builds passed. On a private Windows
desktop, focus notifications refreshed saved progress in the same History
window after a file returned. A missing file left the current player alone.
Return opened a restored file through its decoded file URL while its row
still showed no progress. Both the History and player windows closed normally.

On isolated Linux X11, switching focus between the player and History updated
the existing History window when files disappeared and returned. The AT-SPI
tree exposed the saved progress only after the file returned. Return rechecked
the file and reused the same player while the row still showed it as missing.
The application exited normally. Native macOS interaction remains open.

### Playlist Unicode sort order (2026-11-30)

IINA compares the observed title or filename for filename sorts and the full
reference for path sorts. Riina follows Swift's canonical Unicode comparison
for both. [Swift 6.2 string comparison](https://github.com/swiftlang/swift/blob/swift-6.2-RELEASE/stdlib/public/core/StringComparison.swift)

Entries with equal comparison keys retain their prior order in either
direction. The playlist and the sorter share the same title and filename
fallback.

All 23 focused Windows core tests, 14 Windows native playlist tests and strict
Windows workspace Clippy passed. The new null-output regression also passed
against the existing Linux libmpv.
It checks descending filename order and ascending path order for composed and
decomposed spellings. The engine retained both original filenames, the current
entry ID, the playback generation and the paused state.

### Playlist keyboard focus after reorder (2026-11-30)

The player restores keyboard focus by playlist entry ID when an order change
rebuilds the rows. The new row consumes the request. A hidden playlist, an open
dialog or a removed entry prevents restoration.

The headless regression first reproduced a lost Return action after a reorder.
With the fix, Return activated the same entry after it moved in the sidebar and
Music Mode. The six playlist projection tests and 13 playlist widget tests
passed, including insertion, selection, scrolling and context-menu checks.

On a private Windows desktop, mpv moved a focused queued video above the
playing item. The accessible row order changed, and pressing Return played the
same focused video in the same player. It stayed paused and the process closed
normally. Strict Windows workspace Clippy passed. Native macOS interaction
remains open.

### Playlist edits submitted during a reorder (2026-11-30)

The null-output regression first reproduced a removal of the wrong item when a
160-entry descending sort and an ID-based removal were submitted back to back.
The worker now waits for the preceding native playlist commands to reply and
reads the resulting queue before resolving row positions. Commands submitted
behind that edit retain their order, and native wake notifications continue
to be serviced during confirmation.

The regression now verifies the complete sorted ID order, the intended removal
and the preserved active entry and playback generation. The existing insertion,
shuffle restoration and navigation checks passed in the same runs. The full
null-output suites passed on Windows (88 tests) and Linux (87 tests) using the
existing libmpv binaries. The Windows `cargo xtask check` workspace gate passed
with strict Clippy and the headless visual comparison. Live playlist interaction
and native macOS verification remain open for this change.

### Linked media in folder discovery (2026-11-30)

The folder-selection regression reproduced a folder containing linked videos
being rejected as empty. Folder opens and playlist additions now use the visible
names of media links without traversing linked directories. This follows the
pinned IINA folder workflow and its Foundation enumeration rules.
[Foundation directory enumeration](https://developer.apple.com/documentation/foundation/filemanager/enumerator%28atpath%3A%29)

Automatic sibling discovery also keeps separate filenames for links to the same
media. It uses those names to place siblings before and after the playing item.
The full Windows workspace gate passed. Creating Windows symbolic-link fixtures
required a permission unavailable in the test session.

On Linux, 729 application and 280 core tests passed, including both link
regressions. The full application built and opened in an isolated X11 session
with the existing libmpv. Opening the folder queued three links in filename
order, with Episode 2 active. Opening Episode 10 directly added the other two
around it while keeping it active. Playback advanced in both visible windows
and each player exited normally. The linked directory contributed no entries.
The Apple Silicon cross-check passed for all application targets. Native macOS
playback remains unverified for this change.

### Playlist row menus during queue updates (2026-11-30)

An open playlist menu now compares selected entry IDs and paths in playlist
order. Edits to other entries no longer invalidate row actions. Clear and Paste
still require the captured queue. Plugin items use numeric row positions, so
the menu drops their contributions if the captured queue has changed and
rejects activation of stale plugin items.

The Windows workspace gate passed. The new headless regression exercised
Sidebar and Music Mode dispatch after a reorder and insertion, then rejected
queue-dependent actions and an altered selection order.

In a private X11 session, the accessible row order changed under an open native
menu. Remove targeted the original item, and the active clip stayed paused.
In the private Windows test, mpv applied the reorder under the open Win32 menu.
The accessible row update was not observable while the native menu tracked
input. The Remove action still removed only the original item while the active
clip stayed paused. Both runs closed the exact test process. Live Music Mode and
native macOS coverage remain open for this change.

### Reopening saved folders from Playback History (2026-11-30)

Playback History now distinguishes files, folders and unavailable local sources.
A folder row can show saved progress and open through normal media discovery.
The grouped Windows workspace gate passed, including tests for decoded folder
references, progress, missing sources and background rechecks.

In a private Windows session, a seeded folder row showed its saved progress.
Return skipped a missing folder and opened Episode 2 followed by Episode 10
from the existing folder in the original paused player. On X11, Play in New
Window opened the two clips together in one additional player. A clip outside
the folder stayed out of the playlist. Both sessions reused the existing libmpv
and closed their exact test processes. Native macOS behavior remains open.

### Wheel input across the video preset rails (2026-11-30)

Aspect Ratio and Crop handle vertical wheel input across their full scrollable
area. The headless regression pans while the pointer is over Custom Aspect and
then reverses with horizontal input. It checks the rail's position, the pane
height and that no aspect change was submitted. The Windows workspace gate
passed with 90 widget scenarios.

Private Windows and Linux X11 runs scrolled over the custom aspect field and
reversed direction. The rail moved horizontally and the pane, paused state and
native aspect value stayed fixed. On X11, one observed preset moved 70 logical
pixels and returned. Both players closed normally and reused the existing
libmpv. Native macOS wheel delivery remains open for this change.

### Rapid Quick Settings delay steps (2026-11-30)

Audio and both subtitle delay sliders accumulate keyboard and accessibility
steps while earlier playback updates arrive. The headless regression covers
intermediate observations, a direction reversal, an external change and the
end of a burst for all three sliders. The Windows workspace gate passed with
91 widget scenarios, and strict Clippy passed for the final source.

In private Windows and Linux X11 sessions, four Right presses followed by one
Left reached 0.15 s for audio and 0.30 s for each subtitle lane. The secondary
adjustment preserved the primary delay, and the fixture stayed paused. Both
players reused the existing libmpv and closed normally. Native macOS remains
open.

### Command-line decoder and subtitle overrides (2026-11-30)

Riina supplies saved decoder and subtitle settings when creating the engine.
Advanced profile options follow the defaults, followed by explicit command-line
options. The player displays the observed subtitle size without saving it as
a preference. A size chosen in Quick Settings remains a deliberate edit.
The Windows workspace gate passed, including the startup option order, the
observed-size and explicit-edit regressions, and the headless pixel comparison.
The separate Windows run passed all 88 native playback tests.

Private Windows and Linux X11 sessions opened the same paused video three
times. The advanced font size of 54 applied over the saved size of 48. The
second launch reported the requested size of 66, font `serif`, position of 78
and hardware decoding set to `no`. The third returned to the advanced and
profile settings. Each launch left the saved default and advanced font size
intact. All six players closed normally and reused the existing libmpv builds.
Native macOS remains open.

### Command-line launches with missing inputs (2026-11-30)

The Windows workspace gate passed with 750 app tests and 91 widget scenarios.
Startup tests check missing paths, malformed and valid URLs, the single-error
fallback and Picture in Picture assignment to the final remaining player.

Private Windows and native Wayland sessions launched two valid videos with
missing paths before and after them. Grouped playback retained both videos in
order and honored the pause, volume and speed requests. With separate players,
the first stayed in its video window and the second entered Music Mode. A
separate Picture in Picture launch opened the preview for the second video
and kept both original windows after the preview closed. Closing the first
player left the second open in the same process. Each run shut down normally
and reused the existing libmpv build. Native macOS remains open.

### Playlist container metadata (2026-11-30)

The visible playlist's local probe now returns title and artist alongside
duration for supported audio and video containers. It reuses the existing
paused, local-only libmpv client. Closing the playlist withdraws demand, and
the current player's observed duration remains authoritative. Music Mode
displays tags by default. The main playlist uses filenames unless General
Settings enables metadata there.

The Windows workspace gate and all 88 native playback tests passed. The
native probe test added title and artist to independent AVI and WAV copies,
read both tags and durations, and checked an untagged file, cancellation and
a missing file. The full Linux application build passed.

Private Windows and Linux X11 sessions opened a paused video with an unplayed
tagged AVI next in the queue. The main playlist kept its filename. Music Mode
showed the second video's title and artist while the first stayed paused.
Both sessions reused existing engines and closed normally. Native macOS and
matched playlist pixels remain open.

### Native video adapter preference (2026-11-30)

Video Settings exposes **Force dedicated GPU** for native Windows playback.
It saves an off-by-default profile preference. When the renderer starts with
the setting enabled, it uses DXGI's performance order and requests a hardware
adapter by name. Explicit adapter and software rendering options take
priority. Settings changes apply at renderer creation.

The Windows workspace gate and all 88 native playback tests passed. A private
Windows test changed the setting through the Video page and confirmed that
the current paused video kept its original renderer. After restart, libmpv
reported the explicit adapter name and D3D11 opened the GeForce RTX 4070 Ti.
An explicit empty adapter option restored default selection. All three test
processes closed normally using the existing engine. This machine exposed
one hardware adapter, so switching between two physical adapters remains
unverified. The Linux application build and a live X11 test passed. The
shared OpenGL Video page kept the setting hidden with the profile flag set,
and the same paused video stayed active. The test player closed normally.
Intel macOS remains open.

### Inspector watched property readouts (2026-11-30)

The Windows workspace gate passed, including the player and Settings pixel
tests and a regression test that keeps the watch model and current row
selection when another value updates. The full Linux application build passed.

In a private Windows session, the Inspector exposed the `pause` value through
UI Automation. After the value was selected with Ctrl+A, it stayed selected
when a seek changed `time-pos` in the next row. In a private Linux X11 session,
Ctrl+C copied `yes` after the same sibling update. End selected the last watch
from the list, and Remove persisted just the first watch. Both sessions played
the isolated AVI with existing libmpv builds and closed normally. Native macOS
and matched Inspector pixels remain open.

### Inspector table and window layout (2026-11-30)

The Windows workspace gate passed. The headless Inspector test covered
pointer, keyboard and accessibility resizing, a taller watch viewport,
narrow-window clamping and profile reload. The existing Playback History
divider test passed with the shared control. The shared frame test covered
negative display coordinates and recovery when a display is unavailable.

In a private Windows session at 300% scale, enlarging Inspector increased the
watch viewport from 408 to 812 physical pixels. Windows UI Automation changed
the Name column to 350 logical pixels. Narrowing the window clamped the
displayed width and widening it recovered the requested width. A second run
restored the same column, window size and screen position. The fixture stayed
paused and both processes closed normally with the existing libmpv DLL.

The full Linux application build and the private X11 test passed. The watch
viewport grew from 138 to 302 pixels. Pointer resizing set the Name column
to 350 pixels and the requested width survived a narrow window. Closing the
last player with Inspector still open saved its layout. Relaunch restored the
700 × 645 frame at its saved position and the same column width. Both players
closed normally using the existing engine. Strict Apple Silicon application
and test-target cross-Clippy passed. Native Wayland and macOS layout tests
and matched Inspector pixels remain open.

### Wrapped Log Viewer records (2026-11-30)

The Windows workspace gate, full Linux application build and strict Apple
Silicon application and test-target cross-Clippy passed. The headless Log
Viewer tests covered reflow at two widths, the Subsystem divider limits,
Home and End, and keeping the newest row at the bottom on append. Selection
and copied record text stayed intact when new records extended the model.

In a private Windows session at 300% scale, a long record occupied 345
physical pixels compared with 66 for a short record. Widening the window
reduced that row to 264 pixels. UI Automation resized the Subsystem column
and Follow Latest brought a new record into view above the footer.

In a private Linux X11 session, the same message reflowed from 113 to 78
pixels as the viewer widened. The Subsystem divider responded to the
keyboard. End revealed the last record and a following append, and Home
returned to older records. Copy transferred the entire selected wrapped
record to the private desktop clipboard. Both processes kept the fixture
paused, reused their existing libmpv engines and closed normally.
Native macOS and Wayland layout, Log Viewer frame persistence and matched
IINA pixels remain open.

### Log Viewer frame persistence (2026-11-30)

The Windows workspace gate, Linux application build and strict Apple Silicon
application and test-target cross-Clippy passed. The regression test replaced
invalid saved dimensions and retained the last normal frame when there was
no new normal frame to record. The viewer lifecycle test verified that an
active export still prevents an ordinary window close.

On a private Windows desktop at 300% scale, closing a maximized Log Viewer
saved the preceding normal client size and screen position. Relaunch
restored that frame. The next process moved and resized the viewer, then
quit the application with the viewer open. A third process restored those
updated bounds. All three processes closed normally.

In a private Linux X11 session, closing the last player while Log Viewer was
open saved its 1030 × 520 client at the new position. Relaunch restored it.
Inspector and Playback History also restored their separate saved frames
through the shared placement code.

In two private native Wayland sessions with Xwayland disabled, the Log
Viewer saved and restored its 1030 × 515 client size. The saved frame has
no screen coordinates, so the compositor owns placement. The fixture
stayed paused and the tests closed normally using the existing engines.
Native macOS frame behavior and matched IINA pixels remain open.

### Player hover help (2026-11-30)

The Windows workspace gate and strict Apple Silicon application and
test-target cross-Clippy passed. The widget regression verifies delayed
appearance, wrapping a filename with a long unbroken segment, a background
that fits the label and its padding, pointer selection after hover and
dismissal when the pointer leaves the row. The Windows null-output suite
passed all 88 native engine checks with the existing pinned DLL.

On a private Windows desktop, the playlist entry still accepted pointer
selection after the hover delay, the loaded catalog fixture stayed paused,
and the test process closed normally.

The full Linux application built and ran in two private X11 sessions with the
same paused catalog fixture. Captures show the entire wrapped filename and
its background with the sidebar on either side, including placement against
the right window edge. Moving away dismissed the hint. The chapter title and
Playlist and Chapters button showed their hints. Double-clicking the chapter
resumed playback in it and clicking the toolbar button reopened the sidebar
with playback paused again. Both sessions used the existing engine and closed
normally. Native macOS and Wayland hover appearance and matched IINA pixels
remain open.

### Log Viewer export (2026-11-30)

The Windows workspace gate, full Linux application build and strict Apple
Silicon application and test-target cross-Clippy passed. The widget checks
verified the localized filter summary and confirmed that an appended record
is read before export, even before the viewer's next periodic refresh.

In a private X11 session, the Save All button and Save Filtered menu command
opened their respective portal requests. Each request was held open while a
new record was appended, then confirmed. Both exports included their late
record. The filtered file held exactly the two matching records. Cancellation
left the previous export intact. Choosing the active engine log showed an
error and preserved that log byte for byte. The fixture remained paused and
the player shut down normally using the existing engine.

On a private Windows desktop, both commands opened their respective native
save dialogs and cancellation re-enabled Save. The fixture remained paused
and the application shut down normally. Windows file creation remains open
because the private-desktop automation timed out while entering a destination.
Native macOS and Wayland save checks and matched IINA pixels remain open.

### Large Playback History outline (2026-11-30)

The Windows workspace gate and strict Apple Silicon application and
test-target cross-Clippy passed. With 2,048 model entries and a 720 × 400
client, the headless outline retained fewer than 40 entry controls at either
end. End selected and revealed the oldest entry. Its shortened title expanded
on hover and the original row still accepted the pointer. Home returned to
the newest entry. The selection regression also preserved range selection
after rows moved and kept row identity on a progress update.

On a private Windows desktop, a missing archive entry showed no saved
progress and Return left the current player in place. After restoring the
file, focus refresh recovered its progress in the same History window.
Return also opened a restored entry in the existing player before the next
availability refresh. The test used the existing engine and closed normally.

The Linux application built. In a private X11 session, focus refresh restored
the missing file's progress in the existing History window. Return reopened a
restored file in the same player before the next refresh. The test used the
existing engine and closed normally. Large-archive desktop captures, native
macOS and Wayland checks and matched IINA pixels remain open.

### Quick Settings slider steps (2026-11-30)

The Windows workspace gate, full Linux application build and Apple Silicon
application and test-target cross-Clippy passed. The headless cases covered a
rounded speed reply after reversing direction, subtitle scale changes from a
reset and from an external update, and all five independent video equalizer
bands. The cases exercised keyboard and accessibility steps before the engine
replied. The Windows null-output suite passed all 88 checks with the pinned DLL.

On a private Windows desktop, each slider reset took keyboard focus. Four Right
presses and one Left reached 1.68× playback speed, 1.15× subtitle scale and +3 on
each equalizer band starting from −12. Audio delay reached 0.15 s, and each
subtitle delay reached 0.30 s without changing the other lane. The fixture
remained paused and the test player closed normally using the existing engine.

In a private Linux X11 session, the same keyboard sequence after each reset
produced the same speed, scale and five equalizer values. The original clip
stayed paused and the player closed normally with its existing engine.
Native macOS and Wayland behavior and matched IINA pixels remain open.

### Regional playback-speed entry (2026-11-30)

The Windows workspace gate, Linux application build and strict Apple Silicon
application and test-target cross-Clippy passed. Tests covered decimal commas,
Indian grouping, Arabic-Indic digits and a six-place half-down tie at the
command boundary. The slider regression covers exact doublings, upward rounding
between them and a low-rate reply arriving after a reversal. The Windows
null-output suite passed all 88 checks with the existing pinned DLL.

On a private Windows desktop, resetting speed and pressing Right four times
and Left once reached 1.69× with the video still paused. Submitting 1.2345675
through the custom field showed 1.234567 and set the same engine rate. Malformed
input left that rate in place. Clearing and submitting restored 1×. The same
session checked the other Quick Settings sliders and closed normally.

On a private Linux X11 display, the application used German numeric formatting
with its English interface. The first slider label showed `0,25x`. Submitting
`1,2345675` set the engine to 1.234567 and showed `1,234567` in the editor and
on-screen feedback. Multiple decimal separators left the rate in place, and
blank submission restored 1×. The slider sequence reached 1.69×, the clip
stayed paused, and the player closed normally using its existing engine.
Native Wayland and macOS input and matched IINA pixels remain open.

### Playlist move planning (2026-11-30)

An optimized Rust 1.99.0 comparison on Windows 11 x64 with a Core i5-13400F
measured the median of seven runs over 30,000 synthetic rows. Planning a move
of 15,000 alternating rows into a middle gap went from 146.369 ms to 0.578 ms.
Planning an ascending sort of reversed IDs, including construction of the
native commands, went from 253.215 ms to 6.352 ms. The planners emitted
identical command sequences in 20,415 exhaustive small selection cases and
the large cases. The measurements cover planning only.

The Windows workspace gate passed. The Linux core passed 21 playlist-related
checks, including sorting 4,096 reversed filenames and dropping selections
between rows. All 15 focused Windows native playlist checks passed with the
existing pinned DLL. They covered live sorting, selection moves, and removal
after a queued sort. The pinned libmpv client shares its 1,000 event slots with
reserved command replies. Large batches still need bounded native submission
and a long-playlist playback check.

### Bounded native playlist edits (2026-11-30)

The Windows workspace gate and all 88 Windows native checks passed. The Linux
native playlist group passed all 15 checks. Both used the existing libmpv
engines with null output.

The long-playlist test submitted 1,105 entries and waited for one confirmation
with the full count. A descending sort ran while a removal waited for the
resulting order. The removal targeted the requested native ID. The first file
remained the active item and stayed paused through both edits. After playback
resumed, the plugin sort acknowledged the completed batch. A native property
read returned the full reordered playlist, and the clock advanced in the same
media generation. Large-list desktop rendering and native macOS checks remain
open.

### Large playlist views (2026-11-30)

The Windows workspace gate and the existing software player and Settings
pixel baselines passed. With 2,048 entries, both the sidebar and Music Mode
kept fewer than 40 row controls and navigated to the first and last items.
After a reorder moved the focused entry across the list, Return activated
that same entry. Drag checks scrolled past the original row and released at
the visible insertion position in both views. The external drop cases kept
their insertion markers aligned with the visible rows.

The full Linux application built and opened a 2,048-entry playlist in a
private X11 session. End revealed the final entry in the sidebar and in Music
Mode. Home returned to the first entry in both views. The original fixture
stayed paused, and the player closed normally using its existing libmpv engine.

The Windows desktop check repeated the same 2,048-entry workflow at 300%
display scaling. End revealed the last entry in both views, and Home returned
to the first. The original clip stayed paused, and the test player closed
normally.

At 2× scale, an isolated native Wayland session repeated keyboard navigation
with the locked `576fa13c` build and a 2,048-entry playlist. End revealed the
last entry with five accessible rows in the sidebar and seven in Music Mode.
Home returned to the first row in both views. The lead clip stayed paused, the
native playlist retained all 2,048 entries, and the process exited normally.
Native macOS playlist behavior remains open.

- Linux application SHA-256 `d3263494d4460a03872b1685164426e1093a790c938f8679641d3368026d7e15`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Playback-speed wheel steps (2026-11-30)

The Windows workspace gate and all 89 tests in the native suite passed using
the existing libmpv. The native speed regression queued bursts alongside
ordinary speed commands and verified that an acknowledged client request
returns after its native write.

On a private Windows desktop, four wheel notches raised the rate from 1.237×
to 1.339×. Reversing direction after hitting the upper limit reached 3.920×.
The lower-limit burst reached 0.052× after reversing. One negative notch
brought a custom rate of 8× to 4×. The original video stayed paused and the
player closed normally. Linux wheel delivery and physical macOS trackpad
interaction remain unverified for this change.

### Touchpad seek lifecycle (2026-11-30)

The Windows workspace gate passed. Input tests covered a zero-motion start,
axis selection and retention, a final event carrying movement, cancellation,
pointer exit, focus restoration and a file replacement during the gesture.
The six native seek tests passed with the existing libmpv. The Apple Silicon
application and test targets passed strict cross-Clippy.

The full Linux application built and played the original video fixture in an
isolated Wayland session with the existing libmpv. Finger-source scroll input
paused playback and advanced the position from 0.917 to 2.958 seconds. The
axis stop resumed playback, pointer exit released a subsequent temporary
pause, and seeking while paused preserved that pause. Late motion and the
axis stop left a replacement clip paused at its original position. The player
closed normally.

The Windows desktop wheel regression verified that the shared input changes
preserved the rate limits and reversal behavior. Physical macOS trackpad
interaction and audio-only gesture parity remain open.

### Main player and Music Mode scroll surfaces (2026-11-30)

The Windows workspace gate and the existing player and Settings pixel
baselines passed. Widget tests exercised the title row, controller background,
enabled and disabled timeline scrolling, and the compact volume panel after
a zero-motion start.

On a private Windows desktop, a wheel notch over Play left the paused video
at 0.500 seconds and 1×. A notch over the timeline moved it to 4.500 seconds
at the same rate and pause state. The playback-speed wheel regression passed
on the same exact application with the existing engine, and the player
closed normally.

The full Linux application played an audio-only WAV in an isolated Wayland
session. Finger scrolling on the main canvas paused, sought forward and
resumed on release. In Music Mode, vertical scrolling on the timeline
sought and resumed without changing volume. Scrolling over the transport
changed neither setting. Scrolling the artwork adjusted volume without
moving the paused playhead. The player closed normally using the existing
engine.

Strict cross-Clippy passed for Apple Silicon application and test targets.
Physical macOS input and other audio and display configurations still need
runtime verification.

### Interactive Crop and Delogo (2026-11-30)

The Windows workspace gate passed, including the software-rendered player
and Settings baselines. Headless checks verified the full editor viewport,
wheel isolation during setup and editing, and the empty Delogo Return
behavior. A command-queue test verified that a touchpad seek transfers its
temporary pause to Crop for the same media and that Delogo preserves a
preexisting pause. All 89 native tests passed with the existing libmpv.

On the Windows private desktop at 300% scaling, the native video viewport
reported a 20-point top inset with docked controls hidden. Wheel input left
the paused clip's volume and position unchanged. The 4:3 preset produced a
240 × 180 native crop at source position (40, 0) and restored the original
docked margins. Delogo paused the same playing clip, ignored Return on the
empty selection, and resumed on Escape with an advancing clock. The test
process exited normally. The private desktop rejected full-screen capture,
so this comparison uses viewport measurements and native playback state.

The locked Linux application built and Apple Silicon application and test
targets passed strict cross-Clippy. Linux and macOS editor interaction and
matched IINA screenshots still need verification.

### Playhead dragging (2026-11-30)

The Windows workspace gate, software-rendered player and Settings baselines,
and all 89 native tests passed with the existing libmpv. Widget tests verified
that both player layouts hide the hover preview during a playhead drag and
route A–B marker movement separately. Command-queue checks covered a
touchpad-to-pointer pause handoff, focus loss, and stale motion and release
before and after the replacement file's native generation arrived.

On a Windows private desktop at 300% scaling, dragging the playhead in the
main player and Music Mode paused the same five-second video and held the
selected position while the button was down. Releasing
resumed playback when it had been running and preserved an existing pause.
Volume and media identity stayed intact, and the player closed normally.

The locked Linux application built and exercised both timelines in an isolated
X11 session with the existing engine. The main player held at 3.458 seconds
during the drag and resumed on release. Music Mode held at 3.696 seconds and
preserved its existing pause after release. The player closed normally.

Strict cross-Clippy passed for the Apple Silicon application and test targets.
Native macOS and Wayland pointer interaction remain unverified for this change.

### A–B marker dragging (2026-11-30)

The Windows workspace gate, software-rendered baselines, and all 89 native
tests passed with the existing libmpv. Widget checks covered targeting the
playhead when all three knobs overlap, selecting B when the endpoints
overlap, retaining A or B through subsequent overlaps, and canceling a
drag when the selected marker is cleared. They also verified the accessible
slider role and value action for a loop endpoint.

On the Windows private desktop at 300% scaling, both timelines exposed
separately named A and B sliders. Starting with both endpoints at 3.6
seconds, the drag moved B through the 1.0-second playhead to 0.45 seconds
while A and the paused playhead held their positions. Both layouts selected
the playhead when all three knobs coincided. The native clock continued to
advance during an A drag in Music Mode. The test player closed normally.

The locked Linux application repeated the overlapping-endpoint and
playhead-crossing drag on both timelines in an isolated X11 session. It
preserved the paused playhead and closed normally. Apple Silicon application
and test targets passed strict cross-Clippy. Native macOS and Wayland marker
interaction and the appearance of the help labels remain unverified.

### Timeline preview placement (2026-11-30)

The Windows workspace checks, software-rendered baselines, and all 89
native tests passed with the existing libmpv.
Widget checks kept the time and chapter caption above a floating timeline
while the thumbnail moved below, kept both pieces below the top controller,
and checked the edge clamp, time-only preview and compact Music Mode scaling.
A separate pixel check verified that both control layouts paint preview
pixels outside their clipped strips.

An isolated Linux X11 session with the existing libmpv captured the caption
above the floating timeline and the thumbnail below it. The Music Mode capture
showed the thumbnail over the artwork. The original media and paused playhead
position were preserved, and the player closed normally.

The Windows private-desktop probe did not observe the hover caption.
Windows desktop hover remains unverified. Apple Silicon application and test
targets passed strict cross-Clippy.

### Preferred language suggestions (2026-11-30)

The completion catalog matches the 689 codes, primary names and alternate names
in the pinned IINA v1.5.0 language dictionary. It uses independently sourced
ISO 639 data and records the retained historical names alongside the catalog.
Exact AppKit collation, completion timing and matched appearance remain open.

The Windows workspace checks passed, including the existing software-rendered
pixel baselines. The shared Settings widget test used real input to accept an
Audio suggestion with the keyboard and a Subtitle suggestion with the mouse.
It also verified duplicate-code exclusion, Escape followed by direct entry,
independent preference updates, list placement above a field near the bottom,
and scrolling to the last suggestion. All 89 native tests passed with the
existing libmpv.

An isolated Linux X11 session showed both suggestion lists in a 600 × 620
Settings window. Keyboard selection saved `eng,deu,jpn` in Audio, then mouse
selection saved `eng,cat` in Subtitles without changing Audio. The separate
profile file confirmed both edits and the player closed normally. Apple
Silicon application and test targets passed strict cross-Clippy.

### Command-line shuffle for saved playlists (2026-11-30)

The Windows workspace gate and all 90 native checks passed with the existing
libmpv. A native regression opened an M3U8 with relative Unicode filenames and
a repeated entry. It started paused at the first shuffled entry with mpv's
persistent shuffle option off. Turning Shuffle off restored the manifest order
while retaining the current entry and media generation. Reopening the same
file normally played its first entry in manifest order.

An isolated Linux X11 run launched the full application with `--mpv-shuffle`
and a four-entry M3U8. The first shuffled entry painted a paused video frame.
Playing through the last entry returned to the first in the same shuffled
order. The application's shuffle shortcut restored manifest order with the
same entry active, and the process closed normally. Apple Silicon application
and test targets passed strict cross-Clippy. Native macOS interaction and
recursive playlist cases remain open.

### Playlist export to a different folder (2026-11-30)

The Windows workspace checks and all 91 native tests passed with the existing
libmpv. The round-trip test opened relative media arguments, wrote the observed
queue to another directory, and reopened it. Both copies of the local file
kept distinct queue entries, and the stream URL retained its escaped query.
The writer test confirmed that invalid input leaves a previous export intact.

In an isolated Linux X11 session, libmpv reported two relative filenames.
The application's Save Current Playlist shortcut opened a test FileChooser
portal. Cancellation kept the prior file, and confirming wrote the list in a
different directory. Open File reopened the list in the same player. A name
beginning with `#` and a name ending in a space resolved to the original files
in order. The second item painted a paused video frame and Riina closed normally.

Apple Silicon application and test targets passed strict cross-Clippy. The
native Windows and macOS save dialog round trips remain unverified for this change.

### Reopening media originally opened with a relative path (2026-11-30)

The Windows workspace checks and all 91 native tests passed with the existing
libmpv. A regression checks that relative and absolute references record one
History row, and that both forms and the encoded file URL read the same saved
position. The recent-document and Welcome persistence tests check for absolute
paths. Apple Silicon application and test targets passed strict cross-Clippy.

In an isolated Linux X11 profile, Riina opened `#Café episode.mkv` as a relative
argument, paused at 2.5 seconds and saved its position on ordinary quit.
The history archive stored the escaped absolute file URL and the key of the
actual mpv watch-later file. Open Recent and Welcome both stored the absolute
native path. A second process started in another folder, displayed the original
filename and saved time in Playback History and reopened it paused at 2.5 seconds.
Both processes exited normally. Interactive Windows and macOS reopening were
unverified for this change.

### Playback History outline menu (2026-11-30)

The pinned IINA controller attaches its context menu to the outline and
includes the media row under the pointer with the existing selection.
Group headers and blank space contribute no media row.

The Windows workspace checks and all 91 native tests passed with the
existing libmpv. The headless widget test opened the menu on a media row,
a group header and blank space. It checked that Remove is disabled without
a selection, that left-click still toggles a group, and that the keyboard
menu uses the current selection. Apple Silicon application and test targets
passed strict cross-Clippy.

On an isolated Windows desktop, the native menu opened on blank outline
space with Remove disabled. Right-clicking a group header with one media row
selected enabled Play and Remove. Choosing Play opened the selected file
paused in the same player. Both the History window and player closed normally.

An isolated Linux X11 session selected two History rows. Opening the group
header menu and choosing Remove asked about two items. Opening the menu on a
third media row asked about three. Cancelling both prompts preserved the
archive. Choosing Play from blank outline space loaded the original two
selected clips in outline order. The player closed normally.

The native macOS menu interaction remains unverified.

### Quick Settings shortcuts while editing a number (2026-11-30)

The Windows workspace checks and all 91 native tests passed with the
existing libmpv. The widget regression held a speed draft while F10 reached
the player on release and Ctrl+Alt+8 invoked a configured shortcut.
Ctrl+A still selected the draft, a synthetic AltGr event inserted text,
and Escape restored the observed value. The check runs in the existing
widget suite. Apple Silicon application and test targets passed strict
cross-Clippy.

On an isolated Windows desktop, F10 opened the native menu from the speed
field. Dismissing the menu kept the 2.25 draft while playback remained
paused at 1×. Escape in the field restored the observed value. The player
closed normally.

An isolated Linux X11 run used Ctrl+Alt+8 from a custom key profile to
change mpv volume to 47 while focus stayed in the speed field. The
uncommitted 2.25 draft and the paused clip stayed in place. Escape
restored the observed value, and the process closed normally. Native
macOS input and physical AltGr keyboard layouts remain unverified.

### Decoder choice before adding a video filter (2026-11-30)

The pinned IINA workflow offers software decoding, Auto (Copy) and
cancellation when the current hardware decoding option is Auto. Riina
uses the observed option and retains the requesting player and media
while its decoder warning is open.

The Windows workspace checks and all 91 native tests passed with the
existing libmpv. Application tests cover decoder choices, related
players on the same profile, a different profile, cancellation, filter
removal and an obsolete media generation. Apple Silicon application and
test targets passed strict cross-Clippy.

An isolated Windows desktop opened the warning from the native Mirror
menu. Cancellation preserved Auto and the empty filter chain. Auto
(Copy) changed the observed decoder option, persisted it and applied
Mirror while the same clip stayed paused. Removing Mirror opened no
warning. The player closed normally.

An isolated Linux X11 run opened the warning using Mirror. Escape left
both the decoder and filter chain unchanged. The keyboard selected Auto
(Copy), and mpv applied Mirror. Removing Mirror skipped the warning.
Replacing the media while a warning was open made its answer obsolete.
A fresh warning then selected software decoding, saved that choice and
applied Mirror to the replacement. The player closed normally.

The desktop checks used the decoder option and the resulting filter
chain. Physical hardware decoding and native macOS interaction remain
unverified.

### Opening local file URLs from the command line (2026-11-30)

The pinned IINA command line accepts URL arguments alongside local filenames
and then passes their decoded local paths to its file or folder opening
workflow. Riina now uses the same file URL decoder for explicit opens and
playlist clipboard input.

The Windows workspace checks and all 91 native tests passed with the existing
libmpv. The application regressions cover grouped and separate launch
requests, folder expansion, duplicate path identity, and subtitle and LUT
references. The decoder cases retain encoded filename characters, preserve
path components and reject malformed percent escapes. Apple Silicon
application and test targets passed strict cross-Clippy.

Isolated Windows and Linux X11 sessions launched with a folder URL using
`localhost`, a native media path, a duplicate file URL and a malformed URL.
The folder name contained Unicode, a hash and a literal percent escape.
Each player loaded Episode 2, Episode 10 and Third in that order, starting
paused. A separate Linux launch opened an M3U8 through a `file:/` URL and
played its two entries in playlist order. All test players closed normally.
Native macOS playback remains unverified for this batch.

### Music Mode metadata scrolling and focus (2026-11-30)

Pinned IINA starts a pass for overflowing metadata when titles update, the
compact window becomes main or the transport fades away. A pass returns to
the beginning and stays there until requested again. Riina now preserves an
in-progress pass behind transport and routes activation through the normal
player focus callback, including the framed Windows owner.

The Windows workspace and standalone software-rendered UI suites passed.
The time-controlled Music Mode test checks the opening pause, scrolling,
transport reveal, completion, a second pass on activation and stationary
text with reduced motion. The established player and Settings baselines
also passed. All 91 native null-output tests passed with the existing
Windows libmpv.

The locked Linux x64 debug application built and ran in an isolated X11
session with libmpv 2.5.0. The 300-point compact window began a pass for a
long audio title, returned to stationary text, stayed still after focus
moved to another window and scrolled again after focus returned. The
same audio remained paused throughout and the player closed normally.
Apple Silicon application and test targets passed strict cross-Clippy.
Interactive Windows and macOS focus checks and matched IINA pixels
remain unverified for this change.

### Empty file and desktop selections (2026-11-30)

Pinned IINA alerts when an accepted selection produces zero playable files.
Riina now uses the application error queue for this case and keeps a receiving
Welcome window visible through desktop discovery. The selection tests check
both window policies and cover a subtitle-only group and a mixed group.

The Windows workspace and standalone UI gates passed. All 91 native tests
passed with the existing libmpv. On a private Windows desktop, File's normal
open action produced **Nothing to open.** for a subtitle-only selection.
It kept the original clip paused. After dismissal, selecting a subtitle
and an AVI opened the AVI under both the current and new-window policies.
Both tested processes closed normally.

The Linux x64 application built and ran with existing libmpv runtimes on
X11 and native Wayland with XWayland disabled. A cold selection containing
only an empty directory and a subtitle stayed alive until the alert closed.
In a second cold launch, GIO sent playable media while the alert was visible
and the original process opened it. Warm selections retained Welcome and
then retained paused playback under both open-window policies. The next
mixed group opened the playable clips. Each test process closed normally.

Apple Silicon application and test targets passed strict cross-Clippy.
Native Finder and AppKit alert interaction remain unverified.

### Welcome-owned file picker (2026-11-30)

Pinned IINA leaves Welcome visible while its Open panel is active and
only changes to a playback window once a selection opens. Riina now
passes Welcome itself to the native picker and defers showing the player
until discovery has playable media.

On a private Windows desktop, the picker had the original Welcome HWND
as its modal owner. A close request during the picker left Welcome alive.
Cancel restored access to the same window, and a subtitle-only selection
showed **Nothing to open.** above it. A later mixed selection opened two
clips in natural order with the first paused. Both current-window and
new-window policies passed, and both processes exited normally.

The locked Linux x64 application passed the same sequence on isolated X11
and native Wayland with XWayland disabled. A test FileChooser portal
received the visible Welcome XID or a nonempty exported Wayland handle.
The probe sent a close request while the portal was pending, cancelled,
returned a subtitle and finally returned a mixed selection. Both window
policies kept Welcome through the alert and then opened the paused
playlist. Each process closed normally.

The Windows workspace gate, standalone software-rendered UI checks and
all 91 native playback tests passed using the existing engine. Apple
Silicon application and test targets passed strict cross-Clippy.
Native AppKit sheet behavior and Linux chooser appearance remain open.

### Long chapter lists and activation (2026-11-30)

The sidebar and Music Mode keep the full chapter scroll range while
rendering only visible rows and their neighbors. Activating a chapter
clears its selection while keeping keyboard focus at that chapter.
Enter generates one activation per press. Chapter list refreshes within
the same file preserve an identifiable selection and focus by start time.

The new headless regression uses 2,048 chapters in both player layouts.
It checks row recycling, Home and End navigation, accessible activation,
Enter repeat, and insertion and removal during a chapter-list refresh.
The existing handoff test checks that focus and the scroll position
carry between the sidebar and Music Mode. The Windows workspace gate
and standalone player and Settings pixel checks passed, as did all 91
native playback tests using the existing engine. Apple Silicon application
and test targets passed strict cross-Clippy.

A native Windows session used a 256-chapter fixture. End revealed the last
chapter without moving paused playback. Enter resumed at that chapter.
Opening Music Mode kept the catalog scrolled, and Home followed by Enter
resumed at the start. The locked Linux x64 application passed navigation
in Music Mode on isolated X11 with the same fixture. Holding Enter sent
one native seek and playback continued. Both application processes exited
normally. Native Windows UI Automation invocation, Wayland runtime, and
native macOS behavior for the chapter list remain unverified.

### Playback History player selection (2026-11-30)

The Windows workspace gate and all 91 native playback tests passed with
the existing engine. The locked Linux x64 application built, and the Apple
Silicon application and test targets passed strict cross-Clippy.

A private Windows desktop opened a second player for an already-open file
on History double-click with the new-window preference enabled and duplicate
File Opens disabled. Return opened a different row in the first player.
After disabling the new-window preference, double-click reused that player.
The application closed normally.

An isolated X11 session passed the same History routes. Ctrl+Return opened
a new player after the new-window preference was disabled. History remained
usable after both players closed and could open a replacement player.
Closing the replacement and History exited the process normally.

On native Wayland with XWayland disabled, History opened from the File menu.
Double-click followed both preference values. Return reused the first player,
and Ctrl+Return opened a separate one with the preference off. The process
exited normally after closing the windows. Native macOS interaction remains
unverified.

### Additional mpv option order (2026-11-30)

The Windows workspace gate, standalone player and Settings pixel tests, and
all 91 native playback tests passed. A headless regression with 64 options
checks viewport clipping, wheel access to the last row, Escape cancellation,
keyboard reordering, and one save per completed move. The locked Linux x64
application built. Apple Silicon application and test targets passed strict
cross-Clippy.

On a private Windows desktop at 300% scaling, dragging the first row below
the second saved two `osd-duration` options in the new order. The paused
engine kept its original 470 ms setting. A fresh application launched with
the same profile used 150 ms in libmpv. Both processes exited normally
with the existing engine.

On native Wayland with XWayland disabled, dragging the first option saved
the reversed duplicate order. Alt+Up restored the original order while the
same paused engine retained 470 ms. Settings and the player closed normally.
X11 interaction, native macOS interaction and matched IINA editor pixels
remain unverified for this change.

### Additional mpv option paste and editing (2026-11-30)

The Windows workspace gate and all 91 native playback tests passed with
the existing engine. A headless regression exercises a complete clipboard
pair, replacement of an existing draft, the same command used by AppKit's
Edit menu, literal paste into Value, saving on focus loss, and cancellation.
The option-order regression still passes. The locked Linux x64 application
built and Apple Silicon application and test targets passed strict cross-Clippy.

A private Windows desktop edited an option through its accessible value,
then focused another cell. The draft saved without Enter and the running
paused engine retained its original value. The process exited normally.

On native Wayland with XWayland disabled, complete pairs from a separate
clipboard client saved immediately. A pair with the same key replaced an
uncommitted draft, and a second `=` stayed in the value. Literal paste into
Value saved when focus moved. Escape discarded an incomplete paste into Key.
Playback stayed paused and the process exited normally. Native AppKit Edit
menu interaction and native Windows clipboard input remain unverified.

### Playlist and chapter accessibility (2026-11-30)

The Windows workspace gate, standalone player and Settings pixel tests, and all
91 native playback tests passed with the existing engine. Headless regressions
exercise row selection and separate Play actions in the main sidebar and Music
Mode, including a virtualized 2,048-chapter list. The locked Linux x64 application
built, and Apple Silicon application and test targets passed strict cross-Clippy.

On a private Windows desktop, UI Automation selected and deselected chapters
without seeking in both player views. Invoking Play sought to the requested
chapter, resumed playback and cleared selection. Both catalog tabs exposed
the TabItem role. Play opened either playlist entry in the main sidebar.
In Music Mode, selection left the paused playlist position unchanged, and
Play loaded the requested item. The player closed normally.

On isolated Linux X11 and native Wayland with XWayland disabled, AT-SPI
selected and deselected chapters and playlist entries without changing
playback in the main sidebar and Music Mode. Their Play buttons sought and
loaded the requested media. The Wayland test opened the main sidebar from the
controller toolbar. The verified sessions closed normally. VoiceOver remains
unverified.

### Playlist edit order during folder scans (2026-11-30)

The Windows workspace gate and all 91 native playback tests passed with the
existing engine. The headless player regression holds a folder scan open
while sending the real Sort, Shuffle and Remove callbacks. It checks that
they reach mpv after the queued URL and drop additions. A failed scan releases
the next edit. Clear discards pending additions and still submits an earlier
row removal before the native Clear command.

On a private Windows desktop, the native folder picker added two videos.
Filename Descending sorted them together with the existing queue and kept
the same paused video. On native Wayland with XWayland disabled, a separate
GTK client supplied a folder over the clipboard. Paste followed by Sort put
all five entries in order and retained the paused file and position. Both
players exited normally. The headless test controls the scan's completion
order, while the desktop checks exercise the actual picker and clipboard.

The locked Linux x64 application built and Apple Silicon application and test
targets passed strict cross-Clippy. Native AppKit interaction remains open.

### Automatic Music Mode preference and local playlist URLs (2026-11-30)

The Windows workspace gate and all 91 native playback tests passed with
the existing engine. The headless controller regression checks that a
manual exit survives normal catalog updates and that changing the saved
automatic-switch preference releases the override. Core tests cover raw
local file URLs, including an uppercase scheme, and distinguish them
from network audio.

On a private Windows desktop and isolated Linux X11, an M3U8 file
referenced a local audio file whose name contained spaces. Pinned libmpv
decoded the URI before reporting the playlist entry. The player entered
Music Mode automatically. Returning to the main player held through a
paused seek. Turning automatic switching off and back on in Settings
returned to Music Mode with the same playlist item, pause and position.
Both test processes closed normally.

The locked Linux x64 application built. Apple Silicon application and
test targets passed strict cross-Clippy. Native AppKit interaction
remains open.

### Accessible Quick Settings tabs and subtitle position (2026-11-30)

The Windows workspace gate, including the player and Settings pixel
regression, and all 91 native playback tests passed with the existing
engine. The Quick Settings tests cover the four categories' selected tab
state and keyboard focus, including Russian and Arabic labels. They also
hold engine replies while checking repeated position steps, reversals and
the 0–100 slider bounds. Switching subtitle lanes during a drag stops
further edits from that gesture.

Windows UI Automation and Linux X11 AT-SPI selected all four categories and
both subtitle timing tabs in a paused player. Each platform's slider range
action edited only the active subtitle position. Returning to the primary
lane showed its previous value. Both attached subtitle tracks, playback
pause and the playhead stayed in place. Both players closed normally.

The locked Linux x64 application built. Apple Silicon application and test
targets passed strict cross-Clippy. Wayland interaction and native
VoiceOver remain unverified for this change.

### Quick Settings audio equalizer steps and filter order (2026-11-30)

The Windows workspace gate, including the player and Settings pixel
regression, and all 91 native playback tests passed with the existing
engine. The headless Quick Settings tests held back gain observations
while stepping the same band by keyboard and accessibility actions. The
test also checks a reversal, rebasing on an external gain and independent
step values on another band. The native engine test verifies that revising
the curve retains the equalizer's position in the filter chain and that
flattening it leaves the neighboring filter intact.

Windows UI Automation and Linux X11 AT-SPI changed 32 Hz and 16 kHz
gains and then returned the curve to flat. Both retained the neighboring
audio filter and the same paused fixture. Both players closed normally.

The locked Linux x64 application built. Apple Silicon application and test
targets passed strict cross-Clippy. Native AppKit interaction remains open.

### Quick Settings equalizer curve across rapid edits (2026-11-30)

The Windows workspace gate and all 91 native playback tests passed with
the existing engine. The player regression feeds an older filter snapshot
between edits to different bands, rejects an edit on a full queue, and
changes a band immediately after selecting a preset. The worker test
confirms the final curve after a burst ending at flat and reads the actual
curve after a rejected request. Later external filter edits still reach
the player.

Windows UI Automation and Linux X11 AT-SPI edited 32 Hz, 16 kHz and 32 Hz
back to back. Both gains reached the engine with the original filter
order, then returned to flat while the neighboring filter and paused file
remained. Both players closed normally. Linux x64 built with the lockfile,
and the Apple Silicon application and test targets passed strict
cross-Clippy. Native AppKit and Wayland interaction remain unverified.

### Ordered repeat actions (2026-11-30)

The Windows workspace gate and all 91 native playback tests passed with
the existing engine. The repeat regression submits two cycle actions
before waiting for either observation. It also orders raw shortcut
commands and plugin property writes against menu-style toggles, covering
finite file repeat, forced playlist repeat and independent file repeat
over a saved playlist count.

Windows UI Automation and Linux X11 AT-SPI advanced twice from Off with
back-to-back playlist button activations, and twice again from File to
Off. The Windows File Loop menu preserved a playlist count of two. The
Linux check read a finite file count alongside forced playlist repeat and
verified the paused playhead stayed at the same position. Both players
closed normally. The locked Linux x64 application built and Apple Silicon
application and test targets passed strict cross-Clippy. Native macOS
and Wayland interaction remain unverified.

### Playback History group navigation (2026-11-30)

IINA uses AppKit's expandable outline for History groups. Riina tracks
the focused heading by its date or location key and media ranges by
their references. [AppKit outline view](https://developer.apple.com/documentation/appkit/nsoutlineview)

The Windows workspace gate and all 91 native playback tests passed
with the existing engine. The headless regression opens one group with
both groups closed, enters its child, returns to the heading, closes
it, and opens it again. The range test keeps the original anchor when
rows shift. The Apple Silicon application and test targets passed strict
cross-Clippy.

On a private Windows desktop, arrow keys reopened only the older of two
collapsed groups. Return reopened a group without changing playback.
After entering its child, Return opened that file paused in the same
player. History and the player closed normally.

The locked Linux x64 application built. On isolated X11, AT-SPI activated
Collapse All, then native keyboard events opened just one heading,
entered its child, and returned to the heading. Return opened the
selected child in the original player after the group reopened.
History and the player closed normally.

A native Wayland session with XWayland disabled passed the same group
navigation and playback route. It opened History by keyboard, used
AT-SPI to collapse all groups, and used native key events to disclose
and enter one group. The other group stayed closed. Both windows closed
normally. Native macOS interaction remains unverified.

### Music Mode scroll handoff (2026-11-30)

The Windows workspace gate and all 91 native playback tests passed
with the existing engine. The headless regressions close a finger seek
during a Music Mode switch and keep its later motion and stop events
from reaching the new surface. A fresh volume gesture still works.
The tests also cover an existing user pause, a replaced media request,
and scrolling from a backend that sends motion without a start phase.
Apple Silicon application and test targets passed strict cross-Clippy.

On a private Windows desktop, Music Mode and the main player kept the same
native playlist entry through paused and playing round trips. The paused
position held and the playing clock advanced. The final run completed
twelve additional playing round trips and closed normally. An earlier
run did exit in AccessKit's `WM_GETOBJECT` handler while the probe read
the changing controls. Follow-up runs passed. The intermittent crash
needs separate investigation. [Windows accessibility message](https://learn.microsoft.com/en-us/windows/win32/winauto/wm-getobject)

The locked Linux x64 application built. In native Wayland with XWayland
disabled, the probe sent finger scroll phases through the compositor.
The first seek paused playing video. Switching to Music Mode released
that pause, and the old motion left the playhead and volume alone.
A new volume gesture took effect. Returning to the main player dropped
the remaining motion from that gesture with the same file playing.
The paused round trip also held its position. The player closed normally.
Physical Windows touchpads and native macOS interaction remain unverified.

### Windows Music Mode frame restore (2026-11-30)

The embedded player defers window sizing and native menu changes beyond the
current Slint UI read. The headless regression holds a pending video size
until the window owner confirms the main frame has been restored. It applies
the resize once and drops a request canceled by a media change.

The Windows workspace gate passed 1,258 Rust tests. The pinned Windows
engine passed 91 native tests and was reused. The locked Windows build
passed a private-desktop playback run with UI Automation queries and actions.
The paused round trip preserved position. In 30 additional playing round
trips, the compact frame reached its expected size, the original main client
and native menu returned, and the same playlist entry stayed active. The
player closed normally. Apple Silicon application and test targets passed
strict cross-Clippy. Native macOS behavior remains unverified.

The locked Linux x64 build passed an isolated native Wayland round trip
after sizing the main window with Riina's Double Size shortcut. The
accessible Return to player button restored the 640 × 360 client both
paused and playing. The playing probe also checked interrupted finger
seek and volume gestures. The player closed normally.

A follow-up on the same Linux binary drove Sway's floating-window resize
with a native pointer drag. The compositor frame and client surface both
settled at 852 × 504 before entering Music Mode. Returning through the
accessible button restored those dimensions while paused and playing,
kept the same playlist entry, and preserved the paused position. The
player closed normally. An earlier command-driven probe had compared the
reported compositor frame with the restored client. The protocol trace
showed that Sway replaced the commanded 960 × 540 configure with a
960 × 600 configure before the client drew the requested size.

### Automatic subtitle match priority (2026-11-30)

Filename priority applies within the automatic discovery batch. Loading this
batch selects its first match if the primary lane has no track. Changing the
priority text leaves a manually selected track alone when the new candidates
are attached. The batch is scoped to its media generation.

The Windows workspace gate and 92 tests against the pinned libmpv passed.
The native regression checks that the first match is selected and a later
batch preserves an explicit choice. The headless settings regression changes
priority while manually attached subtitles on a stream are present and checks
that no selection command is sent. Apple Silicon application and test targets
passed strict cross-Clippy.

The locked Linux build passed an isolated native Wayland playback run. The
player discovered two sidecars in the configured search directory and libmpv
reported text from the priority track. After an explicit selection, adding
an unrelated track with two priority keyword occurrences kept the selected
track and its decoded text. The same video stayed paused and the player
closed normally. Native macOS runtime remains unverified.

The follow-up checks the live primary selection setting after the ranked
subtitle attaches. The native regression queues explicit None and an
automatic batch consecutively. The match attaches while None stays active.
When the highest-ranked file belongs to the secondary lane, discovery keeps
it there and selects the next eligible match in the automatic primary lane.
The workspace gate and all 92 native tests passed with the existing libmpv.
Apple Silicon application and test targets passed strict cross-Clippy.

Two isolated Wayland runs used the locked Linux build. Automatic mode chose
the priority match and kept a subsequent manual selection when another track
was added. A launch with primary None still attached both files. Choosing
the preferred file in the secondary lane produced its decoded text while
primary None and pause were preserved. Both players closed normally.

### Timeline end-of-file and compact clock spacing (2026-11-30)

IINA v1.5.0 uses the known duration for the elapsed position at end of file
and constrains both Music Mode clocks to equal widths. Riina now uses one
timeline position for the playhead, elapsed readout and Jump To draft.
The test suite covers a retained final frame, an unknown duration, and
hours and millisecond labels on opposite sides of the compact timeline.

The Windows workspace gate and all 92 native playback tests passed with the
existing libmpv. A private Windows desktop used UI Automation to measure
equal clock bounds and a centered seek slider with millisecond precision.
When the engine reported `time-pos` at 4.960378 seconds for a five-second
fixture, the Music Mode playhead and elapsed label reached 5.000 seconds.
Returning to the main player kept the retained file, and the test player
closed normally. A private desktop window capture returned black and was
discarded as visual evidence. Apple Silicon strict cross-Clippy passed.

The locked Linux build played the REF-22 sample GIF on native Wayland and
captured the 300 × 259 Music Mode client. The seek track sat 72.5 points
below the artwork, compared with 72.75 points at the inferred reference
scale. At EOF the elapsed label and end clock showed `00:10`, and the
playhead reached the right edge while the decoder reported 9.75 seconds.
The player closed normally. The reference image shows a different end
clock value and differs in materials, typography and corners.

A December 1 comparison measured the bright title pixels in the same two
resting frames. At the inferred 2× reference scale, the title is 153 × 13
points and its first visible pixels sit 26.5 points below the artwork. The
native Wayland frame at 1× measures 171 × 13 points and 28 points below the
artwork. The clear strip below the artwork measured RGB (72, 71, 71) in the
reference and (31, 31, 36) on Wayland. The pinned Music Mode controller uses
the desktop behind its compact window for this strip. Riina uses the same
surface styling as the playback controller. The captures point to font metrics
and material as the larger differences in this state.

### Relative chapter navigation (2026-11-30)

Next and Previous Chapter use the same generation-scoped intent as the default
shortcuts. The native regression kept pause while stepping both ways, restarted
the current chapter past the configured backward threshold, and advanced to the
next playlist item past the last chapter with keep-open disabled. On a file
without chapters, libmpv rejected the step without producing a playback notice.
Explicit menu and sidebar chapter selections still resumed playback.

The Windows workspace gate, locked application build and 93 pinned-engine tests
passed. On a private Windows desktop, both native menu actions changed chapters
on the same paused file. On the locked Linux build, Ctrl+Shift+period and
Ctrl+Shift+comma changed chapters on that file while paused after the Wayland
video surface received focus. Both test players closed normally. Apple Silicon
strict cross-Clippy passed. Native macOS runtime and other keyboard layouts
remain unverified.

### Playback History menu without an open player (2026-11-30)

The History context menu offers Play in New Window when any selected source
is playable. The widget regression invokes that action for a saved folder.
Files and folders both support Show in File Manager. The folder row disables
Move to Trash.

The locked Linux build passed an isolated X11 run. After the original player
closed, History opened the saved folder in a new paused player from its
keyboard context menu. The FileManager1 test service received the exact escaped
folder URI. Closing the new player and History exited the process normally.

The Windows workspace gate and locked application build passed. A private
Windows desktop confirmed that the native folder menu enabled Play in New
Window and Show in File Manager with only History open. Selecting Play in New
Window opened the folder's video paused. Both windows closed normally.
Apple Silicon application and test targets passed strict cross-Clippy.
Native macOS interaction remains unverified.

### Manual playlist navigation during folder scans (2026-11-30)

The isolated player integration test covers Next and row activation behind
prepared additions. With transition capture enabled, it verifies that two
adjacent navigation requests share one outgoing frame, that Sort and Clear
reach the worker after earlier navigation, and that closing discards a pending
request even if a frame arrives later.

The Windows workspace gate, locked application build and 93 native tests passed
with the pinned engine. A private Windows desktop added a folder through the
native picker. Next and Previous Media moved between the original and first
added clip while keeping the same D3D11 window paused. The player closed normally.

The locked Linux build passed a native Wayland run. A test hook held the directory
read after a GTK client offered a folder on the clipboard. Submitting Next and
then Sort left the original clip paused while the scan was held. Releasing the
scan opened the first new clip and sorted the playlist around it. The player
closed normally. Apple Silicon application and test targets passed strict
cross-Clippy. Native macOS interaction remains unverified.

### Manual playlist boundaries and active crop editing (2026-11-30)

The pinned-engine regression verifies an exact rewind at the first entry while
paused. With repeat off, Next on a playing final entry pauses that same entry.
The native request returns its error to the caller without a playback notice.
Enabling playlist repeat lets the same Next command wrap to the first entry.
The app integration test starts Crop while a Next request waits for its frame,
then sends Previous. Neither relative request reaches the playback engine.

The locked Linux build verified the first and last entry behavior on native
Wayland using Ctrl+Left and Ctrl+Right with the video surface focused. Playback
remained paused after rewinding, stayed on the last clip at the boundary, and
wrapped to the first clip after repeat was enabled. The player closed normally.

The Windows workspace gate, locked application build and 94 tests against the
pinned engine passed. In a private Windows session, an installed playlist plugin
requested Next while Crop was active. The current paused file stayed in the
editor. The same plugin command opened the next file after Crop closed. Native
menu actions also passed the first-entry rewind and both repeat settings at the
last entry. The player closed normally.
Apple Silicon application and test targets passed strict cross-Clippy.
Native macOS interaction remains unverified.

### macOS bundle executable validation (2026-11-30)

The developer packager validates both staged executables before compiling the
Dock menu and installing the bundle. It checks the macOS platform load commands
and matching Intel or Apple Silicon slices. The macOS CI job also checks the
packaged application against the runner's architecture using
[Apple's `lipo`](https://github.com/apple-oss-distributions/cctools/blob/main/man/lipo.1).

The full Windows workspace gate, the packaging tests on Windows and WSL, and
cross-target Clippy for Apple Silicon and Intel passed. The packaging tests cover
mismatched slices, iOS images, shared libraries, truncated Mach-O inputs,
overlapping universal slices, and missing execute permissions on Unix. The
packager also accepted two real Mach-O executables from the local cross-linker
and assembled a bundle containing both architectures with a stand-in Dock menu.
The local link probe could not resolve AppKit or Foundation. A current native
macOS app link, Dock menu compilation and playback are still pending on a host
with Xcode.

### Playlist row activation during folder scans (2026-11-30)

The main sidebar, Music Mode, and Play menu now submit the same playlist entry
ID through the ordered navigation queue. An earlier folder scan finishes
before the requested entry opens. On Windows native video, the row uses the
existing outgoing-frame capture before the media change.

The Windows workspace gate passed, including an isolated application test
that exercises a missing row, delayed folder insertion, and outgoing-frame
capture. All 19 focused native playlist tests passed with the pinned engine.
An isolated Windows desktop opened entries through both playlist views and
closed the player normally.

The locked Linux application build passed. In an isolated Wayland session, a
clipboard paste started a held folder scan while a playlist row and Sort were
activated. The original clip stayed paused until the scan was released. The
selected clip then became current and stayed paused as the enlarged playlist
sorted around it. The player exited normally. This batch did not verify
matched transition pixels or native macOS behavior.

### Linux desktop playlist edits during folder scans (2026-11-30)

MPRIS playlist edits now use the player queue. Track additions, removals,
GoTo, shuffle changes, and seeks that advance to the next entry wait behind
earlier folder scans. They retain the native media generation through dispatch.
Clear retires pending additions, and a new open retires the outgoing queue.

The Windows workspace gate passed, including queue order, Clear, and
replacement-open regressions. The locked Linux application build and strict
application Clippy passed. On isolated Wayland, a D-Bus client queued AddTrack,
RemoveTrack, and GoTo during a held clipboard folder scan. The active clip and
playlist stayed unchanged until the scan completed, then the requested track
became current by its original ID. During a second scan a native track change
made the queued removal stale. The track remained in the completed playlist.

The same build passed the isolated X11 desktop-controls workflow, including
queue notifications, duplicate IDs, insertion, removal, OpenUri, GoTo, and
shuffle. Both players exited normally through MPRIS Quit. Both sessions reused
the existing Linux engine.

### Linux desktop Next and Previous playback state (2026-11-30)

Standard desktop Next and Previous requests preserve pause across the file
change. They use the same playlist availability as the reported MPRIS
capabilities and honor native playlist repeat at the ends. A seek past EOF
uses that same forward step. The in-app transport retains IINA's playback
preference and first-entry rewind. The active input profile can still remap
the desktop buttons. [MPRIS Player interface](https://specifications.freedesktop.org/mpris/latest/Player_Interface.html)

The Windows workspace gate and all 20 pinned-engine playlist tests passed.
The new engine test exercised paused playback with Pause When Open off,
playing playback with it on, a boundary no-op, and backward repeat. The
workspace test also verified that a custom Previous action still dispatches.

The locked Linux build and strict application Clippy passed. D-Bus clients on
isolated X11 and Wayland verified paused Next and Previous, playing Previous,
backward repeat, and a seek past EOF with no next track. X11 ran with Pause
When Open off, and Wayland ran with it on. Both used the same application
build and existing Linux engine. Both exited normally through MPRIS Quit.

### Playlist range selection after row changes (2026-11-30)

The playlist keeps the Shift selection anchor by native entry ID. If that
entry is removed or deselected, the next range starts at the nearest remaining
selected entry. With no surviving selection, the first Shift selection sets
the new anchor. Select All anchors at the focused row.

The Windows workspace gate and locked application build passed. The new
regressions cover removal and insertion around the anchor, shrinking a range,
combined modifiers, Select All, and out-of-range indices. On a private Windows
desktop, the sidebar and Music Mode retained independent selection and row
activation. The test reused the pinned engine and closed normally.

The locked Linux build and strict application Clippy passed. On isolated
Wayland, Shift navigation rebuilt the range after a native removal of its
anchor. A held clipboard paste let the range change before the folder scan
returned. Releasing the scan preserved selection on the surviving entries.
The next Shift+Home included the two new rows. The original file and paused
position stayed the same, and the player exited normally.

### Large playlist edits during focus and drag (2026-11-30)

Ordered structural edits now publish one complete playlist model update.
The visible row instances stay keyed by native entry ID. An insertion can move
the focused or dragged row to a different index, and deleting the dragged
entry cancels its gesture.

The Windows workspace gate passed. In headless tests, the sidebar and Music
Mode each held a pointer grab through a 4,096-row insertion ahead of the
grabbed row in a 2,048-row playlist. The release acted on the original row. Return
then activated the same focused entry. Both views kept fewer than 40 row
controls in their item trees and retired drag state after the source was
removed.

The locked Linux build and strict application Clippy passed. In an isolated
Wayland session, a clipboard folder paste inserted 4,098 files ahead of the
focused entry. The native queue kept every file in order, the original video
stayed paused at the same position, and Return opened the originally focused
entry. The player exited normally after a compositor window-close request.
An earlier run ignored a desktop Quit request just after the file changed.

### Linux desktop controls during track loading (2026-11-30)

Desktop Quit now goes through the player manager. Raise and Fullscreen follow
the selected player window while it loads. Playback commands still require
the current track generation. [MPRIS application interface](https://specifications.freedesktop.org/mpris/latest/Media_Player.html)

The Windows workspace gate, locked Linux application build, strict Linux
application Clippy, and all four Linux MPRIS unit tests passed. In isolated
X11 and Wayland sessions, a local HTTP
server accepted a replacement video request and withheld its response. Riina
kept its session-bus name while it exposed empty track metadata and Stopped
playback. Fullscreen applied and Quit closed the player normally before the
response was released. Both sessions reused the existing pinned Linux engine
and removed their temporary application copies after exit.

### macOS Reduce Transparency for playback materials (2026-11-30)

Each macOS player reads the workspace display preference at startup and
observes subsequent changes on the AppKit main queue. Reduce Transparency
uses opaque controller, sidebar and feedback fills and suspends the shared
renderer’s video blur pass. Clearing it restores the player’s saved material
choices. [AppKit Reduce Transparency](https://developer.apple.com/documentation/appkit/nsworkspace/accessibilitydisplayshouldreducetransparency)

The Windows workspace gate passed, including all three software-rendered
visual regressions. The new case projects the macOS policy into an open player,
checks all three effective material switches, samples the solid screenshot
preview background and verifies restoration. The Apple Silicon application
and test targets passed strict cross-Clippy. A native macOS setting change,
rendering and shutdown still need desktop verification.

### Direct Shooter.cn subtitle matching (2026-11-30)

Shooter.cn looks up the active local clip and downloads usable matches in
provider order. Each match keeps its subtitle extension. The player queues
the successful files for the requesting media and reports any failed
downloads. OpenSubtitles and Assrt.net retain their result choosers.
[Pinned IINA Shooter provider](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/ShooterSubtitle.swift)

The Windows workspace gate and locked application build passed. The locked
Linux application build and strict application Clippy also passed. The provider
fixture covers filtered links and SRT/ASS filenames. The player regression
checks duplicate requests, one attachment for successful results and stale
completion after replacement. The existing pinned-engine test also attached
a local subtitle and rejected an attachment addressed to the prior file.

A private Windows desktop invoked the Shooter.cn menu on a synthetic short
WAV and showed the local size error directly in the player. A second synthetic
WAV reached the live service and showed its no-match feedback. A third run
triggered the same feedback through automatic search after opening a
64-second synthetic clip. OpenSubtitles opened its chooser in all three runs.
All clips stayed paused, and the test processes closed normally. These runs
reused the existing libmpv. A successful live match and download remain
unverified, as does native macOS interaction.

### Manual subtitle search for streams (2026-11-30)

OpenSubtitles uses mpv's observed title for a manual stream search and
Assrt.net uses the decoded filename stem when one is available. The chooser
filters URL-derived titles and rejects a pasted stream address. OpenSubtitles
adds the media hash and byte size when a local file supplies them. The timer
uses the current playback entry and reserves automatic built-in searches for
local media. [Pinned IINA stream search](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/OpenSubSubtitle.swift#L309-L325)

The Windows workspace gate, locked application builds on Windows and Linux,
and strict Linux application Clippy passed. Tests verify query fields, media
identity, safe fallbacks and local hash calculation. In a private Windows
session, a loopback stream with a mock signature parameter stayed paused while
OpenSubtitles prefilled its observed title, Assrt.net prefilled its decoded
filename, and Shooter.cn requested a local file. Submitting the title showed
the missing-credential feedback, and pasting the address produced the title
validation message. The exact player closed normally and reused the existing
libmpv. Authenticated provider responses and native macOS interaction remain
unverified for stream queries.

### Assrt.net subtitle sets and single-match downloads (2026-11-30)

A single OpenSubtitles or Assrt.net match starts the existing media-scoped
download action. Multiple matches wait for selection. Assrt processes its
supported file list or direct payload, including ZIP members and complete
VobSub pairs. [Pinned IINA Assrt provider](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/AssrtSubtitle.swift)

The Windows workspace gate, Windows and Linux application builds and strict
Linux application Clippy passed. Fixtures cover direct detail responses, ZIP
members, aggregate size limits, the single-match action, VobSub
pairing and safe export when a destination already has a companion.

On a private Windows desktop, the existing libmpv selected an external DVD
subtitle track using the FFmpeg FATE pair in a synthetic cache entry. Save
Downloaded Subtitle suggested the unprefixed provider name and exported both
files under a new basename. Their hashes matched the inputs. The clip stayed
paused, the exact player closed normally, and the temporary cache entries
were removed. The FATE files were used in local verification. Authenticated
Assrt downloads and native macOS interaction remain open. [FFmpeg FATE subtitle samples](https://fate-suite.ffmpeg.org/sub/)

### Timeline with an unknown duration (2026-11-30)

The main and Music Mode timelines require a positive duration for progress,
chapter and loop markers. The elapsed clock keeps its observed position and
the end clock shows `--:--` without a duration. A known duration can provide
read-only progress until the decoder also reports seekability. [Pinned IINA timeline behavior](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/PlayerWindowController.swift#L627-L652)

The Windows workspace gate, standalone headless visual suite, Windows and
Linux locked application builds, strict Linux application Clippy, and 95
Windows native engine tests passed.
Core regression coverage checks absent, zero, negative and non-finite
duration values. The controller regression checks the elapsed clock,
disabled seek actions, and the same timeline after discovery of duration
and seekability.

On a private Windows desktop with the existing pinned libmpv, a still image
served over HTTP reported a duration of zero. The end clock showed `--:--`
and the slider was disabled at zero. A five-second HTTP video showed `00:05`
and advanced the disabled slider to 1.292 seconds. Opening the same video
locally enabled its five-second slider. On an isolated Linux Wayland desktop,
AT-SPI reported the same clocks and slider availability. On the local video,
an AT-SPI slider action moved the decoder to 3.000 seconds. Both players
closed normally. Native macOS interaction for this change remains open.

### Indexed playlist observations (2026-11-30)

The immutable playlist observation carries separate indexes for mpv's current
and playing flags. Playback-clock updates share it. A regression uses 4,096
rows with duplicate filenames, different current and playing rows, and a
replacement snapshot that moves the cursor and clears the playing flag. It
also checks that the original snapshot retains its values.

In a lookup-only benchmark with 8,192 rows, 200,000 repetitions of three
tail-row lookups took 1.62 seconds with linear scans and 1.13 milliseconds
with the indexed snapshot. The measurement excludes decoder, rendering,
playlist construction and file-loading work.

The Windows workspace gate, locked application build and all 95 native engine
tests passed. The native regression sorts and removes rows in a queue whose
JSON exceeds 1 MiB. Its plugin property query still returns the limit error.
The engine keeps playing the same entry while the order changes.

A private Windows session opened 8,192 entries in a queue over 1 MiB. Switching to the
penultimate row updated the existing window title and allowed a paused seek.
The Next Media menu then selected the final row's native ID even though its
filename matched the first row. The queue length stayed fixed and the exact
player closed normally using the existing libmpv.

The Linux locked application build and strict Clippy for Linux and Apple
Silicon passed. On an isolated Wayland desktop, MPRIS moved its 24-entry view
to the tail of an 8,192-row queue, opened the final duplicate by its distinct
track ID, and sought to 1.000 seconds while the player stayed paused. Desktop
Quit closed the exact player normally. Native macOS playback and desktop-media
interaction stay open.

### Browser help in Settings (2026-11-30)

The seven Settings pages route their help actions by topic. The controls
cover animations, HDR tone mapping and its inputs, audio drivers and
S/PDIF, ReplayGain, gapless playback, subtitle rendering and provider
setup, network caching and extraction, key bindings, and mpv options.
The Assrt token button uses the same browser dispatch. [Pinned video help controls](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/SettingsPageVideo.swift#L88-L113) [Pinned network help controls](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/SettingsPageNetwork.swift#L45-L70)

OpenSubtitles and Assrt help point to their current provider instructions.
Network help opens the documentation for Riina's yt-dlp helper. The Audio
driver help opens the CoreAudio section on macOS and the driver list on
Windows and Linux. [OpenSubtitles instructions](https://opensubtitles.tawk.help/article/getting-started) [Assrt API documentation](https://secure.assrt.net/api/doc) [yt-dlp documentation](https://github.com/yt-dlp/yt-dlp#readme) [mpv audio drivers](https://mpv.io/manual/stable/#audio-output-drivers)

The Settings interaction test exercises all 20 actions and verifies
that dispatch leaves the preferences unchanged. It covers pointer and
keyboard activation at the minimum window width and accessibility actions
across the seven pages. Nine software-rendered Windows baselines changed
in the help rows and their adjacent controls. The baseline comparisons
cover Riina's rendering. Matched macOS visuals remain open.

In an isolated Linux Wayland session, all 19 new controls sent the expected
URL to a recording browser launcher. Paused playback and the Settings file
were unchanged. Settings closed, then the original player exited normally.

A private Windows run at 300% scaling exposed ten selected help controls
as enabled UI Automation buttons with positive bounds and an Invoke action.
Closing Settings preserved paused playback. The exact player closed normally.
The Windows workspace gate, standalone visual suite, and locked Windows and
Linux builds passed. Linux and Apple Silicon passed strict Clippy. Native
macOS browser dispatch remains open.

### Interface Settings guidance (2026-11-30)

The pinned Interface page places an information button beside its fixed
heading. Its popover directs users to the player's Layout sidebar. Riina
keeps that guidance in its Settings window and includes Russian and Arabic
translations. The header and button stay fixed when the page scrolls.
[Pinned Interface page](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/SettingsPageUI.swift#L36-L38) [Pinned popover behavior](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/SettingsWindow.swift#L876-L906)

At the minimum Settings size, the widget test expands Appearance and lands
on the Accessibility section below the fixed header. It checks pointer,
keyboard and accessibility activation, Escape and focus restoration, and
dismissal on page change or Settings close. The Windows software-rendered
comparison changed 241 pixels on the Interface page for the information
button and the scrollbar. The other Settings and player images matched.

An isolated Linux Wayland session opened the popover through AT-SPI and
exposed the guidance text. Escape, Enter, a click beside the popover and
switching Settings pages all behaved as expected. The preferences file
and paused media stayed the same, and the original player exited normally.

On a private Windows desktop at 300% scaling, the button kept its bounds
after a jump to Accessibility. Pointer and UI Automation actions exposed
the same guidance. Escape returned focus so Enter could reopen it, and
clicking beside the popover dismissed it. Closing and reopening Settings
left it dismissed. The same media remained paused, and the player exited
normally.

The Windows source gate, standalone visual suite and locked application
builds on Windows and Linux passed. Linux and Apple Silicon passed strict
Clippy. Native macOS interaction and matched visuals remain open.

### Native playlist sort observation (2026-11-30)

The large-playlist test could select an intermediate snapshot while
libmpv was applying a paced sort. It now waits until every native entry
ID is in the expected order and playback time has advanced, then checks
the playing entry, generation and phase. All 95 native tests passed with
the existing pinned engine.

### Playback History search menu (2026-11-30)

The pinned History search field places both search scopes and recent
searches in its own menu. Riina uses the same grouping. The checked
scope applies to the current query, choosing a recent entry runs that
search, and clearing recent searches leaves the active filter in place.
[Pinned search behavior](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/HistoryWindowController.swift#L405-L425) [Pinned search menu](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/HistoryWindowController.swift#L647-L701)

The minimum-size widget test exercises pointer and accessibility
activation, keyboard opening, Escape, scope choice, recent selection
and clearing the query. The profile test distinguishes a saved query
named Clear Recents from the menu action, checks promotion on recall,
and verifies that clearing the saved list persists across reload.

A private Windows run opened the native menu by pointer and selected
its commands with the keyboard. An isolated Linux Wayland run opened
the menu through AT-SPI and selected commands by keyboard. Both
sessions verified that Full Path found a clip by its parent directory
and Filename excluded the same result. Submitting, recalling and
clearing queries preserved the playback archive and the paused player.
Both instances exited normally. The Wayland capture shows the checked
scope and recent query in the same menu.

The Windows workspace gate, standalone visual suite and all 95 native
tests passed with the existing engine. Locked Windows and Linux builds
and strict Linux and Apple Silicon application checks passed. Native
macOS interaction and matched History toolbar visuals remain open.

### Playback History actions and idle players (2026-11-30)

The pinned History menu includes Play in New Window only while a player
core is non-idle. Its separate-window shortcut remains available.
Riina updates both the row menu and the outline menu from the observed
player states. Loading media counts even before a window is ready.
Removing the last non-idle core leaves Play available in History.
[Pinned History menu and shortcuts](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/HistoryWindowController.swift#L427-L447) [Pinned core state](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/PlayerCore.swift#L63-L65)

The owner regression covers startup, loading, idle at end of playback,
a paused player without a visible frame, and the final registration
being removed. The widget regression covers row and outline menus and
verifies that Play remains present through the change.

The private Windows run opened a saved folder in a separate player
while the original was paused. After both players closed, the menu
offered Play, which reopened the folder paused. Play in New Window
returned and disappeared again after Stop and Clear Playlists.
An isolated Wayland run exercised the same choice for a saved file,
closed both players, and reopened playback from standalone History.
Its captures show the menu before closing, while History was alone,
and after reopening. Both application processes exited normally.

The Windows source gate, standalone visual suite and all 95 native
tests passed with the existing engine. Locked Windows and Linux builds
and strict Linux and Apple Silicon application checks passed. Native
macOS interaction remains open.

### Moving saved folders to Trash from Playback History (2026-11-30)

The pinned History menu uses the same local selection for Show in Finder
and Move to Trash. A folder qualifies when it exists. Confirmed disposal
leaves the History archive available for the separate Remove action.
Riina now uses one local selection for the equivalent commands.
[Pinned confirmation](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/HistoryWindowController.swift#L235-L243) [Pinned menu eligibility](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/HistoryWindowController.swift#L450-L472)

The widget and owner tests cover folder selection, menu activation
and cancellation. The worker test moves a selected file before its
containing folder, leaves an unrelated file in place, and skips a
missing reference. The other contents travel with the folder.

On Windows, Enter cancelled the confirmation by default. Confirming
the second time sent the test folder to the Recycle Bin. The probe
restored the exact folder and verified its file hash. History and
the paused player stayed unchanged.

On Wayland, the isolated FileManager1 service received the folder's
escaped URI. The native menu cancelled one move, then confirmed a
folder and its separately selected child. Both appeared in the
isolated Trash with their metadata. The other folder contents moved
with it, the unrelated file stayed in place, and the archive was
unchanged. Both desktop sessions exited normally.

The Windows source gate, standalone visual suite and all 95 native
tests passed with the existing engine. Locked Windows and Linux builds
and strict Linux and Apple Silicon application checks passed. Native
macOS Trash verification remains open.

### Long track and playlist captions (2026-11-30)

The pinned track selector and playlist row both truncate the middle of
long primary captions. Riina uses the window's text measurements and fits
whole graphemes around the ellipsis. Track language badges and playlist
durations keep their existing space. The row name and playlist hover help
retain the original text.
[Pinned track selector](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/SidebarTrackSelector.swift#L120-L137) [Pinned playlist row](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/SidebarPlaylistPane.swift#L788-L811)

The software-rendered test covers a full-width caption, four narrower
widths and a width smaller than the ellipsis. It checks long text with a
joined emoji and an accent made of combining characters. The track widget
tests keep the title away from its language badge at three window widths
in both themes.

The Windows source gate, standalone visual suite and all 95 native engine
tests passed with the existing engine. Strict Linux and Apple Silicon
application checks and locked Windows and Linux builds passed.

Windows UI Automation exposed the entire subtitle track title and the
entire sidebar playlist title while the same clip stayed paused. The
isolated Wayland session showed the ellipsis in the Subtitles pane,
sidebar playlist and Music Mode playlist. AT-SPI exposed their full
titles, and the subtitle selection stayed active. Both test players
closed normally.

Matched macOS typography and pixels remain open.

### Welcome window placement (2026-11-30)

The pinned Welcome window uses AppKit's named frame autosave. Riina
stores its normal placement in the active profile and checks that the
title bar is reachable before restoring it. The fixed Welcome size
comes from the interface at the current display scale. Wayland keeps
placement under compositor control.
[Pinned Welcome window creation](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/InitialWindowController.swift#L76-L95)

On Windows at 300% scaling, moving Welcome saved its position while it
was visible. Relaunch restored the same rectangle with deliberately
oversized saved dimensions. Opening a recent clip paused playback, and
closing the last playback window returned to Welcome at the saved
position. An off-screen position fell back to the centered frame.

On X11 with Openbox, Welcome kept its 560 × 440 size while moving and
restored the same rectangle on relaunch. An off-screen position opened
on the current display. On Wayland with Sway, the compositor moved
Welcome and the saved placement file stayed unchanged. The desktop
test sessions closed normally.

The Windows source gate, software-rendered visual tests and all 95
native engine tests passed. Locked Windows and Linux builds and strict
Linux and Apple Silicon application checks passed. Native macOS
placement remains open.

### Settings window placement (2026-11-30)

The pinned Settings window sets an AppKit frame autosave name when it
opens. Riina records the last normal size and reachable position in
the profile. The application-owned and player-owned Settings routes
share the same file. Maximized and minimized frames are skipped.
[Pinned Settings window creation and show](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/SettingsWindow.swift#L96-L108) [Frame autosave call](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/SettingsWindow.swift#L240-L243)

The shared frame test checks that closing either Settings window
saves the latest frame and that Welcome keeps its separate record.

On Windows at 300% scaling, Settings reopened at the saved size and
position while the original player remained paused. Closing Settings
while maximized preserved its normal bounds on reopening and on
restart. Welcome still restored its position after restart and when
the last player closed.

On X11 with Openbox, the resized Settings frame reopened at the same
position and size in the same process and after restart. On Wayland
with Sway, Settings reopened at the saved size and the saved record
contained no global coordinates. The desktop sessions closed normally.

The Windows source gate, software-rendered visual tests and all 95
native engine tests passed with the existing engine. Locked Windows
and Linux builds and strict Linux and Apple Silicon application
checks passed. Native macOS placement remains open.

### Remembering the main player's display (2026-11-30)

The pinned main player records its frame at close. A later startup
uses the recorded origin to choose a connected display and computes
new bounds from the current sizing settings. Riina records the
normal main player's origin and uses it for default placement.
An explicit owner supplies the screen for a Windows native child.
Wayland retains compositor placement.
[Pinned close-time frame write](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/MainWindowController.swift#L1429-L1444) [Pinned screen selection](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/MainWindowController.swift#L2431-L2454)

The display-selection test covers a negative-coordinate second
display, the shared display edge and a disconnected coordinate.
Welcome's file-drop and placement callbacks share one native event
handler so both remain active on the same window.

On X11 with Openbox, moving Welcome saved its position. A subsequent
drop on the same window took an external Xdnd file offer and opened
the expected clip paused. Closing the main player wrote its origin.
On Wayland with Sway, a GTK file drop on Welcome opened the expected
clip paused. Closing playback left the player-display record absent
because the compositor owns placement.

On a private Windows desktop, closing the moved main player saved its
actual origin. The next launch centered on the remembered display, and
an out-of-bounds saved origin fell back to the original display center.
The startup frame size varied across launches of the same clip.
The Welcome position and off-screen fallback also passed after the
event-handler change. Each Windows test process exited normally.
The monitor-selection unit test covers multiple display bounds.
Live switching between physical displays and native macOS placement
remain unverified.

The Windows source gate, software-rendered visual tests and all 95
native engine tests passed with the existing engine. Locked Windows
and Linux application builds and strict Linux and Apple Silicon
application checks passed.

### Natural window sizing before output geometry settles (2026-11-30)

The pinned player derives the window size from video display dimensions.
Riina's Windows native renderer could publish the dimensions of its
temporary viewport first. Tracing showed a 320 × 180 clip could reach
startup sizing as 2747 × 1545. Riina now waits for decoded video
parameters before applying natural size. Display-aspect consumers
continue to use post-filter output geometry.
[Pinned video display sizing](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/PlayerCore.swift#L3070-L3098)

A regression test delivers output and target geometry before the
decoded source within one media generation. The first update leaves
natural sizing pending. The decoded dimensions trigger one resize.
On the Windows private desktop at 300% scaling, 12 launches of the
same paused 320 × 180 clip settled to the same 891 × 699 outer frame.
The cases included fresh profiles, a remembered origin and an
off-screen origin. Each process closed normally.

The Windows source gate, software-rendered visual tests and all 95
native engine tests passed with the existing engine. The locked Linux
build and strict Linux and Apple Silicon application checks passed.
The rebuilt Linux app opened the expected paused clip after a Welcome
file drop on both X11 and Wayland, then closed normally in each session.

### Playlist window resizing (2026-11-30)

The pinned player's resize timing controls whether it applies the configured
video size or reshapes the current window to the next aspect. The latter
preserves area when minimum size and display bounds allow. Fit Screen
centers the selected size on the display. Riina applies this policy to
decoded source geometry on every platform and uses the client area on
Windows. An empty aspect during loading leaves the first usable aspect
to the media resize. This prevents a second request from replacing the
intended size while X11 is still configuring the window.
[Pinned window sizing](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/MainWindowController.swift#L2481-L2561)

On the Windows private desktop at 300% scaling, end-of-file advances from a
320 x 180 landscape clip to a 320 x 480 portrait clip exercised all three
resize timings. Always produced a 960 x 1440 client and retained the moved
center for 1x Video Size. Fit Screen used the same size and restored the
display center. Manual-only reshaped a 1440 x 867 client to 912 x 1368,
within one percent of its original area. Never reached the 855 x 1283
minimum-width client. Choosing the portrait clip through the native Open
dialog under manual-only used 960 x 1440. Each process confirmed the
loaded portrait and the playback clock, then closed normally.

Isolated Linux X11 and Wayland sessions both resized an automatic advance
to 320 x 480 with Always and to the 285 x 428 minimum with Never. Each
portrait played and the application closed normally. Wayland also retained
the default 960 x 600 frame on one first launch, so startup size on that
compositor still needs verification. Transient Windows compositor pixels
and native macOS runtime remain unverified.

The Windows source gate, software-rendered visual tests and all 95 native
tests passed with the existing engine. The locked Linux build and strict
Linux and Apple Silicon application checks passed.

### Startup sizing before output assignment (2026-11-30)

Ten launches of the prior Linux build in a private Sway session reached
320 x 180. During the first cold launch, the compositor initially showed
960 x 600. The Wayland protocol log showed a later 320 x 180 geometry
request and acknowledgement. The shared GL renderer needs an initial
surface before it opens the clip, so this cold-start frame can still appear.

Riina now handles a missing output independently from the requested size.
An already advertised sole display supplies percentage bounds before the
compositor assigns it to the surface. If no display can be identified,
natural or point sizing still applies. A percentage uses the natural
size in that case. Wayland keeps placement under compositor control.
The sizing test covers decoded dimensions, a point override and a
percentage with and without available output geometry.

The rebuilt Linux app passed 12 fresh-profile launches under Sway.
Natural sizing reached 320 x 180 and a 252-point height reached
448 x 252. A 50% width reached 640 x 360 on the 1280-wide output and
960 x 540 on the 1920-wide second output. Each launch opened the
expected paused clip and closed normally. The X11 playlist size
checks passed again. The Windows private desktop retained its
settled size for the saved and off-screen origin cases.

The locked Windows and Linux builds, Windows workspace and visual
checks, and all 95 native tests passed with the existing engine.
Strict Linux and Apple Silicon application checks passed.

### Stop and presentation startup (2026-11-30)

The pinned player closes its current presentation when playback reaches
idle after Stop. The separate Stop action in its Picture in Picture
controls pauses playback. [Pinned idle handling](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/PlayerCore.swift#L2342-L2370) [Pinned preview controls](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/MainWindowController.swift#L3190-L3209)

The initial Wayland probe exposed a lost `--pip` request. Playback was
already paused while decoded dimensions were still unavailable. Riina
now waits for the requested file's video geometry, keeps the request
pending across the loaded notification and gives it precedence over the
saved fullscreen preference. A confirmed audio-only file stays open
with a message. The unit test covers a late video update, stale
geometry from the preceding media and the audio-only outcome.

Windows also sends confirmed Stop through normal teardown while a
Picture in Picture preview is being created. An unfinished preview
counts as a presentation even before its active flag is published.
The native startup task rechecks loaded playback after its window is ready.

On the Windows private desktop and isolated Sway, playback Stop from
fullscreen, Music Mode and Picture in Picture returned to Welcome
with automatic quit disabled and ended the process with it enabled.
The Windows preview button paused the clip and kept the preview open.
The Wayland startup flag opened PiP with fullscreen-on-open also enabled.
On X11 the startup flag opened the video preview and left an audio-only
clip in the ordinary player. Stop returned both X11 sessions to Welcome.
Windows also kept the audio-only launch in the ordinary player and
returned to Welcome on Stop. A separate 1 kHz fixture failed audio
output initialization, so the audio-only checks used the 48 kHz fixture.
Each exact test process exited normally. Native macOS runtime and
transient compositor pixels remain open.

The locked Windows and Linux builds, Windows workspace and visual
checks, and all 95 native tests passed with the existing engine.
Strict Linux and Apple Silicon application checks passed.

### Decoded resolution changes during playback (2026-11-30)

The pinned player handles changed display dimensions within one file.
It uses the natural size for reconfiguration, while the preferred
size multiplier and timing apply to openings. Unlocking the aspect
keeps the existing frame during ongoing playback. A new size received
in fullscreen becomes the windowed size on return.
[Pinned decoder observations](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/PlayerCore.swift#L2572-L2589) [Pinned frame policy](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/MainWindowController.swift#L2481-L2580)

The initial Windows test reproduced a 1280 x 720 window remaining
unchanged when the same file changed from 640 x 360 to 960 x 540.
Riina now marks decoded dimension changes separately from openings.
They use the current screen limits and minimum size. The request keeps
its media generation through a deferred native update. A coalesced
opening keeps the opening policy, while a later generation retires
the previous window request.

On the Windows private desktop the 2x opening policy produced a
1280 x 720 client. The paused file then resized to 960 x 540 at the
same aspect and to the 855 x 1283 minimum-width portrait size.
An unlocked player kept 1280 x 720 across both changes. It also kept
its moved frame during an automatic advance into a portrait clip.
Fullscreen stayed 3840 x 2160 and Music Mode stayed 900 x 270.
Returning from either applied the 855 x 1283 windowed size. Each
resize check confirmed the original paused file and normal shutdown.
The Windows opening, playlist timing and native manual picker
regressions passed on the same build.

On Linux, X11 and Wayland both resized the locked client to 960 x 540
and then 640 x 960. Both kept the unlocked client at 1280 x 720.
The tests sought within one transport stream, verified the decoder's
dimensions and kept the same file paused. Every test player exited
normally. Transient compositor pixels, resolution changes caused solely
by filters and native macOS behavior remain unverified.

The locked Windows and Linux builds, Windows workspace and visual
checks, and all 95 native tests passed with the existing engine.
Strict Linux and Apple Silicon application checks passed.

### Filtered display size and rotation during playback (2026-11-30)

The pinned player's reconfiguration handler uses mpv's display dimensions.
In the pinned engine those dimensions come from `video-out-params` after
filters and pixel-aspect correction. Riina waits for both decoded video
and post-filter dimensions before sizing the player. It compares oriented
display dimensions to detect reconfigurations and keeps decoded dimensions
as the readiness signal for opening Picture in Picture.
[Pinned IINA reconfiguration](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/PlayerCore.swift#L2572-L2588)
[Pinned mpv properties](https://github.com/mpv-player/mpv/blob/36abaa32d00a7229ee206aae12dc0e97e7962dca/DOCS/man/input.rst#L2732-L2753)

The Windows baseline reproduced the gap. A scaling filter changed mpv's
display size from 320 × 180 to 960 × 540 and the client stayed unchanged.
A manual viewport resize changed `video-target-params` while the display
size remained at 320 × 180.

On the Windows private desktop, a configured 544 × 306 filter opened at
1088 × 612 with the 2x preference. A manually resized client stayed put
until the filter changed. A same-aspect scale produced a 960 × 540 client
and the Normal Size menu command restored those dimensions after a manual
resize. The 90° menu command produced a minimum-width 855 × 1520 portrait
client.
A further half turn kept those dimensions. The crop produced a
900 × 450 client and clearing the filters returned it to 855 × 481.
The unlocked client stayed at 1088 × 612. Fullscreen stayed at
3840 × 2160 and Music Mode at 900 × 270. Both returned to the latest
855 × 1520 windowed size. Each check kept the same file paused.

An X11 trial reached the correct 540 × 960 portrait size before a delayed
aspect callback resized it to 304 × 540. The window now leaves video-driven
aspect changes to the same handler that applies the natural video size.
Layout and aspect-lock changes still use the layout callback.

On isolated X11 and Wayland desktops, the locked client opened at
1088 × 612 and then settled at 960 × 540 after scaling, 540 × 960 after
the quarter turn and 900 × 450 after cropping. The unlocked client kept
1088 × 612 across the same changes. All checks kept the original file
paused and all test players exited normally.

The decoded-resolution regression passed on Windows, X11 and Wayland.
The Windows unlocked playlist regression also passed.
The Windows workspace and software-rendered visual tests and all 95 native
engine tests passed with the existing engine. The locked Windows and Linux
builds and strict Linux and Apple Silicon application checks passed.
Native macOS behavior and transient compositor pixels remain unverified.

A separate Windows check exposed a remaining layout gap. Relocking a
1920 × 1080 client over the rotated video produced 855 × 1519. The pinned
player reshapes the existing frame while keeping its area when the bounds
allow. Riina saved the new lock setting on normal exit.
[Pinned layout preference update](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/MainWindowController.swift#L347-L358)
[Pinned area-preserving sizing](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/MainWindowController.swift#L2551-L2560)

### Relocking the video window aspect (2026-11-30)

The pinned player's layout preference handlers reshape the existing main
frame at the video's display aspect. Riina uses the same bounded,
area-preserving policy it uses for playlist advances. The layout request
shares the media resize owner, follows the current file generation, and
waits for the main frame during fullscreen or Music Mode.
[Pinned layout preference update](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/MainWindowController.swift#L347-L358)

On the Windows private desktop at 300% scaling, the 1600 × 900 client
stayed unchanged while rotating a paused video with aspect lock off.
Relocking through the registered Video-menu action produced a 900 × 1600
client, including after a playlist advance with opening resize set to
Never. Fullscreen stayed at 3840 × 2160 and Music Mode at 900 × 270 after
the lock request. Both returned to the area-preserving 900 × 1600 size.
The relock kept the current file and pause state. Each player shut down
normally and saved the new lock setting.

On isolated X11, the Layout checkbox reshaped the paused player's
1024 × 576 client to 576 × 1024 and back when relocked at each
orientation. The Video-menu toggle on isolated Wayland produced the same
portrait size. Both used AT-SPI. Subsequent filter and rotation changes
used their natural dimensions and each player exited normally.

The Windows filter, decoded-size and unlocked-playlist regressions
passed. The Windows workspace and software-rendered visual tests and
all 95 native engine tests passed with the existing engine. The locked
Windows and Linux builds and strict Linux and Apple Silicon application
checks passed. Native macOS interaction remains unverified.

A separate native maximize test kept the 3840 × 1891 maximized client
through relocking. Restoring it brought back the earlier 1600 × 900
client for the portrait video. The request had been consumed before the
normal client was available.

### Applying pending window sizing after native restore (2026-11-30)

The player now retains the media geometry request while the native main
frame is maximized or minimized. The native restore event retries it
through the existing deferred window resize. The restored client supplies
the area for a layout change. A replacement file retires previous requests.
This is the desktop equivalent of retaining the native presentation while
adjusting the regular playback frame.
[Pinned window sizing](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/MainWindowController.swift#L2557-L2589)

On the Windows private desktop at 300%, rotating and relocking a maximized
player kept its 3840 × 1891 client. Restoring reshaped the original
1600 × 900 client to 900 × 1600. Two consecutive same-aspect filters
restored at the latest 1088 × 612 size from both maximize and minimize.
An unlocked minimized player and a maximized player that loaded a
replacement file under Never restored at 1600 × 900. The native restore
placement stayed stable before restore, and each player remained paused
on the expected file and closed normally.

One paused Windows player completed 12 alternating maximize and minimize
cycles. Each cycle applied a new filter while the frame was unavailable
and restored at the expected size. Handle counts sampled after each
restore held at 1007 for the first seven cycles and 956 for the final
five. The player closed normally.

On X11, relocking kept the 1920 × 1181 maximized client and reshaped the
normal client to 576 × 1024 on restore. In a separate paused player, two
filter changes while minimized kept the previous 1024 × 576 frame.
Restoring applied the latest 1088 × 612 size. Both players closed normally.

On Wayland, relocking kept the 1920 × 1200 fullscreen client. Exiting
fullscreen restored the player at the area-preserving 576 × 1024 size.
Natural sizing still followed later filter and rotation changes before
normal exit. Wayland maximize and minimize and native macOS behavior
remain open for runtime verification.

The Windows fullscreen, Music Mode, playlist, filter and decoded-size
regressions passed. The native shuffle test had sampled the subtitle-delay
notification while the earlier playlist order was still visible. It now
waits for the restored IDs and shuffle state together. The Windows
workspace and software-rendered visual tests and all 95 native engine
tests passed with the existing engine. The locked Windows and Linux builds
and strict Linux and Apple Silicon application checks passed.

### Window sizing with the video track disabled (2026-11-30)

The pinned player uses 640 × 360 when playback has no video and uses the
same display dimensions for its size commands. The Video menu permits
aspect locking with Edge-to-Edge Video. Riina uses confirmed audio and
video track selection after playback starts to distinguish an audio-only
fallback from the video renderer's provisional output dimensions.
[Pinned audio-only dimensions](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/AppData.swift#L69-L72)
[Pinned video menu availability](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/MenuController.swift#L521-L531)

On the Windows private desktop at 300%, the locked player opened
at 1920 × 1080 for a 960 × 540 filtered clip. Disabling video through
the native track menu produced the minimum-width 855 × 481 client.
Double Size used 1280 × 720, and selecting the video again restored
960 × 540. The engine's output parameters still reported 960 × 540
while only audio was selected. The unlocked player kept its size on
track changes. A fullscreen player held 3840 × 2160 before returning
to the audio-only frame. Each case kept the same paused file.

A plain audio file opened at 1280 × 720 with the 2x preference and
kept that size with an external subtitle selected. Attaching a video
track used its 960 × 540 filtered dimensions on the same paused file.
The Layout switch disabled and re-enabled the lock command in the
Windows Video menu. Automatic Music Mode from an imported local audio
URL, manual exit and preference changes passed on the same build.
Each test player closed normally.

The Windows native restore regression, workspace and software-rendered
visual tests passed. All 95 native engine tests passed with the existing
engine, and the Apple Silicon application passed strict Clippy.

The locked Linux build and strict Clippy passed. In a private X11
session, the player opened at 1600 × 900, used 640 × 360 with video
disabled and 1280 × 720 for Double Size, then returned to 800 × 450
with the same file still paused.

On Wayland, a protocol trace showed the compositor's 960 × 540
configure arriving after Riina had requested 800 × 450. The player
now retries its latest size once for each matching superseded
configure in the same short resize sequence. Twelve cycles in a
private Sway session consistently reached 800 × 450 at the same
paused position. The trace confirmed Riina reissued 800 × 450 after
the late configure. A subsequent compositor resize to 960 × 540
took effect, and Normal Size restored 800 × 450. Both players closed
normally. Other Wayland compositors and native macOS playback remain
unverified for this workflow.

### Grouped Windows Shell shortcuts (2026-11-30)

A private Windows desktop run used native `.lnk` files for a folder and
two individual files. With Group Simultaneous Opens enabled, the folder
shortcut expanded a Unicode path containing spaces, a hash and a percent
sign. The native playlist contained Episode 2, Episode 10 and the separate
third file in that order. A shortcut to Episode 2 added no duplicate.
The first episode was current and paused. The player closed normally.
This run used command-line delivery of the shortcuts.

### Startup presentation and missing file URLs (2026-11-30)

The pinned launcher assigns Music Mode or Picture in Picture to the
last player it opens. Riina now checks a decoded file URL for existence
using the same rule as a native path before allocating startup players.
If every argument is unavailable, the first request can still report
its open error.
[Pinned startup player selection](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/AppDelegate.swift#L390-L431)

On a private Windows desktop, launching a playable file followed by a
missing file URL with separate windows enabled initially left the
playable file in its main window. The updated player opened that file
paused in the requested Music Mode with automatic switching disabled.
Exiting Music Mode kept the same file and pause state. A group containing
only unavailable inputs reported one open error and shut down after
dismissal.

On a private Wayland desktop, a valid file URL followed by a missing
native path and a missing file URL opened one paused item in Picture in
Picture. Closing Picture in Picture preserved the item, playhead and
pause state. The player closed normally. Windows workspace checks and
all 95 tests against the existing Windows engine passed. The locked
Linux build and Linux and Apple Silicon strict Clippy checks passed.

### Mixed selections with unresolvable references (2026-11-30)

Riina resolves each selected reference before preparing the playlist or
allocating player windows. A malformed file URL or broken internet shortcut
leaves the usable references available. A selection with no resolvable
references returns its first resolution error. The drop path resolves the
selection once, so a valid subtitle can still attach when another reference
fails. The plugin file preparation path retains its existing reviewed
source rules.

On a private Windows desktop, a native folder shortcut, two file shortcuts
and a broken internet shortcut initially failed as one startup batch. The
updated player opened Episode 2 and Episode 10 from the folder, then the
third file, with the duplicate episode and broken shortcut omitted.
The first episode was current and paused. The player closed normally.

On a private X11 desktop, sending two playable files and a broken internet
shortcut through desktop activation replaced the existing player's playlist
with the two valid files. A separate cold launch with grouping disabled
opened those files in two windows owned by one process. Closing both
windows ended that process normally. The isolated session logged a Linux
accessibility watcher still running at shutdown. The process exited.

The Windows workspace gate and all 95 native engine tests passed.
The locked Linux build and Linux and Apple Silicon strict Clippy checks
passed. The tests reused the existing native engines.

### Linux accessibility watcher shutdown (2026-11-30)

The shared Linux application owns its reduced-motion watcher for the
lifetime of the event loop. Closing the application cancels portal
connection work, pending reads, signal waits and retry delays before
joining the worker. Desktop activation uses the same cancellation and
join ownership.

The private X11 regression delivered a mixed desktop selection to the
running player and then tested separate windows on a cold launch. Both
processes exited normally without the accessibility worker warning seen
in the preceding test. On private Wayland, a Settings portal fixture
confirmed the exact player made the reduced-motion read. Closing the
window exited within two seconds both after the portal supplied a result
and while it held the read open. Neither case logged a running watcher.
This exercised portal lifecycle with a controlled service.

The Windows workspace gate, Windows activation listener reclamation
test and all 95 native engine tests passed. The locked Linux build and
strict Linux and Apple Silicon application checks passed.

### Linux desktop media and sleep worker shutdown (2026-11-30)

The shared Linux playback owner now retains the media-controls and logind
worker handles. Releasing that owner cancels outstanding bus work and joins
both threads. The playback window can unpublish its media-controls name
while the application stays open at Welcome.

Three private X11 sessions used the existing engine. A private logind service
paused playback when Pause on Sleep was enabled and left it running when
disabled. The wake signal preserved the paused state. The third session closed
while a private system-bus peer held the authentication request open. In
all three, closing playback removed the MPRIS name before Welcome closed,
and closing Welcome ended the process without a running-worker warning.

The Wayland session exercised native MPRIS queue signals, ordered metadata,
duplicate track IDs, insert and play, OpenUri over loopback HTTP, GoTo,
removal and shuffle. MPRIS Quit closed the exact player process. The bus
name was absent afterward and neither worker was listed at exit. Windows
workspace checks, the locked Linux build and strict Linux Clippy passed.
Physical Linux suspend and other desktop environments remain unverified
in this batch.

### Windows long media paths (2026-12-01)

The Windows player and launcher declare `longPathAware` in their embedded
application manifests. The Windows SDK manifest tool extracted and confirmed
that setting in both built executables. The test machine already enabled
long paths. Windows requires both the system setting and the application
declaration for ordinary long paths.
[Windows maximum path length](https://learn.microsoft.com/en-us/windows/win32/fileio/maximum-file-path-limitation)

On a private Windows desktop, a 416-unit UTF-16 path containing spaces,
accented and Japanese text, a hash and a percent sign initially opened
only with the extended-path prefix. The updated player decoded the same
media by its ordinary path, file URL and extended path. The native
Welcome file picker also opened the ordinary long path. A long folder URL
and a direct selection of its first file produced two naturally ordered
playlist entries, and both played successfully.

A 386-unit path on the local WSL share also decoded through its UNC path
and a file URL with the share authority. Each test player closed normally.
This exercised a local network-path provider. A remote SMB server and a
Windows host with the long-path setting disabled remain unverified.

The locked Windows build, workspace gate and all 95 native engine tests
passed with the existing engine.

### Playback History preserves native path spelling (2026-12-01)

Playback History stores an absolute file URL when decoding it gives the
same native path. When URL conversion would alter the spelling, it keeps
the native path recorded by playback. The destination player can then use
the same watch-later key and its current resume preference.

On a private Windows desktop, playback from a long UNC path with the
uppercase host `WSL.LOCALHOST` saved a position of 1.25 seconds. Before the
change, History displayed the saved position but reopened the lowercased
path at zero. The updated player reopened the exact path at 1.25 seconds
in the existing window. Disabling Resume Last Position reopened the same
UNC path at zero. A 416-unit local Unicode path also reopened at 1.25
seconds and kept its file-URL archive entry. The test players closed
normally. The UNC fixture used the local WSL share.

On private X11, a relative file named `#Café episode.mkv` saved its
2.5-second position. The archive held an absolute file URL, and History
reopened the same paused file after restarting from another directory.
The locked Windows and Linux builds, Windows workspace gate, all 95
native engine tests and Apple Silicon strict Clippy passed. Both desktop
checks used the existing engines.

### Open Folder from Welcome and the File menu (2026-12-01)

The pinned IINA file panel can select directories as well as files. Riina
uses the native folder-selection mode on Windows and Linux and sends the
selected folders through the existing Open File routing and media discovery.
The File menu shows the destination from the saved window preference.

On a private Windows desktop, the Welcome-owned folder picker gated owner
close and restored the same Welcome window after cancellation. A folder
containing only a subtitle produced the Nothing to open alert and kept
Welcome visible. A Unicode folder loaded paused with Clip 2 before
Clip 10. The player-owned File menu picker also reenabled its owner after
cancellation. With the new-window preference off, it replaced the playlist
in the same frame. With the preference on, it opened a second frame and kept
the first clip in the original player. Both processes exited normally.
Selecting two directories in the native chooser with grouping enabled
loaded all three clips into one paused player and preserved the order
within each folder. That process also exited normally.

On isolated X11 and Wayland desktops, a FileChooser portal fixture received a
modal directory request with multiple selection and the visible Welcome
window's XID or Wayland handle. Cancel and an empty folder preserved
Welcome. Returning two folders, one with a Unicode name, opened three clips
in the expected order and decoded paused video. On X11, the player's File
menu also opened a picker owned by that frame. Selecting a replacement
folder opened its clip paused in the same window. Both players exited normally.

The locked Windows build, workspace gate and all 95 native engine tests
passed with the existing libmpv. The workspace gate exercised the
conditional File menu, crop-editor gating, and English, Russian and Arabic
folder labels. The locked Linux build and strict Clippy on Linux and
Apple Silicon passed. Native macOS interaction remains open.

### Folder order in grouped media selections (2026-12-01)

The pinned selector compares the escaped parent folder URL before using
natural filename order within a folder. Riina computes that URL once per
parent during a local selection. The original filenames still go to
playback. [IINA selector at v1.5.0](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/DraggingDetect.swift#L49)

The regression covers grouped opens and playlist additions with Unicode,
spaces, a literal hash and overlapping selections. It checks natural
filename order, duplicate filtering and the position of a stream URL
between local selections.

On a private Windows desktop, the same native two-folder selection initially
started with the clip in Alpha. The updated player started in École,
placed Clip 2 before Clip 10, and then queued the clip in Alpha. Both
players opened paused and exited normally.

On isolated X11 and Wayland desktops, the test FileChooser portal returned
Alpha before École. Both players opened the three clips in the same order
as the Windows candidate, decoded the first clip paused, and reported the
original paths for all three entries. Both closed normally.

The locked Windows and Linux application builds and the Windows workspace
gate passed. All 95 native engine tests passed with the existing libmpv.
Strict Clippy passed on Linux and Apple Silicon. Native macOS runtime
verification remains open.

### Float on top during playback (2026-12-01)

IINA v1.5.0 keeps the saved playback preference separate from the main and
compact player window levels. The main window follows confirmed playback
changes when the preference is on. Riina uses separate pins for the two
presentations and suppresses manual level changes in fullscreen.
[IINA playback observer](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/PlayerCore.swift#L2388)

On a private Windows desktop, the previous player floated while paused at
startup with the preference enabled. The updated player started at the
normal level and raised and lowered its native frame on confirmed play
and pause. Pausing in fullscreen returned to a normal-level window on
exit. With the preference off, the Video menu pin persisted through play
and pause and left the saved preference off. Music Mode started at its own
normal level and returned to the pinned main player. Both processes
closed normally.

With two confirmed playing windows, the first implementation updated both
Video menu checkmarks while the second native frame stayed at normal level.
Applying the window level directly to each Windows frame raised both with
a single Settings edit. Disabling the preference lowered both. Both edits
persisted, and closing Settings and the two players ended the process.

The software-rendered Windows Settings comparison changed 353 pixels in
the label alone. The Windows Interface baseline now includes the new label.

On isolated X11, the decoded player started paused without an above-window
request, requested above-window stacking on resume, removed the request
on pause, and exited normally. X11 stacking is enforced by the window
manager. The Wayland window level remains under compositor control.

The locked Windows and Linux builds, Windows workspace gate and 95 native
engine tests passed with the existing libmpv. Strict Clippy passed for Linux
and Apple Silicon.

A separate private Windows test confirmed that an engine-originated `ontop`
change updates libmpv while the paused player frame stays at normal level.
The follow-up below covers synchronization. Native macOS window behavior
remains open.

### Engine window-pin commands (2026-12-01)

IINA observes the `ontop` flag after loading media and routes later changes
to the main player. Riina publishes that flag in the playback snapshot so
the owning frame can apply it. The main player's pin controls write the same
option through the player-specific engine queue. Compact playback retains
its own pin. [IINA playback observer](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/PlayerCore.swift#L2380)

On a private Windows desktop, `--mpv-ontop=yes` opened decoded, paused media
with the actual playback frame pinned and the Video menu checked. A live
libmpv write lowered that frame. The Video menu raised it again and updated
libmpv's flag. Three successive menu actions settled at the expected level.
An engine write in fullscreen left the retained windowed pin intact. Live
engine changes during Music Mode updated the hidden main pin while the
compact frame stayed at its own level. The player exited normally and kept
the saved automatic preference off.

The existing Windows checks for automatic play and pause, manual pinning,
fullscreen restore, switching Music Mode, and live Settings across two
frames also passed. All test players closed before the checks ended.

On isolated X11, the paused player requested above-window stacking on
startup and sent matching requests for three live flag changes. The test
recorded requests to the window manager. On native Wayland, a paused
player kept its decoded media and window identity through the same flag
changes. Desktop stacking remained under compositor control. Both players
exited normally.

The locked Windows and Linux builds, Windows workspace gate and all 96
native tests passed. Strict Clippy passed for Linux and Apple Silicon.
The native tests used the existing libmpv. Native macOS runtime remains open.

### Engine fullscreen commands (2026-12-01)

The previous Windows player stayed windowed after a live libmpv fullscreen
request. Entering fullscreen through the Video menu also left the libmpv
flag off. The pinned IINA implementation observes engine requests and
publishes confirmed window changes to libmpv. Riina uses the same desktop
confirmation path for both directions and reads back the newest engine flag
after local writes settle.
[IINA player observer](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/PlayerCore.swift#L2334)
[IINA window confirmation](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/MainWindowController.swift#L236-L245)

The private Windows probe entered fullscreen from the command line, an
advanced libmpv startup option, and a live property write. The same decoded
player reached the monitor bounds in each case and restored its window and
menu on exit. The Video menu and Escape updated libmpv. Rapid transitions
settled back in windowed mode with playback paused. Music Mode kept its
window and restored a windowed engine flag. On returning to the main player,
the next engine request entered fullscreen. `--mpv-fullscreen=no` overrode
an advanced engine option that otherwise would have started fullscreen.

Openbox/X11 and native Sway/Wayland both confirmed startup fullscreen and
live requests in both directions. Each desktop also initiated an enter and
exit. The same paused player survived the transitions and closed normally.
These are mode and lifecycle checks.

The locked Windows and Linux builds, Windows workspace gate and all 97
native tests passed with the existing libmpv. Strict Clippy passed on Linux
and Apple Silicon. Native macOS fullscreen remains open.

### Apple Silicon cross-link and bundle resources (2026-12-01)

The locked build of `riina` and `riina-cli` at `b048dece` cross-linked on
Windows with Zig 0.15.2 and macOS 26.0 SDK link stubs. Both outputs were
identified as arm64 Mach-O executables, and their dynamic load commands
referred to system libraries and frameworks. Both headers declare a macOS
13.0.0 deployment target. Zig stamped a 15.5 SDK field after Rust reported
that `xcrun` was unavailable on the host. This evidence covers linking.

The bundle packager reads the minimum version from both binaries and records
the result in `Info.plist`. It derived `13.0.0` from the linked pair. The
packager reached the Dock menu compiler on Windows and removed its staging
directory after `xcrun` failed to start. Fixture tests cover assembled
metadata and resources, different minimum versions across the binaries and
architectures, and both universal Mach-O table encodings. The separate icon
inspection decoded all ten standard and Retina images. The packaging suite
passed 83 checks with two skipped.
The hosted macOS bundle step, Dock and Finder display, and native playback
and shutdown still need verification.

### Engine window-scale commands (2026-12-01)

IINA observes live `window-scale` changes and applies them to the windowed
player using the displayed video size. It also reports its logical window
width relative to the decoded video width. Riina uses the platform's client
width and the existing Video menu policy for work-area and minimum-size limits.
It reads the engine value back after local writes settle so an earlier echo
cannot resize the window again.
[IINA property observation](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/PlayerCore.swift#L2607-L2613)
[IINA sizing policy](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/MainWindowController.swift#L2604-L2636)

An initial Sway probe found that correcting a desktop resize from 520 × 293
to 520 × 292 left the engine at its old scale. Slint applied the correction
synchronously and sent no further winit resize event. The player now reports
that accepted size through the same path as an ordinary desktop resize.

Isolated Windows, Openbox/X11 and native Sway/Wayland runs opened the same
320 × 180 clip paused at a 285-point client width and reported a scale of
0.890625. In each, a live 1.5× request expanded the player to 480 points, an
oversized request kept the fitting client, and consecutive scale changes
settled at the last request. The Windows Bigger Size command and the Linux
desktop resize both published their resulting dimensions back to libmpv.
All three players kept the same media and pause state and exited normally.

The locked Windows and Linux builds, Windows workspace gate and all 97
native tests passed with the existing libmpv. Strict application Clippy
passed on Linux and Apple Silicon. Native macOS runtime remains open.

### Initial window geometry from mpv (2026-12-01)

IINA reads mpv's effective `geometry` value for initial placement and applies
one size dimension to preserve the video aspect. Riina feeds the observed
option into its existing initial-size and position policy. The signed vertical
offsets follow IINA's bottom-left convention. Explicit coordinates use the
measured outer frame so that caption and menu decorations stay inside the work
area. On X11 both explicit placement and default centering wait for the
matching resize. The window manager can constrain an early move against the
old frame dimensions.
[IINA initial placement](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/MainWindowController.swift#L2353-L2418)
[IINA geometry grammar](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/Regex.swift#L17)
[mpv window geometry](https://github.com/mpv-player/mpv/blob/36abaa32d00a7229ee206aae12dc0e97e7962dca/DOCS/man/options.rst#L3162-L3224)

Five isolated Windows launches checked the saved 350-point width, an advanced
390-point width and left/top anchor, a command-line 460-point width and
right/top anchor, clearing the override back to the 320-point video size, and
preserving the advanced value after mpv rejected an invalid command-line
option. The command-line frame kept its measured anchor after delayed native
placement and after a later engine geometry write. Each launch kept playback
paused on the fixture and closed normally. The saved geometry fields retained
their original values after shutdown.

Openbox/X11 confirmed a 460 × 259 client with the requested right/top anchor.
A 25% height produced a 356 × 200 client with a centered frame. Reset and
profile-only launches centered 320 × 180 and 350 × 197 clients. Native
Sway/Wayland confirmed the same sizes and retained compositor placement.
Each Linux player closed normally.

The locked Windows and Linux builds, Windows workspace gate, and all 98
native tests passed with the existing libmpv. Strict application Clippy passed
on Linux and Apple Silicon. Native macOS placement remains open.

### Live Audio Settings (2026-12-01)

IINA observes saved audio decoder threads, preferred languages, compressed
pass-through codecs, ReplayGain and gapless mode and writes the changed
options to mpv. Riina uses the same native option mapping at startup and when
Settings changes. The player-owned form sends the changed options while
saving, restores them if the save fails, and publishes successful edits to
other open players using that profile. On macOS, the application-owned
Settings form publishes a successful save to all players using the profile.
If a peer queue is full, a later edit replaces the unsent value for the same
setting and preserves pending edits to other settings.
[IINA audio preference bindings](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/MPVController.swift#L395-L444)
[IINA preference observer](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/MPVController.swift#L1719-L1755)

The Windows Settings smoke test toggled AC-3 on and off during paused PCM
playback. The saved profile and libmpv agreed after both edits. The path,
paused position and launch-time decoder-thread override stayed the same.
Settings and the player closed normally on the isolated desktop.

The Windows workspace gate and all 98 native tests passed. The updated audio
test also passed on Linux with null audio, checking all five preference
groups, empty codec and language lists, and preservation of earlier settings
when editing another option. The locked Windows and Linux application builds
and strict application Clippy on Linux and Apple Silicon passed with the
existing libmpv builds. Native macOS Settings interaction, gapless transitions
on audible output and compressed pass-through on a receiver remain open.

### Preferred audio device selection and WASAPI recovery (2026-12-01)

IINA retains a missing preferred device in Settings and lets playback fall
back to Automatic. Riina now keeps that preference when the device list
changes, including while Settings is open. An explicit selection commits
before updating open players on the same profile. A configured driver
limits the picker to compatible endpoints. A player still using an older
driver keeps its active route until it can use the new preference. macOS
application Settings uses the device catalogs from its open players.
[IINA Settings device selection](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/PrefCodecViewController.swift#L70-L151)
[Pinned mpv device properties](https://github.com/mpv-player/mpv/blob/36abaa32d00a7229ee206aae12dc0e97e7962dca/DOCS/man/input.rst#L3593-L3629)

The Windows smoke test started with a missing saved endpoint and confirmed
that an unrelated Settings edit kept it saved while WASAPI used Automatic.
Selecting an enumerated WASAPI endpoint saved the new ID. Without a decoder
refresh, the native output could stay closed. The final build reopened it
with an exact seek while the same clip stayed paused at its original
position. The selected output stayed active when the muted clip resumed.
Settings and the player closed normally on the isolated desktop.

The native shuffle regression now waits for the playlist order returned
by mpv before checking rejected edits. The shuffle flag can arrive before
the updated list, and a random shuffle can keep the original order.

The locked Windows and Linux builds, Windows workspace gate, all 98 Windows
native tests, and strict application Clippy on Linux and Apple Silicon passed.
The focused Linux audio test exercised the fallback with null output. The
cached Linux engine used here omits the ALSA backend, so Linux endpoint
switching needs a build with a desktop audio backend. Device discovery before
starting a macOS player, native macOS Settings interaction and physical device
disconnection remain open.

### Audio device discovery before playback on macOS (2026-12-01)

IINA uses its first player core to get the device list when there is no
active player window. Riina's application Settings now reads a background
libmpv client's device list before an open player's catalog is available.
The client shares the quiet configuration used by the About
version probe. It loads no media or user configuration and opens no
presentation. The Settings owner cancels the observation and releases the
client when the window closes. Device filtering, missing saved endpoints
and validation at playback startup use the existing paths.
[IINA player ownership](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/PlayerCore.swift#L23-L58)
[Pinned mpv device list](https://github.com/mpv-player/mpv/blob/36abaa32d00a7229ee206aae12dc0e97e7962dca/DOCS/man/input.rst#L3593-L3617)

The Windows workspace gate and all 99 native tests passed. The added
native test receives the initial catalog and cancels the observation
without opening a player. The same test, the locked application build
and strict application Clippy passed on Linux.

The Apple Silicon application and launcher cross-linked, and strict
application Clippy passed. Both binaries have ARM64 Mach-O headers and
declare macOS 13.0 as their minimum. The Windows cross-link used the SDK
wrapper and embedded an SDK 15.5 marker. Native Settings interaction and
hardware device changes on macOS remain open.

### Live macOS audio driver changes (2026-12-01)

IINA observes its Core Audio and AVFoundation preference and updates
the native output driver. When libmpv reports a changed output, IINA tries
the corresponding device on that driver. Riina publishes the driver
change after saving Settings. The worker uses the observed output to
resolve the session's current endpoint and falls back to Automatic for
a previously listed endpoint with no counterpart. That recovery leaves
the saved preference intact. A newer driver edit replaces unsent
device choices made for an interim driver.
[IINA driver binding](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/MPVController.swift#L575-L580)
[IINA endpoint migration](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/PlayerCore.swift#L2307-L2333)
[Pinned mpv audio output options](https://github.com/mpv-player/mpv/blob/36abaa32d00a7229ee206aae12dc0e97e7962dca/audio/out/ao.c#L127-L153)

An isolated Windows engine smoke test applied the native driver option
and a same-position exact seek during a paused PCM clip. The engine
switched from WASAPI to null output and back through automatic driver
selection while the paused position and file remained stable. The
player closed normally. This exercised the native reload sequence.

The Windows workspace gate and all 100 native tests passed. The focused
native driver-option test passed on Linux, and strict application Clippy
passed for Apple Silicon. Core Audio and AVFoundation handoff on a real
macOS device remains open.

### macOS playlist pasteboard transfer (2026-12-01)

IINA writes an ordered filename array for playlist selections. That array
can include stream addresses. Riina uses one AppKit reader for clipboard
paste and desktop drop. It retains ordered file and stream URL items when
the filename array represents fewer entries. It also reads complete filename
arrays and AppKit's single-URL representation. Riina's own playlist copy
continues to supply URL items, a filename array and plain text.
[Pinned IINA playlist clipboard behavior](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/SidebarPlaylistPane.swift#L441-L482)
[AppKit pasteboard items](https://developer.apple.com/documentation/appkit/nspasteboarditem)
[AppKit legacy file and URL formats](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/DragandDrop/Tasks/DraggingFiles.html)

The Windows workspace gate and 13 focused native subtitle regressions
passed. The latter include reopening an edited external subtitle and
reloading both selected tracks after an encoding change.

The Apple Silicon app, launcher and application test binary cross-linked.
Strict application Clippy passed for all Apple Silicon targets. The
AppKit tests use private pasteboards for mixed file and stream items, a
local-only filename array, repeated entries, and a single legacy URL.
Running those tests and exercising Finder and Edit menu delivery still
require a macOS desktop.

### Playlist selection in a new player and current-entry reload (2026-12-01)

The pinned playlist row action opens selected files together with sibling
discovery disabled. Activating a playlist item uses the native index command
so the current entry can reload. [IINA playlist row action](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/SidebarPlaylistPane.swift#L534-L542)
[IINA current-entry activation](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/PlayerCore.swift#L1596-L1610)

On a private Windows desktop, a paused three-entry source queue opened one
selected clip in a new paused player. Opening all three rows then created
one new player even though duplicate players were disabled. Each child
omitted a fourth sibling with automatic folder addition enabled, and closing
either child left the original queue and player intact. Selecting the
current entry from the Playback submenu restarted it from the beginning
after a seek and kept Pause When Open in effect. The test process exited
normally after the last window closed.

The existing native pause-on-open regression now also checks reactivating
the current playlist ID when the same media appears twice in the queue.
It waits for a new playback restart and confirms that the selected ID and
queue order survive. The Windows workspace gate and all 100 native tests
passed. The updated native regression also passed on Linux. The Windows
checks reused the previously built libmpv. Window-level checks for this
workflow on macOS and Linux remain open.

- Windows application SHA-256 `344406848927911a5b9bf2e57b90706d0be4e9bfed155ee0fb6eeb8643a89594`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Plugin track selection and disabled IDs (2026-12-01)

The pinned IINA core proxies forward numeric track IDs, and its own
subtitle menu uses zero for None. A direct test of the pinned Windows
libmpv confirmed that writing integer zero to each track property selects
`no`. When the property has that choice value, the integer read leaves
IINA's zero-initialized value in place. Riina maps zero to a typed
deselection for audio, video and both subtitle lanes. Before media loads
the proxy can still report null. Track metadata titles reuse the format
used by the player. [Pinned IINA core proxies](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/JavascriptAPICore.swift#L175-L190)
[Pinned IINA subtitle selection](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/MainWindowController.swift#L2728-L2736)
[Pinned IINA integer property reader](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/MPVController.swift#L872-L876)

A plugin on a private Windows desktop selected two embedded subtitle
tracks on a paused clip. It cleared each lane independently and
confirmed that the other lane remained selected. It cleared and
restored audio, then cleared video. The plugin
observed zero for each inactive ID, a null current track where the API
has that object, and a final reading of 0.75 seconds with the same media
still paused. The test player exited normally.

The Windows workspace gate and all 100 native tests passed. Seventeen
focused Linux application tests and strict Apple Silicon application
Clippy passed. The direct libmpv checks selected, disabled and restored
all four track roles on Windows and Linux. Desktop plugin checks for
this workflow remain open on Linux and macOS.

- Windows application SHA-256 `07ebb89b575817cddffed4615b94b490ccb88392e9cc3d177d812305bfe15cdd`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Localized track captions (2026-12-01)

The pinned track formatter supplies localized **No Title** and **Default**
captions and keeps the metadata title and codec. Riina uses the same
bundled captions for the track lists, subtitle popup, feedback, and plugin
descriptions. The worker receives owned captions from the player at
startup. Track lists share one row projection including the translated
None row. A media-supplied title stays unchanged.
[Pinned IINA track formatting](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/MPVTrack.swift#L93-L144)

The Windows workspace gate, software-rendered visual baselines, and 13
native subtitle tests passed. The localized catalog regression projects
English, Russian and Arabic rows into both subtitle lanes and checks the
selected IDs and plugin metadata. Apple Silicon strict Clippy passed.
On a private Windows desktop, the English native Video Track menu and
Quick Settings accessibility tree reported the same track caption for a
decoded, paused clip. The player exited normally.

- Windows application SHA-256 `91976339b89d19cbf8aae21cdcc0c705a4a995bad160b9d1796b423013c878e1`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

A locked Linux application build passed. In private X11 sessions, AT-SPI
reported the expected Russian and Arabic video-track captions and the
localized None row. The plugin API returned the same caption with a
language prefix and a null raw title. Both sessions decoded the paused
clip and exited normally. Pointer selection and matched visual comparison
remain open for these sessions because the panel was outside the virtual
desktop capture. macOS runtime coverage remains open.

- Linux application SHA-256 `a6484eabc88d8ec3fe5bae79e8adf88c6749ee15be4d8b318eb1a850cfe14247`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Selectable Live Text on Windows (2026-12-01)

The pinned IINA player hides its controls during active Live Text
selection. Riina uses the same read-only text controls across its three
platforms. The selection owns keyboard focus, hides the playback controller
and title row, and supports Copy and Select All in its context menu.
Replacing the analyzed frame clears the selection.
[Pinned IINA Live Text](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/LiveTextSupport.swift#L77-L91)

The headless application regression selected the first five characters of a
recognized line, copied them through the clipboard, and verified that clearing
the overlay brought back the playback controller. The software-rendered
Live Text baseline and Windows workspace gate passed. Apple Silicon strict
Clippy passed.

On a private Windows desktop, UI Automation selected and read just the
word `Riina` and a pointer drag selected part of the same line. A paused
seek replaced the old recognized line with the new one. The player exited
normally. The native context menu opened during a separate probe. Selecting
a command from it remains unverified on that desktop.

- Windows application SHA-256 `3756d89a6c5f78ab6a8df995ff66b757178b38fbfb8dc24ebe4ff9294398a03b`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

A locked Linux application build passed. On isolated X11, the accessibility
tree located both recognized lines. Keyboard Copy returned the full line and
the selected first word before and after the paused seek. Selection started
from an exposed part of the recognized text when the floating controller
overlapped the line. The player resumed and exited normally. Native macOS
interaction and matched appearance remain open.

A separate X11 session selected the full line through the Live Text context
menu, copied it, and exited normally. In a combined attempt, the seek after
using the context menu reached the target position and the recognizer ran,
but the automation did not find the replacement caption in the accessibility
tree. That sequence remains open.

- Linux application SHA-256 `4c61067dedaf19f0eb3e8771fff8c6ef412a5f8ad94ad6a19ef6fc545d645b15`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Native window property readback (2026-12-01)

The native suite caught a fullscreen write acknowledged by libmpv while
the observed state stayed windowed. libmpv can coalesce rapid property
changes. The worker now reads fullscreen and window scale after successful
client property writes or raw playback commands have replied. Each desktop
transition keeps its own acknowledgement revision.

The fullscreen regression checks a burst of three desktop writes followed
by a direct property write and a raw key-binding command. All 100 Windows
native tests passed with the existing engine. The focused Linux native
regression and Apple Silicon application Clippy also passed.

The Windows workspace gate passed. On a private Windows desktop, a live
fullscreen request reached monitor bounds with the clip paused. The Video
menu and Escape updated the native flag, rapid reversals restored windowed
mode, and the same player accepted fullscreen after returning from Music
Mode. The process exited normally.

- Windows application SHA-256 `cf3163b1d0e96b0e95c2d3817d744ce74b44b55ba63ac24789dfd418a11ebbb3`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Live Text selection and dismissal (2026-12-01)

The selectable overlay maps recognition bounds to the fitted picture and
fits the text metrics to those bounds. The source video supplies the visible
glyphs and the overlay adds a translucent selection highlight. Escape or a
click elsewhere on the video returns keyboard focus to the player and
refreshes the playback controls while preserving the current playback state.

Seven Windows Live Text regressions passed. The selection regression
verified copying a substring, dismissing it with Escape and an outside
click, restoring the controller, and clearing the overlay after a frame
replacement. It also checks the position of a recognized line when
letterboxing reduces the picture height.

In the updated 1000 × 640 software-rendered baseline, the pixel changes
were confined to the former duplicate lettering inside the text region.
The software-rendered visual tests also checked that selecting text paints
a visible highlight. The Windows workspace gate, locked workspace build,
all 100 native tests, and strict Apple Silicon Clippy passed.

On a private Windows desktop, UI Automation and a pointer drag both
selected part of a recognized line. Escape and a click beside the line
cleared the selection while playback stayed paused. A paused seek replaced
the recognized line. The application exited normally. Native context-menu
activation remains unverified on that desktop.

- Windows application SHA-256 `5afe1f134084e856cb9a6b1e41021b9c4ffd63e8846fe6e3e26245c7fdc53064`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

A locked Linux application build passed. On isolated X11, Escape and a
click beside the selected word cleared the range while the video stayed
paused. The pointer opened the context menu and selected the whole line.
A subsequent paused seek replaced the overlay. Pointer selection and
clipboard reads confirmed both the full replacement line and its first
word. The application exited normally. The replacement line's AT-SPI
lookup after the menu remains unverified.

The 1280 × 800 desktop captures confirmed a translucent selection over the
original lettering. The recognized box followed the picture inside the
engine's reported 60-pixel side margins. Advanced video positioning and
native macOS interaction remain open.

- Linux application SHA-256 `9f9cd5b93979e1e4475f6202026e07355956a644cb5a001206a81717cded98f6`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Live Text and native picture placement (2026-12-01)

The player uses the video output's signed margins to map recognized text
onto the full transformed picture. Negative margins retain the location of
the cropped source pixels. The viewport clips the highlight and input, and
the overlay retires a selection when its region moves entirely out of view.
The centered fit remains the fallback while output dimensions are unavailable.
[mpv picture placement](https://github.com/mpv-player/mpv/blob/v0.41.0/video/out/aspect.c)

The workspace gate, strict Clippy, locked Windows workspace build and all 100
native playback tests passed. The geometry test covers signed margins and invalid
dimensions. The headless player test moves an active selection using the native
picture geometry, and the player and Settings pixel baseline passed. A locked
Linux application build and Apple Silicon cross-target Clippy passed.

In the Windows desktop probe, the recognized line moved 172 pixels with the
paused picture. UI Automation and pointer selection, Escape, clicking outside
the recognized text, and a paused seek passed. The exact test process exited.

- Windows application SHA-256 `eeada2bf0485eed09ba8e72114f14631b24f7247b49abf83d27f67cf0ac61a62`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

In an isolated X11 desktop, AT-SPI bounds tracked pan, zoom with signed
margins, stretch and restored centering within three pixels. A fully cropped
line left the accessibility tree. Clipboard reads returned the expected text
before and after stretch. The 1280 × 800 desktop captures showed the selected
word still aligned with the video during pan and zoom. The exact test process
exited normally. Wayland and native macOS picture placement remain open.

- Linux application SHA-256 `e8cea8f43c4063c9775615a33c27e09fbf093114b8b9fd81e6351ce7513d35bd`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Live Text and paused video rotation (2026-12-01)

The Linux X11 baseline refreshed recognition after a native video filter hid
and restored the line. In the same paused session, turning the video 90 degrees
left a horizontal recognition box over the vertical lettering. Windows GPU
screenshots include rotation, while the embedded GL and software captures retain
source orientation. The Windows OCR worker samples the GPU frame upright while
converting it to BGRA. The overlay applies the effective output angle to each
box and its selectable text. The accessibility node uses the resulting
screen-aligned bounds.
[mpv screenshot fallback](https://github.com/mpv-player/mpv/blob/v0.41.0/player/screenshot.c#L2008-L2050)
· [mpv GPU screenshot rotation](https://github.com/mpv-player/mpv/blob/v0.41.0/video/out/vo_gpu_next.c#L1457-L1525)

The Windows workspace gate, strict Clippy, locked build, player and Settings
pixel baseline, and 100 native playback tests passed. The headless player test
checks the four oriented boxes with an existing selection. The Windows OCR
test checks the pixel order of all four orientations in a rectangular frame.
Apple Silicon cross-target Clippy passed.

On the Windows desktop, UI Automation measured the selectable line within
three pixels of the rotated picture at 90, 180, 270 and 0 degrees. A vertical
pointer drag selected the first word. Software screenshots also recognized the
upright source of the rotated picture after a paused seek. Panning, Escape,
clicking outside the text, and seek replacement passed again. The exact test
process exited normally.

- Windows application SHA-256 `d67f63b0054b001934c6e4e0258606433f4e30ecc4be8eed3a3eb6196aa75aa1`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The locked Linux application build and strict Clippy passed. On isolated X11,
the AT-SPI line matched native picture placement within three pixels at all four orientations.
The probe copied the whole line at each orientation and copied the first word
with a vertical drag. A filter hid and restored recognition while the video
stayed paused. The 1280 × 800 full-desktop capture showed the vertical
selection over the video's lettering. The exact test process exited normally.

- Linux application SHA-256 `b46077ece9d67e4a31b5395451202f138e356bfb53ec3f1efc3b39a53a51dc2c`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

Native macOS, Wayland and an automatic GPU screenshot fallback to software
remain open for this interaction. The software route above used the explicit
mpv screenshot option.

### Live Text context menu focus and Wayland (2026-12-01)

In the Wayland baseline, selecting a line from the visible context menu
highlighted the text. Closing the popup restored focus to the player, and
Ctrl+C left the clipboard empty. The menu now applies Select All after the
popup closes and returns focus to the same visible line. The focused text
input also opens its menu with Shift+F10 or the Menu key.

The Windows workspace gate, strict Clippy, locked build, player and Settings
pixel baseline, and 100 native playback tests passed. The headless player test
opens the popup on an unfocused line, selects all, and copies the whole line by
keyboard. Apple Silicon cross-target Clippy and the locked Linux build passed.

An isolated native Sway session with XWayland disabled exercised paused video
using the embedded GL output. Pointer Select All retained keyboard focus and
Ctrl+C copied the full line to a separate GTK clipboard reader. Shift+F10
opened the popup, and pointer Select All worked there too. After a paused seek,
the popup's Copy item delivered the replacement line while playback stayed
paused. The AT-SPI line bounds tracked pan and all four orientations within
three pixels. A vertical drag selected and copied the first word. The exact
test process exited normally. The 1280 × 800 desktop capture shows the
vertical selection with the whole player centered on the output.

On the Windows private desktop, right-click opened the native popup on the
first line. Copy was disabled with no selection, and Select All was enabled.
The probe also observed UI Automation and pointer selection, Escape, clicking
outside the line, and paused seek replacement. Native Windows popup
activation and keyboard opening, Wayland keyboard-only menu navigation, and
native macOS interaction remain unverified.

- Windows application SHA-256 `bf4d1a5bf8130403da9abde7a1765de5f45e1992f873969758250895c3777cd2`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `458e4cee5d424cbe56e2d37f4ce8e01683f4c4267d835baebb0d8288f2234788`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Live Text shared popup navigation (2026-12-01)

The previous Wayland popup could open from the keyboard. Its actions still
needed pointer input. Live Text now uses the desktop popup
adapter shared with playlist and subtitle menus. The in-player popup exposes
Copy and Select All to assistive technology and accepts keyboard navigation
immediately. A menu action checks the paused frame, the active open request,
and the region model before applying to the line.

The Windows workspace gate, strict Clippy, locked build, player and Settings
pixel baseline, and 100 native playback tests passed. The headless player
test selects all and copies using the keyboard. It also starts a seek while
the menu is open and verifies that the old action leaves the line unchanged.
Apple Silicon cross-target Clippy and the locked Linux build passed.

On the Windows private desktop, the popup opened and enabled Copy only when
the line had a selection. The popup dismissed and the player exited normally
with the fixture still paused. Direct activation of the native Windows menu
items and native macOS interaction remain unverified.

- Windows application SHA-256 `731acfad792b1b269071c9343029393fdc3a4901c4fd22ef44fa62bbbc239d90`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

In isolated Wayland and X11 desktops, Down and Return selected the full
recognized line from the opened popup, and Ctrl+C delivered it to a separate
clipboard reader. On Wayland, Shift+F10 also opened the popup and completed
the keyboard sequence without pointer movement. After a paused seek, the
AT-SPI Copy action delivered the replacement line. Wayland also verified
recognition bounds within three pixels through pan and all quarter turns, and a
vertical drag copied the first word. Both Linux test processes exited normally.

- Linux application SHA-256 `98da9431465430b5ecc49e7c2e26d568ff759b630d11561255b1a0b45ecb210d`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Get Plugins catalog and package review (2026-12-01)

Settings opens the pinned IINA store's official and community catalog workflow.
It shows installed identities from the active profile and loads public GitHub
repository details for the selected listing. Selecting Install downloads and
stages the package for review. The staged manifest must match the listing's
identifier. Manual GitHub entry and local archives continue to use the same
review transaction.

The Windows workspace gate, strict Clippy, locked build, and all 100 native
playback tests passed. The Settings pixel comparison changed only the Get
Plugins dialog baseline. A keyboard regression opened the dialog, rejected an
empty address, submitted a valid address, navigated official entries, and
verified focus restoration and state reset after closing. Catalog tests
covered repository addresses, website-only entries, and duplicate identifiers.
Apple Silicon cross-target Clippy passed.

On a Windows private desktop, the Settings dialog loaded the live community
catalog, marked the installed fixture, and opened repository details after
keyboard selection. Selecting the official Userscript package opened the
native permission review. Declining returned to the selected listing and
preserved the installed inventory. The test player exited normally. This
probe used a paused local fixture and the existing libmpv binary.

- Windows application SHA-256 `4f40c0656f6be01dd48c874ff11ad7ce35e0589ae1058f80ce0c800d5749bad0`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The locked Linux x64 build passed. An isolated X11 window loaded the live
catalog, marked the installed fixture, and fetched the selected repository's
details after keyboard navigation. The capture showed its avatar, statistics,
and last update date. On a second run with the GitHub API unavailable in the
private test environment, the details panel showed the request error and the
catalog remained usable. Both runs exercised Escape focus restoration, direct
address validation, and normal shutdown with the test video still paused.
The native macOS sheet and matched IINA pixels remain unverified.

- Linux application SHA-256 `a9e1a4185af63d8ea0d94d0239ea8a77654d0975be5731d9648b5c2a14b0cdaf`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Settings search result scrolling and control outlines (2026-12-01)

Keyboard navigation follows the selected result through a scrollable list.
Escape dismisses the search while the search field has focus. In General,
Network and Control, choosing a result shows an outline at the rendered
control. The reveal uses its live bounds after opening any required General
disclosure. The outline can restart for the same result and fades after a
brief hold. With Reduce Motion, it disappears without fading.

The focused regressions selected beyond the first visible results, checked
Escape, and measured the outline against the artwork switch and the Raw
options input. They also checked that selecting the same row restarts the
outline and that the final outline fades. The full Windows workspace suite,
strict Clippy, locked build, standalone software-rendered player and Settings
baselines, and 100 native playback tests passed. The locked Linux x64 build
and Apple Silicon cross-target Clippy passed.

On the Windows private desktop, UI Automation entered the search text.
Down and Enter opened the artwork disclosure and exposed its switch. Clicking
the HTTP proxy result exposed its input. Escape dismissed a Control search with
Network still selected. The player exited normally.

- Windows application SHA-256 `136891d4dd6aaff28f963553e3cc16882c8c8bee63d97f6917e35ffba3504b8c`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The isolated X11 probe used a 600 × 480 Settings client over a paused media
fixture. The selected result stayed at the bottom of the visible popover
after repeated Down presses. Escape dismissed the result list. Keyboard
activation outlined the disclosed artwork switch and the last Control slider.
Pointer activation outlined the HTTP proxy field. With XWayland disabled,
the native Wayland probe also checked long-list navigation, Escape, and the
artwork and final Control outlines. Both test players exited normally.
The other Settings pages still use their section reveal for search. Native
macOS interaction and matched IINA search visuals remain unverified.

- Linux application SHA-256 `cea558886d711c694e9d57cc2379ce36c86980d11b26ecc5e895865ba40f463b`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Exact Settings search on every page (2026-12-01)

All eleven Settings pages reveal the measured control or labeled group for
the selected result. The test visits all 114 index entries in a 600 × 480
software-rendered window and checks for one outline within the viewport.
It covers the two Interface auto-hide controls and opens the disclosures
needed to reach nested settings. Separate provider tests cover both
credential fields and the provider selector when neither field is visible.
The focused checks still cover repeat activation, outline fade, keyboard
result scrolling and Escape.

The Windows source gate, strict workspace Clippy, and 100 pinned libmpv
playback tests passed. The standalone software-rendered player and Settings
baselines passed. Apple Silicon cross-target Clippy passed.

The locked Windows workspace build passed. On a private Windows desktop,
UI Automation entered the queries and pointer activation exposed the
ReplayGain fallback input, the disclosed Subtitle search paths input, the
Key Bindings raw-values switch, and the thumbnail-cache action. Revealing
the cache action left its confirmation closed. The player exited normally.

- Windows application SHA-256 `484283f03b85d4112d00093e3728b1bc4f7be63de0483b8a8f54a252a48807d6`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The locked Linux x64 build passed. An isolated X11 desktop exercised nine
results across the eight newly covered pages in a 600 × 480 Settings window.
Captures distinguish the two Interface auto-hide controls and show the
disclosed subtitle path and Additional mpv options group. Searching for
the inactive Assrt.net credential returned the provider selector and
preserved the active OpenSubtitles selection. Revealing Get Plugins and
Clear Thumbnail Cache left their dialogs closed.

With XWayland disabled, a native Wayland session revealed the tone mapping
algorithm by keyboard and the OSD timeout and thumbnail-cache action by
pointer. Both Linux sessions kept the video paused and exited normally.
Native macOS interaction and matched IINA search visuals remain open.

- Linux application SHA-256 `2c703d3a6b494ebb7b69d405f5faa089b91855c0a496f3626dc01707962a7888`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Dismissing Settings search results (2026-12-01)

The pinned default Settings window uses a transient result popover. Riina
now dismisses its results after a press outside the field and the list,
when focus leaves the search, or when the Settings window loses activation.
The same outside press continues through normal Settings input handling.
The field keeps its query. Down Arrow runs it again and selects the first
result. Escape clears the text and closing Settings resets the search.

The 25 focused Settings search tests passed. The new regression checks
presses in the search field and results, a press outside, keyboard reopening,
Tab, result activation and window cleanup.

The Windows source gate, strict workspace Clippy, locked workspace build,
standalone software-rendered baselines and 100 pinned libmpv tests passed.
On a private Windows desktop, a click in a blank area dismissed search.
Down Arrow reopened the results, pointer activation
revealed the proxy input, and Escape cleared the query. A click on Audio
selected the page and dismissed the list in the same click. The test player
exited normally.

- Windows application SHA-256 `2329be85988de9d0078cd3ddd9e8d1052a4f74681bfac26316d15ae53b23403b`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

Apple Silicon cross-target Clippy and the locked Linux x64 build passed.
On isolated X11 and native Wayland desktops, a blank-area press dismissed
the popover and retained the HTTP proxy query. Down Arrow reopened the
results and activating the result exposed the HTTP proxy input. The X11
run also verified dismissal when the player regained window focus. Both
sessions used a paused local fixture and exited normally.

- Linux application SHA-256 `f970409f71ae0410b4d428006470c92ca37a4781ec2ab61bd22e6d9024228d29`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

The pinned single-click preview with the list left open and double-click
confirmation remain follow-up work. Riina currently reveals the selected
row and closes the list on activation.

### Previewing Settings search results (2026-12-01)

The pinned Settings window reveals a result when its row is selected and
closes the list on double-click. Riina's single-click preview keeps the query,
list and selected result through a page change. Double-click, Return and the
accessible activation confirm the result through the same reveal route.

The software-rendered regression clicked Video and Audio results from the
same query, checked the selected row and outline after each preview, and
confirmed the Audio result by double-click. It also checked that the query
survived confirmation.

A Windows desktop trace at 300% scaling showed Winit reporting inactive
while the Settings HWND still held Win32 keyboard focus and activation.
The 50 ms focus check rereads the native state while they disagree. The
regression covers a brief deactivation followed by restoration and a
sustained Winit deactivation before native keyboard focus also leaves.

The locked Windows workspace build passed. On the private desktop at 300%,
the same query stayed open across Video and Audio previews. A double-click
confirmed Audio and kept the query. Down Arrow reopened the same list, and
clicking a blank area closed it. The player exited normally. The pointer
observer retains the most recent motion position for button events, matching
the toolkit's position handling.

The Windows source gate, strict workspace Clippy, standalone visual suite
and 100 pinned libmpv tests passed. Apple Silicon cross-target Clippy passed.

- Windows application SHA-256 `7f46763419bf693c1a4746b5a7a0bafe5b715c0a0c12edf4b4d809eaa588d184`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The locked Linux x64 build passed. X11 and native Wayland both previewed
Video and Audio from one result list, confirmed Audio by double-click and
kept the query. X11 also reopened search and dismissed it when the player
regained focus. Both sessions kept the test media paused and exited normally.
Matched IINA search visuals and native macOS interaction remain open.

- Linux application SHA-256 `83fb8c774a438cc81a64747a9d31e6c34c3fb4b2f06a4f45cb251f213e1e0bb7`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Searching Settings choice labels (2026-12-01)

Settings search uses 38 displayed choice lists for 33 controls on eight
pages. Fixed choices share their localized labels with the rendered rows.
Search also reads the current catalogs supplied by the app, including subtitle
encodings, subtitle providers, audio drivers and tone-mapping algorithms.
A query can combine the control title with terms from one choice. Selecting
the result still reveals the control and leaves its value available for editing.

The regression checks every choice list against its target. It searches for
Reset speed in English and Russian, then narrows the query to the right-click
control and verifies its previous value after reveal. It checks that Reset
speed and A-B loop stay distinct, and that search picks up changes to the
tone-mapping list in an already connected window.

On a private Windows desktop, Reset speed returned the double-, middle- and
right-click controls. BT.2390 revealed the tone-mapping algorithm, and Thai
revealed Default encoding. The player exited normally.

- Windows application SHA-256 `3ca2b4a83b3beb3e7a49c1b3b8d2109727bc3d53935bea4a80763c660dc33c40`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The locked Linux x64 build passed. X11 exercised those searches plus
0.5x video size, which revealed Resize window to. Native Wayland covered
the mouse action and Default encoding. Captures showed Pause/Resume, Auto
tone mapping and Auto detect still selected after their result was revealed.
Both sessions kept the test media paused and exited normally.

- Linux application SHA-256 `56a04b95aa9d63b23b4789abe65f3542e2975ac8aa863ea88a6407ead2bbed33`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

The Windows source gate, strict workspace Clippy, locked workspace build,
standalone visual suite and 100 pinned libmpv tests passed. Apple Silicon
cross-target Clippy passed. Native macOS testing remains open.

### Settings search result hierarchy (2026-12-01)

The result list shows the immediate parent of a nested control. If several
levels match, their results appear in ancestor order. A child can also match
by itself and still shows its parent. The section badge uses the localized
section or page title. The OSD suppression and subtitle auto-load Advanced
disclosures are selectable results. Selecting a child opens the relevant
disclosure and reveals the control without changing its value.

The result layout uses logical heights of 38 for page headings, 25 for
standalone controls and 46 for nested controls, based on the pinned Settings
window. The keyboard regression navigates past the first viewport and checks
that the full selected result is visible. The search suite also checks the
three levels of tone-mapping results, localized parent captions and the
outline for all 116 index entries in a 600 × 480 window.

A private Windows desktop at 300% scale confirmed the order and relative
heights of all four tone-mapping rows. Windows UI Automation reported the
algorithm as the parameter's parent. Double-clicking the parameter or the
OSD Seek result closed the results and revealed its control. The player
exited normally.

- Windows application SHA-256 `482e21a450a76b17f3b9ace6ffdd10ceb97fabcefc85d1f0f101fb1da237f31e`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

After the locked Linux x64 build, isolated X11 and native Wayland sessions
confirmed the same row order, adjacent bounds and double-click reveal for
the tone-mapping parameter and OSD Seek. Full-desktop captures showed badges,
parent captions and inset arrows on both backends. Both sessions kept the
fixture paused and exited normally.

- Linux application SHA-256 `546af4befe4a56aaa12d58a4fa9342b22d797924c34a7011bce50b8393b79188`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

The Windows source gate, locked workspace build, standalone software pixel
comparison and all 100 pinned libmpv tests passed. The popup baseline shows
both result heights in one group. Apple Silicon cross-target Clippy passed.
Native macOS testing and a matched IINA search-popup capture remain open.

### Searching Settings help and individual controls (2026-12-01)

Settings search indexes 25 visible descriptions for 19 controls on six
pages. The descriptions come from the same localized strings used by the
Settings pages. A query can combine a control name with terms from one of
its descriptions. Terms from different descriptions do not combine into a
match. The search also reads the current audio output device choices.

Each of the five passthrough codec switches is indexed beneath S/PDIF
output. Subtitle color and shadow have separate targets, as do the blur and
font-spacing fields under Other styles and both position switches. The
outline regression exercises all 127 targets in a 600 × 480 Settings window.

A private Windows desktop at 300% scale also found the cache restart field
from “reenters buffering.” The decoder description and the DTS-HD and font
spacing searches all reached their controls. UI Automation confirmed that
DTS-HD stayed off and spacing stayed at zero. The player exited normally.

- Windows application SHA-256 `7cdd558e78ac82334702f2d86d5d0ed58694bd25e248533c9ae2dd9c0548d536`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

Isolated Linux X11 and native Wayland sessions used the locked x64 build.
Searching for “double the memory,” “dts hd,” and “font spacing” revealed
the decoder options, the DTS-HD switch and the spacing field. The captures
showed the DTS-HD switch unchecked and font spacing at zero after reveal.
Both sessions exited normally.

- Linux application SHA-256 `910c61502041f122b507ffaed60f9e5180cd198b1832b708e412f51447e796b6`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

The Windows source gate, locked workspace build, standalone pixel suite,
and all 100 pinned libmpv tests passed. Apple Silicon cross-target Clippy
passed. Native macOS testing remains open.

REF-13c shows one swatch in IINA's Color row and a separate Shadow swatch.
That Riina revision also showed a Background swatch in the Color row that
shared the Shadow value.

### Subtitle text and position layout (2026-12-01)

Using REF-13c and REF-13d, the Text Subtitles panel now places the font
picker, size, bold and italic together. Color, Border and Shadow each have
their own row and swatch. The other style controls retain their disclosure.
Position has a row each for Align, Margin and Vertical position, followed by
separate cards for scaling and letterbox display. The stepper advances
through whole positions within the 0–150 range.
The first Linux playback run found that saved preferences still rejected
positions above 100. The pinned Settings source and libmpv both accept 150.
Preferences validation, typed commands and mpv observations now read one
shared range, and the core regression accepts 101 and 150.

The compact Settings regression checks the field bounds, verifies the
separate color controls, and exercises the stepper at both limits. The
search regression reveals all 128 targets, including the independent Align
and Margin rows. The software visual fixture includes expanded styles and
the position section. Its 750 × 670 frame places the left edges of the
Font, Color, Border Style, Border, Shadow, Align, Margin and Vertical position
captions within one pixel of each other. REF-13c and REF-13d are 1424 × 1224
images with unrecorded display scale.

A private Windows desktop at 300% scale confirmed the font, alignment and
margin rows through UI Automation. Search revealed the font and margin
controls. The accessible Shadow swatch was present, and the extra Background
swatch was gone. Clicking the stepper changed the position from 100 to 101
and back. The player exited normally.

- Windows application SHA-256 `6a19a13964920fbe4639332d96d3f868a358e0e2acc3ab59a19ca910fa3e3892`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The locked Linux x64 build ran in isolated X11 and native Wayland sessions.
Both confirmed the font and alignment rows at 600 × 480 and revealed the
font and margin controls through search. Clicking the stepper changed the
live mpv position from 100 to 101 and back. Both players exited normally.
Full-desktop captures showed the grouped controls and their search outlines.

- Linux application SHA-256 `9d7d40af27a438a447a3d57ed8abb4ae2e97de3b7e5a0d11a3d74a23cfa0a26c`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

The Windows source gate, locked workspace build, standalone pixel tests and
all 100 pinned libmpv tests passed. Apple Silicon cross-target Clippy passed.
Matched typography, glyphs and native macOS runtime remain open.

### Audio hardware disclosure and ReplayGain limits (2026-12-01)

REF-12a shows decoding and output in separate cards, a wide preferred-device
selector and a collapsed S/PDIF summary. The Audio page now uses that
structure. The receiver warning and description stay visible when the
disclosure is closed. Search indexes both descriptions and opens the
disclosure for individual codecs. The later section headings move with the
Hardware card, and collapsing the disclosure preserves the codec settings.

The pinned IINA and libmpv ranges are −150 to 150 dB for ReplayGain preamp
and −200 to 60 dB for fallback. Riina previously accepted a smaller range.
The portable validator now accepts the source limits for stored values and
live changes. The Audio form disables the preamp and clipping controls
while ReplayGain is off and leaves fallback available.

The compact Settings regression checks the driver and device bounds,
opens the disclosure through search, edits a codec and preserves that
edit across collapse. It also checks the Volume scroll target and
ReplayGain clipping availability. Two 750 × 670 software snapshots cover
the collapsed and expanded hardware layouts.

The locked Linux x64 build ran in isolated X11 and native Wayland sessions.
Both confirmed the separate driver and device control bounds at 600 × 480.
Searching for “receiver supports” revealed the closed summary. Searching
for “dts hd” opened the group and outlined the switch. Libmpv reported
DTS-HD after it was selected, retained it across collapse and reopen, and
cleared it after the switch was restored. The paused players exited normally.

- Linux application SHA-256 `f69507043768ceebc06b1a3f4c1b8be600f47a828b4516be7cd1f018ed846736`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

A private Windows desktop at 300% scale confirmed the separate bounds,
the closed summary and the codec search reveal. Selecting DTS-HD, collapsing,
and reopening kept it selected. The control was restored and the player
exited normally.

- Windows application SHA-256 `69f10cea8e0afcf57d034dfe06cf02ec5e2f07b87a990f9ce29b1faa946b6dc9`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The Windows source gate, locked build, standalone pixel tests and all 100
pinned libmpv tests passed. The native audio regression applies −25.5 dB
preamp and −40 dB fallback while retaining the same paused media, position
and volume. Apple Silicon cross-target Clippy passed. Native macOS runtime,
the driver chooser's visual comparison, and passthrough with a physical
receiver remain open.

### Audio Volume and Other Settings (2026-12-01)

REF-12b, REF-12c and REF-12d informed the row and card layout. The startup
volume override and its value now share a row. The separate opt-in switch
keeps Riina's documented volume ceiling at 100% by default and 200% when
enabled. ReplayGain mode, preamp, clipping and fallback are grouped, with
fallback still editable when ReplayGain is off.

The old clipping label described the opposite of the option it controlled.
The switch now reads “Allow gain to clip”, matching libmpv's
`replaygain-clip=yes`. With it off, libmpv lowers gain to avoid clipping.
Searching for “prevent clipping” still finds the switch.

The Other section shows the three gapless device policies and their
descriptions, which are also searchable. Weak remains the default. The
preferred-language token editor has its own full-width card.

All 32 focused Settings search tests passed on Windows. The 600 × 480
widget test checked the startup field's bounds and selected all three
gapless options. The audio and subtitle autocomplete regression passed.
Apple Silicon cross-target Clippy passed for the app and its test targets.
The four Windows software visual tests passed after review of the affected
Audio frames. At 750 × 670 the Volume view shows the startup and ReplayGain
cards together. At 600 × 480 all gapless choices and the languages card
fit in the Other view.

The full Windows source gate, locked workspace build and all 100 pinned
libmpv tests passed. A private Windows desktop at 300% scale confirmed the
startup volume field's bounds and saved override, revealed the renamed
clipping switch through search, and confirmed that ReplayGain Off kept
the switch inactive. All three gapless choices saved through the native
window. The player exited normally.

- Windows application SHA-256 `b7d3f79c20029dbe27ac0ab83e76a23412492e5dabf6125e1572edc07ebceda5`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The locked Linux x64 build ran in isolated X11 and native Wayland sessions.
Both revealed clipping from its old search wording, selected Track, and
observed libmpv accept clipping on and off. Both restored ReplayGain Off,
found the gapless group by its description, and selected Strong, Disabled
and Weak. Libmpv reported each mode while the same fixture stayed paused.
The 600 × 480 Settings windows showed the complete gapless group and
language field. Both players exited normally.

- Linux application SHA-256 `284582f9c0bc8b31b8e48695becf36f0ed2763ab1815cdf3d0c135ebfca9c9bc`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

Matched typography and materials, native macOS interaction, and audible
gapless transitions on physical output devices remain open.

### Video Settings navigation, decoder and tone mapping (2026-12-01)

REF-11a through REF-11d informed the row grouping and section order.
The sidebar and search route to Decoding, Live Text where available, and
Color and HDR through one scroll page. Search outlines the requested control
within that section.

The decoder thread field steps through the integer range supported by
libmpv, including zero for automatic selection. It uses the same validated
save path as typing a value. The hardware decoder choices follow the pinned
option order. The platform-specific dedicated GPU and ICC rows keep their
existing visibility rules.

The pinned IINA Video page uses always-visible tone-mapping detail rows.
The target peak and tuning parameter now pair their fields with their
override switches. Switching tone mapping off leaves the details in place
and disables their controls. Switching it back on restores saved overrides.

All 33 focused Windows Settings tests passed. The narrow widget test checks
the section routes, both bounds of the thread stepper, the target peak field's
row alignment, and dependent controls while tone mapping is off and on.
The Windows software frames cover Decoding and Live Text at 750 × 670 and
the complete Color and HDR controls at 600 × 480.

The full Windows source gate, locked workspace build and all 100 pinned
libmpv tests passed. A private Windows desktop at 300% scale stepped the
decoder threads from automatic to one and back. The target peak field
saved 850 nits. Turning tone mapping off prevented edits to the dependent
switch, and turning it on preserved the override. Search by brightness
help revealed the peak control. The player exited normally.

- Windows application SHA-256 `605c48ccd8290b354fa52e6f1bfdec4f1a2170df7e177b8e1da3be186e18065f`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

Strict Apple Silicon cross-target Clippy passed for the app and its test
targets.

The locked Linux x64 build ran in isolated X11 and native Wayland sessions.
At 600 × 480, both found the decoder stepper through search, sent one thread
and then automatic to libmpv, and revealed the Color and HDR controls.
Both set the target peak to 400 nits, observed libmpv return to automatic
when tone mapping was off, and restored 400 nits by turning it on. Search
reached the target peak by its brightness description, and both players
closed normally with the same fixture still paused.

- Linux application SHA-256 `200d22a3ac3aa73c0dac11dc06e8221369f88d0e3a24300ef8574f74e358d8b9`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

The [source and visual evidence record](../tests/visual/windows-linux-video-settings-2026-12-01.json)
links these checks to REF-11a through REF-11d. Exact typography, the pinned
header and nested help states, native macOS interaction, and physical HDR
luminance remain open.

### Network connection settings and live edits (2026-12-01)

REF-14b shows the user agent and proxy in separate, full-width rows and the
RTSP selector at the right. The restart notice belongs to the proxy field.
Search uses the same canonical anchors in translated layouts.

Pinned IINA observes changes to the user agent and RTSP transport for open
engines. Riina publishes those changes after saving the profile. A blank
user agent leaves the running engine's effective value in place. A new
engine reads the blank preference and uses its default. Proxy changes are
saved for engine startup.

The Windows workspace library tests passed. The connection transaction
regression verifies publication after saving and restores both fields after
a failed write. The profile test checks delivery to the originating and
peer engines, profile isolation, and retry after a full queue. A newer
agent supersedes the earlier pending value while transport and unrelated
form drafts are retained.

A separate idle-client probe of the pinned Windows engine used a loopback
RTSP fixture. The engine offered `RTP/AVP/TCP` and `RTP/AVP/UDP` in SETUP
for their corresponding live settings. The fixture stopped before media
delivery.

A second isolated libmpv session used a startup HTTP proxy on loopback.
The proxy received the absolute request URL and returned the five-second
media fixture. This checks engine startup and proxy routing. The desktop
probe checks saving the proxy preference separately.

The Windows software frames cover the initial Network page and the
connection section at 600 × 480. Strict Apple Silicon cross-target Clippy
passed for the app and its test targets.

The full Windows source gate and all 100 pinned libmpv tests passed. The
local HTTP media test verifies the exact header sent after the live
User-Agent command, confirms the UDP transport option, and confirms that
clearing the agent leaves the running engine's header in place.

The locked Windows workspace build passed. A private desktop at 300%
scale confirmed the two full-width fields, saved and cleared the user
agent, selected UDP, and saved the proxy. Its restart text led to the
proxy field through search. After closing that player, a second private
instance opened the local media through the proxy from the saved profile.
Both instances exited normally.

- Windows application SHA-256 `0b13752e207a5a239fb50167bfbfa4647eb590334b8111b0148a183284d75781`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The locked Linux x64 build ran in isolated X11 and native Wayland sessions.
At 600 × 480, both revealed the user-agent and transport controls through
search and updated the open engine to the test agent and UDP. Clearing
the field saved a blank user agent while libmpv retained its effective
value. The same fixture stayed paused and both players exited normally.

- Linux application SHA-256 `0ff99fb55cb84cf7b3de410a28c39d6db0f2c8893ee66f4e2cc858aedbe444be`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

The [source and visual evidence record](../tests/visual/windows-linux-network-connection-2026-12-01.json)
links these checks to REF-14b. Authenticated proxy use, RTSP media delivery,
native macOS interaction, and matched visual details remain open.

### Network cache limits and step controls (2026-12-01)

REF-14a shows a compact Cache card with three number fields and a step
control beside each. Riina groups the fields and restart help in the same
card. The cache toggle disables the number controls and the initial buffer
switch. The buffering and seeking indicators remain independent settings.

The pinned IINA editor allows fractional seconds for buffer wait and whole
numbers for prefetch and size. Riina keeps prefetch seconds and KiB as
integers through saving and command construction. The maximums are the
engine's single-precision wait limit, IINA's signed 64-bit prefetch limit,
and libmpv's 2^62-byte limit on supported 64-bit targets. Existing saved
whole values written with a decimal point still load. The maximum wait
survives a save and reload despite rounding in the JSON reader.

The full Windows source gate and 101 pinned Windows libmpv tests passed. The new
native test checks startup limits on an idle player, then changes all
three numbers live and reads them back. It confirms the KiB-to-byte
conversion without opening media at the maximum cache size. The app
transaction regression exercises a fractional wait, exact integer steps,
the zero boundary, and controls disabled by the master switch.

A separate loopback HTTP probe used the pinned Windows engine with null
output and a generated 20-second WAV. With an initial cache wait of six
seconds, playback stayed paused with 4.69 seconds buffered and began after
the server released more data. A second stall paused at 7.94 seconds.
The position held while the server withheld data, and playback advanced
again after the refill.

The locked Windows workspace build passed. An isolated Settings session
at 300% scale reached each cache field through search. All three step
buttons changed the saved profile and running libmpv options. Entering a
fractional KiB value reverted the field and preserved the native value.
The master switch disabled the editor and step button while the seeking
indicator remained editable. The fixture stayed paused and the player
exited normally.

The Windows software comparison separately covers the initial Network
page at 750 × 670 and the revealed connection section at 600 × 480.

The Linux x86-64 build passed in isolated X11 and native Wayland sessions
with a 600 × 480 Settings window. Search reached each cache field. The
steppers updated libmpv, a fractional KiB value was rejected, and the
seeking indicator remained editable with caching off. Both paused
fixtures closed normally. At this width, the last line of the restart
explanation was partly clipped. The Apple Silicon cross-target
Clippy check passed.

The [source and visual evidence record](../tests/visual/network-cache-2026-12-01.json)
links these checks to REF-14a. Broader stream timing, cache changes across
simultaneous players, native macOS and matched interface details remain
open.

### Saving cache edits across open players (2026-12-01)

IINA v1.5.0 registers its cache preferences per player and sends the option
whose preference changed. Riina now sends only the edited cache options.
After the profile is saved, the application's other players using that
profile adopt those fields. The buffering and seeking indicators update
on their own and need no engine command.

The Windows library tests passed. The profile test covers a busy peer,
several pending edits, an unrelated draft in the peer's Settings window,
and an independent profile. A newer local edit suppresses the older
pending value for that option. The peer still receives the other
pending option.

The pinned-engine test read back the startup limits and live cache
values. It then set a separate prefetch duration through libmpv and
confirmed that a later wait edit preserved that running value.
The full pinned-libmpv suite passed all 101 tests.


The Windows workspace build passed. On a private desktop at 300%,
two players loaded separate paused fixtures from the same profile.
One Settings edit changed both engines' waits from one second to 2.5
seconds. Their prefetch durations stayed at 41 and 42 seconds,
respectively. Reopening Settings from the second player showed the
saved wait, and both windows closed normally.

The strict Apple Silicon cross-target check passed, including the
app-owned Settings publication path. Native macOS runtime verification
remains open.

- Windows application SHA-256 `45ad2a95d7d8790ad75bf64445f25d5914cc2b76925d6ab04c2af115f09b6492`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Wrapped cache explanations in narrow Settings (2026-12-01)

The cache card now measures the wrapped explanation and places the later
rows below it. A narrower viewport can add a line without covering the
default hint or the next row. Resizing while a lower Network subsection
is selected keeps that subsection in place.

The 600 × 480 Windows software frame shows the full restart explanation.
Resizing from 750 × 670 while viewing Connection changed eight scrollbar
pixels in its 600 × 480 comparison. The existing wide Network frame
matched. [Narrow Cache frame](../tests/visual/headless/windows/settings-network-cache.png)

The combined revision passed the full Windows source gate and the locked
workspace build. On a private Windows desktop at 300%, both paused players
adopted the 2.5-second wait, kept prefetch at 41 and 42 seconds respectively,
and closed normally. Reopening Settings from the second player showed the
saved wait.

The locked Linux x86-64 application build passed. Isolated X11 and native
Wayland sessions each confirmed the same two-player cache edit. The
600 × 480 Settings captures show the whole buffer-wait explanation and
the default value. Both sessions exited normally.

- Windows application SHA-256 `3900fc3e65fcf6927e9b556b3e4cab2f338b427545cd34703a1a16f72743e5d0`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `b0de0ecd5e5ebd049f626db3d28eb09449816f58c73bfe9ca443b7a39c241bb2`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Online Videos settings and helper restart (2026-12-01)

The built-in extractor switch shows the saved value. The Online Media
plugin takes precedence when enabled, and the engine keeps its built-in
extractor off in that state. Raw arguments still publish to the engine.
The helper folder is applied before engine startup. The profile tests
cover plugin precedence, restarting for a folder change, and recovery
from an invalid folder path without discarding unrelated preferences.

The Online Videos revision passed the full Windows source gate and the
locked app build. At 300% scale on a private Windows desktop, Settings
search revealed both fields, the switch, and its help button. The switch
disabled both fields and restored them when re-enabled. Restarting
Riina read the saved folder, selected
the helper from a directory containing spaces, and passed the saved raw
option. The helper returned a 12-second loopback video, which the app
decoded and played. Both Windows instances closed normally.

All four Windows software visual tests passed, including the narrow
Online Videos and Connection comparisons. The locked Linux x86-64 app
build passed. In isolated X11 and native Wayland sessions at 600 × 480,
Settings search revealed the same controls and saved both values. After
restart the helper received the raw option and supplied the loopback
video. The video was visible and its playhead advanced. Both instances
in each session closed normally. A separate Linux null-output probe
exercised the same engine and helper.

Native macOS interaction, external service compatibility, and a matched
IINA comparison remain open.

- [Narrow Online Videos frame](../tests/visual/headless/windows/settings-network-online-videos.png)
- Windows application SHA-256 `f05180ce90b74e50aa41e9f8b5275afe4f37756529d534c26fabe85fdea69c0a`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `94428b60275388dffd32f573d90b8c1dd1de08394a720861d9b327903eb0edc2`
- Linux Lua-enabled libmpv SHA-256 `4b4c5d73705aab8628c89653e0000eb68d774a5290ff93efc0ca1222f1e0fd87`

### Control choices and seek sensitivity (2026-12-01)

The double-click menu offers IINA's six actions. Middle-click retains all
seven actions. The form translates each filtered index back to the same
playback action when saving and reading the setting. The Control search
uses the corresponding option list for each click.

The Control page follows the Trackpad and Mouse grouping in REF-15a and
REF-15c. The lower card has the seek description and three sliders that
use four discrete settings. The narrow screenshot keeps all three sliders
in view when search reveals the sensitivity group.

All 111 Windows interaction tests passed. The four Windows software visual
tests passed after the Control frame updates and the asset provenance check.
The locked Windows build passed. On a private desktop at 300%, Settings
search revealed the double-click and seek controls. The saved profile
contained Reset speed, Exact seek, and the fourth sensitivity step after
keyboard input. Both player windows closed normally.

The matched macOS rendering, gesture hardware, and first-click behavior
remain separate acceptance work.

- [Control page at 750 × 670](../tests/visual/headless/windows/settings-control.png)
- [Seek controls at 600 × 480](../tests/visual/headless/windows/settings-control-seek.png)
- Windows application SHA-256 `ede7c7f25487d8cc3ad6a57f4828b16aa7e0f0f88358410e115bb04deb823c6a`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Saved Control changes in open players (2026-12-01)

IINA reads the shared pointer and scroll preferences when processing
input. A saved Riina edit now updates the live controls and the Settings
form of each player using that profile. Each edit carries the fields
that changed. The profile path selects the receiving players.

Strict Apple Silicon cross-target Clippy passed for the app and its test
targets. This covers the application-owned Settings commit path. Native
macOS input and multi-player interaction still need a desktop check.

The full Windows source gate and the locked workspace build passed.
The profile regression checks delivery to players using the same profile,
isolation of a different profile, and preservation of an unrelated value
in the receiving Settings form.

At 300% scale on a private Windows desktop, two paused players began at
1.25× and 1.5×. The first player's Settings saved Reset speed for double
click. Double-clicking the video in each player returned its engine to 1×
and left playback paused. Both player windows closed normally.

- Windows application SHA-256 `71cf29b2458f136dcd77969e6e185187dece4d1a8366973d9e11b9bd30c72d2d`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The locked Linux x86-64 app build passed. Isolated X11 and native Wayland
sessions repeated the two-player workflow with the existing libmpv.
Searching Settings at 600 × 480 reached both choices and the first
sensitivity slider. Each player retained its own speed until its video
received a double click. The gesture set that engine to 1× and left it
paused. Both players closed normally in each session.

- Linux application SHA-256 `cfdf1913865faec4f244d997bc3f1e432dbf9851866aab426a79657b89cda6c0`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Trackpad and Mouse navigation in Control Settings (2026-12-01)

The Control sidebar shows Trackpad and Mouse. Both rows scroll the same
page. The selection follows which part of the page is in view and shows
Mouse when search reveals the lower seek controls. The Windows interaction
batch passed all 112 tests, including both sidebar actions and scrolling
at 600 × 480 and 750 × 670. All four Windows software visual tests passed
with the updated Control frames. [Control evidence record](../tests/visual/control-settings-2026-12-01.json)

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

### Log Viewer initial and live follow (2026-12-01)

On an isolated Windows desktop with commit `881c5f0e`, the shared viewer
opened at the last of 98 seeded mpv records. Home revealed the first
record. Appending another record kept that earlier viewport in place.
Follow Latest reached the newest record and kept the next append visible.
The fixture stayed paused and the viewer and player closed normally.

- Windows application SHA-256 `9b6e002b6eb4a26cd45aee6eaf4407c21d27d6821d69cbf6addc4bd7554f5653`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The headless application test opens the same viewer with wrapped rows
and verifies the last row's alignment before navigation and after an
append. The full Windows workspace gate passed, including localized
Advanced Settings search, accessible help and the visual regressions.
Native macOS and Wayland behavior remain open.

### Log Viewer native save destinations (2026-12-01)

The locked Windows workspace build passed at `bf817437e82f`. On an isolated
Windows desktop, both Log Viewer commands used the native save dialog
owned by the viewer. Save All wrote the selected `all.log` and included a
record appended while its dialog was open. Save Filtered wrote the selected
`filtered logs.txt`, included its late matching record and excluded the
unrelated records. The path reported in the footer matched the file on disk
for both exports. Playback stayed paused and the player closed normally.

The Advanced Settings folder chooser repeated the long path, cancellation
and restart workflow on the same build. Both players closed normally.
The full Windows workspace gate passed, including strict Clippy and the
shared save-dialog callers.

- Windows application SHA-256 `c3ed38f66ff6a6b8ebfcd74142c852d2a65f09e561b2e776796b2451739cd3d0`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The locked Linux x86-64 build passed. An isolated X11 session used file
chooser portal responses for the config folder and both log exports. The
folder selection saved a path containing spaces and left its switch off.
The Log Viewer opened at the newest entry. Scrolling up kept the older
viewport in place during an append, and Follow Latest revealed the next
append. Save All included the oldest seeded record and its late append.
Save Filtered wrote exactly the three matching records, including the
record appended while choosing its destination. Playback stayed paused
and the player closed normally.

- Linux application SHA-256 `8ce742dba88ee6ca11c30ec4a78077da058c658e97000bcf879bb483b3beda67`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

The same Linux binary passed the Log Viewer workflow in an isolated native
Wayland session with XWayland disabled. Home reached the older records,
which stayed in view during an append, and Follow Latest returned to the
newest entry. Both file chooser responses produced the matching exports
with records appended during the chooser. Playback stayed paused and the
viewer and player closed normally. The Save Filtered popup was activated
with a pointer and then with Down Arrow and Enter in a separate run. Its
menu item could not be activated through the accessibility tree in this session.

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

### Long captions in playback, Welcome and History (2026-12-01)

The player title, playback feedback, Welcome and Playback History share the
caption fitter used by the playlist and track selectors. Long titles keep
both ends, including filename suffixes where space permits. History still
offers the full title on hover. Playback feedback sizes its card from the
original message before shortening the displayed text.

The Windows workspace gate passed 1,329 Rust tests. The grouped checks
cover a 2,048-entry History outline, its full-title tooltip, grapheme-aware
fitting in three windows, and stable feedback width with a long detail line.
Software renders confirmed the ellipsis in Welcome, both History widths,
the player title, and the two lines of playback feedback.

The isolated Windows app exposed the full Resume and recent-file captions
to UI Automation. Invoking Resume opened the selected file paused. History
exposed the full title before and after narrowing, and the player closed
normally. The native window captures showed frame chrome alone. Native
caption rendering and matched IINA comparisons remain open.

- Windows application SHA-256 `39f1458f4ae2e5207fc4aa523af753b17487a1caadb8f8e6b44d44c81a412174`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Wayland Log Viewer save options (2026-12-01)

The Log Viewer chooses its save menu when the user opens it. On Wayland,
the native window is available by then and Save Filtered can appear in the
viewer's accessibility tree.

An isolated native Wayland session with XWayland disabled verified this
workflow on candidate `00272a63`. The viewer opened at the newest entry,
held the older viewport during an append, and returned to the newest entry
with Follow Latest. Save All included its late append. Escape from the
save menu returned focus to the options button. Enter reopened the menu,
and the accessibility action for Save Filtered wrote exactly the three
matching records, including the late append. The footer reported the
chosen path. The clip stayed paused and the process exited normally.
In a second session the same binary also exported those records when Enter
selected Save Filtered from the open menu.
AT-SPI reported focus on the viewer frame while the menu was open.

- Linux application SHA-256 `1a1d4e46a157b9d266605b9cae4f7505df55a0600ced2ab2fcf2452500131f91`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Localized playback feedback (2026-12-01)

Playback formats confirmed changes through the receiving player's translation
catalog when it shows the message. Media names stay intact. The same catalog
provides screenshot and subtitle-save confirmation labels.

The Windows workspace gate passed formatting, strict Clippy and 1,325 Rust tests.
The headless check prepared a subtitle-delay message before selecting Russian and
Arabic. It checked the words and substituted values in both languages and sent
a chapter caption containing literal braces to the player's OSD text state. The same
gate verified that the Wayland inline export menu exposes Save Filtered and
returns focus to its options button in the widget test.

An isolated native Wayland session with XWayland disabled reproduced the
filtered log export on the same application source. The export held exactly
three matching records, including the record appended while the picker was
open. Separate Russian and Arabic sessions showed the volume at 67 and updated
the audio delay to −1.25 seconds while the same clip stayed paused. The desktop
captures showed both volume labels and the Arabic delay value. In the 320-point
player, the Russian delay label elided the numeric value. All three test
processes closed normally.

- Linux application SHA-256 `84ec5a69c50900342c23c17214ec874e8797444210b1ed4d1875e29c9c2b61b1`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Regional feedback and media-open alerts (2026-12-01)

Audio and subtitle delays, subtitle position and subtitle scale share the
regional number formatter with playback speed. Media-open alerts use the same
translated text in the native Windows and macOS dialogs and the Linux window.
The system and the playback engine still supply their own diagnostic details.
The video-filter warning explains the memory cost of Auto (Copy) and sizes
its buttons from the chosen language's label widths.

The full Windows gate passed strict Clippy and 1,326 Rust tests. The headless
media-open test verified Russian and Arabic warning text and preserved a
filename with literal braces. The formatter test verified six-decimal round
trips, including decimal and grouping symbols and Arabic digits. A catalog
scan found Russian and Arabic translations for all 1,117 marked Slint strings
it scanned. These checks cover message projection and the catalogs. Native
dialog rendering is tracked separately.

### Narrow feedback and localized Wayland dialogs (2026-12-01)

The locked Linux x64 build at `7e0783f4` ran on an isolated native Wayland
desktop with XWayland disabled. The 320-point player showed all the delay
digits, including `1,25` in Russian and `١٫٢٥` in Arabic. The Russian
caption wrapped onto a second line with the progress bar below it. The
wrapped card overlapped the visible floating transport in this state.

The file picker received the player's Wayland parent and returned an empty
folder. The media-open alert showed translated copy and Return dismissed it.
The decoder warning's buttons fit without clipping in the inspected frames.
The client widths were 617 points in Russian and 460 in Arabic. Escape kept
Auto and the filter chain unchanged. Reopening the dialog and selecting
Auto (Copy) with the keyboard saved the setting and applied Mirror. Both
clips stayed paused and both test processes closed normally.

- Linux application SHA-256 `9ed343cc3f9289679fcfeabfc85f29155a3fced628b7b8a7aef47ff8e4fab39f`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

The Windows gate for the wrapped feedback and shared text prompts passed all
1,328 workspace tests, including the software pixel comparisons. A headless
player checked that the Russian delay wraps above its progress bar at narrow
width and fits on one line after widening. At 285 × 160, the playlist URL
prompt kept its buttons within the window, displayed the error in Russian,
cleared the message on edit, and accepted keyboard cancellation and submission.
Separate Russian and Arabic software renders showed the prompt, its error,
and both actions at the same size.

A private Windows desktop used the native playlist Add menu and entered a
malformed address through UI Automation. The field exposed the validation
message through FullDescription and the paused playlist kept its only entry.
Cancel closed the prompt. Reopening it and submitting the test URL appended
that exact reference while keeping the original clip paused. The test player
closed normally.

- Windows application SHA-256 `cf405e4cf13ab59ca717efe0d522a06d2e555abe82c3eed958019534b3d59aa2`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Wrapped feedback and transport clearance (2026-12-01)

The full Windows gate passed strict Clippy and 1,328 workspace tests, including
the software pixel comparisons. The narrow player regression checked the
wrapped audio-delay caption and progress bar against the controller bounds
in floating, top and bottom positions.

The locked Linux x64 build at `8d4ae6d3` ran with XWayland disabled. The
320 × 180 player displayed the full Russian delay value and kept the caption
and progress bar clear of the transport in all three controller positions.
The wrapped card appeared below the top controller and above the floating
and bottom controllers. The desktop captures showed the paused video frame
and the complete transport. The test processes closed normally.

On the same build, the Russian and Arabic playlist prompts showed validation
for a malformed address and supported cancellation and reopening. With a custom
`m` shortcut bound to Mirror, typing a valid URL dropped the `m` in both
languages. The playlist confirmed the truncated address.

- Linux application SHA-256 `1b687d1d89a8e301a717a0cdbc36f427c7841575efffb0356af7a340f59dc55e`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Typing into localized playlist prompts (2026-12-01)

The locked Linux x64 build at `5f68e94b` accepted the full test URL in Russian
and Arabic on native Wayland with XWayland disabled. The active input profile
bound `m` to Mirror. After an invalid entry, Escape closed the prompt and
preserved the paused clip. Reopening the prompt and typing the URL followed
by Tab and Return appended `http://127.0.0.1:9/localized-prompt` exactly in
both languages. The original media remained paused.

- Linux application SHA-256 `b7bd7c6f6f26fcd96486b0a3e0f16478a387dacfbc9bf0a7e2bb9953b4a99ddb`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Native slider wheel preferences (2026-12-01)

Two isolated profiles ran on the same locked Linux build and paused fixture
with XWayland disabled. The probe found the main player's volume and timeline
sliders through AT-SPI and sent wheel input at their centers. With default
settings it changed the volume from 53 to 59 and the position from 2 to 5
seconds. With both slider wheel preferences disabled, the same gestures kept
the values at 53 and 2. Pointer clicks still changed both sliders, the clip
remained paused, and each exact test process closed normally.

### Localized screenshot preview actions (2026-12-01)

The same Linux build captured a PNG from the paused video using the player
shortcut. At 320 × 180 the preview showed its localized heading and exposed
all three actions through AT-SPI. The Russian actions stacked and left a small
thumbnail. The Arabic actions fit on one row and left a larger thumbnail.
Each isolated Wayland process closed normally.

### Quick Settings shortcut collision (2026-12-01)

The same Wayland build exposed the custom speed field through AT-SPI and
reported it as the focused entry. With `2` bound to Mirror, typing `1,25`
applied the native mirror filter and sent a speed of `1,5` to the engine.
The modified profile shortcut Ctrl+9 still resized the player from 920 to
320 points with the entry focused. The fixture remained paused.

### Native Wayland A-B loop marker drag (2026-12-01)

The same locked Linux build and paused clip ran on native Wayland with
XWayland disabled. The loop marker sliders and main playhead were located
through AT-SPI. Dragging B from the shared A/B position at 3.6 seconds took
it through the 1-second playhead to 0.470 seconds in the main player and
0.466 in Music Mode. A, the playhead, and the pause state stayed in place.
When A, B and the playhead overlapped, dragging moved the playhead to about
2.2 seconds and left both loop endpoints at 1 second in both modes. The app
returned from Music Mode and the exact process closed normally.

### Quick Settings text ownership and compact preview spacing (2026-12-01)

On the locked Linux build at `f08772b6`, typing `1,25` into the Russian speed
field sent 1.25× to the engine and left the filter chain empty. Ctrl+9 still
resized the player from 920 to 320 points with the field focused. The fixture
stayed paused and the process exited normally.

In the 320 × 180 Russian screenshot test, Delete, Edit and Reveal fit in
one row. Their native accessibility bounds were 77, 87 and 85 points wide.
The saved image remained a complete PNG. The desktop capture showed the
larger thumbnail and all three action labels, and the process exited normally.
The Arabic preview also exposed the three actions in one row, saved a complete
PNG and closed normally after the check.

The full Windows workspace gate passed, including strict Clippy and 1,329
Rust tests. The shared player regressions exercised active menu accelerators
before and after the playlist prompt and numeric field. While focused, each
field accepted its text shortcut as input. The widget check also exercised a
modified command while the numeric draft stayed open. The screenshot action
bounds and software-rendered player and Settings comparisons passed.
All 101 pinned Windows native engine tests passed using the existing DLL.

- Linux application SHA-256 `2157e9efe0e5609a9ded855cd6b31f5da68e1ee31e5dacf2f83ea512614ed78c`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Floating controller reference replay on Wayland (2026-12-01)

The same build opened the REF-20 test GIF on a 2940 × 1898 Wayland output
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

### Timeline thumbnail source switches and cache reuse (2026-12-01)

The locked Linux build at `f08772b6` opened two synthetic clips in an
isolated Wayland playlist. Hovering over the paused first clip showed its
orange thumbnail. Next Media switched to the second clip, where the preview
showed the green frame while the main video kept its red opening frame.
Previous Media returned to the first clip and refreshed the existing cache
manifest timestamp while preserving its bytes. Each hover kept the main
playhead at 0.0 seconds, and the process closed normally.

The 320-point captures also showed the ordinary playback notification sitting
above part of the preview. The pinned window adds the preview after passive
feedback and suppresses it when the pointer lies over the feedback card.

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
(52, 199, 89) on Wayland. These are measurements of one green frame. Bright,
dark and detailed video need separate comparisons before changing the tint.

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

### Timeline preview and playback notification overlap (2026-12-01)

Two locked Linux builds opened the same colored fixture on the same isolated
Wayland output. The paused player settled at 285 × 160 logical points. With the
pointer at the same spot near the right of the timeline, the check captured
the default frame, the hover preview alone, the speed notification alone and
both surfaces together. The clip stayed paused at its original playhead.

The comparison found 111 pixels around the time caption affected by both
surfaces. In the baseline at `ed698d9d`, 18 pixels in the combined capture were
closer to the caption-only colors. In the candidate at `8cc9f2c`, 109 matched
that criterion. The candidate kept the full `0:03` caption legible. The process
exited normally after each passing comparison.

The Windows widget check passed pointer coverage, movement past the card and
restoration after hiding it. The software renderer separately verified that
every sampled thumbnail pixel at the overlap retained its color. All four
tests in the software comparison binary passed.

- Linux baseline application SHA-256 `d5f9ac6f7af9dea403c8fe8d78bb8756edea94a0d368a7243617862753102418`
- Linux candidate application SHA-256 `2e23dfc702fc5234a50d690c815b73c030d65c2b26603ac83bb11494c6f857e2`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Quick Settings numeric scales (2026-12-01)

The Windows workspace gate at `f3e0d6d4` passed strict Clippy and 1,331 Rust
tests, with 115 ignored. The English software-rendered comparisons passed
with the shared delay scale for Audio and Subtitles and the regional numeric
labels for playback speed, delay and equalizer gain. The same run exercised
the fullscreen menu reveal and pointer exclusion over playback notifications.

The locked Linux build at `78d3f6a2` showed the Video, Audio and Subtitles
scales in Russian and Arabic on native Wayland. The three panes exposed
all expected values through AT-SPI in both languages. The Video captures
showed `0,25×` and `٠٫٢٥×`. Both player instances displayed the same green
frame paused at 9.75 seconds, and both exited normally.

The first Arabic Audio capture showed the Latin `dB` symbol on different
sides of the positive and negative gains. The follow-up build placed the
sign before the digits and `dB` after both signed numbers. [Native follow-up](#plugin-playback-messages-and-accessible-controls-2026-12-01)

- Linux application SHA-256 `83f1ba48302cb1261b4c5f0b38ad262a73252767f5b8ec82904d7dce3a304c0c`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Plugin playback messages and accessible controls (2026-12-01)

The Windows workspace gate passed strict Clippy and 1,334 Rust tests, with
115 ignored. The plugin host passed the manifest display name through the
notification route and reported the missing permission to JavaScript. The
player test preserved capture previews and required playback messages. The
widget regression activated Russian Mute and Arabic Unmute and checked
the Arabic transport actions in Music Mode.

The reviewed Windows software image moved the plugin message off the transport
and onto the normal playback card with its attribution. All 27,486 changed
pixels were inside the old and new card bounds. The refreshed image passed
the full software comparison with the other baselines.

A private Windows desktop invoked the same plugin menu action with playback
notifications enabled and disabled. UI Automation exposed the message and
attribution in order when enabled. The action still ran with notifications
disabled, and the message stayed hidden. Both instances kept the clip paused
at its original position and exited normally. A follow-up found that the
expired enabled message remained in UI Automation with `IsOffscreen=false`.

- Windows application SHA-256 `4a2d9e0ad7974ac84eeec2b8762119fd7f513b05b5569b4fe2736f8b74ba1053`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The locked Linux build at `a37250b9` repeated the plugin menu workflow on
native Wayland at 2× scale. The standard card showed the message and
attribution with the 1.6-second preference, then the notification pixels
cleared. A second profile invoked the plugin callback with notifications
disabled and kept the notification area unchanged. Both runs displayed the
paused green test frame at 9.75 seconds and exited normally.

In Russian and Arabic, AT-SPI exposed the translated Play button and
playback position slider. Its range action changed speed from 1× to 2×,
restored 1×, and sought the same paused clip from 9.75 to 5 seconds. The
three Quick Settings pages exposed their regional labels, and the Arabic
Audio capture showed matching sign and `dB` order for both gain endpoints.
Both localized test instances exited normally.

- Linux application SHA-256 `eb0cb351c7b59e669c7b0e0c9fadaa09cd2e56a4d4c8074f3078f8c21fdb8bec`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Notification expiry and sidebar coverage (2026-12-01)

The full Windows gate passed strict Clippy and 1,336 Rust tests, with 115
ignored. A widget regression followed playback, seek and capture cards from
hidden through visible and fading, then confirmed that all three left the
visible item tree. A second regression kept a fading sidebar over part of the
timeline and confirmed that the covered pointer gained a preview only after
the sidebar closed. The software-rendered comparisons passed.

A private Windows desktop repeated the plugin notification at the same
position in the same paused media. UI Automation exposed its message and
attribution while the card was present. After the configured timeout and
fade, the message was absent from UI Automation. The test process exited
normally.

- Windows application SHA-256 `533727f0d67f3e89a7da12853b89cec21a7b62c01ad22bce94103ae5c8d85337`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

A locked Linux build from `51412c4b`, with the same production sources,
repeated the notification on an isolated Wayland desktop. AT-SPI exposed the
message and its attribution while the card was visible. Both left the
accessibility tree after the timeout and fade, and the notification pixels
cleared. The clip stayed paused at 9.75 seconds and the process exited normally.
The native engine was reused.

- Linux application SHA-256 `423ee019fff6259a0ae190871c7055d301670d19bd7b63e4d71c507d94327475`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Plugin notifications during media startup (2026-12-01)

The Windows gate for `e6285701` passed strict Clippy and 1,338 Rust tests,
with 115 ignored. Regressions covered delivery through JavaScript microtasks,
preservation through loading observations, and retirement on file replacement.
The player and Settings software image comparisons also passed.

A private Windows desktop used a loopback media fixture that sent headers and
withheld all media bytes. UI Automation exposed the plugin's startup message
and package name before the fixture released the body. The card survived
decoding. The next local file received a fresh notification and the old message
left the accessible tree. The clip stayed paused and the process closed normally.

- Windows application SHA-256 `cdc0fa76a601823bd7f7576fbd0500a1def8b8a0d1d91a8aef9bc6e70f6347b7`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The locked Linux build from `576fa13c` used the same production sources.
On isolated Wayland, AT-SPI exposed the startup text and attribution before
the loopback fixture released media bytes. The message remained after the
stream decoded. Loading a new local file replaced the old message with the
new file's own notification, and the same process closed normally.
Full desktop captures after the compositor presented each state showed the
attributed card while the fixture body was withheld, after decoding, and on
the replacement.

- Linux application SHA-256 `d3263494d4460a03872b1685164426e1093a790c938f8679641d3368026d7e15`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Plugin event ownership through file replacement (2026-12-01)

The Windows gate for `77a3c132` passed strict Clippy and 1,338 Rust tests,
with 115 ignored. The native event bridge test kept the previous file's pause
event attached to that file when the next file started in the same snapshot.
The plugin runtime test used a package with global and player entries to
verify the generation of queued callbacks and their microtasks. The global
entry retained application-level routing. The separate null-output suite
passed all 101 cases using the retained native engine.

A private Windows desktop repeated the withheld-media check using a package
with both entries. The player notification and package attribution appeared
in UI Automation while the media body was withheld. That notice survived
decoding. The next local file received its own notice, the first notice left
the tree, and the same paused player exited normally.

- Windows application SHA-256 `897085a5c087e8aedbf08384536eea3011cdea1987eb9be07fcddddc38a6b10d`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The locked Linux build from `474ac04e` repeated the check on isolated Wayland.
The global entry initialized and the player entry displayed its attributed
notice while the loopback fixture withheld the body. AT-SPI exposed the
notice through decoding and replaced it with the next file's notice. The
process closed normally with the retained engine.

- Linux application SHA-256 `e3551b2ecc7849acfc7055237c1d6e9736c2bddca6638a54a14d51dd8b207f50`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Music Mode volume button wheel input (2026-12-01)

The focused Windows gate passed strict Clippy, all 119 player and Settings
widget tests, and all four software-rendered comparisons. The new regression
sent wheel input to both player modes. The timeline and volume slider consumed
input with their prevention settings enabled. The compact volume button
still changed volume with the slider open or closed.

The locked Wayland build from `c739805a` exercised both settings in separate
profiles. With slider wheel input allowed, volume went from 53 to 59 and the
playhead from 2 to 5 seconds in both modes. With prevention enabled, the wheel
kept those values at 53 and 2, and clicks still changed both sliders. The
Music Mode Volume and Mute buttons changed volume with either setting. The
compact button's wheel input kept the slider closed. Both instances retained
the same paused clip and exited normally.

On a private Windows desktop, UI Automation exposed the compact Volume
button after Music Mode finished sizing. One native wheel step moved volume
from 50 to 52 in both profiles and kept the slider closed. Scrolling over
the artwork opened the expanded slider. The Volume and Playback position
sliders followed their prevention settings, and scrolling over the expanded
Mute button changed volume in both profiles.

At 300% DPI, the windowed and fullscreen main players repeated both slider
settings. With logical sizing selected, the Double Size menu command gave the
320 × 180 fixture a 1920 × 1080 controls client. The fullscreen controls
client measured 3840 × 2159. All six scoped runs kept the original clip
paused and exited normally. The earlier probe combined the accessible name
and role in its name lookup. Correcting the lookup exposed the slider.

- Windows application SHA-256 `b10f6c283900f1eb6fa2c78edaeee22c33750217cb86fca78a1710a5be543c6d`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

- Linux application SHA-256 `6163b72efe132bd179171b9533f8da153b2bb6bcfba4e93727971ac6982c79af`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Quick Settings timing field formatting (2026-12-01)

The full Windows workspace gate passed strict Clippy and 1,339 Rust tests,
with 115 ignored. All 101 null-output tests passed with the same pinned engine.
The widget cases exercise submitting an equivalent value without an observation
changing. The player callback tests check the precision of the dispatched delay
and the formatting of its display text independently.

On a private Windows desktop, UI Automation populated the focused field and
the test sent Return to its player window. At an unchanged speed of 1×,
`1.0000000` displayed as `1`. Each delay field showed `0` after submitting
`0.0000` at zero delay. Further submissions changed speed to 1.25, audio delay
to 0.125 seconds, primary subtitle delay to 0.25 seconds, and secondary
subtitle delay to −0.5 seconds. The primary lane stayed at 0.25 seconds after
the secondary edit. The original MKV remained paused and the process exited
normally. The native run verified Return submission from a focused editor.

The locked Linux build at `dc9367b5` repeated the eight submissions with
Wayland keyboard input and read both drafts and accepted text through AT-SPI.
The same values reached the engine. The run stayed in fullscreen on the
original paused MKV, preserved the primary subtitle delay through the secondary
edit, and closed the exact player normally.

- Windows application SHA-256 `81a7b7474dab0f19dcd2f9d562342b77589b514480a940363b03bf0236ebf042`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `c43afb3479c434fc47d0381923c8c3618a8232ae7424342b4dd088222c2d56c5`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Compact Playback History window (2026-12-01)

The focused Windows source gate passed strict Clippy and 973 tests, with 13
ignored. The existing column-width test now checks control bounds at the
400 × 200 minimum and verifies that the view retains the preferred widths.
The localization test checks the History search control at the same size.

The private Windows desktop run reached a 400 × 200 logical client, or
1200 × 600 physical pixels at 300% DPI. The grouping, search, Clear History
and column resize controls had accessible bounds inside the window. Pointer
input switched between date and folder grouping. The search field filtered a
nonmatching query, found a clip by its parent directory and cleared the query.
Cancelling Clear History preserved the archive bytes. Closing the window saved
the compact dimensions. The original fixture remained paused and the process
exited normally.

On December 2, the locked Linux build at `9875495e` restored a saved
640 × 480 client on native Wayland. At 400 × 200, AT-SPI exposed the grouping,
search, clear and column controls inside the viewport. The run switched
grouping, filtered by an ancestor directory, used the keyboard to reveal a row
below the viewport, and cancelled Clear History. The archive stayed intact.
Closing saved the compact dimensions and preserved the two selected column
widths. The original clip stayed paused and the exact process exited normally.

- Windows application SHA-256 `341afe6defcd0e4f34cfdbafcc3a78a058f988f1fcc31426e9f65084e6a74055`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `372adb78dfaaae0a742faf57ca4e1caefaf18d7c62af41d802e4d1d84b79d797`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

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

### Music Mode window placement (2026-12-02)

The focused Windows source gate passed strict Clippy and 984 Rust tests,
with 13 ignored. The window sizing tests cover artwork offsets at four
display scales and with fractional catalog heights. The Windows tests compare
the constrained frame and client dimensions used by the native surfaces.

On a private Windows desktop at 300% DPI, the catalog held the top edge and
artwork held the bottom edge. Opening and closing both restored the original
300 × 72 client position. Separate runs against the top and bottom work-area
insets kept the controls on screen. The expanded volume still cleared the
timeline and responded to the wheel.

Changing the paused video's display aspect from 16:9 to 4:3 grew the client
from 300 × 259 to 300 × 315. The top moved upward 168 physical pixels and
the bottom stayed in place. Resetting the aspect restored the original frame.
The first aspect run reached the top clamp because the fixture started too
close to that edge. The passing run used the same binary and moved the fixture
into the work area's interior before changing the aspect. The original clip
also stayed active when artwork was toggled during playback. The exact test
process exited normally.

The locked Linux build repeated the placement checks on isolated X11. The
catalog held the top edge, the artwork held the bottom edge and the same
sequence restored the original position. Separate runs against the top and
bottom of the output stayed on screen. Changing the paused clip from 16:9 to
4:3 and back held the artwork's bottom edge at each size.

Native Wayland reached the same compact sizes, including 300 × 315 during
the aspect change and 300 × 259 after reset. The expanded volume stayed above
the timeline and accepted wheel input. Artwork changes preserved the active
clip during playback. The compositor owned placement. Both Linux processes
closed normally.

- Windows application SHA-256 `bf9df26751a3db5de98b9456fa59dd97221bdeb706ab33c60f8c004224ea363d`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `fb29463859f88173ce09e2c9c360c02df6f6b74e550772ba85b91ebe1073c830`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### AppKit plugin keyboard coordinates (2026-12-02)

Strict Clippy passed for the Apple Silicon application and all its test
targets. The adapter matches the AppKit event's window, physical key code,
press or release phase and repeat flag before reading its window coordinates.
The compiled regression covers single delivery, phase mismatches and reset.
Native keyboard delivery and a side-by-side payload comparison with pinned
IINA still need the [macOS desktop check](port-development.md).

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

### Music Mode movement between outputs (2026-12-02)

An isolated native Wayland session used two outputs at the same scale, with
logical heights of 800 and 500. The window-placement baseline above opened a
paused clip in a 300 × 559 client with artwork and the catalog visible. Moving
that window to the shorter output left its client at 300 × 559. The clip stayed
paused through the move back to the first output and the process exited normally.

The updated application used the same outputs and increased the preferred
catalog height with a desktop resize. The 300 × 587 client settled at 300 × 500
on the shorter output, then restored 300 × 587 on return. The compositor kept
the same player window. The fixture stayed paused and the process exited
normally. Both outputs ran at 1× scale.

- Linux application SHA-256 `0a2a38a3eb95030ed2fc7f4d74cd3c47332d370c925c107ee07b43b4c4a9b883`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

The same build moved an expanded client between an 800-point output at 1× and
a 500-point output at 2×, with the toolkit's native scale enabled. The client
shrank from 300 × 587 to 300 × 500 on the shorter output. It remained 300 × 500
after the compositor moved the original window back to the taller output.

The scale-aware build kept the scale configure separate from manual catalog
resizing. The same window settled at 300 × 500 on the shorter output and
returned to 300 × 587 on all four runs. The runs covered both outputs at 1×,
1× and 1.5×, and two 1× and 2× pairs. One 1× and 2× pair had the same
1000-pixel physical height on both outputs. A later manual resize below the
catalog minimum still closed it and settled at 300 × 259. All four paused
fixtures kept the original media and their exact processes exited normally.
The Linux application and all of its test targets passed strict Clippy.

- Linux application SHA-256 `d294d94901ab4e8db460bf4f2a5eee80b426dba7771f233aefbc60d90c372132`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### X11 Music Mode work areas (2026-12-02)

An isolated 900 × 500 X11 display published two workspace work areas. Its active
workspace reserved space at the left, top and bottom, leaving an 840 × 440 work
area starting at (60, 32). The scale-aware baseline above expanded the paused
Music Mode player to 300 × 500 at (24, 0), overlapping those reserved regions.
The process closed normally after the measurement.
[EWMH root window properties](https://specifications.freedesktop.org/wm/latest/ar01s03.html)

The updated application fit a 300 × 440 client at (60, 32). Switching to the
unreserved workspace expanded the client to 300 × 500. Switching back
restored the reserved bounds. When the reserved area moved to (80, 52) with
the same height, the window moved with it. Both the standard workspace hints
and the per-monitor hints supplied by the test desktop passed this sequence.
A user resize below the catalog threshold still settled at 300 × 259 and
hid the catalog. Both exact X11 application processes exited normally.

The same build passed a Wayland move between an 800-point output at 1× and a
500-point output at 1.5×. The 300 × 587 client fit at 300 × 500 on the shorter
output and restored 300 × 587 on return. A later manual resize hid the catalog
and settled at 300 × 259. The fixture stayed paused and the process exited normally.

- Linux application SHA-256 `6335a9f85d47d71f3c8bd7e6c2b8eec2a98d74aa1e5b505afbfc2f0945a88afd`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Quick Settings track rows in a short sidebar (2026-12-02)

A private Windows run opened the original `track-languages.mkv` fixture paused
and focused the primary subtitle list before reducing the client to 285 × 120
logical points at 300% DPI. End selected the seventh subtitle in libmpv, but the
last row was outside the accessible viewport. Home selected None again. The
same clip stayed paused and the exact process exited normally. This baseline
used the Windows constrained-client build and engine identified above.

With the track reveal change, the same native sequence selected the seventh
subtitle and exposed the complete 78-pixel row through UI Automation. Its
screen bounds were Y 1104–1182 inside the client at Y 858–1218. Home restored
None. The clip stayed paused and the exact process exited normally.

The grouped Windows source gate passed strict Clippy and 975 tests, with 13
ignored. It includes all four track lists in a short widget client and the
existing player and Settings pixel comparisons. The revised fixture gives
each list keyboard focus before shrinking the sidebar.

A follow-up Wayland desktop run reproduced clipping below the 40-point
in-window menu in a 285 × 120-point client. End selected the seventh subtitle
in libmpv, but the desktop capture showed the row extending past the bottom
of the player. The sidebar now reduces vertical padding in short track panes.
The focused Windows source gate passed strict Clippy, 122 widget tests and
four software-rendered visual tests. The widget cases exercise all four track
lists with and without the in-window menu.

A second Wayland probe reported the seventh track as selected and focused in
AT-SPI. Its 26-point row occupied Y 113–139 in the 120-point player because the
scroll view's toolkit minimum extended below the sidebar. The scroll view now
fits the space the sidebar gives it. The grouped Windows gate passed strict
Clippy, 122 widget tests and four visual tests. Both short-sidebar widget
cases now assert the viewport stays inside the client.

With the viewport change, a native Wayland pointer focused the primary
subtitle list and End selected the seventh subtitle while playback stayed
paused. AT-SPI reported the selected, focused 26-point row at Y 89–115 in
the 285 × 120 client. The 1280 × 800 desktop capture showed the row inside
the sidebar and the track-change notification overlapping it. Home restored
None, the playhead stayed in place and the Riina process exited normally.

- Windows application SHA-256 `11fafdab05e79529d0ba753f23c8f2c107b3254b1ba178f650ede27bdbe9147e`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Wayland application SHA-256 `119b1105b335534023bf5e4b3a8012e76ee79d438d2c2b9e0e2f8ce03396dbc9`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Wayland playback, fullscreen and file-picker round trip (2026-12-02)

An isolated native Wayland session opened the synthetic moving-square fixture
paused, resized the player to 720 × 440 and used Space to play and pause the
same file at 1.125 seconds. Full 1280 × 800 compositor captures showed the
amber square move from 0.149 to 0.295 of the client width. F entered fullscreen
and the square appeared at 0.294 of that client width. Escape restored the
720 × 440 client and the same paused position.

The File menu shortcut opened two modal picker requests with exported Wayland
parents. Cancelling the first kept the clip and its paused position. Accepting
the second decoded the selected fixture paused in a new player, which matches
the default window preference. The capture sequence used a controlled portal
service and software rendering. A complete run through closing both players
normally remains open for this sequence.

- Linux application SHA-256 `0a2a38a3eb95030ed2fc7f4d74cd3c47332d370c925c107ee07b43b4c4a9b883`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

A follow-up on the scale-aware build resized the window after playback had
settled. It paused at 1.083 seconds, kept the amber square at the same
normalized position in fullscreen and restored the 720 × 440 client after
Escape. The compositor positioned part of the windowed client beyond the
output after the desktop-driven resize. The recorded size check does not
establish placement inside the output.

Both file-picker requests used the original player's Wayland parent. Cancel
retained the original paused clip. Accept opened a second visible player on
the selected fixture while the first remained open. Closing the second left
the first running. Closing the first ended the exact process successfully.

- Linux application SHA-256 `d294d94901ab4e8db460bf4f2a5eee80b426dba7771f233aefbc60d90c372132`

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

### Playlist indicators during file transitions (2026-12-02)

Pinned IINA's sidebar checks whether a file is playing and its Playback menu
checks the queue's current entry. The player model now publishes both states
for each native playlist identity. The sidebar and Music Mode consume the
playing flag, and the Playback menu consumes the current flag.

The application test advanced the queue cursor between two entries with the
same filename. It checked the marker while the old file was still playing,
during the interval when neither file was playing, and after the new file
started. The Windows menu bridge refreshed its checks from the queue cursor
when the menu opened. The full Windows workspace gate passed, including
strict Clippy and the headless pixel comparisons. Visible transitions and
matched appearance still need desktop checks.

### Subtitle encoding and the saved default (2026-12-02)

The pinned menu changes the active player's encoding and reloads subtitles.
Settings also saves an explicit default choice for future players. Riina
keeps that default separate from the current player's encoding. The menu
puts Auto detect above the separator, then lists the named encodings in
reference order.

On a private Windows desktop, the baseline opened a paused fixture, selected
Shift JIS in the Subtitles menu, opened Settings and changed the setting to
enter fullscreen when opening media. This saved Shift JIS as the profile
default. The updated binary kept Auto detect as the saved default and
Shift JIS active in the same paused file after the same edit. Settings
and both exact test processes closed normally.

The Windows app and UI gate passed, including strict Clippy, 977 tests and
the headless pixel comparisons. The settings transaction tests covered a
temporary Shift JIS selection, reopening Settings, editing a preferred
language, explicitly selecting the saved default, and rollback to the
previous live encoding after a failed profile write. The menu tests
checked the live selection in the native bridge and the encoding order
in the shared menu.

All nine Windows native subtitle tests passed using the existing libmpv.
They covered reloads and selection in both subtitle lanes.

- Windows baseline SHA-256 `2376cfc9ec9d02e2d1a84c86fc1f1c739a7d9bb76b3dc8c84a2cad4648a9bb48`
- Windows application SHA-256 `76d359f0aa8bc3b175b31e408929e22c63eed4da4ba58e7d044871f55eaabaa9`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Profile menu steps and playback readouts (2026-12-02)

The menus use the active profile's first compatible seek, speed or volume
binding in the reference ranges. The shared menu test checked the label,
shortcut and dispatch for custom values, including relative exact seek.
Absolute seek, out-of-range values and commands with a different OSD policy
kept their separate profile bindings. Replacing the profile removed its
custom actions and restored the default labels.

On the private Windows desktop, VLC Default showed and applied a ten-second
seek and a 1.5× speed change from the Playback menu. Movist Default showed
and applied a ten-point volume change from the Audio menu. Its live readouts
showed the decoder's observed volume of 61.234566 and delays of −0.123456 s
and 0.023456 s. The fixture stayed paused in each run, and both test processes
closed normally. The Windows app and UI gate passed strict Clippy and 979
tests, including the comparison that keeps the existing Quick Settings
precision separate from the menu readouts.

The locked Linux x64 build and strict app Clippy passed for the same source
batch. The Wayland playback smoke verified an advancing video marker,
keyboard play and pause, fullscreen restoration to 720 × 440, and normal
shutdown. This run exercised playback and window lifecycle. The profile menu
actions were checked on the Windows desktop above.

- Windows application SHA-256 `c6556da0491a486358d0ec207d1ae34e6fbca3a674fe430ee135ed1a23f3d0bf`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`
- Linux application SHA-256 `f5ab4a9e9e8c9071fd8c27b6269a7af0c7f5940430a52bfcc397f3e799198a72`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Wayland player contrast and portal restart (2026-12-02)

The locked Linux x64 build and strict app Clippy passed. The
[Wayland smoke check](port-development.md#isolated-wayland-playback-check)
ran both modes on the same application and existing libmpv.

On an isolated 1280 × 800 Wayland desktop, the dark floating controller in
a 320 × 180 player used a solid fill at startup with higher contrast active.
Live changes alternated between a solid controller sample and the same
translucent pixels. Restarting the controlled portal with higher contrast
active restored the solid fill. The next live change restored translucency.
The same paused frame stayed visible throughout, and the saved surface
choices, including an independently disabled feedback surface, were retained.
Full desktop captures confirmed these states. Sampling the actual window
bounds and exposed video addressed two trial failures caused by an amber
marker under the controller and a late startup resize.

A separate private D-Bus test of the listener reproduced stale settings
after a portal replacement in the earlier implementation. The updated
listener refreshed both contrast and reduced motion and kept receiving
changes from the new portal.

The standard smoke verified keyboard playback, visible frame advancement
and fullscreen restoration to 720 × 440. Both exact application processes
closed normally. The contrast capture covers the dark floating controller
on the isolated Wayland configuration. Sidebar and light-theme comparisons
and other desktop portal backends remain open.

- Linux application SHA-256 `b66f0ca180a05f619ee318b53d7cb9e96692fe9b486f6aaa97dcf2a05bc0cf19`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Playback History search locale and stream filenames (2026-12-02)

The Windows app and UI gate passed strict Clippy and 981 tests, with 13
ignored. The new tests distinguish dotted from dotless I under Turkish and
Azerbaijani settings, including a decomposed uppercase dotted I and a
percent-encoded path. They also check Filename search for a stream URL with
a trailing slash and Full Path search for its ancestor. Both modes exclude
the query and fragment, and the matching row retains the original URL.

The preceding Linux build reproduced both gaps on an isolated Wayland
desktop with Turkish selected for character handling. The search missed
the dotless filename and returned both local files for the dotted query.
Filename search missed the decoded last component of the saved archive
stream while matching its query parameter and website. The baseline player
closed normally using the existing libmpv.

The locked Linux x64 candidate passed the same search cases under a
private Turkish UTF-8 locale. Each Turkish spelling found its own local
file. Filename and Full Path found the decoded archive stream name, and
Filename excluded the host and query parameter. A click and Return on the
filtered local result opened it paused in the same Wayland player. The
archive stayed byte-for-byte identical. The player and History closed
normally.

- Linux baseline application SHA-256 `b66f0ca180a05f619ee318b53d7cb9e96692fe9b486f6aaa97dcf2a05bc0cf19`
- Linux application SHA-256 `5287aaf811b61fa77deb426b61b68b037ef659573e090e2f6d0899d2524bc03d`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Wayland contrast in light and dark (2026-12-02)

The same Linux application and libmpv ran in dark and light mode on private
1280 × 800 Wayland desktops. In each theme the floating controller used a
solid fill at startup and after replacing the settings portal. Each live
change restored the expected fill on the same paused frame.

A virtual pointer opened the Video Quick Settings pane in the 720 × 440
client. Live changes alternated between its solid fill and the same
translucent pixels in both themes. The uncovered video pixels, paused
position and saved surface preferences stayed the same. Both exact
processes closed normally. These checks cover one software-rendered Wayland
configuration with a controlled portal.

The reusable smoke check passed its dark and light controller modes and
its regular playback and fullscreen mode. It waits for the focused player
to reach the fixture's initial size before sending input or capturing.

The light captures also showed an independent menu contrast defect. In the
wide menu, the background sampled RGB (17, 17, 17) and its darkest caption
pixels sampled (2, 2, 2), about 1.1:1 contrast. The captions share the native
palette, while the wide windowed menu allowed the dark player surface to show
through. The compact menu already used the palette background.

Replaying the planned caption contrast check on that same application at
720 × 440 measured 18.88:1 in dark mode and reproduced 1.10:1 in light mode.
The separate playback run still advanced the visible fixture, entered and
exited fullscreen, and closed normally.

### Wayland Playback History row selection baseline (2026-12-02)

On the same application, a private Wayland accessibility probe found the
filtered local media item by name and role. Its parent exposed the Selection
interface, but the individual item exposed zero actions. The date disclosure
and search controls still exposed actions. A pointer click and Return opened
the filtered row in the same paused player, kept the archive unchanged, and
allowed History and the player to close normally. The missing action affected
selection through assistive technology even though pointer selection worked.
Replaying the filtered case with screen-reader access explicitly enabled still
found zero row actions. A separate smoke check on the same application selected
an unfiltered History row through AT-SPI and reopened it paused. The affected
case involved changing the search results.

### Apple Silicon cross-linked application and launcher (2026-12-02)

Strict Clippy passed for the application and all its test targets on
`aarch64-apple-darwin`. A locked build linked `riina` and `riina-cli` for the
application source at `a11a2512`. The bundle packager's executable reader
verified both as macOS arm64 Mach-O images and derived `13.0.0` as their
common minimum deployment requirement. The native Dock resource build,
bundle launch, playback and lifecycle checks remain open on macOS.

- Apple Silicon application SHA-256 `9e9e15d50a2167c172b9484e9f5d84b3cd6bbc8fdee90cbb89383f0c972b4258`
- Apple Silicon launcher SHA-256 `7ef0e34c7d144437aba870af55971898fdcb9c7fc73a28d9a248ddc99446020d`

### Quick Settings accessibility on a windowed Wayland player (2026-12-02)

On the Linux application tested for Playback History search, the isolated
session enabled the screen-reader and accessibility flags on its private
session bus. AT-SPI invoked the Quick Settings toolbar button in a 720 × 440
player. It selected Layout, Audio, Subtitles and Video and reported each as
selected. A complete 1280 × 800 desktop capture showed the final Video pane
and the same paused fixture. The playhead stayed unchanged and the exact
player closed normally.

- Linux application SHA-256 `5287aaf811b61fa77deb426b61b68b037ef659573e090e2f6d0899d2524bc03d`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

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

### Playlist row actions and series titles (2026-12-02)

The Windows app and UI gate passed strict Clippy, 851 application library
tests, 121 widget tests and four software-rendered visual tests. Thirteen app
library tests were ignored. The widget check activated a series prefix by
accessibility and keyboard in both the sidebar and Music Mode. Holding the
activation key caused one change, and the media row exposed the same title,
artist and path in both views. The large-playlist check retained keyboard focus
and activated the same row after insertion and reordering in both views.
Live native screen-reader input and cross-player dragging remain open.

### Windows playlist drag handoff (2026-12-02)

The Windows app passed strict Clippy for all targets and all five focused file
drop tests. The tests exercised actual Windows Shell data objects, including
mixed stream and local references in queue order, local-only `CF_HDROP`,
and Unicode filenames and URLs. Returning through the source's alternate HWND
recorded one DPI-scaled return and distinguished that route from a peer window.
The focused checks also covered the split native video and controls surfaces
and registration cleanup. Live pointer transfer between two visible players,
insertion after hovering and cancellation still require a desktop pass.

The [grouped Windows check](#windows-layout-and-playlist-callbacks-2026-12-02)
also verified URI-list preview and owner/peer routing through native OLE
receivers on two hidden windows in one process.

The grouped Windows gate at `99835609` passed strict Clippy, 876 app tests,
135 widget tests and six rendered comparisons. Thirteen app tests were ignored
by the outer harness. An isolated Winit test queued the source start through
its HWND, sent a real OLE receiver callback to a hidden peer and held a native
message loop open. The peer received the playable offer and its stationary
hover timer fired before the nested loop ended. The full physical pointer
gesture between visible Windows players still needs a desktop run.

### Wayland playlist transfer (2026-12-02)

An isolated native Wayland session opened two Riina players with independent
profiles, each paused on its original fixture. A virtual pointer dragged two
selected local rows with literal `#` and `%` characters in their names. The
destination inserted them in filename order before its second item. The source
order and selection stayed intact, and both paused playheads stayed at their
original positions. The baseline received the same pointer gesture and left
both queues intact.

Releasing between the players left both queues intact. A drag out of the
source and back into its playlist moved the original rows below the last row
without adding duplicate items. Full 1280 × 800 desktop captures showed both
players after the copy and the return. Both exact player processes exited
normally. The Linux app passed strict Clippy and the transfer writer tests
covered a complete 1 MiB send and a stalled requestor.
The same binary passed visible playback, fullscreen entry and restoration,
and normal close in the standard Wayland smoke check.
The grouped Windows gate also passed strict Clippy, 853 app library tests,
121 widget tests and four software-rendered visual tests. Thirteen app library
tests were ignored.

A later locked Linux build opened two playlists as distinct native Wayland
windows in one Riina process. Dropping into the peer copied both selected
rows at the receiving position. Releasing in the gap between the windows
preserved both queues. Returning to the source moved the same row identities
while leaving the peer queue in place. The peer copy and cancellation kept the
source selection. All three gestures preserved both paused playheads. The
1280 × 800 desktop captures showed the copy and return, and the process exited
normally after both windows closed.

A separate GTK receiver accepted Copy from three selected Riina playlist rows.
It received `text/uri-list` with CRLF delimiters in source queue order, despite
selection in reverse order. The two local URIs kept escaped spaces, `#`, `%`
and a Unicode filename. The stream URI kept its existing query escapes. The
source queue, selection, paused media and playhead stayed in place. The full
1280 × 800 desktop capture showed both windows after the copy, and both
processes exited normally.

- Linux application SHA-256 `0b89afaacbcdb99fc81bf4cbfb5dfdf51674dd687bcae60a955938ce20bf0322`
- Same-process Linux application SHA-256 `b1f13a89d97e760fca47a90f7949670f522d00de48d004c5e55b0efd10832507`
- GTK receiver check used Linux application SHA-256 `9d0cda6af65d579dcbbef55110f9a762e680b3ba6515acd06e82937bba178d0b`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

The isolated Sway replay at `3664c27a` started with the receiving playlist
closed. Holding the pointer at the receiving window's right edge opened the
playlist before release. Leaving the window and releasing in the gap closed
the temporary playlist and preserved both queues. The next drag revealed it
again and copied both selected rows before the second item. The temporary pane
closed after insertion and reopened through the normal player shortcut.
Returning a drag to the source reordered its original rows. Both playheads
stayed paused and closing both windows ended the one Riina process.

- Linux application SHA-256 `af06d1782c801dd196850349a6abff71d91aef4d84a1c5ccd957ff1506351587`
- Wayland before-release capture SHA-256 `65516ccddf15746b1c473cb67226fa2b5288fc9e465f98e6c6a6751ed5ed1bf0`
- Wayland after-insertion capture SHA-256 `3eec1751e3b7586a253ff739c93490fd3500e87a707ec01b9da7b01c1c651c3e`

### X11 playlist transfer (2026-12-02)

The locked Linux x64 build passed strict Clippy. An isolated Xvfb and Openbox
session showed two 560 × 430 clients with separate profiles. Native button
and pointer events copied two selected rows before the receiving player's
second item. The target applied filename order, including names with literal
`#` and `%` characters. Both playheads and the source selection stayed in
place. The preceding build left both queues intact after the same gesture.

Releasing between the players and pressing Escape while the peer accepted the
drag both left the queues intact. Returning to the source reordered the same
two rows without adding copies. Both recorded player processes closed normally.
Four Xvfb protocol tests used the production source modules to verify proxy
discovery and teardown, ordered URI data, the final-position acknowledgement,
and copy negotiation during an actual button grab on the test display.
The same Linux binary passed the two-player Wayland transfer, cancellation and
return checks. The Windows gate passed strict Clippy, 853 app library tests,
121 widget tests and four software-rendered visual tests. Thirteen app library
tests were ignored.

A separate X11 run opened two playlists in two windows of one Riina process.
It identified each native window by both title and PID. After a cross-window
copy and a return to the source, the focused MPRIS queue showed distinct
outcomes for each window. Both paused playheads and the source selection stayed
in place. Closing both windows ended the process normally.

- Linux application SHA-256 `35ed3f5b92f40b5f11dedf548a1d895b02f596d6b2bc62902530def35dbf78b1`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

The isolated Xvfb and Openbox replay of `3664c27a` opened the receiving
playlist by holding the pointer at the receiving window's right edge. Escape
closed the temporary playlist while the button was still down and left both
queues intact. A new drag reopened it and copied two entries before the second
row. The source selection and both paused playheads stayed in place. A return
drag reordered the original entries, and closing both windows ended the one
Riina process.

- Linux application SHA-256 `af06d1782c801dd196850349a6abff71d91aef4d84a1c5ccd957ff1506351587`
- X11 before-release capture SHA-256 `8ad7c9ae7242c32881a3653ae475f96edc4a198938c598f0fb7748838fe64cb3`
- X11 after-insertion capture SHA-256 `7db47c43c540b337ec04a3df6dbab951989ab3bcbb297f01e92fd214c404c15d`

### AppKit playlist drag source (2026-12-02)

The macOS adapter starts a native drag using the original mouse-down event
and publishes the selected file and stream URLs in queue order. Its source
identity distinguishes a drop back into the original player view from a
drop into another view in the same process. The shared player validates the
original media generation before reordering a returning selection.

Strict Clippy passed for all Riina targets in the locked Apple Silicon build.
The Windows app and UI gate passed strict Clippy, 853 app library tests,
121 widget tests and four software-rendered visual tests. Thirteen app library
tests were ignored. The native macOS drag, cancellation and ownership checks
require a macOS desktop session. [Native check sequence](port-development.md#macoslinux-development)

The locked cross-build linked the app and launcher. The packager's executable
reader confirmed both are arm64 Mach-O images with a macOS 13.0 minimum.
The app binary contains the AppKit dragging-session selector.

- Apple Silicon app SHA-256 `d896d2abca4c76302fe36d19ead49bbf2fc0c8e9c7176e4f51c718753521690c`
- Apple Silicon launcher SHA-256 `651ff4f5dc06e4504960d7cbd08f869375351a06605457d79757c4b28003b599`

### AppKit playback menu alternates (2026-12-02)

The active player and idle menus project the seek/frame, speed, volume and
delay pairs as adjacent native items. AppKit gets the alternate flag on the
second item. A profile-supplied key equivalent retains its modifiers. An
alternate without a key equivalent uses Option for menu tracking.

The menu catalog checks cover all ten pairs, their profile shortcuts and
their order across English, Russian and Arabic. The Windows app and UI gate
passed strict Clippy, 853 app library tests, 122 widget tests and four visual
tests. Thirteen app library tests were ignored. Strict Clippy passed for all
Riina targets in the locked Apple Silicon check. Live AppKit menu interaction
still needs a macOS desktop session. [Native menu checks](port-development.md#macoslinux-development)

The exact `60cfa869` source cross-linked both executables with the playlist
drag source, menu alternates and narrow sidebar padding. The packager's
reader confirmed arm64 Mach-O and macOS 13.0 for both. Native bundle and
desktop verification remain open.

- Apple Silicon app SHA-256 `3d95bc827c21af30183418952a41932046362cf3ad775c07226531122e07ce2a`
- Apple Silicon launcher SHA-256 `bb47f3a31430b033894e2a9bf598e64309d6c64c7d81133b93983b82d25a62c5`

### Linux credential service startup and restart (2026-12-02)

An isolated Wayland player verified plugin keychain write, read and persistence
across application and GNOME Keyring restarts. Two fixture plugins exercised
separate plugin, service and account identities. A second run started the same
player build before Secret Service was available. Its plugin reported the store
unavailable, then both write and read still failed once the daemon owned an
unlocked collection. All player sessions closed normally.

Riina now opens Linux credential entries against the current Secret Service
session for each operation. In a separate process test against GNOME Keyring,
the new code recovered from a failed first request, read and wrote the fixture
credential, detected the stopped daemon, then read and deleted the fixture
after a restart. The previous default-store path in the same process retained
its initial failure. The probe used a private bus and a temporary collection.

The grouped Windows gate passed strict Clippy, 853 app library tests, 122
widget tests and four visual tests. Thirteen app library tests were ignored.
The locked Linux app-library Clippy check and application build passed. On
Wayland, the same running player started with Secret Service unavailable and
the plugin successfully wrote and read its fixture credential once the daemon
started. A separate pair of player sessions verified persistence through the
plugin API and namespace isolation with both fixture plugins. Each of the
three player processes closed normally.

- Previous Wayland application SHA-256 `119b1105b335534023bf5e4b3a8012e76ee79d438d2c2b9e0e2f8ce03396dbc9`
- Retested Wayland application SHA-256 `c4f00199a46c4e7057de7d9238b97c18fadaca71191c95b036bb0aa8047f04d9`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Playback notifications beside the sidebars (2026-12-02)

The short Wayland subtitle test above showed the selection notification
over the focused row. Ordinary playback notifications now take their
horizontal bounds from the visible sidebar extents, even with edge-to-edge
video. With a sidebar open, the notification stays hidden if the available
space cannot hold a readable card or it would cover the compact transport.
Required confirmations retain the full viewport.

The Windows app and UI gate passed strict Clippy, 122 widget tests and four
visual tests. A software-rendered pixel check verified that notifications
stay clear of a trailing panel in dark mode and both panels in light mode.
In a 285 × 120 player, the ordinary subtitle notification left the pixels
alone and the required confirmation still appeared. The locked Linux app
build and strict Clippy passed. In a native Wayland retest, End selected
the last subtitle and the 1280 × 800 desktop capture showed the full
focused row and transport clear of the track-change notification. Home
restored None and the same paused player exited normally. Matched macOS
captures remain open.

- Retested Wayland application SHA-256 `9146b4de127fc4470b29839fde24d4317de261c6e657ab03069f42decbe0c4a9`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Built-in subtitle search and credential recovery (2026-12-02)

Manual OpenSubtitles and Assrt searches and downloads use their own provider's
credential. When the player's cached credential is empty, the background request
reads the current secure store. The search status is available to assistive
technology. The automatic search timer still uses the active preferences.

The grouped Windows gate passed strict Clippy, 853 app library tests, 122 widget
tests and four visual tests. Thirteen app library tests were ignored. The locked
Linux build and strict Clippy passed.

Separate native Wayland runs exercised manual OpenSubtitles and Assrt searches
without an external route. Enter in the title field started the search, and
AT-SPI reported that the credential store was unavailable. Starting a private
keyring and seeding a fixture credential let the same player reach the expected
network error on its next search. Both playheads stayed paused in place and the
exact processes exited normally. Live provider responses remain unverified.

A loopback video served at a URL with no filename opened an empty title field.
The focused dialog did not report keyboard focus on that field. The full
desktop capture showed the empty dialog over the paused stream, and the exact
player process exited normally. This is the baseline for the title-focus fix.

- Linux application SHA-256 `8adfa3445930d838de3567914f4d56bc4e478db89b1be6158ac27179ca9b5a3e`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Built-in subtitle search entry and localized chooser (2026-12-02)

The built-in menu action starts the search for local media or a recognized
stream title. A missing stream title opens an editable prompt. The chooser
opens for multiple matches. One match starts downloading immediately, and
an empty response reports its status in the player. A second request for
the same media and provider while busy uses the active search.

The grouped Windows gate passed strict Clippy, 858 app library tests, 122
widget tests and four software-rendered visual tests. Thirteen app library
tests were ignored. The chooser cases verify result counts and action bounds
at the minimum width in English, Russian and Arabic. They also verify that
the provider link exposes an accessibility action, a single match starts
the download and only multiple matches open the chooser.

Native Wayland runs used both built-in provider shortcuts on a local file.
The player started the searches directly and reported an unavailable credential
store. With isolated keyrings and fixture credentials, the same players reached
the expected offline network error. A loopback stream with no filename opened
an empty accessible title field. Typing without a click entered the full title,
Return submitted it, and Escape closed the dialog. A separate result chooser
run used End to reveal the sixteenth row and Return to attach exactly one subtitle.
The paused playheads stayed in place and the player processes exited normally.
Live provider responses and matched locale captures remain open.

- Linux application SHA-256 `2bdf4450245a68cd6a48877d1e4365ef3e5dabbc929f52347f776216f47e6464`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Video preset return arrows on Wayland (2026-12-02)

In a 720 × 440 Wayland player, clicking the forward arrow panned each of
the Aspect Ratio and Crop preset rows to its far end. The full desktop
captures showed the final presets and no return chevron on either row.
The paused fixture, playhead and engine aspect and filter settings stayed
in place. With the new preset rail, each return chevron was visible and a
pointer click returned to the first preset without changing the selection.
Both player processes exited normally. The Windows input suite also exercised
the return arrows, and all four existing software-rendered visual tests passed
with the rail aligned to its original left edge.

- Baseline Linux application SHA-256 `8adfa3445930d838de3567914f4d56bc4e478db89b1be6158ac27179ca9b5a3e`
- Retested Linux application SHA-256 `2bdf4450245a68cd6a48877d1e4365ef3e5dabbc929f52347f776216f47e6464`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Inspector ownership and saved columns on Wayland (2026-12-02)

Two paused players opened the Inspector from their player menus in one process.
One Inspector followed the focused player and exposed the active filename
and pause property through AT-SPI. The Name column width was set to 310 points
through its accessibility action. Closing and reopening the Inspector restored
that width from disk. The exact process exited normally. This run used the
English Inspector. Matched IINA captures remain open.

- Linux application SHA-256 `2bdf4450245a68cd6a48877d1e4365ef3e5dabbc929f52347f776216f47e6464`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

The grouped Windows gate also passed strict Clippy, 859 app library tests,
123 widget tests and four software-rendered visual tests. The Inspector
regression checks English, Russian and Arabic at the 456 × 450 minimum size.
The localized Path input exposes the complete Unicode value. The Status tab
keeps the original mpv property keys and values, and the localized Add button
opens a prompt with an accessible property-name field. Thirteen app library
tests were ignored.

Native Wayland retests also passed in Russian and Arabic. One Inspector in
each session followed both paused players, restored the 310-point Name
column, and exposed the full Unicode media path under its localized Path
label at 456 × 450. The full-desktop captures showed the File tab in both
languages. Both player processes exited normally.

- Retested Linux application SHA-256 `56059315a531d3691f763796047c235f2c06e34e4641de80e4795442333a4b66`

### Linux System appearance baseline (2026-12-02)

A controlled Wayland portal returned light appearance and higher contrast
on the initial settings read. The player in System mode kept the controller
dark over the paused fixture. The full 1280 × 800 desktop capture showed the
dark menu and controller with the decoded video still visible. The test stopped
the isolated application after failing its light controller check.

- Baseline Linux application SHA-256 `2bdf4450245a68cd6a48877d1e4365ef3e5dabbc929f52347f776216f47e6464`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Linux System appearance (2026-12-02)

Linux strict application Clippy and the locked build passed. On isolated
Wayland, `--system-theme` captured a light controller at startup, live dark
and light updates, the dark fallback when the portal reported no preference,
and light again after a portal restart. The adjacent video remained on the
same paused frame. The replacement portal did not change the saved System
choice or the individual material choices. The exact process closed normally.

An isolated X11 session repeated the System sequence with the same application,
engine, and paused fixture in a 720 × 440 client. The menu and controller
followed the portal through light, dark, no preference, and a portal restart.
The requested frame stayed visible and the exact process exited normally.

The dark and light `--contrast` runs also passed. Both explicit theme choices
kept their palette while the portal alternated between light and dark. Higher
contrast still made the controller opaque and normal contrast restored the
tinted surface, including after a portal restart.

- Linux application SHA-256 `56059315a531d3691f763796047c235f2c06e34e4641de80e4795442333a4b66`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Default Application sheet input baseline (2026-12-02)

A Windows headless test opened the Default Application sheet from Utilities
and clicked the General entry behind the sheet. Settings moved to General
while the confirmation was still open. The test stopped at that assertion
before it could exercise the keyboard. It used a recorded callback in place
of the system registration action.

### Default Application sheet input and catalog repair (2026-12-02)

In the Windows widget test, a click on the covered General row left Utilities
selected. Escape cancelled and returned focus to the action that opened the
sheet. Return reopened it, Tab and Shift+Tab cycled through the sheet, and
Space changed the checked categories. Return confirmed the selected video
category once with a checkbox focused. The test used a recorded callback.

The feedback test exercised translated registration counts and kept the original
system error details in English, Russian and Arabic. The catalog check guards
against Unicode text being replaced by question marks, which affected 13
playlist and player captions in each of the Russian and Arabic catalogs.

The grouped Windows gate passed strict Clippy, 859 app library tests, 125
widget tests and four software-rendered visual tests. Thirteen app library
tests were ignored. The Python check ran 87 tests with two skipped.

The same build passed ten application smoke checks on a private Windows
desktop. The moving-square fixture played through volume changes, controller
reveal, fullscreen entry and exit, and minimize and restore. The checks took
9.293 seconds. Saved settings survived and the exact process exited normally.
The run used the existing engine and fell back to mpv sampling for materials.

- Windows application SHA-256 `86f720dcec5ae7f124e918024698ea2e50fddc49cc216c6bb2af05af75525d71`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

The Linux application build and strict Clippy passed. Native Wayland sessions
in Russian and Arabic exposed the repaired Picture in Picture and plugin panel
names in the active player's accessibility tree. Both sessions also reopened
the localized Inspector and read the complete Unicode path in its File tab.
The paused players exited normally.

In a separate isolated Wayland session on the same build, a pointer click on
the covered General row left Utilities selected. Escape dismissed the sheet
without writing any defaults. Return reopened it, Tab reached the Audio and
Playlist checkboxes, and Space cleared each choice. Return confirmed Video
while a checkbox had focus. The temporary desktop entry and MIME defaults
contained the video registration, and the exact application process exited
normally.

- Linux application SHA-256 `c3407940aa9713d1cf31f94fbda991cc729fbaaa2c915905227e249ffbf6c0ca`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Windowed compact menu keyboard baseline (2026-12-02)

In a 720 × 440 Russian Wayland player, the compact Menu button was visible.
Pressing F10 left the menu closed. A separate run clicked the same button on
the same build and reached Inspector through the Window family. The compact
keyboard route was enabled only during fullscreen or Music Mode. Both test
processes exited normally on the Linux System appearance build.

### Compact menu keyboard routing and Settings sheet repeats (2026-12-02)

A Windows widget test exercised the Linux menu strip in a narrow window.
F10 opened the same list of menu families at the same position as clicking
the compact Menu button. The test also reached a nested, scrollable list.

The Settings widget test cycled focus through the Default Application sheet
in both directions. Return confirmed the choices while a checkbox had focus.
A repeated Return after closing the sheet did not open it again or send a
second registration request. The grouped Windows gate passed strict Clippy,
861 app library tests, 125 widget tests and four software-rendered visual
tests. Thirteen app library tests were ignored. The Python check ran 87 tests
with two skipped.

The Linux application passed strict Clippy and the locked build. A Wayland
run pressed F10 in the 720 × 440 Russian player and opened Inspector through
the compact Window menu. The same Inspector followed two paused players,
read the second player's Unicode path, and retained its chosen column width
after reopening. The exact process closed normally.

On the same build, a separate Wayland Settings run cancelled once and then
registered only Video in an isolated profile. Its pointer and keyboard checks
passed. A follow-up accessibility action on General behind the reopened
sheet made the Utilities action disappear while the sheet was open.

- Linux application SHA-256 `3e09ed4616dbf8ba3e8498a195af4a6cc2bca6f6116bd78ccfcc9cf34ad20934`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Media preparation and player ownership (2026-12-02)

Welcome drops, separate-window folder opens and explicit playlist opens
cancel filesystem preparation when their window closes. A player that parks
on Stop also retires its outstanding requests. Reopening that player starts
with fresh requests. Opening a different file in a still-open originating
player leaves the independent separate-window request intact.

Windows tests exercised cancellation partway through Welcome and explicit
playlist preparation, rejected a picker result after its owner closed, and
checked that retirement cancels only the originating player's requests.
The fast gate passed strict Clippy, 861 app library tests, 125 widget tests and
four software-rendered visual tests. Thirteen app library tests were ignored.
The Python check ran 87 tests with two skipped.

The exact Windows application passed ten end-to-end playback and window checks
on a private desktop in 9.229 seconds. Settings persisted through normal
shutdown. The moving video stayed visible through volume changes, fullscreen
controller reveal, fullscreen restoration, and minimize and restore. The
test reused the pinned development engine and did not verify physical HDR.

- Windows application SHA-256 `db2b302c6e59a55a002d26704c5eb34b38c13f06644e28337d35dc5e4cc24c81`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

An isolated native Wayland session opened two paused players in one process.
The owner's File menu opened a modal folder picker with its exported Wayland
parent. A folder containing Clip 10 and Clip 2 opened a third player on Clip 2
and displayed the paused video. Closing the owner while its next picker was
open left the owner visible. After cancelling that picker, the check accepted
another folder with 32,000 subdirectories and observed its discovery thread.
Closing the owner stopped the thread without opening the selected file. The
peer stayed open, and closing it ended the exact process with status zero.

- Linux application SHA-256 `3e09ed4616dbf8ba3e8498a195af4a6cc2bca6f6116bd78ccfcc9cf34ad20934`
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

### Jump To player accessibility (2026-12-02)

On the Windows application and libmpv above, a private desktop probe opened
Jump To from the Playback menu at a paused playhead of 0.000 seconds.
Windows UI Automation reported the covered Play action as enabled. Invoking
it started playback and advanced the playhead to 0.417 seconds while the
prompt remained open. The probe dismissed the prompt and the exact process
exited normally.

After the change, the grouped Windows gate passed strict Clippy, 127 widget
tests and four software-rendered visual tests. The new widget regression
invokes covered Play, Volume, Playback Position and Video tab actions while
Jump To and Add URL to Playlist are open. Both prompts keep their Cancel
action available. The covered controls work again after dismissal.

On the updated Windows application, UI Automation reported both Play and
the timeline slider as disabled behind Jump To. Attempting both actions
left the prompt open and the playhead paused at 0.000 seconds. Escape
dismissed the prompt, both controls reported enabled, and invoking the
same Play action advanced playback. The exact process exited normally.

- Retested Windows application SHA-256 `7b213528bd9b9ea34d9f480fcdcf89660eaa8b2c6a288d7dc600ac422b84cc8c`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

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

### Player prompt isolation for menus and video controls (2026-12-02)

Strict Windows Clippy and 129 widget tests passed. The new tests exercised
the wide Playback caption and the compact Menu button, including pointer
input and a stale accessible action while Jump To was open. Both menu
buttons worked after dismissal. The Video sidebar test attempted an aspect
preset, hardware decoding and the HDR toggle while the prompt was open.
The widgets reported disabled and dispatched no changes. The same actions
worked after Escape.

An intermediate Linux build confirmed that AT-SPI could dispatch the covered
Play action while Jump To was open without changing the paused playhead.
The timeline also reported disabled. Escape restored both controls and the
same Play action advanced playback. That build predated the menu-strip guard.
AT-SPI could still open Playback over a second Jump To prompt, and the normal
close timed out with both surfaces active. The harness terminated that exact
test process. Native verification of the guarded menu strip remains open.

- Intermediate Linux application SHA-256 `e61976042d24cdff8d98cde740d74ed3ef1205fde887fa1faea762c177d99178`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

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

### Content-sized player menus on Wayland (2026-12-02)

Source `7b210d6f` passed the grouped Windows check with strict Clippy, 862
app library tests, 130 widget tests and four software-rendered visual tests.
Thirteen library tests were ignored. The locked Linux application build
reused the existing libmpv.

The paired Wayland captures show the fixture paused at 9.75 seconds in a
1468 × 882 logical player on a 2940 × 1912 desktop. Playback and Playlist
measured 400 and 406 pixels. The Playlist row identified the current file
and showed its checkmark. The visible captions included `Ctrl+J`, `Ctrl+]`
and directional arrow glyphs. The same test closed the menu and exited the
player normally. Some longer parent labels still elided next to shortcuts.

The Video parent panel measured 426 pixels. Its five submenus measured
454, 198, 226, 168 and 330 pixels respectively for Video Track, Aspect Ratio,
Crop, Rotation and Flip. Pixel scans confirmed each width. Accessibility
observations checked the current track, default aspect, no crop, 0° rotation
and unchecked flip axes. The paused playhead stayed fixed and the exact
player exited normally. Dynamic Video actions and the translucent reference
appearance remain open.

On the same Linux application, physical Ctrl+J left Jump To closed. Opening
the prompt through Playback disabled the accessible Play action, timeline
slider and Playback menu. A direct accessibility action could be dispatched
without changing playback or reopening the menu. A compositor close request
left the modal prompt and player in place. Escape dismissed the prompt and
the next close exited normally. The pinned IINA Jump To uses an application
modal alert. The Settings Utilities check independently confirmed video-only
registration and blocked background navigation while its sheet was active.

[Wayland menu captures and widths](../tests/visual/wayland-player-menu-sizing-2026-12-02.json)

### Player menu captions, appearance and shortcut (2026-12-02)

Source `8a428ed5` passed strict Windows Clippy, 863 app library tests, 130
widget tests and five software-rendered visual tests. Thirteen app library
tests were ignored. The keyboard regression exercises Ctrl+J with the Linux
client menu enabled and with the IINA and mpv key profiles. The sizing test
checks a long caption with its shortcut. Localized track model and Windows
menu tests cover track identifiers, language, selection and the same dispatch
tokens in all four track menus.

The software renderer checked the video-backed fill and blue selection in
light and dark, solid panels under the higher-contrast policy, and the
playlist context menu's local presentation.

The same source built for Linux. An isolated Wayland capture at 2× scale
showed the full video track caption, including its identifier, and all five
Video submenus. AT-SPI panel widths were 500 logical pixels for Video and
488, 190, 218, 160 and 322 for Video Track, Aspect Ratio, Crop, Rotation and
Flip respectively.

The Video menu applied 4:3 and restored the fixture's 960 × 540 display
geometry when Default set the engine override to −1. The engine starts with
−2, which produces the same geometry for this fixture. The menu also applied
and restored 90° rotation. The first mirror action opened the hardware
decoding prompt. The probe stopped there, so flip, crop and normal close
after that prompt are still open for this revision.

The live desktop contrast check changed the paused player's controller from
solid to video-backed. Both menu panels retained their solid fill. The
physical Ctrl+J probe left Jump To closed. The native retest below exercised
the shortcut after the virtual keyboard had attached to the player.

- Linux application SHA-256 `38240199b3e6330dea95cfb18904b4c582ccd115acbc674d147a32b2f31896b6`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Settings category keyboard and desktop appearance (2026-12-02)

The grouped Windows gate at `599a6a24` passed strict Clippy, 863 app library
tests, 131 widget tests and six software-rendered visual tests. Thirteen app
library tests and two of 89 Python checks were skipped.

The keyboard check scrolled General out of a 600 × 480 Settings window, then
used Down Arrow to traverse the eleven categories in order. Each selected
category was fully visible. The test identified category rows by their
accessibility index because the Network category and subsection share a label.

The visual checks compared the existing light baselines and verified dark
appearance across all eleven pages and an open Default Applications sheet.
Changing the toolkit's shared color scheme left each Settings window's own
palette in place. Switching the sheet to light kept it open on the same
page.

The locked Linux build of the same revision reused libmpv. On an isolated
Wayland desktop, native arrow input traversed all eleven Settings categories
in both directions in a 600 × 480 window and revealed each selected row. A
separate 600 × 500 run measured light at startup, live dark, live light and
dark with the Default Applications sheet open, light when the portal
reported no preference, and dark after the portal restarted. Escape dismissed
the sheet. The saved player theme, paused fixture and playhead stayed fixed.
Both exact Riina processes exited normally.

Native Ctrl+J also opened Jump To while the fixture was paused. The prompt
prevented the accessible Play action from starting playback and prevented the
Playback menu from opening. A close request preserved the prompt. After Escape,
the same Play action started playback and the exact process exited normally.
The full Video action rerun stopped at a compositor capture timeout. Windows
and macOS desktop appearance still need native checks.

- Linux application SHA-256 `3070bf3fff8c48d33a8730c7e39c1bd72b6476e511095fa6cac470be87a18e4d`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Deferred player clicks and menu material (2026-12-02)

Source `90f044fb` passed the grouped Windows check with strict Clippy, 866
application library tests, 131 widget tests and six software-rendered visual
tests. Thirteen application library tests were ignored. The Python suite passed
89 tests with two skipped.

The Slint pointer check dispatched only the configured double-click action on
the second release. The click-policy cases covered independent single-click
deadlines, cancellation of the paired single click, and pointer leave and
re-entry preserving newly revealed controls. The application tests also
replaced the pending open request and the native media generation before a
timer expired. Both stale actions were discarded.

The software renderer checked the application menu's blue selection over
distinct live-video and blurred samples in both themes. Higher contrast kept
the application menu fill solid. The playlist context menu also kept its own
solid fill. A Wayland desktop check of the compositor output and native click
handling is pending for this batch.

### Reopen a folder from Open Recent (2026-12-02)

Source `6ae7e4e4` routes ordinary recent-document actions through the same
preparation and window selection as the file picker. IINA's AppKit document
delivery also forwards these selections to its regular media opener.
[Pinned document delivery](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/AppDelegate.swift#L752-L791)
[Pinned player opener](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/PlayerCore.swift#L441-L477)

The focused Windows gate passed strict Clippy and the isolated player callback
suite. The new case invokes the registered recent-menu action with a file URL
whose folder name contains literal `#` and `%`. The result opens `Clip 2` and
`Clip 10` in natural order in the existing player and skips a text file.

A private Windows desktop run used the default renderer and selected the
folder through the native File menu. The decoded clips appeared in exactly
that order in the original player, which stayed paused. The folder moved to
the top of Open Recent, the History file was byte-identical and the exact
player exited normally. A later Wayland replay also verified the folder action.
[Wayland File menu evidence](#wayland-playback-menu-state-after-activation-2026-12-02)

- Windows application SHA-256 `fbd2fcde3f27656d8b3c057965754043b0712662873abb4c1bcab96234de8c7e`
- Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### macOS development bundle smoke workflow (2026-12-02)

The manual integration workflow reuses compiler outputs from the macOS
application job. It assembles the development bundle, launches it with a
temporary profile and the recorded libmpv, then captures the player window by
process ID. The smoke check requires a moving fixture marker, an advancing
playhead and a normal AppKit quit. The reference capture workflow uses the same
window tool and retains its separate capture and observation metadata.

Both workflow definitions and their shell steps passed syntax checks. The
Python suite passed 84 tests with two skipped. A simulated socket and capture
tool exercised the new application smoke and the existing reference checks,
including filtering unsolicited IPC events and confirming the reference stayed
paused during capture. Native compilation of the Swift helper, Mac desktop
execution and matched reference captures remain open.

The bundle smoke also requests fullscreen through the engine and checks the
captured player's window against the display bounds and the prior windowed
bounds. The paused playhead must stay fixed. The workflow shell step passed
syntax validation. Simulated capture inputs exercised the round trip and
rejected stale fullscreen geometry and a moved playhead. Native AppKit
fullscreen execution remains open.

The document-delivery check uses Launch Services to open two local fixtures
with literal `#` and `%` in their names. The isolated profile selects reuse of
the existing player. The helper requires the exact test process, and the
smoke check requires the ordered queue, paused playback and the original
window number. The Python suite passed 87 tests with two skipped. Its
simulated document check rejected a reordered queue, a replacement window
and a queue change during capture. Native Swift compilation and document
delivery remain open on macOS.

A second document case selects the new-window preference and sends Launch
Services a file whose name contains a literal `#`. The smoke driver now
requires the two visible window identities to belong to one process. It also
checks that the first player keeps its paused media and position and that the
new player shows its own paused fixture. The Python tests exercised simulated
success and rejected a missing original window, changed pause state and an
advancing second player. Native execution of this case remains open.

Source `ddd64dc5` adds `public.folder` to the macOS bundle's document types
with the alternate viewer rank also used for media files. The packaged
metadata test checks that registration. The document smoke run now sends a
folder with `#` and `%` in its name after the two-file case. It requires the
original player window, the naturally ordered `Clip 2` and `Clip 10`, and a
paused rendered frame from the first clip. The Python suite passed 89 tests
with two skipped. The simulated folder case rejected an extra text entry in
the queue. Native Launch Services delivery and Finder discovery remain open.

### Linux playback shortcuts and plugin input priority (2026-12-02)

In a rendered Wayland fullscreen player, a fixture plugin received both
events for `u`. The same plugin registered a high-priority Space listener,
but Space started playback and the plugin received neither Space event.
The hidden Slint menu can dispatch profile accelerators before reaching
the player input route. Live Linux profile shortcuts now use the player
route. Menu snapshots retain the visible shortcut hints.

A Windows headless regression configured the Linux menu strip and pressed
Space. A consuming listener prevented the pause command. A declining
listener allowed the command and the low-priority stage ran afterward.
Both cases received the key release. Native Wayland verification of the
change reproduced the same fullscreen scenario. The plugin received both `u`
and Space events, playback stayed paused and the playhead stayed in place.
The same build passed ordinary keyboard playback, fullscreen exit and normal
close in a separate Wayland session. Both player processes exited normally.

- Previous Wayland application SHA-256 `9146b4de127fc4470b29839fde24d4317de261c6e657ab03069f42decbe0c4a9`
- Retested Wayland application SHA-256 `a5fdcee5fc4b3acea8e62b6c1a398dfaa77ab737f6e54bb34704bbe2202fa242`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Subtitle results keyboard selection (2026-12-02)

Online subtitle results share one keyboard focus stop across built-in and
plugin providers. Rows expose their names and selection state. Arrow and page
keys reveal the focused row, Shift extends the selection, and Control or
Command can move the focus or toggle a row. Return starts a download for the
current selection and Escape cancels.

The grouped Windows gate passed strict Clippy, 857 app library tests, 122
widget tests and four software-rendered visual tests. Thirteen app library
tests were ignored. The chooser regression uses 16 rows in a 620 × 320 window
and verifies accessible selection, scrolling to the last row, additive and
range selection, a single download request and keyboard cancellation.

A follow-up moved focus to the dialog during a download. The four focused
Windows tests passed and confirmed that a second Return leaves the active
download alone while Escape still cancels it. Strict app Clippy passed.

The locked Linux build and strict app Clippy passed. In an isolated Wayland
session, a fixture plugin returned 16 rows. An AT-SPI default action selected
the first row. A native End key event selected and revealed the last row, which was
fully inside the list in the 1280 × 800 desktop capture. Return dismissed the
chooser and attached exactly one external subtitle. Its cache bytes matched
the fixture plugin output. The played media and paused position stayed fixed,
and the exact player process exited normally.

- Linux application SHA-256 `8adfa3445930d838de3567914f4d56bc4e478db89b1be6158ac27179ca9b5a3e`
- Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Automatic online subtitle search scope (2026-12-02)

The previous Wayland build started the selected fixture plugin provider
while paused on a displayed 65-second video served from loopback. The test
recorded the native filename, duration and visible frame before observing
the plugin call. The Riina process closed normally after the assertion.

Automatic searches now check for a local file before selecting a provider.
This applies to plugin providers and matches the pinned IINA network-resource
gate. An eligible local file without subtitles waits for discovery and one
credential check when the cached value is empty. The result belongs to that
file and provider. An explicit search takes priority for the same file.

The grouped Windows gate passed strict Clippy, 856 app library tests, 122
widget tests and four visual tests. Thirteen app library tests were ignored.
The new tests cover a stream with a plugin selected and stale credential
results after a file or provider change. The locked Linux build and strict
Clippy passed. The native Wayland retest displayed the same 65-second fixture
through loopback and as a local file in one paused player. The provider
remained idle on the stream, ran on the local file and closed normally with
its player.

- Previous Wayland application SHA-256 `9d0cda6af65d579dcbbef55110f9a762e680b3ba6515acd06e82937bba178d0b`
- Retested Wayland application SHA-256 `a5fdcee5fc4b3acea8e62b6c1a398dfaa77ab737f6e54bb34704bbe2202fa242`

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

### Desktop input and macOS launch follow-up (2026-12-02)

The video area now uses ordinary pointer motion to show the controller and
renew its idle deadline. The headless regression sends motion over paused
video with no button held after the controller has been removed. The native
Wayland replay checks motion within the window, entry from outside and a
pending single-click hide as separate gestures.

The Apple Silicon candidate `1264ac70` passed locked Clippy for all Riina
targets. It includes the AppKit Open URL alternate, restored recent documents,
preserved Quick Settings drafts during player menu editing and initial window
geometry constrained by the macOS visible work area. A Windows core run
passed 296 tests, including the case that reserves title bar space at a
100-percent initial size. Native AppKit interaction requires a bundled run.

The locked cross-build linked both `riina` and `riina-cli`. The bundle
packager's Mach-O validation found matching arm64 architectures and a macOS
13.0 deployment minimum. The Windows host reported an SDK discovery warning
for `xcrun`. The linker used the configured SDK 26 libraries and frameworks.

- Apple Silicon application SHA-256 `65901cf20dd79d1c7d3f9da84c871fe8f90bac698278b2707ed86a1769be4864`
- Apple Silicon launcher SHA-256 `1aa614b3294c0d35715ac14d01cd02fec41266ac62a79e87eb2ff17478fba01e`

The combined source at `33cc60d9` passed formatting, the Python verifier suite
with 90 passes and two skips, and the requirement and reference ledger checks.
The grouped Windows gate also passed strict Clippy, 872 application unit tests,
296 core tests, 131 widget tests and six software-rendered comparisons. It
exercised hover reveal, menu editing that preserves an unfinished Quick Settings
draft, and the placement limit that reserves space for the macOS title bar.
Thirteen application tests were ignored. The Wayland Quick Settings Edit replay
closed normally after timing out while locating the speed entry, before typing
or opening Edit.

The next replay selected Video through its own menu on `b23301fd`. Its 1280 × 800
desktop capture showed a 720 × 440 player with the Video pane visible through
Rotation. The native accessibility tree also ended at Rotation. The replay
had requested a larger client before opening the pane. The follow-up reads
the live client bounds and scrolls inside the pane to reveal the speed field
before it exercises keyboard input and the Edit menu.

The locked Linux build of that source passed four replays on isolated Wayland
desktops. An ordinary click hid the controller on paused video, and both
motion inside the window and re-entry without another move revealed it. Leaving
and re-entering before a pending single-click hide kept the controller visible.
Full 1280 × 800 captures recorded these states on the same paused fixture.

Two distinct clicks toggled pause twice. A double-click at the same point
entered fullscreen without sending a pause command. The video background
drag again moved the 720 × 440 frame from `(280, 180)` to `(368, 234)` with
playback paused. With edge-to-edge Quick Settings, an outside click dismissed
the pane and kept playback paused. The same click with docked Quick Settings
kept the pane open and resumed playback. Each test closed its exact player
normally.

- Linux application SHA-256 `5a4f7d024e863cca33a76563599a114e1ed477d877de783e30078ddb3f8c425b`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Floating controller drag and pointer boundaries (2026-12-02)

The grouped Windows gate at `b23301fd` passed strict Clippy, 873 application
unit tests, 132 widget tests and six software-rendered comparisons. Thirteen
application tests were ignored. The widget dragged the floating bar through two
successive pointer positions. Cancelling restored the original position and
cleared the drag hold. Releasing a second drag saved the new position once.
The input regression checked that leaving starts the fade while the pointer
stays visible, entering renews the time before hiding, and an active drag,
dialog or disabled auto-hide setting protects the controller.

The grouped Windows gate at `1f2ef427` passed strict Clippy, 873 application
unit tests, 134 widget tests and six rendered comparisons. Thirteen
application tests were ignored. The new widget cases dragged the controller
from the right-hand leading edge in a right-to-left layout and preserved the
drag margin when a narrow window made the center snap overlap that margin.

The locked Linux build of `b23301fd` passed both checks on isolated
Wayland desktops. In a 720 × 440 player, the floating bar followed two native
pointer moves to offsets `(43, -22)` and `(79, -45)` from its starting point.
The saved position stayed at `(0.5, 0.1)` during both moves and changed to
`(0.609722, 0.212500)` on release. The released bar kept the position from the
last move. Full 1280 × 800 desktop captures show the bar and the same paused
frame at each step.

In a separate run, a pointer departure hid the bar in 0.243 seconds with a
ten-second idle timeout. Entering the player again restored the bar without a
click or further motion. The player's frame and paused playhead stayed fixed.
Both exact Riina processes exited normally.

- Linux application SHA-256 `019d8ef642693de1409e5f1463c1e46c21671f0539ee3470c885275855d4a3bb`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`

### Timeline preview with an unpressed pointer (2026-12-02)

On the same Wayland build, a native pointer entered the seek slider a quarter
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

### AppKit recent-document ownership (2026-12-02)

The Apple Silicon candidate `8be2fff0` passed locked Clippy with warnings
denied for all Riina targets. The candidate reads AppKit's ordered list for
the idle and player menus, Welcome and plugins, including the zero-item
setting. Playback history and the Welcome resume item retain their own storage.
The locked cross-build linked both the app and launcher. The packager checked
both Mach-O files as arm64 executables with a macOS 13 minimum. Opening and
clearing the system list and restoring bookmarks still need a native bundle
run. The port guide includes those cases.
[Native recent-document procedure](port-development.md#macos-open-recent)

The later Apple Silicon source gate at `ef3f31a0` passed locked Clippy for all
Riina targets. It includes the selected symlink-name fix and AppKit's
right-to-left layout direction for controller placement. The macOS path test
was compiled by the source gate and still needs to run on a Mac.

- Apple Silicon application SHA-256 `9e53b10b56b78488701f04c4cbba1a3b122588418403c2cf79cca099c4336e58`
- Apple Silicon launcher SHA-256 `fc2429aa4fff082ffcbefc43cf8f4b526bff6d9cbc07dca23e2fbecd2692faeb`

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
abrupt edge was one physical pixel right of the pinned reference. The flat
green-frame sidebar sample retained 31.11% of the adjacent video luminance on
Wayland and 52.11% in IINA. The process exited normally. This single background
leaves material and edge treatment open.

- Layout capture SHA-256 `662715f4c385a4371a7402fdc7aa74c38790d8cd0ce23612650a8ee8196d764e`
- Audio capture SHA-256 `2fd30c6a4fdcb6041cf5562bed10daf0c0c110a2742e41cfc58f0fbfa1e941a1`
- Video capture SHA-256 `ffa02237f28deffdb6e4b6bb6ef22ecc9889019769868538e63f3c19374d3cfe`
- Subtitles capture SHA-256 `ae68cc0f7a6414712aa1e74540e2425cbc8eae1c937a7bc3dbc7091df07553d7`

### Quick Settings Edit on Windows (2026-12-02)

The Windows app from `1f2ef427` passed a private desktop replay. A test click
activated the Video speed field, and UI Automation supplied a `1.25` draft.
Native Edit commands selected and deleted the draft. The media, paused
position and 1× speed stayed fixed. UI Automation supplied `1.5`, and Return
alone applied 1.5×. The exact app exited normally, and the active desktop
remained unchanged. This replay covered accessibility value entry and menu
routing. Physical keyboard text entry remains a separate check.

- Windows application SHA-256 `21d70e93dbffd2509f626f3641026be5ed3ce38096b5c794f17f96ffef13423c`
- Reused Windows libmpv SHA-256 `a3708b0be3d3b5d8f1fb4c2e2a43346356471a78060e598dab774d00e8cc05f3`

### Quick Settings track focus through client resize (2026-12-02)

The Windows widget gate at `600e98d5` passed strict Clippy, 134 widget tests
and six rendered comparisons. The widget cases select the last track in each
of the four lists, shrink the client, then reorder the model. The same row
stays visible and keeps its token. Neither layout changes nor model updates
request a track switch.

The Windows private desktop replay selected primary subtitle 7 before
shrinking the client to 285 × 120 logical points at 300% scale. On the prior
app, the final row disappeared from the accessible list. The candidate kept
the whole 78-pixel row at Y 1104–1182 inside the client at Y 858–1218 with both
sidebar-placement preferences. Home restored None, playback stayed paused at
the same position, and each exact player exited normally.

- Windows application SHA-256 `52445600cfbd3382ca949a79b7fedab6a996f23594ce5f640cbb44a25b5cb984`
- Windows baseline and reused engine match the hashes in the preceding Edit replay.

The locked Linux build of `600e98d5` passed the same resize sequence on native
Wayland. The 1280 × 800 desktop captures confirmed that both painted clients
measured 285 × 120 before checking the focused row. The baseline reported
the selected subtitle at Y 135–161 relative to its client. The candidate kept
the whole row visible at Y 89–115. Home restored None in both runs. The same
fixture stayed paused at its original playhead, and both exact players exited
normally.

- Linux application SHA-256 `221c72a6c389800a2bc57db0444b6f17e0d01cf1bf796c3e6c5fc4137b165bf2`
- Linux baseline application SHA-256 `72d490244c7108cab59b50d6ea04d59d9037ef94f3045087864fb7d32ec07943`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland baseline capture SHA-256 `9b8eaef0c2d959742945dfe0d9148b5a4ccdf223bf89d3899f9bbd3a592aa91d`
- Wayland candidate capture SHA-256 `f90b4d2ed3070bf71a3499cf605ec6a7da206f4803e80034f1057dfce9eaed84`

### Welcome recent file checks (2026-12-02)

The Windows app test harness at `1e70a7d7` passed 874 tests, with 13 marked
ignored. Its isolated player worker exercised Welcome's pending resume
check, shared recent-file selection, and clearing history followed by a new
resume point. The path tests also covered duplicate aliases, a missing
file, and rejection of a result after the window's recent state was retired.

The grouped Windows check at `65611b6b` also verified that reopening Welcome
with the same paths cannot revive a result from a retired file check. Strict
Clippy, 874 app library tests, 135 widget tests and six rendered comparisons
passed.

The Apple Silicon source gate at `1ef21735` passed locked Clippy with
warnings denied for all Riina targets. That candidate includes the background
Welcome file check, per-entry replacement of stale AppKit bookmarks, and
reconstruction of an unavailable folder URL. The locked build linked both
arm64 executables and the packager's metadata reader confirmed a macOS 13.0
minimum. Native bookmark recovery and Welcome behavior on macOS still need
a native run.

- Apple Silicon application SHA-256 `0168abef64e08876c06e1cbc5264eba5bbcad7af0f0a9369f1e14ff8d7cc30f1`
- Apple Silicon launcher SHA-256 `9ae52ec9a9ab5a69715efd4e3b304e642e470dea927c15d5b9c4ab3229347a55`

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

### Desktop Open Recent registration (2026-12-02)

The grouped Windows check at `d7274c72` passed strict Clippy, 875 app library
tests, 135 widget tests and six rendered comparisons. The new tests confirmed
that desktop registration resolves existing files only and that clearing the
list drops queued requests, rejects an in-flight result and permits a later
file to register.

The locked Linux x64 build at the same revision passed strict Clippy and 17
recent-file tests. Its isolated Wayland replay opened `Recent #50%.avi`,
registered it in the profile and XBEL, and used **File > Open Recent > Clear
Menu**. The fixture's escaped URL appeared in the desktop file. Clearing
removed Riina's entry and kept the seeded entry for the other application.
The paused playhead stayed in place and the exact player exited normally.

- Linux application SHA-256 `40c3aa19eeabfb7044c8ddd22331fded002b70893677f65cce847ae4facd9478`
- Reused Linux libmpv SHA-256 `84813585bde6083eed5b6ffd03934cf3537eca4852cabd4f37436a885a93b1cb`
- Wayland desktop capture SHA-256 `393f0a4e61f750291667b2b821f11aa8c17ad45ab9de4857587bd2331a47b2f2`

The grouped Windows gate at `bb4cadcd` passed strict Clippy, 876 app tests,
135 widget tests and six rendered comparisons. Thirteen app tests were ignored
by the outer harness. The desktop recent-file queue regression checks that
clearing retires both unresolved paths and registrations that were already
prepared. New registrations follow the clear on the desktop writer.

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
