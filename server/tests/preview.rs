use std::{path::Path, sync::Arc};

use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    http::{Request, StatusCode, header},
    response::Response,
};
use serde_json::{Value, json};
use tower::ServiceExt;
use vigelaris_server::{load_clip, mock_router, synthetic_router};

const ONLINE: &str = "00000000-0000-0000-0000-000000000001";
const OFFLINE: &str = "00000000-0000-0000-0000-000000000003";
const FIXTURE: &[u8] = b"\0\0\0\x14ftypisom\0\0\0\0isom";

async fn call(
    app: &Router,
    method: &str,
    path: &str,
    range: Option<&str>,
    origin: &str,
) -> Response {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, "127.0.0.1:4317")
        .header(header::ORIGIN, origin);
    if let Some(range) = range {
        request = request.header(header::RANGE, range);
    }
    app.clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap()
}

async fn get(app: &Router, path: &str) -> Response {
    call(app, "GET", path, None, "http://127.0.0.1:1420").await
}

async fn body(response: Response) -> Bytes {
    to_bytes(response.into_body(), 16 * 1024 * 1024)
        .await
        .unwrap()
}

async fn json_body(response: Response) -> Value {
    serde_json::from_slice(&body(response).await).unwrap()
}

#[tokio::test]
async fn synthetic_clip_is_served_exactly() {
    let clip = match std::env::var_os("VIGELARIS_TEST_DEMO_VIDEO") {
        Some(path) => load_clip(Path::new(&path)).unwrap(),
        None => Arc::from(FIXTURE),
    };
    let app = synthetic_router(clip.clone());
    let control = get(&app, &format!("/api/v1/cameras/{ONLINE}/preview")).await;
    assert_eq!(
        json_body(control).await,
        json!({"ok":true,"data":{"kind":"synthetic_mp4"}})
    );

    let path = format!("/media/v1/preview/{ONLINE}");
    let res = get(&app, &path).await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()[header::CONTENT_TYPE], "video/mp4");
    assert_eq!(res.headers()[header::ACCEPT_RANGES], "bytes");
    assert_eq!(
        res.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN],
        "http://127.0.0.1:1420"
    );
    assert_eq!(res.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(body(res).await.as_ref(), clip.as_ref());

    let res = call(&app, "HEAD", &path, Some("bytes=1-3"), "tauri://localhost").await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.headers()[header::CONTENT_LENGTH],
        clip.len().to_string()
    );
    assert!(body(res).await.is_empty());
}

#[tokio::test]
async fn video_ranges_match_requested_bytes() {
    let app = synthetic_router(Arc::from(FIXTURE));
    let path = format!("/media/v1/preview/{ONLINE}");

    for (header, range, response_range) in [
        ("bytes=4-7", 4..8, "bytes 4-7/20"),
        ("bytes=16-", 16..20, "bytes 16-19/20"),
        ("bytes=-4", 16..20, "bytes 16-19/20"),
        ("bytes=18-500", 18..20, "bytes 18-19/20"),
    ] {
        let response = call(&app, "GET", &path, Some(header), "tauri://localhost").await;
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(response.headers()[header::CONTENT_RANGE], response_range);
        assert_eq!(
            response.headers()[header::CONTENT_LENGTH],
            range.len().to_string()
        );
        assert_eq!(body(response).await.as_ref(), &FIXTURE[range]);
    }

    let response = call(&app, "GET", &path, Some("bytes=20-"), "tauri://localhost").await;
    assert_eq!(response.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(response.headers()[header::CONTENT_RANGE], "bytes */20");
    assert_eq!(
        json_body(response).await["error"]["key"],
        "preview_range_invalid"
    );
}

#[tokio::test]
async fn one_camera_failure_does_not_remove_other_previews() {
    let app = synthetic_router(Arc::from(FIXTURE));
    let healthy_path = format!("/media/v1/preview/{ONLINE}");
    let offline_path = format!("/media/v1/preview/{OFFLINE}");
    let (healthy, offline) = tokio::join!(get(&app, &healthy_path), get(&app, &offline_path));
    assert_eq!(offline.status(), StatusCode::SERVICE_UNAVAILABLE);
    let response = json_body(offline).await;
    assert_eq!(response["error"]["key"], "preview_unavailable");
    assert!(uuid::Uuid::parse_str(response["error"]["request_id"].as_str().unwrap()).is_ok());
    assert_eq!(body(healthy).await, FIXTURE);

    let deleted = call(
        &app,
        "DELETE",
        &format!("/api/v1/cameras/{OFFLINE}"),
        None,
        "tauri://localhost",
    )
    .await;
    assert_eq!(deleted.status(), StatusCode::OK);
    assert_eq!(
        get(&app, &offline_path).await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(body(get(&app, &healthy_path).await).await, FIXTURE);
}

#[tokio::test]
async fn preview_is_opt_in_and_media_has_the_same_origin_policy_as_api() {
    let path = format!("/media/v1/preview/{ONLINE}");
    let default = get(&mock_router(), &path).await;
    assert_eq!(default.status(), StatusCode::NOT_FOUND);
    assert_eq!(json_body(default).await["error"]["key"], "preview_disabled");

    let app = synthetic_router(Arc::from(FIXTURE));
    let cameras = json_body(get(&app, "/api/v1/cameras").await).await;
    assert_eq!(cameras["data"][0]["synthetic_preview"], true);
    assert_eq!(cameras["data"][0]["capabilities"]["live_video"], false);

    let denied = call(&app, "GET", &path, Some("bytes=0-4"), "https://example.com").await;
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    assert!(
        denied
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none()
    );
}
