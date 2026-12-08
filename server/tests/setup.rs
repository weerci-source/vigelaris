use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use tower::ServiceExt;
use vigelaris_server::desktop_router;

async fn request(
    app: &Router,
    method: &str,
    path: &str,
    data: Option<Value>,
) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("host", "127.0.0.1:4318")
                .header("origin", "tauri://localhost")
                .header("content-type", "application/json")
                .body(
                    data.map(|data| Body::from(data.to_string()))
                        .unwrap_or_default(),
                )
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 32768).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn desktop_profiles_and_gateway_port_survive_restart_with_same_id() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let app = desktop_router(path.clone(), None, None).unwrap();
    let (_, empty) = request(&app, "GET", "/api/v1/cameras", None).await;
    assert_eq!(empty["data"], json!([]));

    let (status, _) = request(
        &app,
        "PUT",
        "/api/v1/setup",
        Some(json!({"gateway_port": 7999})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, created) = request(
        &app,
        "POST",
        "/api/v1/setup/cameras",
        Some(json!({"name":"Холл", "stream":"hall"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let id = created["data"]["id"].as_str().unwrap();
    let profile = format!("/api/v1/setup/cameras/{id}");

    let (status, updated) = request(
        &app,
        "PUT",
        &profile,
        Some(json!({"name":"Камера в холле", "stream":"hall-2"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["data"]["id"], id);
    let (status, invalid) = request(
        &app,
        "POST",
        "/api/v1/setup/cameras",
        Some(json!({"name":"Другая камера", "stream":"hall-2"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(invalid["error"]["key"], "setup_alias_duplicate");

    let app = desktop_router(path.clone(), None, None).unwrap();
    let (_, config) = request(&app, "GET", "/api/v1/setup", None).await;
    assert_eq!(config["data"]["gateway_port"], 7999);
    assert_eq!(config["data"]["cameras"][0]["id"], id);
    assert_eq!(config["data"]["cameras"][0]["stream"], "hall-2");
    let (_, cameras) = request(&app, "GET", "/api/v1/cameras", None).await;
    assert_eq!(cameras["data"][0]["connection"], "unknown");
    assert_eq!(cameras["data"][0]["capabilities"]["live_video"], true);

    assert_eq!(
        request(&app, "DELETE", &profile, None).await.0,
        StatusCode::OK
    );
    let app = desktop_router(path, None, None).unwrap();
    let (_, data) = request(&app, "GET", "/api/v1/cameras", None).await;
    assert_eq!(data["data"], json!([]));
}

#[tokio::test]
async fn a_failed_file_save_does_not_change_runtime_configuration() {
    let dir = tempfile::tempdir().unwrap();
    let blocked = dir.path().join("blocked-file");
    let app = desktop_router(blocked.join("settings.json"), None, None).unwrap();
    std::fs::write(blocked, b"not a directory").unwrap();
    assert_eq!(
        request(
            &app,
            "PUT",
            "/api/v1/setup",
            Some(json!({"gateway_port": 7999}))
        )
        .await
        .0,
        StatusCode::INTERNAL_SERVER_ERROR
    );
    let (_, config) = request(&app, "GET", "/api/v1/setup", None).await;
    assert_eq!(config["data"]["gateway_port"], 1984);
}

#[tokio::test]
async fn desktop_preview_reports_source_timeout_without_returning_gateway_details() {
    let gateway = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = gateway.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        let routes = Router::new().route(
            "/api/stream.mp4",
            axum::routing::get(|| async {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "streams: read udp4 0.0.0.0:42476: i/o timeout\n",
                )
            }),
        );
        axum::serve(gateway, routes).await.unwrap();
    });

    let dir = tempfile::tempdir().unwrap();
    let app = desktop_router(dir.path().join("settings.json"), None, None).unwrap();
    request(
        &app,
        "PUT",
        "/api/v1/setup",
        Some(json!({"gateway_port":port})),
    )
    .await;
    let (_, camera) = request(
        &app,
        "POST",
        "/api/v1/setup/cameras",
        Some(json!({"name":"Холл", "stream":"hall"})),
    )
    .await;
    let id = camera["data"]["id"].as_str().unwrap();
    for (method, path) in [
        ("GET", format!("/media/v1/preview/{id}/live")),
        ("POST", format!("/api/v1/setup/cameras/{id}/check")),
    ] {
        let (status, data) = request(&app, method, &path, None).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(data["error"]["key"], "preview_source_timeout");
        assert!(!data.to_string().contains("42476"));
    }
    task.abort();
}

#[tokio::test]
async fn migrates_camera_and_persists_placement_after_verified_video() {
    let gateway = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = gateway.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        let routes = Router::new().route(
            "/api/stream.mp4",
            axum::routing::get(|| async {
                (
                    [("content-type", "video/mp4")],
                    &b"\x00\x00\x00\x08ftyp\x00\x00\x00\x09mdat\x01"[..],
                )
            }),
        );
        axum::serve(gateway, routes).await.unwrap();
    });
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("settings.json");
    let id = uuid::Uuid::new_v4();
    std::fs::write(
        &path,
        json!({
            "version": 1, "gateway_port":port, "cameras":[{"id":id,"name":"Холл","stream":"hall"}],
        })
        .to_string(),
    )
    .unwrap();

    let app = desktop_router(path.clone(), None, None).unwrap();
    let (_, setup) = request(&app, "GET", "/api/v1/setup", None).await;
    assert_eq!(
        setup["data"]["cameras"][0]["board_id"],
        setup["data"]["boards"][0]["id"]
    );
    assert_eq!(setup["data"]["cameras"][0]["id"], json!(id));

    let (status, board) = request(
        &app,
        "POST",
        "/api/v1/setup/boards",
        Some(json!({"name":"Дача"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let board_id = board["data"]["id"].clone();
    let placement = format!("/api/v1/setup/cameras/{id}/board");
    let (status, error) =
        request(&app, "PUT", &placement, Some(json!({"board_id":board_id}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["key"], "setup_camera_unverified");
    assert_eq!(
        request(
            &app,
            "POST",
            &format!("/api/v1/setup/cameras/{id}/check"),
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        request(&app, "PUT", &placement, Some(json!({"board_id":board_id})))
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        request(&app, "PUT", &placement, Some(json!({}))).await.0,
        StatusCode::BAD_REQUEST
    );

    let app = desktop_router(path, None, None).unwrap();
    let (_, setup) = request(&app, "GET", "/api/v1/setup", None).await;
    assert_eq!(setup["data"]["cameras"][0]["board_id"], board_id);
    assert_eq!(setup["data"]["cameras"][0]["id"], json!(id));
    assert_eq!(setup["data"]["boards"][1]["name"], "Дача");
    task.abort();
}
