#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod host_tools;

fn main() -> tauri::Result<()> {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            host_tools::host_tools,
            host_tools::open_xiaomi_routing,
            host_tools::open_camera_access
        ])
        .setup(|app| {
            if !tauri::is_dev() {
                start_local_api(app)?;
            }
            Ok(())
        })
        .run(tauri::generate_context!())
}

fn start_local_api(app: &tauri::App) -> std::io::Result<()> {
    use std::{env, fs, io, net::TcpListener, path::PathBuf};
    use tauri::Manager;
    use vigelaris_server::{DESKTOP_ADDRESS, desktop_router, serve_desktop};

    let listener = TcpListener::bind(DESKTOP_ADDRESS)?;
    listener.set_nonblocking(true)?;
    let config_dir = app.path().app_config_dir().map_err(io::Error::other)?;
    let config = match env::var("VIGELARIS_LIVE_CAMERAS") {
        Ok(config) => Some(config),
        Err(env::VarError::NotPresent) => match fs::read_to_string(config_dir.join("cameras.json"))
        {
            Ok(config) => Some(config),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        },
        Err(error) => return Err(io::Error::new(io::ErrorKind::InvalidInput, error)),
    };
    let worker = env::var_os("VIGELARIS_MJPEG_WORKER")
        .map(PathBuf::from)
        .or_else(|| {
            #[cfg(target_os = "linux")]
            return app
                .path()
                .resolve("mjpeg-worker.py", tauri::path::BaseDirectory::Resource)
                .ok()
                .filter(|path| path.is_file());
            #[cfg(not(target_os = "linux"))]
            None
        });
    let app = desktop_router(config_dir.join("settings.json"), config.as_deref(), worker)?;
    tauri::async_runtime::spawn(async move {
        if let Err(error) = serve_desktop(listener, app).await {
            eprintln!("Vigelaris API: {error}");
        }
    });
    Ok(())
}
