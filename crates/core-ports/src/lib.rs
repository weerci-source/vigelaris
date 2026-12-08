use core_models::{Camera, CameraStatus};

/// Reads the last known state without initiating network or media operations.
pub trait CameraStatusProvider: Send + Sync {
    fn status(&self, camera: &Camera) -> CameraStatus;
}

/// Returns an immutable finite clip for the synthetic playback scenario.
pub trait PreviewSource: Send + Sync {
    fn clip(&self, camera: &Camera) -> core_models::error::CoreResult<std::sync::Arc<[u8]>>;
}
