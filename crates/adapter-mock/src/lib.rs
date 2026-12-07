use core_models::{Camera, CameraCapabilities, CameraId, CameraStatus, ConnectionState};
use core_ports::CameraStatusProvider;

pub struct MockCameraProvider;

impl MockCameraProvider {
    pub fn cameras() -> Vec<Camera> {
        (1..=4)
            .map(|number| Camera {
                id: demo_id(number),
                name: format!("Mock {number:02}"),
            })
            .collect()
    }
}

fn demo_id(number: u128) -> CameraId {
    CameraId::from_uuid(uuid::Uuid::from_u128(number))
}

impl CameraStatusProvider for MockCameraProvider {
    fn status(&self, camera: &Camera) -> CameraStatus {
        let connection = match camera.id {
            id if id == demo_id(2) => ConnectionState::Connecting,
            id if id == demo_id(3) => ConnectionState::Offline,
            id if id == demo_id(4) => ConnectionState::Reconnecting,
            _ => ConnectionState::Online,
        };

        CameraStatus {
            connection,
            capabilities: CameraCapabilities { live_video: false },
        }
    }
}
