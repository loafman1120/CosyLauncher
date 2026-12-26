use super::{Cx, Launcher};
use crate::i18n::MessageId as M;
use crate::widgets::*;
use gpui::{prelude::*, *};
use launcher_core::{
    CancellationToken, Error,
    account::{
        Account, AuthStage, DeviceLogin, LoginOutcome, LoginStore, Microsoft, ProfileId,
        SavedProfile,
    },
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
    Select(ProfileId),
    Online,
    Authorize,
    Offline,
    Forget,
    Renew,
}

enum Reply {
    Offline,
    Empty,
    Cached,
    SignedIn(LoginOutcome),
    Device(LoginStore, DeviceLogin),
}

fn store(progress: Option<tokio::sync::watch::Sender<AuthStage>>) -> Result<LoginStore, Error> {
    let id = std::env::var("COSY_MICROSOFT_CLIENT_ID")
        .ok()
        .or_else(|| option_env!("COSY_MICROSOFT_CLIENT_ID").map(str::to_owned))
        .unwrap_or_default();
    let directory = dirs::config_local_dir().ok_or(Error::Auth("account directory"))?;
    let mut service = Microsoft::from_client_id(&id)?;
    if let Some(sender) = progress {
        service = service.with_progress(sender);
    }
    Ok(LoginStore::new(service, &directory.join("CosyLauncher")))
}

async fn execute(
    action: Action,
    current: Option<Arc<Account>>,
    cancel: CancellationToken,
    progress: tokio::sync::watch::Sender<AuthStage>,
) -> Result<Reply, Error> {
    let _guard = OPERATIONS.lock().await;
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    let store = store(Some(progress))?;
    match action {
        Action::Offline => {
            store.offline().await?;
            return Ok(Reply::Offline);
        }
        Action::Forget => {
            if let Some(account) = current {
                store.select(account.id).await?;
            }
            store.forget().await?;
            return Ok(Reply::Empty);
        }
        Action::Authorize => {}
        Action::Startup | Action::Online | Action::Renew | Action::Select(_) => {
            if let Action::Select(id) = action {
                store.select(id).await?;
            }
            if let Some(outcome) = store
                .restore(action == Action::Startup, current.as_deref())
                .await?
            {
                return Ok(Reply::SignedIn(outcome));
            }
            if action == Action::Startup && !store.profiles().await?.is_empty() {
                return Ok(Reply::Offline);
            }
            if current.is_some_and(|a| !a.is_expired()) {
                return Ok(Reply::Cached);
            }
            if action == Action::Renew {
                return Err(Error::Auth("missing credential"));
            }
            return Ok(Reply::Empty);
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
    menu: bool,
    adding: bool,
    choice: Option<ProfileId>,
    progress: u8,
    progress_task: Option<Task<()>>,
    profiles: Vec<SavedProfile>,
    account: Option<Arc<Account>>,
    avatar: Option<Arc<Image>>,
    pending: Option<CancellationToken>,
    verification: Option<Verification>,
    authorized_device: bool,
    error: Option<M>,
    action: Option<Action>,
    retry: Option<Action>,
    renewal: Option<Task<()>>,
}

impl Login {
    pub(super) fn is_offline(&self) -> bool {
        !self.online
    }

    pub(super) fn ready(&self) -> bool {
        !self.online || (!self.adding && self.account.is_some() && self.pending.is_none())
    }

    pub(super) fn selected(&self, offline: &str) -> Option<Arc<Account>> {
        if self.online {
            if !self.ready() {
                return None;
            }
            self.account.clone()
        } else {
            Account::offline(offline).ok().map(Arc::new)
        }
    }

    fn authorized(&mut self) {
        self.verification = None;
        self.authorized_device = true;
        // Stay pending until the Minecraft profile and account are ready.
    }

    fn failed(&mut self, action: Action, error: Error) {
        if self.online && !self.adding {
            self.account = None;
        }
        self.retry = Some(match (&error, action) {
            (_, Action::Forget) | (Error::Auth("deletion pending"), _) => Action::Forget,
            (_, Action::Offline) => Action::Offline,
            (Error::Auth("missing credential" | "refresh revoked"), _) | (_, Action::Authorize) => {
                Action::Authorize
            }
            (_, Action::Select(id)) => Action::Select(id),
            _ => Action::Online,
        });
        self.error = Some(message(error));
    }

    fn show_picker(&mut self) {
        self.pick(None);
    }

    fn pick(&mut self, choice: Option<ProfileId>) {
        self.cancel();
        self.choice = choice;
        self.adding = true;
    }

    fn picker_action(&self) -> Action {
        self.choice.map_or(Action::Authorize, Action::Select)
    }

    fn cancel(&mut self) {
        self.progress_task = None;
        self.progress = 0;
        self.choice = None;
        self.menu = false;
        self.renewal = None;
        if let Some(token) = self.pending.take() {
            token.cancel();
        }
        self.verification = None;
        self.authorized_device = false;
        self.error = None;
        self.action = None;
        self.retry = None;
    }
}

fn message(error: Error) -> M {
    match error {
        Error::Auth("account exchange timeout") => M::Timeout,
        Error::Http(ref error) if error.is_timeout() => M::Timeout,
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
        self.login.adding = action == Action::Authorize;
        if let Action::Select(id) = action {
            self.login.choice = Some(id);
            if self.login.account.as_ref().is_some_and(|a| a.id != id) {
                self.login.account = None;
            }
        }
        let cancel = CancellationToken::new();
        self.login.pending = Some(cancel.clone());
        self.login.action = Some(action);
        cx.notify();
        let (progress, mut stages) = tokio::sync::watch::channel(AuthStage::DeviceCode);
        self.login.progress_task = Some(cx.spawn(async move |this, cx| {
            while stages.changed().await.is_ok() {
                let stage = *stages.borrow_and_update();
                if this
                    .update(cx, |app, cx| {
                        app.login.progress = match stage {
                            AuthStage::DeviceCode => 5,
                            AuthStage::DeviceToken => 10,
                            AuthStage::Refresh => 15,
                            AuthStage::XboxLive => 25,
                            AuthStage::Xsts => 45,
                            AuthStage::MinecraftLogin => 65,
                            AuthStage::Store => 80,
                            AuthStage::Profile => 90,
                            AuthStage::License => 95,
                        };
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
        let worker = tokio::spawn(execute(
            action,
            self.login.account.clone(),
            cancel.clone(),
            progress,
        ));
        cx.spawn(async move |this, cx| {
            let reply = worker.await.map_err(Error::from).and_then(|r| r);
            if cancel.is_cancelled() {
                return;
            }
            let result = match reply {
                Ok(Reply::Device(store, device)) => {
                    let verification = Verification::from_device(&device);
                    let stop = cancel.clone();
                    let (authorized, received) = tokio::sync::oneshot::channel();
                    // Start polling before handing focus to the system browser.
                    let worker = tokio::spawn(async move {
                        let _guard = OPERATIONS.lock().await;
                        store
                            .finish_with_notification(device, &stop, move || {
                                let _ = authorized.send(());
                            })
                            .await
                            .map(Reply::SignedIn)
                    });
                    if this
                        .update(cx, |app, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(
                                verification.code.clone(),
                            ));
                            cx.open_url(&verification.uri);
                            app.login.verification = Some(verification);
                            cx.notify();
                        })
                        .is_err()
                    {
                        cancel.cancel();
                        return;
                    }
                    // On failure the worker drops the sender and the error below is displayed.
                    if received.await.is_ok()
                        && !cancel.is_cancelled()
                        && this
                            .update(cx, |app, cx| {
                                app.login.authorized();
                                cx.notify();
                            })
                            .is_err()
                    {
                        cancel.cancel();
                        return;
                    }
                    worker.await.map_err(Error::from).and_then(|r| r)
                }
                other => other,
            };
            if cancel.is_cancelled() {
                return;
            }
            // Never delay an authorization error behind another account operation.
            let profiles = if result.is_ok() || action != Action::Authorize {
                tokio::spawn(async { store(None)?.profiles().await })
                    .await
                    .ok()
                    .and_then(Result::ok)
            } else {
                None
            };
            if cancel.is_cancelled() {
                return;
            }
            let _ = this.update(cx, |app, cx| {
                let login = &mut app.login;
                if let Some(profiles) = profiles {
                    login.profiles = profiles;
                }
                login.progress_task = None;
                login.pending = None;
                login.action = None;
                login.verification = None;
                login.authorized_device = false;
                match result {
                    Ok(Reply::SignedIn(outcome)) => {
                        tracing::info!(
                            saved = outcome.warning.is_none(),
                            "Minecraft login completed"
                        );
                        login.choice = None;
                        login.adding = false;
                        login.avatar = None;
                        login.account = Some(Arc::new(outcome.account));
                        login.error = outcome.warning.map(message);
                    }
                    Ok(Reply::Cached) => login.choice = None,
                    Ok(Reply::Empty) => {
                        login.account = None;
                        login.adding = true;
                    }
                    Ok(Reply::Offline) => login.online = false,
                    Ok(Reply::Device(..)) => return,
                    Err(e) => {
                        login.failed(action, e);
                        tracing::warn!(
                            reason = login.error.map(|m| m.key()),
                            "login operation failed"
                        );
                    }
                }
                if login.online
                    && login.ready()
                    && let Some(account) = login.account.clone()
                {
                    if login.avatar.is_none()
                        && let Some(url) = &account.skin_url
                    {
                        Self::load_avatar(Arc::downgrade(&account), url.clone(), cx);
                    }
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
            && self.login.ready()
            && self
                .login
                .account
                .as_ref()
                .is_some_and(|account| account.is_expired())
        {
            self.login_action(Action::Renew, None, cx);
        }
    }

    fn load_avatar(owner: std::sync::Weak<Account>, url: String, cx: &mut Cx) {
        let worker = tokio::spawn(async move {
            let client = reqwest::Client::builder()
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .timeout(std::time::Duration::from_secs(10))
                .build()?;
            let skin = launcher_core::image::ImageLoader::new(client)
                .with_max_bytes(256 * 1024)
                .load_url(&url, Default::default())
                .await?;
            launcher_core::image::player_face(&skin)
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(bytes)) = worker.await else { return };
            let _ = this.update(cx, |app, cx| {
                if let Some(account) = &app.login.account
                    && std::ptr::eq(owner.as_ptr(), Arc::as_ptr(account))
                {
                    app.login.avatar = Some(Arc::new(Image::from_bytes(ImageFormat::Png, bytes)));
                    cx.notify();
                }
            });
        })
        .detach();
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

    pub(super) fn login_dialog(&self, cx: &Cx) -> Option<Div> {
        let verification = self.login.verification.as_ref()?;
        let uri = verification.uri.clone();
        let code = verification.code.clone();
        let action = |id: &'static str, label| {
            button(self.i18n.text(label))
                .id(id)
                .w_auto()
                .px_3()
                .h(px(32.))
                .border_color(rgb(0x354251))
                .text_color(rgb(0x354251))
                .cursor_pointer()
                .hover(|s| {
                    s.bg(rgb(PALE))
                        .border_color(rgb(BLUE))
                        .text_color(rgb(BLUE))
                })
        };
        let actions = row()
            .justify_end()
            .gap_3()
            .mt_1()
            .child(action("reopen", M::OpenAgain).on_click(move |_, _, cx| cx.open_url(&uri)))
            .child(action("copy-code", M::CopyCode).on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(code.clone()))
            }))
            .child(
                action("cancel-device", M::CancelLogin).on_click(cx.listener(|app, _, _, cx| {
                    app.login.cancel();
                    cx.notify();
                })),
            );
        let dialog = column()
            .w(px(660.))
            .p_6()
            .gap_4()
            .rounded_lg()
            .shadow_xl()
            .bg(rgb(WHITE))
            .text_size(px(15.))
            .line_height(px(20.))
            .text_color(rgb(0x575d64))
            .child(
                div()
                    .text_size(px(23.))
                    .line_height(px(30.))
                    .text_color(rgb(BLUE))
                    .pb_2()
                    .border_b_2()
                    .border_color(rgb(BLUE))
                    .child(self.i18n.text(M::LoginTitle)),
            )
            .child(
                self.i18n
                    .with(M::EnterCode, &[("code", &verification.code)]),
            )
            .child(self.i18n.with(M::DeviceHelp, &[("uri", &verification.uri)]))
            .child(actions);
        Some(
            center()
                .absolute()
                .inset_0()
                .occlude()
                .bg(rgba(0x00000059))
                .child(dialog),
        )
    }

    fn account_menu(&self, cx: &Cx) -> Stateful<Div> {
        let login = &self.login;
        let option = |id: usize, label: String, active: bool| {
            row()
                .id(("profile", id))
                .flex_none()
                .px_2()
                .h(px(25.))
                .cursor_pointer()
                .when(active, |s| s.bg(rgb(0xcfe6fc)))
                .hover(|s| s.bg(rgb(PALE)))
                .child(div().truncate().child(label))
        };
        let menu = column()
            .id("account-options")
            .max_h(px(126.))
            .overflow_y_scroll()
            .bg(rgb(WHITE))
            .border_1()
            .border_color(rgb(BLUE))
            .rounded_sm()
            .occlude()
            .shadow_sm()
            .child(
                option(0, self.i18n.text(M::AddAccount), login.choice.is_none()).on_click(
                    cx.listener(|app, _, _, cx| {
                        app.login.show_picker();
                        cx.notify();
                    }),
                ),
            )
            .children(login.profiles.iter().enumerate().map(|(i, profile)| {
                let id = profile.id;
                option(i + 1, profile.name.clone(), login.choice == Some(id)).on_click(cx.listener(
                    move |app, _, _, cx| {
                        app.login.pick(Some(id));
                        cx.notify();
                    },
                ))
            }));
        menu.on_mouse_down_out(cx.listener(|app, _, _, cx| {
            app.login.menu = false;
            cx.notify();
        }))
    }

    fn account_picker(&self, cx: &Cx) -> Div {
        let login = &self.login;
        let label = login
            .profiles
            .iter()
            .find(|profile| Some(profile.id) == login.choice)
            .map_or_else(
                || self.i18n.text(M::AddAccount),
                |profile| profile.name.clone(),
            );
        let busy = login.pending.is_some();
        let open = login.menu;
        let toggle = row()
            .h(px(29.))
            .px_2()
            .rounded_sm()
            .border_1()
            .border_color(rgb(0x79aff1))
            .justify_between()
            .when(login.menu, |s| s.bg(rgb(PALE)).border_color(rgb(BLUE)))
            .child(div().min_w_0().truncate().child(label))
            .child(
                icon(if login.menu { UP } else { DOWN })
                    .size(px(13.))
                    .text_color(rgb(if busy {
                        0xcccccc
                    } else if open {
                        BLUE
                    } else {
                        0x74adf1
                    })),
            )
            .id("account-picker")
            .when(busy, |s| {
                s.bg(rgb(0xebebeb))
                    .border_color(rgb(0xcccccc))
                    .text_color(rgb(0x56616b))
            })
            .when(!busy, |s| {
                s.cursor_pointer()
                    .hover(|s| s.bg(rgb(PALE)))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.login.menu = !open;
                        cx.notify();
                    }))
            });
        let mut field = div().relative().flex_1().min_w_0().child(toggle);
        if login.menu {
            let menu = self.account_menu(cx);
            field = field.child(deferred(
                div().absolute().top(px(28.)).left_0().right_0().child(menu),
            ));
        }
        row().w_full().gap(px(10.)).child(field).child(
            button(if busy {
                format!("{}%", login.progress)
            } else {
                self.i18n.text(M::SignIn)
            })
            .id("account-action")
            .w(px(60.))
            .flex_none()
            .h(px(29.))
            .border_color(rgb(0xaaaaaa))
            .text_color(rgb(0xaaaaaa))
            .when(!busy, |s| {
                s.border_color(rgb(BLUE))
                    .text_color(rgb(BLUE))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(PALE)))
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.login_action(app.login.picker_action(), None, cx)
                    }))
            }),
        )
    }

    fn account_links(&self) -> Div {
        let link = |label: M, url: &'static str| {
            div()
                .id(label.key())
                .cursor_pointer()
                .text_color(rgb(0xbcc3cb))
                .hover(|s| s.text_color(rgb(BLUE)))
                .child(format!("»  {}", self.i18n.text(label)))
                .on_click(move |_, _, cx| cx.open_url(url))
        };
        center()
            .gap_6()
            .text_size(px(13.))
            .child(link(
                M::BuyGame,
                "https://www.minecraft.net/store/minecraft-java-bedrock-edition-pc",
            ))
            .child(link(M::GameSite, "https://www.minecraft.net/"))
    }

    fn profile_card(&self, account: &Account, cx: &Cx) -> Div {
        let avatar = center().size(px(56.)).shadow_md();
        let avatar = if let Some(image) = &self.login.avatar {
            avatar.child(img(Arc::clone(image)).size_full())
        } else {
            let eye = || div().w(px(6.)).h(px(12.)).bg(rgb(0xffc562));
            avatar.bg(rgb(0x797682)).child(
                center()
                    .size(px(42.))
                    .border_4()
                    .border_color(rgb(0x565260))
                    .bg(rgb(0x29273e))
                    .gap(px(12.))
                    .child(eye())
                    .child(eye()),
            )
        };
        let tool = |id: &'static str, path: &str| {
            center()
                .id(id)
                .group(id)
                .size(px(30.))
                .cursor_pointer()
                .child(
                    icon(path)
                        .size(px(18.))
                        .text_color(rgb(0x86bff9))
                        .group_hover(id, |s| s.text_color(rgb(0x2389ef))),
                )
        };
        let tools = center()
            .w(px(110.))
            .h(px(30.))
            .gap(px(3.))
            .rounded_md()
            .bg(rgb(0xedf6ff))
            .invisible()
            .group_hover("profile", |s| s.visible())
            .child(
                tool("skin", "M8 3Q12 7 16 3L23 9L19 13L17 11V21H7V11L5 13L1 9Z").on_click(
                    |_, _, cx| cx.open_url("https://www.minecraft.net/msaprofile/mygames/editskin"),
                ),
            )
            .child(
                tool(
                    "rename",
                    "M3 21L4 14L16 2L22 8L10 20Z M4 14L10 20M12 6L18 12",
                )
                .on_click(|_, _, cx| {
                    cx.open_url("https://www.minecraft.net/msaprofile/mygames/editprofile")
                }),
            )
            .child(
                tool(
                    "switch-account",
                    "M22 12A10 10 0 1 1 2 12A10 10 0 1 1 22 12M6 10H17L13 6M18 14H7L11 18",
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    app.login.show_picker();
                    cx.notify();
                })),
            );
        let slot = center()
            .w(px(190.))
            .h(px(30.))
            .when(!self.session.busy(), |s| s.child(tools));
        column()
            .group("profile")
            .items_center()
            .pt(px(32.))
            .child(avatar)
            .child(
                div()
                    .mt(px(20.))
                    .mb(px(16.))
                    .text_size(px(17.))
                    .line_height(px(23.))
                    .text_color(rgb(0x354251))
                    .child(account.name.clone()),
            )
            .child(slot)
            .when_some(self.login.error, |s, error| {
                s.child(
                    small(
                        self.i18n
                            .with(M::TemporaryLogin, &[("error", &self.i18n.text(error))]),
                    )
                    .mt_2(),
                )
            })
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
        let body = if login.online
            && login.ready()
            && let Some(account) = &login.account
        {
            body.child(self.profile_card(account, cx))
        } else if login.online
            && (login.pending.is_none()
                || matches!(login.action, Some(Action::Select(_) | Action::Authorize)))
            && login.retry.is_none()
            && !self.session.busy()
        {
            body.gap(px(24.))
                .child(
                    icon("M3 22A9 9 0 0 1 21 22M12 2A5.3 5.3 0 1 1 12 12.6A5.3 5.3 0 1 1 12 2")
                        .size(px(48.))
                        .text_color(rgb(0x5294d5)),
                )
                .child(self.account_picker(cx))
                .mt_2()
                .child(self.account_links())
        } else if login.ready() {
            body.child(self.offline_panel(cx))
                .when(login.retry == Some(Action::Offline), |s| {
                    s.child(
                        button(self.i18n.text(M::Retry))
                            .id("retry-offline")
                            .cursor_pointer()
                            .on_click(cx.listener(|app, _, _, cx| app.choose_account(false, cx))),
                    )
                })
                .when_some(login.error, |s, error| {
                    s.child(small(self.i18n.text(error)))
                })
        } else if let Some(error) = login.error {
            let retry = login.retry.unwrap_or(Action::Online);
            body.when(retry != Action::Forget && !login.profiles.is_empty(), |s| {
                s.child(self.account_picker(cx))
            })
            .child(small(self.i18n.text(error)))
            .child(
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
            let body = body.child(small(match login.action {
                Some(Action::Authorize) if login.authorized_device => self.i18n.text(M::Restoring),
                Some(Action::Startup | Action::Online | Action::Select(_)) => {
                    self.i18n.text(M::Restoring)
                }
                Some(Action::Renew) => self.i18n.text(M::Renewing),
                Some(Action::Forget) => self.i18n.text(M::Forgetting),
                _ => self.i18n.text(M::FetchingCode),
            }));
            body.when(login.action != Some(Action::Forget), |s| {
                s.child(
                    button(self.i18n.text(M::CancelLogin))
                        .id("cancel-login")
                        .cursor_pointer()
                        .on_click(cx.listener(|app, _, _, cx| {
                            if app.login.action == Some(Action::Authorize) {
                                app.login.cancel();
                                cx.notify();
                            } else {
                                app.choose_account(false, cx);
                            }
                        })),
                )
            })
        };
        let body = body.when(
            login.online
                && login.error.is_some()
                && !login.adding
                && !login.profiles.is_empty()
                && !login.ready()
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
mod tests;
