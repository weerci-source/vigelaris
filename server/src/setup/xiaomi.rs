use std::{
    collections::HashMap,
    net::Ipv4Addr,
    sync::Arc,
    time::{Duration, Instant},
};

use adapter_go2rtc::{XiaomiAuth, XiaomiDevice, XiaomiStep};
use axum::{Json, extract::rejection::JsonRejection, response::Response};
use core_models::{
    error::{CoreError, CoreResult},
    keys,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{CameraInput, Profile, Setup, SetupExtension, json_input, respond, setup};

const SESSION_TIME: Duration = Duration::from_secs(5 * 60);
const CATALOG_TIME: Duration = Duration::from_secs(15 * 60);

#[derive(Default)]
pub(super) struct Session {
    port: Option<u16>,
    attempt: Option<Attempt>,
    accounts: HashMap<Uuid, String>,
    catalog: Option<Catalog>,
}

struct Attempt {
    id: Uuid,
    deadline: Instant,
    captcha: bool,
}

struct Catalog {
    deadline: Instant,
    devices: HashMap<Uuid, XiaomiDevice>,
}

#[derive(Deserialize)]
#[serde(tag = "step", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum AuthInput {
    Login { username: String, password: String },
    Verify { session: Uuid, code: String },
    Captcha { session: Uuid, code: String },
}

#[derive(Serialize)]
#[serde(tag = "step", rename_all = "snake_case")]
enum AuthOutput {
    Complete,
    Verify { session: Uuid, destination: String },
    Captcha { session: Uuid, image: String },
}

#[derive(Serialize)]
struct AccountView {
    id: Uuid,
    suffix: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CatalogInput {
    account: Uuid,
    region: String,
}

#[derive(Serialize)]
struct DeviceView {
    id: Uuid,
    name: String,
    address: Option<Ipv4Addr>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ImportInput {
    device: Uuid,
}

impl Session {
    fn select_port(&mut self, port: u16) {
        if self.port != Some(port) {
            *self = Self {
                port: Some(port),
                ..Self::default()
            };
        }
    }

    fn continuation(&self, id: Uuid, code: &str, captcha: bool) -> CoreResult<()> {
        if !(1..=16).contains(&code.len())
            || !code.bytes().all(|byte| {
                if captcha {
                    byte.is_ascii_alphanumeric()
                } else {
                    byte.is_ascii_digit()
                }
            })
        {
            return Err(invalid());
        }
        if self.attempt.as_ref().is_some_and(|attempt| {
            attempt.id == id && Instant::now() < attempt.deadline && attempt.captcha == captcha
        }) {
            Ok(())
        } else {
            Err(expired())
        }
    }
}

fn expired() -> CoreError {
    CoreError::validation(keys::setup::XIAOMI_SESSION_EXPIRED)
}

fn invalid() -> CoreError {
    CoreError::validation(keys::setup::XIAOMI_INPUT_INVALID)
}

fn check_port(setup: &Setup, expected: u16) -> CoreResult<()> {
    if setup.lock()?.port != expected {
        return Err(expired());
    }
    Ok(())
}

async fn authenticate(setup: Arc<Setup>, input: AuthInput) -> CoreResult<AuthOutput> {
    let mut state = setup.xiaomi.lock().await;
    let port = setup.lock()?.port;
    state.select_port(port);
    let now = Instant::now();
    let (action, id, deadline) = match &input {
        AuthInput::Login { username, password } => {
            let username = username.trim();
            if username.is_empty()
                || username.len() > 160
                || username.chars().any(char::is_control)
                || password.is_empty()
                || password.len() > 512
            {
                return Err(invalid());
            }
            state.catalog = None;
            (
                XiaomiAuth::Login { username, password },
                Uuid::new_v4(),
                now + SESSION_TIME,
            )
        }
        AuthInput::Verify { session, code } | AuthInput::Captcha { session, code } => {
            let captcha = matches!(input, AuthInput::Captcha { .. });
            let code = code.trim();
            state.continuation(*session, code, captcha)?;
            let attempt = state.attempt.as_ref().ok_or_else(expired)?;
            let action = if captcha {
                XiaomiAuth::Captcha(code)
            } else {
                XiaomiAuth::Verify(code)
            };
            (action, attempt.id, attempt.deadline)
        }
    };
    state.attempt = None;
    let step = setup.gateway.xiaomi_auth(port, action).await?;
    check_port(&setup, port)?;
    Ok(match step {
        XiaomiStep::Complete => AuthOutput::Complete,
        XiaomiStep::Verify(destination) => {
            state.attempt = Some(Attempt {
                id,
                deadline,
                captcha: false,
            });
            AuthOutput::Verify {
                session: id,
                destination,
            }
        }
        XiaomiStep::Captcha(image) => {
            state.attempt = Some(Attempt {
                id,
                deadline,
                captcha: true,
            });
            AuthOutput::Captcha { session: id, image }
        }
    })
}

pub(crate) async fn auth(
    extension: SetupExtension,
    input: Result<Json<AuthInput>, JsonRejection>,
) -> Response {
    respond(
        async {
            let setup = setup(extension)?;
            let input = json_input(input)?;
            tokio::spawn(authenticate(setup, input))
                .await
                .map_err(|_| CoreError::internal("Xiaomi authentication task stopped"))?
        }
        .await,
    )
}

pub(crate) async fn accounts(extension: SetupExtension) -> Response {
    respond(
        async {
            let setup = setup(extension)?;
            let mut state = setup.xiaomi.lock().await;
            let port = setup.lock()?.port;
            state.select_port(port);
            let users = setup.gateway.xiaomi_accounts(port).await?;
            check_port(&setup, port)?;
            let mut items = Vec::with_capacity(users.len());
            state.accounts.clear();
            for user in users {
                let suffix = user[user.len().saturating_sub(4)..].to_owned();
                let id = Uuid::new_v4();
                state.accounts.insert(id, user);
                items.push(AccountView { id, suffix });
            }
            Ok(items)
        }
        .await,
    )
}

pub(crate) async fn catalog(
    extension: SetupExtension,
    input: Result<Json<CatalogInput>, JsonRejection>,
) -> Response {
    respond(
        async {
            let setup = setup(extension)?;
            let input = json_input(input)?;
            if !["cn", "de", "i2", "in", "ru", "sg", "tw", "us"].contains(&input.region.as_str()) {
                return Err(invalid());
            }
            let mut state = setup.xiaomi.lock().await;
            let port = setup.lock()?.port;
            state.select_port(port);
            let account = state.accounts.get(&input.account).ok_or_else(expired)?;
            let found = setup
                .gateway
                .xiaomi_devices(port, account, &input.region)
                .await?;
            check_port(&setup, port)?;
            let mut items = Vec::with_capacity(found.len());
            let mut devices = HashMap::with_capacity(found.len());
            for device in found {
                let id = Uuid::new_v4();
                items.push(DeviceView {
                    id,
                    name: device.name.clone(),
                    address: device.address,
                });
                devices.insert(id, device);
            }
            state.catalog = Some(Catalog {
                deadline: Instant::now() + CATALOG_TIME,
                devices,
            });
            Ok(items)
        }
        .await,
    )
}

async fn import_device(setup: Arc<Setup>, id: Uuid) -> CoreResult<Profile> {
    let mut state = setup.xiaomi.lock().await;
    let port = setup.lock()?.port;
    state.select_port(port);
    let device = state
        .catalog
        .as_ref()
        .filter(|catalog| Instant::now() < catalog.deadline)
        .and_then(|catalog| catalog.devices.get(&id))
        .ok_or_else(expired)?;
    if device.address.is_none() {
        return Err(CoreError::validation(keys::setup::XIAOMI_NO_LOCAL_ADDRESS));
    }
    let existing = setup.gateway.xiaomi_stream(port, device).await?;
    check_port(&setup, port)?;
    if let Some(alias) = existing {
        let current = setup
            .lock()?
            .cameras
            .iter()
            .find(|camera| camera.profile.stream == alias)
            .map(|camera| camera.profile.clone());
        if let Some(profile) = current {
            return Ok(profile);
        }
        return setup.save_camera(
            None,
            CameraInput {
                name: device.name.clone(),
                stream: alias,
            },
            Some(port),
        );
    }

    let alias = format!("xiaomi-{}", Uuid::new_v4().simple());
    let result = async {
        setup
            .gateway
            .add_xiaomi_stream(port, &alias, device)
            .await?;
        setup.save_camera(
            None,
            CameraInput {
                name: device.name.clone(),
                stream: alias.clone(),
            },
            Some(port),
        )
    }
    .await;
    if result.is_err()
        && setup
            .gateway
            .remove_xiaomi_stream(port, &alias)
            .await
            .is_err()
    {
        return Err(CoreError::camera(keys::setup::XIAOMI_CLEANUP_FAILED));
    }
    result
}

pub(crate) async fn import(
    extension: SetupExtension,
    input: Result<Json<ImportInput>, JsonRejection>,
) -> Response {
    respond(
        async {
            let setup = setup(extension)?;
            let id = json_input(input)?.device;
            tokio::spawn(import_device(setup, id))
                .await
                .map_err(|_| CoreError::internal("Xiaomi import task stopped"))?
        }
        .await,
    )
}
