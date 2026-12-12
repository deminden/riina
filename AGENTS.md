# riina

## Baseline and implementation

Read [the product contract](docs/product-spec.md), [status](docs/status.md), and
[implementation plan](docs/implementation-plan.md) before changing behavior.
Baseline: official IINA v1.5.0, never silently upgrade it.

When in doubt, follow the pinned IINA v1.5.0 architectural decisions: inspect its
ownership, lifecycle, and subsystem boundaries, and mirror them wherever the target
platform permits. Use a documented platform equivalent when it does not. This
guides independent implementations; do not translate or copy IINA source code.

Use small Rust modules, explicit ownership and typed intent. Comments explain why,
upstream semantics, or unsafe invariants; avoid narrating obvious statements.
No existing application code was present at project acquisition.
Original riina contributions are MIT. Develop independently from observable
behavior and documented platform APIs; do not translate IINA implementation code
or copy its protected assets. Read docs/licensing.md before changing license terms.

## Source entry points

Read [the architecture map](docs/architecture.md) for ownership and threading.
Start player wiring in `crates/app/src/player/player_ui.rs`, portable playback
intent in `crates/core/src/command/`, native client work in
`crates/mpv/src/worker.rs`, and Slint views in `crates/ui/ui/`.

Use `cargo xtask check --fast` for an iteration check and `cargo xtask check`
for the full workspace gate. `cargo xtask native <filter>` runs a focused native
group with the pinned DLL. Keep strict workspace Clippy enabled and remove
line-length exceptions when editing the affected code. The development guide
describes headless widgets, pixel baselines and optional coverage.
Run `cargo test -p riina-ui --test headless_visual --locked` on Windows for a
standalone software-rendered comparison of player and Settings pixels.

## Attribution and publishing

Use the configured GitHub account identity for project commits, releases, and
other published actions. Project responsibility belongs to the publishing
account; do not present any one person as the sole developer. Do not name or
attribute project work to coding agents, assistants, automation tools, or models
in repository files, commit messages, trailers, release notes, or contributor
lists. Let the GitHub contributor record reflect the people who contribute as
the project evolves. Do not rewrite published history unless the user explicitly
requests it.

### Contributor record

Keep contributor documentation inclusive and account-based. Do not add a
contributors section or contributor-graph link to the README unless requested.
Never describe a single person as the sole developer or name automated coding
tools as contributors.

Keep incremental development and commits local. Publish public GitHub updates
only at substantial verified milestones or when the user explicitly requests it.
Use semantic versioning: advance the patch digit for noticeable milestones and
the minor digit for major milestones. The current source version is 0.6.1, selected explicitly for this release.

## Builds and verification

Build on Windows 11 x64 with Rust 1.99.0 (edition 2024) and MSVC build tools:
`cargo build --workspace --locked`, `cargo run -p riina --locked -- <media>`.
Verify `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`,
`cargo test --workspace --locked`. Native tests require the pinned DLL.
Use `cargo xtask check --fast` for local iteration and `cargo xtask check` for
the full source gate. Run `cargo xtask native` separately for the null-output
engine suite.
Never report an unrun GUI/HDR test as passed. Keep implementation and verification separate.

### GUI sessions and capture

After each GUI feature test, close the Riina instance used and confirm no Riina
window or process remains before rebuilding or testing another version. This avoids
stale builds remaining open and slowing later development. If normal shutdown fails,
end only the exact Riina process started for that test.
For playback-surface, clipping, black-patch, flashing, or compositor reports, capture
the full virtual desktop with `scripts/capture-windows-desktop.ps1`; an app-window
crop cannot show screen-fixed artifacts or the surfaces behind Riina. Check the
returned width and height, inspect the full image, and reject captures whose
non-black probes fail. Use window-only captures for control detail after the desktop
context is established, and do not publish raw desktop captures containing unrelated
private content. Put short video fixtures in an isolated temporary folder and verify
the active filename, playback state, and selected panel immediately before capture;
neighboring audio fixtures can auto-advance into Music Mode and make a black video
canvas look like a playback-surface failure.
When diagnosing a screen-fixed rectangle or black patch, compare full-desktop
captures before launch and after the exact Riina process exits. Treat a surface
that persists without Riina as external; record any visible owner/title before
changing player composition or geometry.
After staging asset changes, run `python scripts/check-assets.py --staged` before
publishing. Provenance hashes must match Git's canonical bytes, not local CRLF files.

### Release verification

The repository's license choice is settled: original Riina source is MIT and
the combined application package is GPLv3. Before publishing a native binary,
verify the exact package, notices, corresponding source, and playback checks.

### Checks in flight

Never spend development time waiting on a long-running local build, test suite, or CI
job. Launch long checks without blocking, then immediately continue with the next
independent implementation, interface-parity, audit, or release task while they run.
Keep a short list of the checks in flight and the code they cover. Check a result only
when it can change the next action, when dependent work is ready, or before reporting
verification; do not poll repeatedly or let a running check pause development. If a
check fails, inspect the failure, fix it, and resume independent work while any rerun
is in flight. Do not start duplicate builds or CI runs just to get another status update.

## Build storage and native artifact reuse

Monitor free space before large build batches and at release wrap-up. Measure
generated files in each Riina Cargo output directory, including `target/`,
custom `CARGO_TARGET_DIR` locations, and WSL and cross-build caches. When a
directory exceeds **50 GiB**, confirm that no build, check, or application is
using it, then prune generated files until the total is at most **35 GiB**.
Start with stale incremental files and obsolete build and test binaries. Keep
incremental compilation enabled and preserve reusable native engines, current
release packages, logs, test evidence, and the shared Cargo download caches.

After large build batches and at release wrap-up, delete superseded development
and test binaries above **50 MiB per file**, largest first, in every Riina output
directory listed above. Apply this cutoff even when the directory is under
50 GiB. If the directory exceeds 50 GiB, prune smaller stale outputs as needed
to reach the 35 GiB target. The per-file cutoff covers large debug and UI test
executables while keeping smaller test binaries available for routine reuse.
Include executables without a filename extension and shared libraries built by
the project. Treat a binary as superseded only when it has a successful
replacement for the same component or test suite, platform target, profile,
and feature set, or its configuration has been retired.
Delete disposable binary copies above the same threshold from dedicated Riina
test directories once their checks finish. Before deleting, verify that each path
resolves inside the intended Riina output or test directory and that no build,
check, or application is using the file. Keep the latest successful binaries
for each active configuration and any retained for release verification or
test evidence. Report the space reclaimed on each affected drive or filesystem.
Deleting one of several hard links to a binary does not reclaim its file data.

For release workflows, reuse a successful native-engine artifact from an earlier
run when the workflow supports it, to avoid repeating multi-hour native builds.
Verify the artifact is successful and matches the exact native source revisions,
patches, build scripts, target architecture, and package provenance for the
candidate; never reuse an artifact with a mismatched or unverifiable build
identity. Do not duplicate full native or vendored Rust source trees in release
assets. Keep source access clear through the immutable Riina release tag,
Cargo.lock, pinned native repository/revision manifest, public upstream sources,
and build instructions alongside the binary.

## Product direction and priorities

Current product direction: riina is a Rust IINA reimplementation. Windows 11 x64
remains the current supported target. The user has made full macOS-version parity
an active goal now, alongside continued portable architecture work; do not claim
macOS support until the full app, playback, rendering and lifecycle are built and
verified there. Pixel-perfect interface parity and full behavioral/feature parity
with IINA v1.5.0 are acceptance goals. Preserve its elegant interface; do not
substitute a redesign.
The requested extension is opt-in volume boost up to 200%; the default volume
range remains 0–100%. Default behavior and appearance target exact IINA parity. No Vim
controls are requested. Historical wiina evidence remains under its original name.

Current user priority: implement the fully missing IINA behaviors first, then
make the interface visually indistinguishable from the pinned macOS version step
by step. Use actual captured Windows and pinned macOS reference surfaces for the
visual phase. Keep the complete interface scope; do not treat a few corrected
controls or source dimensions as proof of full pixel parity.

Project maturity: Riina is an established, functioning media-player application
beyond its initial feasibility milestones, with real Windows playback, extensive
player/settings workflows and regression coverage. Full IINA behavior and visual
parity remain active acceptance goals; describe current evidence and gaps precisely.

Develop macOS/Linux application ports alongside Windows work now. Shared feature
changes must preserve portable boundaries. Require full application builds and
playback/lifecycle evidence before declaring either port supported; library-only
CI is insufficient.
