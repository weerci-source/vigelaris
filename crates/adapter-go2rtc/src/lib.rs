use std::{future::Future, net::Ipv4Addr, pin::Pin, sync::Arc, time::Duration};

use core_models::{
    CameraId,
    error::{CoreError, CoreResult},
    keys,
};
use core_ports::{LivePreview, LivePreviewSource};
use futures_util::stream::unfold;
use reqwest::{Client, StatusCode, Url, header, redirect::Policy};
use tokio::sync::{Semaphore, watch};

const MAX_VIEWERS: usize = 8;

struct Binding {
    id: CameraId,
    stream: String,
    removed: watch::Sender<bool>,
}

pub struct Go2rtcPreview {
    client: Client,
    endpoint: Url,
    bindings: Vec<Binding>,
    viewers: Arc<Semaphore>,
}

impl Go2rtcPreview {
    pub fn new(port: u16, bindings: Vec<(CameraId, String)>) -> CoreResult<Self> {
        let endpoint = Url::parse(&format!(
            "http://{}:{port}/api/stream.mp4",
            Ipv4Addr::LOCALHOST
        ))
        .map_err(|_| CoreError::internal("invalid local media endpoint"))?;
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(2))
            .read_timeout(Duration::from_secs(15))
            .build()
            .map_err(|_| CoreError::internal("could not initialize local media client"))?;
        Ok(Self {
            client,
            endpoint,
            bindings: bindings
                .into_iter()
                .map(|(id, stream)| Binding {
                    id,
                    stream,
                    removed: watch::Sender::new(false),
                })
                .collect(),
            viewers: Arc::new(Semaphore::new(MAX_VIEWERS)),
        })
    }

    fn binding(&self, id: CameraId) -> Option<&Binding> {
        self.bindings.iter().find(|binding| binding.id == id)
    }

    async fn connect(&self, id: CameraId) -> CoreResult<LivePreview> {
        let binding = self.binding(id).ok_or_else(disabled)?;
        let mut removed = binding.removed.subscribe();
        if *removed.borrow_and_update() {
            return Err(disabled());
        }
        let permit = self
            .viewers
            .clone()
            .try_acquire_owned()
            .map_err(|_| unavailable("viewer limit reached"))?;
        let mut url = self.endpoint.clone();
        url.query_pairs_mut()
            .append_pair("src", &binding.stream)
            .append_pair("video", "h264,h265");
        let request = self.client.get(url);
        let response = tokio::select! {
            biased;
            _ = removed.changed() => return Err(disabled()),
            response = request.send() => response.map_err(|_| unavailable("local gateway request failed"))?,
        };
        if response.status() != StatusCode::OK {
            return Err(unavailable(format!(
                "local gateway returned HTTP {}",
                response.status().as_u16()
            )));
        }
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .filter(|value| value.split(';').next() == Some("video/mp4"))
            .ok_or_else(|| unavailable("local gateway did not return MP4"))?
            .to_owned();

        let chunks = unfold(Some((response, removed, permit)), |state| async move {
            let (mut response, mut removed, permit) = state?;
            tokio::select! {
                biased;
                _ = removed.changed() => None,
                chunk = response.chunk() => match chunk {
                    Ok(Some(bytes)) => Some((Ok(bytes), Some((response, removed, permit)))),
                    Ok(None) => None,
                    Err(_) => Some((Err(unavailable("local gateway interrupted the stream")), None)),
                }
            }
        });
        Ok(LivePreview {
            content_type,
            chunks: Box::pin(chunks),
        })
    }
}

impl LivePreviewSource for Go2rtcPreview {
    fn supports(&self, id: CameraId) -> bool {
        self.binding(id)
            .is_some_and(|binding| !*binding.removed.borrow())
    }

    fn open(
        &self,
        id: CameraId,
    ) -> Pin<Box<dyn Future<Output = CoreResult<LivePreview>> + Send + '_>> {
        Box::pin(self.connect(id))
    }

    fn disconnect(&self, id: CameraId) {
        if let Some(binding) = self.binding(id) {
            binding.removed.send_replace(true);
        }
    }
}

fn disabled() -> CoreError {
    CoreError::camera(keys::preview::DISABLED)
}

fn unavailable(message: impl Into<String>) -> CoreError {
    CoreError::camera(keys::preview::UNAVAILABLE).with_tech(message)
}
