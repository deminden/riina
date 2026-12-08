//! Pending open work acts as a barrier to closing an empty application.

use crate::platform::application_lifecycle::ClosedWindow;

#[derive(Default)]
pub(super) struct WindowLifecycle {
    documents: usize,
    picker: bool,
    deferred_close: Option<ClosedWindow>,
}

/// What can still keep the application open once no player is left.
#[derive(Clone, Copy)]
pub(super) struct Remaining {
    /// Whether an application tool window is still visible.
    pub(super) tools_visible: bool,
    /// Whether this platform keeps an idle menu instead of quitting.
    pub(super) has_idle_menu: bool,
}

pub(super) enum EmptyAction {
    Wait,
    IdleMenu,
    FinishClose(ClosedWindow),
}

impl WindowLifecycle {
    pub(super) fn player_attached(&mut self) {
        self.deferred_close = None;
    }

    pub(super) fn after_last_player_close(
        &mut self,
        remaining: Remaining,
        closed: ClosedWindow,
        player_was_visible: bool,
    ) -> EmptyAction {
        if player_was_visible || !remaining.has_idle_menu {
            self.deferred_close = Some(closed);
        }
        self.after_barrier(remaining)
    }

    pub(super) fn after_barrier(&mut self, remaining: Remaining) -> EmptyAction {
        let Remaining {
            tools_visible,
            has_idle_menu,
        } = remaining;
        if tools_visible || self.opening() {
            EmptyAction::Wait
        } else if let Some(closed) = self.deferred_close.take() {
            EmptyAction::FinishClose(closed)
        } else if !has_idle_menu {
            EmptyAction::FinishClose(ClosedWindow::Retired)
        } else {
            EmptyAction::IdleMenu
        }
    }

    pub(super) fn opening(&self) -> bool {
        self.picker || self.documents != 0
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", test))]
#[derive(Clone, Copy)]
pub(super) enum OpenWork {
    Documents,
    #[cfg(any(target_os = "macos", test))]
    FilePicker,
}

#[cfg(any(target_os = "linux", target_os = "macos", test))]
impl WindowLifecycle {
    pub(super) fn begin_open(&mut self, work: OpenWork) -> bool {
        match work {
            OpenWork::Documents => self.documents += 1,
            #[cfg(any(target_os = "macos", test))]
            OpenWork::FilePicker if self.picker => return false,
            #[cfg(any(target_os = "macos", test))]
            OpenWork::FilePicker => self.picker = true,
        }
        true
    }

    pub(super) fn finish_open(&mut self, work: OpenWork) -> bool {
        match work {
            OpenWork::Documents => self.documents -= 1,
            #[cfg(any(target_os = "macos", test))]
            OpenWork::FilePicker => self.picker = false,
        }
        self.deferred_close.is_some() && !self.opening()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_during_finder_delivery_or_picker_waits_for_all_open_work() {
        let mut lifecycle = WindowLifecycle::default();
        assert!(lifecycle.begin_open(OpenWork::FilePicker));
        assert!(!lifecycle.begin_open(OpenWork::FilePicker));
        assert!(lifecycle.begin_open(OpenWork::Documents));
        assert!(matches!(
            lifecycle.after_last_player_close(
                Remaining {
                    tools_visible: true,
                    has_idle_menu: true
                },
                ClosedWindow::Player,
                true
            ),
            EmptyAction::Wait
        ));
        assert!(matches!(
            lifecycle.after_barrier(Remaining {
                tools_visible: false,
                has_idle_menu: true
            }),
            EmptyAction::Wait
        ));
        assert!(!lifecycle.finish_open(OpenWork::FilePicker));
        assert!(lifecycle.begin_open(OpenWork::Documents));
        assert!(!lifecycle.finish_open(OpenWork::Documents));
        assert!(lifecycle.finish_open(OpenWork::Documents));
        assert!(matches!(
            lifecycle.after_barrier(Remaining {
                tools_visible: false,
                has_idle_menu: true
            }),
            EmptyAction::FinishClose(ClosedWindow::Player)
        ));
        assert!(matches!(
            lifecycle.after_barrier(Remaining {
                tools_visible: false,
                has_idle_menu: true
            }),
            EmptyAction::IdleMenu
        ));
    }

    #[test]
    fn a_replacement_player_retires_the_preceding_deferred_close() {
        let mut lifecycle = WindowLifecycle::default();
        assert!(lifecycle.begin_open(OpenWork::Documents));
        assert!(matches!(
            lifecycle.after_last_player_close(
                Remaining {
                    tools_visible: false,
                    has_idle_menu: true
                },
                ClosedWindow::Player,
                true
            ),
            EmptyAction::Wait
        ));
        lifecycle.player_attached();
        assert!(!lifecycle.finish_open(OpenWork::Documents));
        assert!(matches!(
            lifecycle.after_barrier(Remaining {
                tools_visible: false,
                has_idle_menu: true
            }),
            EmptyAction::IdleMenu
        ));
    }

    #[test]
    fn closing_an_application_tool_without_a_player_returns_to_the_idle_menu() {
        let mut lifecycle = WindowLifecycle::default();
        assert!(matches!(
            lifecycle.after_barrier(Remaining {
                tools_visible: false,
                has_idle_menu: true
            }),
            EmptyAction::IdleMenu
        ));
        assert!(matches!(
            lifecycle.after_barrier(Remaining {
                tools_visible: false,
                has_idle_menu: false
            }),
            EmptyAction::FinishClose(ClosedWindow::Retired)
        ));
        assert!(matches!(
            lifecycle.after_last_player_close(
                Remaining {
                    tools_visible: true,
                    has_idle_menu: true
                },
                ClosedWindow::Player,
                true
            ),
            EmptyAction::Wait
        ));
        assert!(matches!(
            lifecycle.after_barrier(Remaining {
                tools_visible: true,
                has_idle_menu: true
            }),
            EmptyAction::Wait
        ));
        assert!(matches!(
            lifecycle.after_barrier(Remaining {
                tools_visible: false,
                has_idle_menu: true
            }),
            EmptyAction::FinishClose(ClosedWindow::Player)
        ));
    }

    #[test]
    fn a_hidden_player_leaves_the_native_application_open() {
        let mut lifecycle = WindowLifecycle::default();
        assert!(matches!(
            lifecycle.after_last_player_close(
                Remaining {
                    tools_visible: false,
                    has_idle_menu: true
                },
                ClosedWindow::Retired,
                false
            ),
            EmptyAction::IdleMenu
        ));
        assert!(matches!(
            lifecycle.after_last_player_close(
                Remaining {
                    tools_visible: false,
                    has_idle_menu: false
                },
                ClosedWindow::Retired,
                false
            ),
            EmptyAction::FinishClose(ClosedWindow::Retired)
        ));
    }

    #[test]
    fn a_deferred_welcome_close_keeps_its_origin_through_the_last_tool_close() {
        let mut lifecycle = WindowLifecycle::default();
        assert!(matches!(
            lifecycle.after_last_player_close(
                Remaining {
                    tools_visible: true,
                    has_idle_menu: false
                },
                ClosedWindow::Welcome,
                true
            ),
            EmptyAction::Wait
        ));
        assert!(matches!(
            lifecycle.after_barrier(Remaining {
                tools_visible: false,
                has_idle_menu: false
            }),
            EmptyAction::FinishClose(ClosedWindow::Welcome)
        ));
    }
}
