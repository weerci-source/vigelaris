use std::{
    fs::File,
    io::{self, Read},
    ops::Range,
    path::Path,
    sync::Arc,
};

use axum::{
    Extension, Json,
    body::Bytes,
    extract::{Path as RoutePath, State, rejection::PathRejection},
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use core_api::{CameraRegistry, PreviewDto, PreviewKind, response::DispatchResponse};
use core_models::{CameraId, error::CoreError, keys};
use uuid::Uuid;

use crate::{failure, failure_with_camera, mjpeg::MjpegWorker};

const MAX_CLIP_SIZE: u64 = 16 * 1024 * 1024;

pub fn load_clip(path: &Path) -> io::Result<Arc<[u8]>> {
    if !path.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a regular file",
        ));
    }
    let file = File::open(path)?;
    let size = file.metadata()?.len();
    if !(12..=MAX_CLIP_SIZE).contains(&size) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "expected an MP4 up to 16 MiB",
        ));
    }

    let mut buffer = Vec::with_capacity(size as usize);
    file.take(MAX_CLIP_SIZE + 1).read_to_end(&mut buffer)?;
    if !(12..=MAX_CLIP_SIZE).contains(&(buffer.len() as u64)) || buffer.get(4..8) != Some(b"ftyp") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "expected an MP4 up to 16 MiB",
        ));
    }
    Ok(buffer.into())
}

pub(crate) async fn describe(
    State(registry): State<Arc<CameraRegistry>>,
    id: Result<RoutePath<Uuid>, PathRejection>,
    worker: Option<Extension<MjpegWorker>>,
) -> Response {
    let Ok(RoutePath(id)) = id else {
        return reject_preview((None, CoreError::parse(keys::api::INVALID_ID)));
    };
    match registry.preview_kind(CameraId::from_uuid(id)) {
        Ok(kind) => Json(DispatchResponse::ok(PreviewDto {
            kind,
            mjpeg: worker.is_some() && matches!(kind, PreviewKind::LiveMp4),
        }))
        .into_response(),
        Err(error) => reject_preview((Some(id), error)),
    }
}

pub(crate) async fn serve(
    State(registry): State<Arc<CameraRegistry>>,
    id: Result<RoutePath<Uuid>, PathRejection>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    let clip = match read_clip(&registry, id) {
        Ok(clip) => Bytes::from_owner(clip),
        Err(error) => return reject_preview(error),
    };
    let length = clip.len();
    let common = [
        (header::CONTENT_TYPE, "video/mp4"),
        (header::ACCEPT_RANGES, "bytes"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    let requested = headers
        .get(header::RANGE)
        .filter(|_| method == Method::GET && !headers.contains_key(header::IF_RANGE))
        .and_then(|value| value.to_str().ok());

    match requested.map_or(Ok(None), |value| byte_range(value, length)) {
        Ok(None) => (common, clip).into_response(),
        Ok(Some(range)) => (
            StatusCode::PARTIAL_CONTENT,
            common,
            [(
                header::CONTENT_RANGE,
                format!("bytes {}-{}/{length}", range.start, range.end - 1),
            )],
            clip.slice(range),
        )
            .into_response(),
        Err(()) => (
            [(header::CONTENT_RANGE, format!("bytes */{length}"))],
            failure(
                StatusCode::RANGE_NOT_SATISFIABLE,
                CoreError::validation(keys::preview::RANGE_INVALID),
            ),
        )
            .into_response(),
    }
}

fn read_clip(
    registry: &CameraRegistry,
    id: Result<RoutePath<Uuid>, PathRejection>,
) -> Result<Arc<[u8]>, (Option<Uuid>, CoreError)> {
    let RoutePath(id) = id.map_err(|_| (None, CoreError::parse(keys::api::INVALID_ID)))?;
    registry
        .preview(CameraId::from_uuid(id))
        .map_err(|error| (Some(id), error))
}

pub(crate) fn reject_preview((camera, error): (Option<Uuid>, CoreError)) -> Response {
    let status = match error.key() {
        keys::api::INVALID_ID => StatusCode::BAD_REQUEST,
        keys::camera::NOT_FOUND | keys::preview::DISABLED => StatusCode::NOT_FOUND,
        keys::preview::UNAVAILABLE | keys::preview::SOURCE_TIMEOUT => {
            StatusCode::SERVICE_UNAVAILABLE
        }
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };
    failure_with_camera(status, error, camera)
}

/// Handles one byte range. Unknown units and multipart requests fall back to a full response.
fn byte_range(value: &str, length: usize) -> Result<Option<Range<usize>>, ()> {
    let Some(value) = value.strip_prefix("bytes=") else {
        return Ok(None);
    };
    if value.contains(',') {
        return Ok(None);
    }
    let (first, last) = value.split_once('-').ok_or(())?;
    if length == 0 {
        return Err(());
    }

    let parse = |value: &str| {
        if !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()) {
            value.parse::<usize>().map_err(|_| ())
        } else {
            Err(())
        }
    };
    if first.is_empty() {
        let suffix = parse(last)?;
        return (suffix > 0)
            .then_some(Some(length.saturating_sub(suffix)..length))
            .ok_or(());
    }

    let first = parse(first)?;
    let last = if last.is_empty() {
        length - 1
    } else {
        parse(last)?.min(length - 1)
    };
    (first <= last).then_some(Some(first..last + 1)).ok_or(())
}
