# Current status

Riina is a working media player for Windows 11 x64. Full feature, behavior
and visual parity with IINA v1.5.0 remain active goals.
[Product contract](product-spec.md)

## Current Windows release

**Riina 0.5.1** ships as an installer and portable ZIP from source commit
`3113ad0a140a`. Both packages use the same verified playback engine with the
Matroska field-order fix. Package checks covered native playback, install,
reinstall, profile preservation and uninstall.

[Release downloads](https://github.com/deminden/riina/releases/tag/v0.5.1) ·
[Release notes](release-notes/0.5.1.md) ·
[Exact-package evidence](verification.md#051-windows-release-2026-11-27)

## Platforms

| Platform | Verified scope | Open work |
|---|---|---|
| Windows 11 x64 | Supported release target with native D3D11 video. Development checks include high-DPI controls and owned dialogs | Visible playlist drag, installed Jump Lists, physical HDR and audio, broader displays and matched IINA captures |
| macOS | Apple Silicon app and launcher cross-linked with a macOS 13 minimum | Native bundle, visible playback, input, menus, dialogs, fullscreen and shutdown |
| Linux x64 | Full application builds and isolated X11 and Wayland runs for playback, playlist transfers and accessibility | Broader compositor, desktop service, hardware and packaging coverage |
| Other Windows targets | Verification pending | Windows on ARM64 and other Windows versions |

The macOS and Linux application ports are in development.
[Port setup and acceptance checks](port-development.md)

## Implemented workflows

- Play local files, folders and stream URLs. Build playlists, navigate chapters,
  reopen recent items and resume from playback history.
- Use floating or docked playback controls, keyboard shortcuts, Music Mode,
  fullscreen and Picture in Picture. Timeline previews show time, chapters and
  available thumbnails. Volume defaults to 0–100%, with an optional 200% range.
- Change video, audio and subtitle tracks in Quick Settings. Adjust speed,
  filters, timing and appearance, or add external tracks.
- Configure Settings, shortcuts and sidebars. Use screenshots and Live Text
  where the platform's capture and recognition services are available.
- Install plugins and use online subtitles and online-media helpers. API and
  service coverage varies. [Requirement inventory](parity.csv) ·
  [Plugin compatibility](plugin-compatibility.csv)

## Development verification

- **Windows controls.** Widget and rendered checks cover controller dragging
  and timeline hover. Private desktop replays verified Quick Settings text entry,
  speed drafts during resize and Layout focus across a fullscreen round trip.
  At 300% scaling, the speed slider and custom aspect draft fit inside the
  measured minimum player client and still accepted keyboard input after resize.
  The native sizing check preserves minimum and locked aspect sizes when the
  menu wraps.
  [Controller and timeline](verification.md#timeline-preview-with-an-unpressed-pointer-2026-12-02) ·
  [Speed drafts](verification.md#quick-settings-speed-draft-through-client-resize-2026-12-02) ·
  [Slider and preset focus](verification.md#quick-settings-slider-and-preset-focus-through-client-resize) ·
  [Layout](verification.md#windows-fullscreen-layout-and-folder-ownership-2026-12-02)
- **Windows desktop media.** An isolated system media registration published
  cover art and cleared it when the track changed. The pinned-engine test also
  confirmed that queued desktop seeks leave replacement media in place.
  [Desktop media checks](verification.md#windows-desktop-artwork-stream)
- **Files and playlists.** The Windows folder picker kept its owner while the
  other player closed. Hidden-window OLE checks covered the destination playlist
  reveal. Current source tracks the originating drag through a return and
  refreshes the preview when modifiers change. The visible Windows gesture and
  native macOS gesture are pending. Isolated X11 and Wayland runs covered
  ordered transfer, cancellation and source reordering. The X11 smoke runner
  can repeat the entire gesture in one private session.
  [Windows picker](verification.md#windows-fullscreen-layout-and-folder-ownership-2026-12-02) ·
  [Windows drag](verification.md#windows-playlist-drag-handoff-2026-12-02) ·
  [X11](verification.md#x11-playlist-transfer-2026-12-02) ·
  [Wayland](verification.md#wayland-playlist-transfer-2026-12-02)
- **Desktop recent files.** X11 and Wayland runs covered responsive playback
  during a delayed bookmark read, concurrent registrations, and pending clears
  at shutdown. The Wayland app also respected a live privacy change while a
  registration was queued and resumed desktop recording when re-enabled, with
  both the GSettings keyfile backend and a private dconf service.
  The installed Windows Jump List check remains open.
  [Windows and Linux checks](verification.md#desktop-open-recent-registration-2026-12-02)
- **Linux application.** Isolated X11 and Wayland runs verified visible playback,
  fullscreen restoration and shutdown. Wayland also covered file selection,
  Quick Settings text input and plugin text composition. The accessible Video
  aspect preset stayed visible and keyboard-operable in compact X11 and Wayland
  checks. The current rail also passed a Wayland replay that sampled both edges
  of the selected preset after resizing.
  [X11 playback](verification.md#x11-playback-and-fullscreen-smoke-2026-12-03) ·
  [Wayland playback](verification.md#wayland-smoke-check-and-file-open-preferences-2026-12-02) ·
  [Quick Settings](verification.md#quick-settings-edit-on-wayland-2026-12-02) ·
  [Text composition](verification.md#contextual-edit-followed-by-wayland-composition-2026-12-02) ·
  [Preset resize](verification.md#quick-settings-slider-and-preset-focus-through-client-resize)
- **macOS recent documents.** The linked Apple Silicon build includes AppKit
  recent documents and background startup bookmark recovery. Native behavior
  awaits a Mac run.
  [Linked build](verification.md#welcome-recent-file-checks-2026-12-02) ·
  [Native procedure](port-development.md#macos-open-recent)

## Remaining acceptance work

1. Close remaining IINA workflows in player input, playlists, file opening,
   history and window management.
2. Compare the complete interface against matched IINA captures across themes,
   layout sizes, focus states, scrolling and display scales.
3. Complete plugin conformance, localization and native accessibility coverage.
4. Verify the macOS and Linux application lifecycle on their target desktops.
5. Test HDR color and audible or pass-through audio on hardware, with broader
   display, GPU, DPI and monitor coverage.
6. Verify each final package, its notices and its exact source and engine identity.

[Implementation plan](implementation-plan.md) ·
[Platform differences](platform-differences.md) ·
[Visual reference ledger](visual-reference-audit.csv)
