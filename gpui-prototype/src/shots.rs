//! Screenshots of the prototype drawn offscreen, with no window on the desktop, to set beside
//! the iced Encore's: `cargo test --release shots -- --nocapture` writes them to
//! `~/.cache/encore-gpui-shots`.

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{AppContext, HeadlessAppContext, px, size};

use crate::{assets, backdrop, data, shell};

fn out_dir() -> PathBuf {
    let dir = PathBuf::from(std::env::var("HOME").expect("HOME")).join(".cache/encore-gpui-shots");
    std::fs::create_dir_all(&dir).expect("shots folder");
    dir
}

/// Draws the window `width` by `height` at twice the scale, as the iced shots are, after
/// letting `setup` change the state, and saves it as `name.png`.
fn shot(name: &str, width: f32, height: f32, setup: impl FnOnce(&mut shell::Encore)) {
    let text_system = Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new("Inter"));
    let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(assets::Assets), || {
        gpui_platform::current_headless_renderer()
    });
    cx.update(assets::load_fonts).expect("fonts");

    let sample = data::Sample::load().expect("sample data");
    let backdrop = backdrop::blurred(&assets::cover(&sample.tracks[0].cover));
    let mut encore = shell::Encore::new(sample, 15, backdrop);
    setup(&mut encore);
    let window = cx
        .open_window(size(px(width), px(height)), |_, cx| cx.new(|_| encore))
        .expect("window");
    cx.simulate_window_scale_factor_change(window.into(), 2.0);
    // A few frames: images load in the background and the lyrics move to their place once
    // measured.
    for _ in 0..6 {
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, _| window.refresh())
            .expect("refresh");
    }
    cx.run_until_parked();
    let image = cx.capture_screenshot(window.into()).expect("screenshot");
    let path = out_dir().join(format!("{name}.png"));
    image.save(&path).expect("save");
    eprintln!("wrote {}", path.display());
}

/// The graphics libraries this process loaded while drawing: whether GPUI pulled in GL as
/// well as Vulkan.
fn graphics_libraries() -> Vec<String> {
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap_or_default();
    let mut libraries: Vec<String> = maps
        .lines()
        .filter_map(|line| line.rsplit('/').next())
        .filter(|name| {
            [
                "libGL",
                "libEGL",
                "libGLX",
                "libvulkan",
                "libnvidia-egl",
                "libnvidia-glcore",
                "libGLES",
            ]
            .iter()
            .any(|lib| name.starts_with(lib))
        })
        .map(str::to_string)
        .collect();
    libraries.sort();
    libraries.dedup();
    libraries
}

#[test]
fn shots() {
    shot("home", 1600.0, 1000.0, |_| {});
    shot("home-1300", 1300.0, 900.0, |_| {});
    shot("folded", 1600.0, 1000.0, |encore| {
        encore.toggle(shell::Section::Library);
        encore.selected = shell::Nav::Playlist(1);
    });
    eprintln!("graphics libraries loaded: {:?}", graphics_libraries());
}
