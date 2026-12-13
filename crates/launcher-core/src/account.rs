//! Microsoft consumer device authorization and Minecraft Java profiles.
use crate::{CancellationToken, Error, Result};
use md5::{Digest, Md5};
use reqwest::{Client, redirect::Policy};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Duration};
use tokio::time::{Instant, sleep};
use uuid::Uuid;
use zeroize::Zeroizing;
pub mod yggdrasil;

const TOKEN: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const SCOPE: &str = "XboxLive.signin offline_access";

pub struct Account {
    pub name: String,
    pub id: Uuid,
    token: Zeroizing<String>,
    client_id: String,
    xuid: String,
    expires: Option<Instant>,
    pub(crate) agent: Option<String>,
}
impl Account {
    pub fn offline(name: &str) -> Result<Self> {
        if name.is_empty()
            || name.len() > 16
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(Error::Invalid("offline player name"));
        }
        let digest = Md5::digest(format!("OfflinePlayer:{name}"));
        let id = uuid::Builder::from_md5_bytes(digest.into()).into_uuid();
        Ok(Self {
            name: name.into(),
            id,
            token: Zeroizing::new(Uuid::new_v4().simple().to_string()),
            client_id: String::new(),
            xuid: String::new(),
            expires: None,
            agent: None,
        })
    }
    pub fn parameters(&self) -> Result<BTreeMap<String, String>> {
        if self.expires.is_some_and(|expiry| Instant::now() >= expiry) {
            return Err(Error::Auth("expired Minecraft session"));
        }
        Ok(BTreeMap::from([
            ("auth_player_name".into(), self.name.clone()),
            ("auth_uuid".into(), self.id.simple().to_string()),
            ("auth_access_token".into(), self.token.to_string()),
            (
                "user_type".into(),
                if self.agent.is_some() {
                    "mojang"
                } else {
                    "msa"
                }
                .into(),
            ),
            ("clientid".into(), self.client_id.clone()),
            ("auth_xuid".into(), self.xuid.clone()),
        ]))
    }
}

#[derive(Deserialize)]
struct DeviceResponse {
    verification_uri: String,
    user_code: String,
    device_code: String,
    expires_in: u64,
    interval: Option<u64>,
}
pub struct DeviceLogin {
    pub verification_uri: String,
    pub user_code: String,
    pub expires: Instant,
    code: Zeroizing<String>,
    interval: Duration,
    client_id: String,
}
pub struct Microsoft {
    http: Client,
    client_id: String,
}
fn field<'a>(json: &'a Value, key: &'static str) -> Result<&'a str> {
    json.pointer(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or(Error::Auth(key))
}
async fn credential<T: Send + 'static>(
    client: &str,
    id: Uuid,
    op: impl FnOnce(keyring::Entry) -> keyring::Result<T> + Send + 'static,
) -> Result<T> {
    let service = format!("CosyLauncher/Microsoft/{client}");
    tokio::task::spawn_blocking(move || keyring::Entry::new(&service, &id.to_string()).and_then(op))
        .await?
        .map_err(|_| Error::Credential)
}
impl Microsoft {
    /// Use a registered public client with Xbox Live and Minecraft API access.
    pub fn new(client_id: Uuid) -> Result<Self> {
        let http = Client::builder()
            .https_only(true)
            .redirect(Policy::none())
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self {
            http,
            client_id: client_id.to_string(),
        })
    }
    pub async fn begin(&self) -> Result<DeviceLogin> {
        let d: DeviceResponse = self
            .http
            .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode")
            .form(&[("client_id", self.client_id.as_str()), ("scope", SCOPE)])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(DeviceLogin {
            verification_uri: d.verification_uri,
            user_code: d.user_code,
            code: Zeroizing::new(d.device_code),
            expires: Instant::now() + Duration::from_secs(d.expires_in.min(3600)),
            interval: Duration::from_secs(d.interval.unwrap_or(5).clamp(1, 60)),
            client_id: self.client_id.clone(),
        })
    }
    pub async fn finish(
        &self,
        mut login: DeviceLogin,
        remember: bool,
        cancel: &CancellationToken,
    ) -> Result<Account> {
        if login.client_id != self.client_id {
            return Err(Error::Auth("client mismatch"));
        }
        let poll = async {
            loop {
                sleep(login.interval).await;
                let response = self
                    .http
                    .post(TOKEN)
                    .form(&[
                        ("client_id", self.client_id.as_str()),
                        ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                        ("device_code", login.code.as_str()),
                    ])
                    .send()
                    .await?;
                let success = response.status().is_success();
                let data: Value = response.json().await?;
                if success {
                    return Ok(data);
                }
                match data["error"].as_str() {
                    Some("authorization_pending") => continue,
                    Some("slow_down") => login.interval += Duration::from_secs(5),
                    Some("authorization_declined" | "access_denied") => {
                        return Err(Error::Auth("authorization declined"));
                    }
                    _ => return Err(Error::Auth("device authorization")),
                }
            }
        };
        let data = tokio::select! {
        _=cancel.cancelled()=>return Err(Error::Cancelled),
        _=tokio::time::sleep_until(login.expires)=>return Err(Error::Auth("device code expired")),
        result=poll=>result?
        };
        tokio::select! {_=cancel.cancelled()=>Err(Error::Cancelled),result=self.exchange(data,remember,None)=>result}
    }
    pub async fn refresh(&self, id: Uuid) -> Result<Account> {
        let refresh =
            Zeroizing::new(credential(&self.client_id, id, |entry| entry.get_password()).await?);
        let data = self
            .http
            .post(TOKEN)
            .form(&[
                ("client_id", self.client_id.as_str()),
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh.as_str()),
                ("scope", SCOPE),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        self.exchange(data, true, Some(id)).await
    }
    pub async fn forget(&self, id: Uuid) -> Result<()> {
        credential(&self.client_id, id, |entry| entry.delete_credential()).await
    }
    async fn exchange(
        &self,
        mut data: Value,
        remember: bool,
        expected: Option<Uuid>,
    ) -> Result<Account> {
        let live = Zeroizing::new(field(&data, "/access_token")?.to_owned());
        data["access_token"] = Value::Null;
        let user: Value = self
            .http
            .post("https://user.auth.xboxlive.com/user/authenticate")
            .json(&json!({
                "Properties": {
                    "AuthMethod":"RPS",
                    "SiteName":"user.auth.xboxlive.com",
                    "RpsTicket":format!("d={}",live.as_str())
                },
                "RelyingParty":"http://auth.xboxlive.com",
                "TokenType":"JWT"
            }))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let response = self
            .http
            .post("https://xsts.auth.xboxlive.com/xsts/authorize")
            .json(&json!({
                "Properties":{"SandboxId":"RETAIL","UserTokens":[field(&user,"/Token")?]},
                "RelyingParty":"rp://api.minecraftservices.com/",
                "TokenType":"JWT"
            }))
            .send()
            .await?;
        let success = response.status().is_success();
        let xbox: Value = response.json().await?;
        if !success {
            return Err(Error::Xbox(xbox["XErr"].as_u64().unwrap_or_default()));
        }
        let identity = format!(
            "XBL3.0 x={};{}",
            field(&xbox, "/DisplayClaims/xui/0/uhs")?,
            field(&xbox, "/Token")?
        );
        let mc: Value = self
            .http
            .post("https://api.minecraftservices.com/authentication/login_with_xbox")
            .json(&json!({"identityToken":identity}))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let token = Zeroizing::new(field(&mc, "/access_token")?.to_owned());

        self.http
            .get("https://api.minecraftservices.com/entitlements/mcstore")
            .bearer_auth(token.as_str())
            .send()
            .await?
            .error_for_status()?;
        let response = self
            .http
            .get("https://api.minecraftservices.com/minecraft/profile")
            .bearer_auth(token.as_str())
            .send()
            .await?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            let license: Value = self
                .http
                .get("https://api.minecraftservices.com/entitlements/license")
                .bearer_auth(token.as_str())
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            if !license["items"]
                .as_array()
                .is_some_and(|items| items.iter().any(|i| i["name"] == "game_minecraft"))
            {
                return Err(Error::Auth("Minecraft Java entitlement"));
            }

            return Err(Error::Auth("Minecraft Java profile not created"));
        }
        let profile: Value = response.error_for_status()?.json().await?;
        let id = Uuid::parse_str(field(&profile, "/id")?).map_err(|_| Error::Auth("profile ID"))?;
        let name = field(&profile, "/name")?.to_owned();
        if expected.is_some_and(|e| e != id) {
            return Err(Error::Auth("profile mismatch"));
        }
        if remember && (expected.is_none() || data["refresh_token"].is_string()) {
            let secret = Zeroizing::new(field(&data, "/refresh_token")?.to_owned());
            credential(&self.client_id, id, move |entry| {
                entry.set_password(secret.as_str())
            })
            .await?;
        }
        let ttl = mc["expires_in"]
            .as_u64()
            .unwrap_or(3600)
            .min(86400)
            .saturating_sub(60);
        Ok(Account {
            name,
            id,
            token,
            client_id: self.client_id.clone(),
            xuid: xbox
                .pointer("/DisplayClaims/xui/0/xid")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            expires: Some(Instant::now() + Duration::from_secs(ttl)),
            agent: None,
        })
    }
}
