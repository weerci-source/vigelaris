use tauri::WebviewWindow;

const UNAVAILABLE: &str = "setup_host_tool_unavailable";

fn local_window(window: &WebviewWindow) -> Result<(), &'static str> {
    let url = window.url().map_err(|_| UNAVAILABLE)?;
    if window.label() == "main"
        && !tauri::is_dev()
        && matches!(
            (url.scheme(), url.host_str()),
            ("tauri", Some("localhost")) | ("http", Some("tauri.localhost"))
        )
    {
        return Ok(());
    }
    Err(UNAVAILABLE)
}

#[cfg(target_os = "linux")]
mod linux {
    use super::UNAVAILABLE;
    use std::{env, path::PathBuf, process::Command, thread};
    use tauri::{Manager, WebviewWindow, path::BaseDirectory};

    pub fn resource(window: &WebviewWindow, environment: &str, path: &str) -> Option<PathBuf> {
        env::var_os(environment)
            .map(PathBuf::from)
            .or_else(|| {
                window
                    .app_handle()
                    .path()
                    .resolve(path, BaseDirectory::Resource)
                    .ok()
            })
            .filter(|file| file.is_absolute() && file.is_file())
    }

    pub fn launch(command: &mut Command) -> Result<(), &'static str> {
        let mut child = command.spawn().map_err(|_| UNAVAILABLE)?;
        thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}

#[tauri::command]
pub fn host_tools(window: WebviewWindow) -> Vec<&'static str> {
    #[cfg(target_os = "linux")]
    if local_window(&window).is_ok() {
        let mut available = Vec::new();
        if linux::resource(&window, "VIGELARIS_ROUTING_GUI", "routing/gui.py").is_some() {
            available.push("xiaomi_routing");
        }
        if std::path::Path::new("/usr/bin/xfce4-terminal").is_file()
            && linux::resource(
                &window,
                "VIGELARIS_CAMERA_WATCH",
                "diagnostics/probe-c300-firewall.py",
            )
            .is_some()
        {
            available.push("c300_access");
            if std::path::Path::new("/usr/sbin/ufw").is_file()
                && linux::resource(&window, "VIGELARIS_C300_UFW", "diagnostics/c300-ufw.py")
                    .is_some()
            {
                available.push("c300_ufw");
            }
        }
        return available;
    }
    let _ = window;
    Vec::new()
}

#[tauri::command]
pub fn open_xiaomi_routing(window: WebviewWindow) -> Result<(), &'static str> {
    local_window(&window)?;
    #[cfg(target_os = "linux")]
    {
        use tauri::Manager;
        let script = linux::resource(&window, "VIGELARIS_ROUTING_GUI", "routing/gui.py")
            .ok_or(UNAVAILABLE)?;
        let mut command = std::process::Command::new("/usr/bin/python3");
        command.arg("-B").arg(script);
        if std::env::var_os("VIGELARIS_ROUTING_GUI").is_none() {
            let state = window
                .app_handle()
                .path()
                .app_config_dir()
                .map_err(|_| UNAVAILABLE)?
                .join("xiaomi-routing");
            command.env("VIGELARIS_ROUTING_STATE_DIR", state);
        }
        linux::launch(&mut command)
    }
    #[cfg(not(target_os = "linux"))]
    Err(UNAVAILABLE)
}

#[tauri::command]
pub fn open_camera_access(
    window: WebviewWindow,
    address: String,
    alias: String,
    name: String,
    persistent: bool,
) -> Result<(), &'static str> {
    local_window(&window)?;
    #[cfg(target_os = "linux")]
    {
        let address: std::net::Ipv4Addr = address
            .trim()
            .parse()
            .map_err(|_| "setup_camera_address_invalid")?;
        if !address.is_private() {
            return Err("setup_camera_address_invalid");
        }
        if alias.is_empty()
            || alias.len() > 80
            || !alias
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
            || name.trim().is_empty()
            || name.chars().count() > 80
            || name.chars().any(char::is_control)
        {
            return Err(UNAVAILABLE);
        }
        let (environment, path) = if persistent {
            ("VIGELARIS_C300_UFW", "diagnostics/c300-ufw.py")
        } else {
            (
                "VIGELARIS_CAMERA_WATCH",
                "diagnostics/probe-c300-firewall.py",
            )
        };
        let script = linux::resource(&window, environment, path).ok_or(UNAVAILABLE)?;
        let mut command = std::process::Command::new("/usr/bin/xfce4-terminal");
        command
            .args(["--hold", "--execute", "/usr/bin/python3", "-B"])
            .arg(script)
            .arg(format!("--camera={address}"))
            .arg(format!("--stream={alias}"));
        if persistent {
            command.arg("--apply");
        } else {
            command
                .args(["--watch", "90", "--app-port", "4318"])
                .arg(format!("--app-camera={name}"));
        }
        linux::launch(&mut command)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (address, alias, name, persistent);
        Err(UNAVAILABLE)
    }
}
