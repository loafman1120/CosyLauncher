#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod artwork;
mod catalog;
mod demo;
mod discovery;
mod game;
mod i18n;
mod ui;
mod widgets;
use demo::Demo;
use gpui::{App, Bounds, QuitMode, WindowBounds, WindowOptions, prelude::*, px, size};
use ui::Launcher;
fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let log_directory = dirs::data_local_dir()
        .ok_or("local application data directory is unavailable")?
        .join("CosyLauncher")
        .join("logs");
    std::fs::create_dir_all(&log_directory)?;
    let appender = tracing_appender::rolling::daily(log_directory, "launcher.log");
    let (writer, _log_guard) = tracing_appender::non_blocking(appender);
    tracing_subscriber::fmt()
        .with_writer(writer)
        .with_ansi(false)
        .with_target(true)
        .try_init()?;
    let runtime = tokio::runtime::Runtime::new()?;
    let _guard = runtime.enter();
    let demo = Demo::load()?;
    gpui_platform::application()
        .with_http_client(artwork::ArtworkClient::new(runtime.handle().clone())?)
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
            let Ok(i18n) = i18n::I18n::new() else {
                tracing::error!("failed to load embedded translation resources");
                return;
            };
            tracing::info!(
                locale = i18n.locale().language_tag(),
                "{}",
                i18n.text(i18n::MessageId::LogStart)
            );
            cx.open_window(options, move |window, cx| {
                let title = i18n.text(i18n::MessageId::AppTitle);
                window.set_window_title(&title);
                cx.new(|cx| Launcher::start(demo, i18n, cx))
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
    Ok(())
}
