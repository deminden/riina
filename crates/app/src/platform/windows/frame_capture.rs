//! Timestamped Windows Graphics Capture samples for playback-backed materials.

use crate::platform::PlatformError;
use riina_core::CapturedFrame;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use windows::{
    Foundation::TypedEventHandler,
    Graphics::{
        Capture::{
            Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem,
            GraphicsCaptureSession,
        },
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::{HMODULE, HWND, POINT, RECT},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0},
            Direct3D11::{
                D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BOX,
                D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
                D3D11_MAPPED_SUBRESOURCE, D3D11_RESOURCE_MISC_GENERATE_MIPS, D3D11_SDK_VERSION,
                D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device,
                ID3D11DeviceContext, ID3D11ShaderResourceView, ID3D11Texture2D,
            },
            Dxgi::{Common::DXGI_FORMAT_B8G8R8A8_UNORM, IDXGIAdapter, IDXGIDevice},
            Gdi::ClientToScreen,
        },
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
            RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
        },
        UI::WindowsAndMessaging::{GetClientRect, GetWindowRect},
    },
    core::{IInspectable, Interface, factory},
};

const SERVICE: &str = "frame capture";

fn failed(cause: impl std::fmt::Display) -> PlatformError {
    PlatformError::failed(SERVICE, cause)
}

// Read back at up to 30 Hz while the Windows video-backed material is visible.
// The bounded 320×180 WGC sample follows compositor updates without increasing
// the separate, more expensive mpv screenshot fallback cadence.
const CAPTURE_INTERVAL: Duration = Duration::from_millis(33);
const MAX_CAPTURE_DIMENSION: u32 = 16_384;
const MATERIAL_SAMPLE_SIZE: (u32, u32) = (320, 180);
// Starting a session takes a few frames. Keep one through brief gaps between
// controller reveals, then stop copying composed frames that nothing displays.
// A window can refuse capture while Windows is still placing it. Try again on
// later reveals, but not for as long as the player runs.
const MAX_START_FAILURES: u32 = 3;
const SESSION_LINGER: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub(crate) struct MaterialFrameSample {
    pub(crate) sequence: u64,
    pub(crate) frame: Arc<CapturedFrame>,
    pub(crate) captured_at: Instant,
    compositor_time: Option<i64>,
}

struct CaptureState {
    enabled: AtomicBool,
    failed: AtomicBool,
    start_failures: AtomicU32,
    epoch: AtomicU64,
    sequence: AtomicU64,
    last_capture: Mutex<Instant>,
    latest: Mutex<Option<MaterialFrameSample>>,
    failed_readback_logged: AtomicBool,
}

impl CaptureState {
    fn new() -> Self {
        Self {
            enabled: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            start_failures: AtomicU32::new(0),
            epoch: AtomicU64::new(0),
            sequence: AtomicU64::new(0),
            last_capture: Mutex::new(Instant::now() - CAPTURE_INTERVAL),
            latest: Mutex::new(None),
            failed_readback_logged: AtomicBool::new(false),
        }
    }
}

struct CaptureOwner {
    state: Arc<CaptureState>,
    /// Wakes the worker after `enabled` changes. Dropping it stops the worker.
    wake: Mutex<Option<Sender<()>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Drop for CaptureOwner {
    fn drop(&mut self) {
        drop(riina_core::sync::lock(&self.wake).take());
        if let Some(worker) = riina_core::sync::lock(&self.worker).take() {
            // The named worker reports panics before returning.
            let _ = worker.join();
        }
    }
}

/// On-demand samples of one native video window. The capture session, which
/// makes Windows copy every composed frame, exists only while they are needed.
#[derive(Clone)]
pub(crate) struct FrameCapture(Arc<CaptureOwner>);

impl FrameCapture {
    pub(crate) fn new(hwnd: HWND) -> Result<Self, PlatformError> {
        let state = Arc::new(CaptureState::new());
        let (wake, requests) = mpsc::channel();
        let worker_state = state.clone();
        let hwnd = hwnd.0 as isize;
        let worker = crate::background::spawn_named("riina-wgc-material", move || {
            capture_worker(HWND(hwnd as *mut _), &worker_state, &requests);
        })
        .map_err(|error| {
            failed(format_args!(
                "Could not start Windows video capture: {error}"
            ))
        })?;
        Ok(Self(Arc::new(CaptureOwner {
            state,
            wake: Mutex::new(Some(wake)),
            worker: Mutex::new(Some(worker)),
        })))
    }

    /// Whether native capture can provide samples during this reveal.
    pub(crate) fn available(&self) -> bool {
        !self.0.state.failed.load(Ordering::Acquire)
    }

    pub(crate) fn set_enabled(&self, enabled: bool) {
        let previous = self.0.state.enabled.swap(enabled, Ordering::AcqRel);
        if previous != enabled {
            if enabled && self.0.state.start_failures.load(Ordering::Acquire) < MAX_START_FAILURES {
                self.0.state.failed.store(false, Ordering::Release);
            }
            // A readback may be in flight while the surface is hidden or
            // re-enabled. Give each visibility period its own publish epoch.
            self.0.state.epoch.fetch_add(1, Ordering::AcqRel);
            if !enabled {
                *riina_core::sync::lock(&self.0.state.latest) = None;
            }
            if let Some(wake) = riina_core::sync::lock(&self.0.wake).as_ref() {
                // The worker stops if Windows Runtime is unavailable; mpv samples replace it.
                let _ = wake.send(());
            }
        }
    }

    pub(crate) fn clear_latest(&self) {
        // Prevent a frame from the previous media generation being published
        // after this clear while its GPU readback is still in progress.
        self.0.state.epoch.fetch_add(1, Ordering::AcqRel);
        *riina_core::sync::lock(&self.0.state.latest) = None;
    }

    pub(crate) fn latest(&self) -> Option<MaterialFrameSample> {
        riina_core::sync::lock(&self.0.state.latest).clone()
    }
}

struct ReadbackContext {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    reduced: Option<ReducedVideo>,
    staging: Option<(u32, u32, ID3D11Texture2D)>,
}

/// A GPU copy of the video client with a mip chain down to the sample size.
struct ReducedVideo {
    width: u32,
    height: u32,
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
}

// SAFETY: the device supports multithreaded use, and the shared mutex
// serializes every use of its immediate context.
unsafe impl Send for ReadbackContext {}

struct AgileCaptureDevice(IDirect3DDevice);

// SAFETY: the WinRT Direct3D device is agile and may be used by the free-threaded
// frame-pool callback on another thread.
unsafe impl Send for AgileCaptureDevice {}

impl AgileCaptureDevice {
    fn recreate(
        &self,
        pool: &Direct3D11CaptureFramePool,
        format: DirectXPixelFormat,
        size: SizeInt32,
    ) -> windows::core::Result<()> {
        pool.Recreate(&self.0, format, 2, size)
    }
}

struct ActiveCapture {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    frame_arrived_token: i64,
}

impl ActiveCapture {
    fn close(self) {
        if let Err(error) = self.pool.RemoveFrameArrived(self.frame_arrived_token) {
            crate::diagnostics::warn!(
                "Could not remove the Windows frame capture callback: {error}"
            );
        }
        if let Err(error) = self.session.Close() {
            crate::diagnostics::warn!("Could not close the Windows capture session: {error}");
        }
        if let Err(error) = self.pool.Close() {
            crate::diagnostics::warn!("Could not close the Windows capture frame pool: {error}");
        }
    }
}

fn capture_worker(hwnd: HWND, state: &Arc<CaptureState>, requests: &Receiver<()>) {
    // The frame-pool callback is free-threaded, so its initialization and WinRT
    // object lifetime belong to a dedicated MTA thread rather than Slint's UI.
    // SAFETY: this worker initializes its own apartment and balances success below.
    if let Err(error) = unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
        state
            .start_failures
            .store(MAX_START_FAILURES, Ordering::Release);
        report_unavailable(state, &failed(error));
        return;
    }
    run_sessions(hwnd, state, requests);
    // SAFETY: RoInitialize succeeded on this thread and capture objects are now dropped.
    unsafe { RoUninitialize() };
}

fn report_unavailable(state: &CaptureState, error: &PlatformError) {
    state.failed.store(true, Ordering::Release);
    crate::diagnostics::warn!(
        "Windows video material capture unavailable; using mpv sampling: {error}"
    );
}

/// Keep a capture session only while samples are wanted, until the owner drops.
fn run_sessions(hwnd: HWND, state: &Arc<CaptureState>, requests: &Receiver<()>) {
    let mut device = None;
    while requests.recv().is_ok() {
        if !state.enabled.load(Ordering::Acquire) || state.failed.load(Ordering::Acquire) {
            continue;
        }
        let capture = match start_session(hwnd, state, &mut device) {
            Ok(capture) => capture,
            Err(error) => {
                state.start_failures.fetch_add(1, Ordering::AcqRel);
                report_unavailable(state, &error);
                continue;
            }
        };
        state.start_failures.store(0, Ordering::Release);
        let stopped = wait_until_idle(&state.enabled, requests, SESSION_LINGER);
        capture.close();
        if stopped == Wait::OwnerClosed {
            break;
        }
    }
}

fn start_session(
    hwnd: HWND,
    state: &Arc<CaptureState>,
    device: &mut Option<CaptureDevice>,
) -> Result<ActiveCapture, PlatformError> {
    if let Some(device) = device.as_ref()
        && let Ok(capture) = start_capture(hwnd, state.clone(), device)
    {
        return Ok(capture);
    }
    // A driver reset removes the device kept from an earlier session.
    let device = device.insert(create_capture_device()?);
    start_capture(hwnd, state.clone(), device)
}

#[derive(Debug, PartialEq, Eq)]
enum Wait {
    Idle,
    OwnerClosed,
}

fn wait_until_idle(enabled: &AtomicBool, requests: &Receiver<()>, linger: Duration) -> Wait {
    loop {
        let request = if enabled.load(Ordering::Acquire) {
            requests.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            requests.recv_timeout(linger)
        };
        match request {
            Ok(()) => {}
            Err(RecvTimeoutError::Timeout) => return Wait::Idle,
            Err(RecvTimeoutError::Disconnected) => return Wait::OwnerClosed,
        }
    }
}

fn start_capture(
    hwnd: HWND,
    state: Arc<CaptureState>,
    device: &CaptureDevice,
) -> Result<ActiveCapture, PlatformError> {
    let interop: IGraphicsCaptureItemInterop =
        factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>().map_err(|error| {
            failed(format_args!(
                "Could not load Windows Graphics Capture interop: {error}"
            ))
        })?;
    // SAFETY: Windows receives the source HWND by value and validates it for capture.
    let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(hwnd) }.map_err(|error| {
        failed(format_args!(
            "Could not capture the native video window: {error}"
        ))
    })?;
    let size = item.Size().map_err(|error| {
        failed(format_args!(
            "Could not read the native video capture size: {error}"
        ))
    })?;
    validate_size(size)?;
    let pixel_format = DirectXPixelFormat::B8G8R8A8UIntNormalized;
    let pool =
        Direct3D11CaptureFramePool::CreateFreeThreaded(&device.winrt_device, pixel_format, 2, size)
            .map_err(|error| {
                failed(format_args!(
                    "Could not create a free-threaded video frame pool: {error}"
                ))
            })?;
    let session = pool.CreateCaptureSession(&item).map_err(|error| {
        failed(format_args!(
            "Could not create the native video capture session: {error}"
        ))
    })?;
    // This capture reads only Riina's own window. Suppress Windows' capture
    // border where the platform supports doing so.
    let _ = session.SetIsBorderRequired(false);

    let frame_arrived = frame_handler(hwnd, state, device.clone(), size, pixel_format);
    let frame_arrived_token = pool
        .FrameArrived(&frame_arrived)
        .map_err(|error| failed(format_args!("Could not subscribe to video frames: {error}")))?;
    session.StartCapture().map_err(|error| {
        failed(format_args!(
            "Could not start native video capture: {error}"
        ))
    })?;
    Ok(ActiveCapture {
        pool,
        session,
        frame_arrived_token,
    })
}

/// The Direct3D device, its immediate context and the WinRT view of the same device.
#[derive(Clone)]
struct CaptureDevice {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    winrt_device: IDirect3DDevice,
}

fn create_capture_device() -> Result<CaptureDevice, PlatformError> {
    let mut device = None;
    let mut immediate_context = None;
    let feature_levels = [D3D_FEATURE_LEVEL_11_0];
    // SAFETY: all outputs point to initialized COM interface slots, and the
    // requested BGRA support is required for Windows Graphics Capture surfaces.
    unsafe {
        D3D11CreateDevice(
            None::<&IDXGIAdapter>,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&feature_levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut immediate_context),
        )
    }
    .map_err(|error| {
        failed(format_args!(
            "Could not create a D3D11 capture device: {error}"
        ))
    })?;
    let device = device.ok_or_else(|| failed("D3D11 did not return a capture device"))?;
    let context =
        immediate_context.ok_or_else(|| failed("D3D11 did not return an immediate context"))?;
    let dxgi_device: IDXGIDevice = device.cast().map_err(|error| {
        failed(format_args!(
            "Could not query the capture DXGI device: {error}"
        ))
    })?;
    // SAFETY: the retained DXGI interface belongs to the capture device and outlives the call.
    let inspectable =
        unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi_device) }.map_err(|error| {
            failed(format_args!(
                "Could not expose the D3D11 device to WinRT: {error}"
            ))
        })?;
    let winrt_device: IDirect3DDevice = inspectable.cast().map_err(|error| {
        failed(format_args!(
            "Could not query the WinRT D3D11 device: {error}"
        ))
    })?;
    Ok(CaptureDevice {
        device,
        context,
        winrt_device,
    })
}

fn frame_handler(
    hwnd: HWND,
    state: Arc<CaptureState>,
    device: CaptureDevice,
    size: SizeInt32,
    pixel_format: DirectXPixelFormat,
) -> TypedEventHandler<Direct3D11CaptureFramePool, IInspectable> {
    let CaptureDevice {
        device,
        context,
        winrt_device,
    } = device;
    let pool_size = Arc::new(Mutex::new((size.Width, size.Height)));
    let readback = Arc::new(Mutex::new(ReadbackContext {
        device,
        context,
        reduced: None,
        staging: None,
    }));
    let callback_state = state;
    let callback_readback = readback;
    let callback_pool_size = pool_size;
    let callback_hwnd = hwnd.0 as isize;
    let callback_device = AgileCaptureDevice(winrt_device);
    TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |sender, _| {
        let Some(pool) = sender.as_ref() else {
            return Ok(());
        };
        let Some(frame) = newest_frame(pool) else {
            return Ok(());
        };
        let content_size = match frame.ContentSize() {
            Ok(size) if size.Width > 0 && size.Height > 0 => size,
            _ => {
                close_frame(&frame);
                return Ok(());
            }
        };
        // The native pool might have been resized mid-update. A poisoned
        // size record cannot establish matching dimensions for a readback.
        let Ok(mut pool_size) = callback_pool_size.lock() else {
            close_frame(&frame);
            return Ok(());
        };
        if *pool_size != (content_size.Width, content_size.Height) {
            let size = SizeInt32 {
                Width: content_size.Width,
                Height: content_size.Height,
            };
            if validate_size(size).is_ok()
                && callback_device.recreate(pool, pixel_format, size).is_ok()
            {
                *pool_size = (content_size.Width, content_size.Height);
            }
            close_frame(&frame);
            return Ok(());
        }
        drop(pool_size);

        if !callback_state.enabled.load(Ordering::Acquire) {
            close_frame(&frame);
            return Ok(());
        }
        let capture_epoch = callback_state.epoch.load(Ordering::Acquire);
        let mut last_capture = match callback_state.last_capture.lock() {
            Ok(last_capture) => last_capture,
            Err(_) => {
                close_frame(&frame);
                return Ok(());
            }
        };
        if last_capture.elapsed() < CAPTURE_INTERVAL {
            close_frame(&frame);
            return Ok(());
        }
        *last_capture = Instant::now();
        drop(last_capture);

        let captured_at = Instant::now();
        let compositor_time = frame.SystemRelativeTime().ok().map(|time| time.Duration);
        let readback_started = Instant::now();
        let capture_result = frame.Surface().map_err(failed).and_then(|surface| {
            let access: IDirect3DDxgiInterfaceAccess = surface.cast().map_err(failed)?;
            // SAFETY: the live WinRT frame is backed by this D3D11 surface.
            let source: ID3D11Texture2D = unsafe { access.GetInterface() }.map_err(failed)?;
            let mut readback = callback_readback
                .lock()
                .map_err(|_| failed("Capture readback state was poisoned"))?;
            readback_sample(HWND(callback_hwnd as *mut _), &source, &mut readback)
        });
        if std::env::var_os("RIINA_TRACE_MATERIAL").is_some() {
            crate::diagnostics::warn!(
                "Windows material WGC readback_ms={}",
                readback_started.elapsed().as_millis(),
            );
        }
        close_frame(&frame);
        match capture_result {
            Ok(frame) => {
                if !callback_state.enabled.load(Ordering::Acquire)
                    || callback_state.epoch.load(Ordering::Acquire) != capture_epoch
                {
                    return Ok(());
                }
                {
                    let mut latest = riina_core::sync::lock(&callback_state.latest);
                    let newer_than_published = latest.as_ref().is_none_or(|previous| {
                        match (compositor_time, previous.compositor_time) {
                            (Some(current), Some(previous)) => current > previous,
                            (Some(_), None) => true,
                            (None, Some(_)) => false,
                            (None, None) => captured_at > previous.captured_at,
                        }
                    });
                    if newer_than_published
                        && callback_state.enabled.load(Ordering::Acquire)
                        && callback_state.epoch.load(Ordering::Acquire) == capture_epoch
                    {
                        let sequence = callback_state.sequence.fetch_add(1, Ordering::AcqRel) + 1;
                        *latest = Some(MaterialFrameSample {
                            sequence,
                            frame: Arc::new(frame),
                            captured_at,
                            compositor_time,
                        });
                    }
                }
            }
            Err(error) => {
                if !callback_state
                    .failed_readback_logged
                    .swap(true, Ordering::AcqRel)
                {
                    crate::diagnostics::warn!(
                        "Windows video material capture fell back to mpv: {error}"
                    );
                }
            }
        }
        Ok(())
    })
}

fn close_frame(frame: &Direct3D11CaptureFrame) {
    // Closing the pool can invalidate a frame in flight. The interface is
    // released by its owner even if the native close fails.
    let _ = frame.Close();
}

fn newest_frame(pool: &Direct3D11CaptureFramePool) -> Option<Direct3D11CaptureFrame> {
    let mut newest = None;
    while let Ok(frame) = pool.TryGetNextFrame() {
        if let Some(previous) = newest.replace(frame) {
            close_frame(&previous);
        }
    }
    newest
}

fn validate_size(size: SizeInt32) -> Result<(), PlatformError> {
    if size.Width <= 0
        || size.Height <= 0
        || size.Width as u32 > MAX_CAPTURE_DIMENSION
        || size.Height as u32 > MAX_CAPTURE_DIMENSION
    {
        Err(failed(
            "Windows returned invalid native video capture dimensions",
        ))
    } else {
        Ok(())
    }
}

fn readback_sample(
    hwnd: HWND,
    source: &ID3D11Texture2D,
    readback: &mut ReadbackContext,
) -> Result<CapturedFrame, PlatformError> {
    let mut description = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: D3D11 writes the description of this live capture texture.
    unsafe { source.GetDesc(&mut description) };
    if description.Format != DXGI_FORMAT_B8G8R8A8_UNORM {
        return Err(failed(format_args!(
            "Windows returned an unsupported video capture format {:?}",
            description.Format
        )));
    }
    let crop = client_crop(hwnd, description.Width, description.Height)?;
    sample_region(source, &crop, readback)
}

/// The mip level that is the smallest still covering the material sample.
fn reduction_level(width: u32, height: u32) -> u32 {
    (0..u32::BITS)
        .take_while(|level| {
            width >> level >= MATERIAL_SAMPLE_SIZE.0 && height >> level >= MATERIAL_SAMPLE_SIZE.1
        })
        .last()
        .unwrap_or(0)
}

/// Shrink the client on the GPU, so only a small image crosses to the CPU.
fn sample_region(
    source: &ID3D11Texture2D,
    crop: &ClientCrop,
    readback: &mut ReadbackContext,
) -> Result<CapturedFrame, PlatformError> {
    let &ClientCrop {
        left,
        top,
        width,
        height,
    } = crop;
    let region = D3D11_BOX {
        left,
        top,
        front: 0,
        right: left + width,
        bottom: top + height,
        back: 1,
    };
    let level = reduction_level(width, height);
    let (staged_width, staged_height) = (width >> level, height >> level);
    let staging = readback.staging(staged_width, staged_height)?;
    if level == 0 {
        // SAFETY: the region lies within the live source, and staging matches its size.
        unsafe {
            readback
                .context
                .CopySubresourceRegion(&staging, 0, 0, 0, 0, source, 0, Some(&region));
        }
    } else {
        let (texture, view) = readback.reduced(width, height, level)?;
        // SAFETY: the region lies within the live source and fills mip 0. The view
        // covers the whole chain, and staging has the size of the copied level.
        unsafe {
            let context = &readback.context;
            context.CopySubresourceRegion(&texture, 0, 0, 0, 0, source, 0, Some(&region));
            context.GenerateMips(&view);
            context.CopySubresourceRegion(&staging, 0, 0, 0, 0, &texture, level, None);
        }
    }
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: staging was created for CPU readback and no other callback maps it.
    unsafe {
        readback
            .context
            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
    }
    .map_err(|error| {
        failed(format_args!(
            "Could not map the captured video frame: {error}"
        ))
    })?;
    let sampled = downsample_mapped_bgra(
        staged_width,
        staged_height,
        mapped,
        MATERIAL_SAMPLE_SIZE.0,
        MATERIAL_SAMPLE_SIZE.1,
    );
    // SAFETY: this callback mapped the same staging subresource above.
    unsafe { readback.context.Unmap(&staging, 0) };
    sampled
}

fn bgra_texture(width: u32, height: u32) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        ..Default::default()
    }
}

impl ReadbackContext {
    fn create(&self, description: &D3D11_TEXTURE2D_DESC) -> Result<ID3D11Texture2D, PlatformError> {
        let mut texture = None;
        // SAFETY: the initialized description outlives the call, which writes one texture slot.
        unsafe {
            self.device
                .CreateTexture2D(description, None, Some(&mut texture))
        }
        .map_err(|error| {
            failed(format_args!(
                "Could not allocate a video sample texture: {error}"
            ))
        })?;
        texture.ok_or_else(|| failed("D3D11 did not return a video sample texture"))
    }

    fn staging(&mut self, width: u32, height: u32) -> Result<ID3D11Texture2D, PlatformError> {
        if let Some((staged_width, staged_height, texture)) = &self.staging
            && (*staged_width, *staged_height) == (width, height)
        {
            return Ok(texture.clone());
        }
        let texture = self.create(&D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..bgra_texture(width, height)
        })?;
        self.staging = Some((width, height, texture.clone()));
        Ok(texture)
    }

    fn reduced(
        &mut self,
        width: u32,
        height: u32,
        level: u32,
    ) -> Result<(ID3D11Texture2D, ID3D11ShaderResourceView), PlatformError> {
        if let Some(reduced) = &self.reduced
            && (reduced.width, reduced.height) == (width, height)
        {
            return Ok((reduced.texture.clone(), reduced.view.clone()));
        }
        let texture = self.create(&D3D11_TEXTURE2D_DESC {
            MipLevels: level + 1,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
            ..bgra_texture(width, height)
        })?;
        let mut view = None;
        // SAFETY: the texture allows shader access; a null description selects its whole chain.
        unsafe {
            self.device
                .CreateShaderResourceView(&texture, None, Some(&mut view))
        }
        .map_err(failed)?;
        let view = view.ok_or_else(|| failed("D3D11 did not return a video sample view"))?;
        self.reduced = Some(ReducedVideo {
            width,
            height,
            texture: texture.clone(),
            view: view.clone(),
        });
        Ok((texture, view))
    }
}

fn downsample_mapped_bgra(
    width: u32,
    height: u32,
    mapped: D3D11_MAPPED_SUBRESOURCE,
    max_width: u32,
    max_height: u32,
) -> Result<CapturedFrame, PlatformError> {
    const MAX_DIMENSION: u32 = 16_384;
    const MAX_BYTES: usize = 512 * 1024 * 1024;
    if width == 0
        || height == 0
        || width > MAX_DIMENSION
        || height > MAX_DIMENSION
        || max_width == 0
        || max_height == 0
    {
        return Err(failed("Windows returned invalid video sample dimensions"));
    }
    let row_bytes = (width as usize)
        .checked_mul(4)
        .ok_or_else(|| failed("The captured video row is too large"))?;
    let stride = mapped.RowPitch as usize;
    let source_len = stride
        .checked_mul(height as usize)
        .filter(|length| *length <= MAX_BYTES)
        .ok_or_else(|| failed("The captured video sample is too large"))?;
    if mapped.pData.is_null() || stride < row_bytes {
        return Err(failed("D3D11 returned an invalid captured video buffer"));
    }
    // SAFETY: Map keeps pData valid for RowPitch × Height bytes until Unmap;
    // the caller unmaps only after this function has copied the buffer.
    let source = unsafe { std::slice::from_raw_parts(mapped.pData.cast::<u8>(), source_len) };
    let scale = (max_width as f64 / f64::from(width))
        .min(max_height as f64 / f64::from(height))
        .min(1.0);
    let sample_width = (f64::from(width) * scale).round().max(1.0) as u32;
    let sample_height = (f64::from(height) * scale).round().max(1.0) as u32;
    let output_stride = (sample_width as usize)
        .checked_mul(4)
        .ok_or_else(|| failed("The captured video sample is too large"))?;
    let output_len = output_stride
        .checked_mul(sample_height as usize)
        .ok_or_else(|| failed("The captured video sample is too large"))?;
    if output_len > MAX_BYTES {
        return Err(failed("The captured video sample is too large"));
    }
    let mut rgba = vec![0_u8; output_len];
    let channel_offsets = [2, 1, 0, 3];
    for y in 0..sample_height {
        let source_y = ((f64::from(y) + 0.5) * f64::from(height) / f64::from(sample_height) - 0.5)
            .clamp(0.0, f64::from(height - 1));
        let y0 = source_y.floor() as usize;
        let y1 = (y0 + 1).min(height as usize - 1);
        let fy = source_y - y0 as f64;
        for x in 0..sample_width {
            let source_x = ((f64::from(x) + 0.5) * f64::from(width) / f64::from(sample_width)
                - 0.5)
                .clamp(0.0, f64::from(width - 1));
            let x0 = source_x.floor() as usize;
            let x1 = (x0 + 1).min(width as usize - 1);
            let fx = source_x - x0 as f64;
            let indices = [
                y0 * stride + x0 * 4,
                y0 * stride + x1 * 4,
                y1 * stride + x0 * 4,
                y1 * stride + x1 * 4,
            ];
            let destination = (y as usize * sample_width as usize + x as usize) * 4;
            for (channel, source_channel) in channel_offsets.iter().copied().enumerate() {
                let top = f64::from(source[indices[0] + source_channel]) * (1.0 - fx)
                    + f64::from(source[indices[1] + source_channel]) * fx;
                let bottom = f64::from(source[indices[2] + source_channel]) * (1.0 - fx)
                    + f64::from(source[indices[3] + source_channel]) * fx;
                rgba[destination + channel] = (top * (1.0 - fy) + bottom * fy).round() as u8;
            }
        }
    }
    Ok(CapturedFrame {
        width: sample_width,
        height: sample_height,
        rgba: rgba.into(),
    })
}

/// The video client's rectangle inside a captured window frame, in capture pixels.
struct ClientCrop {
    left: u32,
    top: u32,
    width: u32,
    height: u32,
}

fn client_crop(
    hwnd: HWND,
    source_width: u32,
    source_height: u32,
) -> Result<ClientCrop, PlatformError> {
    let mut outer = RECT::default();
    let mut client = RECT::default();
    // SAFETY: both output rectangles belong to the live captured HWND.
    unsafe {
        GetWindowRect(hwnd, &mut outer).map_err(failed)?;
        GetClientRect(hwnd, &mut client).map_err(failed)?;
    }
    let client_width = client.right.saturating_sub(client.left).max(0) as u32;
    let client_height = client.bottom.saturating_sub(client.top).max(0) as u32;
    if client_width == 0 || client_height == 0 {
        return Err(failed("The native video client has no capturable area"));
    }
    if source_width == client_width && source_height == client_height {
        return Ok(ClientCrop {
            left: 0,
            top: 0,
            width: source_width,
            height: source_height,
        });
    }
    let mut origin = POINT {
        x: client.left,
        y: client.top,
    };
    // SAFETY: ClientToScreen converts the captured window's client origin.
    if !unsafe { ClientToScreen(hwnd, &mut origin) }.as_bool() {
        return Err(failed(
            "Could not locate the video client inside the capture",
        ));
    }
    let outer_width = outer.right.saturating_sub(outer.left).max(1) as f64;
    let outer_height = outer.bottom.saturating_sub(outer.top).max(1) as f64;
    let scale_x = f64::from(source_width) / outer_width;
    let scale_y = f64::from(source_height) / outer_height;
    let left = ((origin.x - outer.left).max(0) as f64 * scale_x).round() as u32;
    let top = ((origin.y - outer.top).max(0) as f64 * scale_y).round() as u32;
    let right = ((origin.x - outer.left + client_width as i32).max(0) as f64 * scale_x)
        .round()
        .clamp(0.0, f64::from(source_width)) as u32;
    let bottom = ((origin.y - outer.top + client_height as i32).max(0) as f64 * scale_y)
        .round()
        .clamp(0.0, f64::from(source_height)) as u32;
    let right = right.min(source_width);
    let bottom = bottom.min(source_height);
    let width = right.saturating_sub(left);
    let height = bottom.saturating_sub(top);
    if width == 0 || height == 0 {
        return Err(failed(
            "The native video client is outside the captured window",
        ));
    }
    Ok(ClientCrop {
        left,
        top,
        width,
        height,
    })
}

#[cfg(test)]
mod tests;
