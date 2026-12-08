use std::{net::Ipv4Addr, str::FromStr};

use core_models::{
    error::{CoreError, CoreResult},
    keys,
};
use reqwest::{Response, StatusCode, Url};
use serde::{Deserialize, de::DeserializeOwned};

use crate::{Gateway, endpoint, gateway_unavailable, valid_alias};

pub enum XiaomiAuth<'a> {
    Login {
        username: &'a str,
        password: &'a str,
    },
    Verify(&'a str),
    Captcha(&'a str),
}

pub enum XiaomiStep {
    Complete,
    Verify(String),
    Captcha(String),
}

pub struct XiaomiDevice {
    pub name: String,
    pub address: Option<Ipv4Addr>,
    source: Option<Url>,
    did: String,
}

#[derive(Deserialize)]
struct Challenge {
    captcha: Option<String>,
    verify_email: Option<String>,
    verify_phone: Option<String>,
}

#[derive(Deserialize)]
struct List {
    sources: Vec<Source>,
}

#[derive(Deserialize)]
struct Source {
    #[serde(default)]
    name: String,
    #[serde(default)]
    url: String,
}

fn auth_failed() -> CoreError {
    CoreError::camera(keys::setup::XIAOMI_AUTH_FAILED)
}

async fn json<T: DeserializeOwned>(mut response: Response) -> CoreResult<T> {
    const LIMIT: usize = 1024 * 1024;
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| gateway_unavailable())? {
        if body.len() + chunk.len() > LIMIT {
            return Err(gateway_unavailable());
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body).map_err(|_| gateway_unavailable())
}

fn token(value: &str, max: usize) -> bool {
    !value.is_empty()
        && value.len() <= max
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
}

fn device(source: Source, account: &str, region: &str) -> Option<XiaomiDevice> {
    let (authority, query) = source.url.strip_prefix("xiaomi://")?.split_once('?')?;
    let (user, host) = authority.rsplit_once('@')?;
    if user.split_once(':') != Some((account, region)) || source.name.trim().is_empty() {
        return None;
    }
    let mut did = None;
    let mut model = None;
    for (key, value) in Url::parse(&format!("http://localhost/?{query}"))
        .ok()?
        .query_pairs()
    {
        match key.as_ref() {
            "did" if did.is_none() && token(&value, 128) => did = Some(value.into_owned()),
            "model" if model.is_none() && token(&value, 128) => model = Some(value.into_owned()),
            _ => return None,
        }
    }
    let (did, model) = (did?, model?);
    let address = Ipv4Addr::from_str(host).ok().filter(Ipv4Addr::is_private);
    let source_url = address.and_then(|address| {
        let mut url = Url::parse(&format!("xiaomi://{account}:{region}@{address}")).ok()?;
        url.query_pairs_mut()
            .append_pair("did", &did)
            .append_pair("model", &model);
        Some(url)
    });
    let name = source
        .name
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(80)
        .collect::<String>();
    (!name.is_empty()).then_some(XiaomiDevice {
        name,
        address,
        source: source_url,
        did,
    })
}

impl Gateway {
    pub async fn xiaomi_auth(&self, port: u16, action: XiaomiAuth<'_>) -> CoreResult<XiaomiStep> {
        let fields = match action {
            XiaomiAuth::Login { username, password } => {
                vec![("username", username), ("password", password)]
            }
            XiaomiAuth::Verify(code) => vec![("verify", code)],
            XiaomiAuth::Captcha(code) => vec![("captcha", code)],
        };
        let response = self
            .control
            .post(endpoint(port, "xiaomi")?)
            .form(&fields)
            .send()
            .await
            .map_err(|_| gateway_unavailable())?;
        match response.status() {
            StatusCode::OK | StatusCode::NO_CONTENT => Ok(XiaomiStep::Complete),
            StatusCode::UNAUTHORIZED => {
                let challenge: Challenge = json(response).await?;
                if let Some(image) = challenge.captcha.filter(|value| {
                    !value.is_empty()
                        && value.len() <= 512 * 1024
                        && value
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || b"+/=".contains(&byte))
                }) {
                    return Ok(XiaomiStep::Captcha(image));
                }
                challenge
                    .verify_email
                    .or(challenge.verify_phone)
                    .filter(|value| {
                        !value.is_empty()
                            && value.len() <= 160
                            && !value.chars().any(char::is_control)
                    })
                    .map(XiaomiStep::Verify)
                    .ok_or_else(auth_failed)
            }
            StatusCode::NOT_FOUND => Err(gateway_unavailable()),
            _ => Err(auth_failed()),
        }
    }

    pub async fn xiaomi_accounts(&self, port: u16) -> CoreResult<Vec<String>> {
        let response = self
            .control
            .get(endpoint(port, "xiaomi")?)
            .send()
            .await
            .map_err(|_| gateway_unavailable())?;
        if response.status() != StatusCode::OK {
            return Err(gateway_unavailable());
        }
        let mut ids: Vec<String> = json(response).await?;
        ids.retain(|id| {
            !id.is_empty() && id.len() <= 32 && id.bytes().all(|byte| byte.is_ascii_digit())
        });
        ids.sort_unstable();
        ids.dedup();
        ids.truncate(32);
        Ok(ids)
    }

    pub async fn xiaomi_devices(
        &self,
        port: u16,
        account: &str,
        region: &str,
    ) -> CoreResult<Vec<XiaomiDevice>> {
        let mut url = endpoint(port, "xiaomi")?;
        url.query_pairs_mut()
            .append_pair("id", account)
            .append_pair("region", region);
        let response = self
            .control
            .get(url)
            .send()
            .await
            .map_err(|_| gateway_unavailable())?;
        match response.status() {
            StatusCode::NOT_FOUND => Ok(Vec::new()),
            StatusCode::OK => {
                let list: List = json(response).await?;
                Ok(list
                    .sources
                    .into_iter()
                    .filter_map(|source| device(source, account, region))
                    .take(256)
                    .collect())
            }
            _ => Err(CoreError::camera(keys::setup::XIAOMI_CATALOG_FAILED)),
        }
    }

    pub async fn xiaomi_stream(
        &self,
        port: u16,
        device: &XiaomiDevice,
    ) -> CoreResult<Option<String>> {
        let response = self
            .control
            .get(endpoint(port, "streams")?)
            .send()
            .await
            .map_err(|_| gateway_unavailable())?;
        if response.status() != StatusCode::OK {
            return Err(gateway_unavailable());
        }
        let streams: serde_json::Map<String, serde_json::Value> = json(response).await?;
        Ok(streams.into_iter().find_map(|(alias, value)| {
            if !valid_alias(&alias) {
                return None;
            }
            let producers = value.get("producers")?.as_array()?;
            let matches = producers.iter().any(|producer| {
                producer
                    .get("url")
                    .and_then(serde_json::Value::as_str)
                    .and_then(|value| Url::parse(value).ok())
                    .is_some_and(|url| {
                        url.scheme() == "xiaomi"
                            && url
                                .query_pairs()
                                .any(|(key, value)| key == "did" && value == device.did)
                    })
            });
            matches.then_some(alias)
        }))
    }

    pub async fn add_xiaomi_stream(
        &self,
        port: u16,
        alias: &str,
        device: &XiaomiDevice,
    ) -> CoreResult<()> {
        if !valid_alias(alias) {
            return Err(CoreError::validation(keys::setup::ALIAS_INVALID));
        }
        let source = device
            .source
            .as_ref()
            .ok_or_else(|| CoreError::validation(keys::setup::XIAOMI_NO_LOCAL_ADDRESS))?;
        let mut url = endpoint(port, "streams")?;
        url.query_pairs_mut()
            .append_pair("name", alias)
            .append_pair("src", source.as_str());
        self.xiaomi_stream_change(self.control.put(url)).await
    }

    pub async fn remove_xiaomi_stream(&self, port: u16, alias: &str) -> CoreResult<()> {
        if !valid_alias(alias) {
            return Err(CoreError::validation(keys::setup::ALIAS_INVALID));
        }
        let mut url = endpoint(port, "streams")?;
        url.query_pairs_mut().append_pair("src", alias);
        self.xiaomi_stream_change(self.control.delete(url)).await
    }

    async fn xiaomi_stream_change(&self, request: reqwest::RequestBuilder) -> CoreResult<()> {
        let response = request.send().await.map_err(|_| gateway_unavailable())?;
        if response.status().is_success() {
            Ok(())
        } else {
            Err(CoreError::camera(keys::setup::XIAOMI_STREAM_FAILED))
        }
    }
}
