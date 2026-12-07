use core_models::{Camera, CameraStatus};

/// Reads the last known state without initiating network or media operations.
pub trait CameraStatusProvider: Send + Sync {
    fn status(&self, camera: &Camera) -> CameraStatus;
}
