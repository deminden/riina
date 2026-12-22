# Implementation plan

Read [current status](status.md) for completed work and
[the product contract](product-spec.md) for acceptance requirements.
The baseline remains IINA v1.5.0.

## Next work

- **Quick Settings and player input.** Verify Edit on macOS. Extend focus
  traversal, accessibility and input-method coverage in narrow clients and
  both sidebar placements. Include [native track composition](verification.md#native-quick-settings-track-composition)
  and modified shortcuts while a track list owns focus. Keep compact Video
  presets and Layout fullscreen round trips in the regression sweep. Measure
  the Windows client in compact layouts because the native menu can wrap at high DPI.
  Keep the comparison between reported timeline bounds and the rendered rail
  in the desktop resize and floating-controller drag sweep.
  [Floating controller bounds](verification.md#floating-controller-resize-and-accessibility)
  [Windows](verification.md#windows-fullscreen-layout-and-folder-ownership-2026-12-02) ·
  [Wayland](verification.md#wayland-layout-relocation-2026-12-02)
- **Files, playlists and history.** Verify drag-and-drop between two visible
  players in one process on Windows and macOS. Cover insertion, cancellation,
  copy modifiers and return to the source playlist while observing the selected
  rows, queues, paused playheads and owning windows.
  [Windows pointer transfer](verification.md#windows-playlist-pointer-transfer) ·
  [macOS desktop integration](port-development.md#desktop-integration-checks).
  Keep both Wayland duplicate-open replays in the desktop sweep. Sway covers
  urgency and focus policy. Labwc covers focus from a real launcher token and
  rejection of token reuse. Keep the Windows pre-realization duplicate-open
  test in the source gate and check foreground activation from Explorer and
  Open Recent in an ordinary Windows desktop session. Run the
  [Explorer open check](verification.md#extracted-application-and-desktop-checks)
  after changing launch or window policy.
  [Duplicate-open evidence](verification.md#repeated-desktop-document-opens)
  Verify [native playlist composition](verification.md#native-playlist-composition)
  on Windows and macOS. Keep sidebar and Music Mode title selection, repeated
  keys and a paused playhead in the regression sweep.
  [Windows keyboard evidence](verification.md#windows-layout-and-playlist-callbacks-2026-12-02) ·
  [Wayland keyboard evidence](verification.md#wayland-playlist-keyboard-selection)
  Check AppKit recent documents and bookmark recovery and the [installed
  Windows Jump List](verification.md#windows-taskbar-jump-list). Keep the
  Wayland privacy check for keyfile and dconf in the desktop regression sweep.
  [Native Open Recent procedure](port-development.md#macos-open-recent) ·
  [Desktop recent-file evidence](verification.md#desktop-open-recent-registration-2026-12-02).
- **Desktop media controls.** Check Apple Now Playing on hardware. Verify
  Windows rate, repeat and transport through the shell's desktop client.
  On macOS, check compact Control Center after a live change to the active
  key profile. [Native key profile check](port-development.md#macos-now-playing-key-profiles)
  Keep the Wayland transport and artwork scenario in the regression sweep.
  It checks rate changes, pause and repeat during navigation, seeks across
  track changes and artwork withdrawal on Stop.
  [Windows evidence](verification.md#windows-desktop-artwork-stream) ·
  [Linux evidence](verification.md#linux-desktop-artwork)
- **Player interface.** Compare the floating controller, Music Mode, Quick
  Settings and the application menus against the same IINA media, frame,
  appearance and size. Include focus and interaction in each comparison.
  The compact Music Mode replay checks the artwork frame, client size and
  both clock labels. Measure the remaining layout and material differences
  and repeat for other states. [Music Mode comparison](verification.md#ref-22-music-mode-with-matching-clock-labels)
- **Application ports.** Run the bundled Apple Silicon app on a Mac. Check
  visible playback, background-window input, dialog ownership, fullscreen,
  recent documents and shutdown. Extend the Linux coverage across X11,
  Wayland and desktop services.
- **Release acceptance.** Run the source gate, native engine suite and exact
  package checks before publishing. Physical HDR, pass-through audio and
  broader DPI and display combinations need equipment.

Use the [verification evidence index](verification.md#evidence-index) to choose
which checks to repeat. Group related implementation and verification locally.

## Work order

### 1. Close missing behavior

Use [parity.csv](parity.csv) and [plugin-compatibility.csv](plugin-compatibility.csv)
to choose a missing workflow by user impact and dependency order. Inspect the
pinned source's ownership and lifecycle, implement shared typed behavior, connect
platform adapters, and record implementation separately from verification.

Prioritize incomplete workflows over cosmetic polish. Keep the complete IINA
scope, existing defaults and the default-off 200% volume extension.

### 2. Close interface differences one surface at a time

Use the [interface checklist](interface-parity-plan.md),
[visual specification](visual-spec.md) and [reference ledger](visual-reference-audit.csv).
For each surface:

1. Select a usable IINA reference and record state, scale, dimensions and media.
2. Capture the corresponding Riina state and identify measurable differences.
3. Correct layout, text, icons, materials and interaction together.
4. Recheck both themes, compact/narrow layouts, focus and scrolling.
5. Update the ledger with evidence and remaining gaps.

The immediate comparison set is the floating controller (REF-20), Layout
(REF-21), Music Mode (REF-22), Audio (REF-23), Video (REF-24), Subtitles (REF-25)
and the menu families (REF-26-45). Do not mark a surface complete from source
sizes or compilation alone.

Materials follow the host platform: Liquid Glass on macOS, Mica/Acrylic on
Windows, and available compositor materials or a documented fallback on Linux.
Playback overlays use video as their backdrop. Compare light/dark appearance,
transparency, Battery Saver and High Contrast behavior separately.

### 3. Develop the application ports alongside shared work

Preserve portable feature boundaries. Follow [port development](port-development.md)
and ADRs [0004](adr/0004-shared-gl-application-ports.md) and
[0005](adr/0005-macos-picture-in-picture.md). Support requires a full application
build plus visible playback, input, dialogs, fullscreen and shutdown evidence.
Library-only checks do not establish a supported port.

### 4. Prepare verified Windows release candidates

Follow [development and packaging](development.md#release-candidates).
Reuse a native-engine artifact only when its full build identity matches.
Run packaging tests even on the reuse path, then test the extracted executable.
Keep notices and source access tied to the exact package. Public updates follow
[AGENTS.md](../AGENTS.md); ordinary development stays local.

## Regression gates

Keep these checks in the focused Windows sweep:

- Continuous volume changes preserve video, client bounds and native menu identity.
- Fullscreen entry, controller hide/reveal and exit preserve visible playback.
  The controls popup is one physical scanline shorter only in fullscreen; the
  video host and mpv child retain full monitor bounds.
- Wide, standard, portrait and audio playlist transitions keep usable window
  placement. Include audio-to-video transitions, small controls and enlargement.
- Sidebars retain their selection, width and placement across save/restart;
  resizing does not overwrite unrelated preferences.
- Moving the player keeps host, controls and mpv child aligned in screen position
  and size. Diagnose stationary patches with before/after full-desktop captures.
- Opening, cancellation, owner-close and normal shutdown leave no stale process.

Run the [screenshot clipboard check](port-development.md#isolated-wayland-playback-check)
when changing capture, decoding or clipboard ownership. Keep the worker and
queue regression tests in the grouped source gate.

Run the [live timeline replay](verification.md#live-stream-and-timeline-recovery)
when changing seek routing, timeline availability or the playback clock.

Keep the [end-of-file replay](verification.md#playlist-end-policy-and-visible-restart)
in the playlist and lifecycle sweep. It checks final-frame retention, restart,
automatic advance and normal shutdown when the queue is exhausted.

Keep the [X11 window pause replay](port-development.md#isolated-x11-playback-check)
in the lifecycle sweep. It checks focus handoff, minimize and restore, and a
paused replacement in the same window. The Windows source gate covers a
replacement queued before the decoder publishes its next media generation.

Use [Verification](verification.md) for commands and evidence requirements.

## Architecture constraints

Keep domain state, preferences and playback policies portable. Put native handles,
windowing, file dialogs, shell actions and OS lifecycle behind platform adapters.
The playback worker must stop before its presentation surface is released.
Preserve the single Windows event router, deferred geometry updates and stable
native-menu ownership described in [ADR 0003](adr/0003-native-presentation-boundary.md).

Use small modules, explicit ownership and typed intent. Develop independently
from observable IINA behavior and documented APIs. Run long checks asynchronously
and continue independent work; record which revision they cover.
