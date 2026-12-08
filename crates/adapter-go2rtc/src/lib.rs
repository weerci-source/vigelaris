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

mod xiaomi;
pub use xiaomi::{XiaomiAuth, XiaomiDevice, XiaomiStep};

const MAX_VIEWERS: usize = 32;

struct Binding {
    id: CameraId,
    stream: String,
    removed: watch::Sender<bool>,
}

pub struct Go2rtcPreview {
    gateway: Gateway,
    port: u16,
    bindings: Vec<Binding>,
}

pub struct Gateway {
    client: Client,
    control: Client,
    viewers: Arc<Semaphore>,
}

impl Gateway {
    pub fn new() -> CoreResult<Self> {
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(2))
            .read_timeout(Duration::from_secs(15))
            .build()
            .map_err(|_| CoreError::internal("could not initialize local media client"))?;
        Ok(Self {
            client,
            control: Client::builder()
                .no_proxy()
                .redirect(Policy::none())
                .connect_timeout(Duration::from_secs(2))
                .timeout(Duration::from_secs(55))
                .build()
                .map_err(|_| CoreError::internal("could not initialize local gateway controls"))?,
            viewers: Arc::new(Semaphore::new(MAX_VIEWERS)),
        })
    }

    pub async fn streams(&self, port: u16) -> CoreResult<Vec<String>> {
        let mut response = self
            .client
            .get(endpoint(port, "streams")?)
            .send()
            .await
            .map_err(|_| gateway_unavailable())?;
        if response.status() != StatusCode::OK {
            return Err(gateway_unavailable());
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| gateway_unavailable())? {
            if bytes.len() + chunk.len() > 1024 * 1024 {
                return Err(gateway_unavailable());
            }
            bytes.extend_from_slice(&chunk);
        }
        let data: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|_| gateway_unavailable())?;
        let mut streams: Vec<String> = data
            .as_object()
            .ok_or_else(gateway_unavailable)?
            .keys()
            .filter(|name| valid_alias(name))
            .cloned()
            .collect();
        streams.sort_unstable();
        Ok(streams)
    }

    pub async fn open(
        &self,
        port: u16,
        alias: &str,
        mut removed: watch::Receiver<bool>,
    ) -> CoreResult<LivePreview> {
        if !valid_alias(alias) {
            return Err(CoreError::validation(keys::setup::ALIAS_INVALID));
        }
        if *removed.borrow_and_update() {
            return Err(disabled());
        }
        let permit = self
            .viewers
            .clone()
            .try_acquire_owned()
            .map_err(|_| unavailable("viewer limit reached"))?;
        let mut url = endpoint(port, "stream.mp4")?;
        url.query_pairs_mut()
            .append_pair("src", alias)
            .append_pair("video", "h264,h265");
        let request = self.client.get(url);
        let mut response = tokio::select! {
            biased;
            _ = removed.changed() => return Err(disabled()),
            response = request.send() => response.map_err(|_| unavailable("local gateway request failed"))?,
        };
        if response.status() != StatusCode::OK {
            let status = response.status();
            if status == StatusCode::INTERNAL_SERVER_ERROR {
                let source_timeout = tokio::select! {
                    biased;
                    _ = removed.changed() => return Err(disabled()),
                    result = tokio::time::timeout(Duration::from_millis(750), read_source_error(&mut response)) => {
                        result.unwrap_or(false)
                    }
                };
                if source_timeout {
                    return Err(CoreError::camera(keys::preview::SOURCE_TIMEOUT)
                        .with_tech("local gateway timed out reading the source over UDP"));
                }
            }
            return Err(unavailable(format!(
                "local gateway returned HTTP {}",
                status.as_u16()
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

async fn read_source_error(response: &mut reqwest::Response) -> bool {
    let mut body = Vec::new();
    while let Ok(Some(chunk)) = response.chunk().await {
        if body.len() + chunk.len() > 1024 {
            return false;
        }
        body.extend_from_slice(&chunk);
    }
    // go2rtc sends a plain-text HTTP error. Only return the classification.
    let Ok(body) = std::str::from_utf8(&body) else {
        return false;
    };
    body.lines().any(|line| {
        let line = line.trim();
        (line.starts_with("streams: read udp4 ") || line.starts_with("streams: read udp "))
            && line.ends_with(": i/o timeout")
    })
}

impl Go2rtcPreview {
    pub fn new(port: u16, bindings: Vec<(CameraId, String)>) -> CoreResult<Self> {
        Ok(Self {
            gateway: Gateway::new()?,
            port,
            bindings: bindings
                .into_iter()
                .map(|(id, stream)| Binding {
                    id,
                    stream,
                    removed: watch::Sender::new(false),
                })
                .collect(),
        })
    }

    fn binding(&self, id: CameraId) -> Option<&Binding> {
        self.bindings.iter().find(|binding| binding.id == id)
    }
}

pub fn valid_alias(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
}

fn endpoint(port: u16, path: &str) -> CoreResult<Url> {
    Url::parse(&format!("http://{}:{port}/api/{path}", Ipv4Addr::LOCALHOST))
        .map_err(|_| CoreError::internal("invalid local media endpoint"))
}

fn gateway_unavailable() -> CoreError {
    CoreError::camera(keys::setup::GATEWAY_UNAVAILABLE)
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
        Box::pin(async move {
            let binding = self.binding(id).ok_or_else(disabled)?;
            self.gateway
                .open(self.port, &binding.stream, binding.removed.subscribe())
                .await
        })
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
