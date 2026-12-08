pub mod response;

use std::sync::{Arc, Mutex, MutexGuard};

use core_models::{
    Camera, CameraCapabilities, CameraId, ConnectionState,
    error::{CoreError, CoreResult},
    keys,
};
use core_ports::{
    CameraCatalog, CameraStatusProvider, LivePreview, LivePreviewSource, PreviewSource,
};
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
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub synthetic_preview: bool,
}

#[derive(Debug, Serialize)]
pub struct PreviewDto {
    pub kind: PreviewKind,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mjpeg: bool,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewKind {
    SyntheticMp4,
    LiveMp4,
}

pub struct CameraRegistry {
    cameras: Mutex<Vec<Camera>>,
    provider: Box<dyn CameraStatusProvider>,
    preview: Option<Box<dyn PreviewSource>>,
    live: Option<Box<dyn LivePreviewSource>>,
    catalog: Option<Arc<dyn CameraCatalog>>,
}

impl CameraRegistry {
    pub fn new(cameras: Vec<Camera>, provider: impl CameraStatusProvider + 'static) -> Self {
        Self {
            cameras: Mutex::new(cameras),
            provider: Box::new(provider),
            preview: None,
            live: None,
            catalog: None,
        }
    }

    pub fn with_preview(mut self, source: impl PreviewSource + 'static) -> Self {
        self.preview = Some(Box::new(source));
        self
    }

    pub fn preview(&self, id: CameraId) -> CoreResult<Arc<[u8]>> {
        let camera = self.find(id)?;
        let source = self
            .preview
            .as_ref()
            .filter(|_| !self.supports_live(id))
            .ok_or_else(|| CoreError::camera(keys::preview::DISABLED))?;

        if !matches!(
            self.provider.status(&camera).connection,
            ConnectionState::Online
        ) {
            return Err(CoreError::camera(keys::preview::UNAVAILABLE));
        }

        source.clip(&camera)
    }

    pub fn with_live(mut self, source: impl LivePreviewSource + 'static) -> Self {
        self.live = Some(Box::new(source));
        self
    }

    pub fn with_catalog(mut self, catalog: Arc<dyn CameraCatalog>) -> Self {
        self.catalog = Some(catalog);
        self
    }

    fn snapshot(&self) -> CoreResult<Vec<Camera>> {
        match &self.catalog {
            Some(catalog) => catalog.cameras(),
            None => Ok(self.cameras()?.clone()),
        }
    }

    pub fn preview_kind(&self, id: CameraId) -> CoreResult<PreviewKind> {
        self.find(id)?;
        if self.supports_live(id) {
            return Ok(PreviewKind::LiveMp4);
        }
        self.preview(id)?;
        Ok(PreviewKind::SyntheticMp4)
    }

    pub async fn live_preview(&self, id: CameraId) -> CoreResult<LivePreview> {
        self.find(id)?;
        self.live
            .as_ref()
            .filter(|source| source.supports(id))
            .ok_or_else(|| CoreError::camera(keys::preview::DISABLED))?
            .open(id)
            .await
    }

    fn supports_live(&self, id: CameraId) -> bool {
        self.live.as_ref().is_some_and(|source| source.supports(id))
    }

    fn find(&self, id: CameraId) -> CoreResult<Camera> {
        self.snapshot()?
            .into_iter()
            .find(|camera| camera.id == id)
            .ok_or_else(|| CoreError::camera(keys::camera::NOT_FOUND))
    }

    pub fn list(&self) -> CoreResult<Vec<CameraDto>> {
        let snapshot = self.snapshot()?;
        Ok(snapshot
            .into_iter()
            .map(|camera| self.describe(camera))
            .collect())
    }

    pub fn add(&self, input: AddCamera) -> CoreResult<CameraDto> {
        if self.catalog.is_some() {
            return Err(CoreError::validation(keys::setup::USE_PROFILES));
        }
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
        if self.catalog.is_some() {
            return Err(CoreError::validation(keys::setup::USE_PROFILES));
        }
        let mut cameras = self.cameras()?;
        let index = cameras
            .iter()
            .position(|camera| camera.id == id)
            .ok_or_else(|| CoreError::camera(keys::camera::NOT_FOUND))?;
        cameras.remove(index);
        if let Some(source) = &self.live {
            source.disconnect(id);
        }
        Ok(())
    }

    fn cameras(&self) -> CoreResult<MutexGuard<'_, Vec<Camera>>> {
        self.cameras
            .lock()
            .map_err(|_| CoreError::internal("camera registry lock poisoned"))
    }

    fn describe(&self, camera: Camera) -> CameraDto {
        if self.supports_live(camera.id) {
            let connection = if self.catalog.is_some() {
                self.provider.status(&camera).connection
            } else {
                ConnectionState::Unknown
            };
            return CameraDto {
                id: camera.id,
                name: camera.name,
                connection,
                capabilities: CameraCapabilities { live_video: true },
                synthetic_preview: false,
            };
        }
        let status = self.provider.status(&camera);
        CameraDto {
            id: camera.id,
            name: camera.name,
            connection: status.connection,
            capabilities: status.capabilities,
            synthetic_preview: self.preview.is_some(),
        }
    }
}
