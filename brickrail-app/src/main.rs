//! The desktop app: the daemon with a window. The daemon is started as the
//! daemon binary starts it, and the window is a webview on the address it
//! serves, one more client of it. See "Deployments" in
//! `docs/design/architecture.md`.

use brickrail_host::daemon::{DaemonError, DaemonOptions, start_daemon};
use clap::Parser;
use tauri::{WebviewUrl, WebviewWindowBuilder};

#[cfg(target_os = "linux")]
mod touchpad_pinch;

#[derive(Parser)]
#[command(
    about = "Hosts a brickrail layout, serves the web UI and its socket, and shows the UI in a window"
)]
struct Args {
    #[command(flatten)]
    daemon: DaemonOptions,
}

fn main() -> Result<(), DaemonError> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let args = Args::parse();
    // The daemon's tasks run on this runtime for as long as the window is
    // there.
    let daemon_runtime = tokio::runtime::Runtime::new()?;
    let daemon = daemon_runtime.block_on(start_daemon(args.daemon))?;
    let web_ui_url = daemon.local_url().parse()?;
    let daemon_shutdown = daemon.shutdown();
    let app = tauri::Builder::default()
        .setup(move |app| {
            let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(web_ui_url))
                .title("Brickrail")
                .inner_size(1280.0, 800.0)
                .build()?;
            #[cfg(target_os = "linux")]
            touchpad_pinch::send_pinches_to_page_as_wheel_events(&window)?;
            #[cfg(not(target_os = "linux"))]
            let _ = window;
            Ok(())
        })
        .build(tauri::generate_context!())?;
    // A daemon that has ended, as when the process was asked to terminate,
    // takes the window with it.
    let app_handle = app.handle().clone();
    daemon_runtime.spawn(async move {
        if let Err(error) = daemon.wait_until_serving_ends().await {
            log::error!("the daemon stopped serving: {error}");
        }
        app_handle.exit(0);
    });
    // The app ends the daemon as it exits, as when the window is closed, so
    // the daemon lets go of the hubs first.
    app.run(move |_, event| {
        if let tauri::RunEvent::Exit = event {
            daemon_runtime.block_on(daemon_shutdown.clone().shut_down());
        }
    });
    Ok(())
}
