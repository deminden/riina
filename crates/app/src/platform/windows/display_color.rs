//! Find out who converts window colors on the display that shows the video.
use riina_core::color_output::DisplayColor;
use slint::winit_030::{
    WinitWindowAccessor,
    winit::{
        raw_window_handle::{HasWindowHandle, RawWindowHandle},
        window::Window,
    },
};
use std::cell::RefCell;
use windows::{
    Win32::{
        Devices::Display::{
            DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
            DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER,
            DISPLAYCONFIG_DEVICE_INFO_TYPE, DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO,
            DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_PATH_TARGET_INFO,
            DISPLAYCONFIG_SOURCE_DEVICE_NAME, DisplayConfigGetDeviceInfo,
            GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
        },
        Foundation::{ERROR_SUCCESS, HWND, LUID},
        Graphics::{
            Dxgi::{
                Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, CreateDXGIFactory1,
                IDXGIFactory1, IDXGIOutput6,
            },
            Gdi::{
                GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW,
                MonitorFromWindow,
            },
        },
    },
    core::Interface,
};

pub(super) fn of_slint_window(window: &slint::Window) -> DisplayColor {
    window.with_winit_window(of_window).unwrap_or_default()
}

/// An unknown state counts as unmanaged, where the ICC preference applies.
pub(super) fn of_window(window: &Window) -> DisplayColor {
    let Some(monitor) = monitor_of(window) else {
        return DisplayColor::Unmanaged;
    };
    if presents_hdr(monitor) {
        DisplayColor::Hdr
    } else if system_converts_colors(monitor) {
        DisplayColor::Managed
    } else {
        DisplayColor::Unmanaged
    }
}

fn monitor_of(window: &Window) -> Option<HMONITOR> {
    let RawWindowHandle::Win32(raw) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: the borrowed Win32 handle identifies the live window for this monitor query.
    let monitor =
        unsafe { MonitorFromWindow(HWND(raw.hwnd.get() as *mut _), MONITOR_DEFAULTTONEAREST) };
    (!monitor.is_invalid()).then_some(monitor)
}

/// Creating a factory loads every graphics driver. DXGI marks one as outdated
/// when a display changes, so keep it until then.
fn current_factory() -> Option<IDXGIFactory1> {
    thread_local! {
        static FACTORY: RefCell<Option<IDXGIFactory1>> = const { RefCell::new(None) };
    }
    FACTORY.with_borrow_mut(|factory| {
        let current = factory.as_ref().is_some_and(|factory| {
            // SAFETY: the retained factory is live for this query.
            unsafe { factory.IsCurrent() }.as_bool()
        });
        if !current {
            // SAFETY: IDXGIFactory1 is a supported factory interface and the binding owns its output.
            *factory = unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }.ok();
        }
        factory.clone()
    })
}

/// DXGI reports the active output color space. Matching the monitor avoids
/// enabling HDR controls for another attached screen.
fn presents_hdr(monitor: HMONITOR) -> bool {
    let Some(factory) = current_factory() else {
        return false;
    };
    // SAFETY: the factory stays live and returns an error when the index is exhausted.
    let adapters = (0..).map_while(|index| unsafe { factory.EnumAdapters1(index) }.ok());
    adapters
        .flat_map(|adapter| {
            // SAFETY: the closure keeps the adapter live during output enumeration.
            (0..).map_while(move |index| unsafe { adapter.EnumOutputs(index) }.ok())
        })
        .filter_map(|output| output.cast::<IDXGIOutput6>().ok())
        // SAFETY: each output was queried for IDXGIOutput6 and is retained for the call.
        .filter_map(|output| unsafe { output.GetDesc1() }.ok())
        .any(|output| {
            output.Monitor == monitor
                && output.AttachedToDesktop.as_bool()
                && output.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020
        })
}

/// Whether Advanced Color composes this display. DXGI reports plain sRGB for an
/// SDR display with automatic color management, so ask the display configuration.
fn system_converts_colors(monitor: HMONITOR) -> bool {
    let Some(name) = device_name(monitor) else {
        return false;
    };
    active_paths()
        .iter()
        .filter(|path| source_name(path) == Some(name))
        .any(|path| advanced_color_active(&path.targetInfo))
}

fn device_name(monitor: HMONITOR) -> Option<[u16; 32]> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: cbSize announces the extended structure that the pointer refers to.
    let found = unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast()) };
    found.as_bool().then_some(info.szDevice)
}

fn active_paths() -> Vec<DISPLAYCONFIG_PATH_INFO> {
    let (mut path_count, mut mode_count) = (0, 0);
    // SAFETY: both counts are live for the call.
    let status = unsafe {
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
    };
    if status != ERROR_SUCCESS {
        return Vec::new();
    }
    let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
    let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
    // SAFETY: each count states the length of its live array. A display change
    // between the calls returns an error, and the next poll asks again.
    let status = unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut path_count,
            paths.as_mut_ptr(),
            &mut mode_count,
            modes.as_mut_ptr(),
            None,
        )
    };
    paths.truncate(if status == ERROR_SUCCESS {
        path_count as usize
    } else {
        0
    });
    paths
}

/// A `DisplayConfigGetDeviceInfo` packet.
///
/// # Safety
/// The type must be `repr(C)`, start with the header and match the layout that
/// Windows defines for `KIND`.
unsafe trait DeviceInfo: Default {
    const KIND: DISPLAYCONFIG_DEVICE_INFO_TYPE;

    fn header(&mut self) -> &mut DISPLAYCONFIG_DEVICE_INFO_HEADER;

    fn query(adapter: LUID, id: u32) -> Option<Self> {
        let mut packet = Self::default();
        *packet.header() = DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: Self::KIND,
            size: size_of::<Self>() as u32,
            adapterId: adapter,
            id,
        };
        // SAFETY: the implementation guarantees that the live packet starts with
        // its header, and the header states the packet's full size.
        let status = unsafe { DisplayConfigGetDeviceInfo((&raw mut packet).cast()) };
        (status == 0).then_some(packet)
    }
}

// SAFETY: the binding defines this packet for the source-name request.
unsafe impl DeviceInfo for DISPLAYCONFIG_SOURCE_DEVICE_NAME {
    const KIND: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;

    fn header(&mut self) -> &mut DISPLAYCONFIG_DEVICE_INFO_HEADER {
        &mut self.header
    }
}

// SAFETY: the binding defines this packet for the advanced-color request.
unsafe impl DeviceInfo for DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
    const KIND: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO;

    fn header(&mut self) -> &mut DISPLAYCONFIG_DEVICE_INFO_HEADER {
        &mut self.header
    }
}

/// `DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2`, which the bindings lack.
/// Windows 11 24H2 added it.
#[repr(C)]
#[derive(Default)]
struct AdvancedColorMode {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    flags: u32,
    color_encoding: i32,
    bits_per_channel: u32,
    active_mode: i32,
}

// SAFETY: the fields repeat wingdi.h, where each of them has 32 bits.
unsafe impl DeviceInfo for AdvancedColorMode {
    const KIND: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(15);

    fn header(&mut self) -> &mut DISPLAYCONFIG_DEVICE_INFO_HEADER {
        &mut self.header
    }
}

fn source_name(path: &DISPLAYCONFIG_PATH_INFO) -> Option<[u16; 32]> {
    let source = &path.sourceInfo;
    DISPLAYCONFIG_SOURCE_DEVICE_NAME::query(source.adapterId, source.id)
        .map(|name| name.viewGdiDeviceName)
}

fn advanced_color_active(target: &DISPLAYCONFIG_PATH_TARGET_INFO) -> bool {
    /// `DISPLAYCONFIG_ADVANCED_COLOR_MODE_SDR`: no wide-gamut or HDR composition.
    const SDR: i32 = 0;
    /// `advancedColorEnabled` in the older packet.
    const ENABLED: u32 = 1 << 1;

    if let Some(mode) = AdvancedColorMode::query(target.adapterId, target.id) {
        return mode.active_mode != SDR;
    }
    DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::query(target.adapterId, target.id).is_some_and(|info| {
        // SAFETY: every bit pattern is valid for the union's integer.
        let flags = unsafe { info.Anonymous.value };
        flags & ENABLED != 0
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_active_display_reports_its_color_mode() {
        let paths = active_paths();
        for path in &paths {
            assert!(source_name(path).is_some_and(|name| name[0] != 0));
            let target = &path.targetInfo;
            let current = AdvancedColorMode::query(target.adapterId, target.id);
            let older = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::query(target.adapterId, target.id);
            if let (Some(current), Some(older)) = (current, older) {
                assert!((0..=2).contains(&current.active_mode));
                // Both packets describe the same link.
                assert_eq!(current.bits_per_channel, older.bitsPerColorChannel);
                assert_eq!(current.color_encoding, older.colorEncoding.0);
            }
        }
    }
}
