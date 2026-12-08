pub mod error;
pub mod keys;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(transparent)]
pub struct CameraId(Uuid);

impl CameraId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub const fn from_uuid(id: Uuid) -> Self {
        Self(id)
    }
}

impl Default for CameraId {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug)]
pub struct Camera {
    pub id: CameraId,
    pub name: String,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    Unknown,
    Online,
    Connecting,
    Reconnecting,
    Offline,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct CameraCapabilities {
    pub live_video: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct CameraStatus {
    pub connection: ConnectionState,
    pub capabilities: CameraCapabilities,
}
