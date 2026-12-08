use std::{
    env,
    path::{Path, PathBuf},
};

use vigelaris_server::{ADDRESS, live_router_with_mjpeg, load_clip, mock_router, synthetic_router};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let live = env::var_os("VIGELARIS_LIVE_CAMERAS");
    let demo = env::var_os("VIGELARIS_DEMO_VIDEO");
    let app = match (live, demo) {
        (Some(_), Some(_)) => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "VIGELARIS_LIVE_CAMERAS and VIGELARIS_DEMO_VIDEO are mutually exclusive",
            ));
        }
        (Some(config), None) => {
            let port = env::var_os("VIGELARIS_GO2RTC_PORT")
                .map(|value| {
                    value
                        .to_str()
                        .and_then(|value| value.parse::<u16>().ok())
                        .filter(|port| *port != 0 && *port != ADDRESS.port())
                        .ok_or_else(|| {
                            std::io::Error::new(
                                std::io::ErrorKind::InvalidInput,
                                "VIGELARIS_GO2RTC_PORT expects a local gateway port",
                            )
                        })
                })
                .transpose()?
                .unwrap_or(1984);
            live_router_with_mjpeg(
                config.to_str().ok_or_else(|| {
                    std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "VIGELARIS_LIVE_CAMERAS expects UTF-8",
                    )
                })?,
                port,
                env::var_os("VIGELARIS_MJPEG_WORKER").map(PathBuf::from),
            )?
        }
        (None, Some(path)) => synthetic_router(load_clip(Path::new(&path)).map_err(|error| {
            std::io::Error::new(error.kind(), format!("VIGELARIS_DEMO_VIDEO: {error}"))
        })?),
        (None, None) => mock_router(),
    };
    let listener = tokio::net::TcpListener::bind(ADDRESS).await?;
    eprintln!("Vigelaris API: http://{ADDRESS}");
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            if let Err(error) = tokio::signal::ctrl_c().await {
                eprintln!("Shutdown signal unavailable: {error}");
            }
        })
        .await
}
