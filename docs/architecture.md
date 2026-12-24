# Architecture

Riina keeps playback policy in Rust and uses libmpv for decoding and the
playback clock. Slint components display state and emit user intents. Native
window and service adapters live under `crates/app/src/platform/` and share a
facade in `crates/app/src/platform/mod.rs`.

The Windows auxiliary-window backdrop adapter lives in
`platform/window_materials.rs`. Each window supplies its theme and surface
flag. The adapter monitors policy and owns application, fallback and retries.

## Workspace

```mermaid
flowchart LR
    App[riina app] --> Core[riina-core]
    App --> Engine[riina-mpv]
    App --> UI[riina-ui]
    Engine --> Core
    Engine --> MPV[libmpv]
    App -. tests .-> Support[riina-test-support]
    Engine -. tests .-> Support
```

| Crate | Responsibility |
|---|---|
| `riina` | Application entry point, player sessions, preferences, plugins, auxiliary windows and platform adapters |
| `riina-core` | Typed commands, native command plans, playback state, preference validation, catalogs and portable policy |
| `riina-mpv` | Native ABI, command queue, engine worker, observations and video renderer |
| `riina-ui` | Compiled Slint components shared by the application and widget tests |
| `riina-test-support` | Test-only fixture paths, isolated temporary directories and snapshot waits |
| `xtask` | Workspace checks, focused native runs and optional coverage reporting |

Use `cargo xtask native playlist::` for the native playlist group. Its cases
are organized by catalog, navigation, queue edits and shuffle, with a combined
catalog and queue scenario in the parent module.

The `riina` executable delegates to `riina_app`. The player composition entry
point is `player/player_ui.rs`. Its feature modules install window lifecycle,
transport, audio and subtitle controls, media actions, plugins and rendering.
`PlayerContext` shares weak window access, the command sender and state needed
by UI callbacks. It does not own the native player.

The player, Welcome and Playback History bind the same caption fitter to their
own windows. It measures the displayed font at the window's scale and keeps
whole graphemes on either side of the ellipsis. Row actions still use the full
name and media identity. Playback feedback sizes its card from the original
message so shortening the displayed text cannot change the card's width.
Playback observations queue typed feedback and format it when the receiving
player displays it. The player supplies the wording from its Slint translation
catalog. Media titles and other supplied names remain verbatim. Screenshot and
subtitle-save confirmations use the same catalog.
Plugin messages enter the playback notification path with the manifest display
name as their attribution. They follow the player's notification setting and
timeout. A visible capture preview or required playback message keeps its place.
Playback event callbacks and their microtasks attach messages to the file that
caused the event, including player instances of plugins with a global entry.
Native event records retain their file generation across coalesced snapshots.
The player can show the message while the file opens and retires it if playback
stops or moves to another file.
Setting feedback wraps when its value would otherwise be hidden. The playback
controller and the feedback layer share the viewport's controller position.
When a wrapped card intersects the transport, the feedback layer uses the
space above or below it and reduces card padding in compact windows. It uses
a single fitted caption when the wrapped caption exceeds that clearance.
The one-line and wrapped layouts have separate measurements so the progress
track follows the chosen caption height after a resize.
When a sidebar is open, ordinary playback notifications use the space
between the sidebars. The notification stays hidden if it cannot fit there
or clear the transport in a short player. Required confirmations can use
the full viewport.

Jump to and Add URL share the same inline text prompt. Their callers own
validation and dispatch, while the prompt owns focus traversal, compact layout
and the accessible error description. Slint dispatches menu accelerators before
the focused item, so the live player menu suspends them while a dialog owns
input. Menu snapshots retain the active profile's shortcut labels.
The player dialog state also disables covered transport, sliders and sidebar
actions. The widgets check that state when handling accessibility actions
because a client can still dispatch a previously discovered action.
Quick Settings numeric fields give text input priority over profile shortcuts
without an app-command modifier. Modified commands remain available from the
focused field.

Playback shortcuts come from the active input profile. When a focused widget
declines a key, plugin listeners and the profile dispatcher get their normal
turn. Removed mappings no longer trigger default playback actions. Fixed
application commands such as Open, Settings and Jump to remain available.
On macOS, the input boundary translates Slint's modifier fields to the
profile's Command and Control names. The same mapping supplies menu hints
and lets key recording preserve the physical modifiers.

Each player defers video single-click actions using the same desktop interval
as Slint's double-click recognizer. The portable click queue keeps each
deadline separate. A double-click cancels its pending single, and leaving
and re-entering the player cancels a pending controller hide. The application
owns the timers. A new open request or engine media generation discards
clicks still pending for the previous item. Clicks, seek gestures and
controller arrows use the same media identity to enforce that boundary.
Menu and wheel seeks also carry the observed media generation into the
engine queue. The timeline accepts percentage seeks and loop marker drags
only while the backend reports a seekable duration. Losing that range
does not strand a pause owned by the active gesture.
Run `cargo test -p riina-core --locked control_preferences::clicks` to check
the queue without compiling the interface.

A primary pointer press on the video background can move a windowed player
after more than three logical points of motion. The host window system owns
the move and the release has no click action. On Windows the framed video
window moves and the existing positioning path keeps its controls aligned.
Fullscreen, crop editing and player prompts disable this background gesture.
An ordinary single click on the visible video dismisses open sidebars only
in edge-to-edge layout. That dismissal consumes the player's click action.

Screenshot previews size their thumbnail within the player viewport. They
measure translated file-action labels before choosing a row or stack. The
active capture owns the file path and exposes the actions when a file exists.

`riina-core::Command::plan` routes intents to the playback, seek, audio, video,
filter, subtitle, playlist, track, capture, network and screenshot modules.
Command, preference and plugin-manifest errors retain their structured data
until a caller needs a message for the user or plugin. The engine returns
distinct errors when its command queue is full or its worker has stopped.
See [Add a playback command](recipes/add-a-command.md).

The libmpv worker serializes typed intents and native callbacks. Inside the
worker, `events.rs` owns event draining and playback lifecycle transitions.
`client.rs` submits client requests and retains their reply channels.
Both UI intents and client requests share the native reads needed for repeat
and relative speed changes.

## Embedded mpv script input

The engine owns the console overlay, history, statistics pages and their
bindings. The player observes the console's availability, open state and active
bindings. A bounded queue retains early console keystrokes until the engine
installs the script's key handlers. libmpv does not notify clients when
bindings change, so the worker refreshes only during a script transition.
It provisions room for the batch and checks ownership again before delivery.
The app owns the ordinary key profile and disables mpv's standalone defaults,
which can otherwise claim printable console keys on older engines.
The window's input handler runs before Slint dispatches menu shortcuts, so the
console receives text that matches the ordinary profile.
The player gives active statistics bindings priority over plugin and playback
shortcuts while leaving other keys available to the application.

## Standalone plugin windows

The realm owns the document, queued messages, frame requests and visibility.
Loading a package page or entering Simple Mode creates a hidden native host.
The page can exchange messages before Open and after a native close. Open
raises the existing window and preserves the current document. Loading another
page advances the document identity and retires the previous message listeners.

GTK owns the Linux host. On Windows and macOS, Winit creates the hidden
host inside the application's existing event loop. The presenter drops the
WebView before the native window. On macOS, native creation and page-load
callbacks wake the windowless presenter so a hidden page can finish starting.

## Wayland plugin sidebar input

On the player's Wayland display connection, the guest event queue owns one
browser text-input object per seat. The offscreen WebKit view provides the
focused editor, caret rectangle and surrounding-text selection for the entered
player surface. The seat binds each compositor edit to the corresponding
advertised state before delivering it to WebKit. Password fields publish
their purpose and caret only. WebKit owns composition, DOM editing events
and selection. The browser releases the seat synchronously before a Slint
editor takes over with Winit's text-input object. If the compositor returns
a reply on the disabled browser object, the guest queue accepts only the
current serial and forwards composition to the focused writable Slint field
on the entered surface.

## Playback and threading

```mermaid
flowchart LR
    Action[Slint callback] --> Queue[Bounded command queue]
    Queue --> Worker[mpv worker]
    Worker --> Engine[libmpv]
    Engine --> Event[Native event]
    Event --> Worker
    Worker --> Mailbox[Playback snapshot and completions]
    Mailbox --> UI[Slint event loop]
    UI --> Projection[Window properties and catalog models]
```

The UI thread owns windows, callbacks, timers and the preference model. The mpv
worker in `crates/mpv/src/worker.rs` serializes intents with native events.
`worker/intent.rs` validates intents against observed playback and submits native
commands. The runtime owns native startup and shutdown. Command acknowledgements
and typed frame-capture destinations live in the reply module. The worker's
`Handle` ties each borrowed native event to the wait that returned it. The
worker copies payloads before advancing the event queue.

A playlist observation shares its row array and indexes its current and
playing entries when the worker receives it. Clock updates reuse that
observation. Media-scoped actions can still resolve the ID from `START_FILE`
when it arrives before the playlist marks that entry as current or playing.
Internal order refreshes and native playlist observations share a decoder.
Plugin observers and queries continue to cap the JSON data they return.

The window's scroll handler tracks the axis and temporary seek pause for
one finger gesture. Seek movement, momentum and pause release carry the
original media generation. AppKit metadata is scoped to the receiving
player and paired with the corresponding Winit event before Slint decides
whether the video, a slider, or another control handles the scroll.

The main and Music Mode playheads share that seek-pause ownership. A pointer
drag seeks only its captured media and open request. It takes over an
active touchpad seek's pause and holds it until release or interruption.
The pause flag distinguishes a pre-existing pause from an unpaused seek
or cache stall. Either kind of gesture can pause an unpaused seekable source
during those transitions and restore playback on release.
Switching between the main player and Music Mode also ends the current
scroll gesture. Its owner releases a temporary pause only for the same
media and open request. Late finger events and momentum from the old
surface cannot drive controls on the new one. A fresh gesture can use
the new surface's seek or volume route.
The A–B marker drags use the same media identity and leave playback running.
The slider selects one target at pointer-down. The playhead wins under its
knob, then B wins over A where both markers overlap. The grabbed marker
keeps its draft position until release, so later hit tests and intermediate
engine replies cannot change the target or move the knob away from the pointer.

Window focus and minimize callbacks use the same automatic pause policy. The
Windows native frame owns its minimize events. Focus leaving a Windows or
Linux player is classified after the window handoff, so focusing an auxiliary
Riina window keeps playback running. AppKit supplies player focus transitions
on macOS. An accepted automatic pause records the UI open request and engine
generation. Restore releases only that pause, and the worker checks the media
generation again before dispatching either command.

The floating controller takes its width and position directly from the
current viewport. Painting, pointer input and accessibility share that
geometry during resize, while visibility and content retain their fades.

The slider reports pointer position and hover state to the timeline preview.
The time and chapter caption anchors to the timeline. The thumbnail uses
the player's client bounds and can move to the other side of a floating
timeline while the caption stays in place. The feedback layer draws the preview
over the video or artwork and above passive notifications. A feedback card
covering the pointer suppresses the preview, as does a visible sidebar over the
pointer. Both follow the animated bounds. The accessibility tree retires a
feedback card when its fade finishes. Interactive capture actions and dialogs
retain their own input surfaces.

Crop and Delogo take over an active seek gesture's pause when that gesture
belongs to the same media and open request. The editor owns pause restoration
until it exits, and late wheel events cannot release the gesture's pause.
The picture and selection use the same full player content area, with the
editor's own margins while the docked controls and sidebars are hidden.

Playback-speed scrolling reads the rate after preceding native speed writes.
While that read and its resulting write are in flight, the worker's bounded
intent queue preserves order. Consecutive steps already waiting can share one
native write. The worker still applies each step's rounding and bounds.
See the [pinned libmpv client API](https://github.com/mpv-player/mpv/blob/36abaa32d00a7229ee206aae12dc0e97e7962dca/include/mpv/client.h#L122-L124).

The playlist repeat button and the File Loop and Playlist Loop menus read
both native repeat options together before deciding their next mode. The
worker waits for preceding writes to those options, including raw shortcut
commands and plugin property writes. A pair of quick activations therefore
advances twice even if the interface still shows the earlier mode. The
file-repeat shortcut continues to cycle its own option and preserves the
saved playlist setting.

For command-line launches with multiple media inputs, startup checks that local
paths exist and stream addresses have valid syntax before assigning player
windows. Stream connections and directory enumeration happen during playback
preparation. Music Mode and Picture in Picture target the last player selected
after this check. If every input is rejected, the first goes through the usual
open-error path.

The player translates saved decoder and subtitle defaults into engine options
using the same property mappings as live Settings edits. Advanced profile
options follow those defaults, then explicit command-line options. The player
sets its pause and volume policies separately. Launch overrides belong to the
new engine and leave the saved profile intact.

The Advanced Settings option list renders only the rows near its viewport.
Its drag handle stays fixed while the rows scroll. A drop sends a source row
and an insertion position to the Settings model, which saves the ordered
list in one edit. Duplicate keys retain their positions and reach libmpv in
that order on the next engine startup.
Key cells read the same clipboard as other text inputs. A complete pair
updates both cells through one model write and profile save. Other text
uses ordinary paste and stays in the focused cell's draft until acceptance
or focus loss. AppKit's Edit menu and the keyboard use the same pair handler.

The Windows native renderer can request the highest-performance hardware
adapter reported by DXGI when a player engine is created. It passes the adapter
name to libmpv's D3D11 video output. An explicit adapter or a request for the
software renderer takes precedence. The choice applies at startup and avoids
recreating the device under a playing video. The shared OpenGL renderer owns
its context and leaves this control hidden.
[DXGI adapter ordering](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_6/nf-dxgi1_6-idxgifactory6-enumadapterbygpupreference)

The shared playback profile distributes committed ReplayGain options to open
Settings forms and engines. The worker acknowledges user volume adjustments
separately from temporary volume restoration. The profile keeps the newest
acknowledgement and saves it after a short idle interval or when a player
closes. Individual window saves leave this field under profile ownership.

The profile distributes changed connection fields after a successful save.
Open forms keep unrelated drafts. Engines receive only user-agent and RTSP
transport changes. A busy engine retries the latest queued value for each
setting. An empty user agent is saved for future engines and leaves the
running engine's effective value in place, as in the pinned IINA observer.
The proxy stays in the startup configuration.

The playback worker publishes every acknowledged screenshot in an ordered
batch. The UI handoff keeps the batch even when it coalesces playback state.
The clipboard processes each requested image in order, and only the latest
capture from the current file can show a preview. Background decoding shares
one result between the preview and clipboard. The Rust image decoder handles
PNG, JPEG and WebP. A separate local-only libmpv decoder handles JPEG XL, AVIF
and other images the first decoder cannot read, with a bounded wait and no
presentation surface.
Clipboard-only files use a generated filename in the session's private
directory. The saved-file template can contain an absolute path, so it
applies only when saving is enabled. Decoded copies are removed before
the UI presents the result. The engine retains the temporary directory's
owner through teardown.
AVIF defaults to 10-bit 4:2:0 input for the configured SVT encoder. This
converts RGB from GPU-rendered captures and subsampled sources that the
encoder otherwise rejects. Advanced mpv options can override the format.

The playback worker checks a saved preferred audio device against libmpv's
device list before the first file. The discovery wait is bounded and an
unavailable preference leaves the engine on Automatic. An explicit mpv
option or config retains its own device selection. During playback, the
worker repairs a disappearing known device once per observed change.
It uses the matching Apple endpoint when changing between Core Audio and
AVFoundation and submits recovery on the same native queue as explicit
device selections. Recovery updates the session without saving a preference.
Settings retains the saved endpoint as a missing row when the live list
changes or the selected driver cannot use it. It keeps the full enumerated
list for resolving Apple aliases when the driver selection changes. An
explicit selection commits the profile before publishing it to open
players using a compatible driver. Each worker resolves the saved endpoint
against its own list and falls back to Automatic when unavailable. On macOS,
the committed driver reaches libmpv's audio output option. Once libmpv reports
the new output, the worker migrates the session's current endpoint using
its native counterpart. The saved preference is preserved if that counterpart
is missing. A paused, seekable route change can refresh the decoder at the
same position so the new output opens while playback stays paused.
macOS application Settings normally reads the open players' native catalogs.
Before a player is ready, it can read device observations through a separate
libmpv client with no media or presentation. Settings owns that background
task and releases it on close. Startup still validates the saved preference
against the new player's native catalog.

The playback worker owns the chapter list, native chapter index and current
performer. Compact controls and desktop media sessions share the chapter
metadata projection while the full player's document title follows the file.
Timeline hover resolves the pointer's chapter separately from the playhead.
The time and chapter label remain available independently of the isolated
thumbnail decoder and its cache.
Chapter controls submit the observed media generation, chapter index, and
start time. The worker retires stale selections before seeking. An accepted
chapter menu seek publishes its title to the player's transient feedback.
Next and Previous Chapter share a media-scoped route with the default shortcuts.
libmpv controls pause, restart thresholds and playlist advance for these steps.
An unavailable relative step is diagnostic only.

Jump To reads the latest playback snapshot independently of the controller's
display precision. The prompt owns the media generation observed when opened.
The UI and the playback worker both check that generation for a submitted
exact seek. The prompt keeps keyboard navigation between its input, Cancel
and OK, then restores player keyboard focus on dismissal. The player's
loading and controller visibility updates leave focus with an open dialog.

Live Text reacts to paused picture changes and capture replies. Each player
debounces capture for the current media generation and holds one recognition
task. Seeking, resuming, disabling Live Text, entering Picture in Picture or
Music Mode, and editing the crop retire that task and clear its overlay. The
decoder and rendering thread remain independent of text analysis. Linux sends
the cancellation to Tesseract's progress monitor. Windows requests cancellation
through WinRT. The macOS adapter discards results when a Vision call returns
after its frame was retired. The overlay takes text input inside a recognized
region and leaves the regular video gestures available elsewhere.

Windows system media controls belong to the player's native toplevel. The
session publishes observed titles, playback state, speed, repeat mode and seek
bounds. It gives the shell an in-memory stream for the current artwork. Native
callbacks return to the UI thread. Windows, Linux and macOS route basic
transport through the active key profile before applying player defaults.
Each platform still validates the callback's published media generation.
Desktop position changes and fallback seek intervals carry that generation
through the playback queue. Windows and macOS use the same path for rate and
repeat requests. The Windows session publishes changes after libmpv reports
the new state.
Next and Previous use the playlist's repeat count when advertising whether
navigation can wrap at either end. Default desktop navigation keeps the
current pause state. A remapped key still uses the active profile action.
Disabling system media controls or closing the player withdraws the session
and removes its callbacks before the native window goes away. The window's
power notification registration stays available independently of media controls.
The buttons under the taskbar preview send the same actions as the session and
hide while it is withdrawn. Explorer keeps them for the life of its taskbar
button, so they return after Explorer announces a new one.

Windows and Linux share background preparation for local attached covers and
the matching timeline thumbnail fallback. Each player owns the result and
cancels work for superseded media. The independent libmpv thumbnail decoder
decodes in hardware where the video allows it and copies frames back to memory.
Like IINA, it takes the keyframe before each sample, which covers the whole
timeline first. Samples that repeat a keyframe are then replaced by exact frames
in an evenly spread order for at most five seconds.
It waits for the first native playback restart before capturing. Its geometry
observations can arrive after the frame is available.
The desktop adapters try album-art tracks in catalog order until an
image can be decoded. A local cover can accompany a stream. The timeline
fallback uses the midpoint of a short local video and the 60-second position
for longer videos or videos with an unknown duration.
The Linux media session publishes a local JPEG through MPRIS. Each route
retires its artwork when playback stops, media controls are disabled, the
generation changes or the player closes.
Windows and Linux stop polling after withdrawing the active media session.
Playback readiness and changes to the system media preference restart polling.

The macOS application owns one MediaPlayer registration for all player windows.
It follows the most recently focused player when Settings or another application
takes focus. The remote controls use the same compiled profile as the player,
including fallback bindings when a profile fails to load. After an effective
profile edit or switch, the adapter retires its command targets and waits one
second before installing the current targets and skip intervals. This gives
compact Control Center time to refresh its buttons. A queued command must
match the current registration, window and media generation before dispatch.
[MediaPlayer handler registration](https://developer.apple.com/documentation/mediaplayer/mpremotecommand/addtarget(handler:))
The stock Next and Previous bindings use the same pause-preserving playlist
step as Windows and Linux. A missing binding uses the player's menu action,
including rewinding the first playlist entry for Previous.
Playback readiness, the system-media preference, player focus and native
activity or transport callbacks wake the session. Its existing refresh interval
continues while there is a published item. The last player withdraws the
registration and stops the refresh during cleanup.

On macOS, the platform adapter registers each player's AppKit Touch Bar with
the playback observer and retires it before native window cleanup. The scrubber
samples the player's existing thumbnail cache. The timeline timer publishes
sample changes after releasing the cache borrow so AppKit can redraw safely.
The macOS Now Playing artwork adapter keeps a weak reference to the same cache.
For local media, a timeline thumbnail can fill in until cover art or Quick
Look is available. The adapter crops each image to the size requested by
MediaPlayer and keeps the central portion visible in wide and square panels.
The background worker decodes external covers, captures embedded covers and
queries Quick Look. Artwork cancellation signals that worker without blocking
playback updates or window shutdown.
A touch gesture records both the current file and
open request before pausing. Its seek and resume commands also carry the media
generation through the mpv queue. The Touch Bar's end-clock mode belongs to the
saved profile and is shared by its windows independently of the controller clock.

The controller arrows and Touch Bar transport buttons read the same saved arrow
action. A held speed arrow keeps the controller visible and applies speed changes
to the media that received the press. AppKit pressure events for an active arrow
gesture reach that session before the general Force Touch action. Playlist and
seek modes use the existing transport commands.
The speed gesture sends its rate and any required resume to the same media
generation. The worker tracks successful rate changes so Play/Pause returns
an arrow-selected rate to 1×. A successful direct speed edit takes ownership
of the rate and survives Play/Pause.

Linux publishes one MPRIS service per application with an eligible player.
It follows the focused player while retaining the last focus when such
observations are available. Without a keyboard seat it selects the newest
ready player. The bus worker exposes a playback snapshot and queues requests.
The UI verifies the player and media generation again before dispatch. The
TrackList interface exposes up to 24 entries around the current track. Object
paths include the window and native queue entry IDs, so repeated copies of a
file have distinct identities. The service keeps its name while the selected
window loads another track. An insertion that also selects the new track uses
the entry ID returned by libmpv and waits for it to appear in the observed queue.

Manual file opens and playlist navigation start paused. The worker records the
native opening command, even when the same request appends more entries or
sets other options. For `loadfile`, the reply identifies the entry expected to
start. The worker also checks that loading and the first playback restart
belong to that media generation. With normal latency settings, mpv waits for
its video output to finish the first frame before that event. Audio-only
entries reach the same event. The saved Pause When Open setting is evaluated
at that point unless the open request specifies play or pause. An explicit
playback pause or play action retires the automatic resume. Automatic playlist
advancement keeps its existing gapless and Pause When Open policies.
An unreadable entry or redirect carries the pending resume to the engine's
fallback entry. A failed open that settles idle retires it.

Command-line shuffle uses the startup queue and leaves mpv's persistent
shuffle option off. The worker also watches a single startup entry for a
playlist redirect. The same native end-of-file hook that applies Pause When
Open can hold the first child while the transferred queue is shuffled and its
first entry selected. Shuffling after transfer lets mpv restore the imported
order and keeps the original pause policy attached to the open.

Single-file folder discovery belongs to the native entry returned by the open
command. Its result carries the playback generation back to the worker, where
existing filenames are excluded before the insertion is planned. Explicit folder
scans keep links under their visible names and skip traversal through linked
directories. Sibling discovery preserves distinct linked paths so filename order
and the position of the current item are based on the entries in its folder.
Clipboard paste and desktop drops use stable destination row IDs so unrelated
inserts or reorders do not shift the intended destination. Insertions and removals
keep the widgets for surviving rows, preserving focus and selections.
The player's edit queue also holds user sorting, shuffling, moves, removals and
manual navigation behind additions whose paths are still being prepared.
Windows holds the same queue during outgoing frame capture. Adjacent navigation
requests share a capture, and the following edit reaches the worker in order.
A failed preparation or a capture timeout releases the following requests.
Clear cancels unsent additions and delivers earlier changes before clearing the
native queue. Opening replacement media or closing the player retires pending
navigation and its capture callback.
The plugin playlist API uses this navigation queue too. Relative steps check the
editor state again before leaving the current clip. The worker logs rejected
relative navigation for diagnostics and retains the native result for clients.
When an operation needs positions after a playlist change, the worker waits for
the command replies and reads the native queue before planning that operation.
Wake notifications still reach the worker while incoming commands retain their
submission order.

Playlist export takes the observed queue after the destination is confirmed.
The shared M3U8 formatter resolves relative media against the process working
directory and preserves engine URLs. A local file URL preserves whitespace
that the playlist reader trims. The writer validates the full list before
atomically replacing the destination.

The core plans a selection move in one pass over the observed IDs, then tracks
how the moves shift the insertion position. Sorting keeps track of how many
unplaced entries precede each original row with a Fenwick tree. Both planners
produce native move commands that retain the intended row order.

Large playlist plans submit up to 64 native steps at a time. The worker drains
their replies before submitting the next group. It handles playback events and
independent volume controls between groups. The next queued edit reads the
confirmed native order when it needs positions. Group feedback and plugin
acknowledgements cover the complete plan. A submission or reply failure retires
the unsent steps so they cannot use indices from a failed edit.

The main and compact timelines send percentage seeks for media with a known
duration. Exact is the default. With `timeline_follows_seek_type` enabled in the
profile, Keyframe uses mpv's normal percentage seek and Exact or Auto uses exact
seeking. The Touch Bar always requests exact percentage seeking. A pointer
gesture captures the media generation for its seeks and A/B marker changes.
The event worker folds adjacent timeline requests for that generation and leaves
playback commands in order. Jump to Time sends an absolute timestamp.

File and Playlist Loop menu actions toggle the observed repeat mode. The
playlist footer cycles Off, File and Playlist. A profile's raw file-loop
shortcut still changes only the file-repeat property. Menus and playback
feedback use the same interpretation of finite counts and native repeat modes.

Callbacks and `playback_mailbox` share `Arc<Playback>` snapshots. Tracks, chapters,
playlists, audio devices and retained plugin events are shared across snapshots
until the worker replaces or updates them. `playback_mailbox` coalesces pending
updates to the UI thread.
The event-loop reservation is released when delivery begins or when the loop
discards the callback. Rendering uses the same ownership for redraw requests.
Screenshot and frame completions travel alongside the snapshot so coalescing
cannot discard their side effects. `observations` projects playback state and
catalogs into Slint. The UI observer wakes thumbnail, native transition,
subtitle discovery and material timers when a playback snapshot introduces
work for them. Each player schedules a refresh of its visible rows and owns
its audio, video, subtitle, timeline, catalog and feedback state.
Visible playlists share one background reader for local container duration and
tags. It uses a separate paused libmpv client with null output and file
references disabled. Closing a playlist withdraws its queued requests and
cancels probes that other windows no longer need. The reader exits when its
queue drains and starts again when there is work. Probe results wake subscribed
players. Observed playback duration takes precedence over the probe, and the
cache retains the duration of played streams by full address.
Each player reads saved resume positions for its visible playlist in one
background job. The read uses the profile's watch-later directory and the
decoder's observed filename policy. Native save and delete replies and initial
playback restart signal a possible change to the profile's files. Playlists in
that profile refresh even when their filenames stay the same. Row ordering and
playback clock ticks reuse completed lookups. Hiding the playlist withdraws
pending reads. Clearing saved playback progress supersedes any read in flight.
On close the engine worker completes the configured save before destroying
the native client, then signals the profile so other windows can read it.
Folder discovery also supplies common series filename prefixes to the
player's playlist. The grouping rules are shared with subtitle matching.
The row keeps its full title for accessibility and folds the shared part
behind a button in the sidebar and Music Mode. Expansion follows the
playlist entry when it moves. Custom titles and tagged track names retain
their own display text.
The sidebar, layout, controls and dialogs read state from the owning window.
Rendered frames and material samples share
that lifetime. Keyboard input and both menu presentations invoke the actions
registered for that player. Plugin entry workers have a separate runtime and
send intents through the existing command path.

Quick Settings timing controls keep a pointer draft inside the delay editor.
Audio drags snap to 50 ms and subtitle drags snap to half-second ticks. Release
sends one typed command to the selected lane. A lane change discards the old
draft and cancels its drag. Consecutive keyboard and accessibility steps use
the last requested target during a burst. Earlier observations can arrive
without resetting it, including after a change of direction. The slider uses
the native value again after inactivity, loss of focus or an observation
outside the burst's range. The text editor owns ordinary input and lets Tab
and Shift-Tab move between controls. Accepted text edits display the localized
value even when an equivalent edit produces no new native observation.
Unhandled Control or Command shortcuts reach the player. A reset that
disappears gives focus to its slider before dispatch.
The numeric editors and sliders reveal the focused control when Quick Settings
changes height. The audio equalizer also reveals the focused band when its
horizontal viewport changes width. Both paths use the existing scroll actions
and keep focus on the same control.
The Video aspect ratio, crop and rotation groups use the same vertical reveal
behavior, along with the decoder and HDR toggles. Each preset rail reveals its
focused preset using the width between the scroll arrows. The custom aspect
ratio field follows both viewports and keeps its draft until the user submits it.
Sidebar actions, reset buttons, the equalizer profile picker and subtitle
visibility, timing-lane and appearance controls also reveal existing focus
on resize. The profile picker takes input only while player dialogs are closed.

During a Windows drag resize, the native menu can wrap as the player narrows.
The sizing handler queries the non-client area for the proposed width before
committing the frame. Unlocked resize preserves the minimum client size, and
locked resize fits the video aspect to the client under the wrapped menu.

Speed, subtitle text scale and position, and the video and audio equalizers
share the pending step logic. Resets for speed, subtitle scale and video
equalizer values focus the slider and seed its next step at the neutral value
before dispatch. Changing subtitle lanes cancels the position drag and starts
the next step from the other lane's observed position. Each control retains
its own step units. Speed and audio gain sliders account for engine rounding.
The audio equalizer replaces its labeled mpv filter in place as one command.
A flat curve removes the labeled filter even if an earlier edit is pending.
The player owns the working curve for its ten bands and profile selection.
It updates both only after the command queue accepts the edit. Once those
writes settle, the engine worker reads the filter chain and publishes the
curve with the last covered revision. The player can then apply native
rounding, recover from a rejected write or show a later external filter
change. Earlier playback snapshots leave the working curve alone.

The app resolves the system's numeric region separately from display language.
It normalizes localized digits, the decimal separator and grouping before
passing a custom speed to the playback core. The core owns the minimum and
six-place half-down quantization. The editor, playback menu and on-screen
feedback format the observed rate through the same regional formatter.

The track lists retain the focused engine ID across model changes. When it
vanishes, focus clamps its former position to the remaining rows. When the
focused row moves or the page viewport changes height, the list reveals that
row in the outer scroll view without requesting a track change. A page keeps
the latest focus reveal requested during scroll restoration and applies it to
the same pane after restoring its offset.
The four Quick Settings categories and the subtitle timing lanes expose
tab lists with one selected item and one keyboard stop each.
The Aspect Ratio and Crop rails handle vertical-only wheel input at the rail
level. The inner scroll view retains horizontal gestures and the text field
retains editing and focus handling.

Slint has one Winit event callback per window. The player combines file drops,
focus, wheel input, trackpad gestures and shared-renderer resize events in that
callback. The framed Windows video owner registers its own event callback.

On Windows, the framed video window and its controls share one OLE drop route.
The window that receives the drop supplies its client coordinates. The route
preserves playlist hover as the pointer moves between the two windows and
queues media commands on Slint's event loop. The receiver decodes available
file, URL, URI-list and Unicode-text offers on entry. A media URL can reveal
the playlist during hover. Local files use the background eligibility check,
and unrelated text is rejected. An offer whose data is still unavailable can
advertise a drop effect without opening a preview. The receiver reads the
final offer again to deliver the ordered references.
[Win32 drop-target interface](https://learn.microsoft.com/en-us/windows/win32/api/oleidl/nn-oleidl-idroptarget)

The Windows playlist source posts the start to its attached HWND. The native
drag loop can then dispatch the receiving player's events with Winit's handler
available. A Windows timer advances Slint during the drag. This lets the
receiving playlist reveal itself while the pointer holds still before release.
Closing the source retires its pending start. Slint resumes its normal event
loop timing when OLE returns. A return must carry the active OLE object's COM
identity and arrive at a native handle registered to its owning player. A
separate offer with identical references follows the receiving player's normal
drop path. [COM object identity](https://learn.microsoft.com/en-us/windows/win32/com/rules-for-implementing-queryinterface)

The receiver re-evaluates the operation as modifiers change. Copy preserves
the source references. An explicit link uses a supported URL format. A move
request from another window clears the insertion preview until copying is
available again. [OLE drag feedback](https://learn.microsoft.com/en-us/windows/win32/api/oleidl/nf-oleidl-idroptarget-dragover)

The source checks the physical button mapped to the Windows primary button
before handing over to OLE. After OLE confirms a return drop, the source
resolves the insertion while the temporary playlist is still visible and then
clears the preview. [Win32 mouse button state](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getasynckeystate)
[Win32 drag loop](https://learn.microsoft.com/en-us/windows/win32/api/ole2/nf-ole2-dodragdrop)

The player and Welcome window bind desktop drops through the same platform
registration. It attaches the correct native windows on Windows or macOS and
retains the Wayland data-device route. On X11, an Xdnd proxy receives URI lists
and plain-text references. A separate X11 connection reads direct and
incremental selections. Each offer owns a requestor window, so cancellation
retires replies before the next drag. The UI captures the playlist insertion
gap at release, including when transfer completion arrives later. Winit still
handles file events sent directly to its window.
[Xdnd protocol](https://www.freedesktop.org/specifications/xdnd/)

A playlist drag can leave its window through OLE, the Wayland data device or
Xdnd. Wayland uses the held button's compositor grab serial and sends the URI
list off the UI thread. The X11 source samples the pointer during the button
grab and waits for the receiver to confirm each position before sending the
next. A drop in another player reuses the receiver's insertion path. The Linux
adapters use the dragged row IDs and capture a return destination by row
identity before an asynchronous transfer can let the playlist change.
[Wayland data-device protocol](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-wl_data_device)

A video drop opens media in the player that received the event. Welcome and
the File menu use the application-level window-opening policy. This follows
the video and initial-window drop routes in the pinned IINA source.

The main sidebar and Music Mode share playlist row gestures and insertion
geometry. An active row drag retains its pointer in window coordinates, so the
drop indicator follows the rows while the view scrolls beneath a stationary
pointer. The scroll view owns the edge timer and stops it on release or
cancellation. Selection and metadata refresh update existing rows in place
when their identities and order are stable. Structural changes retire the
gesture before a release can act on a different order.

The sidebar and Music Mode share a viewport projection of the playlist model.
The full list determines scroll extent and insertion indices. Each view builds
the visible rows, two buffer rows on either side, and any row needed for focus,
navigation, or a pointer grab. The projection preserves overlapping items by
native ID so a stationary pointer keeps its drag as the list scrolls.

The owning player stores the active catalog tab, the Playlist and Chapters
scroll positions, and the Chapter selection. Main-window and Music Mode
views restore those values when mounted. Each file starts with a fresh chapter
cursor and scroll position. The native chapter index updates the sidebar's
playing marker in place. The menu checks the entry whose time range contains
the observed playhead and aligns start times to the final entry's width.
The chapter viewport renders its visible range and neighboring rows while
keeping the full scroll extent. Keyboard focus survives activation and a
same-file chapter refresh follows the start time if it can identify the entry.
Playback markers, keyboard focus and selection update independently.
Each visible playlist or chapter row exposes a selectable item and a separate
accessible Play action. The row action only changes selection and focus. The
Play action uses the same playback command as keyboard activation. Keeping the
actions separate lets Windows expose both SelectionItem and Invoke.
The catalog switcher exposes a tab list so assistive technology can change
panes through the selected tab state.

The Music Mode window, controls and video viewport use the same control-strip
height. Hiding artwork selects a 72-point strip with the timeline beneath the
transport and expanded volume controls. The window owner supplies the catalog
height to the controls and artwork during resize. Windows settles it after the
sizing loop, and AppKit reports the end of live resize. On Linux the shared
presenter uses the last changed client size after configure events settle. The resize
updates the current window. Explicit show and hide actions update the
profile through its existing preference transaction. Changes to artwork open
space above the controls, and catalog changes open space below them. The
window owner tracks the last compact base height so both changes keep their
placement rules when applied together. Desktop bounds take priority if either
edge would move offscreen. Wayland delegates placement to its compositor.
Windows sizes the native video host and its controls against the same
constrained frame during a batched resize. Artwork and controls reserve their
height before the catalog uses the remaining client space. The catalog layout
keeps its preferred height for a larger client. The shared window sizes its
compact request against the display before asking the desktop to apply it.
On macOS this uses AppKit's visible frame around the Dock and menu bar. On
Linux the same bounded size distinguishes this request from a user resize.

The compact controls have their own lifecycle. The main player's idle timer
can hide its controller while Music Mode keeps the title and timeline mounted.
Pointer tracking covers the artwork and control strip and stops at the catalog.
Keyboard focus can reveal compact actions independently. Linux projects the
same live player menu through a compact button and F10.
The compact metadata owns its scrolling timers. A player activation can replay
finished text, using the same native focus event that retargets History and
Inspector. Windows also routes activation from the framed video owner.

The compact volume button keeps its place when the slider and level expand.
Wheel input over the button changes volume in either state. The saved slider
wheel preference applies to the slider's own hit area.
The regular scroll dispatcher opens the inline readout only when an artwork
gesture resolves to volume. A mouse wheel refreshes the OSD timeout. A
phased trackpad gesture dismisses its readout when the gesture ends. The
slider continues to use the player's volume limit and wheel preference.
Entering Music Mode clears the main player's queued on-screen messages.
The saved on-screen display preference still applies to the main player.

Audio-only subtitle rendering uses the player's existing libmpv output.
The shared OpenGL presenter signals readiness after creating the render
context, and the event worker then permits subtitle-only frames. The
embedded Windows presenter starts its video output at media open. An
explicit mpv force-window choice takes precedence on both paths.

Automatic Music Mode uses the track catalog delivered to the UI. A
pending switch owns a single deadline, which a new media generation or
incompatible catalog replaces. Stable playback leaves no timer running.
The catalog distinguishes local file URLs in imported playlists from
stream protocols. Changing the saved automatic-switch preference releases
the manual override and checks the current catalog with a fresh deadline.
The Windows embedded video owner queues Music Mode geometry and native menu
changes after the current UI read. Making those Win32 calls outside the
property handler avoids reentering an active AccessKit tree read. The UI holds
a decoded video's pending size until the window owner restores the main frame,
then applies the saved resize policy. Opening a replacement item clears the old
request. A subtitle-only canvas cannot supply the main player's natural dimensions.

Each player publishes file and folder selections, paste, external drops and
URL additions in submission order. Discovery runs off the UI thread. New
additions wait for a pending file open to dispatch. Clear retires pending
additions, and a new open or Stop retires the old media request and its edits.
The worker inserts each reference directly at its native
position instead of appending and moving it in a second operation. User
additions and clears collect native replies for one edit and publish the latest
outcome for the owning player's OSD. Silent application and plugin commands
keep the same queue and editing behavior.

The worker updates Shuffle when libmpv confirms a shuffle, restored order,
or queue edit. Pending submissions guide the next toggle until their replies
arrive. A confirmed edit clears Shuffle without reordering the remaining
entries. Playback navigation leaves the queue's Shuffle state in place.
The sidebar, Music Mode and Linux desktop media controls read that state.

The filter editor, saved-filter menus and shortcuts send audio and video
edits through the requesting player's media-scoped queue. The worker waits
for each native command reply before reading the chain for the next edit.
This lets successive toggles see the result even when the observed property
has yet to update. Row edits compare the displayed chain with the current
native chain, then edit the selected occurrence by index. The worker captures
the added filter's display name and publishes feedback after the native add
or remove succeeds. A replacement media generation retires obsolete replies.
Removal rebuilds the chain and preserves separators inside retained parameter
values using the native byte-count notation. Pause and resume feedback retains
the native clock values from the observation that produced it. The subtitle
export confirms a completed save for the owning media even when optional
messages are disabled.

Playlist drags send the selected entry IDs and destination entry ID to the
engine as one request. Play Next resolves the current entry and moves the
selected entries immediately after it in playlist order. The engine plans the
ordered moves before sending them to mpv, and only selected entries move.
The sidebar and Music Mode share one selection of stable entry IDs. Keyboard
focus and the context-menu target are independent of that selection. The
footer removes the selected IDs, and the UI reads localized summary text
from formatted total and selected durations supplied by the player.
Both views expose the playlist as a list of selectable rows. The player
retains an activation key's ownership until release so a held key cannot
spill into a different control when an action moves focus.

Playlist file actions use the selection resolved by the context menu. Trash work
runs off the UI thread and groups repeated references to the same path. Successful
moves send the original entry IDs and filenames back to the engine. The engine
skips vanished or changed entries and removes the current entry last so playback
can advance to a remaining item. Reveal groups items for Explorer, Finder or
the freedesktop file-manager service.

Playback History stores an optional decoder title beside the media reference.
Late title and duration observations belong to the active decoder and its
recorded visit. Replaying the same media in another window retires the older
visit's metadata updates. The outline uses media references as selection
anchors across group changes and refreshes. Updates to progress and file
availability change the existing rows in place when their identities and
order stay the same. The ListView materializes the viewport from the shared
outline model. Keyboard selection and menu actions use model paths and row
indices so they can reach entries beyond the currently rendered rows.
Group focus uses the date or location key shared by the heading and its
children. Up and Down reach the heading even if its children are hidden.
Right expands it or enters the first child, and Left moves back to the
heading or closes it. Disclosure retains focus on the same heading after
the outline rebuilds. Media selection and Shift ranges still use references
in the visible outline, so headings never become playback or file targets.
Each new entry keeps the resume filename chosen by mpv at the time of playback.
Matching keys replace earlier visits and read the same saved position after a
path-policy change. Stream keys preserve the original address. History reads
saved progress through the recorded key. Native file changes invalidate
in-flight reads. The visible History window coalesces changes and requests a
background read. Opening History also reads the current files. Rows without a
key stay visible and gain one when played again. The standalone archive owns
the metadata rows, independently of Settings, and ignores extra row fields.
Resume positions are read from mpv and kept in memory.
Moving a file or folder to Trash refreshes availability and keeps its
record available for separate removal. The trash worker rechecks local
targets and moves separately selected children before their folders.
Clear, remove and trash confirmations belong to the
History window. It holds one pending action, defaults focus to Cancel and
discards the action when the window closes. The application owns one History
window. Each live player registers a weak window reference and its command
sender. Focus changes update the playback destination, and player teardown
removes its registration.
The History owner saves the last normal window bounds and the chosen column
widths in the profile. The table clamps widths to the current viewport while
keeping the saved preferences available for larger windows. The minimum client
is 400 × 200 logical pixels. At narrow widths, the grouping and Clear History
buttons use icons and retain their accessible names. Restore keeps a
position on an attached display and leaves placement to the Wayland
compositor. Window bounds are sampled while the outline is visible and written
only when it closes or hides.
History checks selected local references on a background worker when playback
is requested. The probe distinguishes files, folders and unavailable sources.
Existing folders can show saved progress and use the normal file-opening
workflow. Show in File Manager rechecks local files and folders on a worker
before handing their paths to the platform. A newer History playback action or
closing the outline retires the pending open check. When the files are ready,
the outline finds the most recently focused visible player, including a
minimized player or Welcome.
The History owner shows the separate-window menu action while any
registered core is non-idle. Load, idle and teardown update that menu
state independently of player visibility. Play can launch a player
from standalone History. The separate-window shortcut uses the same
application launch path. Closing History applies the last-window policy.

Playlist subtitle associations belong to the player session and use media
filenames. The subtitle picker verifies the playlist entry before saving its
selection. Manual matches load the next time the entry starts. Wrong Subtitle
clears the associations for the selected rows and inhibits automatic rematching
until Stop. A single-file open matches siblings in one background scan of the
media directory and configured subtitle locations. Rows can use those results
before playback. The results stay with the playlist as playback advances and
expire on replacement or a discovery settings change. An explicit playlist
scans each entry when it starts. The decoder accepts matched files only for
the generation that requested them.
The in-window context menu scrolls when its actions exceed the available
height in either player view.

The playback worker owns subtitle encoding changes. It reloads external
subtitle tracks, waits for the native replies, and reads the refreshed track
list. It restores the primary and secondary choices by external path or
embedded track ID because a native reload may assign a new ID and select
the replacement as primary. The worker waits for the selected IDs in a new
track-list observation before submitting queued cycles. This preserves the
native order and command options for forward and reverse profile bindings.
A later explicit choice supersedes queued cycles for its lane. Replacing
the media retires the pending reload and selections.

The desktop drop adapters publish the position of a playable offer to the same
scroll view. X11 samples the native cursor after Winit reports the file list.
The sidebar and Music Mode use their current scroll offsets for the cue and
for the release position. Riina captures the destination entry's identity
before it clears the hover or hides a temporarily revealed sidebar, then
prepares the offered files off the UI thread.

On Wayland, the application registers one data device per seat on Winit's
display. Winit reads the display socket and Riina dispatches its drop queue
from the same event loop. Drop payloads are read in the background, and the
compositor's surface-relative coordinates select the owning window and playlist
row. Winit keeps ownership of the display.

On macOS, AppKit routes Finder files, browser URLs and text to the Winit content
view for the player or Welcome window. A subclass adds the drag destination
methods to that view for the lifetime of its registration. AppKit supplies
the release position, and a weak route delivers the drop on Slint's event loop.
The destination checks AppKit's permitted operations for hover, preparation and
release. A return to the source playlist reorders its existing rows only when
Move is permitted. A peer can copy the ordered references. If the operation
becomes unavailable, the preview closes and can reopen when permission returns.
A drag sequence identifies its preview through exit, cancellation and release.
[AppKit drag destinations](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/DragandDrop/Concepts/dragdestination.html)

Each player retains its latest 16 engine notices. A new notice appears once
over the open file, for as long as its text takes to read, and later playback
feedback replaces it. With no open file the status line shows it. The plugin
snapshot exposes the active notice. Clearing it leaves prior notices in the
history, and the engine logs each new notice when it occurs.

The app's named background tasks register until their work returns. Their
owners retain join handles where teardown depends on the work completing.
The application logs tasks still running when the main event loop exits.
UI deliveries that depend on a live window use a weak component handle.

`UiSession` releases its player ownership before the native presentation drops.
Windows native playback joins its worker before the target window can disappear.
On the shared GL route, the renderer retains player ownership until rendering
teardown frees the GL surface. The worker unregisters its wakeup callback, destroys
the native engine and only then releases the callback context.

On Windows, one application owns the event loop and all native players opened
from its windows. Each player owns its framed window, controls, timers and
playback session. Each new frame receives its own controls owner handle. Close
releases one player. Quit releases all remaining players before ending the
Windows event loop.

Explorer and the Jump List start a process for each selected file. A launch
that names only files, or nothing, passes its absolute paths over the profile's
named pipe to the application already running and exits. It also passes on its
right to take the foreground. The receiver applies the saved window, grouping
and duplicate rules to the files. If those rules send the whole selection to one
player, it waits for a quarter of a second without another file first. A launch
without files brings the last active player forward. Launches with switches,
network addresses, `riina-cli` and a different copy of the executable open in
their own process with its own application owner.
[Foreground rights](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-allowsetforegroundwindow)

The video-backed material uses a Windows Graphics Capture session only while a
surface displays it. The session ends two seconds after the last such surface
hides. HDR playback and the opaque fallback start none. The GPU shrinks each
frame before the CPU reads it. One worker compares it with the previous
sample, then blurs and delivers only a changed picture. A picture that stands
still is checked five times a second. Controls keep a plain tint when capture
is unavailable. The surface alignment check runs every frame
while the windows move and ten times a second once they have stayed aligned.

Native failures write a small dump to `crashes` in the profile from a thread
that waits for them. The profile keeps the five newest dumps and Riina never
sends them. Rust panics are recorded in `riina.log`.

A damaged preference or history file is kept under an `invalid` name while its
usable values carry over. A damaged update schedule starts again. History from
a newer schema stays in place and is not written.

Software Update is an application service shared by its players. Either menu
opens the same window and joins an in-flight scheduled check. On macOS the
service starts with the application and the idle app menu can check on demand.
The General settings edit one update policy per profile. Independent app
processes share the policy and claim a due check under a file lock. A worker retrieves public
release metadata and compares versions. A scheduled check opens the window
only when a newer release is available. The window can open the project's
release page. The Windows update adapter owns the installer offer, cancellation
and Setup actions. For a registered installation, its download worker stages
the exact installer named by the release and verifies the published size and
SHA-256. The download has no total time limit. It stops when the connection
delivers nothing for 30 seconds. Opening Setup requires a second user action. The adapter reinspects
the installation and keeps the verified file read-locked through the handoff
to the shell.

Playback power also belongs to the application. The first actively playing
session in creation order determines the request. General settings can
release it or let audio and Music Mode keep only the system awake. Player
close releases that session's registration before decoder teardown. Windows
uses process-owned power requests, macOS uses a Foundation activity, and
Linux uses desktop idle inhibitors and the logind idle lock when available.
The Linux requests run off the window thread.

Pause on sleep follows the native suspend notification and the current
preference of each player. Windows registers the framed playback owner, or
the shared-renderer window, for suspend events. The registration ends with
that session. Linux owns one system-bus logind subscription per application
and routes `PrepareForSleep(true)` to its open players on the UI thread.
macOS uses its existing Workspace notification and shares the pause policy.
Idle and shutting-down engines receive no pause request. [Windows suspend notifications](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registersuspendresumenotification) · [logind suspend signals](https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.login1.html#Signals)

On Windows and Linux, Winit focus events feed an application-wide focus
tracker. A short UI timer lets paired focus events settle before the tracker
decides which player lost focus and where it moved. The Windows video frame
and its controls identify the same player. Auxiliary windows and open player
file choosers preserve playback. macOS supplies the focus changes through
AppKit. An automatic pause belongs to one player and is scoped to both the
open request and the native media generation. Focus returning during a
replacement open leaves the new request's playback state alone.

Media discovery chooses destination players from the original selection before
enumerating folders or filtering files. A folder stays with its assigned player,
and a standalone playlist goes to mpv as a single reference. The Windows and
shared player managers use each player's current media for duplicate checks on
separate opens. An explicit grouped selection opens together even when only one
playable item remains after filtering. The player cancels its active
selection scan when a new request replaces it or the session closes. macOS
Finder and Linux desktop opens share the application document route. It keeps
the original duplicate reference through asynchronous preparation and
resolves the current destination when the files are ready. Linux passes each
desktop file selection as one bounded request to the profile's local listener.
If no listener owns the profile, the newly started process opens the selection
with the same window policy.
The selection worker distinguishes an empty playable selection from discovery
errors. A desktop selection reveals a receiving player's playback window only
after discovery produces media. Empty selections use the existing application
error queue, which holds the last-window policy until the alert closes.
The native worker reports an opened group after playback restarts on the
lead file and the playlist additions settle. Playback observations update the
feedback baseline quietly during loading and for 200 ms after the first
restart. The group message can then appear without an automatic track
selection replacing it.

Playback History sends selected rows to the current player or to one new player
according to the chosen action. These actions open an explicit playlist. A
double-click opens one entry using the saved window and resume preferences and
shows the stream progress dialog when the entry is a supported stream. When the
preference requests a new window, History sends the media directly to the
application's player manager, which can reuse an idle engine. A player already
showing the same file stays open alongside it.
mpv applies the saved position at load time. The History window reads saved
positions for display.
History changes are written on a background thread, which combines changes made
during a write. Exit waits for it. Clearing or removing entries writes at once.
Plugins receive recent files and history as shared lists that are rebuilt only
after they change.
Play in New Window in the playlist menu uses
the same explicit playlist open. The engine retains the selection policy through
navigation and appends. Same-folder media discovery skips it until a regular
media open replaces it.

### Plugin mpv operations

The player attaches its command sender before the plugin host starts entry
scripts. Getters and setters send typed requests to that player's mpv worker.
The worker copies read replies while their native event owns the data. It
holds write values until libmpv has copied them. Only the plugin worker waits
for a reply, within the deadline of its callback. Property replies stay out
of the public playback event stream and global plugin entries have no
player engine.

Binary node properties arrive as arrays of unsigned numbers, including when
the bytes are nested inside other native values. Each reply shares a byte
copy budget before those values are expanded into JavaScript numbers.

Playback options follow the pinned IINA property inventory. Transport
options require a reviewed network grant. External file lists require a
filesystem grant, and URL entries also use the plugin's allowed domains.
The worker clamps volume writes to the range selected in Preferences and
updates that range in the same queue as property requests.

Plugin commands use the same queue and wait for native replies. Standard
seek, Stop and playlist actions use existing player intents. Supported
native commands carry separate arguments through to libmpv. Media loading
and external tracks use reviewed file and network access. Quit is routed
to the application's shutdown handler so the player can release its
rendering and plugin resources.

Initial media opens after enabled plugin entries have initialized. The UI can
accept another open request during startup and honors the newer request.
Browser activation passes one validated link through a profile-scoped local
endpoint to the application event loop. Windows restricts its named pipe to
the current logon session. Unix uses a private socket with peer checks.
The application resolves the most recently active player before choosing
append, replace or a new player. Local link delivery shares the ordinary
media generation and window presentation paths. [Named Pipe Security](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights)

Hooks register on the player's native client. Each plugin realm owns its
registrations and runs the callbacks on its JavaScript worker. The native
worker keeps receiving events and answering property requests while a hook
awaits its continuation. A synchronous callback completes on return. An async
callback calls `next()` when ready. A failure, released registration, rejected
delivery or 15-second deadline releases a pending native hook. The worker
consumes each native continuation once and reuses vacant slots when that
preserves libmpv's registration order.

### Plugin subtitle providers

The plugin host catalogs the providers declared by enabled manifests. Menus and
Settings use stable provider IDs so changing the plugin list keeps the selected
provider associated with its package. Each search runs in the owning player
realm. The JavaScript objects stay in that realm. Only the display text and
result indices reach the chooser.

Downloads use the same realm that produced the selected results. The plugin
file scope resolves returned paths, and the download worker copies subtitle
files into the application cache. Built-in and plugin requests carry the
player's open request and native media generation. The chooser retires old
callbacks on cancellation, provider changes and player close. The worker
checks the generation again before attaching downloads.

Export uses the owning player's native Save dialog with the provider's filename.
The selected cache file is read on a worker and the destination is replaced
after the complete byte stream reaches disk.

### Plugin WebSocket servers

Each realm may start one WebSocket listener after permission review. A network
thread owns the listener and its connections on a single event loop. It sends
typed lifecycle, message and send-result events to the realm. Only the realm
invokes JavaScript callbacks and settles `sendText` promises. The realm's
memory limit covers incoming message bytes that a plugin retains. Text and
typed arrays are created on request.

Server replacement retires the previous listener and all its connections.
Each event identifies its listener generation so an old socket cannot update a
replacement server. Same-port replacement retains the listening endpoint while
closing the old connections so the new server can start immediately. The
listener shuts down and joins its network thread when
the realm closes, including during plugin reload. Connections, message sizes
and send queues are bounded. A busy realm pauses socket reads until delivery
can resume.

### Plugin runtimes and player ownership

The application owns one global plugin host. Each enabled package can register
one global realm, which survives closing or opening a player. Player entries
run in their own playback sessions. The application host distributes package
changes to those sessions and waits for their acknowledgements before an
installer can replace an active package. Closing the application retires the
global entries.

[`plugin_host.rs`](../crates/app/src/plugins/plugin_host.rs) owns the player
handle and starts its worker. The [player worker](../crates/app/src/plugins/plugin_host/player.rs)
owns the per-player command queue and plugin sessions. Its
[event module](../crates/app/src/plugins/plugin_host/player/events.rs) delivers
playback and window changes to those sessions and forwards their replies. Both
hosts use the [package catalog](../crates/app/src/plugins/plugin_host/catalog.rs).
Settings and the hosts share the readers for saved enablement, order and grants.

The mpv worker copies values for requested property changes into the same
sequenced history as raw engine events. A property callback precedes the
generic notification for the same native change. Snapshots retain up to 256
records and 4 MiB of encoded property values so UI coalescing preserves
intermediate notifications within those limits. The plugin host uses each
sequence once. Startup entries read the latest available snapshot while the
host retains the queued notifications for delivery after registration.
Callbacks preserve the distinction between no argument and a JSON null.

The same coordinator delivers global menu actions from players and the
application. The application attaches a windowless presenter on macOS.
That presenter opts into its own menu snapshot and tracks changes to global
standalone windows. Windows and Linux use the player routes without that
extra snapshot or change counter. The platform adapter also supplies AppKit
close notifications and Linux standalone window shortcut ownership.

On macOS, startup loads enabled global entries even if the selected launch
action leaves the app without a player. The coordinator wakes the UI when a
global entry requests a player or changes its standalone window, menu or
developer registration. The AppKit application menu reads published global
contributions and defers menu mutations until tracking ends. An action carries
the generation of its owning realm so a selection from before reload cannot
reach a replacement entry. The Developer Tool uses the same global console
whether or not a player is open, and retires it when its realm stops.
The application checks WebView frames and console output while the tools are
visible. Prompts and file pickers can use the application when no visible
player can host them. Plugin tools and application dialogs participate in the
same quit policy as other app-owned tools. The platform presenter chooses
the owner. A notice occupies the same dialog slot as a prompt or picker and
is cancelled when the owning plugin stops.

Settings and both plugin hosts share package discovery. Links and development
folders keep their project location, with permissions and preferences stored
in the Riina profile. If two packages declare the same identifier, discovery
assigns the additional copy an identity derived from its installed filename
while both copies are present.

Uninstall waits for the application and player hosts to retire the plugin
before moving its installed folder out of the catalog. If saving the disabled
state fails, Riina restores the package and its grants. The package lock
serializes installation, replacement, and removal while the profile keeps the
plugin's data and preferences.

Settings owns the Get Plugins sheet. Official entries are available as soon as
it opens. The community list uses the public catalog named by the pinned IINA
store. Bounded background requests fetch GitHub details for the latest
selection. A previous result cannot replace the details for another entry or
an entry in a reopened sheet. The installer matches a selected catalog entry
against the staged manifest before the existing package review. The inventory
is the authority for the sheet's Installed state.

A controller can reserve a player ID and ask the application to open an
independent playback session. The request uses the same reviewed file and
network access rules as the player's open API. The player starts its owner's
entry by default. A controller can opt into the full enabled plugin set.
The controller owns the player until either the window closes or the
controller retires. Reusing a numeric ID after reload creates a new ownership
token and cannot address the retired session.

Messages from a player carry its internal label to the package's controller.
A controller's numeric target selects one of its players and a null target
selects all of them. A string target resolves an ordinary player's internal
label. The user label supplied at creation is returned by the child API.
Messages sent before a new player registers stay in a bounded queue until
its entry can receive them. The application currently allows 16 live players
per controller and 32 pending launches across controllers.

### Plugin application menus

The player keeps global and player contributions grouped by their package.
Menu rows carry their depth and role up to the compiled Slint menu provider.
The provider restores the subtree before Slint supplies entries to the native
menu, the in-window menu or its shortcut dispatcher. Contributions after the
fifth top-level row of a package go into More. Leaf entries retain the item
identities that dispatch actions through the player to their owning entry.

The provider extends the pinned Slint runtime interface in the UI crate.
Slint continues to own presentation and menu lifetime on every platform.
The provider refreshes the contribution tree when Slint assigns a new root
identity after a binding change.

### Playlist context menus

The sidebar and Music Mode share one playlist footer. Add and Sort use the
platform playlist menu adapter and remain attached to their opening surface.
The toolbar menus require only the surface identity. Row menus also keep the
selection and identities needed for row and plugin commands. The in-player
menu restores its previous focus on close.

The focused playlist supports typing a title prefix in the sidebar and Music
Mode. The player searches the full playlist, including rows outside the viewport,
and keeps selection, keyboard focus and the playing row independent. Matching
uses case-folded Unicode titles and visible artist labels. A pause in typing
starts a new search, and repeating a prefix can advance to another match.
Quick Settings track lists share the prefix matcher and match the track
caption shown in the list. A match activates the focused track lane through
the normal selection command. The displayed selected indicator follows the
engine observation. Modified shortcuts continue through the player key scope.

Playlist rows and Quick Settings track lists share one native input context
per player. Committed text goes through the same matcher as keyboard input.
The focused row moves the candidate position as it resizes or scrolls, and
losing focus releases the context. Pending matches use stable row tokens so
a track-list reorder can preserve the destination. The remembered playlist
row can recover focus after window activation.
[AppKit type selection](https://developer.apple.com/documentation/appkit/nstableview/allowstypeselect) ·
[Winit candidate area](https://docs.rs/winit/0.30.13/winit/window/struct.Window.html#method.set_ime_cursor_area)

On Wayland, both tables use the same compositor text-input bridge as the
embedded browser. The compositor can enter the bridge's text-input object
instead of the one Winit registered. The bridge sends the focused row's candidate
position there. Tables accept committed text and omit surrounding text.

Live Text uses the same desktop popup adapter. The overlay supplies the line,
the selection state and the popup position. The resulting action is bound to
the recognized-region model, the paused frame and the current open request.
The popup restores focus before Select All focuses the requested line and
selects its text.

The player captures the playlist entry identities, filenames and selected
indices when opening a menu in the sidebar or Music Mode. A row action can
continue after unrelated edits if its ordered selection still matches. Plugin
actions keep the original index context. Clear and Paste require the original
queue. File and URL action availability comes from the selection. Copy URLs
preserves the playlist order of supported stream URLs. The browser launcher receives eligible HTTP
and HTTPS URLs. Both commands apply when the selection also contains files.

Desktop drop and playlist clipboard adapters normalize explicit stream URLs
before submitting them to playback. Plain local drop paths retain their
filename spelling. AppKit reads the source's file and stream items in order,
including the filename array used by IINA, and does not split a native item
at a newline. X11 and Wayland copy mixed selections as both an ordered URI
list and plain text. Percent-encoded file URIs preserve filename line breaks.

The playback surface classifies a drop off the interface thread. Playable files
use the regular opening route. If no playable file is available, supported
subtitle files use a media-bound track command with the generation captured at
drop time. That command leaves an outstanding media request alone. Starting
another open or closing the player cancels any unfinished drop preparation.

The player builds localized titles from the displayed filename or selection
count. It supplies section headings as distinct entries without actions.
AppKit uses native section headers on macOS 14 and later. Older AppKit menus,
Win32 and GTK use disabled labels. The in-window popup exposes headings as
static text and skips them during keyboard traversal.

Built-in actions share the presentation path for plugin contributions. A click
below the rows passes an empty selection to each builder. The plugin host
starts builders in the player realms and gathers their replies under one
deadline. Each realm owns its callbacks and retains the latest popup's items
until an action is chosen or another request supersedes them. The player
discards replies and activations when the playlist, selection or originating
surface changes. Win32, AppKit and GTK track native popup menus. Wayland and
the native fallback use the scrollable in-window presenter.

### Subtitle chooser menus

The Subtitles panel and on-screen controller use the contextual menu
presenters. The controller also lists the engine's loaded subtitle tracks.
Each player allows one manual folder scan at a time. It shares candidate
discovery with subtitle auto-loading and delivers the result only while the
same media, open request, preferences and source control still apply.

The manual Audio and Subtitle file pickers use the active decoder entry's
local parent folder. The same extension sets drive the native picker filters
and validate the selection. A video container can supply either kind of track.
The picker captures the open request and decoder generation. The player checks
both before dispatch and the worker checks the generation again before adding
the track. On Windows the Shell applies the current file's folder over the
previous picker location. [IFileDialog folder selection](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifiledialog-setfolder)

The playback worker distinguishes rejected explicit track additions from
automatic subtitle matching. Its snapshot carries the latest rejection for
the current media generation. The player defers the alert while a picker or
another dialog owns input, places focus on OK with the message as its
accessible description, and clears the alert and any deferred rejection
when the media changes. Explicit rejections use the alert and the native
diagnostic log. Rejected automatic matches stay in the diagnostic log.
Selections go through the owning player's media-scoped command channel.

Shooter.cn searches local content and downloads its matches in one background
job. The provider parser retains the validated download address and format for
each match. Repeating the action for the same media shares the pending job.
Switching providers, replacing the media or closing the player retires its
result. The UI queues successful files as one attachment for the requesting
media. OpenSubtitles and Assrt.net pass a single match to the download action
and let the player choose among multiple matches. [Pinned IINA provider flow](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/OnlineSubtitle.swift#L145-L157)

Assrt details supply individual downloads or a direct payload. Riina accepts
supported subtitle files and safe ZIP members within the per-file and per-result
limits. A VobSub index uses the packet file with the same basename from its
directory and archive. The cache assigns one unique basename to both and sends
only the index to the engine. Export publishes a new companion before replacing
the selected index and preserves any existing companion. [Assrt.net API](https://secure.assrt.net/api/doc)

For a manual stream lookup, the chooser captures the observed playlist entry
and media generation. It takes a title from mpv for OpenSubtitles or a decoded
filename stem for Assrt.net. A transport-derived fallback title is filtered
before it reaches the editable search field. OpenSubtitles stream requests
carry a title and the selected languages, converted from the saved ISO 639-2
codes to the two-letter codes of the service. Local requests can also include the
file hash and size. Shooter.cn and automatic built-in lookup require a local
path.
[Pinned OpenSubtitles stream query](https://github.com/iina/iina/blob/fbcff4df7183b335880396af0655f6bb89d46442/iina/OpenSubSubtitle.swift#L309-L325)

### Plugin input

Player realms register normalized keys and video-surface mouse events. Each
player maintains weak subscriptions to its own realms and publishes a snapshot
when installing the initial profile and applying profile changes. Publication
completes before a startup entry can read the profile. The UI calls the matching
higher-priority key listeners before the normal binding and the lower-priority
listeners afterward. A truthy reply stops propagation. Mouse-up listeners run
before the configured click action.

The existing window event filter captures macOS mouse data when AppKit's
current event matches the player and its Winit event. Button transitions carry
the native click count, window coordinates and pressure. Drag callbacks carry
the native pointer coordinates and pressure with the associated press count.
Key callbacks use the matching AppKit event's window coordinates. The player
matches its window, key code and press or release before taking the sample.
Other desktop backends use the last observed pointer position for key events.
Separate move and button samples keep a buffered drag from taking data from
the following release. The video surface remains the input owner. Focus loss
and pointer cancellation discard the player's previous gesture and click state.
When another control handles a mouse release, the next native pointer event
retires that button's gesture. Slint can still deliver a buffered final drag
before the release.
Other platforms use Slint coordinates and the player's click recognition.
[AppKit current event](https://developer.apple.com/documentation/appkit/nsapplication/currentevent)
[AppKit pointer pressure](https://developer.apple.com/documentation/appkit/nsevent/pressure)

The UI gives both priority groups one 16 ms deadline. Input with no matching
listener proceeds immediately. Requests that expire before execution are
discarded, and a reply that arrives after the player has moved on has no effect.
Text editors, dialogs, crop controls and reserved native menus keep their own
input paths.

The installed keyboard profile resolves conflicts for plugin menu shortcuts
using the same platform key normalization as playback. The player retains the
requested shortcut so it can restore the accelerator after a profile change.
Both menu presenters receive the resolved shortcut and the conflict count.
Desktop media adapters send transport buttons through the player's installed
profile dispatcher. The native idle menu projects its shortcuts from the same
ordered mappings.

Application directives share player menu callbacks for file and URL opening,
playlist and subtitle exports, file-manager reveal and both reflection axes.
The keyboard path consumes repeats of both file-removal directives. The shared
file worker captures the native playlist identity and filename before removing
a local file. Successful removals submit those identities to libmpv and leave
failed or superseded entries alone.

The Settings shortcut editor keeps the recording, generated command and note
in its draft. The portable builder emits one profile command from the chosen
action or property inputs. The user can edit the resulting command through
the same raw field used for imported profiles.
The application publishes committed shortcut settings to players using the
same preferences path. File edits reload the installed mappings for that set
after the write succeeds. The editor captures the selected profile and file
contents on open. A stable lock serializes profile writes and rejects a
replacement based on older contents. System media defaults belong to runtime
resolution and stay out of custom mapping files unless explicitly assigned.

### Plugin sidebar surfaces

Each player owns its plugin sidebar documents and selects one tab for display.
The sidebar shares the confined package protocol with the overlay and standalone
windows. It tags each document and routes browser messages to its owning plugin
instance, so an old page cannot deliver messages after that plugin is reloaded.
Windows, AppKit and X11 attach native browser children. On Wayland the selected
WebKitGTK document supplies a transparent image inside the shared sidebar. Its
pointer and wheel input uses sidebar-local coordinates. While the browser has
focus, WebKit handles text editing and the GTK shortcut adapter routes reserved
window actions to the owning player. Closing or switching tabs releases browser
focus and pending captures while retaining the document.

### Plugin file operations

Player and global plugin entries use the same filesystem scope. Private paths
are resolved inside the package's data and temporary directories. Current media
paths require the reviewed filesystem grant. Scoped track aliases resolve through
the player's observed external tracks. Listing paths can be appended directly to
the requested directory alias. Recursive listings retain Riina's entry limit.

Text writes and downloads stage the complete bytes beside the destination before
publishing. Private writes replace the name while readers retain the version they
opened. External writes publish only when the name is still vacant. A move uses
the native no-replace operation. Across volumes, Riina reserves the original
entry beside its source and copies to a temporary directory on the destination
volume. The finished entry is placed with the same no-replace operation. If
copying or publication fails, the original returns to its starting name unless
another writer has claimed it. In that case the error identifies the retained
source. If source cleanup fails after publication, the error identifies any
remaining original data. Directory copies reject mounts and unsupported entries.
Moves and Trash preserve the final external directory entry, including when it
points to a symbolic link. Common text encodings use the shared strict decoder.
Additional legacy encodings use the runtime's native converter. Reveal uses the
desktop file manager's item selection for both individual files and groups.
Windows converts a canonical drive or share path to a Shell path only when
normal path resolution yields the same entry. Linux uses the file manager's
D-Bus selection API and falls back to opening the containing folder.
Player and Settings actions dispatch selection on a worker so the shell
request can complete while the window continues responding.

[Windows rename semantics](https://learn.microsoft.com/windows-hardware/drivers/ddi/ntifs/ns-ntifs-_file_rename_information)
[Windows volume moves](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexw)
[Windows Explorer selection](https://learn.microsoft.com/en-us/windows/win32/api/shlobj_core/nf-shlobj_core-shopenfolderandselectitems)
[FileManager1 item selection](https://wiki.freedesktop.org/www/Specifications/file-manager-interface/)

### Plugin XML-RPC calls

XML-RPC uses the shared HTTP worker and checks the same reviewed domains.
Dates and byte sequences cross the worker boundary with type information.
Ordinary structs preserve their member names, including names used by the
internal encoding. A protocol fault rejects the plugin promise without a
value. HTTP and response errors reject with the method's status, reason and
description.

### Plugin video overlays

The player owns each overlay WebView. On native Windows it sits in the video
host. The shared Windows and AppKit players attach their overlays within the
video viewport. Linux renders each WebKitGTK view offscreen and composites
its premultiplied pixels above the video and below player controls. Each
visible view has at most one snapshot pending. Static pages are sampled less
often, and unchanged pixels keep the existing Slint image. The shared presenters
hide overlays during crop edits, modal dialogs and Music Mode while retaining
the documents.

Overlays and standalone plugin windows share the confined page protocol. The
page origin isolates browser storage and a document ID ties messages to the
active page. Overlay replies also carry the owning plugin realm so a retired
WebView cannot send a message to a replacement entry. Hit testing uses the last
DOM result for the current pointer position. Moving the pointer, changing the
document or hiding the view invalidates the result. On Linux the frontmost
clickable document receives the press. Its release belongs to the same document
even when the pointer moves outside the element.

### Standalone plugin windows

Each player or global entry owns one standalone window state and a distinct
browser origin. The UI reads that state and creates a native window on the
first open. Close hides the WebView so reopening retains the document. Each
open request can raise the native window even when a close and a reopen arrive
before the same UI update. Frame requests record each supplied axis so repeated
values can restore a manually moved or resized window while preserving other
axes. AppKit applies those changes to the live window frame in screen points.

When an entry retires, the UI drops its WebView and native window. The
application owns the global standalone and developer windows. On macOS, a
pending global window open participates in application lifetime while the
native shell is being created. Each player owns its own plugin windows and
queues presenter work separately from the plugin timer. The Linux global WebView
resolves application shortcuts through the current player. Global utility
dialogs use the focused player when one is available.

Package assets use a confined custom protocol. Simple-mode markup and style
can be set while the window is hidden or its page is loading. A document ID
ties bounded messages to the page that sent them. Loading another document
clears pending messages and listeners. IPC callbacks also check the owning
entry's lifetime.

Windows and AppKit use a Slint window with a native WebView. Linux uses a
GTK top-level window and WebKitGTK, with event delivery on the player UI
thread. The compositor controls final placement under Wayland.

### Plugin utilities

The player and global realms share a utility API. Filename lookup and path
resolution follow the filesystem grant and reuse the plugin's existing path
scope. Helper execution also requires the reviewed `process-execution` grant.
A helper receives an argument vector and a limited environment. Its supervisor
reads stdout and stderr independently and delivers output and completion to
the owning realm. Each realm allows two active helpers with a two-minute
deadline and 1 MiB per output stream. Closing the realm cancels those jobs.
Native helpers run with the user's account permissions.

The `open-external` grant permits HTTP(S) links and scoped folders to open in
other applications. Local file associations also require `process-execution`,
since an association can execute native code. Utility credentials are stored
by the platform credential service under the plugin, service and account
identity. The player permits one plugin picker at a time. Picker results
return only to the requesting realm, and a stale selection is discarded.

Confirmations and text prompts share the picker slot. The JavaScript call
waits in its realm while the UI event loop keeps running. User wait time is
excluded from the remaining JavaScript turn and startup budgets. The host
signals dialog cancellation before joining its worker on shutdown. A stale
prompt closes when its realm or player retires.

## Preferences

Settings search indexes localized control titles and aliases separately from
navigation. It reads choice labels from the models already displayed by the
controls, including catalogs projected after the window opens. A multi-word
choice match can use the control title and a single option. The results list
also matches the help text shown on each page. The pages and the search index
use the same localized strings. The index normalizes descriptions once and
matches each description separately. Results group controls by page and section.
Parent relationships follow control identity within the section, and their
captions use the same localization table as result titles. Each result model
supplies the row bounds used for painting,
pointer input and keyboard reveal. The results list keeps the selected item in
view while the search field owns keyboard input.
The Settings window observes outside presses in
logical coordinates and lets them reach the normal input handler. The result
popup can close while the field retains its query. A delayed focus check verifies
that the window or field is still inactive before dismissal. On Windows, this
check also reads the native keyboard focus when activation notifications disagree.
Arrow navigation reruns the query when reopening the list. Pointer previews keep
the result list open on page changes. Double-click, Return and accessible activation
confirm through the same reveal route. Every Settings page uses a shared scroll
view to reveal the selected control's measured bounds after its disclosures lay out.
The outline follows that control and observes the motion preference. Interface
uses distinct targets for the controller and OSD auto-hide settings.

Audio Hardware and the Audio scroll routes share one height model. S/PDIF
expansion is view state. Searching for a codec opens that view before its
anchor is revealed. Codec edits still go through the portable audio settings
transaction. The preferred-device model keeps the saved endpoint alongside
the current driver-compatible device list.

Subtitle text and position panels share a row layout. The text disclosure's
height and the position cards' combined height also determine where the
following scroll sections begin. The Settings and Quick Settings color
pickers route edits by text, outline or shadow. A shadow edit uses the
existing persisted shadow value and engine command on each platform.
Subtitle position validation, commands and observations share the engine's
0–150 range.

Plugin preferences use a separate store per installed identifier and profile.
Player and global realms share pending values, and each realm uses the
package's manifest defaults when a key has no override. Explicit sync merges
pending keys into the latest saved values while holding the file lock, then
uses the same atomic replacement as application settings.
An IINA property list supplies the saved values when the JSON store is absent.
Riina matches the installed identifier against the filename on disk and keeps
the original property list when a sync saves the merged values as JSON.

An installed package can declare a local `preferencesPage`. Settings opens it
in a native WebView with an isolated origin and confined package resources. Its
bridge reads the same defaults and pending values as the plugin's realms.
Form changes update that store. Closing the page, leaving Plugins, or closing
the owning Settings window saves the pending edits and releases the WebView.
The WebView uses the same native window shell as standalone plugin windows.

Plugin information in Settings shows the manifest metadata, permissions, source
and author contacts without starting the package. A declared `helpPage` can
open a confined package document or an HTTP(S) page. Help uses a private native
WebView with no plugin API, and its lifetime follows the Settings window.
GitHub update checks initiated from the information panel use the existing
package staging and permission-review flow.

Finder groups containing an IINA plugin archive route the first package to
Plugins in Settings. The local picker, Finder and GitHub installs stage
packages on a worker, then show a review dialog under the Settings window.
The reviewed package holds the package lock through placement, grant and
enable changes, and rollback. Closing Settings cancels an outstanding
review. An accepted installation can finish in the background. A supported
package with an available runtime starts after the user approves the review.

`preference_load` reads and validates the startup settings. Recovery preserves a
copy of invalid input and loads recoverable fields. `PreferenceModel` holds the
committed settings on the UI thread and delegates persistence to
`preference_store::Writer`. Section bindings read and validate their controls and
project the saved settings into the Settings form and `PlayerPreferences`.
The profile stores a single appearance mode. System appearance reads the
native window theme when available and uses the dark palette until the system
reports a theme.
The Settings form initializes from the saved profile before the player attaches
its live state and actions. General playback preferences and screenshot controls
use the same form projection when they refresh from a player. Screenshot edits
preserve the template and project to a player after the save succeeds.
The format selector follows the current IINA Settings order and also applies
to clipboard-only captures. Update and playback power controls save through application
services, with failures reported by the Settings owner.
Settings search builds a localized index from the ordered page catalogs when
the window connects. Each result carries an index into the original actions,
so keyboard and pointer activation share the same disclosure and scroll
targets. General and Interface read the
live layout after expanding a disclosure. Video search shares the rendered
card positions, including the offsets introduced by Live Text or the macOS
display profile control. Search checks current feature availability for each
query and selection. Subtitles search opens the relevant disclosure and offers
credential fields for the current provider. Revealing a credential preserves
the selected provider. The localizable subtitle
encoding menu uses the portable ordered encoding table for the mpv values.
The player sets mpv's subtitle auto-load default at startup. Riina scans a
bounded set of search directories, then matches candidate subtitles to media
stems. The sibling media and subtitle scans share the same hidden-file and
symbolic-link rules. A successful Settings save projects discovery mode,
priority keywords and search paths into each player and form for the same
profile.
Keyword priority orders the files returned by the matcher. The native player
attaches those files to the requested media generation. Once the preferred
track is available, the worker reads the native primary lane setting. It
selects the first eligible match when the primary lane is empty and set to
automatic. An explicit None or an active primary track keeps its selection.
Tracks assigned to the secondary lane keep that assignment.
Unrelated edits leave the decoder's subtitle options alone. Placement,
language and encoding changes send only the required live commands. The
text border style maps to libmpv's `sub-border-style` and applies to players
using the same profile. On failure the transaction queues restoration for the
accepted decoder changes and refreshes the form.
Key Bindings, Advanced and Utilities search share the scroll positions of
their visible controls. The Plugins page scrolls the entire installed list
while its modal dialogs remain attached to the Settings window. Plugin
information and permission reviews use translations from that window.
Audio device models keep the recorded name and description separate from the
display caption, including when the last selected device is disconnected.
The controller clock reads libmpv's elapsed, duration, remaining and scaled
remaining values. At end of file, the playhead, elapsed label and Jump To
field show the known duration while the decoder retains its last frame. Clock
precision changes only the text. Music Mode reserves equal space for its
two clocks, using the wider label to keep the playhead centered. A committed
controller option refreshes players and open Settings forms using the same
profile, including paused players.
Clicking the right clock and selecting precision from either clock's menu
use the same persisted profile values as Settings.
The idle macOS AppKit menu opens an application-owned Settings form from the
current profile. It saves validated edits under the same profile lock as
player sessions. The store merges differences between successive form values,
which preserves concurrent changes to other fields and values rounded for
display. The form uses the application plugin host for package changes and the
shared recent-file and history services for Utilities actions. The app menu
routes to the current player when one is configured, including behind Welcome.
The idle form can remain visible when playback starts. Ordinary edits in that
form change the profile used by subsequent players.
At shutdown, `session_preferences::SessionState` saves runtime settings over
the model's committed settings. Its resume write checks the profile's current
resume revision under the preference lock. Clearing history advances the
revision so a player that was already open cannot restore the cleared entry
at shutdown.
Windows can end the process as soon as every window has answered
`WM_ENDSESSION`. A hidden top-level window closes the players and finishes
pending writes before it answers, so signing out, restarting and an installer
that closes Riina keep playback positions and settings.

`RecentActivity` projects Open Recent and Welcome resume state at application
scope. Player menus, Welcome and plugin snapshots use the same document list.
A local path and its file URL share a document
identity. The newest entry retains the reference it was opened with. Welcome
preserves selection across those aliases and changes from other players. Resume
uses its own reference and time. A file already shown as Resume is omitted from the
document list, including when it was opened through a file URL or symlink.
Welcome displays its document list while a background worker checks whether the
resume file is available and resolves local aliases. Each Welcome window keeps
one worker. A result belongs to the revision that requested it, including when
Welcome reopens with the same file set.
Reopening a recent document uses the same media preparation and window routing
as the file picker. A saved folder expands off the UI thread and opens its
playable files together in natural order.
Windows and Linux persist Open Recent in the profile. A manual selection updates
that list in one transaction. A resolver checks local paths in the background,
and a separate writer serializes desktop registrations and clears. Clear Menu
empties the profile list immediately, retires queued and in-flight lookups, and
queues the native clear ahead of newer registrations. On Windows, the writer
uses the Riina AppUserModelID and creates a Jump List link targeting the player
with the file as a single Unicode argument. Riina's file-type registrations
carry the same app ID. Native open and save dialogs defer recent-file
registration to the application policy. Track pickers use Explorer item
identities when opening the current media's folder. Linux removes
Riina's entries from the shared XBEL store and preserves entries owned by other
applications. The writer reports desktop errors to the application log.
Shutdown gives a pending native clear
up to two seconds to finish after the windows close.
On macOS, AppKit owns the list and its item limit. The idle and player menus,
Welcome and plugins read its ordered entries. The default-off recovery stores
bookmarks and restores them on launch when AppKit's list is empty. A background
worker reads and refreshes bookmarks without opening dialogs or mounting disks.
AppKit applies the result on its main thread only while the recovery is current.
Opening a new document or clearing recents retires an earlier recovery. The
backup keeps unresolved entries for disconnected volumes. Clearing recents
removes the backup along with the native list.
Open Recent can clear independently.
Settings Utilities also clears the shared Playback History archive and the
resume entries. The separate History window's Clear action edits the archive.
The Settings window owns Utilities confirmations and discards them when it
closes. A confirmed action calls its profile service once. Acknowledgements
stay on the owning window. Cache sizes refresh on entry, reopening and clearing.
OpenSubtitles and Assrt credentials load directly from the system credential
store. Profile recovery only retains the parsed settings and backup location.
See [Add a preference](recipes/add-a-preference.md) for settings changes.

The application Settings adapter owns the macOS profile form, the reusable
subtitle font chooser, and the choice of destination for plugin archives.
The chooser routes acceptance to the invoking player or the Settings form.
The player writes the runtime font without changing the profile. Settings
edits save the default and distribute it to players on the same profile.
Settings attaches the chooser as an AppKit sheet or an owned modal window
on Windows. Linux retains the separate chooser and blocks the form's input
until it closes. A player Settings request
can raise an already visible application form. Otherwise the player owns its
own form. Both build their controls from the same profile and apply edits
through the same Settings store.

The Log Viewer is application-owned. The Window menu and Advanced Settings
open the same window and share its filters and selection. On macOS the idle
Window menu can also open it. The viewer reads the
profile's diagnostic and optional mpv log in bounded batches only while it is
open. Each file keeps its original order and records from the two clocks are
combined in read order. Unchanged polls keep the current list and selection.
New records extend the existing row model when the visible view is append-only,
preserving the measured rows and selection. The list lays out wrapped messages
at the current column width and uses the toolkit's measured row navigation.
Follow Latest keeps the end in view as records arrive and text reflows.
The viewer owns its save dialog. Confirming a destination refreshes the log
sources and captures either all retained records or the current filtered view.
The writer receives that fixed snapshot and saves it off the UI thread.
The viewer records ordinary moves and resizes so it can save the last normal
frame at window close or application quit, including from a maximized window.
Inspector, Playback History and Log Viewer share monitor-aware placement.
On Wayland, the saved client size is restored and the compositor places it.

About shares one window across player menus and the idle macOS menu. When
opened before playback, it reads the installed libmpv and FFmpeg version
properties on a background thread. The query uses a short-lived client with
null outputs and loads no media or user configuration. The platform adapter
holds the result and a weak About window. Opening About from a player clears
that window reference, so the idle probe cannot overwrite the player's versions.

The application lifecycle adapter determines which tools can delay last-player
shutdown and closes the appropriate tools on Quit. History and the filter editor
can outlive a player on every desktop. The idle AppKit menu also retains About,
Log Viewer, Open URL, Software Update, Release Highlights, Settings and plugin
tools. Each tool owns its own visibility, cleanup and close notification.

The shared player manager owns session registration and media routing.
Its closing module handles deferred teardown, parked players and the action
after the last window closes. On Windows, native window callbacks reach the
application owner through weak handles. Both managers use the same conversion
for a player window's media selection and optional resume position.

The Windows application owns a new player before Winit realizes its host.
Selecting the same media during startup can match that player by its opening
reference. If the host is still pending, startup requests focus as soon as the
native window exists. Windows applies its usual foreground activation rules.
[Winit window focus](https://docs.rs/winit/0.30.13/winit/window/struct.Window.html#method.focus_window)

The Window menu adapter owns a shared catalog on Windows and Linux. Each
session supplies the display it owns and retires its registration before native
teardown. The catalog keeps minimized players and omits hidden playback frames
that have no visible Welcome surface. It samples window-manager state while
players exist and publishes menu rows only when titles or membership change.
Bring All to Front on X11 uses the visible surfaces and retains the initiating
player in front. macOS registers Window, Help and Services with AppKit as the
application switches between menu bars. Close, Minimize, Zoom and Bring All to
Front follow the native responder chain. Both menu bars use the same Edit menu.
Native responders, including browser editors, handle their own edits. The
adapter for Slint resolves the focused text item in the key window and uses that
item's clipboard, selection and undo history. It keeps only weak window handles.
Case conversions use AppKit's localized string operations and submit the selected
range or current word through the same Slint text commit path as Wayland input.
Speech uses the selected plain text or the entire focused field as the utterance.
The application owns the synthesizer so Stop Speaking works after focus changes.
Password fields are excluded from both actions.
[AppKit Speech](https://developer.apple.com/documentation/appkit/nstextview/startspeaking(_:)) ·
[System speech synthesizer](https://developer.apple.com/documentation/avfaudio/avspeechsynthesizer)

Wayland window selection uses the guest queue on Winit's display connection.
The selected player stays weak while the compositor returns an activation
token. The request uses the latest input serial for the menu's surface and
seat. The guest queue submits the request after dispatching those input events.
A newer selection replaces a pending target.

A Wayland desktop document launch carries its compositor token with the
validated paths across profile activation. Startup removes the token from the
environment before starting workers. Media discovery and duplicate lookup
choose which player receives it. Only the first destination of a document batch
uses the token, and the same guest queue requests activation of its surface.
[XDG activation protocol](https://raw.githubusercontent.com/wayland-mirror/wayland-protocols/main/staging/xdg-activation/xdg-activation-v1.xml)

Release Highlights and About each have one application-owned window. Highlights
reads notes bundled for the package version and opens the browser only through
its release link. The macOS Help menu keeps the guide, support links and the
debug report action available before a player opens. AppKit supplies Help search
for both menu states. A profile lock coordinates automatic launch across
processes.
The version marker is created after the guide opens. About follows the appearance
of the player that opened it and stays usable when that player closes.

Open URL is application-owned and receives the initiating player from the File
menu or Welcome. Its normal and alternate actions use the opening preference
to select a current or new player. The window keeps the address for retry when a
load fails. The worker associates each attempt with mpv's playlist entry ID,
including the successor entry for a playlist redirect. A replacement invalidates
the pending attempt before cancellation can act on the new file.
The typed address parser converts international hostnames to ASCII and percent
encodes raw URL text. It keeps delimiters, existing escapes and the order and
spelling of query tokens so signed URLs reach the engine intact.

User selection resolves native aliases before shared discovery. A selected
internet shortcut yields its explicit stream URL from a bounded text read.
The same decoder accepts UTF-8 and UTF-16 and preserves existing query bytes.
New-player routing compares the resolved reference, so a shortcut and its
stream can reuse the same player. Plugin startup retains the source reference
that passed its permission review. [Windows Internet Shortcuts](https://learn.microsoft.com/en-us/windows/win32/lwef/internet-shortcuts)

A player also owns its opening reference while its renderer starts, while
file discovery runs, and while the engine is loading. A second separate
open can focus that player before a playing row exists. Cancellation,
replacement and failed preparation retire the opening reference. Once
playback is observed, the current playlist entry supplies the identity.

Network-first startup groups and immediate browser opens use the same stream
attempt. A group keeps the prepared file order and submits the leading load and
playlist tail through one native command plan. Discovery and the first load
share a request generation so a replacement can invalidate them together.
Browser enqueue only adds the item to the playlist. A retry keeps the original
external playback options or the grouped playlist tail. The shared window
displays the latest request. Starting a stream in another player leaves earlier
players running. Native completion is tied to the leading load command's reply,
which can precede commands that apply browser playback settings.

For HTTP authentication, the platform credential service stores an opted-in
account under the scheme, host and port. The worker applies a credentialed
address at mpv's load hook. The playlist, displayed title and watched transport
properties use the public address. [Pinned mpv command contract](https://github.com/mpv-player/mpv/blob/36abaa32d00a7229ee206aae12dc0e97e7962dca/DOCS/man/input.rst)

The playback snapshot carries native cache fill, forward-buffered bytes and
input rate. The stream feedback card uses the active playlist entry's identity
and the observed loading, cache pause or seek state. It reads the two display
preferences directly from the player so they apply during an ongoing wait.
Changing a display preference leaves the native cache settings in place.
Cache fill is shown only while the engine is waiting for its cache. The card
uses the player's OSD material and stops animating when hidden or when
animations are disabled.

The Help menu's debug report takes one snapshot of each live player in creation
order. Each session registers its playback store and retires the registration
when it closes. The application writes the snapshot on a background thread.
The initiating window shows the result. The report strips user information
from standalone URLs in the title, playlist and external-track fields.

The Inspector uses the player focus events already dispatched by each window's
platform adapter. Its shared window follows the newest live player and uses
cached playback and track observations plus read-only libmpv requests. Only a
visible Inspector starts a sample, with one request in flight. Changing the
player, media generation or active tab invalidates the request before it can
update the view. When the watch names and order stay the same, the sampler
updates values in place so a different readout can refresh during text
selection. The profile's watch list uses the preference store's locked
read and update path. The watch table gives remaining Status-page height to
its rows. It keeps the requested Name width while a narrow window reserves
room for values. A profile layout file stores the width and last normal
window frame on close or application quit. Playback History and Inspector
share the column resize control and monitor-aware frame restoration. Wayland
restores size and leaves placement to the compositor.

## Helper layers

| Layer | Where | Use it to |
|---|---|---|
| Model helpers | `riina_ui::{strings, string_model, rows, row_model}` | read or build Slint models without hand-written loops |
| Global accessors | per-window extension traits such as `app.controls()` | fetch a Slint global once per function |
| Callback binding | `crate::ui_binding::bind!` | register a callback that holds a weak window and does nothing once it has closed |
| Preference fields | `preference_fields!` in `preferences/section_fields.rs` | copy a list of same-named fields between the profile, Settings and the player |
| Indexed enums | `riina_core::indexed_enum!` | declare an enum's UI order once, with both index conversions |
| Typed errors | one error enum per subsystem, for example `MediaOpenError`, `SectionError`, `PlatformError`, `WindowError` | return a typed error whose `Display` is the user-visible text |
| Reporter | `crate::diagnostics::{report, notice}` | show and log a message in the owning window |
| Capabilities | `crate::platform::capabilities()` | branch on a platform fact without `cfg!` |

## Platform boundary

Each platform service is a module under `crates/app/src/platform/`. Window
placement, appearance, recent documents, shell opening, file paths, fatal
errors, child processes and playlist drag export follow this layout. The
module keeps the portable logic. It selects one `native` file per operating
system with `cfg_attr(target_os = …, path = …)`, so function bodies carry no
conditional compilation and a missing implementation fails to compile on that
target. A service an OS does not provide is an explicit, documented no-op in
that OS's file. `platform/mod.rs` only declares modules and re-exports them.

Shared code asks `platform::capabilities()` for platform facts such as the
primary shortcut modifier, the file manager name or native video presentation.
It does not use `cfg!(target_os = …)` outside `platform/`. The Slint markup
reads the exported `Platform` global, which each window sets once from the
same capabilities. [Add a platform service](recipes/add-a-platform-service.md)
describes both.

The Windows native presentation owns the video target used by the D3D11 route.
The platform startup adapter selects the presentation, configures the shared
backend and owns application menu integration. The shared GL renderer uses
the current Slint context. Video textures and the
blur pass use the same framebuffer binding operations. Window focus, dialog
modality, clipboard access, window document identity, file associations, and OS
media integration belong to platform services. `SessionExtras` keeps each
platform's input and auxiliary presentation alive through decoder shutdown.

When libmpv sends its shutdown event, the worker stops accepting playback
requests and releases pending replies before notifying the UI. The UI uses
the application Quit handler so peer players and auxiliary windows close
with the initiating player. The worker keeps its handle until the last owner
releases it. A shared OpenGL surface frees its render context before that
release.

New Window and separate media opens use the player manager in the running
application. An attached player routes prepared media, duplicate identification
and any resume position to that manager. Beginning close retires the window's
ability to forward requests, including those queued during media discovery.
Windows computes monitor placement from the owning window in the manager.

The application's Stop closes the playback frame after the native reply,
idle notification and empty playlist arrive. A Stop sent directly to mpv
closes the frame once the worker confirms that the loaded file's generation
is still idle. The engine retains the queue if the command requested it.
Natural EOF follows the same close path once mpv goes idle. The worker clears
the exhausted playlist only for that file generation.
The manager rechecks the request before closing so a new selection can take
over. When mpv keeps the final frame active, the playback window stays open.
An open dialog defers the close. Dismissing it rechecks the latest native
playback state even when the engine has stopped sending updates.
An unreadable file follows this close path only when the native core is idle
before completing the open. A playable successor owns the next generation.
Open URL cancellation identifies the pending stream by its attempt, even before
mpv assigns a file generation. The manager releases that player once the engine
confirms it is idle. The Open URL window keeps the draft and can retry with a
new player. It also keeps a matching failed stream available for retry. Other
failures use a separate alert. The alert and Open URL window keep the application
alive until dismissal or retry.
An unused player or a retained stopped player with an empty queue can handle
an ordinary open. The manager reserves it before revealing its frame.
A retained player stays out of window switching and History destinations.

macOS can retain a stopped player while the idle app menu is active. Windows
and Linux retain stopped players alongside other playback windows. They
release those sessions when the last player closes and apply the existing
Welcome or quit policy. Fullscreen, Music Mode, Picture in Picture and
sessions with startup-specific engine options use their normal teardown.
Plugin-managed windows keep their own lifetime.
The File picker resolves its destination from the current window preference.
Separate selections prepare independently of the caller's media request and
pass through the manager's duplicate check before reserving an idle session.
When opened from Welcome, the chooser uses that window as its native parent.
Welcome stays visible through the picker and discovery. While the picker is
pending its close handler keeps the parent alive. A successful selection
reveals playback through the existing window policy.

macOS registers the Open Documents, Reopen, Quit and URL Apple events alongside
Winit's application delegate. Finder groups short bursts of documents before
opening them. Explicit playback requests bypass the deferred default launch
action. The startup registration also owns the AppKit Services provider. Its
plain-text media selection enters the shared document route with the active
player as its destination. Finder and File menu selections keep their normal
window policy. AppKit loads the bundled Dock menu on demand. Its weak targets
use the same Open and Open URL actions as the application menu, and shutdown
withdraws the custom actions. AppKit automatic tabbing is off because each
player owns its own window and playback session.
The application menu observer keeps profile-defined shortcuts when AppKit adds
or rebuilds native menu items. Menu captions can follow the interface language
while shortcuts keep their profile-defined characters and modifier combinations.
The shared manager prepares windowless Finder selections off the UI
thread using the saved grouping and window preferences. An AppKit Open panel
can choose files and folders in one selection, as a sheet for Welcome or an
existing player or as an application panel while idle. Playback History shares its
archive and window with the idle application menu. About, Log Viewer, History,
Open URL, Software Update, Release Highlights and the audio and video filter
editors can outlive the last player. The platform startup registration owns
the idle AppKit menu and event loop. The shared player manager restores that
menu while the application has no visible player.

An accepted Finder event holds the application open through grouping and file
preparation. The Open panel holds it until the selection is handed off or the
picker is dismissed. Closing the last visible player defers the automatic quit
decision until these requests and any remaining tools have finished. A new
player replaces the deferred close. Closing an idle tool or a hidden plugin
player leaves the native application available.

Windows and Linux keep the event loop running while resolving the last close.
When automatic quit is disabled, closing the last playback window returns to
Welcome in the same process. Closing Welcome explicitly ends the session once
the remaining tools close. The pending decision retains the closing window's
role while History or a filter editor is open. A new player clears that decision.
The idle Playback, Video, Audio and Subtitles sections read the generated
player menu catalog without showing a player or starting a decoder. Their
profile shortcuts, static choices and saved filter names use the same models
as playback, including translated menu labels. The hidden catalog supplies
stable keys for menu families and the commands available while idle. The
AppKit dispatcher uses those keys to open the screenshot folder or the two
filter editors. A similarly named saved preset retains its own menu entry.

The application, File, Edit, Plugin, Window and Help labels come from a shared
Slint catalog. AppKit uses a snapshot of those labels to build the idle menus and
identify the generated player menus. The idle owner retains its submenu handles
and identifies the mutable File items by tag. The native Plugin observers use
the localized caption to resolve the current platform menu.

The Windows owner formats its informational rows through the same localized
messages as the shared menu. It refreshes volume, speed and delays in place
as each native submenu opens, preserving the menu and video client's bounds.

The Linux player's title strip uses the shared in-client popup presenter.
At regular widths a title opens its menu directly, and moving the
pointer to another title switches menus. When the localized titles would
overflow, a Menu button opens the full list of families. Both layouts scroll
long lists, support Home and End, and add a Back row when a submenu overlaps
its parent. The generated bar owns shortcuts, and resizing dismisses the popup.

The application owns one audio and one video filter editor for the profile.
Both read saved presets before playback and follow the last active player when
a playback session is available. Changes to the active filter chain are checked
against the displayed player, media generation and filter list before positional
edits are sent. Preset edits merge into the latest profile under its write lock,
and every registered player's menu and keyboard shortcuts use the shared saved
list. Windows and Linux defer the last-player shutdown decision while a filter
editor is visible.
[AppKit application event handling](https://developer.apple.com/documentation/appkit/nsapplication)
[AppKit recent documents](https://developer.apple.com/documentation/appkit/nsdocumentcontroller)
[AppKit Window menu](https://developer.apple.com/documentation/appkit/nsapplication/windowsmenu)
[AppKit Help menu](https://developer.apple.com/documentation/appkit/nsapplication/helpmenu)

The player keeps pending fullscreen intent separate from the observed
presentation. Windows confirms through its native owner. macOS uses AppKit
window notifications, Wayland uses compositor configure state, and X11 uses
the window manager's EWMH state. The platform fullscreen adapter owns these
observations and uses the player's existing Winit event filter. The shared
controller applies playback preferences and exits Picture in Picture on
confirmed transitions. Music Mode waits for the fullscreen exit before
resizing the window. Its resize adapter uses drag completion on Windows and
macOS, and settles after the configure stream goes quiet on Linux.

After media loads, libmpv's `fullscreen` flag can request the same transition.
The controller publishes desktop-originated changes after confirmation. The
worker reads the flag back after outstanding writes finish so an older value
cannot reverse a newer desktop transition.

macOS also offers legacy fullscreen as a default-off preference. Winit's
simple fullscreen keeps the same AppKit window in its current Space. The
adapter restores the original frame and window attributes and keeps video
below a camera housing when the display reports one. The preferred mode
applies on the next entry. The mode already entered determines how it exits.
An application-wide count preserves Dock and menu-bar settings while any
legacy fullscreen window remains. Closing a player releases its fullscreen
and blackout resources before renderer teardown.
[Winit simple fullscreen](https://docs.rs/winit/0.30.13/winit/platform/macos/trait.WindowExtMacOS.html#tymethod.set_simple_fullscreen)

A confirmed fullscreen change refreshes the paused frame and closes an active
crop or delogo editor before applying the window's playback preference. On
Wayland, the player can repeat the native fullscreen request when both axes
remain substantially smaller than the output. It waits for the undersized frame
to be presented before requesting the same output again. If the window remains
small, the adapter can leave and reenter native fullscreen once. Each leg has
a deadline. A player request to change modes cancels recovery. The temporary windowed
state does not trigger playback, Music Mode or plugin effects. The compositor
still owns the geometry.

The default-off General setting for blacking out other monitors attaches
display covers to the focused fullscreen player. The window that owns the
video determines the excluded display. Native focus and display topology are
sampled only while the policy is active. The covers release when the owner
loses focus, leaves fullscreen, closes, or disables the setting.

Windows uses non-activating layered HWNDs, macOS uses borderless AppKit
windows, and X11 uses override-redirect windows with empty input shapes.
Wayland requires layer shell and viewporter. The guest registry checks their
availability. A separate Wayland connection owns the output proxies and
blackout layers, so the toolkit's output callbacks retain their own proxy data.
The worker blocks on the compositor socket and the owner's wake socket.
[Win32 layered window input](https://learn.microsoft.com/windows/win32/winmsg/window-features#layered-windows)
[Wayland layer-shell protocol](https://github.com/swaywm/wlr-protocols/blob/master/unstable/wlr-layer-shell-unstable-v1.xml)

Fullscreen, Music Mode, and Picture-in-Picture confirmations enter the player's
plugin command queue in order. The window proxy publishes the owning native
window's first snapshot before `iina.window-loaded`. Later snapshots report the
outer frame, focus, minimization, and displays. Screen-change callbacks track the
active display's native identifier. During each mode callback and its Promise
jobs, the plugin sees the presentation state from that transition.

Frame and minimize requests reach the same owner after the presenter timer returns.
Native Windows resizes its framed owner and realigns the controls and video. AppKit
uses the `NSWindow` frame directly. X11 adapts the bottom-left logical coordinates
to the desktop coordinates. Wayland can request a size and leaves placement with
the compositor. An acknowledged frame request bypasses interactive aspect locking.
Sidebar requests use the same pane placement and tab selection as player controls.

The Windows framed player owns native file pickers. Both player surfaces are
blocked until the picker result reaches its caller, then the controls regain
input through local Win32 activation. Picture-in-Picture observes minimize and
restore changes on that same framed owner. Closing the preview restores the
placement it took over when entering and preserves moves made while the main
window remained open.

On Linux, the Picture-in-Picture preview uses the player's existing libmpv
render context. A fenced pixel buffer transfers bounded SDR frames into the
preview's independent Slint window. The player can draw into this buffer on
its own GL context when the main surface stops drawing. The X11 adapter owns
window visibility and minimize transitions. The Wayland compositor owns
placement and keeps control of the main surface's visibility.

Test playback can use null native output or a recording engine to exercise UI
callbacks without a native window. Windows software-rendered pixel
baselines cover the Slint surfaces. The platform service recipe shows how to
add a native query without coupling its caller to the target.
[Add a platform service](recipes/add-a-platform-service.md)

See [port development](port-development.md) and [verification](verification.md)
for runtime coverage on each target.
