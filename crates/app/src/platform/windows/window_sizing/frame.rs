use riina_core::window_aspect::PixelSize;
use windows::Win32::{
    Foundation::{HWND, LPARAM, RECT, WPARAM},
    UI::WindowsAndMessaging::{GetMenu, SendMessageW, WM_NCCALCSIZE},
};

pub(super) fn border_at_client_width(hwnd: HWND, width: u32, measured: PixelSize) -> PixelSize {
    // SAFETY: the caller holds the live UI-thread window during WM_SIZING.
    if unsafe { GetMenu(hwnd) }.is_invalid() {
        return measured;
    }
    let outer_height = 32767;
    let Ok(right) = i32::try_from(width.saturating_add(measured.width)) else {
        return measured;
    };
    let mut client = RECT {
        right,
        bottom: outer_height,
        ..RECT::default()
    };
    // Ask the native menu to lay itself out at the proposed width. A tall
    // rectangle lets the calculation include all rows without changing the HWND.
    // SAFETY: the simple WM_NCCALCSIZE form writes to this live stack RECT.
    unsafe {
        SendMessageW(
            hwnd,
            WM_NCCALCSIZE,
            Some(WPARAM(0)),
            Some(LPARAM((&raw mut client) as isize)),
        );
    }
    let client = size(client);
    if client.width != width || client.height == 0 || client.height >= outer_height as u32 {
        return measured;
    }
    PixelSize {
        width: measured.width,
        height: outer_height as u32 - client.height,
    }
}

pub(super) fn frame_size(client: PixelSize, border: PixelSize) -> PixelSize {
    PixelSize {
        width: client.width.saturating_add(border.width),
        height: client.height.saturating_add(border.height),
    }
}

pub(super) fn place_at_drag_edge(rect: &mut RECT, frame: PixelSize, edge: usize) {
    let width = frame.width as i32;
    let height = frame.height as i32;
    if matches!(edge, 1 | 4 | 7) {
        rect.left = rect.right.saturating_sub(width);
    } else {
        rect.right = rect.left.saturating_add(width);
    }
    if matches!(edge, 3..=5) {
        rect.top = rect.bottom.saturating_sub(height);
    } else {
        rect.bottom = rect.top.saturating_add(height);
    }
}

pub(super) fn size(rect: RECT) -> PixelSize {
    PixelSize {
        width: rect.right.saturating_sub(rect.left).max(0) as u32,
        height: rect.bottom.saturating_sub(rect.top).max(0) as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateMenu, CreateWindowExW, DestroyWindow, GetClientRect, GetWindowRect,
        MF_STRING, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
    };
    use windows::core::w;

    struct FixtureWindow(HWND);

    impl Drop for FixtureWindow {
        fn drop(&mut self) {
            // SAFETY: the test runs and destroys the hidden window on its owner thread.
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }

    #[test]
    #[expect(clippy::unwrap_used, reason = "Win32 fixture setup must succeed")]
    fn wrapped_menu_border_is_measured_before_changing_the_window() {
        // SAFETY: the test owns this menu and the labels have static storage.
        let menu = unsafe { CreateMenu() }.unwrap();
        for id in 1..=8 {
            // SAFETY: the menu remains owned by this thread until attached below.
            unsafe { AppendMenuW(menu, MF_STRING, id, w!("Playlist Options")) }.unwrap();
        }
        // SAFETY: STATIC is a predefined class. Ownership of the menu passes
        // to the hidden fixture window.
        let window = FixtureWindow(
            unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE::default(),
                    w!("STATIC"),
                    w!("Native menu wrap probe"),
                    WS_OVERLAPPEDWINDOW,
                    0,
                    0,
                    3200,
                    900,
                    None,
                    Some(menu),
                    None,
                    None,
                )
            }
            .unwrap(),
        );
        let mut outer = RECT::default();
        let mut client = RECT::default();
        // SAFETY: both rectangles and the hidden test HWND are live.
        unsafe { GetWindowRect(window.0, &mut outer) }.unwrap();
        unsafe { GetClientRect(window.0, &mut client) }.unwrap();
        let before = size(outer);
        let available = size(client);
        let measured = PixelSize {
            width: before.width - available.width,
            height: before.height - available.height,
        };
        let narrow = border_at_client_width(window.0, 360, measured);
        assert_eq!(narrow.width, measured.width);
        assert!(narrow.height > measured.height, "the menu must wrap");
        // SAFETY: the speculative layout retains the original hidden HWND.
        unsafe { GetWindowRect(window.0, &mut outer) }.unwrap();
        assert_eq!(size(outer), before);
    }
}
