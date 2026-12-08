//! Geometry and lifetime policy for the screenshot accessory.
use riina_core::{Phase, Playback};

pub(crate) fn should_clear(state: &Playback, displayed: Option<&Playback>) -> bool {
    displayed.is_none_or(|old| old.generation != state.generation)
        || matches!(state.phase, Phase::Loading | Phase::Stopped | Phase::Failed)
}

pub(crate) fn preview_size(width: u32, height: u32) -> slint::LogicalSize {
    if width == 0 || height == 0 {
        return slint::LogicalSize::new(300.0, 200.0);
    }
    let scale = (300.0 / width as f32).min(200.0 / height as f32);
    slint::LogicalSize::new(width as f32 * scale, height as f32 * scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captures_coalesce_without_replaying_failed_or_replaced_sources() {
        let displayed = Playback {
            phase: Phase::Playing,
            generation: 1,
            ..Default::default()
        };
        let mut state = displayed.clone();
        state
            .notices
            .push(riina_core::NoticeSeverity::Error, "capture failed".into());
        assert!(!should_clear(&state, Some(&displayed)));
        state.phase = Phase::Stopped;
        assert!(should_clear(&state, Some(&displayed)));
        state.phase = Phase::Playing;
        state.generation += 1;
        assert!(should_clear(&state, Some(&displayed)));
    }

    #[test]
    fn preview_preserves_aspect_and_fills_reference_bounds() {
        assert_eq!(preview_size(96, 64), slint::LogicalSize::new(300.0, 200.0));
        assert_eq!(
            preview_size(1920, 1080),
            slint::LogicalSize::new(300.0, 168.75)
        );
        assert_eq!(
            preview_size(100, 200),
            slint::LogicalSize::new(100.0, 200.0)
        );
        assert_eq!(preview_size(0, 10), slint::LogicalSize::new(300.0, 200.0));
    }

    #[test]
    fn narrow_preview_keeps_translated_capture_actions_in_the_viewport()
    -> Result<(), Box<dyn std::error::Error>> {
        use i_slint_backend_testing::ElementHandle;

        use slint::{ComponentHandle, LogicalSize};
        use std::{cell::Cell, rc::Rc};

        i_slint_backend_testing::init_no_event_loop();
        let app = crate::PlayerWindow::new()?;
        app.set_loaded(true);
        app.set_show_player_title_row(false);
        app.window().set_size(LogicalSize::new(220.0, 190.0));
        app.show()?;

        let osd = app.osd_state();
        osd.set_screenshot_preview_path("capture.png".into());
        osd.set_screenshot_preview_width(300.0);
        osd.set_screenshot_preview_height(169.0);
        osd.set_screenshot_preview_visible(true);
        let invoked = Rc::new(Cell::new(None));
        let target = invoked.clone();
        app.on_screenshot_preview_action(move |action| target.set(Some(action)));
        for (locale, captions) in [
            ("ru", ["УДАЛИТЬ", "ИЗМЕНИТЬ", "ПОКАЗАТЬ"]),
            ("ar", ["حذف", "تحرير", "إظهار"]),
        ] {
            slint::select_bundled_translation(locale)?;
            for (index, label) in (0..).zip(captions) {
                let button = ElementHandle::find_by_accessible_label(&app, label)
                    .next()
                    .ok_or("Missing capture action")?;
                let origin = button.absolute_position();
                let size = button.size();
                assert!(origin.x >= 0.0 && origin.y >= 0.0);
                assert!(origin.x + size.width <= 220.0 && origin.y + size.height <= 190.0);
                button.invoke_accessible_default_action();
                assert_eq!(invoked.take(), Some(index));
            }
        }
        slint::select_bundled_translation("en")?;
        app.hide()?;
        Ok(())
    }
}
