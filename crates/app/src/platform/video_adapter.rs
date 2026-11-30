//! Select the native renderer's adapter before opening its engine.

pub(crate) fn prefer_high_performance(options: &mut riina_mpv::StartupOptions) {
    let settings = &mut options.mpv;
    // An explicit adapter or software renderer selection takes precedence.
    if settings.iter().any(|(name, _)| name == "d3d11-adapter")
        || settings
            .iter()
            .rev()
            .find(|(name, _)| name == "d3d11-warp")
            .is_some_and(|(_, value)| value == "yes")
    {
        return;
    }
    if let Some(adapter) = high_performance_adapter() {
        settings.push(("d3d11-adapter".into(), adapter));
    }
}

#[cfg(target_os = "windows")]
fn high_performance_adapter() -> Option<String> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
        IDXGIAdapter1, IDXGIFactory6,
    };

    // SAFETY: the requested factory and adapter interfaces own their COM references.
    let factory = unsafe { CreateDXGIFactory1::<IDXGIFactory6>() }.ok()?;
    for index in 0.. {
        // SAFETY: the factory is live and DXGI handles an out-of-range index.
        let adapter = unsafe {
            factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                index,
                DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
            )
        }
        .ok()?;
        // SAFETY: DXGI returns the descriptor by value for a live adapter.
        let Ok(description) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        if description.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0 {
            let name = String::from_utf16_lossy(&description.Description);
            let name = name.trim_end_matches('\0');
            if !name.is_empty() {
                return Some(name.to_owned());
            }
        }
    }
    None
}

#[cfg(not(target_os = "windows"))]
fn high_performance_adapter() -> Option<String> {
    None
}
