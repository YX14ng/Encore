use super::*;
use iced::{Point, Size};
use shader::{Pipeline as _, Primitive as _};

#[test]
fn the_picture_keeps_its_shape() {
    assert_eq!(fit_scale(ASPECT), (1.0, 1.0));
    // A widget twice as wide as the picture: half of it across, all of it down.
    assert_eq!(fit_scale(ASPECT * 2.0), (0.5, 1.0));
    assert_eq!(fit_scale(ASPECT / 2.0), (1.0, 0.5));
    // A widget with no size yet shows the picture as it comes.
    assert_eq!(fit_scale(f32::NAN), (1.0, 1.0));
    assert_eq!(fit_scale(0.0), (1.0, 1.0));
}

#[test]
fn a_picture_splits_into_its_three_planes() {
    let luma = (WIDTH * HEIGHT) as usize;
    let mut bytes = vec![1; luma];
    bytes.extend(vec![2; luma / 4]);
    bytes.extend(vec![3; luma / 4]);
    let picture = Picture::new(bytes);
    let [y, u, v] = picture.planes();
    assert_eq!((y.0.len(), y.1, y.2), (luma, WIDTH, HEIGHT));
    assert!(y.0.iter().all(|byte| *byte == 1));
    assert_eq!((u.0.len(), u.1, u.2), (luma / 4, WIDTH / 2, HEIGHT / 2));
    assert!(u.0.iter().all(|byte| *byte == 2));
    assert!(v.0.iter().all(|byte| *byte == 3));
    assert_ne!(Picture::new(Vec::new()).serial, picture.serial);
}

/// A frame of one color, given as its luma and color differences.
fn solid(y: u8, cb: u8, cr: u8) -> Picture {
    let luma = (WIDTH * HEIGHT) as usize;
    let mut bytes = vec![y; luma];
    bytes.extend(vec![cb; luma / 4]);
    bytes.extend(vec![cr; luma / 4]);
    Picture::new(bytes)
}

async fn gpu() -> (wgpu::Device, wgpu::Queue) {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions::default())
        .await
        .expect("a GPU");
    adapter
        .request_device(&wgpu::DeviceDescriptor::default())
        .await
        .expect("a device")
}

/// Draws `picture` in a `width`×`height` texture of `format`, cleared to green, and reads the
/// pixels back. No window opens. `width` × 4 must be a multiple of 256.
fn render(
    (device, queue): &(wgpu::Device, wgpu::Queue),
    picture: &Picture,
    format: wgpu::TextureFormat,
    (width, height): (u32, u32),
) -> Vec<u8> {
    let mut pipeline = Pipeline::new(device, queue, format);
    let primitive = Primitive {
        picture: picture.clone(),
    };
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(width as f32, height as f32));
    let viewport = Viewport::with_physical_size(Size::new(width, height), 1.0);
    primitive.prepare(&mut pipeline, device, queue, &bounds, &viewport);

    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::GREEN),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        assert!(primitive.draw(&pipeline, &mut pass));
    }
    let row = width * 4;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        size,
    );
    queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("the GPU finished");
    slice.get_mapped_range().to_vec()
}

fn pixel(pixels: &[u8], width: u32, (x, y): (u32, u32)) -> [u8; 3] {
    let at = ((y * width + x) * 4) as usize;
    [pixels[at], pixels[at + 1], pixels[at + 2]]
}

fn close(found: [u8; 3], expected: [u8; 3], slack: u8) -> bool {
    found
        .iter()
        .zip(expected)
        .all(|(found, expected)| found.abs_diff(expected) <= slack)
}

/// Pure red and middle gray in BT.709 TV range come out as those colors, on a plain screen
/// and on an sRGB one: `cargo test -- --ignored turns_planes_into_colors`.
#[tokio::test]
#[ignore = "needs a GPU"]
async fn turns_planes_into_colors() {
    let gpu = gpu().await;
    for format in [
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    ] {
        let red = render(&gpu, &solid(63, 102, 240), format, (WIDTH, HEIGHT));
        let found = pixel(&red, WIDTH, (480, 270));
        assert!(close(found, [255, 0, 0], 3), "{format:?}: {found:?}");
        let gray = render(&gpu, &solid(126, 128, 128), format, (WIDTH, HEIGHT));
        let found = pixel(&gray, WIDTH, (480, 270));
        assert!(close(found, [128, 128, 128], 2), "{format:?}: {found:?}");
    }
}

/// In a wider widget the picture stays 16:9 in the middle, with the background at its sides:
/// `cargo test -- --ignored leaves_the_sides_of_a_wider_widget`.
#[tokio::test]
#[ignore = "needs a GPU"]
async fn leaves_the_sides_of_a_wider_widget() {
    let gpu = gpu().await;
    // 1280 wide: the 960 wide picture leaves 160 pixels on each side.
    let size = (1280, HEIGHT);
    let pixels = render(
        &gpu,
        &solid(126, 128, 128),
        wgpu::TextureFormat::Rgba8Unorm,
        size,
    );
    assert_eq!(pixel(&pixels, 1280, (100, 270)), [0, 255, 0]);
    assert_eq!(pixel(&pixels, 1280, (1180, 270)), [0, 255, 0]);
    assert!(close(pixel(&pixels, 1280, (170, 270)), [128, 128, 128], 2));
    assert!(close(pixel(&pixels, 1280, (1110, 270)), [128, 128, 128], 2));
}

/// A decoded frame looks as it does when ffmpeg turns it into RGBA itself:
/// `cargo test -- --ignored shows_a_frame_like_ffmpeg`.
#[tokio::test]
#[ignore = "needs a GPU and ffmpeg"]
async fn shows_a_frame_like_ffmpeg() {
    use super::super::decoder::{Decoder, tests as decoding};

    let path = decoding::test_video("colors.mp4");
    let mut decoder = Decoder::start(&path, 1.0).expect("start");
    let frame = decoding::wait_for(&mut decoder, 1.0).expect("a frame");
    let planes = path.with_extension("yuv");
    std::fs::write(&planes, frame.picture.planes.as_slice()).expect("write the planes");

    let made = std::process::Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-f", "rawvideo"])
        .args([
            "-pix_fmt",
            "yuv420p",
            "-s",
            &format!("{WIDTH}x{HEIGHT}"),
            "-i",
        ])
        .arg(&planes)
        .args(["-vf", "scale=in_color_matrix=bt709:in_range=tv"])
        .args(["-pix_fmt", "rgba", "-f", "rawvideo", "pipe:1"])
        .output()
        .expect("ffmpeg");
    assert!(made.status.success());
    let expected = made.stdout;

    let gpu = gpu().await;
    let found = render(
        &gpu,
        &frame.picture,
        wgpu::TextureFormat::Rgba8Unorm,
        (WIDTH, HEIGHT),
    );
    assert_eq!(found.len(), expected.len());
    let difference: u64 = found
        .iter()
        .zip(&expected)
        .enumerate()
        .filter(|(at, _)| at % 4 != 3)
        .map(|(_, (found, expected))| u64::from(found.abs_diff(*expected)))
        .sum();
    let mean = difference as f64 / (WIDTH * HEIGHT * 3) as f64;
    assert!(mean < 2.0, "off by {mean:.2} on average");
    let _ = std::fs::remove_dir_all(path.parent().expect("dir"));
}
