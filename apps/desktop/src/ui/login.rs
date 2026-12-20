use super::{Cx, Launcher};
use crate::i18n::MessageId as M;
use crate::widgets::*;
use gpui::{prelude::*, *};
use launcher_core::{
    CancellationToken, Error,
    account::{Account, AuthStage, DeviceLogin, LoginOutcome, LoginStore, Microsoft},
};
use std::sync::Arc;

struct Verification {
    code: String,
    uri: String,
}

impl Verification {
    fn from_device(device: &DeviceLogin) -> Self {
        Self {
            code: device.user_code.clone(),
            uri: device.verification_uri.clone(),
        }
    }
}

// Keep in-flight keyring writes ordered with later mode changes and deletion.
static OPERATIONS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Startup,
    Online,
    Authorize,
    Offline,
    Forget,
    Renew,
}

enum Reply {
    Offline,
    Cached,
    SignedIn(LoginOutcome),
    Device(LoginStore, DeviceLogin),
}

fn store() -> Result<LoginStore, Error> {
    let id = std::env::var("COSY_MICROSOFT_CLIENT_ID")
        .ok()
        .or_else(|| option_env!("COSY_MICROSOFT_CLIENT_ID").map(str::to_owned))
        .unwrap_or_default();
    let directory = dirs::config_local_dir().ok_or(Error::Auth("account directory"))?;
    Ok(LoginStore::new(
        Microsoft::from_client_id(&id)?,
        &directory.join("CosyLauncher"),
    ))
}

async fn execute(
    action: Action,
    current: Option<Arc<Account>>,
    cancel: CancellationToken,
) -> Result<Reply, Error> {
    let _guard = OPERATIONS.lock().await;
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    let store = store()?;
    match action {
        Action::Offline => {
            store.offline().await?;
            return Ok(Reply::Offline);
        }
        Action::Forget => {
            store.forget().await?;
            return Ok(Reply::Offline);
        }
        Action::Authorize => {}
        Action::Startup | Action::Online | Action::Renew => {
            if let Some(outcome) = store
                .restore(action == Action::Startup, current.as_deref())
                .await?
            {
                return Ok(Reply::SignedIn(outcome));
            }
            if action == Action::Startup {
                return Ok(Reply::Offline);
            }
            if current.is_some_and(|a| !a.is_expired()) {
                return Ok(Reply::Cached);
            }
            if action == Action::Renew {
                return Err(Error::Auth("missing credential"));
            }
        }
    }
    tokio::select! {
        _ = cancel.cancelled() => Err(Error::Cancelled),
        device = store.begin() => Ok(Reply::Device(store, device?)),
    }
}

#[derive(Default)]
pub(super) struct Login {
    online: bool,
    account: Option<Arc<Account>>,
    pending: Option<CancellationToken>,
    verification: Option<Verification>,
    error: Option<M>,
    action: Option<Action>,
    retry: Option<Action>,
    renewal: Option<Task<()>>,
}

impl Login {
    pub(super) fn ready(&self) -> bool {
        !self.online || (self.account.is_some() && self.pending.is_none())
    }

    pub(super) fn selected(&self, offline: &str) -> Option<Arc<Account>> {
        if self.online {
            if self.pending.is_some() {
                return None;
            }
            self.account.clone()
        } else {
            Account::offline(offline).ok().map(Arc::new)
        }
    }

    fn failed(&mut self, action: Action, error: Error) {
        if self.online {
            self.account = None;
        }
        self.retry = Some(match (&error, action) {
            (_, Action::Forget) | (Error::Auth("deletion pending"), _) => Action::Forget,
            (_, Action::Offline) => Action::Offline,
            (Error::Auth("missing credential" | "refresh revoked"), _) | (_, Action::Authorize) => {
                Action::Authorize
            }
            _ => Action::Online,
        });
        self.error = Some(message(error));
    }

    fn cancel(&mut self) {
        self.renewal = None;
        if let Some(token) = self.pending.take() {
            token.cancel();
        }
        self.verification = None;
        self.error = None;
        self.action = None;
        self.retry = None;
    }
}

fn message(error: Error) -> M {
    match error {
        Error::Credential => M::CredentialStore,
        Error::Auth("missing credential" | "refresh revoked" | "missing refresh token") => {
            M::AuthExpired
        }
        Error::Auth("credential too long") => M::CredentialLong,
        Error::Auth("invalid credential" | "ambiguous credential") => M::CredentialInvalid,
        Error::Auth("deletion pending") => M::ForgetFailed,
        Error::Auth("profile mismatch") => M::ProfileMismatch,
        Error::Auth("refresh failed" | "expired Minecraft session") => M::RenewFailed,
        Error::Io(_)
        | Error::Json(_)
        | Error::Auth("account directory" | "invalid account index") => M::LoginRecords,
        Error::Invalid("Microsoft client ID") => M::ClientId,
        Error::Auth("public client required") => M::PublicClient,
        Error::Xbox(2148916233) => M::XboxProfile,
        Error::Xbox(2148916238) => M::XboxFamily,
        Error::Xbox(_) => M::XboxAuth,
        Error::Auth("Minecraft Java entitlement") => M::NoLicense,
        Error::Auth("Minecraft Java profile not created") => M::NoProfile,
        Error::Auth("device code expired") => M::CodeExpired,
        Error::Auth("authorization declined") => M::AuthDeclined,
        Error::AuthForbidden(stage) => match stage {
            AuthStage::DeviceCode => M::DeniedCode,
            AuthStage::DeviceToken => M::DeniedDevice,
            AuthStage::Refresh => M::DeniedRefresh,
            AuthStage::XboxLive => M::DeniedXbox,
            AuthStage::Xsts => M::DeniedXsts,
            AuthStage::MinecraftLogin => M::DeniedLogin,
            AuthStage::Store => M::DeniedStore,
            AuthStage::Profile => M::DeniedProfile,
            AuthStage::License => M::DeniedLicense,
        },
        Error::Http(e) if e.status().is_some_and(|s| s.as_u16() == 400) => M::AppRegistration,
        Error::Http(_) => M::LoginNetwork,
        _ => M::LoginFailed,
    }
}

impl Launcher {
    pub(super) fn restore_login(&mut self, cx: &mut Cx) {
        self.login_action(Action::Startup, None, cx);
    }

    fn choose_account(&mut self, online: bool, cx: &mut Cx) {
        self.login_action(
            if online {
                Action::Online
            } else {
                Action::Offline
            },
            None,
            cx,
        );
    }

    pub(super) fn renew_for_launch(&mut self, request: crate::game::Request, cx: &mut Cx) {
        self.login_action(Action::Renew, Some(request), cx);
    }

    fn login_action(&mut self, action: Action, launch: Option<crate::game::Request>, cx: &mut Cx) {
        if self.session.busy() || self.login.action == Some(Action::Forget) {
            return;
        }
        self.session = super::session::Session::Idle;
        self.login.cancel();
        self.login.online = action != Action::Offline;
        if action == Action::Forget {
            self.login.account = None;
        }
        let cancel = CancellationToken::new();
        self.login.pending = Some(cancel.clone());
        self.login.action = Some(action);
        cx.notify();
        let worker = tokio::spawn(execute(action, self.login.account.clone(), cancel.clone()));
        cx.spawn(async move |this, cx| {
            let reply = worker.await.map_err(Error::from).and_then(|r| r);
            if cancel.is_cancelled() {
                return;
            }
            let result = match reply {
                Ok(Reply::Device(store, device)) => {
                    if this
                        .update(cx, |app, cx| {
                            app.login.verification = Some(Verification::from_device(&device));
                            cx.notify();
                            cx.open_url(&device.verification_uri);
                        })
                        .is_err()
                    {
                        return;
                    }
                    let stop = cancel.clone();
                    tokio::spawn(async move {
                        let _guard = OPERATIONS.lock().await;
                        store.finish(device, &stop).await.map(Reply::SignedIn)
                    })
                    .await
                    .map_err(Error::from)
                    .and_then(|r| r)
                }
                other => other,
            };
            if cancel.is_cancelled() {
                return;
            }
            let _ = this.update(cx, |app, cx| {
                let login = &mut app.login;
                login.pending = None;
                login.action = None;
                login.verification = None;
                match result {
                    Ok(Reply::SignedIn(outcome)) => {
                        login.account = Some(Arc::new(outcome.account));
                        login.error = outcome.warning.map(message);
                    }
                    Ok(Reply::Cached) => {}
                    Ok(Reply::Offline) => login.online = false,
                    Ok(Reply::Device(..)) => return,
                    Err(e) => login.failed(action, e),
                }
                if login.online
                    && let Some(account) = login.account.clone()
                {
                    app.schedule_renewal(&account, cx);
                    if let Some(mut request) = launch {
                        request.account = account;
                        if !app.vanilla.installing() && !app.community.downloading() {
                            app.start_game(request, true, cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn renew_if_expired(&mut self, cx: &mut Cx) {
        if self.login.online
            && self.login.pending.is_none()
            && self
                .login
                .account
                .as_ref()
                .is_some_and(|account| account.is_expired())
        {
            self.login_action(Action::Renew, None, cx);
        }
    }

    fn schedule_renewal(&mut self, account: &Account, cx: &mut Cx) {
        let Some(expiry) = account.expires_at() else {
            return;
        };
        // Dropping this task on mode changes cancels the previous session's timer.
        self.login.renewal = Some(cx.spawn(async move |this, cx| {
            tokio::time::sleep_until(expiry).await;
            let _ = this.update(cx, |app, cx| {
                app.renew_if_expired(cx);
            });
        }));
    }

    pub(super) fn account_panel(&self, cx: &Cx) -> Div {
        let login = &self.login;
        let tab = |online, label: M, path: &str| {
            let active = login.online == online;
            pill(active)
                .id(label.key())
                .child(icon(path).text_color(rgb(if active { WHITE } else { BLUE })))
                .child(self.i18n.text(label))
                .when(
                    !active && !self.session.busy() && login.action != Some(Action::Forget),
                    |s| {
                        s.cursor_pointer().on_click(
                            cx.listener(move |app, _, _, cx| app.choose_account(online, cx)),
                        )
                    },
                )
        };
        let tabs = center()
            .child(tab(
                true,
                M::Online,
                "M12 2 21 6V12Q21 18 12 22Q3 18 3 12V6Z M8 12 11 15 16 9",
            ))
            .child(tab(
                false,
                M::Offline,
                "M4 4 20 20M7 14 5 16A3 3 0 1 0 9 20L12 17M12 7 15 4A3 3 0 1 1 20 8L18 10",
            ));
        let body = column().flex_1().items_center().justify_center().gap_3();
        let body = if login.ready() {
            let name = if login.online {
                login
                    .account
                    .as_ref()
                    .map(|a| a.name.as_str())
                    .unwrap_or_default()
            } else {
                &self.demo.account
            };
            body.child(
                center().size(px(70.)).rounded_lg().bg(rgb(PALE)).child(
                    icon("M4 4H20V20H4Z M8 10V12 M16 10V12 M10 16H14")
                        .size(px(48.))
                        .text_color(rgb(BLUE)),
                ),
            )
            .child(heading(name.to_owned()).text_size(px(17.)))
            .when(login.retry == Some(Action::Offline), |s| {
                s.child(
                    button(self.i18n.text(M::Retry))
                        .id("retry-offline")
                        .cursor_pointer()
                        .on_click(cx.listener(|app, _, _, cx| app.choose_account(false, cx))),
                )
            })
            .when_some(login.error, |s, error| {
                s.child(small(if login.online {
                    self.i18n
                        .with(M::TemporaryLogin, &[("error", &self.i18n.text(error))])
                } else {
                    self.i18n.text(error)
                }))
            })
        } else if let Some(error) = login.error {
            let retry = login.retry.unwrap_or(Action::Online);
            body.child(small(self.i18n.text(error))).child(
                button(match retry {
                    Action::Authorize => self.i18n.text(M::SignInAgain),
                    Action::Forget => self.i18n.text(M::RetryForget),
                    _ => self.i18n.text(M::Retry),
                })
                .id("retry-login")
                .cursor_pointer()
                .on_click(cx.listener(move |app, _, _, cx| app.login_action(retry, None, cx))),
            )
        } else {
            let body = if let Some(verification) = &login.verification {
                let uri = verification.uri.clone();
                body.child(small(self.i18n.text(M::EnterCode)))
                    .child(
                        heading(verification.code.clone())
                            .text_size(px(22.))
                            .text_color(rgb(BLUE)),
                    )
                    .child(
                        small(uri.trim_start_matches("https://").to_owned())
                            .id("verify")
                            .text_color(rgb(BLUE))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| cx.open_url(&uri)),
                    )
            } else {
                body.child(small(match login.action {
                    Some(Action::Startup | Action::Online) => self.i18n.text(M::Restoring),
                    Some(Action::Renew) => self.i18n.text(M::Renewing),
                    Some(Action::Forget) => self.i18n.text(M::Forgetting),
                    _ => self.i18n.text(M::FetchingCode),
                }))
            };
            body.when(login.action != Some(Action::Forget), |s| {
                s.child(
                    button(self.i18n.text(M::CancelLogin))
                        .id("cancel-login")
                        .cursor_pointer()
                        .on_click(cx.listener(|app, _, _, cx| app.choose_account(false, cx))),
                )
            })
        };
        let body = body.when(
            login.online
                && login.pending.is_none()
                && !self.session.busy()
                && login.retry != Some(Action::Forget),
            |s| {
                s.child(
                    button(self.i18n.text(M::Forget))
                        .id("forget-account")
                        .cursor_pointer()
                        .on_click(
                            cx.listener(|app, _, _, cx| app.login_action(Action::Forget, None, cx)),
                        ),
                )
            },
        );
        column().flex_1().child(tabs).child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::{Account, Action, Arc, CancellationToken, Error, Login};

    #[test]
    fn minecraft_denials_identify_the_failed_request_and_allow_retry() {
        use super::AuthStage;
        let mut login = Login {
            online: true,
            ..Default::default()
        };
        for (stage, label) in [
            (AuthStage::MinecraftLogin, super::M::DeniedLogin),
            (AuthStage::Store, super::M::DeniedStore),
            (AuthStage::Profile, super::M::DeniedProfile),
            (AuthStage::License, super::M::DeniedLicense),
        ] {
            login.failed(Action::Online, Error::AuthForbidden(stage));
            assert_eq!(login.error, Some(label));
            assert!(matches!(login.retry, Some(Action::Online)));
            assert!(!login.ready());
        }
    }

    #[test]
    fn pending_login_never_uses_offline_identity() {
        let token = CancellationToken::new();
        let mut login = Login {
            online: true,
            pending: Some(token.clone()),
            ..Default::default()
        };
        assert!(login.selected("Steve").is_none());
        login.cancel();
        assert!(token.is_cancelled());
        assert!(!login.ready());
    }

    #[test]
    fn renewal_blocks_launch_and_only_revocation_requires_a_browser() {
        let mut login = Login {
            online: true,
            pending: Some(CancellationToken::new()),
            account: Some(Arc::new(Account::offline("Alex").unwrap())),
            ..Default::default()
        };
        assert!(!login.ready());
        assert!(login.selected("Steve").is_none());
        login.cancel();
        login.failed(Action::Renew, Error::Credential);
        assert!(matches!(login.retry, Some(Action::Online)));
        assert!(!login.ready());
        login.failed(Action::Startup, Error::Auth("deletion pending"));
        assert!(matches!(login.retry, Some(Action::Forget)));
    }

    #[test]
    fn switching_modes_preserves_the_selected_session() {
        let mut login = Login {
            account: Some(Arc::new(Account::offline("Alex").unwrap())),
            ..Default::default()
        };
        assert_eq!(login.selected("Steve").unwrap().name, "Steve");
        login.online = true;
        assert_eq!(login.selected("Steve").unwrap().name, "Alex");
        login.failed(Action::Renew, Error::Auth("refresh revoked"));
        assert!(matches!(login.retry, Some(Action::Authorize)));
        assert!(login.selected("Steve").is_none());
    }
}
