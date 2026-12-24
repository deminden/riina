//! Blurred samples of the native video window, taken only when its picture changes.

use crate::platform::{PlatformError, video_materials::native_blur};
use native_blur::SampledFramePixels;
use riina_core::{CapturedFrame, sync::lock};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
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

// Read back at up to 30 Hz while the video-backed material is visible.
const SAMPLE_INTERVAL: Duration = Duration::from_millis(33);
// Windows can keep reporting frames for a window whose picture stands still.
const STILL_INTERVAL: Duration = Duration::from_millis(200);
const SAMPLES_UNTIL_STILL: u32 = 8;
const PIXEL_FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;
const MAX_CAPTURE_DIMENSION: u32 = 16_384;
const MATERIAL_SAMPLE_SIZE: (u32, u32) = (320, 180);
// The worker holds one frame until its sample is due, and two more can arrive.
const POOL_FRAMES: i32 = 3;
// A window can refuse capture while Windows is still placing it.
const START_RETRY: Duration = Duration::from_millis(250);
const MAX_STARTS_PER_REVEAL: u32 = 8;
// Starting a session takes a few frames. Keep one through brief gaps between
// controller reveals, then stop copying composed frames that nothing displays.
const SESSION_LINGER: Duration = Duration::from_secs(2);

type Publish = Box<dyn Fn(SampledFramePixels) + Send>;

enum Request {
    /// `enabled` changed.
    Visibility,
    /// Windows composed another frame.
    Frame,
    Stop,
}

struct Shared {
    enabled: AtomicBool,
    publish: Mutex<Option<Publish>>,
}

struct CaptureOwner {
    shared: Arc<Shared>,
    requests: Sender<Request>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Drop for CaptureOwner {
    fn drop(&mut self) {
        // The worker has already stopped if nothing receives this.
        let _ = self.requests.send(Request::Stop);
        if let Some(worker) = lock(&self.worker).take() {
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
        let shared = Arc::new(Shared {
            enabled: AtomicBool::new(false),
            publish: Mutex::new(None),
        });
        let (requests, received) = mpsc::channel();
        let worker_shared = shared.clone();
        let frames = requests.clone();
        let hwnd = hwnd.0 as isize;
        let worker = crate::background::spawn_named("riina-wgc-material", move || {
            capture_worker(HWND(hwnd as *mut _), &worker_shared, &received, &frames);
        })
        .map_err(|error| {
            failed(format_args!(
                "Could not start Windows video capture: {error}"
            ))
        })?;
        Ok(Self(Arc::new(CaptureOwner {
            shared,
            requests,
            worker: Mutex::new(Some(worker)),
        })))
    }

    /// Receive each changed sample on the capture thread.
    pub(crate) fn connect(&self, publish: impl Fn(SampledFramePixels) + Send + 'static) {
        *lock(&self.0.shared.publish) = Some(Box::new(publish));
    }

    pub(crate) fn set_enabled(&self, enabled: bool) {
        if self.0.shared.enabled.swap(enabled, Ordering::AcqRel) != enabled {
            // The worker stops if Windows Runtime is unavailable.
            let _ = self.0.requests.send(Request::Visibility);
        }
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

struct ActiveCapture {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    frame_arrived_token: i64,
    size: SizeInt32,
    device: CaptureDevice,
}

impl ActiveCapture {
    /// Drain the pool and return the latest frame of the pool's size.
    fn newest_frame(&mut self) -> Option<Direct3D11CaptureFrame> {
        let mut newest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            replace_frame(&mut newest, Some(frame));
        }
        let size = newest.as_ref()?.ContentSize().ok()?;
        if size == self.size {
            return newest;
        }
        // The window changed size. A pool that fits it delivers the picture again.
        replace_frame(&mut newest, None);
        if validate_size(size).is_ok()
            && self
                .pool
                .Recreate(&self.device.winrt_device, PIXEL_FORMAT, POOL_FRAMES, size)
                .is_ok()
        {
            self.size = size;
        }
        None
    }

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

fn capture_worker(
    hwnd: HWND,
    shared: &Shared,
    requests: &Receiver<Request>,
    frames: &Sender<Request>,
) {
    // The frame-pool callback is free-threaded, so its initialization and WinRT
    // object lifetime belong to a dedicated MTA thread rather than Slint's UI.
    // SAFETY: this worker initializes its own apartment and balances success below.
    if let Err(error) = unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
        report_unavailable(&failed(error));
        return;
    }
    run_sessions(hwnd, shared, requests, frames);
    // SAFETY: RoInitialize succeeded on this thread and capture objects are now dropped.
    unsafe { RoUninitialize() };
}

fn report_unavailable(error: &PlatformError) {
    crate::diagnostics::warn!(
        "Windows video capture unavailable; controls use a plain background: {error}"
    );
}

/// Keep a capture session only while samples are wanted, until the owner drops.
fn run_sessions(
    hwnd: HWND,
    shared: &Shared,
    requests: &Receiver<Request>,
    frames: &Sender<Request>,
) {
    let mut device = None;
    let mut failed_starts = 0;
    loop {
        let retry = if !shared.enabled.load(Ordering::Acquire) {
            failed_starts = 0;
            None
        } else if failed_starts == 0 {
            Some(Instant::now())
        } else {
            (failed_starts < MAX_STARTS_PER_REVEAL).then(|| Instant::now() + START_RETRY)
        };
        // Frames from an ended session carry nothing for the next one.
        loop {
            match receive(requests, retry) {
                Received::Request(Request::Frame) => {}
                Received::Request(Request::Visibility) | Received::Deadline => break,
                Received::Request(Request::Stop) | Received::Closed => return,
            }
        }
        if !shared.enabled.load(Ordering::Acquire) {
            continue;
        }
        match start_session(hwnd, frames, &mut device) {
            Ok(mut capture) => {
                failed_starts = 0;
                let ended = sample_session(hwnd, shared, requests, &mut capture);
                capture.close();
                if ended == SessionEnd::OwnerClosed {
                    return;
                }
            }
            Err(error) => {
                failed_starts += 1;
                if failed_starts == MAX_STARTS_PER_REVEAL {
                    report_unavailable(&error);
                }
            }
        }
    }
}

enum Received {
    Request(Request),
    Deadline,
    Closed,
}

fn receive(requests: &Receiver<Request>, deadline: Option<Instant>) -> Received {
    let received = match deadline {
        Some(deadline) => requests.recv_timeout(deadline.saturating_duration_since(Instant::now())),
        None => requests.recv().map_err(|_| RecvTimeoutError::Disconnected),
    };
    match received {
        Ok(request) => Received::Request(request),
        Err(RecvTimeoutError::Timeout) => Received::Deadline,
        Err(RecvTimeoutError::Disconnected) => Received::Closed,
    }
}

#[derive(Debug, PartialEq, Eq)]
enum SessionEnd {
    Idle,
    OwnerClosed,
}

/// Publish the window's picture whenever it changes while samples are wanted.
fn sample_session(
    hwnd: HWND,
    shared: &Shared,
    requests: &Receiver<Request>,
    capture: &mut ActiveCapture,
) -> SessionEnd {
    let mut readback = ReadbackContext {
        device: capture.device.device.clone(),
        context: capture.device.context.clone(),
        reduced: None,
        staging: None,
    };
    let mut picture = Picture::default();
    let mut held = None;
    let mut last_sample = None::<Instant>;
    let mut failure_logged = false;
    let mut enabled = true;
    let mut hidden_at = Instant::now();
    let end = loop {
        let now = Instant::now();
        let deadline = if enabled {
            held.is_some()
                .then(|| last_sample.map_or(now, |time| time + picture.interval()))
        } else {
            Some(hidden_at + SESSION_LINGER)
        };
        match receive(requests, deadline) {
            // Hold the newest frame, so the last one before a pause is never lost.
            Received::Request(Request::Frame) => {
                if let Some(frame) = capture.newest_frame() {
                    replace_frame(&mut held, Some(frame));
                }
            }
            Received::Request(Request::Visibility) => {
                let wanted = shared.enabled.load(Ordering::Acquire);
                if wanted && !enabled && held.is_none() {
                    // Nothing changed while the material was hidden.
                    publish(shared, picture.blurred.clone());
                }
                if !wanted && enabled {
                    hidden_at = Instant::now();
                }
                enabled = wanted;
            }
            Received::Deadline if enabled => {
                last_sample = Some(Instant::now());
                let Some(frame) = held.take() else { continue };
                let sample = read_frame(hwnd, &frame, &mut readback)
                    .and_then(|sample| picture.update(sample));
                close_frame(&frame);
                match sample {
                    Ok(true) => publish(shared, picture.blurred.clone()),
                    Ok(false) => {}
                    Err(error) => {
                        if !std::mem::replace(&mut failure_logged, true) {
                            crate::diagnostics::warn!(
                                "Could not sample the Windows video picture: {error}"
                            );
                        }
                    }
                }
            }
            Received::Deadline => break SessionEnd::Idle,
            Received::Request(Request::Stop) | Received::Closed => break SessionEnd::OwnerClosed,
        }
    };
    replace_frame(&mut held, None);
    end
}

fn publish(shared: &Shared, pixels: Option<SampledFramePixels>) {
    if let (Some(publish), Some(pixels)) = (&*lock(&shared.publish), pixels) {
        publish(pixels);
    }
}

/// The last sampled picture and its blurred form.
#[derive(Default)]
struct Picture {
    sample: Option<CapturedFrame>,
    blurred: Option<SampledFramePixels>,
    unchanged: u32,
}

impl Picture {
    /// Blur a sample that differs from the last one. Returns whether it did.
    fn update(&mut self, sample: CapturedFrame) -> Result<bool, PlatformError> {
        if self.sample.as_ref() == Some(&sample) {
            self.unchanged = self.unchanged.saturating_add(1);
            return Ok(false);
        }
        self.unchanged = 0;
        self.blurred = Some(native_blur::sampled_frame_pixels(&sample).map_err(failed)?);
        self.sample = Some(sample);
        Ok(true)
    }

    fn interval(&self) -> Duration {
        if self.unchanged < SAMPLES_UNTIL_STILL {
            SAMPLE_INTERVAL
        } else {
            STILL_INTERVAL
        }
    }
}

fn start_session(
    hwnd: HWND,
    frames: &Sender<Request>,
    device: &mut Option<CaptureDevice>,
) -> Result<ActiveCapture, PlatformError> {
    // A window that is not ready says nothing about the device, which is slow to replace.
    let (item, size) = capture_item(hwnd)?;
    if let Some(device) = device.as_ref()
        && let Ok(capture) = start_capture(&item, size, frames, device)
    {
        return Ok(capture);
    }
    // A driver reset removes the device kept from an earlier session.
    let device = device.insert(create_capture_device()?);
    start_capture(&item, size, frames, device)
}

fn capture_item(hwnd: HWND) -> Result<(GraphicsCaptureItem, SizeInt32), PlatformError> {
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
    Ok((item, size))
}

fn start_capture(
    item: &GraphicsCaptureItem,
    size: SizeInt32,
    frames: &Sender<Request>,
    device: &CaptureDevice,
) -> Result<ActiveCapture, PlatformError> {
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        &device.winrt_device,
        PIXEL_FORMAT,
        POOL_FRAMES,
        size,
    )
    .map_err(|error| {
        failed(format_args!(
            "Could not create a free-threaded video frame pool: {error}"
        ))
    })?;
    let session = pool.CreateCaptureSession(item).map_err(|error| {
        failed(format_args!(
            "Could not create the native video capture session: {error}"
        ))
    })?;
    // This capture reads only Riina's own window. Suppress Windows' capture
    // border where the platform supports doing so.
    let _ = session.SetIsBorderRequired(false);

    let frames = frames.clone();
    let frame_arrived =
        TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |_, _| {
            // The worker ends its session before it stops receiving.
            let _ = frames.send(Request::Frame);
            Ok(())
        });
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
        size,
        device: device.clone(),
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

fn read_frame(
    hwnd: HWND,
    frame: &Direct3D11CaptureFrame,
    readback: &mut ReadbackContext,
) -> Result<CapturedFrame, PlatformError> {
    let surface = frame.Surface().map_err(failed)?;
    let access: IDirect3DDxgiInterfaceAccess = surface.cast().map_err(failed)?;
    // SAFETY: the live WinRT frame is backed by this D3D11 surface.
    let source: ID3D11Texture2D = unsafe { access.GetInterface() }.map_err(failed)?;
    readback_sample(hwnd, &source, readback)
}

fn close_frame(frame: &Direct3D11CaptureFrame) {
    // Closing the pool can invalidate a frame in flight. The interface is
    // released by its owner even if the native close fails.
    let _ = frame.Close();
}

/// Return the replaced frame's buffer to the pool at once.
fn replace_frame(held: &mut Option<Direct3D11CaptureFrame>, frame: Option<Direct3D11CaptureFrame>) {
    if let Some(previous) = std::mem::replace(held, frame) {
        close_frame(&previous);
    }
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
    let columns = bilinear_taps(width, sample_width);
    let rows = bilinear_taps(height, sample_height);
    for (output, row) in rgba.chunks_exact_mut(output_stride).zip(rows) {
        let top = &source[row.first * stride..][..row_bytes];
        let bottom = &source[row.second * stride..][..row_bytes];
        for (pixel, column) in output.as_chunks_mut::<4>().0.iter_mut().zip(&columns) {
            let (left, right) = (column.first * 4, column.second * 4);
            for (channel, value) in pixel.iter_mut().zip([2, 1, 0, 3]) {
                let blend = |line: &[u8]| {
                    u32::from(line[left + value]) * (256 - column.weight)
                        + u32::from(line[right + value]) * column.weight
                };
                let sum = blend(top) * (256 - row.weight) + blend(bottom) * row.weight;
                *channel = ((sum + (1 << 15)) >> 16) as u8;
            }
        }
    }
    Ok(CapturedFrame {
        width: sample_width,
        height: sample_height,
        rgba: rgba.into(),
    })
}

/// Two source positions and the second one's weight in 256ths.
struct BilinearTap {
    first: usize,
    second: usize,
    weight: u32,
}

fn bilinear_taps(source: u32, output: u32) -> Vec<BilinearTap> {
    (0..output)
        .map(|index| {
            let position = ((f64::from(index) + 0.5) * f64::from(source) / f64::from(output) - 0.5)
                .clamp(0.0, f64::from(source - 1));
            let first = position.floor();
            BilinearTap {
                first: first as usize,
                second: (first as usize + 1).min(source as usize - 1),
                weight: ((position - first) * 256.0).round() as u32,
            }
        })
        .collect()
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
