//! Microsoft consumer device authorization and Minecraft Java profiles.
use crate::{CancellationToken, Error, Result, skin::PlayerTextures};
use md5::{Digest, Md5};
use reqwest::{Client, redirect::Policy};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Duration};
use tokio::time::{Instant, sleep};
use uuid::Uuid;
use zeroize::Zeroizing;
#[path = "saved.rs"]
mod saved;
pub use saved::{LoginOutcome, LoginStore, SavedProfile};
pub use uuid::Uuid as ProfileId;
#[path = "yggdrasil.rs"]
pub mod yggdrasil;

/// Only the operation is retained on access denial, never the response body or URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthStage {
    DeviceCode,
    DeviceToken,
    Refresh,
    XboxLive,
    Xsts,
    MinecraftLogin,
    Store,
    Profile,
    License,
}

impl AuthStage {
    async fn send(
        self,
        client: &Microsoft,
        request: reqwest::RequestBuilder,
    ) -> Result<reqwest::Response> {
        if let Some(progress) = &client.progress {
            progress.send_replace(self);
        }
        tracing::info!(stage = ?self, "authentication request started");
        let response = request
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await?;
        tracing::info!(stage = ?self, status = response.status().as_u16(), "authentication response");
        self.check_access(response.status())?;
        Ok(response)
    }

    fn check_access(self, status: reqwest::StatusCode) -> Result<()> {
        if status == reqwest::StatusCode::FORBIDDEN {
            return Err(Error::AuthForbidden(self));
        }
        // OAuth polling, XSTS and missing profiles have their own status handling.
        Ok(())
    }
}

struct Grant {
    account: Account,
    refresh: Option<Zeroizing<String>>,
}

impl Grant {
    async fn persist(self, required: bool) -> Result<Account> {
        if let Some(secret) = self.refresh {
            save_secret(&self.account.client_id, self.account.id, secret).await?;
        } else if required {
            return Err(Error::Auth("missing refresh token"));
        }
        Ok(self.account)
    }
}

async fn save_secret(client: &str, id: Uuid, secret: Zeroizing<String>) -> Result<()> {
    credential(client, id, move |entry| entry.set_password(&secret)).await
}

fn credential_error(error: keyring::Error) -> Error {
    use zeroize::Zeroize;
    match error {
        keyring::Error::NoEntry => Error::Auth("missing credential"),
        keyring::Error::TooLong(..) => Error::Auth("credential too long"),
        keyring::Error::Ambiguous(_) => Error::Auth("ambiguous credential"),
        keyring::Error::BadEncoding(mut bytes) | keyring::Error::BadDataFormat(mut bytes, _) => {
            bytes.zeroize();
            Error::Auth("invalid credential")
        }
        _ => Error::Credential,
    }
}

fn refresh_response(status: reqwest::StatusCode, data: Value) -> Result<Value> {
    if status.is_success() {
        Ok(data)
    } else if status == reqwest::StatusCode::BAD_REQUEST && data["error"] == "invalid_grant" {
        Err(Error::Auth("refresh revoked"))
    } else {
        Err(Error::Auth("refresh failed"))
    }
}

fn take_secret(data: &mut Value, key: &'static str) -> Result<Zeroizing<String>> {
    match data.get_mut(key).map(Value::take) {
        Some(Value::String(value)) if !value.is_empty() => Ok(Zeroizing::new(value)),
        _ => Err(Error::Auth(key)),
    }
}

const TOKEN: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const SCOPE: &str = "XboxLive.signin offline_access";

pub struct Account {
    pub name: String,
    pub id: Uuid,
    pub skin_url: Option<String>,
    pub textures: Option<PlayerTextures>,
    token: Zeroizing<String>,
    client_id: String,
    xuid: String,
    expires: Option<Instant>,
    pub(crate) agent: Option<String>,
}
impl Account {
    /// Returns the texture metadata captured during profile authentication.
    pub fn textures(&self) -> Option<&PlayerTextures> {
        self.textures.as_ref()
    }

    pub fn offline_id(name: &str) -> Result<Uuid> {
        if name.is_empty()
            || name.len() > 16
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(Error::Invalid("offline player name"));
        }
        let digest = Md5::digest(format!("OfflinePlayer:{name}"));
        Ok(uuid::Builder::from_md5_bytes(digest.into()).into_uuid())
    }

    /// Legacy Java Edition uses the low bit of UUID.hashCode(), the XOR of four big-endian words.
    pub fn offline_uses_alex(name: &str) -> Result<bool> {
        let id = Self::offline_id(name)?;
        let bytes = id.as_bytes();
        Ok((bytes[3] ^ bytes[7] ^ bytes[11] ^ bytes[15]) & 1 != 0)
    }

    pub fn offline(name: &str) -> Result<Self> {
        let id = Self::offline_id(name)?;
        Ok(Self {
            name: name.into(),
            skin_url: None,
            textures: None,
            id,
            token: Zeroizing::new(Uuid::new_v4().simple().to_string()),
            client_id: String::new(),
            xuid: String::new(),
            expires: None,
            agent: None,
        })
    }
    pub fn expires_at(&self) -> Option<Instant> {
        self.expires
    }

    pub fn is_expired(&self) -> bool {
        self.expires.is_some_and(|expiry| Instant::now() >= expiry)
    }

    pub fn parameters(&self) -> Result<BTreeMap<String, String>> {
        if self.is_expired() {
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
// Microsoft consumer codes and Entra codes use different verification pages.
// Only open known HTTPS endpoints, and keep the URI paired with its own code.
fn validate_verification_uri(uri: &str) -> Result<()> {
    match uri.strip_suffix('/').unwrap_or(uri) {
        "https://www.microsoft.com/link"
        | "https://www.microsoft.com/devicelogin"
        | "https://microsoft.com/devicelogin"
        | "https://login.microsoftonline.com/common/oauth2/deviceauth" => Ok(()),
        _ => Err(Error::Auth("untrusted device verification URI")),
    }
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
    progress: Option<tokio::sync::watch::Sender<AuthStage>>,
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
        .map_err(credential_error)
}
impl Microsoft {
    /// Reports request stages without exposing account details or request contents.
    pub fn with_progress(mut self, progress: tokio::sync::watch::Sender<AuthStage>) -> Self {
        self.progress = Some(progress);
        self
    }

    /// Use a registered public client with Xbox Live and Minecraft API access.
    pub fn new(client_id: Uuid) -> Result<Self> {
        let http = Client::builder()
            .user_agent(concat!("CosyLauncher/", env!("CARGO_PKG_VERSION")))
            .https_only(true)
            .redirect(Policy::none())
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self {
            http,
            progress: None,
            client_id: client_id.to_string(),
        })
    }
    pub fn from_client_id(value: &str) -> Result<Self> {
        let id = Uuid::parse_str(value.trim())
            .ok()
            .filter(|id| !id.is_nil())
            .ok_or(Error::Invalid("Microsoft client ID"))?;
        Self::new(id)
    }

    pub async fn begin(&self) -> Result<DeviceLogin> {
        self.begin_with_scope(SCOPE).await
    }

    /// Request only interactive access for an in-memory session.
    pub async fn begin_session(&self) -> Result<DeviceLogin> {
        self.begin_with_scope("XboxLive.signin").await
    }

    async fn begin_with_scope(&self, scope: &str) -> Result<DeviceLogin> {
        let response = AuthStage::DeviceCode
            .send(
                self,
                self.http
                    .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode")
                    .form(&[("client_id", self.client_id.as_str()), ("scope", scope)]),
            )
            .await?;
        if let Err(status) = response.error_for_status_ref() {
            if response.status() == reqwest::StatusCode::UNAUTHORIZED
                && response
                    .json::<Value>()
                    .await
                    .is_ok_and(|data| public_client_required(&data))
            {
                return Err(Error::Auth("public client required"));
            }
            return Err(status.into());
        }
        let d: DeviceResponse = response.json().await?;
        validate_verification_uri(&d.verification_uri)?;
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
        login: DeviceLogin,
        remember: bool,
        cancel: &CancellationToken,
    ) -> Result<Account> {
        let grant = self.authorize(login, cancel, || {}).await?;
        if remember {
            grant.persist(true).await
        } else {
            Ok(grant.account)
        }
    }

    async fn poll_device(&self, login: &DeviceLogin) -> Result<(bool, Value)> {
        let response = AuthStage::DeviceToken
            .send(
                self,
                self.http.post(TOKEN).form(&[
                    ("client_id", self.client_id.as_str()),
                    ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                    ("device_code", login.code.as_str()),
                ]),
            )
            .await?;
        let success = response.status().is_success();
        let data: Value = response.json().await?;
        Ok((success, data))
    }

    async fn authorize(
        &self,
        login: DeviceLogin,
        cancel: &CancellationToken,
        authorized: impl FnOnce(),
    ) -> Result<Grant> {
        if login.client_id != self.client_id {
            return Err(Error::Auth("client mismatch"));
        }
        let data =
            Self::await_authorization(&login, cancel, authorized, || self.poll_device(&login))
                .await?;
        // The device code has been consumed. Bound the whole remaining network
        // exchange independently of the user interaction and the keyring write.
        tokio::select! {
            _ = cancel.cancelled() => Err(Error::Cancelled),
            result = tokio::time::timeout(Duration::from_secs(90), self.exchange(data, None)) =>
                result.map_err(|_| Error::Auth("account exchange timeout"))?,
        }
    }

    async fn await_authorization<F: Future<Output = Result<(bool, Value)>>>(
        login: &DeviceLogin,
        cancel: &CancellationToken,
        authorized: impl FnOnce(),
        mut poll_device: impl FnMut() -> F,
    ) -> Result<Value> {
        let mut interval = login.interval;
        let poll = async {
            loop {
                sleep(interval).await;
                let (success, data) = poll_device().await?;
                if success {
                    return Ok(data);
                }
                match data["error"].as_str() {
                    Some("authorization_pending") => {
                        tracing::info!("device authorization pending");
                        continue;
                    }
                    Some("slow_down") => interval += Duration::from_secs(5),
                    Some("expired_token") => return Err(Error::Auth("device code expired")),
                    Some("authorization_declined" | "access_denied") => {
                        return Err(Error::Auth("authorization declined"));
                    }
                    _ => return Err(Error::Auth("device authorization")),
                }
            }
        };
        let data = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(Error::Cancelled),
            _ = tokio::time::sleep_until(login.expires) => return Err(Error::Auth("device code expired")),
            result = poll => result?,
        };
        field(&data, "/access_token")?;
        authorized();
        Ok(data)
    }

    pub async fn refresh(&self, id: Uuid) -> Result<Account> {
        self.renew(id).await?.persist(false).await
    }

    async fn renew(&self, id: Uuid) -> Result<Grant> {
        let refresh = credential(&self.client_id, id, |entry| {
            entry.get_password().map(Zeroizing::new)
        })
        .await?;
        let response = AuthStage::Refresh
            .send(
                self,
                self.http.post(TOKEN).form(&[
                    ("client_id", self.client_id.as_str()),
                    ("grant_type", "refresh_token"),
                    ("refresh_token", refresh.as_str()),
                    ("scope", SCOPE),
                ]),
            )
            .await?;
        let status = response.status();
        if status != reqwest::StatusCode::BAD_REQUEST {
            response.error_for_status_ref()?;
        }
        let data = refresh_response(status, response.json().await?)?;
        self.exchange(data, Some(id)).await
    }
    pub async fn forget(&self, id: Uuid) -> Result<()> {
        match credential(&self.client_id, id, |entry| entry.delete_credential()).await {
            Err(Error::Auth("missing credential")) => Ok(()),
            result => result,
        }
    }
    async fn exchange(&self, mut data: Value, expected: Option<Uuid>) -> Result<Grant> {
        let live = take_secret(&mut data, "access_token")?;
        let refresh = if data.get("refresh_token").is_some() {
            Some(take_secret(&mut data, "refresh_token")?)
        } else {
            None
        };
        let user: Value = AuthStage::XboxLive
            .send(
                self,
                self.http
                    .post("https://user.auth.xboxlive.com/user/authenticate")
                    .json(&json!({
                        "Properties": {
                            "AuthMethod":"RPS",
                            "SiteName":"user.auth.xboxlive.com",
                            "RpsTicket":format!("d={}",live.as_str())
                        },
                        "RelyingParty":"http://auth.xboxlive.com",
                        "TokenType":"JWT"
                    })),
            )
            .await?
            .error_for_status()?
            .json()
            .await?;
        let response = AuthStage::Xsts
            .send(
                self,
                self.http
                    .post("https://xsts.auth.xboxlive.com/xsts/authorize")
                    .json(&json!({
                        "Properties":{"SandboxId":"RETAIL","UserTokens":[field(&user,"/Token")?]},
                        "RelyingParty":"rp://api.minecraftservices.com/",
                        "TokenType":"JWT"
                    })),
            )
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
        let mc: Value = AuthStage::MinecraftLogin
            .send(
                self,
                self.http
                    .post("https://api.minecraftservices.com/authentication/login_with_xbox")
                    .json(&json!({"identityToken":identity})),
            )
            .await?
            .error_for_status()?
            .json()
            .await?;
        let token = field(&mc, "/access_token")?;

        AuthStage::Store
            .send(
                self,
                self.http
                    .get("https://api.minecraftservices.com/entitlements/mcstore")
                    .bearer_auth(token),
            )
            .await?
            .error_for_status()?;
        let response = AuthStage::Profile
            .send(
                self,
                self.http
                    .get("https://api.minecraftservices.com/minecraft/profile")
                    .bearer_auth(token),
            )
            .await?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            let license: Value = AuthStage::License
                .send(
                    self,
                    self.http
                        .get("https://api.minecraftservices.com/entitlements/license")
                        .bearer_auth(token),
                )
                .await?
                .error_for_status()?
                .json()
                .await?;
            return Err(missing_profile(&license));
        }
        let profile: Value = response.error_for_status()?.json().await?;
        let account = self.build_account(expected, &xbox, &mc, &profile)?;
        if account.is_expired() {
            return Err(Error::Auth("expired Minecraft session"));
        }
        Ok(Grant { account, refresh })
    }

    fn build_account(
        &self,
        expected: Option<Uuid>,
        xbox: &Value,
        mc: &Value,
        profile: &Value,
    ) -> Result<Account> {
        let id = Uuid::parse_str(field(profile, "/id")?).map_err(|_| Error::Auth("profile ID"))?;
        if id.is_nil() {
            return Err(Error::Auth("profile ID"));
        }
        let name = field(profile, "/name")?.to_owned();
        if expected.is_some_and(|e| e != id) {
            return Err(Error::Auth("profile mismatch"));
        }
        let ttl = mc["expires_in"]
            .as_u64()
            .unwrap_or(3600)
            .min(86400)
            .saturating_sub(60);
        let token = Zeroizing::new(field(mc, "/access_token")?.to_owned());
        Ok(Account {
            name,
            id,
            skin_url: active_skin(profile),
            textures: PlayerTextures::from_microsoft_profile(profile).ok(),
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

fn active_skin(profile: &Value) -> Option<String> {
    let skins = profile["skins"].as_array()?;
    let skin = skins
        .iter()
        .find(|s| s["state"] == "ACTIVE")
        .or_else(|| skins.iter().find(|s| s.get("state").is_none()))?;
    let url = reqwest::Url::parse(skin["url"].as_str()?).ok()?;
    let hash = url.path().strip_prefix("/texture/")?;
    if url.host_str()? != "textures.minecraft.net"
        || !matches!(url.scheme(), "https" | "http")
        || hash.is_empty()
        || !hash.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return None;
    }
    Some(format!("https://textures.minecraft.net/texture/{hash}"))
}

fn public_client_required(data: &Value) -> bool {
    data["error_codes"]
        .as_array()
        .is_some_and(|codes| codes.iter().any(|code| code == 70002))
        || data["error_description"]
            .as_str()
            .is_some_and(|message| message.starts_with("AADSTS70002:"))
}

fn missing_profile(license: &Value) -> Error {
    match license["items"].as_array() {
        Some(items) if items.iter().any(|i| i["name"] == "game_minecraft") => {
            Error::Auth("Minecraft Java profile not created")
        }
        Some(items) if items.iter().all(|i| i["name"].is_string()) => {
            Error::Auth("Minecraft Java entitlement")
        }
        _ => Error::Auth("invalid license response"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_does_not_confuse_service_failure_with_revocation() {
        use reqwest::StatusCode;
        let revoked = json!({"error":"invalid_grant"});
        assert!(matches!(
            refresh_response(StatusCode::BAD_REQUEST, revoked.clone()),
            Err(Error::Auth("refresh revoked"))
        ));
        assert!(matches!(
            refresh_response(StatusCode::SERVICE_UNAVAILABLE, revoked),
            Err(Error::Auth("refresh failed"))
        ));
        assert!(matches!(
            refresh_response(StatusCode::BAD_REQUEST, json!({"error":"invalid_client"})),
            Err(Error::Auth("refresh failed"))
        ));
    }

    #[test]
    fn credentials_are_moved_out_of_json_and_errors_do_not_contain_bytes() -> Result<()> {
        let mut body = json!({"refresh_token":"test-secret"});
        let secret = take_secret(&mut body, "refresh_token")?;
        assert_eq!(secret.as_str(), "test-secret");
        assert!(body["refresh_token"].is_null());
        assert!(take_secret(&mut body, "refresh_token").is_err());
        assert!(matches!(
            credential_error(keyring::Error::BadEncoding(vec![41, 42])),
            Error::Auth("invalid credential")
        ));
        assert!(matches!(
            credential_error(keyring::Error::NoEntry),
            Error::Auth("missing credential")
        ));
        assert!(matches!(
            credential_error(keyring::Error::NoDefaultStore),
            Error::Credential
        ));
        Ok(())
    }

    #[test]
    fn recognizes_public_client_error_only_for_specific_code() {
        assert!(public_client_required(&json!({"error_codes":[70002]})));
        assert!(public_client_required(
            &json!({"error_description":"AADSTS70002: unsupported"})
        ));
        assert!(!public_client_required(&json!({"error_codes":[7000215]})));
    }

    #[test]
    fn forbidden_retains_stage_without_masking_protocol_statuses() -> Result<()> {
        use reqwest::StatusCode;
        for stage in [
            AuthStage::DeviceCode,
            AuthStage::DeviceToken,
            AuthStage::Refresh,
            AuthStage::XboxLive,
            AuthStage::Xsts,
            AuthStage::MinecraftLogin,
            AuthStage::Store,
            AuthStage::Profile,
            AuthStage::License,
        ] {
            assert!(
                matches!(stage.check_access(StatusCode::FORBIDDEN), Err(Error::AuthForbidden(s)) if s == stage)
            );
        }
        AuthStage::DeviceToken.check_access(StatusCode::BAD_REQUEST)?;
        AuthStage::Xsts.check_access(StatusCode::UNAUTHORIZED)?;
        AuthStage::Profile.check_access(StatusCode::NOT_FOUND)
    }

    #[test]
    fn only_microsoft_device_verification_pages_are_opened() {
        for uri in [
            "https://www.microsoft.com/link",
            "https://www.microsoft.com/devicelogin/",
        ] {
            assert!(validate_verification_uri(uri).is_ok());
        }
        for uri in [
            "http://www.microsoft.com/link",
            "https://www.microsoft.com.example.org/link",
            "https://www.microsoft.com/link?redirect=other",
            "file:///link",
            "",
        ] {
            assert!(validate_verification_uri(uri).is_err());
        }
    }

    #[tokio::test]
    async fn notify_only_after_pending_turns_into_valid_access() -> Result<()> {
        let device = DeviceLogin {
            verification_uri: String::new(),
            user_code: String::new(),
            code: Zeroizing::new(String::new()),
            expires: Instant::now() + Duration::from_secs(5),
            interval: Duration::ZERO,
            client_id: String::new(),
        };
        let cancel = CancellationToken::new();
        let mut polls = 0;
        let mut notified = false;
        Microsoft::await_authorization(
            &device,
            &cancel,
            || notified = true,
            || {
                polls += 1;
                std::future::ready(if polls == 1 {
                    Ok((false, json!({"error":"authorization_pending"})))
                } else {
                    Ok((true, json!({"access_token":"synthetic"})))
                })
            },
        )
        .await?;
        assert_eq!(polls, 2);
        assert!(notified);
        for response in [
            (true, json!({})),
            (false, json!({"error":"authorization_declined"})),
        ] {
            let result = Microsoft::await_authorization(
                &device,
                &cancel,
                || panic!("invalid response must not signal success"),
                || std::future::ready(Ok(response.clone())),
            )
            .await;
            assert!(result.is_err());
        }
        Ok(())
    }

    #[tokio::test]
    async fn device_poll_stops_before_network_on_cancel_or_timeout() -> Result<()> {
        let client = Microsoft::new(Uuid::new_v4())?;
        let login = |expires| DeviceLogin {
            verification_uri: String::new(),
            user_code: String::new(),
            code: Zeroizing::new(String::new()),
            expires,
            interval: Duration::from_secs(60),
            client_id: client.client_id.clone(),
        };
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert!(matches!(
            client
                .finish(
                    login(Instant::now() + Duration::from_secs(30)),
                    false,
                    &cancel
                )
                .await,
            Err(Error::Cancelled)
        ));
        assert!(matches!(
            client
                .finish(login(Instant::now()), false, &CancellationToken::new())
                .await,
            Err(Error::Auth("device code expired"))
        ));
        Ok(())
    }

    #[test]
    fn rejects_missing_or_nil_client_id() {
        for id in ["", "invalid", "00000000-0000-0000-0000-000000000000"] {
            assert!(matches!(
                Microsoft::from_client_id(id),
                Err(Error::Invalid("Microsoft client ID"))
            ));
        }
    }

    #[test]
    fn missing_profile_distinguishes_entitlement_and_malformed_license() {
        assert!(matches!(
            missing_profile(&json!({"items":[]})),
            Error::Auth("Minecraft Java entitlement")
        ));
        assert!(matches!(
            missing_profile(&json!({"items":[{"name":"game_minecraft"}]})),
            Error::Auth("Minecraft Java profile not created")
        ));
        assert!(matches!(
            missing_profile(&json!({})),
            Error::Auth("invalid license response")
        ));
    }

    #[test]
    fn offline_skin_matches_java_uuid_parity() -> Result<()> {
        assert_eq!(
            Account::offline_id("Steve")?.to_string(),
            "5627dd98-e6be-3c21-b8a8-e92344183641"
        );
        assert!(Account::offline_uses_alex("Steve")?);
        assert!(!Account::offline_uses_alex("Alex")?);
        assert!(Account::offline_id("abcdefghijklmnop").is_ok());
        for invalid in ["", "a b", "abcdefghijklmnopq"] {
            assert!(Account::offline_uses_alex(invalid).is_err());
        }
        Ok(())
    }

    #[test]
    fn skin_uses_only_the_active_minecraft_texture() {
        let profile = json!({"skins":[
            {"url":"https://textures.minecraft.net/texture/abc","state":"INACTIVE"},
            {"url":"http://textures.minecraft.net/texture/def","state":"ACTIVE"}
        ]});
        assert_eq!(
            active_skin(&profile).as_deref(),
            Some("https://textures.minecraft.net/texture/def")
        );
        assert!(active_skin(&json!({"skins":[]})).is_none());
        assert!(
            active_skin(&json!({"skins":[{"url":"https://example.org/texture/abc"}]})).is_none()
        );
    }

    #[tokio::test]
    async fn session_launch_uses_java_identity_and_expires() -> Result<()> {
        let client = Microsoft::new(Uuid::new_v4())?;
        let id = Uuid::new_v4();
        let xbox = json!({"DisplayClaims":{"xui":[{"xid":"42"}]}});
        let profile = json!({"id":id.to_string(),"name":"Alex"});
        let mut mc = json!({"access_token":"test-session","expires_in":3600});
        let account = client.build_account(None, &xbox, &mc, &profile)?;
        let args = account.parameters()?;
        assert_eq!(args["auth_uuid"], id.simple().to_string());
        assert_eq!(args["auth_player_name"], "Alex");
        assert_eq!(args["auth_access_token"], "test-session");
        assert_eq!(args["auth_xuid"], "42");
        assert_eq!(args["clientid"], client.client_id);
        assert_eq!(args["user_type"], "msa");
        mc["expires_in"] = json!(60);
        let expired = client.build_account(None, &xbox, &mc, &profile)?;
        assert!(matches!(
            expired.parameters(),
            Err(Error::Auth("expired Minecraft session"))
        ));
        Ok(())
    }
}
