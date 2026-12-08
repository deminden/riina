//! Keep input ownership and native metadata with the player that received them.
use crate::{
    platform,
    plugin_runtime::input::{Arguments, Kind},
};
use riina_ui::PlayerPluginPointerPhase;
use slint::winit_030::winit::event::{ElementState, MouseButton, WindowEvent};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

const CODES: [&str; 3] = ["*mouse", "*rightMouse", "*otherMouse"];

#[derive(Clone, Default)]
pub(in crate::player::player_ui) struct PointerInput(Rc<RefCell<InputState>>);

impl PointerInput {
    pub(in crate::player::player_ui) fn observe(
        &self,
        window: &slint::Window,
        event: &WindowEvent,
    ) {
        #[cfg(target_os = "macos")]
        {
            // Slint routes the key after this filter. A key diverted to another
            // control must not provide the coordinates for a later event.
            self.0.borrow_mut().native_key = match event {
                WindowEvent::KeyboardInput {
                    event,
                    is_synthetic: false,
                    ..
                } => platform::native_key_position(window, event).map(|point| (event.state, point)),
                _ => None,
            };
        }
        match event {
            WindowEvent::CursorMoved { .. } => {
                let sample = platform::native_mouse_details(window, event);
                self.0.borrow_mut().note_motion(sample);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let sample = platform::native_mouse_details(window, event);
                self.0.borrow_mut().note_button(*state, *button, sample);
            }
            WindowEvent::Focused(false) => self.reset(),
            _ => {}
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn take_key_position(&self, released: bool) -> Option<(f32, f32)> {
        let (state, point) = self.0.borrow_mut().native_key.take()?;
        (released == (state == ElementState::Released)).then_some(point)
    }

    pub(super) fn reset(&self) {
        *self.0.borrow_mut() = InputState::default();
    }

    pub(super) fn event(
        &self,
        phase: PlayerPluginPointerPhase,
        code: &str,
        position: (f32, f32),
        recognized_clicks: i32,
        window: &slint::Window,
    ) -> Option<PointerEvent> {
        let mut state = self.0.borrow_mut();
        if phase == PlayerPluginPointerPhase::Down {
            state.click_interval = Some(riina_ui::double_click_interval(window));
        }
        state.event(phase, code, position, recognized_clicks)
    }
}

/// A plugin pointer event ready for dispatch.
pub(super) struct PointerEvent {
    pub(super) kind: Kind,
    pub(super) code: &'static str,
    pub(super) arguments: Arguments,
}

#[derive(Default)]
struct InputState {
    #[cfg(target_os = "macos")]
    native_key: Option<(ElementState, (f32, f32))>,
    buttons: [Button; 3],
    position: Option<(f32, f32)>,
    // Slint can deliver a buffered move just before the following button event.
    native_motion: Option<platform::NativeMouseEvent>,
    native_button: Option<(ElementState, platform::NativeMouseEvent)>,
    pending_release: Option<usize>,
    click_interval: Option<Duration>,
}

#[derive(Default)]
struct Button {
    last_down: Option<(Instant, (f32, f32))>,
    clicks: u32,
    pressed: bool,
}

impl InputState {
    fn note_motion(&mut self, sample: Option<platform::NativeMouseEvent>) {
        self.retire_release();
        self.native_motion = sample;
    }

    fn note_button(
        &mut self,
        state: ElementState,
        button: MouseButton,
        sample: Option<platform::NativeMouseEvent>,
    ) {
        self.retire_release();
        self.native_button = sample.map(|sample| (state, sample));
        self.pending_release = (!state.is_pressed()).then(|| button_index(button));
    }

    fn retire_release(&mut self) {
        // A control can consume the release before the video surface sees it.
        // Wait until the next native pointer event so a buffered final drag can run.
        if let Some(index) = self.pending_release.take() {
            self.buttons[index].pressed = false;
        }
    }

    fn event(
        &mut self,
        phase: PlayerPluginPointerPhase,
        code: &str,
        position: (f32, f32),
        recognized_clicks: i32,
    ) -> Option<PointerEvent> {
        let moved = self.position.replace(position) != Some(position);
        match phase {
            PlayerPluginPointerPhase::Cancel => {
                *self = Self::default();
                None
            }
            PlayerPluginPointerPhase::Move => self.motion(position, moved),
            PlayerPluginPointerPhase::Down | PlayerPluginPointerPhase::Up => {
                self.button(phase, code, position, recognized_clicks)
            }
        }
    }

    fn button(
        &mut self,
        phase: PlayerPluginPointerPhase,
        code: &str,
        position: (f32, f32),
        recognized_clicks: i32,
    ) -> Option<PointerEvent> {
        let native = self.native_button.take();
        self.native_motion = None;
        let index = CODES.iter().position(|key| *key == code)?;
        let pressed = phase == PlayerPluginPointerPhase::Down;
        let native = native.and_then(|(state, sample)| {
            (state.is_pressed() == pressed && sample.button.map(button_index) == Some(index))
                .then_some(sample)
        });
        let native_clicks = native
            .and_then(|sample| sample.click_count)
            .filter(|&count| count != 0);
        let button = &mut self.buttons[index];
        let (kind, clicks) = if pressed {
            let interval = self.click_interval.unwrap_or(Duration::from_millis(500));
            button.press(position, native_clicks, interval);
            (Kind::MouseDown, button.clicks)
        } else {
            if self.pending_release == Some(index) {
                self.pending_release = None;
            }
            let recognized = u32::try_from(recognized_clicks).unwrap_or_default().max(1);
            let pressed = std::mem::take(&mut button.pressed);
            let fallback = if pressed {
                button.clicks.max(recognized)
            } else {
                recognized
            };
            (Kind::MouseUp, native_clicks.unwrap_or(fallback))
        };
        Some(PointerEvent {
            kind,
            code: CODES[index],
            arguments: arguments(position, clicks, native),
        })
    }

    fn motion(&mut self, position: (f32, f32), moved: bool) -> Option<PointerEvent> {
        let native = self.native_motion.take();
        let index = if let Some(sample) = native {
            button_index(sample.button?)
        } else {
            if !moved {
                return None;
            }
            self.buttons
                .iter()
                .enumerate()
                .filter(|(_, button)| button.pressed)
                .max_by_key(|(_, button)| button.last_down.map(|(time, _)| time))?
                .0
        };
        let button = &self.buttons[index];
        button.pressed.then(|| PointerEvent {
            kind: Kind::MouseDrag,
            code: CODES[index],
            arguments: arguments(position, button.clicks, native),
        })
    }
}

impl Button {
    fn press(&mut self, position: (f32, f32), native_clicks: Option<u32>, interval: Duration) {
        let now = Instant::now();
        self.clicks = native_clicks.unwrap_or_else(|| {
            let nearby_click = self.last_down.is_some_and(|(previous, (x, y))| {
                now.duration_since(previous) <= interval
                    && (position.0 - x).abs() <= 4.0
                    && (position.1 - y).abs() <= 4.0
            });
            if nearby_click {
                self.clicks.saturating_add(1)
            } else {
                1
            }
        });
        self.last_down = Some((now, position));
        self.pressed = true;
    }
}

fn button_index(button: MouseButton) -> usize {
    match button {
        MouseButton::Left => 0,
        MouseButton::Right => 1,
        _ => 2,
    }
}

fn arguments(
    position: (f32, f32),
    click_count: u32,
    native: Option<platform::NativeMouseEvent>,
) -> Arguments {
    let ((x, y), pressure) = native.map_or((position, 0.0), |sample| {
        (sample.window_position, sample.pressure)
    });
    Arguments::Mouse {
        x,
        y,
        click_count,
        pressure,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PlayerPluginPointerPhase::{Cancel, Down, Move, Up};

    fn sample(
        button: Option<MouseButton>,
        clicks: Option<u32>,
        pressure: f32,
    ) -> platform::NativeMouseEvent {
        platform::NativeMouseEvent {
            button,
            click_count: clicks,
            pressure,
            window_position: (52.5, 461.0),
        }
    }

    fn payload(event: Option<PointerEvent>, kind: Kind, code: &str) -> serde_json::Value {
        let PointerEvent {
            kind: actual,
            code: button,
            arguments,
        } = event.unwrap();
        assert_eq!((actual, button), (kind, code));
        serde_json::to_value(arguments).unwrap()
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn each_native_key_position_belongs_to_one_matching_callback() {
        let input = PointerInput::default();
        input.0.borrow_mut().native_key = Some((ElementState::Pressed, (14.0, 27.0)));
        assert_eq!(input.take_key_position(false), Some((14.0, 27.0)));
        assert_eq!(input.take_key_position(false), None);

        input.0.borrow_mut().native_key = Some((ElementState::Released, (17.0, 24.0)));
        assert_eq!(input.take_key_position(false), None);
        assert_eq!(input.take_key_position(true), None);

        input.0.borrow_mut().native_key = Some((ElementState::Released, (17.0, 24.0)));
        input.reset();
        assert_eq!(input.take_key_position(true), None);
    }

    #[test]
    fn native_motion_and_button_metadata_stay_with_their_own_event() {
        let mut input = InputState {
            native_button: Some((
                ElementState::Pressed,
                sample(Some(MouseButton::Left), Some(3), 0.25),
            )),
            ..InputState::default()
        };
        let position = (51.0, 459.0);
        let press = payload(
            input.event(Down, CODES[0], position, 0),
            Kind::MouseDown,
            CODES[0],
        );
        assert_eq!(
            press,
            serde_json::json!({"x":52.5, "y":461.0, "clickCount":3, "pressure":0.25})
        );
        input.event(Down, CODES[1], position, 0);

        input.native_motion = Some(sample(Some(MouseButton::Left), None, 0.625));
        input.native_button = Some((
            ElementState::Released,
            sample(Some(MouseButton::Right), Some(2), 0.125),
        ));
        let drag = payload(
            input.event(Move, CODES[2], position, 0),
            Kind::MouseDrag,
            CODES[0],
        );
        assert_eq!(drag["pressure"], 0.625);
        assert_eq!(drag["clickCount"], 3);
        let release = payload(
            input.event(Up, CODES[1], position, 1),
            Kind::MouseUp,
            CODES[1],
        );
        assert_eq!(release["pressure"], 0.125);
        assert_eq!(release["clickCount"], 2);

        input.native_motion = Some(sample(None, None, 0.0));
        assert!(input.event(Move, CODES[2], (55.0, 459.0), 0).is_none());
        input.native_motion = Some(sample(Some(MouseButton::Right), None, 0.5));
        assert!(input.event(Move, CODES[2], (56.0, 459.0), 0).is_none());
    }

    #[test]
    fn cancellation_and_unmatched_native_samples_preserve_portable_input() {
        let mut input = InputState {
            native_button: Some((
                ElementState::Pressed,
                sample(Some(MouseButton::Left), Some(3), 0.5),
            )),
            ..InputState::default()
        };
        let position = (35.0, 40.0);
        input.event(Down, CODES[0], position, 0);
        let release = payload(
            input.event(Up, CODES[0], position, 1),
            Kind::MouseUp,
            CODES[0],
        );
        assert_eq!(release["clickCount"], 3);
        assert_eq!(release["pressure"], 0.0);

        input.event(Cancel, "", position, 0);
        input.native_button = Some((
            ElementState::Pressed,
            sample(Some(MouseButton::Right), Some(4), 0.5),
        ));
        let press = payload(
            input.event(Down, CODES[0], position, 0),
            Kind::MouseDown,
            CODES[0],
        );
        assert_eq!(
            press,
            serde_json::json!({"x":35.0, "y":40.0, "clickCount":1, "pressure":0.0})
        );
        assert!(input.event(Move, CODES[2], position, 0).is_none());
        assert!(input.event(Move, CODES[2], (36.0, 40.0), 0).is_some());
        input.event(Cancel, "", position, 0);
        assert!(input.event(Move, CODES[2], (37.0, 40.0), 0).is_none());
    }

    #[test]
    fn release_outside_the_video_retires_only_its_gesture_after_the_buffered_move() {
        let mut input = InputState::default();
        input.event(Down, CODES[0], (10.0, 10.0), 0);
        input.note_motion(Some(sample(Some(MouseButton::Left), None, 0.5)));
        input.note_button(ElementState::Released, MouseButton::Left, None);
        assert_eq!(
            payload(
                input.event(Move, "", (11.0, 10.0), 0),
                Kind::MouseDrag,
                CODES[0]
            )["pressure"],
            0.5
        );
        input.note_button(ElementState::Pressed, MouseButton::Right, None);
        input.event(Down, CODES[1], (15.0, 10.0), 0);
        input.note_motion(None);
        assert_eq!(
            input
                .event(Move, "", (16.0, 10.0), 0)
                .map(|event| (event.kind, event.code)),
            Some((Kind::MouseDrag, CODES[1]))
        );
        input.note_button(ElementState::Released, MouseButton::Right, None);
        input.note_motion(None);
        assert!(input.event(Move, "", (17.0, 10.0), 0).is_none());
    }
}
