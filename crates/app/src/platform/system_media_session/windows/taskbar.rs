//! Previous, Play or Pause, and Next buttons under the player's taskbar preview.
use super::actions::Action;
use crate::PlayerWindow;
use ::windows::{
    Media::SystemMediaTransportControlsButton as Button,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        },
        UI::{
            HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
            Shell::{
                DefSubclassProc, ITaskbarList3, RemoveWindowSubclass, SetWindowSubclass, THB_FLAGS,
                THB_ICON, THB_TOOLTIP, THBF_DISABLED, THBF_ENABLED, THBF_HIDDEN, THBN_CLICKED,
                THUMBBUTTON, THUMBBUTTONFLAGS, TaskbarList,
            },
            WindowsAndMessaging::{
                CreateIcon, DestroyIcon, HICON, RegisterWindowMessageW, SM_CXSMICON, WM_COMMAND,
            },
        },
    },
    core::w,
};
use riina_ui::{KeyAction, KeyActionText};
use slint::ComponentHandle;
use std::cell::{Cell, RefCell};

/// Clear of the identifiers the player's menu uses.
const FIRST_BUTTON: u32 = 0xE100;
const SUBCLASS: usize = 0x5242_5442;

/// What the buttons offer; nothing when no media is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Transport {
    pub(super) playing: bool,
    pub(super) next: bool,
    pub(super) previous: bool,
}

type Press = Box<dyn Fn(Action)>;

struct State {
    press: RefCell<Press>,
    shown: Cell<Option<Transport>>,
    /// Explorer makes a new, empty taskbar button when it restarts.
    recreated: Cell<bool>,
    created_message: u32,
}

pub(super) struct Buttons {
    hwnd: HWND,
    /// Missing while Explorer is not running.
    taskbar: RefCell<Option<ITaskbarList3>>,
    icons: Icons,
    added: Cell<bool>,
    // The subclass reads this until it is removed.
    state: Box<State>,
}

impl Buttons {
    pub(super) fn attach(hwnd: HWND) -> ::windows::core::Result<Self> {
        let state = Box::new(State {
            press: RefCell::new(Box::new(|_| {})),
            shown: Cell::default(),
            recreated: Cell::default(),
            // SAFETY: the name is a terminated static string.
            created_message: unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) },
        });
        let buttons = Self {
            hwnd,
            taskbar: RefCell::default(),
            icons: Icons::draw(hwnd)?,
            added: Cell::default(),
            state,
        };
        let reference = (&raw const *buttons.state) as usize;
        // SAFETY: the boxed state outlives the subclass, which Drop removes on this thread.
        if !unsafe { SetWindowSubclass(hwnd, Some(on_message), SUBCLASS, reference) }.as_bool() {
            return Err(::windows::core::Error::from_thread());
        }
        Ok(buttons)
    }

    pub(super) fn on_press(&self, press: impl Fn(Action) + 'static) {
        *self.state.press.borrow_mut() = Box::new(press);
    }

    pub(super) fn show(
        &self,
        app: &PlayerWindow,
        transport: Option<Transport>,
    ) -> ::windows::core::Result<()> {
        if self.state.recreated.take() {
            self.added.set(false);
            self.taskbar.take();
        } else if self.state.shown.get() == transport {
            return Ok(());
        }
        self.state.shown.set(transport);
        let mut connection = self.taskbar.borrow_mut();
        if connection.is_none() {
            *connection = connect().ok();
        }
        let Some(taskbar) = connection.as_ref() else {
            // Explorer announces itself once it runs again.
            return Ok(());
        };
        let buttons = self.describe(app, transport);
        // SAFETY: the window and the icons are alive, and the array is only read.
        unsafe {
            if self.added.get() {
                taskbar.ThumbBarUpdateButtons(self.hwnd, &buttons)?;
            } else {
                taskbar.ThumbBarAddButtons(self.hwnd, &buttons)?;
                self.added.set(true);
            }
        }
        Ok(())
    }

    fn describe(&self, app: &PlayerWindow, transport: Option<Transport>) -> [THUMBBUTTON; 3] {
        let text = app.global::<KeyActionText>();
        let now = transport.unwrap_or_default();
        let (toggle, toggle_icon) = if now.playing {
            (KeyAction::Pause, &self.icons.pause)
        } else {
            (KeyAction::Play, &self.icons.play)
        };
        let mut id = FIRST_BUTTON;
        [
            (KeyAction::PreviousItem, &self.icons.previous, now.previous),
            (toggle, toggle_icon, true),
            (KeyAction::NextItem, &self.icons.next, now.next),
        ]
        .map(|(action, icon, enabled)| {
            let mut button = THUMBBUTTON {
                dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
                iId: id,
                hIcon: icon.0,
                dwFlags: button_flags(transport.is_some(), enabled),
                ..Default::default()
            };
            id += 1;
            let tip = text.invoke_describe(action, "".into());
            // The last unit stays zero.
            let room = button.szTip.len() - 1;
            for (unit, letter) in button.szTip[..room].iter_mut().zip(tip.encode_utf16()) {
                *unit = letter;
            }
            button
        })
    }
}

fn connect() -> ::windows::core::Result<ITaskbarList3> {
    // SAFETY: the session calls this on the window's own thread, where COM is
    // initialized, and the new object stays there.
    unsafe {
        let taskbar: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
        taskbar.HrInit()?;
        Ok(taskbar)
    }
}

fn button_flags(media: bool, enabled: bool) -> THUMBBUTTONFLAGS {
    match (media, enabled) {
        (false, _) => THBF_HIDDEN,
        (true, true) => THBF_ENABLED,
        (true, false) => THBF_DISABLED,
    }
}

impl Drop for Buttons {
    fn drop(&mut self) {
        // SAFETY: this thread installed the subclass. If Windows already destroyed
        // the window, the subclass went with it and this does nothing.
        let _ = unsafe { RemoveWindowSubclass(self.hwnd, Some(on_message), SUBCLASS) };
    }
}

fn pressed(state: &State, message: WPARAM) -> Option<Action> {
    let transport = state.shown.get()?;
    let button = (message.0 & 0xffff) as u32;
    Some(Action::Button(match button.checked_sub(FIRST_BUTTON)? {
        0 => Button::Previous,
        1 if transport.playing => Button::Pause,
        1 => Button::Play,
        2 => Button::Next,
        _ => return None,
    }))
}

unsafe extern "system" fn on_message(
    hwnd: HWND,
    message: u32,
    wide: WPARAM,
    long: LPARAM,
    _id: usize,
    state: usize,
) -> LRESULT {
    // SAFETY: Buttons keeps the state until it removes this subclass.
    let state = unsafe { &*(state as *const State) };
    if message == state.created_message && message != 0 {
        state.recreated.set(true);
    }
    if message == WM_COMMAND
        && (wide.0 >> 16) as u32 == THBN_CLICKED
        && let Some(action) = pressed(state, wide)
    {
        (state.press.borrow())(action);
        return LRESULT(0);
    }
    // SAFETY: every other message continues down the window's own chain.
    unsafe { DefSubclassProc(hwnd, message, wide, long) }
}

struct Icon(HICON);

impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: CreateIcon made this handle for us, and the taskbar keeps its own copy.
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

struct Icons {
    previous: Icon,
    play: Icon,
    pause: Icon,
    next: Icon,
}

impl Icons {
    fn draw(hwnd: HWND) -> ::windows::core::Result<Self> {
        // SAFETY: both calls only read metrics of the live window's display.
        let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(hwnd)) }.max(16);
        let level = if light_taskbar() { 0 } else { 255 };
        let make = |shape| icon(size, level, shape);
        Ok(Self {
            previous: make(|x, y| Shape::next(1.0 - x, y))?,
            play: make(Shape::play)?,
            pause: make(Shape::pause)?,
            next: make(Shape::next)?,
        })
    }
}

/// Glyphs on a unit square. Each answers whether a point is inside.
struct Shape;

impl Shape {
    fn triangle(x: f32, y: f32, left: f32, right: f32) -> bool {
        x >= left && x <= right && (y - 0.5).abs() <= 0.36 * (right - x) / (right - left)
    }

    fn play(x: f32, y: f32) -> bool {
        Self::triangle(x, y, 0.24, 0.84)
    }

    fn pause(x: f32, y: f32) -> bool {
        (0.16..=0.84).contains(&y) && ((0.24..=0.42).contains(&x) || (0.58..=0.76).contains(&x))
    }

    fn next(x: f32, y: f32) -> bool {
        Self::triangle(x, y, 0.16, 0.7) || ((0.7..=0.84).contains(&x) && (0.16..=0.84).contains(&y))
    }
}

fn icon(size: i32, level: u8, shape: fn(f32, f32) -> bool) -> ::windows::core::Result<Icon> {
    let color = pixels(size.unsigned_abs(), level, shape);
    // Windows uses the alpha channel, but still requires a mask with word-aligned rows.
    let mask =
        vec![0_u8; size.unsigned_abs().div_ceil(16) as usize * 2 * size.unsigned_abs() as usize];
    // SAFETY: both buffers hold a full image of this size and are only read.
    unsafe { CreateIcon(None, size, size, 1, 32, mask.as_ptr(), color.as_ptr()) }.map(Icon)
}

/// Smooth BGRA pixels of one gray level, with the coverage as alpha.
fn pixels(size: u32, level: u8, shape: fn(f32, f32) -> bool) -> Vec<u8> {
    const SAMPLES: u32 = 4;
    let scale = (size * SAMPLES) as f32;
    let at = |pixel: u32, sample: u32| ((pixel * SAMPLES + sample) as f32 + 0.5) / scale;
    (0..size * size)
        .flat_map(|index| {
            let (column, row) = (index % size, index / size);
            let covered = (0..SAMPLES * SAMPLES)
                .filter(|sample| shape(at(column, sample % SAMPLES), at(row, sample / SAMPLES)))
                .count() as u32;
            let alpha = (covered * 255 / (SAMPLES * SAMPLES)) as u8;
            [level, level, level, alpha]
        })
        .collect()
}

fn light_taskbar() -> bool {
    let mut value = 0_u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the outputs hold one DWORD and its size for the duration of the call.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&raw mut size),
        )
    };
    result.is_ok() && value != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(shown: Option<Transport>) -> State {
        State {
            press: RefCell::new(Box::new(|_| {})),
            shown: Cell::new(shown),
            recreated: Cell::default(),
            created_message: 0,
        }
    }

    #[test]
    fn a_press_means_what_the_button_showed() {
        let press = |shown, button: u32| {
            let message = WPARAM((THBN_CLICKED << 16 | (FIRST_BUTTON + button)) as usize);
            match pressed(&state(shown), message) {
                Some(Action::Button(button)) => Some(button),
                _ => None,
            }
        };
        let paused = Transport::default();
        let playing = Transport {
            playing: true,
            ..paused
        };
        assert_eq!(press(Some(paused), 1), Some(Button::Play));
        assert_eq!(press(Some(playing), 1), Some(Button::Pause));
        assert_eq!(press(Some(paused), 0), Some(Button::Previous));
        assert_eq!(press(Some(paused), 2), Some(Button::Next));
        assert_eq!(press(Some(paused), 3), None);
        assert_eq!(
            press(None, 1),
            None,
            "the media closed before the click arrived"
        );
        assert!(pressed(&state(Some(paused)), WPARAM(7)).is_none());
    }

    #[test]
    fn glyphs_are_solid_inside_and_mirror_each_other() {
        let alpha = |shape, x: usize, y: usize| pixels(32, 255, shape)[(y * 32 + x) * 4 + 3];
        assert_eq!(alpha(Shape::play, 12, 16), 255);
        assert_eq!(alpha(Shape::play, 2, 16), 0);
        assert_eq!(alpha(Shape::pause, 16, 16), 0);
        assert_eq!(alpha(Shape::pause, 10, 16), 255);
        assert_eq!(alpha(Shape::next, 24, 6), 255);
        assert_eq!(alpha(|x, y| Shape::next(1.0 - x, y), 7, 6), 255);
    }
}
