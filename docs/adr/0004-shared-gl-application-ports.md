# Shared GL application ports

The macOS and Linux ports use shared OpenGL composition. Follow the
[current platform status](../status.md#platforms) for build and runtime evidence.

The shared Slint UI and controller use GL composition for SDR playback. Native
HDR presentation on macOS and Linux remains open. Dialog purpose belongs to
shared application behavior. Windows uses an owned COM picker. macOS and Linux
use asynchronous native panels and desktop portals through rfd. The realized parent window
is retained through the request. The shared dialog-open gate prevents duplicate
requests and parent close while a picker is pending. Acceptance uses the same
background discovery and typed commands as Windows.

Preferences use macOS Application Support and Linux XDG configuration
locations. POSIX rename replaces a fully
written, synchronized temporary file; Linux also synchronizes its parent directory.
Replacement files are created exclusively with a process/sequence name so
concurrent sessions cannot truncate each other's pending writes. A cleanup guard
removes only the file successfully created by that save if replacement fails.
Native tests cover simultaneous Unicode saves and failed destination replacement.
Windows saves the current Riina preferences with atomic replacement.

libmpv discovery checks adjacent versioned libraries, macOS bundle Frameworks and
standard Homebrew library directories, then the platform loader's versioned name.
An installed libmpv must satisfy the existing ABI check; dependency installation,
codec provenance and native packaging remain separate gates.

`NativePresentation` is uninhabited on macOS and Linux. The shared GL player
owns presentation on both platforms. Windows D3D11 startup stays behind its
platform boundary.

Linux uses GLib filename collation keys for Unicode text and digit runs. Each
worker uses the configured system locale during the comparison and restores
its prior locale afterward. macOS calls Foundation's localizedStandardCompare
through pinned objc2 bindings, with an autorelease pool on the discovery worker.
[Linux collation evidence](../verification.md#linux-filename-ordering)
Portal absence/failure reporting, modal input routing, focus restoration and
native panel cancellation need runtime checks. rfd's optional result does not
distinguish every backend failure from user cancellation.

Utilities default-app selection shares `config/default-file-types.csv` with the
Windows per-user registration path. The macOS packager builds a `.app` bundle
whose document declarations and imported UTIs come from that manifest. The
full Finder-open extension list is separately retained in
`config/macos-open-extensions.csv`, based on the pinned document-type list. The
macOS action registers the bundle and resolves every Launch Services UTI for the
selected filename extensions before setting the app as handler. It follows the
pinned v1.5.0 bulk behavior through deprecated `LSSetDefaultRoleHandlerForContentType`;
Apple documents `NSWorkspace.setDefaultApplication` as the current consent-aware
replacement. Native consent, handler results and packaged playback still need a
Mac run. [Apple Launch Services registration](https://developer.apple.com/documentation/coreservices/launch_services),
[UTI declarations](https://developer.apple.com/documentation/bundleresources/information-property-list/utimportedtypedeclarations),
[current NSWorkspace setter](https://developer.apple.com/documentation/appkit/nsworkspace/setdefaultapplication%28at%3Atoopen%3Acompletion%3A).

Application CI lints all targets, runs workspace unit tests and links the full
application on macOS and Linux. Port acceptance includes native playback, dialogs,
fullscreen, GL surface lifecycle, accessibility, DPI, shutdown, HDR and reference
visual comparisons. [Port acceptance procedures](../port-development.md)

[rfd async dialog](https://docs.rs/rfd/0.18.0/rfd/struct.AsyncFileDialog.html),
[dirs configuration directory](https://docs.rs/dirs/7.0.0/dirs/fn.config_dir.html),
[XDG base directories](https://specifications.freedesktop.org/basedir/0.8/).
[GLib filename collation](https://docs.gtk.org/glib/func.utf8_collate_key_for_filename.html).
[Foundation localizedStandardCompare](https://developer.apple.com/documentation/foundation/nsstring/localizedstandardcompare(_:)),
[objc2 NSString](https://docs.rs/objc2-foundation/0.3.2/objc2_foundation/struct.NSString.html).
