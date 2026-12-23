use super::*;
use windows::Win32::Graphics::{
    Direct3D::D3D_DRIVER_TYPE_WARP, Direct3D11::D3D11_SUBRESOURCE_DATA,
};

#[test]
fn reduction_keeps_at_least_the_material_sample() {
    assert_eq!(reduction_level(320, 180), 0);
    assert_eq!(reduction_level(639, 359), 0);
    assert_eq!(reduction_level(1280, 720), 2);
    assert_eq!(reduction_level(1920, 1080), 2);
    assert_eq!(reduction_level(3840, 2160), 3);
    // A narrow client keeps its width even when its height could shrink further.
    assert_eq!(reduction_level(400, 4000), 0);
    assert_eq!(reduction_level(90, 90), 0);
}

#[test]
fn a_still_picture_is_blurred_once_and_sampled_less_often() {
    let sample = |level| CapturedFrame::new(4, 4, 16, &[level; 64]).unwrap();
    let mut picture = Picture::default();
    assert!(picture.update(sample(40)).unwrap());
    for _ in 0..SAMPLES_UNTIL_STILL {
        assert_eq!(picture.interval(), SAMPLE_INTERVAL);
        assert!(!picture.update(sample(40)).unwrap());
    }
    assert_eq!(picture.interval(), STILL_INTERVAL);

    // The next change returns to the full rate at once.
    assert!(picture.update(sample(90)).unwrap());
    assert_eq!(picture.interval(), SAMPLE_INTERVAL);
}

#[test]
fn waiting_ends_at_a_request_a_deadline_or_a_closed_owner() {
    let (requests, received) = mpsc::channel();
    let now = Instant::now();
    assert!(matches!(receive(&received, Some(now)), Received::Deadline));
    requests.send(Request::Frame).unwrap();
    assert!(matches!(
        receive(&received, Some(now)),
        Received::Request(Request::Frame)
    ));
    drop(requests);
    assert!(matches!(receive(&received, None), Received::Closed));
}

/// The software device runs the same copies and reductions on every machine.
#[test]
fn reduced_samples_read_only_the_video_client() {
    let (mut device, mut context) = (None, None);
    // SAFETY: both outputs are initialized interface slots for this synchronous call.
    unsafe {
        D3D11CreateDevice(
            None::<&IDXGIAdapter>,
            D3D_DRIVER_TYPE_WARP,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
    }
    .unwrap();
    let mut readback = ReadbackContext {
        device: device.unwrap(),
        context: context.unwrap(),
        reduced: None,
        staging: None,
    };

    const RED: [u8; 4] = [0, 0, 255, 255];
    const BLUE: [u8; 4] = [255, 0, 0, 255];
    const FRAME: [u8; 4] = [0, 255, 0, 255];
    for (width, height) in [(1280, 720), (400, 200)] {
        // A green window frame surrounds a client that is half red and half blue.
        let (left, top) = (8, 32);
        let (outer_width, outer_height) = (width + 16, height + 40);
        let pixels = (0..outer_height)
            .flat_map(|y| (0..outer_width).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                if !(left..left + width).contains(&x) || !(top..top + height).contains(&y) {
                    FRAME
                } else if x < left + width / 2 {
                    RED
                } else {
                    BLUE
                }
            })
            .collect::<Vec<u8>>();
        let mut source = None;
        // SAFETY: the pixel buffer covers every row and outlives the creation call.
        unsafe {
            readback.device.CreateTexture2D(
                &bgra_texture(outer_width, outer_height),
                Some(&D3D11_SUBRESOURCE_DATA {
                    pSysMem: pixels.as_ptr().cast(),
                    SysMemPitch: outer_width * 4,
                    SysMemSlicePitch: 0,
                }),
                Some(&mut source),
            )
        }
        .unwrap();
        let crop = ClientCrop {
            left,
            top,
            width,
            height,
        };
        let frame = sample_region(&source.unwrap(), &crop, &mut readback).unwrap();
        assert!(frame.width <= MATERIAL_SAMPLE_SIZE.0 && frame.height <= MATERIAL_SAMPLE_SIZE.1);
        let pixel = |x: u32, y: u32| {
            let offset = ((y * frame.width + x) * 4) as usize;
            [
                frame.rgba[offset],
                frame.rgba[offset + 1],
                frame.rgba[offset + 2],
            ]
        };
        for y in [0, frame.height / 2, frame.height - 1] {
            assert_eq!(pixel(0, y), [255, 0, 0]);
            assert_eq!(pixel(frame.width - 1, y), [0, 0, 255]);
        }
    }
}
