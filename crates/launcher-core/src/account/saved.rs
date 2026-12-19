//! One selected Java profile per public client. Only the keyring receives secrets.
use super::{Account, DeviceLogin, Grant, Microsoft, save_secret};
use crate::{CancellationToken, Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;
use zeroize::Zeroizing;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Online,
    Offline,
    Deleting,
}

#[derive(Serialize, Deserialize)]
struct Index {
    version: u32,
    profile: String,
    mode: Mode,
}

impl Index {
    fn read(path: &Path) -> Result<Option<(Uuid, Mode)>> {
        let data = match fs::read(path) {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let index: Self = serde_json::from_slice(&data)?;
        let id = Uuid::parse_str(&index.profile)
            .ok()
            .filter(|id| !id.is_nil() && index.version == 1)
            .ok_or(Error::Auth("invalid account index"))?;
        Ok(Some((id, index.mode)))
    }

    fn write(path: &Path, id: Uuid, mode: Mode) -> Result<()> {
        let dir = path.parent().ok_or(Error::Auth("invalid account index"))?;
        fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(
            &mut file,
            &Self {
                version: 1,
                profile: id.to_string(),
                mode,
            },
        )?;
        file.as_file().sync_all()?;
        file.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
}

pub struct LoginOutcome {
    pub account: Account,
    /// Authentication succeeded even if durable storage failed.
    pub warning: Option<Error>,
}

pub struct LoginStore {
    service: Microsoft,
    path: PathBuf,
}

impl LoginStore {
    pub fn new(service: Microsoft, directory: &Path) -> Self {
        let path = directory.join(format!("microsoft-{}.json", service.client_id));
        Self { service, path }
    }

    async fn read(&self) -> Result<Option<(Uuid, Mode)>> {
        let path = self.path.clone();
        tokio::task::spawn_blocking(move || Index::read(&path)).await?
    }

    async fn write(&self, id: Uuid, mode: Mode) -> Result<()> {
        let path = self.path.clone();
        tokio::task::spawn_blocking(move || Index::write(&path, id, mode)).await?
    }

    pub async fn begin(&self) -> Result<DeviceLogin> {
        self.service.begin().await
    }

    pub async fn finish(
        &self,
        device: DeviceLogin,
        cancel: &CancellationToken,
    ) -> Result<LoginOutcome> {
        let grant = self.service.authorize(device, cancel).await?;
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        self.commit(grant, true).await
    }

    async fn commit(&self, grant: Grant, initial: bool) -> Result<LoginOutcome> {
        self.commit_with(grant, initial, async |id, secret| {
            save_secret(&self.service.client_id, id, secret).await
        })
        .await
    }

    async fn commit_with(
        &self,
        grant: Grant,
        initial: bool,
        save_secret: impl AsyncFnOnce(Uuid, Zeroizing<String>) -> Result<()>,
    ) -> Result<LoginOutcome> {
        let Grant { account, refresh } = grant;
        let id = account.id;
        let saved = self.read().await?;
        if let Some((expected, mode)) = saved {
            if mode == Mode::Deleting {
                return Err(Error::Auth("deletion pending"));
            }
            if id != expected {
                return Err(Error::Auth("profile mismatch"));
            }
        } else if !initial {
            return Err(Error::Auth("missing credential"));
        }
        let save = async {
            if initial && refresh.is_none() {
                return Err(Error::Auth("missing refresh token"));
            }
            // Reserve the index before writing a new credential so a crash cannot orphan it.
            if saved.is_none() {
                self.write(id, Mode::Offline).await?;
            }
            if let Some(secret) = refresh {
                save_secret(id, secret).await?;
            }
            if !matches!(saved, Some((_, Mode::Online))) {
                self.write(id, Mode::Online).await?;
            }
            Ok(())
        }
        .await;
        Ok(LoginOutcome {
            account,
            warning: save.err(),
        })
    }

    /// Startup respects the last selected mode. A manual selection can restore an offline profile.
    pub async fn restore(
        &self,
        startup: bool,
        current: Option<&Account>,
    ) -> Result<Option<LoginOutcome>> {
        self.restore_with(startup, current, async |id| self.service.renew(id).await)
            .await
    }

    async fn restore_with(
        &self,
        startup: bool,
        current: Option<&Account>,
        renew: impl AsyncFnOnce(Uuid) -> Result<Grant>,
    ) -> Result<Option<LoginOutcome>> {
        let Some((id, mode)) = self.read().await? else {
            return Ok(None);
        };
        if mode == Mode::Deleting {
            return Err(Error::Auth("deletion pending"));
        }
        if startup && mode == Mode::Offline {
            return Ok(None);
        }
        if let Some(account) = current {
            if account.id != id || account.client_id != self.service.client_id {
                return Err(Error::Auth("profile mismatch"));
            }
            if !account.is_expired() {
                if mode != Mode::Online {
                    self.write(id, Mode::Online).await?;
                }
                return Ok(None);
            }
        }
        let grant = renew(id).await?;
        self.commit(grant, false).await.map(Some)
    }

    pub async fn offline(&self) -> Result<()> {
        if let Some((id, Mode::Online)) = self.read().await? {
            self.write(id, Mode::Offline).await?;
        }
        Ok(())
    }

    pub async fn forget(&self) -> Result<()> {
        self.forget_with(async |id| self.service.forget(id).await)
            .await
    }

    async fn forget_with(&self, delete: impl AsyncFnOnce(Uuid) -> Result<()>) -> Result<()> {
        if let Some((id, mode)) = self.read().await? {
            if mode != Mode::Deleting {
                self.write(id, Mode::Deleting).await?;
            }
            delete(id).await?;
            tokio::fs::remove_file(&self.path).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grant(store: &LoginStore, id: Uuid, token: Option<&str>) -> Grant {
        let mut account = Account::offline("Alex").unwrap();
        account.client_id = store.service.client_id.clone();
        account.id = id;
        account.token = Zeroizing::new("access-test".into());
        Grant {
            account,
            refresh: token.map(|s| Zeroizing::new(s.to_owned())),
        }
    }

    #[tokio::test]
    async fn restart_mode_client_isolation_and_rotation() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let client = Uuid::new_v4();
        let id = Uuid::new_v4();
        let store = LoginStore::new(Microsoft::new(client)?, dir.path());
        let mut saved = String::new();
        let first = store
            .commit_with(
                grant(&store, id, Some("first-test")),
                true,
                async |profile, secret| {
                    assert_eq!(profile, id);
                    saved.push_str(&secret);
                    Ok(())
                },
            )
            .await?;
        assert!(first.warning.is_none());
        assert_eq!(saved, "first-test");
        let json = fs::read_to_string(&store.path)?;
        assert!(!json.contains("first-test") && !json.contains("access-test"));
        let other = LoginStore::new(Microsoft::new(Uuid::new_v4())?, dir.path());
        assert!(other.restore(true, None).await?.is_none());
        let reopened = LoginStore::new(Microsoft::new(client)?, dir.path());
        assert!(matches!(reopened.read().await?, Some((profile, Mode::Online)) if profile == id));
        reopened.offline().await?;
        assert!(reopened.restore(true, None).await?.is_none());
        assert!(
            reopened
                .restore(false, Some(&first.account))
                .await?
                .is_none()
        );
        assert!(matches!(reopened.read().await?, Some((_, Mode::Online))));
        reopened
            .commit_with(
                grant(&reopened, id, Some("rotated")),
                false,
                async |_, secret| {
                    saved.clear();
                    saved.push_str(&secret);
                    Ok(())
                },
            )
            .await?;
        reopened
            .commit_with(grant(&reopened, id, None), false, async |_, _| {
                panic!("missing replacement must preserve old credential")
            })
            .await?;
        assert_eq!(saved, "rotated");
        assert!(matches!(
            reopened
                .commit_with(
                    grant(&reopened, Uuid::new_v4(), Some("other")),
                    false,
                    async |_, _| panic!("profile mismatch must not write")
                )
                .await,
            Err(Error::Auth("profile mismatch"))
        ));
        Ok(())
    }

    #[tokio::test]
    async fn cold_start_and_expiry_renew_but_unexpired_sessions_do_not() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = LoginStore::new(Microsoft::new(Uuid::new_v4())?, dir.path());
        let id = Uuid::new_v4();
        store.write(id, Mode::Online).await?;
        let mut session = store
            .restore_with(true, None, async |saved| {
                assert_eq!(saved, id);
                Ok(grant(&store, id, None))
            })
            .await?
            .unwrap()
            .account;
        assert!(
            store
                .restore_with(false, Some(&session), async |_| panic!("early renewal"))
                .await?
                .is_none()
        );
        session.expires = Some(tokio::time::Instant::now());
        assert!(matches!(
            store
                .restore_with(false, Some(&session), async |_| Err(Error::Credential))
                .await,
            Err(Error::Credential)
        ));
        assert!(matches!(store.read().await?, Some((profile, Mode::Online)) if profile == id));
        let renewed = store
            .restore_with(false, Some(&session), async |saved| {
                Ok(grant(&store, saved, None))
            })
            .await?
            .unwrap();
        assert!(!renewed.account.is_expired());
        assert_eq!(renewed.account.id, id);
        Ok(())
    }

    #[tokio::test]
    async fn failed_save_preserves_session_and_failed_delete_blocks_restoration() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = LoginStore::new(Microsoft::new(Uuid::new_v4())?, dir.path());
        let id = Uuid::new_v4();
        let outcome = store
            .commit_with(grant(&store, id, Some("test")), true, async |_, _| {
                Err(Error::Credential)
            })
            .await?;
        assert!(matches!(outcome.warning, Some(Error::Credential)));
        assert_eq!(outcome.account.id, id);
        assert!(store.restore(true, None).await?.is_none());
        assert!(
            store
                .forget_with(async |_| Err(Error::Credential))
                .await
                .is_err()
        );
        assert!(matches!(
            store.restore(true, None).await,
            Err(Error::Auth("deletion pending"))
        ));
        assert!(matches!(
            store
                .commit_with(grant(&store, id, Some("late")), false, async |_, _| panic!(
                    "must not restore deleted credential"
                ))
                .await,
            Err(Error::Auth("deletion pending"))
        ));
        store
            .forget_with(async |profile| {
                assert_eq!(profile, id);
                Ok(())
            })
            .await?;
        store
            .forget_with(async |_| panic!("already deleted"))
            .await?;
        assert!(store.read().await?.is_none());
        Ok(())
    }

    #[tokio::test]
    async fn damaged_or_future_index_is_never_overwritten() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = LoginStore::new(Microsoft::new(Uuid::new_v4())?, dir.path());
        for text in [
            "{",
            r#"{"version":2,"profile":"249b9a6f-ef8c-4cdf-80af-e531995c1fde","mode":"online"}"#,
        ] {
            fs::write(&store.path, text)?;
            assert!(store.restore(true, None).await.is_err());
            assert!(store.offline().await.is_err());
            assert_eq!(fs::read_to_string(&store.path)?, text);
        }
        Ok(())
    }
}
