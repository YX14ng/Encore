//! A prototype of Encore's main window in GPUI 0.3.0, with the made-up sample songs. Run it
//! with `cargo run --release`; it opens one window and plays nothing.

mod assets;
mod backdrop;
mod data;
mod home;
mod lyrics_panel;
mod player_bar;
mod shell;
#[cfg(test)]
mod shots;
mod sidebar;
mod theme;
mod top_bar;

use gpui::{AppContext, Bounds, WindowBounds, WindowOptions, px, size};

fn main() -> anyhow::Result<()> {
    let sample = data::Sample::load()?;
    let backdrop = backdrop::blurred(&assets::cover(&sample.tracks[0].cover));
    let hour = backdrop::local_hour();
    gpui_platform::application()
        .with_assets(assets::Assets)
        .run(move |cx| {
            if let Err(error) = assets::load_fonts(cx) {
                eprintln!("Inter did not load: {error}");
            }
            let bounds = Bounds::centered(None, size(px(1600.0), px(1000.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                app_id: Some("io.github.yx14ng.EncoreGpuiPrototype".into()),
                ..Default::default()
            };
            let opened = cx.open_window(options, move |_, cx| {
                cx.new(|_| shell::Encore::new(sample, hour, backdrop))
            });
            cx.spawn(async move |cx| {
                if let Err(error) = opened.await {
                    eprintln!("the window did not open: {error}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
    Ok(())
}
