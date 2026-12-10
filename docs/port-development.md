# macOS/Linux development

Windows 11 x64 is the supported application target. Linux has a full x64 app
build and isolated X11 and Wayland desktop evidence. The Apple Silicon app and
launcher cross-link with a macOS 13 minimum. Native macOS bundle and playback
checks remain open. [Current platform evidence](status.md#platforms)

Use the repository's pinned Rust toolchain and lockfile:

```sh
cargo build -p riina --locked
cargo run -p riina --locked -- /absolute/path/to/media.mkv
```

The shared GL route requires an OpenGL-capable desktop session and libmpv client
API 2.5 or a compatible newer 2.x. Building does not require libmpv to be installed
because it is loaded at runtime. CI setup is recorded in
`.github/workflows/application-ports.yml`; Linux WebView compilation also requires
GTK 3, WebKitGTK 4.1 and `pkg-config`. Linux video overlays composite offscreen
WebKitGTK views inside the player on X11 and Wayland. Plugin sidebars use a
native browser child on X11 and the shared compositing path on Wayland. Linux
file selection needs an available XDG Desktop Portal backend with X11 or Wayland
parent support.

Wayland sidebar editors use the player's compositor connection for text input.
WebKit renders interim text, commits composition and supplies the
candidate-window anchor. WebKitGTK 2.54.1 and later can also supply surrounding
text for replacements and deletion around a caret. A transaction can replace
a selection and its surrounding characters while beginning a new composition.
Password fields keep surrounding text private. Earlier runtimes retain
composition support.
Deleting around an existing selection while retaining that selection remains
open because WebKit exposes one contiguous delete range.
[WebKitGTK 2.54.1 release notes](https://webkitgtk.org/2026/10/02/webkitgtk2.54.1-released.html)

The pinned Slint backend selects X11 when it detects WSL. An isolated native
Wayland lab can hide those detection markers in the test's private mount
namespace. Record the actual surface protocol when reporting Wayland results.
Keep Cargo's active writes on the Linux filesystem in WSL. Large Slint
metadata writes have failed on a Windows-mounted build cache with available
disk space. A private overlay with a Linux write layer can reuse the cached
reads while keeping new artifacts on the Linux filesystem.

## Native macOS bundle smoke check

On a Mac with a desktop session and screen recording access for the capture
tool, package the development app and put its selected libmpv in
`Riina.app/Contents/Frameworks`. Run the smoke check with Riina closed. It
starts the bundle with a temporary profile, observes visible playback and a
fullscreen round trip, and asks Launch Services to open two documents with
literal `#` and `%` in their names, followed by a folder with two numbered
clips and a text file. The check requires both ordered queues and the first
paused frame in the original player window before requesting an AppKit quit.
The bundle declares folders as an alternate Launch Services viewer, like the
other document types. [Apple handler ranking](https://developer.apple.com/documentation/bundleresources/information-property-list/cfbundledocumenttypes/lshandlerrank)
A second isolated profile opens a document in a new player.
The check requires both windows to be visible in the same process, the
original playback to stay paused and the new player's first frame to remain
in place across two captures. It records the window numbers and package
process IDs with the captures.

Use `--check-work-area` with the same command to request an initial height of
100 percent in the existing-window run. It checks that the visible decorated
frame is centered within the AppKit work area and reaches its width or height
limit. The capture records both the full display and its work area in the window
server's coordinates. Repeat with the Dock on the side when checking a second
display layout.

```sh
xcrun swiftc scripts/capture-macos-player.swift -o /tmp/capture-macos-player
python3 scripts/smoke-macos-app.py /absolute/path/Riina.app /tmp/capture-macos-player \
  tests/fixtures/moving-square.avi /absolute/path/riina-macos-evidence
```

### macOS Open Recent

Use a test login or a test bundle with a separate bundle identifier to isolate
the macOS recent-document list. Turn on recent files and open a folder with
literal `#` and `%` characters, then play two named clips. Check the newest-first
order in the player's File menu, the application File menu with no player open,
and the Welcome window. Confirm that the Welcome resume row excludes its file
from the regular rows and still resumes at the saved position.
With tracking of all opened files enabled, open a media symlink from the
command line. Check that Open Recent lists the link name and reopens it.

Quit and reopen the same bundle. Confirm that it reads the existing AppKit list
with the optional bookmark workaround off. Change the system Recent Items limit
and return to the player. Check the new list size, including a zero limit. Use
Clear Menu and confirm that the separate Playback History and resume position
remain available. Run with the bookmark workaround on separately when checking
recovery across a bundle signature change.

For startup recovery, use a test backup with an entry on a disconnected volume.
Check that Welcome or the player responds while the bookmark worker runs. In
separate runs, clear recents or open another file before recovery finishes.
Verify that the earlier backup stays out of the resulting recent-document list.

### macOS Now Playing key profiles

Open a seekable clip long enough to skip forward and backward while paused.
Enable system media controls. Use a disposable key profile with `FORWARD` and
`REWIND` bound to different relative seek intervals. Check the compact and
expanded Now Playing controls, then compare the buttons' reported intervals
and actual seeks with the profile. Edit the active profile in Settings and
check that the compact controls refresh after the one-second delay. Repeat
with two quick edits and verify that the final profile is the one applied.

Switch between two loaded players with different paused clips. Verify that only
the selected player responds, including when Settings has focus. Confirm that
disabling system media controls during the refresh withdraws the commands and
that re-enabling uses the current profile. Close the last player and confirm
normal shutdown and removal of the Now Playing item.

## Isolated Wayland playback check

On Linux, use the Wayland smoke check with an existing application binary and
its selected libmpv. Run it as a regular user with Python 3.11 or newer,
Sway, `swaymsg`, `grim`, `wtype` and `dbus-run-session` available.
[wtype keyboard input](https://github.com/atx/wtype#usage)

```sh
python3 scripts/smoke-linux-wayland.py target/debug/riina \
  /absolute/path/to/libmpv.so.2 /tmp/riina-wayland-evidence
```

Give each run a new evidence directory. The check starts a private display,
profile and session bus, then uses keyboard input to play, pause, enter
fullscreen and restore the player. It checks decoded playback state and the
visible fixture in full-desktop captures. The compositor closes the player,
which must exit cleanly. The output includes captures, logs and SHA-256
identities for the tested binary, engine and media. This covers the software
Wayland playback path. File-picker, display hardware and audible-output
checks have their own acceptance runs.

For the high-contrast check, give the same command a new evidence directory
and add `--contrast dark` or `--contrast light`. This mode needs the Python
D-Bus and GObject bindings. It starts a controlled settings portal and checks
the paused controller at startup, through live changes and through a portal
restart. It measures the wide player menu caption against its background in
the startup capture. The captures verify that the same video frame stays visible.

Use `--system-theme` with the same dependencies to check the controller in
System appearance. The controlled portal starts with light appearance, sends
live dark, light and no-preference values, then restarts. The check captures
each state while the fixture stays paused and confirms the profile still uses
System appearance after closing the player.

Use `--accessibility` with the Python D-Bus and AT-SPI bindings to run
Quick Settings, Playback History and playlist navigation in one session.
Use `--accessibility leading` for the same check with the sidebar on the
leading edge. Each run selects all four Quick Settings pages, checks the sidebar
position and uses a virtual keyboard to navigate the Video aspect rail before
and after shrinking the player. It then collapses and expands the History
outline, selects a restored row and presses Return. The playlist check types a
Unicode title prefix in the sidebar and repeats a key in Music Mode to cycle to a
different title. The same file must stay paused and the player must close
normally. A separate [verification run](verification.md#wayland-menu-caption-contrast-and-filtered-history-action-2026-12-02)
checks that selection also works after filtering History by filename.

Run the same command with `--recent-privacy keyfile` or `--recent-privacy dconf`
to test a live change to desktop recent-file recording. This mode also needs a
C compiler, `gsettings` and `glib-compile-schemas`. The dconf run uses the
installed dconf service on its private D-Bus session with a disposable profile.
It pauses one registration while recording is disabled, then checks Clear Menu,
the other application's retained entry and registration after re-enabling.
[Desktop recent-file evidence](verification.md#desktop-open-recent-registration-2026-12-02)

Add `--desktop-artwork` to exercise the player's MPRIS transport and artwork
over the private session bus. This mode needs the Python D-Bus and AT-SPI
bindings. It adds a track, verifies navigation and repeat while paused, checks
absolute and relative seeks and rejects stale or invalid positions. It checks
Play and Pause against the decoder. A second sequence reads artwork from a
video timeline and an attached front cover. Replacement, Settings and Stop
must retire the appropriate image and session. The evidence directory contains
the transport results, both JPEGs and the fixture hash.
[Desktop artwork evidence](verification.md#linux-desktop-artwork)

Add `--screenshot-clipboard` with `wl-paste` and the Python D-Bus and AT-SPI
bindings to check the private Wayland clipboard. The smoke check takes two
JPEG XL screenshots using the Playback menu and Ctrl+S. A separate clipboard
client reads both as PNGs, and the check verifies cleanup of clipboard-only files.

Use `--key-profile` with the Python D-Bus and AT-SPI bindings to check a
custom input profile. Unmapped F, Space and Right Arrow leave the player and
playhead alone, K plays and pauses, and Ctrl+J still opens Jump to.

Use `--live-timeline` with the same bindings to open a live video from a
loopback server. The elapsed clock advances while the timeline is disabled.
Returning to a local file restores the timeline and allows an exact jump
while paused.

Run the end-of-file replay with `--playlist-end advance`, `--playlist-end hold`
or `--playlist-end close`. The replay compares the first and retained frames,
checks that Play restarts the ended clip, and exercises the saved Auto Play
Next and Keep Window Open preferences. The [X11 smoke](#isolated-x11-playback-check)
accepts all three modes. [Playlist end evidence](verification.md#playlist-end-policy-and-visible-restart)

Use `--timeline-bounds` to compare the painted seek rail with its AT-SPI
bounds as the client expands and returns to its initial size. The smoke keeps
animations enabled and checks that resizing preserves the paused frame.
The [X11 smoke](#isolated-x11-playback-check) accepts the same option.

Use `--duplicate-open` to submit the same desktop shortcut twice while a
private HTTP server holds the first load. The smoke checks that the two
launches share one player and one HTTP request. After decoding it focuses the
original window and opens the shortcut through Sway's launcher. The reused
player must receive the urgency hint under `urgent` and take focus under
`smart`. Both opens must keep the original request count.
[Duplicate-open evidence](verification.md#repeated-desktop-document-opens)

Use `--music-reference /path/to/sample-test-pattern.gif` with the supplied
REF-22 GIF and Python D-Bus and AT-SPI bindings. The check shortens a private
copy of the GIF to its first six frames, uses a 2× output, and checks both
clock labels on the paused magenta frame before taking a desktop capture and
a compact client crop. The evidence includes the derived GIF hash.
[Music Mode comparison](verification.md#ref-22-music-mode-with-matching-clock-labels)

### Isolated Labwc desktop activation check

Run as a regular Linux user with `labwc`, `wlrctl`, `wtype`, `grim`,
`dbus-run-session`, and the Python D-Bus, GTK 3 and AT-SPI bindings. Use a new
evidence directory and an existing Linux app and matching libmpv.

```sh
python3 scripts/smoke-linux-labwc.py target/debug/riina \
  /absolute/path/to/libmpv.so.2 /tmp/riina-labwc-evidence
```

The runner starts an isolated headless compositor and private session bus.
It registers the launcher from Settings and holds a loopback video response
through two opens. A GTK launcher uses a keyboard event to obtain a token
from Labwc and opens the same shortcut through the registered desktop entry.
The check verifies focus on the existing stream player, visible decoded video,
one HTTP request, and unchanged focus when the same token is submitted again.
It closes both players and checks that the process exits. The evidence includes
a desktop capture and client traces containing the test session's tokens.
[Desktop document evidence](verification.md#repeated-desktop-document-opens)

## Isolated X11 playback check

Run the X11 smoke check as a regular user with Python 3.11 or newer, the
Xvfb wrapper and `xauth`, Openbox, `xprop`, `xwininfo`, `xdotool`,
`dbus-run-session`, and a C compiler with `pkg-config` and X11 development
headers. It starts an authenticated software-rendered display and a private
session bus.

```sh
python3 scripts/smoke-linux-x11.py target/debug/riina \
  /absolute/path/to/libmpv.so.2 /tmp/riina-x11-evidence
```

It uses the same media and playback assertions as the Wayland smoke check.
It records executable, engine and fixture hashes, captures the whole Xvfb
desktop, and verifies playback progression, pause, resize, a fullscreen round
trip and normal shutdown.

Add `--accessibility` with the Python D-Bus and AT-SPI bindings to run the
same Quick Settings and Playback History scenario on X11 instead.

Use `--playlist-transfer` with the same bindings to check two players in one
process. It drives the X11 pointer, checks the peer playlist reveal and Escape
cancellation, then verifies insertion and source reordering. It reads both
queues and paused playheads through MPRIS and confirms normal shutdown.
It also verifies that typing a title prefix selects a row while the original
clip stays paused.
Run this scenario separately from `--accessibility`.

Use `--startup-smoke` to let the player run its own start-up checks, as the
Windows package smoke does. Riina reads `RIINA_GUI_SMOKE_REPORT` from the
environment, plays the fixture, and checks volume, fullscreen, the controller,
profile keys, the Audio menu and minimize and restore. It then writes the report
and quits. The runner validates the report with `scripts/check-gui-smoke.py`. Minimize and
restore need the X11 window manager, so this scenario does not run on Wayland.
The `linux-startup-smoke` job in the application-port workflow runs it on
Ubuntu 26.04, whose libmpv has client API 2.5.

Use `--window-pause` with `xmessage` on `PATH` and the Python D-Bus and AT-SPI
bindings. The check verifies
that focusing Settings lets playback continue, focusing another application
pauses it, and returning focus resumes the same file. It also checks minimize
and restore with the original file and with a paused replacement after turning
off the inactive-window preference. The runner
reads the decoder state through its private IPC socket and closes the player.

## Desktop integration checks

On macOS, focus a Riina text field in Quick Settings or Settings. In Edit,
use Transformations to change the case of an accented word at the caret and
of a shorter selection in both selection directions. Check Undo and Redo
and repeat in the embedded browser to exercise AppKit responder forwarding.
In Speech, listen to a selected phrase and then the whole focused field.
Move focus to another control before using Stop Speaking. Check that the
Speech command is disabled for password fields.

On Linux, the player follows the desktop portal's higher-contrast setting.
With a paused video and the controller visible, toggle higher contrast and
check that the controller becomes opaque. Turn higher contrast off and check
that translucency returns on the same paused frame. Repeat with a sidebar
open and confirm the profile retains its individual surface choices.
The listener also refreshes high contrast and reduced motion when a replacement
portal appears. In a private test session, restart a controlled portal with
different values and check that the open player follows its initial settings
and subsequent changes.
[Desktop Portal Settings interface](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Settings.html)

To check Music Mode between displays, open the same paused media on the taller
display and show both artwork and the catalog. Move the expanded window to a
shorter display at the same scale, then move it back. Check the client bounds
and controls on the shorter display and the restored catalog height on return.
Check separately across different scales, and include the Dock and menu bar
when running the test on macOS.

Native file drops in the player, Welcome window and playlist have X11 and
Wayland desktop evidence. Both receivers accept plain-text media URLs.
[X11 playlist drop checks](verification.md#files-dropped-into-the-playlist-2026-11-23),
[Wayland drop checks](verification.md#wayland-file-and-url-drops-2026-11-23),
[X11 link and selection checks](verification.md#x11-media-link-and-file-drops-2026-11-26)

To check an X11 or Wayland playlist transfer, open two players with paused clips and
visible playlists. Select two rows in the source whose filename order differs
from their queue order. Drop them before an existing row in the other player.
Check the insertion position, filename order, source selection and both playheads.
Release between the windows to check cancellation, then return to the source
playlist and drop below a different row to check in-place reordering.
[X11 playlist transfer evidence](verification.md#x11-playlist-transfer)
[Wayland playlist transfer evidence](verification.md#wayland-playlist-transfer-2026-12-02)

Run the same sequence on macOS with two non-overlapping players in one
Riina process. Include a mixed local and loopback stream selection. Check that
Escape cancels while the peer accepts the drag and that a second drag starts
after cancellation. Drop back into the source playlist to check that it moves
the original rows. Drag a local-only selection to Finder to verify the file
references and that the source still contains every row. Finder operations
belong in a temporary fixture folder. Close both players and check that the
test application exits normally after Quit.

Playlist clipboard editing has [X11 and Wayland desktop evidence](verification.md#x11-playlist-clipboard-formats-2026-11-25).
File and stream selections offer `text/uri-list` and plain text on X11 and
on Wayland compositors with data-control support. On X11, local-file-only
selections also offer a file-manager format. It advertises a Copy operation for
both Copy and Cut in the playlist. Riina asks a clipboard manager to retain
the offered formats when it exits. [Clipboard Manager specification](https://www.freedesktop.org/specifications/clipboard-manager-spec/)

For the macOS playlist clipboard check, start with an existing clipboard
change count, copy and cut different selections, and paste before an existing
row. Include a Finder file with a newline in its name and a mixed local and
network selection. Verify the file URL and compatibility filename formats.
[AppKit pasteboard change count](https://developer.apple.com/documentation/appkit/nspasteboard/addtypes(_:owner:))

X11 uses the GTK theme for plugin-contributed playlist popups on the owning
player window. Wayland shows the contributed menu inside the player surface.
It keeps submenu bounds within the client and scrolls lists that exceed its
height. In narrow windows, a submenu can overlap its parent. Left Arrow
returns to the parent. Both presenters keep the player event loop active.

Linux desktop media controls use MPRIS over the session bus. They follow the
active player and honor the system media controls preference. Desktop clients
can browse and edit the portion of the playlist around the playing track.
Opening a local file or an HTTP(S) media URL through MPRIS adds it to that
playlist and starts the new entry. Desktop playlist edits share the player's
queue, so earlier folder scans finish first. Deferred playback requests still
belong to the media that was current when the desktop client made the request.
Quit closes the application during a track change. Raise and Fullscreen address
the selected player window, including while its track loads.
The standard Next and Previous actions preserve pause through the new track
and use playlist repeat at the boundaries. A custom media-key action in the
active profile still takes precedence.
For local media, Riina can publish cover artwork to the desktop media session.
It uses the front-cover track when present and falls back to the existing
timeline thumbnails when previews are enabled. Image preparation runs off the
UI thread. The player owns the temporary artwork and retires it when playback
stops, the source changes, media controls are disabled or the player closes.
[MPRIS player interface](https://specifications.freedesktop.org/mpris/latest/Player_Interface.html),
[MPRIS TrackList interface](https://specifications.freedesktop.org/mpris/latest/Track_List_Interface.html),
[MPRIS application interface](https://specifications.freedesktop.org/mpris/latest/Media_Player.html)

Linux registers local recent media in the per-user GTK bookmark store.
Clearing Open Recent removes Riina's registration from each bookmark and
retains media registered by another application. Updates reread the store
when GIO detects a simultaneous change. The desktop writer reads the privacy
setting after resolving paths. When GIO selects its file-backed settings
provider, the writer opens a fresh reader for the saved policy and system locks.
[Desktop recent-file evidence](verification.md#desktop-open-recent-registration-2026-12-02) ·
[GLib desktop bookmarks](https://docs.gtk.org/glib/struct.BookmarkFile.html)

In **Settings → Utilities**, **Set Riina as the Default Application** writes
the desktop launcher and sets the selected Video, Audio and Playlist types
through GIO. Opening from that launcher follows the saved window and grouping
preferences. A file manager can send several local files as one selection.
Riina delivers it to the running application for the same profile or starts a
player if needed. The generated launcher requests startup notification so GIO
can pass a Wayland activation token to the selected player. Run the registration
action again to refresh an existing launcher.
[GIO launch implementation](https://raw.githubusercontent.com/GNOME/glib/main/gio/gdesktopappinfo.c)
An empty playable selection shows **Nothing to open.** A cold invocation stays
open until dismissal. With Welcome or an existing player visible, the
selection leaves that window and its playback state in place.

Live Text on Linux uses the installed Tesseract 5 library and language data.
Riina looks for `libtesseract.so.5`, prefers a model for the desktop language,
and includes English when its model is available. `TESSDATA_PREFIX` can point
to a directory containing the recognition data. The feature is off by default.
With the runtime installed, enable it in Video settings or the Video menu and
pause on a frame to select recognized text. [Tesseract 5 C API](https://github.com/tesseract-ocr/tesseract/blob/5.5.0/include/tesseract/capi.h)

With the runtime and English model installed, run
`cargo test -p riina --lib --locked native_tesseract_detects_selectable_lines_and_original_pixel_bounds -- --ignored`
for the native recognition check. The fixture is drawn in memory and checks
both text and geometry from a downsampled frame.

Picture-in-Picture uses the same playback session on Linux. The X11 preview
requests always-on-top and supports the player's hide, minimize and restore
policies. On Wayland it is a regular toplevel, and entering keeps the player
open. Wayland does not provide the minimize observation needed for automatic
entry. Placement and stacking depend on the compositor. Test the shared
controls, live frames, and shutdown on both backends.

The macOS drop adapter needs a native desktop check. On one isolated profile,
drop a Finder file on Welcome, then drop a folder into the middle of the active
player's playlist. Check the right-edge reveal, cancellation, insertion order,
and paused playback position. Drop a Safari link to a loopback media fixture and
plain-text references on the player. Close the window during a drag and verify
that the next window receives its own drops. Record the binary and OS with the
[macOS drop checks](verification.md#macos-file-and-url-drops-2026-11-23).

With two paused players in one process, drag two selected rows to a gap in the
other playlist and check that the source selection and both playheads stay in
place. Return another drag to the source playlist and reorder the original
rows. Repeat the return while holding Option. A copy-only offer to the source
playlist must leave its order intact and clear the insertion preview. Check
that releasing Option before the drop restores the reorder preview.
[AppKit drag modifier semantics](https://developer.apple.com/documentation/appkit/nsdragginginfo/draggingsourceoperationmask)

To verify the macOS Open URL service, use the bundled app and select a loopback
media URL in a text editor. Choose **Services > Riina: Open URL** with Riina
closed, then repeat with a paused player and **Always open media in a new window**
enabled. Check that the cold request opens one player without Welcome and that
the second request reuses the active player. Repeat with a local `file:` URL, a
URL containing escaped query characters, and an invalid text selection. Verify
that invalid text leaves the active media alone. The pinned behavior is in
`AppDelegate.droppedText` and the service declaration in IINA's `Info.plist`.

On macOS, build both executables with `cargo build -p riina --locked`, then
assemble the development bundle with
`python3 scripts/package-macos-app.py target/debug/riina /path/to/Riina.app`.
The packager checks that `riina` and `riina-cli` are executable macOS Mach-O
images with matching architecture slices before compiling the Dock menu.
It reads the linked macOS deployment requirement from both executables and
records the higher requirement for each architecture. A universal bundle also
records the lowest of those requirements as its overall minimum. Application
CI checks the minimum version metadata, reads the bundled Riina icon with the
macOS image tools and verifies the runner's architecture. Native
testing establishes which macOS versions can run the app and play media.
[Mach-O executable headers](https://github.com/apple-oss-distributions/xnu/blob/main/EXTERNAL_HEADERS/mach-o/loader.h)
[Universal binary format](https://github.com/apple-oss-distributions/cctools/blob/main/include/mach-o/fat.h)
[Launch Services version keys](https://developer.apple.com/library/archive/documentation/General/Reference/InfoPlistKeyReference/Articles/LaunchServicesKeys.html)
The selected Xcode tools compile its Dock menu resource with `xcrun ibtool`.

The manual **macOS libmpv integration** workflow also launches this bundle on a
desktop with screen capture available. It uses the same test libmpv as the native
decoder tests and a temporary profile. The check observes the playback clock,
captures two paused positions of the moving-square fixture, verifies the marker
moved in the player's actual window, and checks a fullscreen round trip and
normal AppKit shutdown. It requests fullscreen through the playback engine and
checks the captured native window against the display bounds and the prior
windowed bounds. The paused playhead must stay in place. The artifact contains
window captures, engine and fixture identities, and the scoped observations.
Verify native fullscreen shortcuts, dialogs, matched IINA pixels, HDR and
audible output separately on a suitable desktop.

On macOS, open the bundle and check **Open…** and **Open URL…** from the Dock
while Riina is in the background and again with a player active. Cancel each
dialog, then open media with the new-window preference on and off. Check that
existing independent players honor that preference and that macOS does not
combine them into tabs. Quit with a dialog open and verify that a later Dock
action cannot reopen a dialog during shutdown. The pinned Dock menu routes
both items through the File menu actions and removes custom items on quit.

For native shortcut verification, bind a punctuation key to a playback action
and test it with two keyboard layouts and a right-to-left interface language.
Check the displayed key equivalent and press the bound shortcut before opening
the corresponding menu. Repeat after switching profiles, rebuilding the Plugin
menu, and returning from the idle application menu. Pinned IINA disables
AppKit's automatic layout remapping of menu shortcuts. Riina applies the
equivalent rule to each native menu item as AppKit installs it.

While a paused video is visible, open Playback and press and release Option
without closing the menu. Check the seek/frame and speed entries where they
share a row. Repeat in Audio and Subtitles for volume and delay increments.
Choose a visible alternate with the pointer and check the resulting engine
value. Repeat with a custom key profile and a second open player to verify
the active window and profile receive the action. AppKit pairs each alternate
with the preceding menu item. [AppKit menu alternates](https://developer.apple.com/documentation/appkit/nsmenuitem/isalternate)

Verify background-window clicks with two non-overlapping players on one test
profile. Pause both on local video and set **Single click to** to the playback
toggle. With **Accepts first mouse click when not focused** off, click the video
in the background player. It should activate and stay paused. A second click
should start playback. Turn the option on with both players still open and
repeat in both directions. The first video click should activate the receiving
player and start its playback while the other player stays paused. Repeat
activation by clicking the title bar, a blank controller or sidebar region,
and the Music Mode controls. Those surfaces should keep their own click
behavior. Compare the same sequence against pinned IINA and record active
window and playback state after each click. Close both players normally.
[Current first-click evidence](verification.md#macos-video-activation-click-2026-12-01)

AppKit recent-document recovery is off by default. To enable it for the
packaged app, run `defaults write org.riina.player enableRecentDocumentsWorkaround -bool true`
while Riina is closed. On an isolated macOS profile, open two different media
files, relaunch with an empty system recent list and check the restored order
in the Dock. Include a renamed file and a folder on an unavailable volume.
Resolve and reopen the renamed file, then restore a second time to check the
refreshed bookmark. Reconnect the volume and check that its folder still
reopens. Finally clear Open Recent inside Riina and confirm the system list
stays empty on relaunch.
[AppKit recent documents](https://developer.apple.com/documentation/appkit/nsdocumentcontroller/recentdocumenturls)
[Foundation bookmark resolution](https://developer.apple.com/documentation/foundation/nsurl/urlbyresolvingbookmarkdata%3Aoptions%3Arelativetourl%3Abookmarkdataisstale%3Aerror%3A?language=objc)

Plugin pointer checks on macOS need a physical mouse or pressure-capable
trackpad. Use a local player plugin that records mouse-down, drag and mouse-up
payloads. Check bottom-left window coordinates, a triple click, individual
buttons, and pressure during a drag. A consumed release should suppress the
player's configured click action. Switch focus mid-drag and confirm the old
player retires its gesture. Include a menu, an open dialog and two players to
exercise ownership across native surfaces.

For plugin keyboard checks, register press and release handlers for an unused
key. Record `x`, `y` and `isRepeat` in each player. Switch between two players
with the keyboard while the pointer stays still, then press and hold the key.
Only the receiving player should log the events. Compare their window-relative
coordinates and repeat sequence with the same plugin in pinned IINA. Repeat
after a dialog closes to check for stale events from the previous window.

For Quick Settings, open media with multiple tracks and use Tab to reach
the Audio, Video and both subtitle lists. Change the track model while the
list has focus and verify that the cursor follows the same stream. In a
short player, use accessibility actions to reveal subtitle controls after
a category switch. Reset speed and each delay, then use Right Arrow to
verify that its slider has focus. Check a modified playback or window
shortcut while a Quick Settings control has focus.

Legacy fullscreen needs a native macOS check. On an isolated profile, verify
normal fullscreen opens a separate Space and the General preference keeps
legacy fullscreen in the current Space. Test Escape and Music Mode exits,
playback preferences, the green window control and restored frame geometry.
Change the preference while fullscreen and verify the next entry uses it.
On a notched display, check that video stays below the camera housing and the
menu bar can still appear. Close legacy fullscreen players in both orders
with two displays and verify the Dock and menu bar restore after the last
legacy window exits.

On Ubuntu 24.04, install the WebView development packages before building:

```sh
sudo apt-get install libgtk-3-dev libwebkit2gtk-4.1-dev pkg-config
pkg-config --modversion gtk+-3.0 webkit2gtk-4.1
```

The [application-port workflow](../.github/workflows/application-ports.yml)
installs and probes these dependencies on Linux. It runs strict workspace lint,
tests and a locked application build on the configured Linux and macOS runners.

Library discovery uses `libmpv.so.2` on Linux and `libmpv.2.dylib` on macOS. A
library beside the executable takes precedence. macOS also checks an application
bundle's Frameworks directory and `/opt/homebrew/lib` or `/usr/local/lib`; the
system loader supplies the final fallback. Codec packages and binaries are not
included in this repository. Check their licenses before packaging.

Custom libmpv builds need a scripting or C-plugin backend to expose the
`load-scripts` option. Riina sets that option to `no` during startup.
[libmpv option definition](https://github.com/mpv-player/mpv/blob/v0.41.0/options/options.c#L551-L557).
The embedded console, statistics shortcuts and built-in online-video extractor
require a Lua-enabled build. A C-plugin-only build can exercise local playback
and the Settings form. Verify online-video extraction with a Lua-enabled
library and an available helper.

Use a Linux runtime with mpv's scaler-padding and float-option fixes. An
affected runtime can show black video on Mesa llvmpipe or reject the native
`default` reset for `tone-mapping-param`. Both fixes ship in libmpv 0.42.0.
A local 0.41.0 build with both backports passed the native suite.
[Scaler-padding fix](https://github.com/mpv-player/mpv/commit/72d43dc9c999a21d867cdc0f934f3e4cd2195aa9),
[float-option fix](https://github.com/mpv-player/mpv/commit/ae119448b2c388f4fdee30e59bb1ab84f2cde428),
[Linux engine verification](verification.md#linux-tone-mapping-default-2026-11-23).

Preferences use macOS `~/Library/Application Support/riina/preferences.json` or
Linux `$XDG_CONFIG_HOME/riina/preferences.json` (normally
`~/.config/riina/preferences.json`). Volume stays capped at 100% unless the user
enables the shared 200% option. Windows retains its own preferences location.

Native surface materials are a port requirement: Liquid Glass on macOS and
available compositor materials or a documented fallback on Linux. Windows has
implemented Mica/Acrylic and sampled-video paths. Native material acceptance
on the ports remains open. See [visual rules](visual-spec.md#platform-materials-and-artwork)
and [platform boundaries](platform-differences.md#rendering-and-materials) for
implementation and runtime gaps.

On macOS, the playback controller, player sidebars and on-screen displays use
opaque fills when Reduce Transparency is enabled. The shared renderer stops
sampling video for these materials. In a native check, leave two players open
with different material choices and pause one of them. Toggle **System Settings
> Accessibility > Display > Reduce transparency** while both are open. Confirm
that visible controls and feedback update on both players and that their saved
choices take effect again when the system setting is cleared. Close one player
and repeat the toggle in the other. [AppKit Reduce Transparency](https://developer.apple.com/documentation/appkit/nsworkspace/accessibilitydisplayshouldreducetransparency)

Validate first-frame rendering, play/pause, seek, stop/reopen, each picker purpose,
cancel/reopen, external tracks, fullscreen/Escape, resize/DPI, owned-dialog close
handling and shutdown on each target. Record exact OS, architecture, library,
binary hash and observed outcomes. Application CI proves compilation and unit
tests only. Native HDR presentation, filename ordering across locale settings,
application bundles/installers and pixel-perfect reference comparisons remain open.

See [ADR 0004](adr/0004-shared-gl-application-ports.md) for the service boundary.

Real decoding/catalog tests are available independently of GUI builds:

```sh
RIINA_TEST_MPV_LIBRARY=/absolute/path/to/libmpv.2.dylib \
  cargo test -p riina-mpv --test native --locked -- --ignored --nocapture --test-threads=1
```

Use the Linux library path on Linux. The manual macOS libmpv integration workflow
records its provisioned Homebrew runtime before running these tests. Null video
output exercises actual decoding, seeking, playlist/track commands and metadata;
it does not validate visible rendering or sound.
