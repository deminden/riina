# Platform differences and validation gaps

Windows 11 x64 is the supported application target. macOS and Linux application
ports remain in development. This page records deliberate adaptations and
unverified boundaries; [status](status.md) summarizes overall progress.

## Rendering and materials

Exactly one stage converts Windows native video for the display. The player
checks the display's mode when its window moves and every two seconds.

| Display mode | SDR source | Wide-gamut SDR source | HDR source | ICC preference |
|---|---|---|---|---|
| Plain SDR | sRGB surface | sRGB surface | Tone-mapped to SDR | libmpv applies the display's profile |
| SDR with automatic color management | sRGB surface, values unchanged | BT.2020 surface | Tone-mapped to linear scRGB, which keeps wide colors | No effect; Windows applies the profile |
| HDR | sRGB surface at the Windows SDR brightness | Chosen by libmpv | HDR10 (PQ), or SDR when HDR is off for the player | No effect; Windows manages the display |

The [color policy](../crates/core/src/color_output.rs) holds these choices.
Shared rendering presents SDR and follows the ICC preference.
The same-frame movie comparison and PQ/HLG/SDR file transitions are recorded in
[the contrast review](../tests/visual/windows-hdr-contrast-review-2026-11-09.json).

| Area | Implementation or adaptation | Still needs verification |
|---|---|---|
| Windows video | Native D3D11 presentation is the default; `--shared-gl` selects SDR GL composition | HDR/color calibration, display changes, drivers and full DPI/monitor coverage |
| macOS video | The Apple Silicon app and launcher cross-link. The player uses shared Slint/OpenGL rendering | Playback, dialogs, fullscreen and shutdown in a native bundle |
| Linux video | The shared Slint/OpenGL app runs on isolated X11 and Wayland desktops | Wider compositor, desktop service and hardware coverage |
| Windows window materials | Mica on persistent windows; Desktop Acrylic on selected auxiliary/transient windows | Visible pixels and policy transitions across windows; DWM attribute acceptance alone is insufficient |
| Playback materials | In-app video-backed blur/tint; native Windows sampling uses window-scoped Graphics Capture and keeps the plain tint where capture is unavailable. Capture runs only while a material is visible | Motion synchronization, readback/GPU cost, nonuniform video, light appearance and matched reference pixels |
| macOS materials | Video-backed playback materials follow the system Reduce Transparency setting | Live setting changes, AppKit Liquid Glass rendering and matched macOS captures |
| Linux materials | Video-backed playback materials use solid fills when the desktop reports higher contrast | Behavior across desktop portal backends and matched reference pixels |

Windows playback overlays must show video beneath them rather than desktop
wallpaper. SDR samples are bounded to 320 x 180; HDR uses a tint fallback. Grain
stays anchored to surface coordinates. Policy disables sampling and uses opaque
fills when required: advanced effects and High Contrast gate materials; Battery
Saver disables transient/sample-based Acrylic while leaving Mica eligible.
Unreadable policy uses the opaque fallback. Auxiliary windows share backdrop
setup and retries in `crates/app/src/platform/window_materials.rs`.
The framed owner monitors the same Windows material policy through its own
window lifecycle.

The separate Windows controls surface needs explicit alpha composition. In
fullscreen it is one physical scanline shorter than the full-size native video
host, avoiding the display blackout observed when revealing controls. Windowed
bounds restore exactly. See [ADR 0003](adr/0003-native-presentation-boundary.md)
for the ownership and composition invariants.

## Windows interaction adaptations

- IINA 1.5.0 defaults to single click **Hide Controls**, double click
  **Fullscreen**, and right click **Pause**. Pause toggles play/pause; clicking
  the picture is not a default restart command. The Control preferences can
  change these actions. Hide Controls respects the auto-hide preference. A
  single click waits for the host's double-click interval when a double-click
  action is assigned; choosing None makes single-click dispatch immediate.
  These facts come from `Preference.swift`, `PlayerWindowController.mouseUp`
  and `MainWindowController.performMouseAction` in the pinned reference;
  source inspection is distinct from live macOS verification.
- Windows shows a window where the system first puts it. New players stay
  cloaked until the opening media has decided their size and mode, for at most
  0.8 seconds. Settings and tool windows stay cloaked until they are in place.
- A click on the transport, the title row or their sliders leaves the keys with
  the player, as in AppKit. Tab still reaches those controls. Sidebar controls
  take the keys when they are clicked.
- Native window frames, file pickers and menus adapt Cocoa-owned surfaces. Popup
  menu appearance can follow the Windows system theme even when the player has
  an explicit theme; exact native menu pixels are not claimed.
- Fit to Screen preserves IINA 1.5.0's shrink-only semantics: small windows are
  centered without enlargement; oversized windows shrink to the usable screen.
  The pinned `MainWindowMenuActions.menuChangeWindowSize` distinguishes this
  command from the separate scale and Bigger actions. Windows applies its
  measured frame and menu wrapping through the shared native resize path.
- Music Mode reserves a 90-point strip with artwork visible and a 72-point
  strip when artwork is hidden, with an optional 300-point playlist. Windows
  sizes the decoder-owned child to the artwork region independently from its
  full-window controls surface.
  Hiding artwork clips the retained child outside the client instead of
  destroying the decoder or changing track selection. IINA's separate video
  wrapper owns the corresponding region. The pinned controller uses a 72-point
  height without artwork. The supplied artwork capture shows a 181-pixel strip
  at an unrecorded scale. Match the no-art minimum and the artwork frame as
  separate states. [Music Mode capture checks](verification.md#compact-playback-controls-and-idle-feedback-2026-11-25)
- The floating controller is clamped to the video span unobscured by an open
  sidebar. IINA's edge-to-edge macOS controller can remain anchored to the full
  video container. Video still fills the selected viewport. Equal side spaces
  keep floating transport centered as audio/toolbar visibility changes. In small
  windows, volume hides first; the action row remains centered when symmetric
  reservations fit, otherwise it packs the buttons to retain access. This
  constrained layout needs separate comparison from the normal 460-point panel.
- Quick Settings keeps the source's 80% sidebar-width limit. Below 280 logical
  pixels of sidebar width its category tabs use icons with full accessible labels,
  preserving the close button and every category. Normal widths retain selected
  tab text. Audio sections share the scroll page; the equalizer can scroll
  horizontally when its ten bands no longer fit.
- Primary shortcuts use Command on macOS and Control on Windows/Linux.
  Command+Control track cycling maps to Control+Alt on Windows/Linux so the
  modifiers stay distinct. AltGr and physical system-key routing require
  platform testing.
- A layout that types another script keeps its shortcuts. Like IINA, Riina then
  reads the physical key as its US character. Text fields and mpv scripts
  receive the letter that was typed.
- Hide Riina uses native application hiding on macOS. Windows minimizes the
  visible root windows belonging to the same executable, including independent
  player sessions, and their owned video and control surfaces follow them.
  Linux requests minimization of every visible player and auxiliary window in
  the current process. The window manager handles minimization and restore.
  These actions keep sessions open. On Windows and Linux, pause-on-minimize
  still follows its separate preference. Wayland compositors may ignore
  minimization requests. [XDG shell protocol](https://wayland.app/protocols/xdg-shell#xdg_toplevel:request:set_minimized)
- Windows/Linux wheel lines retain their magnitude, including fractional
  high-resolution mouse reports. Slint's 60-pixel line expansion is removed
  before applying the source sensitivity maps; pixel input stays in logical
  pixels. AppKit supplies its native deltas, precision and gesture phase, with
  direction-only normalization for non-precise events as in IINA 1.5.0. A Windows
  Magic Mouse driver does not expose AppKit's device classification, so physical
  gesture feel requires a device comparison; small deltas are never promoted to
  a whole notch on that platform.
- On macOS, the receiving player's AppKit content view reads the saved
  first-click preference when AppKit queries the video surface. The shared
  scene supplies the current video and control bounds. Unrelated windows
  and non-video targets use the backend's normal activation behavior.
  Native mouse and trackpad verification remains open.
- Apple fonts, SF Symbols and restricted artwork are not bundled. Original
  licensed vectors and host typography preserve meaning and geometry; exact
  glyph rasterization remains platform-dependent.

## OS integration boundaries

Windows and Linux offer Open Folder from Welcome and the File menu because
their file and folder choosers use separate modes. The macOS Open File panel
accepts both in one selection.

macOS measures the window's current `NSScreen.visibleFrame` when it needs a
size limit. Fit to Screen centers the decorated frame within that same work
area. Native placement on displays with different Dock positions and display
scales remains open. [AppKit visible screen bounds](https://developer.apple.com/documentation/appkit/nsscreen/visibleframe)

| Feature | Current behavior | Open verification |
|---|---|---|
| File dialogs | Windows and Wayland have owned file and folder picker evidence. Windows exercised closing another player during a modal folder picker. Wayland exercised closing the owner during folder discovery. | Native macOS picker acceptance and broader modal interactions |
| File associations | Windows uses Default Apps. macOS uses bundle types and Launch Services. Linux uses user-scoped desktop and MIME registration. | Native consent and launch behavior |
| Recent documents | Windows and Linux use a profile-local Open Recent list and register documents with the desktop. Wayland has live privacy-toggle evidence for GSettings keyfile and dconf. On macOS, menus, Welcome and plugins read the list from AppKit, with opt-in bookmark recovery. | Installed Windows Jump Lists and native macOS recovery and document-menu interaction. [Desktop evidence](verification.md#desktop-open-recent-registration-2026-12-02) |
| Reopening a document | Files opened from Explorer or the Jump List go to the running application on Windows. With duplicate players disabled, those opens, Windows Open Recent and desktop activation on Sway and Labwc reuse an opening or active player. Sway applies its focus policy. Labwc focuses the reused player with a valid token and rejects reuse of that token. | Foreground activation from Explorer and Open Recent in an ordinary Windows desktop session and coverage on more Wayland compositors. [Duplicate-open evidence](verification.md#repeated-desktop-document-opens) |
| Float on top | Windows sets the native playback frame's level. X11 requests above-window stacking. Wayland leaves desktop stacking to the compositor. | Native macOS runtime |
| Picture in Picture | Windows uses native presentation. Linux shares the decoder with an SDR preview. X11 requests above-window stacking and applies the owner hide or minimize policy. Wayland opens a separate window and leaves stacking and visibility to the compositor. macOS uses AVKit and IOSurface. [ADR 0005](adr/0005-macos-picture-in-picture.md) | Native macOS runtime and broader Linux compositor coverage |
| Plugin WebViews | Windows uses native browser children for overlays and sidebars. Linux composites overlays on both X11 and Wayland. X11 sidebars use native children. Wayland composites sidebars in the player and supports contextual editing on WebKitGTK 2.54.1 and later. | Matched geometry, native accessibility and macOS interaction |
| OCR and system media | OS adapters handle text recognition and media controls. | Hardware input, recognition quality, accessibility and each port's runtime behavior |
| Accessibility and localization | Selected Windows controls and keyboard routes have evidence at 300% DPI. | Narrator, IME, right-to-left layouts, long strings, other scales and live locale changes |

## Plugin network policy

All plugin HTTP transports share one independent hardening policy:

- Revalidate allowed manifest hosts at each redirect.
- Require an exact manifest host for local, private, loopback, link-local and
  unspecified destinations. Wildcard grants allow public hosts and public
  address literals.
- Reject redirects from a public host to restricted destinations, including when
  the manifest names the restricted host exactly.
- Filter resolved addresses for direct wildcard requests and direct redirects
  from public hosts. Configured proxies resolve destination names themselves,
  leaving their destination address classification to the proxy.
- Remove authorization, cookies and related sensitive headers on an origin change
  (scheme, host or effective port).
- Reject HTTPS-to-HTTP redirects; explicit initial HTTP requests remain allowed
  for approved hosts.
- Bound redirects, deadlines and request/response sizes.

This policy is an intentional adaptation, not a claim of identical IINA
networking behavior. Native code, external helpers and plugin permissions retain
the trust boundaries described in the [product contract](product-spec.md).

IINA's plugin guide describes an all-domain wildcard, and the pinned v1.5.0
host check matches manifest hosts without classifying addresses.
[IINA plugin development guide](https://docs.iina.io/pages/dev-guide.html)
[Pinned host check](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/JavascriptPluginInstance.swift#L80-L96)

The `iina.ws` listener accepts TCP connections on IPv4 and IPv6 when both are
available. Riina requires a separate `network-listener` manifest permission and
user grant because the server accepts inbound connections. Existing IINA
packages that use `iina.ws` need to declare this permission for Riina. The
portable listener reports bind failures and connection preparation, readiness,
failure and cancellation. Apple's Network.framework waiting states remain a
platform difference.

Windows reserves the listening endpoint with Winsock's exclusive bind option.
Riina retains the endpoint when a plugin replaces its listener on the same port,
so closing old TCP connections does not delay the replacement listener.
[Winsock endpoint ownership](https://learn.microsoft.com/windows/win32/winsock/so-exclusiveaddruse)

## Evidence required for closure

Use real platform builds and observed behavior. Check audible/pass-through audio,
HDR/color output, material policy, display changes, accessibility and window
lifecycle separately. The full feature scope remains in [parity.csv](parity.csv);
implemented workflows must not be relabeled as missing simply because visual
comparison is still open.
