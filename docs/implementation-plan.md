# Implementation plan

Read [current status](status.md) for completed work and
[the product contract](product-spec.md) for acceptance requirements.
The baseline remains IINA v1.5.0.

## Next work

Close end-to-end behavior gaps in Quick Settings input, folder/playlist/history
flows and window transitions, then compare the main player and its menus against
the pinned captures. Keep each batch local until related changes and checks fit.

Start each follow-up from the dated [verification record](verification.md).
The November and December batches exercised playlist editing, Control settings,
and the Log Viewer on Windows and isolated Linux desktops. Carry the remaining
input and accessibility cases forward when extending those workflows. For the
native macOS pass, use the built application bundle to check visible playback,
background-window input, dialog ownership, and normal shutdown. The
[port development guide](port-development.md) lists the reproduction steps.

Playlist rows start an in-player reorder. Pinned IINA also copies selected rows
to another player's playlist through native drag and drop. Windows now hands
off the ordered references through OLE and reuses the destination's native drop
validation and insertion. IINA writes the rows in source queue order. Its
destination classifies the references and sorts and deduplicates local files
before inserting them. X11 and Wayland have desktop evidence for the two-player
gesture, including source selection and playback, insertion, cancellation and
return to origin. The macOS adapter starts an AppKit dragging session and
distinguishes a peer drop from a return to the original view. Complete the
live Windows and macOS passes, including two players in the same process.

For interface work, start with the pinned player and Quick Settings captures
listed below. Use the same fixture and state across the reference and candidate.
Keep narrow layout, focus, and interaction checks with the surface being changed.

## Earlier playback workflow batches

The 4.1.0 release collects these completed batches:

- [Quick Settings numeric editing and focus](../tests/visual/windows-quick-settings-input-2026-10-19.json):
  delay/speed drafts, submission/cancellation, observed updates and controller auto-hide.
- [Category traversal](../tests/visual/windows-quick-settings-navigation-2026-10-19.json):
  one category Tab stop, arrows/Home/End, visible focus and narrow scrolling.
- [Windows menu input](../tests/visual/windows-system-menu-alt-2026-10-19.json):
  framed-owner routing and lost Alt release recovery after the native menu loop.
  Retain Windows menu-bar navigation between the first and second Escape.
- [Player proportions](../tests/visual/windows-player-proportions-2026-10-19.json):
  balanced floating transport, bounded theme selection, aligned Layout symbols,
  centered controller previews and explicit narrow scroll-page geometry.

Use those records for tested scope and remaining gaps. Other DPI, input layouts,
IME, cross-application cancellation and matched macOS interaction remain separate
acceptance work. Next exercise folder/playlist/history and window transitions as
complete workflows, retaining the playback/fullscreen regression gates below.

The [track-list follow-up](../tests/visual/windows-quick-settings-tracks-2026-10-19.json)
adds shared Audio/Video/subtitle list ownership, repeated-key traversal, row reveal
and flexible language badges. Native checks cover all four selectors and narrow
light Audio. Continue Quick Settings work on the remaining page focus graph,
modified native-menu shortcuts while a panel owns focus, accessibility action
bounds and matched macOS control geometry. The local
[settings/viewport follow-up](../tests/visual/windows-settings-viewport-2026-10-20.json)
clips Windows artwork above the controls and playlist and removes it when
hidden. The compact controller now keeps the timeline and metadata visible at
rest, and its timeline follows the measured REF-22 placement. Continue with
matched typography and materials, audio/video playlist handoffs, no-art and
subtitle states, and application-port runtime.

The 4.2.0 workflow batch adds keyboard-operated equalizer naming, optical
play-glyph centering, separate Music Mode transport/window controls, independent
pane scroll positions and visible playlist rows with a compact six-action footer.
The original portable-only 4.2.0 package reset Audio after Layout in a 285 x 141 client despite
headless coverage. The local follow-up now tracks animated positions and passed
Audio/Layout and Audio/Video round trips in a 285 x 160 client at 300% DPI.
The [refreshed 4.2.0 release](../tests/visual/windows-release-4.2.0-refresh-2026-10-20.json)
includes that follow-up and the playback-input fixes, with installer and portable
downloads verified against the same application source and engine.
Broader page/side/DPI combinations and model/geometry changes remain acceptance
work. Fit to Screen is shrink-only upstream; verify centering and client bounds
without expecting a small window to enlarge.
It also fixes first-click slider input, quiet paused-media Music Mode transitions
and Windows watch-later path identity. See the dated workflow record in
[verification](verification.md) for final tested scope rather than treating these
implementation changes as complete acceptance.

Windows 11 x64 is the supported release target. Isolated Linux desktop sessions
cover specific application playback and lifecycle workflows. The Apple Silicon
cross-build links the application and launcher. See [verification](verification.md)
for the tested scope. Physical HDR, pass-through audio and other display and DPI
combinations still need equipment.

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
