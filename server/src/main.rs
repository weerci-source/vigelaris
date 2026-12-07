use vigelaris_server::{ADDRESS, mock_router};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(ADDRESS).await?;
    eprintln!("Vigelaris mock API: http://{ADDRESS}");
    axum::serve(listener, mock_router())
        .with_graceful_shutdown(async {
            if let Err(error) = tokio::signal::ctrl_c().await {
                eprintln!("Shutdown signal unavailable: {error}");
            }
        })
        .await
}
