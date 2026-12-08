use std::{env, path::Path};

use vigelaris_server::{ADDRESS, load_clip, mock_router, synthetic_router};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = match env::var_os("VIGELARIS_DEMO_VIDEO") {
        Some(path) => synthetic_router(load_clip(Path::new(&path)).map_err(|error| {
            std::io::Error::new(error.kind(), format!("VIGELARIS_DEMO_VIDEO: {error}"))
        })?),
        None => mock_router(),
    };
    let listener = tokio::net::TcpListener::bind(ADDRESS).await?;
    eprintln!("Vigelaris mock API: http://{ADDRESS}");
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            if let Err(error) = tokio::signal::ctrl_c().await {
                eprintln!("Shutdown signal unavailable: {error}");
            }
        })
        .await
}
