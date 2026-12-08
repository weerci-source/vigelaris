use std::{future::Future, pin::Pin};

use bytes::Bytes;
use core_models::{Camera, CameraId, CameraStatus, error::CoreResult};
use futures_core::Stream;

/// Reads the last known state without initiating network or media operations.
pub trait CameraStatusProvider: Send + Sync {
    fn status(&self, camera: &Camera) -> CameraStatus;
}

pub trait CameraCatalog: Send + Sync {
    fn cameras(&self) -> CoreResult<Vec<Camera>>;
}

/// Returns an immutable finite clip for the synthetic playback scenario.
pub trait PreviewSource: Send + Sync {
    fn clip(&self, camera: &Camera) -> core_models::error::CoreResult<std::sync::Arc<[u8]>>;
}

pub struct LivePreview {
    pub content_type: String,
    pub chunks: Pin<Box<dyn Stream<Item = CoreResult<Bytes>> + Send>>,
}

pub trait LivePreviewSource: Send + Sync {
    fn supports(&self, id: CameraId) -> bool;
    fn open(
        &self,
        id: CameraId,
    ) -> Pin<Box<dyn Future<Output = CoreResult<LivePreview>> + Send + '_>>;
    fn disconnect(&self, id: CameraId);
}
