# Add a platform service

Give each service its own module under `crates/app/src/platform/`. Portable logic
stays in that module, while each operating system's implementation lives in a
private `native` module, selected once:

```rust
// crates/app/src/platform/window_placement.rs
#[cfg_attr(target_os = "windows", path = "window_placement/windows.rs")]
#[cfg_attr(target_os = "macos", path = "window_placement/macos.rs")]
#[cfg_attr(target_os = "linux", path = "window_placement/linux.rs")]
mod native;
pub(crate) use native::{center_auxiliary_window, hide_application, window_work_area};
```

Every OS file defines the same names, so a missing implementation is a compile
error on that target. Function bodies contain no conditional compilation.
`platform/mod.rs` only declares modules and re-exports their names:

```rust
mod window_placement;
pub(crate) use window_placement::{center_player_window, hide_application, show_window};
```

Keep native types, thread requirements and handle ownership inside the OS file.
Reach the existing adapters through `crate::platform::windows`,
`crate::platform::macos` or `crate::platform::unix`, which are visible anywhere
under `platform/`. Include a `SAFETY` comment at each native call site.

## A service one platform does not provide

Write a real function in the other OS files. Give it a one-line doc comment
saying that the service is not provided there:

```rust
/// Monitor work areas are not read on this platform.
pub(crate) fn window_work_area(
    _window: &slint::Window,
) -> Option<riina_core::window_resize::ScreenRect> {
    None
}
```

For a service that performs an explicit user action, return
`PlatformError` instead, so the caller can report it. Do not leave
`#[cfg(not(target_os = "…"))] let _ = argument;` fallbacks in shared functions.

When only one OS ever calls a function, gate its re-export with the same
condition as its caller, for example
`#[cfg(target_os = "windows")] pub(crate) use native::player_window_center;`.

## Add a capability

When shared code needs to know a fact about the platform, such as a name, a
modifier key or whether a feature exists, add a field to `Capabilities` in
`platform/capabilities.rs` with a doc comment. Then set its value in
`capabilities/windows.rs`, `capabilities/macos.rs` and `capabilities/linux.rs`.
Read it with `crate::platform::capabilities().field`. `capabilities()` is a
`const fn`, so `const fn` code can read it too.

Do not write `cfg!(target_os = …)` outside `platform/`. Tests that expect
different values per OS take them from `capabilities()`, so one test body
serves every target.

Markup reads the platform from the exported Slint global `Platform`
(`Platform.macos`, `Platform.windows`). Each window sets it once from
`capabilities().platform`. Components read the global; they do not
declare their own `platform-*` properties.

## Verify

Run `cargo xtask check --targets` after changing anything under `platform/`.
From Windows it lints the Apple targets; the Linux target is linted in CI.
Verify native behaviour with the platform-specific procedure in
[Verification](../verification.md).
