//! Interactive sign-in for a user-selected third-party Yggdrasil service.
use super::{
    Account, Client, Deserialize, Duration, Error, Policy, Result, Uuid, Value, Zeroizing, field,
    json,
};
use std::path::Path;

pub struct Server {
    root: reqwest::Url,
    http: Client,
}
#[derive(Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
}
pub struct Session<'a> {
    server: &'a Server,
    token: Zeroizing<String>,
    client: Zeroizing<String>,
    profiles: Vec<Profile>,
    selected: Option<Profile>,
}
impl Server {
    /// Never pass Microsoft credentials to a third-party service.
    pub fn new(api_root: &str) -> Result<Self> {
        let root = reqwest::Url::parse(&format!("{}/", api_root.trim_end_matches('/')))
            .map_err(|_| Error::Invalid("Yggdrasil URL"))?;
        if root.scheme() != "https"
            || !root.username().is_empty()
            || root.password().is_some()
            || root.query().is_some()
            || root.fragment().is_some()
        {
            return Err(Error::Invalid("Yggdrasil URL"));
        }
        Ok(Self {
            root,
            http: Client::builder()
                .redirect(Policy::none())
                .https_only(true)
                .timeout(Duration::from_secs(30))
                .build()?,
        })
    }
    async fn request(&self, action: &str, body: Value) -> Result<reqwest::Response> {
        let url = self
            .root
            .join(&format!("authserver/{action}"))
            .map_err(|_| Error::Invalid("Yggdrasil endpoint"))?;
        let response = self.http.post(url).json(&body).send().await?;
        if response.status().is_redirection() {
            return Err(Error::Auth("unexpected redirect"));
        }
        Ok(response)
    }
    pub async fn login(&self, username: &str, password: &str) -> Result<Session<'_>> {
        let client = Zeroizing::new(Uuid::new_v4().simple().to_string());
        let response=self.request("authenticate",json!({"agent":{"name":"Minecraft","version":1},"username":username,"password":password,"clientToken":client.as_str(),"requestUser":true})).await?;
        self.parse(response, client).await
    }
    async fn parse(
        &self,
        response: reqwest::Response,
        client: Zeroizing<String>,
    ) -> Result<Session<'_>> {
        let mut data: Value = response.error_for_status()?.json().await?;
        if field(&data, "/clientToken")? != client.as_str() {
            return Err(Error::Auth("Yggdrasil client mismatch"));
        }
        let token = Zeroizing::new(field(&data, "/accessToken")?.to_owned());
        let profiles =
            serde_json::from_value::<Option<Vec<Profile>>>(data["availableProfiles"].take())?
                .unwrap_or_default();
        let selected = serde_json::from_value(data["selectedProfile"].take())?;
        Ok(Session {
            server: self,
            client,
            token,
            profiles,
            selected,
        })
    }
}
impl Session<'_> {
    pub fn profiles(&self) -> &[Profile] {
        &self.profiles
    }
    pub fn selected(&self) -> Option<&Profile> {
        self.selected.as_ref()
    }
    fn body(&self) -> Value {
        json!({"accessToken":self.token.as_str(),"clientToken":self.client.as_str()})
    }
    pub async fn validate(&self) -> Result<bool> {
        let response = self.server.request("validate", self.body()).await?;
        if response.status() == reqwest::StatusCode::FORBIDDEN {
            return Ok(false);
        }
        Ok(response.error_for_status()?.status().is_success())
    }
    pub async fn refresh(&mut self, select: Option<usize>) -> Result<()> {
        let mut body = self.body();
        body["requestUser"] = true.into();
        if let Some(index) = select {
            let p = self
                .profiles
                .get(index)
                .ok_or(Error::Invalid("profile index"))?;
            body["selectedProfile"] = json!({"id":p.id,"name":p.name});
        }
        let response = self.server.request("refresh", body).await?;
        let mut next = self.server.parse(response, self.client.clone()).await?;
        if next.profiles.is_empty() {
            next.profiles = std::mem::take(&mut self.profiles)
        }
        *self = next;
        Ok(())
    }
    pub async fn logout(self) -> Result<()> {
        self.server
            .request("invalidate", self.body())
            .await?
            .error_for_status()?;
        Ok(())
    }
    /// The injector must be a trusted local authlib-injector JAR.
    pub fn account(&self, injector: &Path) -> Result<Account> {
        let profile = self
            .selected
            .as_ref()
            .ok_or(Error::Auth("select a character"))?;
        let jar = injector.canonicalize()?;
        if !jar.is_file() || jar.to_string_lossy().contains('=') {
            return Err(Error::Invalid("authlib-injector path"));
        }
        Ok(Account {
            name: profile.name.clone(),
            skin_url: None,
            textures: None,
            id: Uuid::parse_str(&profile.id).map_err(|_| Error::Auth("character UUID"))?,
            token: self.token.clone(),
            client_id: String::new(),
            xuid: String::new(),
            expires: None,
            agent: Some(format!("-javaagent:{}={}", jar.display(), self.server.root)),
        })
    }
}
