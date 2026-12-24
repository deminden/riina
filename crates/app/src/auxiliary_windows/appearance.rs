//! Windows around the player share its light or dark appearance, also while they are open.
use crate::PlayerWindow;
use slint::ComponentHandle;
use std::cell::{Cell, RefCell};

pub(crate) trait Themed: ComponentHandle + 'static {
    fn show_dark(&self, dark: bool);
}

macro_rules! themed {
    ($($window:ty),* $(,)?) => {$(
        impl Themed for $window {
            fn show_dark(&self, dark: bool) {
                self.set_dark_theme(dark);
            }
        }
    )*};
}

themed!(
    crate::AboutWindow,
    crate::LogViewerWindow,
    crate::MediaInspectorWindow,
    crate::OnlineSubtitlesWindow,
    crate::PlaybackHistoryWindow,
);

/// Applies the appearance, or reports that its window is gone.
type Follower = Box<dyn Fn(bool) -> bool>;

thread_local! {
    /// The last player's appearance outlives it, for windows opened from the welcome window.
    static DARK: Cell<bool> = const { Cell::new(true) };
    static FOLLOWERS: RefCell<Vec<Follower>> = const { RefCell::new(Vec::new()) };
}

/// Call once for each window; it follows later changes for as long as it exists.
pub(crate) fn follow_player<W: Themed>(window: &W) {
    window.show_dark(DARK.get());
    let weak = window.as_weak();
    let follower = Box::new(move |dark| {
        let window = weak.upgrade();
        if let Some(window) = &window {
            window.show_dark(dark);
        }
        window.is_some()
    });
    FOLLOWERS.with_borrow_mut(|followers| followers.push(follower));
}

/// Every player uses the same preference, so a change in one is a change for all.
pub(crate) fn set_player_theme(app: &PlayerWindow, dark: bool) {
    app.appearance().set_dark_theme(dark);
    DARK.set(dark);
    FOLLOWERS.with_borrow_mut(|followers| followers.retain(|follow| follow(dark)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_windows_change_with_the_player_and_later_ones_start_alike() {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new().unwrap();
        set_player_theme(&app, false);
        let history = crate::PlaybackHistoryWindow::new().unwrap();
        follow_player(&history);
        assert!(!history.get_dark_theme());
        set_player_theme(&app, true);
        assert!(app.appearance().get_dark_theme() && history.get_dark_theme());

        drop(history);
        set_player_theme(&app, false);
        assert!(FOLLOWERS.with_borrow(Vec::is_empty));
        let logs = crate::LogViewerWindow::new().unwrap();
        follow_player(&logs);
        assert!(!logs.get_dark_theme());
    }
}
