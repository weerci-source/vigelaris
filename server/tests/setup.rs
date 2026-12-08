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

#[derive(Default)]
struct XiaomiFixture {
    authenticated: bool,
    stream: Option<(String, String)>,
    verification_count: usize,
    added: usize,
    removed: usize,
}

async fn xiaomi_gateway() -> (
    u16,
    std::sync::Arc<std::sync::Mutex<XiaomiFixture>>,
    tokio::task::JoinHandle<()>,
) {
    use axum::{
        Form, Json,
        extract::{Query, State},
        response::IntoResponse,
        routing::{get, post},
    };
    use std::{
        collections::HashMap,
        sync::{Arc, Mutex},
    };

    type Fixture = Arc<Mutex<XiaomiFixture>>;
    let gateway = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = gateway.local_addr().unwrap().port();
    let state: Fixture = Arc::default();
    let router = Router::new()
        .route("/api/xiaomi", post(|State(state): State<Fixture>, Form(post): Form<HashMap<String, String>>| async move {
            if post.get("username").is_some_and(|user| user == "+0000000000")
                && post.get("password").is_some_and(|password| password == "fake&+ secret=")
            {
                return (StatusCode::UNAUTHORIZED, Json(json!({"captcha":"/9j/2Q=="}))).into_response();
            }
            if post.get("captcha").is_some_and(|code| code == "demo4") {
                return (StatusCode::UNAUTHORIZED, Json(json!({"verify_email":"d***@example.test"}))).into_response();
            }
            if post.get("verify").is_some_and(|code| code == "123456") {
                let mut data = state.lock().unwrap();
                data.authenticated = true;
                data.verification_count += 1;
                return StatusCode::OK.into_response();
            }
            (StatusCode::INTERNAL_SERVER_ERROR, "private upstream details").into_response()
        }).get(|State(state): State<Fixture>, Query(query): Query<HashMap<String, String>>| async move {
            if !state.lock().unwrap().authenticated { return Json(json!([])); }
            if query.is_empty() { return Json(json!(["1000004215"])); }
            assert_eq!(query.get("id").unwrap(), "1000004215");
            assert_eq!(query.get("region").unwrap(), "ru");
            Json(json!({"sources":[
                {"name":"Холл","url":"xiaomi://1000004215:ru@192.168.10.2?did=sample-1&model=xiaomi.camera.c01a01", "info":"private raw info"},
                {"name":"Без адреса","url":"xiaomi://1000004215:ru@?did=sample-2&model=xiaomi.camera.c01a01"},
                {"name":"Внешний","url":"xiaomi://1000004215:ru@8.8.8.8?did=sample-3&model=xiaomi.camera.c01a01"},
                {"name":"Чужой аккаунт","url":"xiaomi://123456:ru@192.168.10.3?did=sample-4&model=xiaomi.camera.c01a01"},
                {"name":"Сторонний поток","url":"exec:fixture"},
                {"url": "invalid"}
            ]}))
        }))
        .route("/api/streams", get(|State(state): State<Fixture>| async move {
            let result = state.lock().unwrap();
            Json(match &result.stream {
                Some((alias, source)) => json!({alias: {"producers":[{"url":source}]}}),
                None => json!({}),
            })
        }).put(|State(state): State<Fixture>, Query(query): Query<HashMap<String, String>>| async move {
            let mut result = state.lock().unwrap();
            result.stream = Some((query["name"].clone(), query["src"].clone()));
            result.added += 1;
            StatusCode::OK
        }).delete(|State(state): State<Fixture>, Query(query): Query<HashMap<String, String>>| async move {
            let mut result = state.lock().unwrap();
            assert_eq!(&query["src"], &result.stream.as_ref().unwrap().0);
            result.stream = None;
            result.removed += 1;
            StatusCode::OK
        }))
        .with_state(state.clone());
    let task = tokio::spawn(async move { axum::serve(gateway, router).await.unwrap() });
    (port, state, task)
}

#[tokio::test]
async fn xiaomi_login_catalog_and_import_are_private_and_reusable() {
    let (port, state, task) = xiaomi_gateway().await;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("settings.json");
    let app = desktop_router(path.clone(), None, None).unwrap();
    let (status, _) = request(
        &app,
        "PUT",
        "/api/v1/setup",
        Some(json!({"gateway_port":port})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let auth = "/api/v1/setup/xiaomi/auth";
    let (status, error) = request(
        &app,
        "POST",
        auth,
        Some(json!({"step":"login","username":"fixture","password":"wrong"})),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(!error.to_string().contains("private upstream"));
    let (status, response) = request(
        &app,
        "POST",
        auth,
        Some(json!({
            "step":"login","username":"+0000000000","password":"fake&+ secret=",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(response["data"]["step"], "captcha");
    let session = &response["data"]["session"];

    let (_, response) = request(
        &app,
        "POST",
        auth,
        Some(json!({
            "step":"captcha","session":session,"code":"demo4",
        })),
    )
    .await;
    assert_eq!(response["data"]["step"], "verify");
    assert_eq!(response["data"]["destination"], "d***@example.test");
    let (_, error) = request(
        &app,
        "POST",
        auth,
        Some(json!({
            "step":"verify","session":uuid::Uuid::new_v4(),"code":"123456",
        })),
    )
    .await;
    assert_eq!(error["error"]["key"], "setup_xiaomi_session_expired");
    assert_eq!(state.lock().unwrap().verification_count, 0);
    let (_, response) = request(
        &app,
        "POST",
        auth,
        Some(json!({
            "step":"verify","session":session,"code":"123456",
        })),
    )
    .await;
    assert_eq!(response["data"]["step"], "complete");

    let (_, accounts) = request(&app, "GET", "/api/v1/setup/xiaomi/accounts", None).await;
    assert_eq!(accounts["data"][0]["suffix"], "4215");
    assert!(!accounts.to_string().contains("1000004215"));
    let (_, catalog) = request(
        &app,
        "POST",
        "/api/v1/setup/xiaomi/catalog",
        Some(json!({
            "account":accounts["data"][0]["id"],"region":"ru",
        })),
    )
    .await;
    let devices = catalog["data"].as_array().unwrap();
    assert_eq!(devices.len(), 3);
    assert!(devices[1]["address"].is_null());
    assert!(devices[2]["address"].is_null());
    let body = catalog.to_string();
    assert!(
        !body.contains("xiaomi://")
            && !body.contains("sample-1")
            && !body.contains("private raw info")
    );

    let import = "/api/v1/setup/xiaomi/import";
    let (_, error) = request(
        &app,
        "POST",
        import,
        Some(json!({"device":devices[1]["id"]})),
    )
    .await;
    assert_eq!(error["error"]["key"], "setup_xiaomi_no_local_address");
    let (status, camera) = request(
        &app,
        "POST",
        import,
        Some(json!({"device":devices[0]["id"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(camera["data"]["board_id"].is_null());
    let (_, same) = request(
        &app,
        "POST",
        import,
        Some(json!({"device":devices[0]["id"]})),
    )
    .await;
    assert_eq!(camera, same);
    assert_eq!(state.lock().unwrap().added, 1);
    let saved = std::fs::read_to_string(path).unwrap();
    assert!(
        !saved.contains("xiaomi://") && !saved.contains("1000004215") && !saved.contains("fake&+")
    );
    task.abort();
}

#[tokio::test]
async fn xiaomi_import_rolls_back_gateway_stream_if_profile_cannot_be_saved() {
    let (port, state, task) = xiaomi_gateway().await;
    state.lock().unwrap().authenticated = true;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("settings.json");
    let app = desktop_router(path.clone(), None, None).unwrap();
    request(
        &app,
        "PUT",
        "/api/v1/setup",
        Some(json!({"gateway_port":port})),
    )
    .await;
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    let (_, accounts) = request(&app, "GET", "/api/v1/setup/xiaomi/accounts", None).await;
    let (_, items) = request(
        &app,
        "POST",
        "/api/v1/setup/xiaomi/catalog",
        Some(json!({
            "account":accounts["data"][0]["id"],"region":"ru",
        })),
    )
    .await;
    let (status, _) = request(
        &app,
        "POST",
        "/api/v1/setup/xiaomi/import",
        Some(json!({
            "device":items["data"][0]["id"],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    let state = state.lock().unwrap();
    assert_eq!((state.added, state.removed), (1, 1));
    assert!(state.stream.is_none());
    task.abort();
}
