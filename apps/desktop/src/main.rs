#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod catalog;
mod demo;
mod discovery;
mod game;
mod ui;
mod widgets;
use demo::Demo;
use gpui::{App, Bounds, QuitMode, WindowBounds, WindowOptions, prelude::*, px, size};
use ui::Launcher;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt().init();
    let runtime = tokio::runtime::Runtime::new()?;
    let _guard = runtime.enter();
    let demo = Demo::load()?;
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let dimensions = size(px(864.), px(514.));
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None, dimensions, cx,
                ))),
                window_min_size: Some(dimensions),
                titlebar: None,
                ..Default::default()
            };
            tracing::info!("启动 CosyLauncher");
            cx.open_window(options, |window, cx| {
                window.set_window_title("CosyLauncher");
                cx.new(|cx| Launcher::start(demo, cx))
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
    Ok(())
}
