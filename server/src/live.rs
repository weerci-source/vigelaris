use std::io;

use adapter_go2rtc::Go2rtcPreview;
use axum::{
    Extension, Router,
    body::Body,
    extract::{Path, State, rejection::PathRejection},
    http::{Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use core_api::{CameraRegistry, PreviewKind};
use core_models::{Camera, CameraId, error::CoreError, keys};
use core_ports::LivePreview;
use futures_util::TryStreamExt;
use serde::Deserialize;
use std::{collections::HashSet, path::PathBuf, sync::Arc};
use uuid::Uuid;

use crate::{
    mjpeg::{self, MjpegWorker},
    preview::reject_preview,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    name: String,
    stream: String,
}

pub fn live_router(config: &str, port: u16) -> io::Result<Router> {
    live_router_with_mjpeg(config, port, None)
}

pub fn live_router_with_mjpeg(
    config: &str,
    port: u16,
    worker: Option<PathBuf>,
) -> io::Result<Router> {
    let bindings: Vec<Binding> = serde_json::from_str(config).map_err(|_| invalid_binding())?;
    let mut streams = HashSet::new();
    if bindings.is_empty()
        || bindings.iter().any(|binding| {
            let name = binding.name.trim();
            name.is_empty()
                || name.chars().count() > 80
                || name.chars().any(char::is_control)
                || binding.stream.is_empty()
                || binding.stream.len() > 80
                || !binding
                    .stream
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
                || !streams.insert(&binding.stream)
        })
    {
        return Err(invalid_binding());
    }

    let mut cameras = Vec::new();
    let mut sources = Vec::new();
    for binding in bindings {
        let id = CameraId::new();
        cameras.push(Camera {
            id,
            name: binding.name.trim().to_owned(),
        });
        sources.push((id, binding.stream));
    }
    let source = Go2rtcPreview::new(port, sources)
        .map_err(|_| io::Error::other("could not initialize local media client"))?;
    let app = crate::router(
        CameraRegistry::new(cameras, adapter_mock::MockCameraProvider).with_live(source),
    );
    if let Some(worker) = worker {
        return Ok(app.layer(Extension(MjpegWorker::new(worker)?)));
    }
    Ok(app)
}

fn invalid_binding() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "VIGELARIS_LIVE_CAMERAS expects unique local stream aliases and valid camera names",
    )
}

pub(crate) async fn serve(
    State(registry): State<Arc<CameraRegistry>>,
    id: Result<Path<Uuid>, PathRejection>,
    method: Method,
) -> Response {
    let Ok(Path(id)) = id else {
        return reject_preview((None, CoreError::parse(keys::api::INVALID_ID)));
    };
    let camera = CameraId::from_uuid(id);
    if method == Method::HEAD {
        return match registry.preview_kind(camera) {
            Ok(PreviewKind::LiveMp4) => ([(header::CONTENT_TYPE, "video/mp4")], ()).into_response(),
            Ok(PreviewKind::SyntheticMp4) => {
                reject_preview((Some(id), CoreError::camera(keys::preview::DISABLED)))
            }
            Err(error) => reject_preview((Some(id), error)),
        };
    }
    let live = match registry.live_preview(camera).await {
        Ok(live) => live,
        Err(error) => return reject_preview((Some(id), error)),
    };
    stream_response(id, live)
}

pub(crate) async fn serve_mjpeg(
    State(registry): State<Arc<CameraRegistry>>,
    id: Result<Path<Uuid>, PathRejection>,
    worker: Option<Extension<MjpegWorker>>,
    method: Method,
) -> Response {
    let Ok(Path(id)) = id else {
        return reject_preview((None, CoreError::parse(keys::api::INVALID_ID)));
    };
    let Some(Extension(worker)) = worker else {
        return reject_preview((Some(id), CoreError::camera(keys::preview::DISABLED)));
    };
    let camera = CameraId::from_uuid(id);
    match registry.preview_kind(camera) {
        Ok(PreviewKind::LiveMp4) => {}
        Ok(_) => return reject_preview((Some(id), CoreError::camera(keys::preview::DISABLED))),
        Err(error) => return reject_preview((Some(id), error)),
    }
    if method == Method::HEAD {
        return ([(header::CONTENT_TYPE, mjpeg::CONTENT_TYPE)], ()).into_response();
    }
    let result = async {
        let permit = worker.acquire()?;
        let live = registry.live_preview(camera).await?;
        worker.convert(live, permit).await
    }
    .await;
    match result {
        Ok(live) => stream_response(id, live),
        Err(error) => reject_preview((Some(id), error)),
    }
}

fn stream_response(id: Uuid, live: LivePreview) -> Response {
    let request_id = Uuid::new_v4();
    let chunks = live.chunks.map_err(move |error| {
        eprintln!(
            "request_id={request_id} operation=live_preview camera_id={id} key={}",
            error.key()
        );
        io::Error::other("live media stream interrupted")
    });
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, live.content_type),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
        ],
        Body::from_stream(chunks),
    )
        .into_response()
}
