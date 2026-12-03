//! Own the active input profile and the MediaPlayer target refresh delay.
use super::key_actions::preferred_system_skip_interval;
use crate::key_binding_preferences::Bindings;
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

const CONTROL_CENTER_REFRESH: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::platform) struct Intervals {
    pub(in crate::platform) forward: Option<f64>,
    pub(in crate::platform) backward: Option<f64>,
}

pub(in crate::platform) struct Profile {
    name: String,
    bindings: Rc<Bindings>,
    intervals: Intervals,
}

impl Profile {
    pub(super) fn new(name: &str, bindings: Rc<Bindings>) -> Self {
        Self {
            name: name.into(),
            intervals: Intervals {
                forward: preferred_system_skip_interval(bindings.get("FORWARD")),
                backward: preferred_system_skip_interval(bindings.get("REWIND")),
            },
            bindings,
        }
    }

    fn same_actions(&self, other: &Self) -> bool {
        self.name == other.name
            && (Rc::ptr_eq(&self.bindings, &other.bindings)
                || self.bindings.same_actions(&other.bindings))
    }
}

#[derive(Default)]
pub(in crate::platform) struct Refresh {
    profile: Option<Rc<Profile>>,
    reinstall_at: Option<Instant>,
}

#[derive(Debug, PartialEq)]
pub(in crate::platform) enum Update {
    Keep,
    Retire,
    Disable,
    Install(Intervals),
}

impl Refresh {
    pub(in crate::platform) fn update(
        &mut self,
        requested: Option<Rc<Profile>>,
        now: Instant,
    ) -> Update {
        let previous = std::mem::replace(&mut self.profile, requested);
        match (previous.as_ref(), self.profile.as_ref()) {
            (None, None) => Update::Keep,
            (None, Some(profile)) => Update::Install(profile.intervals),
            (Some(_), None) => {
                self.reinstall_at = None;
                Update::Disable
            }
            (Some(previous), Some(profile))
                if !Rc::ptr_eq(previous, profile) && !previous.same_actions(profile) =>
            {
                // Compact Control Center checks the intervals again after the
                // targets have been absent for the reference refresh delay.
                self.reinstall_at = Some(now + CONTROL_CENTER_REFRESH);
                Update::Retire
            }
            (Some(_), Some(profile)) if self.reinstall_at.is_some_and(|at| now >= at) => {
                self.reinstall_at = None;
                Update::Install(profile.intervals)
            }
            (Some(_), Some(_)) => Update::Keep,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riina_core::key_bindings::{ActionKind, Mapping};

    fn profile(name: &str, seek: &str, play: &str) -> Rc<Profile> {
        let mapping = |key: &str, action: &str| Mapping {
            key: key.into(),
            action: action.into(),
            kind: ActionKind::Mpv,
            comment: None,
        };
        Rc::new(Profile::new(
            name,
            Rc::new(Bindings::new(vec![
                mapping("FORWARD", seek),
                mapping("PLAYONLY", play),
            ])),
        ))
    }

    #[test]
    fn changes_to_the_installed_profile_restart_controls_once_after_the_last_edit() {
        let mut refresh = Refresh::default();
        let start = Instant::now();
        let original = profile("Editing", "seek 22.25 exact", "set pause no");
        let installed = Update::Install(Intervals {
            forward: Some(22.25),
            backward: Some(15.0),
        });
        assert_eq!(refresh.update(Some(original), start), installed);
        let same = profile("Editing", "seek 22.25 exact", "set pause no");
        assert_eq!(refresh.update(Some(same), start), Update::Keep);

        // A transport edit also refreshes the targets when the intervals stay the same.
        let remapped = profile("Editing", "seek 22.25 exact", "cycle mute");
        assert_eq!(refresh.update(Some(remapped), start), Update::Retire);
        let edited = profile("Editing", "seek 7.5 relative", "cycle mute");
        let next_edit = start + Duration::from_millis(500);
        assert_eq!(
            refresh.update(Some(edited.clone()), next_edit),
            Update::Retire
        );
        assert_eq!(
            refresh.update(Some(edited.clone()), start + CONTROL_CENTER_REFRESH),
            Update::Keep
        );
        assert_eq!(
            refresh.update(Some(edited.clone()), next_edit + CONTROL_CENTER_REFRESH),
            Update::Install(Intervals {
                forward: Some(7.5),
                backward: Some(15.0),
            })
        );
        assert_eq!(
            refresh.update(Some(edited), next_edit + CONTROL_CENTER_REFRESH),
            Update::Keep
        );
    }

    #[test]
    fn disabling_controls_drops_a_pending_refresh_and_reenable_installs_current_profile() {
        let mut refresh = Refresh::default();
        let start = Instant::now();
        refresh.update(Some(profile("One", "seek 5", "set pause no")), start);
        let updated = profile("Two", "seek 40 absolute", "set pause no");
        assert_eq!(refresh.update(Some(updated.clone()), start), Update::Retire);
        assert_eq!(refresh.update(None, start), Update::Disable);
        assert_eq!(
            refresh.update(None, start + CONTROL_CENTER_REFRESH),
            Update::Keep
        );
        assert_eq!(
            refresh.update(Some(updated.clone()), start),
            Update::Install(Intervals {
                forward: None,
                backward: Some(15.0),
            })
        );
        assert_eq!(
            refresh.update(Some(updated), start + CONTROL_CENTER_REFRESH),
            Update::Keep
        );
    }
}
