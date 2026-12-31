#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod device;
mod protocol;
mod ui;

use gpui::*;

use crate::ui::app::RapooApp;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    // Read-only hardware diagnostic mode: `rust-rapoo --probe`
    if std::env::args().any(|arg| arg == "--probe") {
        if let Err(err) = device::run_cli_probe() {
            eprintln!("Probe failed: {err}");
            std::process::exit(1);
        }
        return;
    }

    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1080.0), px(720.0)), cx);
        let open_task = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(880.0), px(580.0))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Rapoo Mouse Configurator".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_window, cx| cx.new(RapooApp::new),
        );
        cx.spawn(async move |_cx| {
            if let Err(err) = open_task.await {
                log::error!("Failed to open GPUI window: {err:?}");
            }
        })
        .detach();
        cx.activate(true);
    });
}
