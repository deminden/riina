# Native D3D11 Windows presentation

Windows defaults to native D3D11 video. The diagnostic `--shared-gl` option
selects SDR composition. macOS and Linux use shared OpenGL.
[Shared GL application ports](0004-shared-gl-application-ports.md)

## Ownership

The pinned libmpv render API exposes OpenGL and software rendering. For D3D11,
Riina gives mpv a retained host HWND, and mpv owns its child window and video
output. Riina joins the native player worker before releasing the host.
[Native presentation boundary](0003-native-presentation-boundary.md)

The Slint controls use an owned, frameless window over the native host. The
application waits for both HWNDs before aligning them. A single event router
handles host geometry, aspect constraints and fullscreen focus. Geometry
updates run after current UI reads to avoid reentrant accessibility queries.

The host owns the visible menu. The transparent controls window retains DWM
alpha through loaded and stopped states. Its video region receives player input
while the video remains visible below. Both renderers use the same playback
actions, controls and coalesced state updates.

## HDR verification

libmpv chooses the swap-chain format for each source and display mode, as
[platform differences](../platform-differences.md#rendering-and-materials)
describes. A fixed linear format cannot carry a display profile's encoded values.
The linked evidence covers PQ, HLG and SDR transitions with a linear scRGB target. Physical luminance, color accuracy, and the full DPI and
display matrix remain open.
[HDR evidence](../../tests/visual/hdr-lifecycle-evidence.json) ·
[Platform gaps](../platform-differences.md)
