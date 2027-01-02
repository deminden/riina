# Current status

Riina is a working media player for Windows 11 x64. Full feature, behavior
and visual parity with IINA v1.5.0 remain active goals.
[Product contract](product-spec.md)

## Current Windows release

**Riina 0.9.2** ships as an installer and portable ZIP with the same playback
engine as 0.7.0, built on mpv 0.42.0. Its release checks cover native playback, install,
reinstall, profile preservation and uninstall of the exact packages.

[Release downloads](https://github.com/deminden/riina/releases/tag/v0.9.2) ·
[Release notes](release-notes/0.9.2.md) ·
[Engine and package evidence](verification.md#091-windows-release-2026-12-27)

## Platforms

| Platform | Verified scope | Open work |
|---|---|---|
| Windows 11 x64 | Supported release target with native D3D11 video. Development checks include high-DPI controls and owned dialogs | Visible playlist drag, installed Jump Lists, physical HDR and audio, broader displays and matched IINA captures |
| macOS | [Apple Silicon development bundle](verification.md#apple-silicon-playback-and-document-opens-2026-12-26) verified visible playback, fullscreen restoration, file and folder opens, two players and shutdown on macOS 26.3.1 | Input, menus, dialogs, recent documents, other displays, audio and HDR |
| Linux x64 | Full application builds and isolated X11 and Wayland runs for playback, playlist transfers and accessibility | Broader compositor, desktop service, hardware and packaging coverage |
| Other Windows targets | Verification pending | Windows on ARM64 and other Windows versions |

The macOS and Linux application ports are in development.
[Port setup and acceptance checks](port-development.md)

## Verified development scope

The [README](../README.md#what-riina-can-do) describes the main playback and
settings workflows. Use the [requirement inventory](parity.csv) and
[plugin compatibility matrix](plugin-compatibility.csv) for feature-level gaps.

| Area | Verified development scope |
|---|---|
| Player controls | Private Windows desktop checks cover Quick Settings text, resizing at 300% scale and Layout focus through fullscreen. Isolated Wayland checks cover text input, plugin composition and compact Video preset navigation on both sidebar edges. [Windows controls](verification.md#quick-settings-slider-and-preset-focus-through-client-resize) · [Wayland controls](verification.md#quick-settings-edit-on-wayland-2026-12-02) |
| Input profiles | Windows widget tests and an isolated Wayland run verified that custom profiles replace default playback shortcuts while fixed application shortcuts stay available. [Keyboard evidence](verification.md#custom-input-profiles) |
| Playback timeline | Windows headless tests cover unavailable ranges and pause ownership through buffering. Native seek tests cover media replacement. Wayland checks cover pointer drags and live-stream recovery. Wayland and X11 compare the painted rail with accessibility bounds during resize. [Playback checks](verification.md#player-controls-and-menus) |
| Playlist completion | Isolated Linux desktops verified the visible final frame, restart, pause on automatic advance and normal shutdown after the queue ends. The native Windows Playback menu replay verified advance and restart in the same frame. [Playlist end evidence](verification.md#playlist-end-policy-and-visible-restart) |
| Files and playlists | Windows checks cover folder-picker ownership and hidden-window OLE callbacks for files, URLs and plain text. Visible X11 and Wayland transfers cover ordered copy, cancellation and source reordering while paused. Open Recent on Windows and desktop opens on Sway and Labwc reuse the same player during and after loading. Sway exercised urgency and focus policies. Labwc focused the reused player with a launcher token and ignored its reuse. [Transfer evidence](verification.md#files-and-playlists) · [Duplicate-open evidence](verification.md#repeated-desktop-document-opens) |
| Screenshots | Windows tests cover ordered capture delivery, screenshot formats and decoder fallback. A separate Wayland client read clipboard-only JPEG XL captures without changing paused playback. [Capture evidence](verification.md#screenshot-delivery) |
| Desktop media | Windows native tests verified artwork, playback rate and repeat publication. Profile tests cover the macOS command refresh and Windows skip fallback. The isolated Wayland client verified rate changes, paused playlist repeat, stale seek rejection and session withdrawal on Stop. [Key profile evidence](verification.md#desktop-media-key-profiles) · [Wayland evidence](verification.md#linux-desktop-artwork) |
| Window pause | Private Windows and X11 runs verified minimize and restore. X11 also checked Settings focus, external focus and restore after replacing the file. The source gate covers a replacement queued before the worker reports a new media generation. [Window pause evidence](verification.md#automatic-pause-during-window-transitions) |
| Recent documents | Wayland checks cover live privacy changes with both GSettings keyfile and dconf. AppKit integration and bookmark recovery are in the linked Apple Silicon build. [Desktop evidence](verification.md#desktop-open-recent-registration-2026-12-02) |
| Linux lifecycle | Full Linux x64 app builds ran visible playback, fullscreen restoration and shutdown on isolated X11 and Wayland desktops. [X11 evidence](verification.md#x11-playback-and-fullscreen-smoke-2026-12-03) · [Wayland evidence](verification.md#wayland-smoke-check-and-file-open-preferences-2026-12-02) |

The playlist sidebar and Music Mode support title-prefix selection without
starting playback. Private Windows and isolated Wayland runs verified Unicode
selection in both surfaces with the current file paused. Isolated X11 runs
checked the same two Unicode selection paths. An isolated Sway input method
also verified preedit and commit in both playlist surfaces.
[Windows evidence](verification.md#windows-layout-and-playlist-callbacks-2026-12-02) ·
[X11 evidence](verification.md#x11-playlist-transfer) ·
[Wayland composition evidence](verification.md#playlist-composition-and-focus-ownership)

Quick Settings track lists also support prefix selection. The Wayland replay
confirmed independent primary and secondary subtitle choices, window resizing
from track-list focus, and composition after moving into the playlist.
[Track selection evidence](verification.md#quick-settings-track-prefix-selection)

The isolated Wayland Music Mode comparison matched REF-22's artwork frame,
client size and both clock labels. The comparison records differences in
material, typography, corners and seek-thumb placement.
[Music Mode comparison](verification.md#ref-22-music-mode-with-matching-clock-labels)

## Remaining acceptance work

1. Close remaining IINA workflows in player input, playlists, file opening,
   history and window management. Verify visible Windows and macOS playlist
   transfers, installed Windows Jump Lists and native macOS recent documents.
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
