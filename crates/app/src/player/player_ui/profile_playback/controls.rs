use super::{PlayerPreferences, ProfilePlayback, ProfilePlaybackBinding};
use crate::control_preferences::{self, ControlEdit};
use riina_core::control_preferences::Settings;
use std::{path::Path, rc::Rc};

impl ProfilePlaybackBinding {
    pub(crate) fn publish_controls(&self, edit: &ControlEdit) {
        self.profile.publish_controls(
            self.player.context.preferences_path(),
            Some(&self.player),
            edit,
        );
    }
}

impl ProfilePlayback {
    #[cfg(target_os = "macos")]
    pub(in super::super) fn adopt_application_controls(&self, path: &Path, edit: &ControlEdit) {
        self.publish_controls(path, None, edit);
    }

    fn publish_controls(
        &self,
        path: &Path,
        source: Option<&Rc<PlayerPreferences>>,
        edit: &ControlEdit,
    ) {
        self.for_each_player(path, |player, app| {
            if source.is_some_and(|source| Rc::ptr_eq(source, player)) {
                return;
            }
            let model = player.context.preferences();
            model.adopt_committed(|saved| edit.adopt(&mut saved.controls));
            model.write_player::<Settings>(app);
            if let Some(form) = player.form.borrow().upgrade()
                && let Ok(mut selection) = control_preferences::current_window(&form)
            {
                edit.adopt(&mut selection);
                control_preferences::install_window(&form, &selection);
            }
        });
    }
}

#[cfg(test)]
mod tests;
