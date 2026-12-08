use std::{io, path::PathBuf, process::Stdio, sync::Arc, time::Duration};

use axum::body::Bytes;
use core_models::{
    error::{CoreError, CoreResult},
    keys,
};
use core_ports::LivePreview;
use futures_util::{StreamExt, stream};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::{Child, ChildStdout, Command},
    sync::{OwnedSemaphorePermit, Semaphore},
    task::JoinHandle,
    time::timeout,
};

pub(crate) const CONTENT_TYPE: &str = "application/octet-stream";

#[derive(Clone)]
pub(crate) struct MjpegWorker {
    executable: PathBuf,
    viewers: Arc<Semaphore>,
}

impl MjpegWorker {
    pub(crate) fn new(executable: PathBuf) -> io::Result<Self> {
        if !executable.is_absolute() || !executable.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "VIGELARIS_MJPEG_WORKER expects an absolute executable file",
            ));
        }
        Ok(Self {
            executable,
            viewers: Arc::new(Semaphore::new(2)),
        })
    }

    pub(crate) fn acquire(&self) -> CoreResult<OwnedSemaphorePermit> {
        self.viewers
            .clone()
            .try_acquire_owned()
            .map_err(|_| unavailable("MJPEG viewer limit reached"))
    }

    pub(crate) async fn convert(
        &self,
        mut source: LivePreview,
        permit: OwnedSemaphorePermit,
    ) -> CoreResult<LivePreview> {
        let mut child = Command::new(&self.executable)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| unavailable("MJPEG worker failed to start"))?;
        let mut input = child
            .stdin
            .take()
            .ok_or_else(|| unavailable("no MJPEG worker input"))?;
        let output = child
            .stdout
            .take()
            .ok_or_else(|| unavailable("no MJPEG worker output"))?;
        let feeder = tokio::spawn(async move {
            while let Some(Ok(chunk)) = source.chunks.next().await {
                if input.write_all(&chunk).await.is_err() {
                    break;
                }
            }
        });
        let mut worker = WorkerStream {
            _child: child,
            output,
            feeder,
            _permit: permit,
        };
        let first = worker
            .read()
            .await?
            .ok_or_else(|| unavailable("MJPEG worker returned no frames"))?;
        let chunks = stream::once(async { Ok(first) }).chain(stream::unfold(
            Some(worker),
            |state| async move {
                let mut worker = state?;
                match worker.read().await {
                    Ok(Some(chunk)) => Some((Ok(chunk), Some(worker))),
                    Ok(None) => None,
                    Err(error) => Some((Err(error), None)),
                }
            },
        ));
        Ok(LivePreview {
            content_type: CONTENT_TYPE.to_owned(),
            chunks: Box::pin(chunks),
        })
    }
}

struct WorkerStream {
    _child: Child,
    output: ChildStdout,
    feeder: JoinHandle<()>,
    _permit: OwnedSemaphorePermit,
}

impl WorkerStream {
    async fn read(&mut self) -> CoreResult<Option<Bytes>> {
        let mut bytes = vec![0; 16 * 1024];
        let count = timeout(Duration::from_secs(12), self.output.read(&mut bytes))
            .await
            .map_err(|_| unavailable("MJPEG worker timed out"))?
            .map_err(|_| unavailable("MJPEG worker output failed"))?;
        bytes.truncate(count);
        Ok((count > 0).then(|| Bytes::from(bytes)))
    }
}

impl Drop for WorkerStream {
    fn drop(&mut self) {
        self.feeder.abort();
    }
}

fn unavailable(message: &'static str) -> CoreError {
    CoreError::camera(keys::preview::UNAVAILABLE).with_tech(message)
}
