# Current status

Updated 2026-12-02. Source version and Windows package **0.5.1**.
Reference **IINA v1.5.0** at `fbcff4df7183b335880396af0655f6bb89d46442`.

Riina is a functioning media player. Full feature, behavior and visual parity
remain active goals; the [requirement inventory](parity.csv) is incomplete.

## Current Windows release

Riina 0.5.1 was published on November 27, 2026, from `3113ad0a140a`. It includes
a Windows 11 x64 installer and portable ZIP. The release checks covered the
extracted package and tagged source, native playback, installation, reinstall,
profile preservation, and uninstall. The build reused the verified engine
with the Matroska field-order fix. [Release downloads](https://github.com/deminden/riina/releases/tag/v0.5.1)
[Exact-package verification](verification.md#051-windows-release-2026-11-27)

## Platforms

| Platform | State |
|---|---|
| Windows 11 x64 | Supported application target; native D3D11 video is the default |
| macOS | Apple Silicon app and launcher cross-linked with a macOS 13 minimum. Native bundle, visible playback and lifecycle acceptance remain open |
| Linux | Application port in development; isolated X11 workflows and an end-to-end Wayland run have desktop evidence |
| Other Windows versions and ARM64 | Not verified |

[Apple Silicon build verification](verification.md#apple-silicon-cross-linked-application-and-launcher-2026-12-02)

Wayland checks verified visible playback, fullscreen restoration, file
selection through a controlled portal with both window-opening preferences,
and normal shutdown. [Wayland desktop verification](verification.md#wayland-smoke-check-and-file-open-preferences-2026-12-02)

The floating controller follows the Linux higher-contrast setting at startup,
on live changes and through a settings portal restart. The Video Quick
Settings sidebar follows live changes in both themes.
[Wayland contrast verification](verification.md#wayland-contrast-in-light-and-dark-2026-12-02)

The Linux player's System appearance follows the desktop portal when it
reports a light or dark preference. X11 and Wayland playback checks covered startup,
live changes, the fallback when the portal has no preference, and a portal
restart. [Linux appearance verification](verification.md#linux-system-appearance-2026-12-02)

`--shared-gl` selects the shared OpenGL path. Its SDR output and Windows HDR
composition limitations are documented in the [rendering decisions](README.md#architecture-and-ports).

## Implemented workflows

Implementation does not imply every state or platform is verified.

- **Playback:** files, folders and URLs; play/pause, seeking, volume/mute, speed,
  frame stepping, loops, chapters, playlist editing, history and resume.
  Manually opened files and playlist entries hold playback until mpv
  initializes the new output. An explicit play or pause on a browser link
  overrides Pause When Open for that load.
  Pause When Open also applies when the playlist automatically advances.
  Shuffle reflects confirmed playlist changes. Adding, removing or moving
  entries clears its selection while leaving the edited order in place.
  Rapid repeat clicks and menu actions advance from the engine's current
  mode. Finite counts and forced playlist repeat affect the next action
  just as they affect the displayed mode.
  Previous Media at the first entry seeks exactly to the beginning. At the
  last entry, Next Media follows mpv's repeat rules and stays quiet when
  there is no next item. The first-entry seek preserves pause. Other steps
  pause before attempting to change files. While Crop or Delogo is active,
  relative navigation leaves the current clip in place.
  Command-line shuffle applies to the initial queue. Opening a saved playlist
  with that option shuffles its expanded entries before the first one plays.
  Turning Shuffle off restores their file order, and repeat keeps the order
  already in the queue.
- **Jump To:** the Playback menu opens an editable time from the latest
  engine observation at millisecond precision. The prompt selects the
  initial value, supports keyboard and accessibility actions, and keeps
  playback paused when seeking from a paused frame. A draft from an earlier
  file cannot seek its replacement. The menu shortcut uses Command+J on
  macOS and Ctrl+J on Windows and Linux.
- **Pause on sleep:** General Settings can pause active playback when macOS,
  Windows or a Linux logind session prepares to suspend. The preference is
  enabled by default and each player reads the current selection. A system
  wake notification leaves the player's pause state alone.
- **Pause when inactive:** General Settings can pause playback when a player
  loses focus to another player or app. Returning to that player resumes
  playback if the setting paused the same open request. The setting is off
  by default. Moving focus to Settings or between the Windows video frame and
  its controls preserves playback.
- **Desktop drops** open media in the receiving player or insert it at the
  captured playlist position. Welcome and the File menu follow the
  window-opening preferences. On Linux, X11 and Wayland accept media URLs,
  URI lists and supported local paths. A dropped stream address supports
  Unicode hostnames and filenames and preserves existing query escapes.
  The macOS drop adapter reads mixed file and stream items in pasteboard order.
  A mixed media and subtitle drop opens the playable items and lets normal
  subtitle discovery run. A subtitle-only drop adds or reloads tracks on the
  video or audio file that was active when the drop was accepted.
  On X11 and Wayland, dragging selected playlist rows to another player's playlist
  copies them at the receiving position. Dragging back into the source moves
  the original rows. [X11 playlist transfer checks](verification.md#x11-playlist-transfer-2026-12-02)
  [Wayland playlist transfer checks](verification.md#wayland-playlist-transfer-2026-12-02)
  The macOS adapter uses AppKit to send selected file and stream references.
  Cross-window dragging and cancellation still need native Windows and macOS
  desktop checks.
- **macOS Open URL service:** the bundled app advertises **Riina: Open URL**
  in the system Services menu. A selected media address opens in the active
  player or creates one at launch. Finder and File menu routing still follow
  the saved opening preference. Native Services delivery needs a macOS check.
- **macOS Dock menu:** the app bundle provides the native **Open…** and
  **Open URL…** actions, sharing the application menu's dialog routing. The
  app disables AppKit automatic window tabbing. Native Dock interaction and
  shutdown checks remain open.
- **macOS menu shortcuts:** native menu items keep the active key profile's
  bindings through AppKit menu creation and updates. Playback, Audio and
  Subtitles provide native alternates for the seek, frame, speed, volume and
  delay commands in both the active-player and idle menus. Physical Option-key
  behavior, alternate keyboard layouts and right-to-left menu interaction
  still need native verification.
- **macOS Touch Bar:** the player defines customizable native playback controls,
  time displays, and a scrubber with cached thumbnails. The second clock has
  its own saved mode. AppKit supplies the customization menu on supported Macs.
  Physical Touch Bar interaction and appearance still need a native macOS session.
- **macOS Now Playing artwork:** cover art and Quick Look take precedence over
  the current video's completed timeline thumbnails. The fallback uses the
  frame just before the midpoint, capped at 60 seconds. One application-wide
  Now Playing session follows the most recently focused player.
- **Controller arrows:** Interface Settings selects playback speed, playlist
  navigation, or a 10-second seek. The main controller and Touch Bar use the
  selected action. The Music Mode arrows navigate the playlist.
  Play/Pause restores an arrow-selected speed to 1×. Speed edits made directly
  in Quick Settings remain active through Play/Pause.
- **Playback-speed scrolling:** when a scroll axis is assigned to Playback
  Speed, each step starts from the preceding native rate. The gesture rounds
  each step to three decimal places and limits it to 0.05–4×, including when
  a custom speed outside that range was active.
- **Control settings:** A successful save updates the other open players using
  that profile. The edit carries only the changed pointer or scroll fields.
  The seek type and the three sensitivity settings stay in the same card.
- **Touchpad seeking:** a seek gesture over the video or timeline temporarily
  pauses seekable media that was playing. A zero-motion start can wait for
  the first movement to determine the axis. Ending, cancelling, or moving
  out of the player releases the gesture's pause. When Pause When Inactive
  applies, focus loss defers that release until focus returns. Late input
  from the old gesture stays scoped to its original media.
  The visible title row and the space around the main controller sliders
  absorb wheel input. The sliders retain their own seek and volume actions.
- **Audio startup and live settings:** a new player uses the configured initial
  volume when enabled and the saved volume otherwise. An explicit launch
  volume takes precedence, within the active 100% or 200% limit. A deliberate
  volume change is available to new players while the current one remains
  open. Decoder threads, preferred languages, compressed pass-through codecs,
  gapless mode and ReplayGain edits reach open players using the same profile.
  Each save sends the affected setting groups. The engine applies each option
  when it next uses that setting.
- **Audio devices:** selecting a preferred device in Settings updates open
  players using that profile and a compatible driver. The picker filters
  endpoints by the selected driver. An unavailable preferred device stays
  visible as missing in Settings while playback uses Automatic. A disappearing
  device can fall back to Automatic without rewriting the profile. On macOS,
  changing the output driver in Settings updates open players. Core Audio
  and AVFoundation keep the current endpoint when libmpv lists its counterpart.
  Application Settings can discover devices before opening playback through a
  background libmpv client.
- **Preferred languages:** Audio and Subtitle Settings suggest language codes
  from English names and alternate names. The list omits codes already saved
  in the current field. Arrow keys and Return or a mouse click add a code in
  preference order. Direct code entry and comma-separated paste still work.
- **Quick Settings language:** Russian and Arabic cover the tabs, control
  captions, and accessible descriptions in Layout, Video, Audio, and Subtitles.
  Track titles, user-named equalizer profiles, and the preset values sent to
  playback retain their original text.
  Numeric fields take priority over plain profile shortcuts while focused.
  Modified commands such as window resizing still reach the player.
  Submitting speed or delay text formats the field immediately, including when
  the value is equivalent to the last playback observation. The primary and
  secondary subtitle lanes retain their own values.
  [Timing field checks](verification.md#quick-settings-timing-field-formatting-2026-12-01)
- **Quick Settings track navigation:** the list and its outer sidebar both
  scroll as needed to reveal the focused row. The same control serves Audio,
  Video and both subtitle lists. Windows verified End and Home in a 285 × 120
  client at 300% DPI. When an in-window menu reduces the available height,
  the sidebar can reduce its vertical padding to leave room for a full row.
  [Short sidebar checks](verification.md#quick-settings-track-rows-in-a-short-sidebar-2026-12-02)
- **Localized track captions** use the same bundled strings in Quick Settings,
  native track menus, the controller subtitle menu, track-change messages,
  the Inspector's track list, and plugin track descriptions. The catalogs
  retain engine track IDs and keep the two subtitle selections independent.
- **Chapter metadata and timeline:** the active chapter follows the native
  playhead. Music Mode and desktop media controls for audio use the chapter's
  title and performer when available. The timeline shows the hovered chapter
  and time even when thumbnail images are disabled or unavailable.
  A floating controller keeps the caption by the timeline and moves the
  thumbnail below when it cannot fit above. Music Mode can show the image
  above its control strip. Short windows scale the image within the client.
  The main and Music Mode timelines can follow the saved seek type through
  the optional `timeline_follows_seek_type` profile field. The default and
  the Touch Bar use exact seeking.
- **Stream timeline:** the elapsed clock follows the decoder while the total
  duration is unavailable. Progress, chapter markers, and loop markers use a
  positive duration reported by the decoder. A known-duration stream can show
  progress even while seeking is unavailable.
- **Linux desktop media queue:** MPRIS shows the entries around the active
  track. Desktop controllers can read their metadata, select a track, add
  and remove entries, or open a file or stream in the same queue. Duplicate
  files retain distinct identities when the playlist changes order.
- **Screenshot previews and clipboard:** PNG, JPEG, WebP, JPEG XL and AVIF
  captures decode off the interface thread. The preview remains tied to the
  capture's media and file actions appear only when a file was saved. A
  clipboard-only capture shows the image without file actions and removes the
  temporary encoded image after decoding.
  The heading and actions use the selected language. Narrow players reduce
  spacing and fit the thumbnail above the action row or stack.
- **Music Mode catalog:** the compact player opens Playlist and Chapters in
  the same panel. The toolbar remembers the active tab, and both lists keep
  their scroll positions when switching between the main and compact player.
  Chapter rows show the time range and build controls for the visible rows.
  Navigation moves the selection. Activation seeks once, clears the selection
  and keeps keyboard focus on the same chapter.
  Screen readers can select playlist and chapter rows independently of playback
  and invoke Play directly in either the main sidebar or Music Mode.
  Resize the compact window to reveal or hide the panel. It stays open
  with at least 200 points of space below the controls and artwork, and
  keeps the dragged height at or above that threshold. Explicit panel and
  artwork choices save to the profile. Dragging changes the current player.
- **Music Mode controls:** the title and timeline remain visible when the
  player is idle, including with the catalog open. Hovering over artwork or
  controls reveals transport. Long metadata scrolls once per request. A pass
  continues behind transport, and returning focus to the player can start a
  fresh pass. Reduced motion keeps the text stationary.
  Keyboard focus reveals the focused group of
  actions. Volume expands from the same button with a slider and numeric
  readout. Scrolling the artwork shows that readout when the gesture changes
  volume. Touchpad volume feedback follows the gesture even when the first
  event has no movement. The compact timeline routes scrolling to seek.
  With artwork hidden, the control strip is 72 points tall. It keeps the
  expanded volume above the timeline and can show a thumbnail with the time
  and chapter on one line. Windows, X11 and Wayland checks covered playlist
  and artwork changes while paused. Windows and Wayland also exercised artwork
  changes during playback.
  [Compact Music Mode verification](verification.md#artwork-hidden-music-mode-2026-12-02)
  Windows and X11 verified that artwork grows upward and the catalog grows
  downward within the available desktop. Both held the artwork's bottom edge
  during an aspect change. Wayland verified the sizes under compositor-owned
  placement. [Window placement checks](verification.md#music-mode-window-placement-2026-12-02)
  In a shorter client, artwork and controls have priority over the catalog.
  Windows verified that both the seek and Hide Playlist controls stay usable.
  X11 and Wayland verified that an expanded window fits a 500-point output
  while retaining its preferred catalog height.
  [Constrained catalog checks](verification.md#music-mode-catalog-in-a-constrained-client-2026-12-02)
  On Wayland, an expanded window also refits when moved to a shorter output
  and restores its preferred height when moved back. Checks cover matching
  scales and moves between 1× and 1.5× or 2× displays.
  [Two-output check](verification.md#music-mode-movement-between-outputs-2026-12-02)
  On X11, the expanded window also fits the active workspace's reserved
  work area. An origin change with the same available height moves the window.
  [X11 work-area checks](verification.md#x11-music-mode-work-areas-2026-12-02)
  Switching between Music Mode and the main player ends the current
  scroll gesture. A seek releases its temporary pause for the same item
  and late gesture events leave the new surface alone.
  Linux exposes the player menu through a compact button and F10.
  A media session can render subtitles on an audio-only canvas without
  adding a video track. The canvas stays with the player when artwork rolls up.
- **Automatic Music Mode:** the player gives each pending switch one
  deadline. Local audio in a saved playlist can enter Music Mode through a
  file URL. Changing the automatic-switch setting clears the manual override.
  When video returns, the player applies the saved resize policy after
  restoring the main frame, even if the decoder reported the size while
  the compact frame was still active.
- **File opens:** the primary File commands follow the new-window preference,
  and their modifier shortcuts invert it. Active menus show the actual destination.
  Windows and Linux expose Open Folder in the File menu and Welcome.
  The native chooser accepts multiple folders and uses the same window,
  grouping and media discovery rules as Open File.
  Grouped local media compares encoded parent folder URLs and sorts filenames
  naturally within each folder. Playback keeps the selected path spelling.
  The native Windows picker has verified grouped and separate opens and reuse
  of an existing player when duplicate players are disabled. Queued group
  feedback follows the first loaded file and reports accepted entries.
  A replacement request or a closing player cancels its folder scan.
  Explicit file URLs are decoded before folder discovery. A command-line
  group can mix them with native paths, including a folder URL or a URL
  for a saved playlist. With multiple startup inputs, missing file URLs
  and missing native paths are filtered before assigning presentation
  modes to the last player.
  Windows executables opt into long-path support when Windows enables it.
  Folder opens and playlist additions discover linked media under its displayed
  filename. Automatic sibling discovery keeps distinct linked titles in order.
  New windows open through the current application. A closing window stops
  forwarding delayed new-window requests.
  File selection, startup, drops, Open Recent and playlist additions resolve
  internet shortcuts to their stream URLs. UTF-8 and UTF-16 shortcut files
  preserve existing query escapes. Two shortcuts for the same address share
  the player's duplicate detection. An unresolvable file URL or internet
  shortcut leaves the usable references in the selection. If every selected
  reference fails to resolve, preparation returns the first resolution error.
  A File or desktop selection with no playable media shows **Nothing to open.**
  An empty desktop selection preserves Welcome or the current media. A
  windowless launch stays open until its alert is dismissed.
  Welcome owns its file picker and stays visible on cancellation or an
  unplayable selection. A playable selection can reuse the initial player.
  Folder discovery and playlist opens requested by a player belong to that
  player. In a native Wayland check, closing it during discovery
  left its peer open and stopped the worker before a new player opened.
  [Player ownership verification](verification.md#media-preparation-and-player-ownership-2026-12-02)
  Stop closes the playback frame after mpv becomes idle. On Windows, a subsequent open
  reused the exact stopped frame while another player stayed open.
  Stop sent directly to mpv also closes the playback frame after idle.
  Windows and Wayland checks cover Stop from fullscreen, Music Mode
  and Picture in Picture. The application returns to Welcome or quits
  according to the saved last-window setting.
  Direct playlist navigation keeps the same window as the next clip loads.
  Quit sent directly to mpv shuts down Riina and releases its other players.
  A live mpv window-scale change resizes the windowed video player within its
  sizing limits. Confirmed client resizes update the engine with the current
  scale. Fullscreen and Music Mode retain their own geometry.
  When automatic advance is on and Keep Window Open is off, the last file
  closes the player after mpv reaches idle. With automatic advance off, mpv
  holds the current file at its final frame.
  An unreadable file closes its player once the failed open leaves mpv idle.
  A separate alert reports local failures. Open URL keeps the address available
  for retry, and a playlist can still advance to a playable entry.
- **Playlist editing:** the sidebar and Music Mode share the playlist
  controls. Add opens the file and URL choices, with a separate folder choice
  on Windows and Linux. Sort opens the four filename and path orders.
  Both sort fields compare canonically equivalent Unicode spellings together
  while retaining each row's recorded path and position among equal keys.
  The row menu shows the selected filename or item count and groups the
  available commands under headings. Sort and row menus localize built-in
  labels in English, Russian and Arabic. The same languages cover playlist
  totals, selected durations and the accessible names of the footer controls.
  Hover help shows full playlist titles and artist names in the sidebar and
  Music Mode, and full chapter titles in the Chapters pane. Long playlist
  titles and Quick Settings track names elide in the middle when space runs
  out. Playlist and track rows retain their full accessible names. Toolbar and
  playlist footer actions, Music Mode window and display controls, and the
  Video Quick Settings speed reset show their localized accessibility labels
  on hover.
  The sidebar's Add Subtitle command uses the platform's player-owned file
  picker. It starts in the selected video's folder and accepts multiple
  subtitle files. Assignments apply when that video next loads. See the
  [Windows and X11 picker checks](verification.md#playlist-subtitle-picker-2026-11-30).
  Both playlist surfaces report which rows are selected. Remove acts on that
  selection even when the last clicked row was deselected. Reordering keeps
  keyboard focus on the same surviving item in the sidebar and Music Mode.
  Shift selection follows its anchor's playlist entry through a reorder. If
  that entry disappears, the next range uses the nearest surviving selected
  row, or the new selection if all previous rows disappeared.
  When an edit follows a reorder, the worker resolves its row IDs against the
  confirmed native order so it acts on the intended items.
  Planning a selection move scans the playlist once. Sorting indexes the
  unplaced rows so it can plan the moves efficiently for long playlists.
  Large playlist opens and edits send bounded groups of native commands.
  A following edit uses the resulting playlist order after the last reply.
  Playback updates reuse the playlist's current and playing row indexes.
  The queue cursor and the file that is playing retain separate identities
  while the decoder switches between entries. The sidebar and Music Mode
  mark the playing file, and the Playback menu checks the queue cursor.
  [Playlist transition checks](verification.md#playlist-indicators-during-file-transitions-2026-12-02)
  Large native queue replies can confirm the order for playback and edits
  while plugin replies retain their size limit.
  The sidebar and Music Mode build controls for the visible portion of a long
  playlist. Keyboard navigation can reach any entry, and dragging retains the
  source row while edge scrolling moves it out of view.
  Insertions and removals publish a complete row snapshot when the surviving
  entries keep their relative order. Focus and pointer capture stay with their
  surviving rows. Removing the dragged row cancels its gesture.
  An open row menu keeps its actions when other entries move or arrive and
  its selected entries still match.
  Holding an activation key sends a single action. Shift+F10 opens the focused row's
  menu, and plain F10 opens the application menu where it has that shortcut.
  Streams with a known duration keep that duration in their playlist rows
  after playback advances. Playlist totals include those rows when every
  duration is available. One background probe reads duration, title and artist
  from supported local audio and video containers. It stops when its queue
  drains. By default, Music Mode uses the tags and the main sidebar shows
  filenames. General Settings can show metadata in both views.
  Transient add and clear feedback follows native command replies. Clearing
  retains the current item and retires pending additions and sibling discovery.
  Save Current Playlist writes local entries with absolute paths, even when
  Riina opened them relative to its working directory. The UTF-8 export keeps
  queue order, repeated items, and the original stream URLs.
  File and folder picks, paste, drops and URLs enter the playlist in submission
  order, even when folders take longer to enumerate. Sort, Shuffle, Play Next,
  row moves, removals, Next and Previous Media, and playing a selected row
  wait for earlier additions to finish preparing.
  Add URL keeps an invalid draft available for correction and exposes the
  validation message alongside the field. The prompt shares keyboard traversal
  and narrow-window layout with Jump to. Submitting a valid address appends it
  while the current item keeps its playback state.
  Clear cancels unsent additions while preserving earlier changes. A single-file
  open can discover siblings around the current item. Navigating the resulting
  playlist keeps rows the user removed
  out of the queue. The sidebar and Music Mode accept focused edit shortcuts.
  Paste expands folders and inserts before the first selected row. Windows
  publishes native file lists and Unicode text for local selections. Linux
  publishes URI lists and plain text for file, stream and mixed selections.
  A separate GTK app read both formats on X11 and Wayland. An X11 test
  clipboard manager retained the copied files after Riina exited. Edit menu
  commands follow the focused playlist row or text editor on the shared and
  Windows native menu paths.
  macOS playlist paste and desktop drops share the AppKit reader for ordered
  file and stream URL items. A filename list with fewer entries gives way to
  the fuller selection. Both workflows also accept the legacy single-URL
  pasteboard format.
  **Play in New Window** opens the selected entries in one separate player,
  even when the selection includes the file playing in the source window.
  Automatic sibling discovery skips the new queue. Activating the current
  playlist entry reloads it and follows Pause When Open.
- **Open URL:** one dialog serves the File menu, Welcome and the windowless
  macOS application menu. It previews the default HTTP scheme, offers HTTP
  authentication and can stop a pending load. Stop Loading closes the playback
  frame and keeps the address ready for retry. Closing the dialog also cancels
  the pending load and releases its player.
  Typed addresses accept international hostnames and filenames. Characters that
  require escaping are encoded while existing escapes and query tokens keep
  their original spelling.
  Direct browser links and groups that begin with a network URL share
  its loading and retry controls. Retrying the first stream preserves the
  remaining playlist.
- **Linux desktop opens:** Utilities can register Riina for the selected media
  types. The launcher forwards a file manager's selection to the running
  application. A cold launch uses the same grouping and window preferences.
- **Network connection settings:** The User agent and HTTP proxy fields use
  full-width rows. Saved user-agent and RTSP transport edits reach open
  players using the same profile. Clearing the user agent leaves its
  effective value in the current engine and restores the default in a new
  engine. The HTTP proxy is read at engine startup.
- **Online Videos settings:** The extractor switch shows the saved choice
  while the enabled Online Media plugin takes precedence in playback.
  The custom helper folder is read at startup. Invalid folder syntax is
  rejected before saving, and raw arguments apply to the running engine.
- **Network cache settings:** Buffer wait accepts fractional seconds.
  Prefetch seconds and cache size accept whole values within the reference
  and libmpv limits. The three fields have step buttons. Turning off network
  caching disables those fields and the switch for buffering before playback.
  Saved edits reach the other open players in the application using that profile.
  Each engine receives only the changed cache options.
- **Stream feedback:** the player shows when it is opening a stream, buffering
  or seeking. Network Settings controls the buffering and seeking indicators
  independently. The card shows cache fill during a native cache pause and
  shows the buffered size and input rate during buffering and seeking.
- **Custom application shortcuts:** input profiles can open files and URLs,
  save the playlist or a downloaded subtitle, flip and mirror the video, and
  send the current local file to Trash or permanently delete it. File removal
  runs off the interface thread and removes the confirmed file from the
  playlist by its captured identity. The player ignores repeated key events
  for both deletion commands.
- **Key mapping editor:** Settings focuses the recorder when the sheet opens
  and offers Play, Previous and Next as media keys. The command builder covers
  player actions, playback, playlist, seeking and property commands. Choosing
  an action fills the editable command field. Existing raw commands and notes
  remain intact when opening the editor. Tab navigation stays in the dialog.
- **Live key bindings:** selecting a set in Settings updates the open players
  that use that settings profile. Saving a mapping refreshes their shortcuts,
  menus and plugin input. Two editors on the same set cannot overwrite each
  other's changes. The editor shows the mappings written to a custom file;
  system media defaults still apply when the file leaves those keys unbound.
  The Playback and Audio menus use the active set's compatible seek, speed,
  and volume steps. They show the amount each action will apply. Playback
  readouts retain up to six fractional digits from the engine.
  [Profile menu checks](verification.md#profile-menu-steps-and-playback-readouts-2026-12-02)
- **Built-in key binding sets:** mpv, VLC, Movist and Movist v2 include their
  explicit keyboard and media mappings from IINA 1.5.0. Windows and Linux assign
  spare chords where the normal modifier conversion would shadow another action.
  Settings shows the active chords and can display the original configuration.
  Editable copies retain the keys used on the current platform. Window-scale
  cycles and multipliers resize the native video window.
- **Shortcut command flags:** native input commands retain their OSD, repeat
  and property-expansion prefixes. Screenshot shortcuts use the player's
  screenshot destinations and encoding, including explicit video, subtitle
  and window captures. With file output enabled, native repeated capture
  uses the configured directory and toggles off on the next press.
- **Screenshot format:** General Settings lists the six IINA formats,
  including AVIF, and keeps the format available for clipboard-only capture.
  Copy-only screenshots use a private temporary directory. Single captures
  are removed after decoding.
- **Embedded mpv console and statistics:** the player hands off keyboard input
  once mpv's console bindings are active. Enter submits commands and Escape
  returns the keyboard to playback. Statistics receives its active page keys
  while ordinary playback shortcuts remain available. These workflows require
  an engine with the built-in Lua scripts.
- **Linux plugin sidebars:** Wayland passes pointer modifiers and pointer exits
  into the package page. X11 and Wayland deliver wheel input to the browser,
  including nested scroll panes and page handlers that cancel scrolling.
  Plugin confirmations temporarily hide the browser on both desktops. Focused
  Wayland editors accept composed text and report the browser caret and
  password-field purpose to the input method. WebKitGTK 2.54.1 and later
  supplies surrounding text for contextual editing in ordinary and rich
  browser fields. Password fields keep surrounding text private.
- **Standalone plugin tools:** a plugin can load a page, exchange messages and
  update its document while its tool window is hidden. The native close
  action hides the tool, and reopening retains the current page.
- **Recent activity:** player windows share Open Recent with Welcome and
  plugins. Welcome lists recent documents whenever recording is enabled, and
  keeps the highlighted file when another player changes the order. A local
  path and its file URL share one entry. Open Recent and the Welcome resume
  item retain the location of files opened with relative paths. On macOS,
  the menus, Welcome and plugins read AppKit's recent-document list and respect
  its item limit. The application menu can open and clear the list before a
  player opens. An opt-in bookmark backup restores an empty system list at launch.
  Linux registers local files with the desktop and preserves registrations by
  other applications when clearing. Settings Utilities clears history, recent
  documents and the saved Welcome resume item together after confirmation.
- **Playback History:** the macOS application menu can open the shared history
  window and launch playback from it before any player window has opened.
  Visible local files are checked in the background. Unavailable files hide
  their progress. Returning focus to History refreshes their status in the
  same window. Return and double-click recheck the file at activation.
  Playback decodes saved local file URLs before handing the path to the player.
  Saved folders use the same media discovery as File Open.
  Playback actions recheck selected sources off the interface thread and choose a
  visible destination when the check finishes. Double-click uses the saved
  window and resume settings, and can open a new player for an already-open
  file. Play uses the current player and Play in New Window opens the selection
  as one playlist in a separate player. The context menu is reachable from the
  keyboard and from the entire outline. Right-clicking a media row adds it
  to the menu's targets. Right-clicking a group or empty space uses the current
  selection, with actions disabled when no rows qualify.
  The menu offers Play in New Window while a player is loading or has
  media. When all players are idle, Play can launch from History alone.
  Show in File Manager and Move to Trash accept available local files
  and folders. Moving an item to Trash keeps its History record.
  Remove, Clear and Move to Trash use the active English, Russian or Arabic
  catalog. The confirmation disables the covered History actions.
  History search matches filenames or decoded paths, with case and accent
  folding. Turkish and Azerbaijani system locales distinguish dotted and
  dotless I. For streams, Filename searches the last path component and Full
  Path searches the decoded path. The address, query parameters, and fragment
  remain intact for playback.
  The search field opens one menu for scope and recent searches. Clearing
  the current query and clearing the saved searches are separate actions.
  The outline renders the rows near the viewport, including in large archives.
  History can shrink to a 400 × 200 logical client. At narrow widths the
  grouping and Clear History buttons use icons with the same accessible names.
  Closing saves the compact window size and retains the chosen column widths
  for larger windows. [Compact History checks](verification.md#compact-playback-history-window-2026-12-01)
  Search and grouping changes bring a surviving selection into view or show
  the start of the new outline. Hovering a shortened group, title or filename
  reveals its full text. On Wayland, an accessibility action selects a filtered
  row, and Return opens it in the same player.
  Up and Down can focus group headings even when every group is closed.
  Right opens a group or enters its first item, and Left returns to the
  heading or closes it. Enter or Space on a heading toggles its disclosure.
  Shift ranges continue to select media in outline order.
  Progress shows the elapsed position with a bar for its share of the duration.
  Holding the Play or Remove shortcut activates the action once.
  History and Playlist display saved positions from mpv, including files with
  the optional filename comment. History keeps the original stream address
  and refreshes its displayed positions when opened. While open, History and
  Playlist refresh when mpv saves, deletes or consumes a resume file.
  Closing the player saves its position when Resume Last Position is enabled.
  Reopening a history row uses the position mpv finds when it loads the file.
  New History visits retain the saved-position key used at playback.
  A relative media path is anchored to its original working folder and uses
  the same saved position when Riina starts in a different folder.
  If a file URL would change the native path spelling, History keeps that
  spelling so mpv can find its saved position when the item reopens.
  With mpv's filename-only setting, playing a same-named
  file in a different folder updates the existing row to the newer location.
  History loads the standalone archive. A row without a saved-position key
  remains visible and gains a key the next time its media plays.
  Clearing saved progress in Utilities updates the open History window and
  preserves its entries.
  Date headings and played-at timestamps use the system locale and local
  time zone. Collapse and chronological ordering use local calendar days.
  The History window remembers its normal size and position where the desktop
  allows placement. Progress and Played At widths support drag, arrow keys
  and accessibility actions, and are saved per profile.
- In **Quick Settings Layout**, the selected Theme option is one Tab stop.
  Arrow keys, Home and End choose a theme. Tab navigation scrolls narrow
  Layout panes to reveal the focused switch or controller choice.
- In **Quick Settings Video**, each preset rail has one Tab stop and reveals
  the focused choice. Custom aspect entry supports cancellation. When the
  Aspect Ratio and Crop choices overflow, a vertical wheel gesture pans the
  rail anywhere in its scrolling area, including over Custom Aspect. The
  two rails show a return chevron at their far ends. The **Subtitles** page
  displays the engine's current font size and border
  width, including values outside the preset lists.
- **Video Settings:** The sidebar links to Decoding, available Live Text and
  Color and HDR. Decoder threads can be entered or stepped. Tone-mapping
  controls stay visible when the master switch is off, and the target peak and
  tuning parameter keep their stored overrides when disabled.
- **Force dedicated GPU:** Video Settings can prefer the highest-performance
  Windows adapter for native D3D11 video after restart. The setting is off by
  default. An explicit D3D11 adapter or software renderer choice takes priority.
- **Settings search:** the results list scrolls to the keyboard selection.
  Nested results show their immediate parent, and a matching parent appears
  before its children. The result list includes the OSD suppression and
  subtitle auto-load Advanced disclosure rows themselves.
  Search also finds controls by the help text displayed on their pages and
  by the current list of audio output devices. Individual passthrough codec
  switches and subtitle color, shadow, blur, spacing, letterbox and scaling
  settings have their own results and outlines.
  Search finds controls by the localized choices they offer, including mouse
  actions, window sizes, subtitle encodings and tone-mapping algorithms.
  A single click previews the control with the list open. Double-click or
  Return confirms the result. Clicking away, leaving the field or confirming
  keeps the query and closes the list. Down Arrow reopens the results, and
  Escape clears the field. Revealing a result on any of the eleven pages opens
  any required disclosure, scrolls the target into view and briefly outlines
  its control or group. Subtitle credential results follow the selected
  provider. An action button requires its own separate click.
- **Audio Settings:** Decoding and output use separate cards. The preferred
  device has a full-width selector. The S/PDIF summary explains receiver
  requirements, and codec searches open the disclosure without selecting a
  codec. The startup volume input and its override switch share a row.
  ReplayGain's clipping switch allows clipping when enabled. Preamp and
  clipping are disabled when ReplayGain is off. Preamp accepts −150 to
  150 dB and fallback accepts −200 to 60 dB. Gapless presents all three
  audio-device policies with explanations. The language editor has a
  separate full-width card.
- **Subtitle Settings:** Font, size, bold and italic fit on one row. Color,
  Border and Shadow each have one swatch. Align and Margin expose separate
  X/Y pairs, and the vertical position stepper uses the 0–150 range.
- **Quick Settings focus:** Screen readers can select categories and
  subtitle timing lanes as tabs. Audio, Video and both subtitle selectors keep the
  focused track by its engine ID when the list changes. Its former position
  supplies the nearest available row when a track disappears. Speed, delay,
  subtitle-scale and video equalizer resets return focus to their sliders.
  File and search actions can reveal their controls during a pane switch,
  and modified keys reach the player.
  Audio and subtitle delay, speed, subtitle scale and position, and individual
  video and audio equalizer sliders retain rapid steps while earlier playback
  updates arrive, including when the step direction reverses. Switching
  subtitle lanes ends any position drag. Speed, scale and video equalizer
  steps immediately after reset start at the reset value.
  Changing the audio equalizer curve preserves the order of other audio filters.
  Edits across different bands or following a preset selection share one
  working curve. Delayed engine updates leave newer gains in place.
- **Playback speed:** The custom field accepts the system's number format and
  retains up to six decimal places. The speed indicator and menus use the
  same regional formatting. The slider rounds up to the next hundredth
  between exact doublings from 0.25× to 16×.
- **Subtitle color controls** use the shared AppKit panel on macOS in both
  Quick Settings and Settings. The portable popup opens with keyboard
  focus on its first channel and keeps changes applied before dismissal.
  Numeric sidebar edits keep text entry and editing shortcuts in the field.
  F10 and unused Control or Command chords can reach the player while a
  draft is open.
- **Subtitle chooser menus:** the Subtitles panel's Load Subtitle split
  button lists nearby files, including unmatched files from configured
  search paths. The controller's optional subtitle button also lists loaded
  tracks and offers None for the primary subtitle. Nearby files remain
  available when automatic subtitle loading is disabled.
- **External track pickers:** the Audio and Subtitles menus and sidebars
  open beside the active local clip. Both accept video containers with
  embedded tracks. Audio also lists audio files, and Subtitles lists
  subtitle files. A picker result belongs to the clip that opened it.
- **External track errors:** a rejected manual audio, subtitle or video
  attachment shows a track-specific alert in the requesting player.
  A file change dismisses alerts for the previous clip. Automatic subtitle
  matching logs decoder rejections without interrupting the player.
- **Subtitle discovery settings:** the mode, priority keywords and search
  paths update open players using the same profile. Settings changes that
  only affect the application can save while the playback command queue is
  full. Unrelated edits leave native subtitle options alone.
- **Subtitle encoding:** changing the decoder encoding reloads external
  subtitles and restores the primary and secondary choices independently.
  Track cycling from a menu or a standalone profile binding waits for the
  restored lanes. An explicit choice takes precedence over queued cycles
  for that lane.
- **Online subtitle downloads:** built-in and plugin providers keep results
  tied to the requesting media. Canceling or replacing a search retires its
  pending replies. Shooter.cn attaches its content matches directly with the
  provider's subtitle format. OpenSubtitles and Assrt.net download a single
  match automatically and offer a choice when several matches are found.
  The menu starts a search immediately when Riina can derive the title or
  use the local file. A stream without a usable title opens a focused field.
  The shared results list supports keyboard selection, scrolls the focused
  row into view and exposes selection to assistive technology.
  Chooser controls, counts and normal status messages use the Arabic and
  Russian interface catalogs.
  Assrt.net downloads supported files in a result, including ZIP contents
  and complete VobSub pairs.
  Manual stream searches use the observed title for OpenSubtitles and the
  decoded filename for Assrt.net when available. Automatic built-in searches
  run on local media.
  Save Downloaded Subtitle exports the selected cached subtitle through an
  owned native dialog, with the provider's filename as its initial suggestion.
  A VobSub export saves the index and its packet file under the chosen basename.
  The current player confirms the completed save even when optional
  playback messages are disabled.
- **Playback feedback:** pause and resume show the current and total time.
  User filter edits show the added filter's name or confirm removal after
  the engine accepts the change. The confirmation belongs to the media
  that received the edit. Consecutive filter toggles use the engine's latest
  chain. The editor removes or replaces the selected row and asks for a new
  selection if the chain changed in the meantime.
- **Video filter compatibility** prompts for software decoding, Auto (Copy),
  or cancellation when adding a video filter with the decoder set to Auto. This
  applies to the filter editor, saved video filters, crop and logo removal,
  reflection, and dropped LUTs. The choice is saved for the profile and
  shared with its players in the same process. A pending edit follows the
  media and player that opened the warning. Audio filters and filter
  removal can proceed directly.
- **Subtitle font chooser:** the player applies the chosen font to its
  current playback session. Settings opens the same chooser with the saved
  default and shares a committed change with players using that profile.
  The chooser retains its filter and sample across openings.
- **Subtitle border styles:** Text Subtitles offers Outline and Shadow,
  Opaque Box, and Background Box. The default is Outline and Shadow.
  A saved change applies to open players using the same profile.
- **Subtitle encoding:** the Subtitles menu changes the active player.
  Settings shows the saved profile default and applies an explicit choice
  to the active player. Other settings edits preserve the temporary encoding.
  [Encoding checks](verification.md#subtitle-encoding-and-the-saved-default-2026-12-02)
- **Utilities:** Settings owns the confirmations for alerts, saved progress,
  history and thumbnails. Cache sizes refresh when the page opens or data is cleared.
  While a Utilities confirmation is open, the covered navigation, search
  and utility actions are disabled. The Default Application sheet returns
  focus to its opening action. Registration feedback is available in English,
  Russian and Arabic.
- **Settings help:** Interface, Video, Audio, Subtitles, Network, Key Bindings
  and Advanced provide browser help for their settings. The help controls
  can be activated by pointer, keyboard, and accessibility actions. The
  Interface header also stays visible while scrolling and opens in-app
  guidance about the player's Layout sidebar.
- **Russian and Arabic labels** are bundled for Welcome, Open URL, Playback
  History, Log Viewer, About, the audio and video filter windows, and the
  top-level player menu families. The application and idle macOS menus use
  the same captions where they share commands. The system language selects the
  catalog, with English as the fallback. Settings headings, controls, search
  results and confirmations use these catalogs across all eleven pages.
  Plugin permission descriptions use the same
  catalog as the installation and update reviews. Search accepts translated
  titles and English aliases. The player encoding menu localizes Auto detect
  and uses the reference labels for named encodings. Other player controls
  and some runtime messages still need translations.
- **Linux menus** scroll in short players with either the regular bar or the
  compact Menu button. Menu titles switch on hover while a menu is open.
  F10 opens the compact menu from a narrow window, fullscreen, or Music Mode.
  Keyboard navigation and a Back control keep overlapping submenus reachable.
  The wide bar pairs its captions with the active palette's background.
  [Wayland menu and History checks](verification.md#wayland-menu-caption-contrast-and-filtered-history-action-2026-12-02)
- **Controller clocks:** Interface Settings controls remaining time, play-speed
  scaling and center snapping. Click the right clock to switch between
  duration and remaining time, and right-click either clock for precision.
  Players using the same profile update together, including while paused.
- Advanced Settings puts the **mpv configuration directory** path, folder
  chooser and activation switch on the same row. A typed edit saves on Enter
  or focus loss, and Escape discards the draft. The path can be set before
  activation. The next playback engine reads the selected configuration when
  the switch is on.
- **Additional mpv options:** Advanced Settings keeps long option lists inside
  a scrolling editor. Drag a row by its handle, or use Alt+Up and Alt+Down
  with a row selected. Riina saves the resulting order and applies it when
  the next playback engine starts.
  Pasting a complete `key=value` pair into Key saves both cells together.
  Pasting into Value keeps `=` as text. Ordinary cell edits save on Enter
  or when editing focus moves, and Escape discards an uncommitted draft.
- **Log Viewer:** Window and Advanced Settings open the shared viewer for
  application and mpv logs. Filter by multiple subsystems, severity and message,
  copy selected rows or export the full or filtered view. The Save All control
  opens the complete export and its adjacent menu offers Save Filtered. Exports
  include matching records received up to confirmation of the destination.
  The footer summarizes the active filters and reports the saved path after
  export. Log Actions
  provides Refresh, Copy and Open Folder. Messages wrap to fit
  the available width. Resizing the Subsystem column leaves the rest of the
  table for the message. The viewer opens at the latest record, and new
  entries keep the end visible when it was already on screen. Follow Latest
  and keyboard navigation use the wrapped rows. The viewer remembers its
  normal window frame across launches.
  The macOS Window menu can open it before playback starts.
- **Window switching:** the Window menu lists and switches between players on
  Windows and X11, including minimized players. On Wayland it requests
  activation from the compositor. The macOS port registers Window and Help
  with AppKit for the system window list, standard commands and Help search.
- **Fullscreen engine commands:** startup and live libmpv fullscreen requests
  use the same controller as the Video menu and desktop. Confirmed desktop
  changes update libmpv, and older replies cannot reverse newer transitions.
  Successful client and key-binding writes to fullscreen and window scale
  are read back after pending writes settle, even if libmpv combines events.
  An explicit windowed launch overrides an advanced engine fullscreen option.
- **macOS legacy fullscreen:** General Settings can keep fullscreen playback
  in the current Space. The default uses standard macOS fullscreen. The legacy
  path restores the previous window frame and Dock and menu-bar presentation,
  and keeps playback below the camera housing on equipped displays. Native
  macOS verification remains open.
- **Fullscreen display blackout:** the optional General setting blackens other
  displays while the fullscreen player owns focus. The default is off. Two-display
  X11 and Wayland sessions verified video visibility, click-through and cleanup.
  Wayland requires layer shell and viewporter. Windows and macOS multi-display
  runtime verification remains open.
- **New Window:** the optional File menu shortcut opens an independent Welcome
  window. The command stays hidden with the default profile.
- **Float on top:** Interface Settings can raise the main player during
  playback and lower it when playback pauses. The title-bar pin and Video
  menu set the current window's level for the session. Main and compact
  playback keep their own pin states. The main player follows libmpv's `ontop`
  option at startup and during playback. Its controls update the same engine
  option for scripts and plugins.
- **Debug Info:** Help saves one report with playback snapshots from every
  open player in the application. The idle macOS Help menu can save a report
  before playback starts.
- **Inspector** opens from the Window menu and shows the focused player's
  general media details, tracks, file metadata and playback status. Watched
  mpv properties are saved in the profile and update while the window is visible.
  Russian and Arabic localize the field labels and unavailable states.
  Screen readers can read the field labels alongside the original values and paths.
  Available watch values support text selection and copy. Arrow keys, Home
  and End move the selected watch when the list has focus. Resizing the window
  reveals more watch rows. The Name column can be resized, and its requested
  width and the normal Inspector frame are saved for the next launch.
- **Audio and Video Filters:** each editor follows the last active player and
  retains saved presets when playback closes. The macOS Audio and Video menus
  can open the editors before playback. Preset changes are shared across
  player menus and shortcuts.
- **Release Highlights:** Help opens the current release notes. Released builds
  show the bundled guide on the first launch of each version with a player or
  Welcome window. The idle macOS Help menu can open the guide on demand.
- **Software Update:** the idle macOS application menu can check on demand,
  and the opt-in schedule starts with the application.
- **macOS Settings:** the app menu can open the saved profile without a
  player. Edits apply to subsequent playback, and a Welcome window with an
  initialized player can use its live Settings form. AppKit verification
  remains pending.
- **About:** player menus and the idle macOS menu share one window. About can
  check the installed libmpv and FFmpeg versions before the first player opens.
- **Command line:** `riina-cli` starts playback from files, URLs or standard
  input. It can return immediately or wait for the player it started.
  In a multi-input launch, missing paths and malformed stream addresses are
  skipped before grouping. If every input fails that check, Riina opens the
  first request so it can show the usual error. Music Mode and PiP target the
  last player created after filtering. Launching in PiP waits for the selected
  video's decoded size and takes precedence over opening in fullscreen.
  Explicit mpv options override the saved decoder and subtitle defaults for
  the launched player. A later launch uses the saved profile again.
  The effective mpv `geometry` option also overrides the saved initial window
  size and position. The player applies it during first media sizing. Wayland
  uses the requested size while the compositor places the window.
- **macOS launch routing:** the port accepts Finder document groups, uses an
  AppKit panel for mixed file and folder selection, and follows the launch
  setting when reopened from the Dock. The windowless menu provides Open File
  and Quit. These routes still need a native macOS session.
- **Video/audio/subtitles:** track selection and external tracks, geometry and
  crop controls, filters/equalizers, subtitle styling/timing, screenshots,
  thumbnails, Music Mode and Picture in Picture.
- **Interface:** floating/top/bottom controls, Quick Settings, configurable
  sidebars, native menus and shortcut hints, Welcome and Preferences windows.
  All eleven Preferences categories have implementation; completeness varies.
- **Extensions and services:** browser links and the Open in Riina web
  extension, plugin management, QuickJS host APIs and WebView surfaces,
  online-subtitle providers, online-media helpers, OCR and system-media
  adapters. Compatibility and platform coverage remain partial.
- **Plugin pointer events:** a video-surface drag follows its own button.
  macOS adds the matching AppKit window coordinates, click count and pressure.
  Losing focus or cancelling the pointer gesture clears the player's tracking
  state. Each button's release ends its gesture even when a control handles
  that release. Native macOS pointer and pressure testing remains open.
- **Plugin packages:** the macOS bundle registers `.iinaplgz` for Finder.
  Finder and Settings share the permission review and replacement flow.
  Supported packages enable after approval, and unsupported packages stay
  installed and disabled. Finder delivery still needs native verification.
- **Get Plugins:** Settings shows official and community plugins, marks
  packages already in the current profile, and opens repository details for
  the selected listing. Direct GitHub entry and catalog installation both use
  the package review. Listings outside GitHub open their own websites.
- **Plugin playback events:** listeners receive queued startup notifications,
  ordered native property values and the argument count for each event.
  Reload All replays the file-loaded and file-started signals during active
  playback. X11 and Wayland desktop checks covered startup, pause and shutdown.
- **Plugin files and native values:** plugins can move files and directory trees
  across volumes without overwriting a destination. Native mpv binary properties
  reach JavaScript as arrays of unsigned numbers within a bounded reply.
- **Plugin track selection:** the core audio, video and subtitle APIs use
  ID zero to disable a track. The primary and secondary subtitle selections
  remain independent. Once media loads, inactive lanes report zero and an
  absent current track reports null. Plugin track titles share the player's
  language and demux metadata formatting.
- **Plugin network and file selection:** XML-RPC preserves dates, byte views and
  struct member names. Faults and HTTP errors reach the caller with distinct
  rejection values. File reveal uses native item selection, and the player and
  Key Bindings pane hand the shell request to a background worker.
- **macOS plugin startup:** enabled global plugins can initialize without a
  player and request a tool window, prompt, picker or new player. The
  application Plugin menu shows global contributions and opens Plugins
  Settings or a global developer console between playback sessions.
  Application-owned tools participate in shutdown. Native macOS desktop
  verification remains pending.

Volume defaults to 0-100%; the optional boost setting allows 200%.

## Recent reliability work

- **Linux accessibility shutdown:** the application owns one reduced-motion
  watcher. Shutdown cancels its pending portal work and joins the watcher before
  reporting remaining tasks.
- **Linux media session shutdown:** the shared playback session cancels and joins
  the media-controls and sleep-monitoring workers when it closes. Closing all
  playback windows also removes the desktop media-controls entry while Welcome
  remains open.
- **Timeline dragging:** the main player and Music Mode pause playing media
  while the playhead is held, hide the hover preview, and restore the prior
  pause state on release. A–B marker drags leave playback running. Motion
  and release from a previous file cannot affect its replacement.
- **A–B markers:** a grabbed loop endpoint keeps following the pointer across
  the other endpoint and the playhead. At a shared position, the playhead
  takes priority, followed by B and then A. Each endpoint has its own help
  label and accessible value.
- **Crop and Delogo:** the editor uses the full player area while controls
  are hidden. Wheel input stays with the editor, and entering during a
  touchpad seek transfers its temporary pause to the editor. Return applies
  a ready selection and Escape cancels the edit.
- **Windows last-window close:** the native player follows the automatic quit
  preference. When automatic quit is disabled, closing the last playback window
  returns to Welcome in the same process once remaining tools close. Closing
  Welcome explicitly ends the session after the remaining tools close.
- **Welcome window placement:** the profile remembers the window's normal
  position. Welcome restores it when the saved title bar is still reachable.
  Wayland leaves placement to the compositor.
- **Settings window placement:** Settings restores its last normal size and
  reachable position from the profile. Wayland restores the size and leaves
  placement to the compositor.
- **Startup player display:** the profile remembers the screen of the last
  closed normal player. Fresh playback can use that display when it is
  still connected and applies the current startup sizing there.
  Windows native launches with an owner use that owner's display.
- **Natural player sizing:** the main player waits for decoded video and its
  post-filter display dimensions before applying its startup size. Initial
  filters affect the opening size. Renderer viewport dimensions and
  subtitle-only canvases cannot set it.
  An unassigned display leaves video sizing and point dimensions available.
  Wayland leaves placement to the compositor.
- **Playlist window sizing:** automatic advances follow the Interface window
  settings. Always applies the configured video size. Fit Screen centers it on
  the display. Manual-only and Never adapt the frame to the next aspect while
  keeping its area when the minimum size and display bounds allow.
- **Resolution changes during playback:** a locked player follows the
  post-filter dimensions at natural size after decoder, filter or rotation
  changes, including changes with the same aspect. Unlocking the aspect keeps
  the current frame during ongoing playback and automatic advances.
  Fullscreen and Music Mode can apply the latest dimensions when the player
  returns to its normal frame.
- **Relocking the window aspect:** the Video menu and Layout controls reshape
  the current player around the displayed video while retaining its area when
  display and minimum-size bounds allow. Relocking uses the current window
  size regardless of the opening preset. Fullscreen and Music Mode keep
  their own frames until the main player is restored.
- **Restore after maximize or minimize:** the player keeps a pending layout
  or video-size change until the desktop restores its normal frame.
  Restoring uses the current file's display dimensions.
- **Audio-only sizing:** the main player uses the 640 × 360 fallback when
  audio is selected and video is off. Size commands use the same fallback,
  including with subtitles present. A locked player applies the video's
  natural dimensions when the track returns. A late Wayland configure for a
  superseded player size no longer displaces the latest request.
- **Aspect lock availability:** the Video-menu command is available with
  Edge-to-Edge Video and updates as the Layout switch changes.
- **Thumbnail extraction:** the isolated decoder can sample its retained final
  frame and finish a complete preview cache.
- **Live Text:** paused video can be analyzed locally using Windows OCR,
  macOS Vision, or the installed Tesseract 5 runtime on Linux. The overlay
  clears when playback or presentation changes. Recognized text supports
  selecting and copying a word, phrase, or line on all three platforms.
  The selection highlight preserves the video's original lettering and
  follows the engine's picture placement as the video pans, zooms, stretches,
  or rotates. The playback controls stay out of the way
  while text is selected. Escape or a click elsewhere on the video clears
  the selection and returns focus to the player. The text context menu keeps
  keyboard focus on the line after Select All. Shift+F10 and the Menu key open
  the context menu from a focused line. The menu uses the native adapter where
  available and the accessible in-player popup on Wayland. Its actions apply
  to the line and paused frame that opened it.

- The remaining video contrast loss came from the native controls window's DWM
  frame tint. Full frame extension now leaves the underlying video unchanged;
  all 12 sampled HDR patches match with controls shown, hidden and restored in
  both Windows HDR modes. The reported movie and fullscreen playback were also
  checked. See the [composition diagnosis](verification.md#hdr-display-lifecycle-review-2026-11-09)
  for desktop evidence and calibration limits.

- The reported HDR10 contrast issue was reproduced in a same-frame desktop
  comparison. Windows native HDR conversion now keeps its linear output target
  instead of applying an automatic SDR ICC profile. PQ/HLG/SDR transitions retain
  the ICC preference for SDR video. See the [contrast review](verification.md#hdr-display-lifecycle-review-2026-11-09)
  for measured scope and remaining display validation.

- HDR output now follows native display changes during the same video, including
  paused playback. A manual HDR-off choice survives monitor changes; a new file
  restores the configured default. See the [HDR lifecycle review](verification.md#hdr-display-lifecycle-review-2026-11-09)
  for regression scope and remaining physical-display acceptance.

- The input review separates key conversion, compiled dispatch, menu accelerators
  and profile edits. Encoded special keys now reach profile actions, duplicate-key
  menu hints follow effective bindings, and malformed modifiers cannot shadow bare
  keys. Plugin grant writes serialize across players and preserve concurrent
  changes. See [the input review](verification.md#input-and-plugin-preferences-review-2026-10-23)
  for verification and remaining interactive/platform acceptance.

- The preferences review separates the window's responsibilities from screenshot
  settings and makes Music Mode choices commit before changing the live player.
  Disabling speed/pause feedback clears queued messages of that category.
  Plugin storage keeps distinct long, uppercase and nonportable identifiers
  separate; file capabilities, player snapshots and text decoding have their own
  modules. See [the preferences review](verification.md#preferences-and-feedback-review-2026-10-22)
  for verification and scope.

- The player review separates input, lifecycle, feedback, LiveText, discovery and
  rendering, and unifies session construction. It corrects automatic resume and
  Windows minimization ownership, stale recognition after a paused seek, repeated
  idle frame copies, controller-hide guards and superseded subtitle-scan completion.
  See [the player review](verification.md#player-controller-review-2026-10-22) for
  verified scope and remaining native/visual acceptance work.
- The latest local quality review removes an inverted history/recent-media lock
  order, timer starvation under queued plugin events, and duplicate history saves
  during selection removal. History persistence and plugin snapshots now have
  separate modules. Plugin writes create external destinations exclusively, and
  text reads enforce their limit against bytes actually read. Verification is
  recorded separately in [the review results](verification.md#history-and-plugin-quality-review-2026-10-22).
- The follow-up local review separates player observations, catalogs, materials,
  plugin integration and audio/video/subtitle callbacks, retaining session resource
  order. Plugin startup and callbacks now drain Promise jobs, package `require()`
  retains its native bridge, and shutdown cancels queued/executing JavaScript.
  Network request limits include workers waiting to deliver their result. See the
  [continuation verification](verification.md#runtime-and-player-review-2026-10-22)
  for passing checks and the unusable visual captures.
- Local review separates core command planning, playback observations, preferences
  and plugin menu responsibilities into focused modules while preserving the core
  public API. Auto seeks retain their per-file timing decision, disabled plugin
  menu ancestors suppress child actions, and invalid native clock values clear
  stale timestamps. Native shutdown is reserved for the final player owner.
  The published release was 4.2.0 at the time of this review. See
  [verification](verification.md#local-review-2026-10-22) for checked scope.
- Refreshed 4.2.0 provides a current-user Windows installer and a portable ZIP,
  with the same application and playback engine. Install/reinstall, shortcuts,
  installed playback and uninstall passed. A local upgrade from the earlier
  preview preserved preferences/history. The
  [refresh record](../tests/visual/windows-release-4.2.0-refresh-2026-10-20.json)
  separates the exact packages from the superseded release and test failures.
- The settings/Music Mode follow-up retains the animated sidebar scroll
  position across Layout and other categories. Windows artwork has its own
  native region above compact controls and the playlist; hiding it no longer
  leaves artwork under the controls. Fit to Screen uses measured native frame
  geometry and preserves IINA's shrink-only semantics. Scoped 300% DPI checks,
  return to the main player and fullscreen are recorded in the
  [settings/viewport record](../tests/visual/windows-settings-viewport-2026-10-20.json).
  These changes are included in refreshed 4.2.0; matched Music Mode
  control height/materials, broader resizing and other platforms remain open.
- The playback-input follow-up preserves fractional Windows wheel lines
  instead of promoting every report to a notch. Hide Riina is enabled, using
  restorable taskbar minimization on Windows. Click defaults remain IINA's:
  single hides controls, double toggles fullscreen, right toggles pause. Native
  checks cover those defaults, configured single-click Pause/Resume, horizontal
  and timeline wheel amounts, and Hide/restore; physical Magic Mouse feel and
  live macOS comparison remain open. See the
  [input record](../tests/visual/windows-playback-input-2026-10-20.json). These
  changes are included in refreshed 4.2.0.
- Preference saves merge changed fields under a cross-process lock, preserve
  unrelated newer settings, and remain retryable after failed writes.
- Accepted playback commands keep FIFO order; a full queue returns an error.
- Plugin HTTP transports share redirect validation and credential handling.
- Windows volume changes update the native menu label in place. Fullscreen and
  Music Mode retain and detach/restore the native menu.
- The fullscreen controls surface is one physical scanline shorter than the
  native video surface. The user confirmed visible video on controller reveal
  with this workaround; other drivers and HDR remain separate checks.
- Release validation exercises the extracted executable, persisted settings and
  clean shutdown, including when a matching native-engine artifact is reused.
- Preferences standard controls use the same light palette as their panels.
  Audio sections share one scroll page; auxiliary windows retain their width
  when only their height needs to fit the desktop.
- Quick Settings keeps every category reachable in narrow windows. Audio uses
  one scroll page with horizontal equalizer scrolling when required. Unused panel
  input no longer changes playback volume or dismisses the sidebar.
- Native menu shortcut hints include shifted punctuation and prefer the primary
  default chord while retaining aliases. Subtitle scale menu actions use the
  reference multiplicative steps; information labels refresh in place on opening.
- Light Quick Settings tints its sampled video before drawing controls. Fullscreen
  Escape also works when the framed playback host has keyboard focus.

## Changes in 4.2.0

Quick Settings now shares one track-list control across Audio, Video and both
subtitle lanes. Repeated arrows advance without waiting for playback observations;
Home/End and Page Up/Down reveal the focused row. Each list is one Tab stop, while
the active-track marker continues to follow the engine. Language badges fit their
text and reserve space for the track name, including in the Video pane.

The [track-list record](../tests/visual/windows-quick-settings-tracks-2026-10-19.json)
identifies that earlier executable and its scoped native checks. The newer
[workflow record](../tests/visual/windows-workflows-2026-10-20.json) separates the
current checks from intermediate failures and remaining acceptance work.

The follow-up adds keyboard-operated equalizer Save/Rename, Unicode profile
persistence, semantic light-theme handles and subtitle warning colors. The play
triangle has an independent optical correction; Music Mode owns separate transport
geometry and top-left window actions. The superseded package's 285 x 141 / 300%
check reset Audio after a Layout round trip and reported undersized Fit to Screen.
The follow-up included in refreshed 4.2.0 verifies restoration and client-preserving
centering at 285 x 160. Pinned source inspection confirms that Fit to Screen
centers small windows without enlarging them; its old expectation was incorrect.
Playlist rows take their available width, with six footer actions
and less frequent editing in row context menus.

First-pointer slider/color input, paused-catalog Music Mode debounce and Windows
watch-later path identity are corrected. History accepts late duration discovery
without recording another visit or resetting saved progress. Shared auxiliary-window acrylic fills
use neutral RGBA colors rather than opaque cyan ARGB spellings. Folder discovery
now has real temporary-filesystem regressions for ordering, exclusions and stale results. Configurable
Control bindings from the framed host share the existing dispatch route; native-
menu-only accelerators from every focus owner remain separate work.

Only Windows was available for this release's desktop checks. The refreshed source includes the
Linux GUI dependency and macOS alias-path repairs described in
[port development](port-development.md). Full-application source checks and native
desktop acceptance remain separate. Native macOS/Linux playback, physical audio/HDR,
other DPI, complete focus/accessibility behavior and matched reference pixels
remain unverified. The Windows release collects the playback/settings changes
above; no supported macOS/Linux binaries are published. Exact-package evidence
is separate from the development checks below.

The workflow batch passed build, formatting, strict Clippy, 656 workspace tests
(56 ignored), 40 widget regressions, 62 Python tests and a 5832 ms debug playback
smoke. The record separates native engine checks, GUI candidates and remaining
artwork underlay/clipping, focus, shortcut and visual-comparison gaps.

## Earlier releases

The [4.1.0 notes](release-notes/4.1.0.md) and
[release record](../tests/visual/windows-release-4.1.0-2026-10-19.json) retain the
earlier numeric-editing, category-navigation, Windows Alt-state and Layout work.
Those dated checks are separate from the newer workflow and package evidence.
The original portable-only 4.2.0 release is superseded; its
[historical record](../tests/visual/windows-release-4.2.0-2026-10-20.json)
retains source `5910648`, old hashes and the gaps found in that package.

## Refreshed 4.2.0 verification summary

The [release record](../tests/visual/windows-release-4.2.0-refresh-2026-10-20.json)
identifies source `2e9aa46`, both download hashes and the unchanged engine reused
from 4.1.0. The user explicitly requested replacement of the earlier 4.2.0 assets
and tag; both source identities are retained in the record.

Build, formatting, strict Clippy, 656 workspace tests (56 ignored), 51 native
integration tests and 68 packaging regressions passed. Saved binaries passed
corrected install/reinstall/uninstall verification without recompilation.
Hosted portable and installed playback passed in 6261 ms and 6878 ms; local
installed playback passed in 5890 ms. Full-desktop before/fullscreen/after captures
were inspected, and the test process exited normally. Hosted software OpenGL was
test-only and is absent from both downloads. The public source ZIP is 2.61 MB;
all 559 files match the release commit, with no duplicated build/vendor trees.

The development checks for the new changes are listed above. Earlier settings,
menu and playback results remain dated in the [verification register](verification.md),
including the [0.4.0 release record](../tests/visual/windows-release-0.4.0-2026-10-19.json).
The [visual ledger](visual-reference-audit.csv) records current interface gaps and
links historical evidence separately. Physical compositor, audible-output and HDR
coverage remain separate.

## Remaining acceptance work

1. Close fully missing IINA behavior using the requirement and plugin inventories.
2. Compare every interface surface against matched IINA captures, including
   narrow windows, both themes, compact layouts, scrolling and interaction.
3. Complete plugin conformance, localization and native accessibility coverage.
4. Verify macOS/Linux application playback, dialogs, window ownership and shutdown.
5. Validate HDR/color output, audible/pass-through audio, display changes,
   system-material policy and broader DPI/multi-monitor behavior on hardware.
6. Verify each final release package, its notices and exact source/build identity.

See the [implementation plan](implementation-plan.md) for the work order and
[platform differences](platform-differences.md) for specific adaptations.
