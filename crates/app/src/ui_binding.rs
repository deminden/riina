//! One way to register a Slint callback: clone the handles it needs, keep
//! only a weak reference to the window, and run the action while the window
//! still exists.
//!
//! Every form registers `$callback` on `$target`, which is a window or one of
//! its globals (for example `app.menu_actions()`):
//!
//! - `bind!(context, target, on_x, |ctx, args…| body)` clones a feature
//!   context into the closure.
//! - `bind!(context, target, on_x, command)` marks user activity and sends
//!   `command` through the player context.
//! - `bind!(context, target, on_x, command(|args…| command))` does the same
//!   with a command made from the callback's arguments.
//! - `bind!(context, target, on_x, upgrade(|ctx, app, args…| body))` also
//!   upgrades the context's window and does nothing once it has closed.
//! - `bind!(window(app), target, on_x, [handles…], |app, args…| body)` holds a
//!   weak `app`, clones each listed handle, and does nothing once the window
//!   has closed.
//! - Adding `, default(value)` after the body returns `value` from a callback
//!   that has a result once the window has closed.
macro_rules! bind {
    (
        window($window:expr), $target:expr, $callback:ident, [$($handle:ident),* $(,)?],
        |$app:ident $(, $argument:pat_param)*| $body:expr, default($default:expr) $(,)?
    ) => {{
        let weak = {
            use ::slint::ComponentHandle as _;
            ($window).as_weak()
        };
        $(let $handle = $handle.clone();)*
        ($target).$callback(move |$($argument),*| {
            let Some($app) = weak.upgrade() else { return $default };
            $body
        });
    }};
    (
        window($window:expr), $target:expr, $callback:ident, [$($handle:ident),* $(,)?],
        |$app:ident $(, $argument:pat_param)*| $body:expr $(,)?
    ) => {{
        let weak = {
            use ::slint::ComponentHandle as _;
            ($window).as_weak()
        };
        $(let $handle = $handle.clone();)*
        ($target).$callback(move |$($argument),*| {
            let Some($app) = weak.upgrade() else { return };
            $body
        });
    }};
    (
        $context:expr, $target:expr, $callback:ident,
        upgrade(|$ctx:ident, $app:ident $(, $argument:pat_param)*| $body:expr) $(,)?
    ) => {{
        let $ctx = $context.clone();
        ($target).$callback(move |$($argument),*| {
            let Some($app) = $ctx.app() else { return };
            $body
        });
    }};
    (
        $context:expr, $target:expr, $callback:ident,
        command(|$($argument:ident),+| $command:expr) $(,)?
    ) => {
        $crate::ui_binding::bind!($context, $target, $callback, |ctx, $($argument),+| {
            ctx.activity();
            ctx.send($command);
        })
    };
    ($context:expr, $target:expr, $callback:ident, |$ctx:ident $(, $argument:ident)*| $body:expr $(,)?) => {{
        let $ctx = $context.clone();
        ($target).$callback(move |$($argument),*| $body);
    }};
    ($context:expr, $target:expr, $callback:ident, $command:expr $(,)?) => {
        $crate::ui_binding::bind!($context, $target, $callback, |ctx| {
            ctx.activity();
            ctx.send($command);
        })
    };
}

pub(crate) use bind;
