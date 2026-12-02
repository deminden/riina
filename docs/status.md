# Current status

Riina is a working media player for Windows 11 x64. The compatibility baseline
is **IINA v1.5.0** at `fbcff4df7183b335880396af0655f6bb89d46442`. Full feature,
behavior and visual parity remain active goals. [Product contract](product-spec.md)

## Current Windows release

**Riina 0.5.1** ships as an installer and portable ZIP from source commit
`3113ad0a140a`. Both use the same verified playback engine with the Matroska
field-order fix. Verification covered the extracted package, native playback,
installation, reinstall, profile preservation and uninstall.
[Release downloads](https://github.com/deminden/riina/releases/tag/v0.5.1) ·
[Exact-package evidence](verification.md#051-windows-release-2026-11-27) ·
[Package and engine checksums](native-distribution-audit.json)

## Platforms

| Platform | Verified scope | Open work |
|---|---|---|
| Windows 11 x64 | Supported release target with native D3D11 video | Physical HDR and audio, broader DPI and display combinations, matched IINA captures |
| macOS | Apple Silicon app and launcher cross-linked. Both declare macOS 13 as their minimum | Native bundle, visible playback, input, menus, dialogs, fullscreen and shutdown |
| Linux x64 | Application builds and isolated X11 and Wayland desktop runs | Broader compositor, desktop service, hardware and packaging coverage |
| Other Windows targets | Outside the verified platform scope | Windows on ARM64 and other Windows versions |

Linux Wayland evidence covers visible playback, fullscreen restoration, file
selection and normal shutdown. On X11 and Wayland, a drag between two players
opens the receiving playlist before release, and cancellation preserves both
queues. The macOS minimum describes the linked executables.
[Wayland playback](verification.md#wayland-smoke-check-and-file-open-preferences-2026-12-02) ·
[Wayland transfer](verification.md#wayland-playlist-transfer-2026-12-02) ·
[X11 transfer](verification.md#x11-playlist-transfer-2026-12-02) ·
[Apple Silicon build](verification.md#welcome-recent-file-checks-2026-12-02)

## Implemented workflows

- Play local files, folders and stream URLs. Build playlists, navigate chapters,
  reopen recent items and resume from playback history.
- Use floating or docked playback controls, keyboard shortcuts, Music Mode,
  fullscreen and Picture in Picture. Timeline previews show time, chapters and
  available thumbnails. Volume defaults to 0–100%, with an optional 200% range.
- Inspect and change video, audio and subtitle tracks in Quick Settings. Adjust
  speed, filters, timing and appearance, or add external tracks.
- Configure Settings, shortcuts and sidebars. Use screenshots and Live Text
  where the platform's capture and recognition services are available.
- Install plugins and use online subtitles and online-media helpers. Individual
  APIs and services have different coverage.
  [Requirement inventory](parity.csv) · [Plugin compatibility](plugin-compatibility.csv)

## Development checks

- **Windows controller and timeline.** Grouped checks covered drag cancellation,
  saving on release, right-to-left placement, narrow-window bounds and pointer
  enter/leave. The latest batch passed 135 widget tests and six rendered
  comparisons.
  [Controller checks](verification.md#floating-controller-drag-and-pointer-boundaries-2026-12-02) ·
  [Timeline checks](verification.md#timeline-preview-with-an-unpressed-pointer-2026-12-02)
- **Windows Quick Settings Edit.** The private desktop replay verified
  accessibility entry, native Select All and Delete, and explicit Return
  submission during paused playback. Resize checks kept the focused subtitle
  row and unsubmitted speed draft visible. The Layout desktop check kept its
  placement control focused across both sides and a fullscreen round trip.
  [Quick Settings Edit](verification.md#quick-settings-edit-on-windows-2026-12-02) ·
  [Speed draft on resize](verification.md#quick-settings-speed-draft-through-client-resize-2026-12-02) ·
  [Track focus on resize](verification.md#quick-settings-track-focus-through-client-resize-2026-12-02) ·
  [Layout and playlist callbacks](verification.md#windows-layout-and-playlist-callbacks-2026-12-02) ·
  [Fullscreen Layout](verification.md#windows-fullscreen-layout-and-folder-ownership-2026-12-02)
- **Windows folder picker.** With two players open, the picker kept its
  original owner while the other player closed. Cancel restored that owner,
  and the next selection opened a new player.
  [Folder ownership](verification.md#windows-fullscreen-layout-and-folder-ownership-2026-12-02)
- **Windows playlist drag.** The isolated Windows test verified that the
  receiving player's hover timer can fire during a native drag loop. The
  full pointer transfer between visible players remains open.
  [Drag handoff](verification.md#windows-playlist-drag-handoff-2026-12-02)
- **Native Wayland input.** Desktop replays covered controller drag, ordinary
  timeline hover, Quick Settings Edit, track focus during resize, and
  contextual composition in a plugin sidebar. The Layout replay kept its
  focused placement control visible when moving between sides, including
  during fullscreen and after restoring the short window.
  [Timeline hover](verification.md#timeline-preview-with-an-unpressed-pointer-2026-12-02) ·
  [Quick Settings](verification.md#quick-settings-edit-on-wayland-2026-12-02) ·
  [Track focus on resize](verification.md#quick-settings-track-focus-through-client-resize-2026-12-02) ·
  [Text composition](verification.md#contextual-edit-followed-by-wayland-composition-2026-12-02) ·
  [Layout relocation](verification.md#wayland-layout-relocation-2026-12-02)
- **AppKit recent documents.** The player and application menus, Welcome and
  plugins use AppKit's recent-document list. Selected symlink names and
  stale bookmark recovery are included in the checked Apple Silicon build.
  Native use still needs a Mac run.
  [Linked bookmark recovery build](verification.md#welcome-recent-file-checks-2026-12-02) ·
  [Native procedure](port-development.md#macos-open-recent)
- **Welcome recent files.** File availability and alias checks run in the
  background. Windows application tests covered resume selection, alias
  filtering and discarding results when Welcome reopens with the same files.
  [Welcome verification](verification.md#welcome-recent-file-checks-2026-12-02)
- **Desktop recent files.** Windows and Linux resolve paths for desktop
  registration and serialize native clears in the background. Windows tests
  cover pending lookups and the order of registrations after Clear Menu. A
  Wayland replay verified registration and clearing in the real desktop
  bookmark store on an isolated profile.
  [Desktop recent-file checks](verification.md#desktop-open-recent-registration-2026-12-02)

## Remaining acceptance work

1. Close missing IINA behavior, including the remaining Quick Settings input,
   playlist, file-opening, history and window workflows.
2. Compare each interface surface with matched IINA captures in both themes,
   including narrow layouts, focus, scrolling and other display scales.
3. Complete plugin conformance, localization and native accessibility coverage.
4. Verify the macOS and Linux app lifecycle across playback, input, dialogs,
   fullscreen, window ownership and shutdown.
5. Measure HDR color and audible or pass-through audio on hardware, and cover
   more display, GPU, DPI and monitor arrangements.
6. Verify each final package, its notices and its exact source and engine identity.

[Implementation plan](implementation-plan.md) ·
[Platform differences](platform-differences.md) ·
[Visual reference ledger](visual-reference-audit.csv)
