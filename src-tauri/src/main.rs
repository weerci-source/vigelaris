#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> tauri::Result<()> {
    tauri::Builder::default()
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
    use vigelaris_server::{DESKTOP_ADDRESS, live_router_with_mjpeg, mock_router, serve_desktop};

    let config_file = app
        .path()
        .app_config_dir()
        .map_err(io::Error::other)?
        .join("cameras.json");
    let config = match env::var("VIGELARIS_LIVE_CAMERAS") {
        Ok(config) => Some(config),
        Err(env::VarError::NotPresent) => match fs::read_to_string(config_file) {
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
    let app = match config {
        Some(config) => live_router_with_mjpeg(&config, 1984, worker)?,
        None => mock_router(),
    };
    let listener = TcpListener::bind(DESKTOP_ADDRESS)?;
    listener.set_nonblocking(true)?;
    tauri::async_runtime::spawn(async move {
        if let Err(error) = serve_desktop(listener, app).await {
            eprintln!("Vigelaris API: {error}");
        }
    });
    Ok(())
}
