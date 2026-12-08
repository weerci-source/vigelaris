use std::{io, net::SocketAddr, sync::Arc};

use adapter_mock::{MockCameraProvider, SyntheticPreview};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Request, State, rejection::JsonRejection},
    http::{HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get},
};
use core_api::{
    AddCamera, CameraRegistry,
    response::{ApiError, DispatchResponse},
};
use core_models::{CameraId, error::CoreError, keys};
use tower_http::cors::CorsLayer;
use uuid::Uuid;

mod live;
mod mjpeg;
mod preview;
mod setup;

pub use live::{live_router, live_router_with_mjpeg};
pub use preview::load_clip;
pub use setup::desktop_router;

pub const ADDRESS: SocketAddr =
    SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 4317);
pub const DESKTOP_ADDRESS: SocketAddr =
    SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 4318);
const HOSTS: [&str; 2] = ["127.0.0.1:4317", "127.0.0.1:4318"];
const ORIGINS: [&str; 3] = [
    "http://127.0.0.1:1420",
    "tauri://localhost",
    "http://tauri.localhost",
];

pub fn mock_router() -> Router {
    router(CameraRegistry::new(
        MockCameraProvider::cameras(),
        MockCameraProvider,
    ))
}

pub fn synthetic_router(clip: Arc<[u8]>) -> Router {
    router(
        CameraRegistry::new(MockCameraProvider::cameras(), MockCameraProvider)
            .with_preview(SyntheticPreview::new(clip)),
    )
}

pub fn router(registry: CameraRegistry) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(ORIGINS.map(HeaderValue::from_static))
        .allow_methods([
            Method::GET,
            Method::HEAD,
            Method::POST,
            Method::DELETE,
            Method::PUT,
        ])
        .allow_headers([header::CONTENT_TYPE, header::RANGE]);

    Router::new()
        .route("/api/v1/cameras", get(list).post(add))
        .route("/api/v1/cameras/{id}", delete(remove))
        .route("/api/v1/cameras/{id}/preview", get(preview::describe))
        .route("/api/v1/setup", get(setup::describe).put(setup::network))
        .route(
            "/api/v1/setup/xiaomi/auth",
            axum::routing::post(setup::xiaomi::auth),
        )
        .route(
            "/api/v1/setup/xiaomi/accounts",
            get(setup::xiaomi::accounts),
        )
        .route(
            "/api/v1/setup/xiaomi/catalog",
            axum::routing::post(setup::xiaomi::catalog),
        )
        .route(
            "/api/v1/setup/xiaomi/import",
            axum::routing::post(setup::xiaomi::import),
        )
        .route(
            "/api/v1/setup/boards",
            axum::routing::post(setup::create_board),
        )
        .route(
            "/api/v1/setup/boards/{id}",
            axum::routing::put(setup::rename_board),
        )
        .route(
            "/api/v1/setup/cameras/{id}/board",
            axum::routing::put(setup::place),
        )
        .route("/api/v1/setup/streams", get(setup::streams))
        .route(
            "/api/v1/setup/streams/import",
            axum::routing::post(setup::import),
        )
        .route("/api/v1/setup/cameras", axum::routing::post(setup::create))
        .route(
            "/api/v1/setup/cameras/{id}",
            delete(setup::remove).put(setup::update),
        )
        .route(
            "/api/v1/setup/cameras/{id}/check",
            axum::routing::post(setup::check),
        )
        .route("/media/v1/preview/{id}", get(preview::serve))
        .route("/media/v1/preview/{id}/live", get(live::serve))
        .route("/media/v1/preview/mjpeg/{id}", get(live::serve_mjpeg))
        .fallback(|| async {
            failure(
                StatusCode::NOT_FOUND,
                CoreError::validation(keys::api::NOT_FOUND),
            )
        })
        .method_not_allowed_fallback(|| async {
            failure(
                StatusCode::METHOD_NOT_ALLOWED,
                CoreError::validation(keys::api::METHOD_NOT_ALLOWED),
            )
        })
        .with_state(Arc::new(registry))
        .layer(DefaultBodyLimit::max(4096))
        .layer(cors)
        .layer(middleware::from_fn(local_request))
}

async fn local_request(request: Request, next: Next) -> Response {
    let headers = request.headers();
    let host_ok = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok())
        .is_some_and(|host| HOSTS.contains(&host));
    let origin_ok = headers
        .get(header::ORIGIN)
        .is_none_or(|origin| ORIGINS.iter().any(|allowed| origin == *allowed));

    if !host_ok || !origin_ok {
        return failure(
            StatusCode::FORBIDDEN,
            CoreError::validation(keys::api::FORBIDDEN),
        );
    }

    let mut response = next.run(request).await;
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

pub async fn serve_desktop(listener: std::net::TcpListener, app: Router) -> io::Result<()> {
    let listener = tokio::net::TcpListener::from_std(listener)?;
    axum::serve(listener, app).await
}

async fn list(State(registry): State<Arc<CameraRegistry>>) -> Response {
    match registry.list() {
        Ok(cameras) => Json(DispatchResponse::ok(cameras)).into_response(),
        Err(error) => failure(StatusCode::INTERNAL_SERVER_ERROR, error),
    }
}

async fn add(
    State(registry): State<Arc<CameraRegistry>>,
    input: Result<Json<AddCamera>, JsonRejection>,
) -> Response {
    let Json(input) = match input {
        Ok(input) => input,
        Err(error) => {
            let status = error.status();
            let key = match status {
                StatusCode::UNSUPPORTED_MEDIA_TYPE => keys::api::JSON_REQUIRED,
                StatusCode::PAYLOAD_TOO_LARGE => keys::api::BODY_TOO_LARGE,
                _ => keys::api::INVALID_BODY,
            };
            return failure(status, CoreError::parse(key));
        }
    };

    match registry.add(input) {
        Ok(camera) => (StatusCode::CREATED, Json(DispatchResponse::ok(camera))).into_response(),
        Err(error) => registry_failure(error),
    }
}

async fn remove(
    State(registry): State<Arc<CameraRegistry>>,
    id: Result<Path<Uuid>, axum::extract::rejection::PathRejection>,
) -> Response {
    let Ok(Path(id)) = id else {
        return failure(
            StatusCode::BAD_REQUEST,
            CoreError::parse(keys::api::INVALID_ID),
        );
    };

    match registry.remove(CameraId::from_uuid(id)) {
        Ok(()) => Json(DispatchResponse::ok(())).into_response(),
        Err(error) => registry_failure(error),
    }
}

fn registry_failure(error: CoreError) -> Response {
    use core_models::error::ErrorCode;

    let status = match error.code() {
        ErrorCode::ValidationError => StatusCode::UNPROCESSABLE_ENTITY,
        ErrorCode::CameraError if error.key() == keys::camera::NOT_FOUND => StatusCode::NOT_FOUND,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };
    failure(status, error)
}

fn failure(status: StatusCode, error: CoreError) -> Response {
    failure_with_camera(status, error, None)
}

fn failure_with_camera(status: StatusCode, error: CoreError, camera: Option<Uuid>) -> Response {
    let request_id = Uuid::new_v4();
    let context = camera
        .map(|id| format!(" operation=preview camera_id={id}"))
        .unwrap_or_default();
    let key = error.key();
    if let Some(message) = error.technical_message() {
        eprintln!(
            "request_id={request_id} status={status} key={key}{context} at {}: {message}",
            error.location()
        );
    } else {
        eprintln!("request_id={request_id} status={status} key={key}{context}");
    }

    let mut api = ApiError::from(&error);
    api.request_id = Some(request_id);
    (status, Json(DispatchResponse::<()>::err(api))).into_response()
}
