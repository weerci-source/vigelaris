use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use core_api::response::{ApiError, DispatchResponse};
use core_models::error::CoreError;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;
use vigelaris_server::mock_router;

const CAMERAS: &str = "/api/v1/cameras";

async fn call(app: &Router, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
    let builder = Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, "127.0.0.1:4317");

    let request = match body {
        Some(body) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string())),
        None => builder.body(Body::empty()),
    }
    .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let bytes = to_bytes(response.into_body(), 32 * 1024).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn camera_snapshot_matches_client_contract_and_keeps_healthy_neighbors() {
    let (status, body) = call(&mock_router(), "GET", CAMERAS, None).await;
    assert_eq!(status, StatusCode::OK);
    let expected: Value =
        serde_json::from_str(include_str!("../../tests/contracts/cameras.json")).unwrap();
    assert_eq!(body, expected);
}

#[tokio::test]
async fn registry_supports_more_than_four_cameras_and_can_be_emptied() {
    let app = mock_router();
    let (status, created) = call(&app, "POST", CAMERAS, Some(json!({ "name": "  Двор  " }))).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created["data"]["name"], "Двор");
    let id = Uuid::parse_str(created["data"]["id"].as_str().unwrap()).unwrap();
    assert_eq!(id.get_version_num(), 4);

    let (_, body) = call(&app, "GET", CAMERAS, None).await;
    let cameras = body["data"].as_array().unwrap();
    assert_eq!(cameras.len(), 5);
    assert_eq!(cameras.last().unwrap(), &created["data"]);

    for camera in cameras {
        let path = format!("{CAMERAS}/{}", camera["id"].as_str().unwrap());
        assert_eq!(
            call(&app, "DELETE", &path, None).await,
            (StatusCode::OK, json!({"ok":true,"data":null}))
        );
    }
    let (_, empty) = call(&app, "GET", CAMERAS, None).await;
    assert_eq!(empty["data"], json!([]));
    let (status, error) = call(&app, "DELETE", &format!("{CAMERAS}/{id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(error["error"]["key"], "camera_not_found");
}

#[tokio::test]
async fn validation_error_matches_client_contract() {
    let app = mock_router();
    let (status, mut body) = call(
        &app,
        "POST",
        CAMERAS,
        Some(json!({ "name": "я".repeat(81) })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let expected: Value =
        serde_json::from_str(include_str!("../../tests/contracts/validation.json")).unwrap();
    let request_id = Uuid::parse_str(body["error"]["request_id"].as_str().unwrap()).unwrap();
    assert_eq!(request_id.get_version_num(), 4);
    body["error"]["request_id"] = expected["error"]["request_id"].clone();
    assert_eq!(body, expected);

    let (status, error) = call(&app, "POST", CAMERAS, Some(json!({ "name": "  " }))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["error"]["key"], "validation_camera_name_required");
}

#[tokio::test]
async fn invalid_requests_have_a_structured_error_without_echoing_input() {
    let app = mock_router();
    let (status, error) = call(
        &app,
        "POST",
        CAMERAS,
        Some(json!({ "secret": "private-token" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["error"]["key"], "api_invalid_body");
    assert!(!error.to_string().contains("private-token"));

    let (status, error) = call(
        &app,
        "POST",
        CAMERAS,
        Some(json!({ "name": "x".repeat(4096) })),
    )
    .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(error["error"]["key"], "api_body_too_large");

    let (status, error) = call(&app, "DELETE", &format!("{CAMERAS}/oops"), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["key"], "api_invalid_camera_id");

    let (status, _) = call(&app, "PUT", CAMERAS, None).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn loopback_api_rejects_untrusted_origins_and_hosts() {
    let app = mock_router();
    for (host, origin) in [
        ("other.example", "http://127.0.0.1:1420"),
        ("127.0.0.1:4317", "https://other.example"),
        ("127.0.0.1:4317", "null"),
    ] {
        let request = Request::post(CAMERAS)
            .header(header::HOST, host)
            .header(header::ORIGIN, origin)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"name":"blocked"}"#))
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert!(
            response
                .headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .is_none()
        );
    }
    let (_, body) = call(&app, "GET", CAMERAS, None).await;
    assert_eq!(body["data"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn dev_browser_and_tauri_can_preflight() {
    for origin in [
        "http://127.0.0.1:1420",
        "tauri://localhost",
        "http://tauri.localhost",
    ] {
        let request = Request::builder()
            .method("OPTIONS")
            .uri(CAMERAS)
            .header(header::HOST, "127.0.0.1:4317")
            .header(header::ORIGIN, origin)
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
            .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "content-type")
            .body(Body::empty())
            .unwrap();
        let response = mock_router().oneshot(request).await.unwrap();
        assert!(response.status().is_success());
        assert_eq!(
            response.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN],
            origin
        );
        assert!(
            response.headers()[header::ACCESS_CONTROL_ALLOW_METHODS]
                .to_str()
                .unwrap()
                .contains("POST")
        );
    }
}

#[test]
fn internal_diagnostics_are_excluded_from_the_public_error() {
    for (error, severity) in [
        (CoreError::internal("private-path"), "critical"),
        (CoreError::internal_warning("private-path"), "warning"),
    ] {
        let error = error.with_args(vec!["private-path".to_string()]);
        assert_eq!(error.technical_message(), Some("private-path"));
        let response = DispatchResponse::<()>::err(ApiError::from(&error));
        assert_eq!(
            serde_json::to_value(response).unwrap(),
            json!({"ok":false,"error":{
                "key":"internal_error","code":"InternalError","severity":severity,"args":[]
            }})
        );
    }
}
