use super::*;
use crate::player_ui::profile_playback::tests::attach;
use riina_core::control_preferences::{MouseAction, SeekType};
use riina_ui::InputControlSettings;
use slint::ComponentHandle;

#[test]
fn saved_control_edits_reach_open_players_and_preserve_unrelated_form_values()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let directory = riina_test_support::TempDir::new("profile-controls")?;
    let path = directory.path().join("shared.json");
    let other_path = directory.path().join("independent.json");
    let profiles = Rc::new(ProfilePlayback::default());
    let (source_app, _, source_model, source, _) = attach(&profiles, &path)?;
    let (peer, peer_worker, peer_model, _peer_binding, form) = attach(&profiles, &path)?;
    let (other, _, other_model, _other_binding, _) = attach(&profiles, &other_path)?;

    form.global::<InputControlSettings>()
        .set_control_speed_sensitivity(4);
    let initial = source_model.snapshot();
    let mut edited = initial.clone();
    edited.controls.double_click_action = MouseAction::AbLoop;
    edited.controls.seek_type = SeekType::Exact;
    edited.controls.disable_volume_slider_scrolling = true;
    let new = edited.controls.clone();
    source_model.save(edited)?;
    control_preferences::install_player(&source_app, &new);
    let edit = ControlEdit::between(&initial.controls, &new).ok_or("Missing Control edit")?;
    source.publish_controls(&edit);

    assert_eq!(peer_model.snapshot().controls, new);
    assert_eq!(control_preferences::current_player(&peer)?, new);
    let form = control_preferences::current_window(&form)?;
    assert_eq!(form.double_click_action, MouseAction::AbLoop);
    assert_eq!(form.seek_type, SeekType::Exact);
    assert!(form.disable_volume_slider_scrolling);
    assert_eq!(form.speed_sensitivity, 4);
    assert_eq!(other_model.snapshot().controls, initial.controls);
    assert_eq!(
        control_preferences::current_player(&other)?,
        initial.controls
    );
    assert!(matches!(
        peer_worker.commands.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Empty)
    ));
    Ok(())
}
