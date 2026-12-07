pub mod response;

use std::sync::{Mutex, MutexGuard};

use core_models::{
    Camera, CameraCapabilities, CameraId, ConnectionState,
    error::{CoreError, CoreResult},
    keys,
};
use core_ports::CameraStatusProvider;
use serde::{Deserialize, Serialize};

const NAME_LIMIT: usize = 80;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddCamera {
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct CameraDto {
    pub id: CameraId,
    pub name: String,
    pub connection: ConnectionState,
    pub capabilities: CameraCapabilities,
}

pub struct CameraRegistry {
    cameras: Mutex<Vec<Camera>>,
    provider: Box<dyn CameraStatusProvider>,
}

impl CameraRegistry {
    pub fn new(cameras: Vec<Camera>, provider: impl CameraStatusProvider + 'static) -> Self {
        Self {
            cameras: Mutex::new(cameras),
            provider: Box::new(provider),
        }
    }

    pub fn list(&self) -> CoreResult<Vec<CameraDto>> {
        let snapshot = self.cameras()?.clone();
        Ok(snapshot
            .into_iter()
            .map(|camera| self.describe(camera))
            .collect())
    }

    pub fn add(&self, input: AddCamera) -> CoreResult<CameraDto> {
        let name = input.name.trim();

        if name.is_empty() {
            return Err(CoreError::validation(keys::validation::NAME_REQUIRED));
        }
        if name.chars().count() > NAME_LIMIT {
            return Err(CoreError::validation(keys::validation::NAME_TOO_LONG)
                .with_args(vec![NAME_LIMIT.to_string()]));
        }
        if name.chars().any(char::is_control) {
            return Err(CoreError::validation(keys::validation::NAME_INVALID));
        }

        let camera = Camera {
            id: CameraId::new(),
            name: name.to_owned(),
        };

        self.cameras()?.push(camera.clone());
        Ok(self.describe(camera))
    }

    pub fn remove(&self, id: CameraId) -> CoreResult<()> {
        let mut cameras = self.cameras()?;
        let index = cameras
            .iter()
            .position(|camera| camera.id == id)
            .ok_or_else(|| CoreError::camera(keys::camera::NOT_FOUND))?;
        cameras.remove(index);
        Ok(())
    }

    fn cameras(&self) -> CoreResult<MutexGuard<'_, Vec<Camera>>> {
        self.cameras
            .lock()
            .map_err(|_| CoreError::internal("camera registry lock poisoned"))
    }

    fn describe(&self, camera: Camera) -> CameraDto {
        let status = self.provider.status(&camera);
        CameraDto {
            id: camera.id,
            name: camera.name,
            connection: status.connection,
            capabilities: status.capabilities,
        }
    }
}
