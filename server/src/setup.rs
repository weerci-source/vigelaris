use std::{
    collections::HashSet,
    fs,
    future::Future,
    io,
    io::Write,
    path::{Path, PathBuf},
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use adapter_go2rtc::{Gateway, valid_alias};
use axum::{
    Extension, Json, Router,
    extract::{
        Path as ApiPath,
        rejection::{JsonRejection, PathRejection},
    },
    http::StatusCode,
    response::{IntoResponse, Response},
};
use core_api::{CameraRegistry, response::DispatchResponse};
use core_models::{
    Camera, CameraCapabilities, CameraId, CameraStatus, ConnectionState,
    error::{CoreError, CoreResult, ErrorCode},
    keys,
};
use core_ports::{CameraCatalog, CameraStatusProvider, LivePreview, LivePreviewSource};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use tokio::{sync::watch, time::timeout};
use uuid::Uuid;

use crate::{failure, mjpeg::MjpegWorker};

pub(crate) mod xiaomi;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    id: CameraId,
    name: String,
    stream: String,
    #[serde(default)]
    board_id: Option<Uuid>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Board {
    id: Uuid,
    name: String,
}

fn default_board() -> Board {
    Board {
        id: Uuid::nil(),
        name: "Основной".to_owned(),
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    version: u8,
    gateway_port: u16,
    cameras: Vec<Profile>,
    #[serde(default)]
    boards: Vec<Board>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BoardInput {
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlacementInput {
    #[serde(deserialize_with = "Deserialize::deserialize")]
    board_id: Option<Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CameraInput {
    name: String,
    stream: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NetworkInput {
    gateway_port: u16,
}

struct CameraEntry {
    profile: Profile,
    cancelled: watch::Sender<bool>,
    connection: ConnectionState,
}

struct State {
    port: u16,
    cameras: Vec<CameraEntry>,
    boards: Vec<Board>,
}

pub(crate) struct Setup {
    file: PathBuf,
    gateway: Gateway,
    state: Mutex<State>,
    xiaomi: tokio::sync::Mutex<xiaomi::Session>,
}

#[derive(Serialize)]
struct SettingsView {
    gateway_port: u16,
    jpeg: bool,
    cameras: Vec<Profile>,
    boards: Vec<Board>,
}

type SetupExtension = Option<Extension<Arc<Setup>>>;

pub fn desktop_router(
    path: PathBuf,
    legacy: Option<&str>,
    worker: Option<PathBuf>,
) -> io::Result<Router> {
    let settings = read_settings(&path, legacy)?;
    let migrate = legacy.is_some() && !path.exists();
    let setup = Arc::new(Setup {
        file: path,
        gateway: Gateway::new()
            .map_err(|_| io::Error::other("could not initialize local media client"))?,
        state: Mutex::new(State {
            port: settings.gateway_port,
            cameras: settings.cameras.into_iter().map(CameraEntry::new).collect(),
            boards: settings.boards,
        }),
        xiaomi: tokio::sync::Mutex::default(),
    });
    if migrate {
        let state = setup
            .lock()
            .map_err(|_| io::Error::other("could not read desktop settings"))?;
        setup
            .persist(&state.snapshot())
            .map_err(|_| io::Error::other("could not migrate camera settings"))?;
    }
    let app = crate::router(
        CameraRegistry::new(Vec::new(), DesktopStatus(setup.clone()))
            .with_catalog(setup.clone())
            .with_live(DesktopSource(setup.clone())),
    )
    .layer(Extension(setup));
    if let Some(worker) = worker {
        return Ok(app.layer(Extension(MjpegWorker::new(worker)?)));
    }
    Ok(app)
}

fn read_settings(path: &Path, legacy: Option<&str>) -> io::Result<Settings> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid Vigelaris camera settings",
        )
    };
    let mut settings: Settings = match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|_| invalid())?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let inputs: Vec<CameraInput> = legacy
                .map(serde_json::from_str)
                .transpose()
                .map_err(|_| invalid())?
                .unwrap_or_default();
            Settings {
                version: 1,
                gateway_port: 1984,
                cameras: inputs
                    .into_iter()
                    .map(|input| Profile {
                        id: CameraId::new(),
                        name: input.name,
                        stream: input.stream,
                        board_id: None,
                    })
                    .collect(),
                boards: Vec::new(),
            }
        }
        Err(error) => return Err(error),
    };
    if !matches!(settings.version, 1 | 2) || !valid_port(settings.gateway_port) {
        return Err(invalid());
    }
    if settings.version == 1 {
        let board = default_board();
        for camera in &mut settings.cameras {
            camera.board_id = Some(board.id);
        }
        settings.boards = vec![board];
        settings.version = 2;
    }
    let mut board_ids = HashSet::new();
    let mut board_names = HashSet::new();
    if settings.boards.is_empty()
        || settings.boards.iter().any(|board| {
            !valid_name(&board.name)
                || !board_ids.insert(board.id)
                || !board_names.insert(board.name.to_lowercase())
        })
    {
        return Err(invalid());
    }
    let mut aliases = HashSet::new();
    let mut ids = HashSet::new();
    for camera in &mut settings.cameras {
        camera.name = camera.name.trim().to_owned();
        if !valid_name(&camera.name)
            || !valid_alias(&camera.stream)
            || !aliases.insert(&camera.stream)
            || !ids.insert(camera.id)
            || camera.board_id.is_some_and(|id| !board_ids.contains(&id))
        {
            return Err(invalid());
        }
    }
    Ok(settings)
}

fn valid_port(port: u16) -> bool {
    port != 0 && ![1420, 4317, 4318].contains(&port)
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.chars().count() <= 80 && !name.chars().any(char::is_control)
}

impl CameraEntry {
    fn new(profile: Profile) -> Self {
        Self {
            profile,
            cancelled: watch::Sender::new(false),
            connection: ConnectionState::Unknown,
        }
    }

    fn reset_connection(&mut self) {
        self.cancelled.send_replace(true);
        self.cancelled = watch::Sender::new(false);
        self.connection = ConnectionState::Unknown;
    }
}

impl State {
    fn snapshot(&self) -> Settings {
        Settings {
            version: 2,
            gateway_port: self.port,
            boards: self.boards.clone(),
            cameras: self
                .cameras
                .iter()
                .map(|entry| entry.profile.clone())
                .collect(),
        }
    }
}

impl Setup {
    fn lock(&self) -> CoreResult<MutexGuard<'_, State>> {
        self.state
            .lock()
            .map_err(|_| CoreError::internal("desktop settings lock poisoned"))
    }

    fn persist(&self, settings: &Settings) -> CoreResult<()> {
        let result = (|| -> io::Result<()> {
            let parent = self
                .file
                .parent()
                .ok_or_else(|| io::Error::other("settings parent missing"))?;
            fs::create_dir_all(parent)?;
            let mut staged = tempfile::NamedTempFile::new_in(parent)?;
            serde_json::to_writer_pretty(&mut staged, settings)?;
            staged.write_all(b"\n")?;
            staged.as_file().sync_all()?;
            staged.persist(&self.file)?;
            Ok(())
        })();
        result.map_err(|error| {
            CoreError::internal(format!(
                "could not save desktop settings: {:?}",
                error.kind()
            ))
        })
    }

    fn save_camera(
        &self,
        id: Option<CameraId>,
        input: CameraInput,
        expected_port: Option<u16>,
    ) -> CoreResult<Profile> {
        let name = input.name.trim().to_owned();
        if !valid_name(&name) {
            let key = if name.is_empty() {
                keys::validation::NAME_REQUIRED
            } else if name.chars().count() > 80 {
                keys::validation::NAME_TOO_LONG
            } else {
                keys::validation::NAME_INVALID
            };
            let error = CoreError::validation(key);
            return Err(if key == keys::validation::NAME_TOO_LONG {
                error.with_args(vec!["80".to_owned()])
            } else {
                error
            });
        }
        let stream = input.stream.trim().to_owned();
        if !valid_alias(&stream) {
            return Err(CoreError::validation(keys::setup::ALIAS_INVALID));
        }
        let mut state = self.lock()?;
        if expected_port.is_some_and(|port| port != state.port) {
            return Err(CoreError::validation(keys::setup::XIAOMI_SESSION_EXPIRED));
        }
        let mut settings = state.snapshot();
        let index = id
            .map(|id| {
                settings
                    .cameras
                    .iter()
                    .position(|camera| camera.id == id)
                    .ok_or_else(camera_missing)
            })
            .transpose()?;
        let profile = Profile {
            id: id.unwrap_or_default(),
            name,
            board_id: index
                .filter(|&index| settings.cameras[index].stream == stream)
                .and_then(|index| settings.cameras[index].board_id),
            stream,
        };
        if settings
            .cameras
            .iter()
            .any(|camera| camera.id != profile.id && camera.stream == profile.stream)
        {
            return Err(CoreError::validation(keys::setup::ALIAS_DUPLICATE));
        }
        if let Some(index) = index {
            settings.cameras[index] = profile.clone();
        } else {
            settings.cameras.push(profile.clone());
        }
        self.persist(&settings)?;
        if let Some(index) = index {
            let entry = &mut state.cameras[index];
            if entry.profile.stream != profile.stream {
                entry.reset_connection();
            }
            entry.profile = profile.clone();
        } else {
            state.cameras.push(CameraEntry::new(profile.clone()));
        }
        Ok(profile)
    }

    fn remove_camera(&self, id: CameraId) -> CoreResult<()> {
        let mut state = self.lock()?;
        let mut settings = state.snapshot();
        let index = settings
            .cameras
            .iter()
            .position(|camera| camera.id == id)
            .ok_or_else(camera_missing)?;
        settings.cameras.remove(index);
        self.persist(&settings)?;
        state.cameras.remove(index).cancelled.send_replace(true);
        Ok(())
    }

    fn save_network(&self, port: u16) -> CoreResult<()> {
        if !valid_port(port) {
            return Err(CoreError::validation(keys::setup::PORT_INVALID));
        }
        let mut state = self.lock()?;
        if state.port == port {
            return Ok(());
        }
        let mut settings = state.snapshot();
        settings.gateway_port = port;
        self.persist(&settings)?;
        state.port = port;
        for entry in &mut state.cameras {
            entry.reset_connection();
        }
        Ok(())
    }

    fn save_board(&self, id: Option<Uuid>, input: BoardInput) -> CoreResult<Board> {
        let name = input.name.trim().to_owned();
        if !valid_name(&name) {
            return Err(CoreError::validation(keys::setup::BOARD_NAME_INVALID));
        }
        let mut state = self.lock()?;
        let mut settings = state.snapshot();
        let board = Board {
            id: id.unwrap_or_else(Uuid::new_v4),
            name,
        };
        if settings.boards.iter().any(|other| {
            other.id != board.id && other.name.to_lowercase() == board.name.to_lowercase()
        }) {
            return Err(CoreError::validation(keys::setup::BOARD_NAME_DUPLICATE));
        }
        if id.is_some() {
            let existing = settings
                .boards
                .iter_mut()
                .find(|other| other.id == board.id)
                .ok_or_else(|| CoreError::validation(keys::setup::BOARD_NOT_FOUND))?;
            *existing = board.clone();
        } else {
            settings.boards.push(board.clone());
        }
        self.persist(&settings)?;
        state.boards = settings.boards;
        Ok(board)
    }

    fn place_camera(&self, id: CameraId, board_id: Option<Uuid>) -> CoreResult<Profile> {
        let mut state = self.lock()?;
        if board_id.is_some_and(|id| !state.boards.iter().any(|board| board.id == id)) {
            return Err(CoreError::validation(keys::setup::BOARD_NOT_FOUND));
        }
        let index = state
            .cameras
            .iter()
            .position(|entry| entry.profile.id == id)
            .ok_or_else(camera_missing)?;
        let entry = &state.cameras[index];
        if entry.profile.board_id == board_id {
            return Ok(entry.profile.clone());
        }
        if board_id.is_some() && !matches!(entry.connection, ConnectionState::Online) {
            return Err(CoreError::validation(keys::setup::CAMERA_UNVERIFIED));
        }
        let mut settings = state.snapshot();
        settings.cameras[index].board_id = board_id;
        self.persist(&settings)?;
        state.cameras[index].profile = settings.cameras.remove(index);
        Ok(state.cameras[index].profile.clone())
    }

    async fn import_streams(&self) -> CoreResult<Vec<Profile>> {
        let port = self.lock()?.port;
        let aliases = timeout(Duration::from_secs(10), self.gateway.streams(port))
            .await
            .unwrap_or_else(|_| Err(CoreError::camera(keys::setup::GATEWAY_UNAVAILABLE)))?;
        let mut state = self.lock()?;
        if state.port != port {
            return Err(CoreError::camera(keys::setup::GATEWAY_UNAVAILABLE));
        }
        let mut settings = state.snapshot();
        let existing: HashSet<_> = settings
            .cameras
            .iter()
            .map(|camera| camera.stream.as_str())
            .collect();
        let added: Vec<_> = aliases
            .into_iter()
            .filter(|alias| !existing.contains(alias.as_str()))
            .map(|alias| Profile {
                id: CameraId::new(),
                name: alias.clone(),
                stream: alias,
                board_id: None,
            })
            .collect();
        if !added.is_empty() {
            settings.cameras.extend(added.iter().cloned());
            self.persist(&settings)?;
            state
                .cameras
                .extend(added.iter().cloned().map(CameraEntry::new));
        }
        Ok(added)
    }

    fn binding(&self, id: CameraId) -> CoreResult<(u16, String, watch::Receiver<bool>)> {
        let state = self.lock()?;
        let entry = state
            .cameras
            .iter()
            .find(|entry| entry.profile.id == id)
            .ok_or_else(camera_missing)?;
        Ok((
            state.port,
            entry.profile.stream.clone(),
            entry.cancelled.subscribe(),
        ))
    }

    async fn check_camera(&self, id: CameraId) -> CoreResult<()> {
        let (port, alias, cancelled) = self.binding(id)?;
        let result = timeout(Duration::from_secs(17), async {
            let source = self.gateway.open(port, &alias, cancelled.clone()).await?;
            first_video_data(source).await
        })
        .await
        .unwrap_or_else(|_| Err(CoreError::camera(keys::preview::UNAVAILABLE)));
        let mut state = self.lock()?;
        if !*cancelled.borrow()
            && let Some(entry) = state
                .cameras
                .iter_mut()
                .find(|entry| entry.profile.id == id)
        {
            entry.connection = if result.is_ok() {
                ConnectionState::Online
            } else {
                ConnectionState::Offline
            };
        }
        result
    }
}

async fn first_video_data(mut source: LivePreview) -> CoreResult<()> {
    const LIMIT: usize = 4 * 1024 * 1024;
    let mut bytes = Vec::new();
    let mut offset = 0;
    let unavailable = || CoreError::camera(keys::preview::UNAVAILABLE);
    while let Some(chunk) = source.chunks.next().await {
        let chunk = chunk?;
        if bytes.len() + chunk.len() > LIMIT {
            break;
        }
        bytes.extend_from_slice(&chunk);
        while bytes.len() - offset >= 8 {
            let header = &bytes[offset..offset + 8];
            let size = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
            if !(8..=LIMIT).contains(&size) || (offset == 0 && &header[4..] != b"ftyp") {
                return Err(unavailable());
            }
            if bytes.len() - offset < size {
                break;
            }
            if &header[4..] == b"mdat" && size > 8 {
                return Ok(());
            }
            offset += size;
        }
    }
    Err(unavailable())
}

impl CameraCatalog for Setup {
    fn cameras(&self) -> CoreResult<Vec<Camera>> {
        Ok(self
            .lock()?
            .cameras
            .iter()
            .map(|entry| Camera {
                id: entry.profile.id,
                name: entry.profile.name.clone(),
            })
            .collect())
    }
}

struct DesktopSource(Arc<Setup>);

impl LivePreviewSource for DesktopSource {
    fn supports(&self, id: CameraId) -> bool {
        self.0
            .lock()
            .is_ok_and(|state| state.cameras.iter().any(|entry| entry.profile.id == id))
    }

    fn open(
        &self,
        id: CameraId,
    ) -> Pin<Box<dyn Future<Output = CoreResult<LivePreview>> + Send + '_>> {
        Box::pin(async move {
            let (port, alias, cancelled) = self.0.binding(id)?;
            self.0.gateway.open(port, &alias, cancelled).await
        })
    }

    fn disconnect(&self, _id: CameraId) {}
}

struct DesktopStatus(Arc<Setup>);

impl CameraStatusProvider for DesktopStatus {
    fn status(&self, camera: &Camera) -> CameraStatus {
        let connection = self
            .0
            .lock()
            .ok()
            .and_then(|state| {
                state
                    .cameras
                    .iter()
                    .find(|entry| entry.profile.id == camera.id)
                    .map(|entry| entry.connection)
            })
            .unwrap_or(ConnectionState::Unknown);
        CameraStatus {
            connection,
            capabilities: CameraCapabilities { live_video: true },
        }
    }
}

fn camera_missing() -> CoreError {
    CoreError::camera(keys::camera::NOT_FOUND)
}

fn setup(extension: SetupExtension) -> CoreResult<Arc<Setup>> {
    extension
        .map(|Extension(value)| value)
        .ok_or_else(|| CoreError::validation(keys::api::NOT_FOUND))
}

fn json_input<T>(input: Result<Json<T>, JsonRejection>) -> CoreResult<T> {
    input
        .map(|Json(input)| input)
        .map_err(|_| CoreError::parse(keys::api::INVALID_BODY))
}

fn id_from_path(id: Result<ApiPath<Uuid>, PathRejection>) -> CoreResult<CameraId> {
    id.map(|ApiPath(id)| CameraId::from_uuid(id))
        .map_err(|_| CoreError::parse(keys::api::INVALID_ID))
}

fn respond<T: Serialize>(result: CoreResult<T>) -> Response {
    match result {
        Ok(value) => Json(DispatchResponse::ok(value)).into_response(),
        Err(error) => {
            let status = match (error.code(), error.key()) {
                (_, keys::api::NOT_FOUND | keys::camera::NOT_FOUND) => StatusCode::NOT_FOUND,
                (ErrorCode::ValidationError | ErrorCode::ParseError, _) => StatusCode::BAD_REQUEST,
                (ErrorCode::CameraError, _) => StatusCode::SERVICE_UNAVAILABLE,
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            };
            failure(status, error)
        }
    }
}

pub(crate) async fn describe(
    extension: SetupExtension,
    worker: Option<Extension<MjpegWorker>>,
) -> Response {
    respond((|| {
        let settings = setup(extension)?.lock()?.snapshot();
        Ok(SettingsView {
            gateway_port: settings.gateway_port,
            cameras: settings.cameras,
            boards: settings.boards,
            jpeg: worker.is_some(),
        })
    })())
}

pub(crate) async fn create_board(
    extension: SetupExtension,
    input: Result<Json<BoardInput>, JsonRejection>,
) -> Response {
    respond((|| setup(extension)?.save_board(None, json_input(input)?))())
}

pub(crate) async fn rename_board(
    extension: SetupExtension,
    id: Result<ApiPath<Uuid>, PathRejection>,
    input: Result<Json<BoardInput>, JsonRejection>,
) -> Response {
    respond((|| {
        let ApiPath(id) = id.map_err(|_| CoreError::validation(keys::setup::BOARD_NOT_FOUND))?;
        setup(extension)?.save_board(Some(id), json_input(input)?)
    })())
}

pub(crate) async fn place(
    extension: SetupExtension,
    id: Result<ApiPath<Uuid>, PathRejection>,
    input: Result<Json<PlacementInput>, JsonRejection>,
) -> Response {
    respond((|| {
        setup(extension)?.place_camera(id_from_path(id)?, json_input(input)?.board_id)
    })())
}

pub(crate) async fn streams(extension: SetupExtension) -> Response {
    respond(
        async {
            let setup = setup(extension)?;
            let port = setup.lock()?.port;
            timeout(Duration::from_secs(10), setup.gateway.streams(port))
                .await
                .unwrap_or_else(|_| Err(CoreError::camera(keys::setup::GATEWAY_UNAVAILABLE)))
        }
        .await,
    )
}

pub(crate) async fn import(extension: SetupExtension) -> Response {
    respond(async { setup(extension)?.import_streams().await }.await)
}

pub(crate) async fn create(
    extension: SetupExtension,
    input: Result<Json<CameraInput>, JsonRejection>,
) -> Response {
    respond((|| {
        setup(extension)?.save_camera(None, json_input(input)?, None)
    })())
}

pub(crate) async fn update(
    extension: SetupExtension,
    id: Result<ApiPath<Uuid>, PathRejection>,
    input: Result<Json<CameraInput>, JsonRejection>,
) -> Response {
    respond((|| {
        setup(extension)?.save_camera(Some(id_from_path(id)?), json_input(input)?, None)
    })())
}

pub(crate) async fn remove(
    extension: SetupExtension,
    id: Result<ApiPath<Uuid>, PathRejection>,
) -> Response {
    respond((|| setup(extension)?.remove_camera(id_from_path(id)?))())
}

pub(crate) async fn check(
    extension: SetupExtension,
    id: Result<ApiPath<Uuid>, PathRejection>,
) -> Response {
    respond(async { setup(extension)?.check_camera(id_from_path(id)?).await }.await)
}

pub(crate) async fn network(
    extension: SetupExtension,
    input: Result<Json<NetworkInput>, JsonRejection>,
) -> Response {
    respond((|| {
        setup(extension)?.save_network(json_input(input)?.gateway_port)
    })())
}
