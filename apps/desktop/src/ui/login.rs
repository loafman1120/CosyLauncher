use super::{Cx, Launcher};
use crate::widgets::*;
use gpui::{prelude::*, *};
use launcher_core::{
    CancellationToken, Error,
    account::{Account, Microsoft},
};
use std::sync::Arc;

const VERIFY: &str = "https://www.microsoft.com/devicelogin";

#[derive(Default)]
pub(super) struct Login {
    online: bool,
    account: Option<Arc<Account>>,
    pending: Option<CancellationToken>,
    code: Option<String>,
    error: Option<&'static str>,
}

impl Login {
    pub(super) fn ready(&self) -> bool {
        !self.online || self.account.is_some()
    }

    pub(super) fn selected(&self, offline: &str) -> Option<Arc<Account>> {
        if self.online {
            self.account.clone()
        } else {
            Account::offline(offline).ok().map(Arc::new)
        }
    }

    pub(super) fn expired(&mut self) {
        self.account = None;
        self.error = Some("正版登录已过期，请重新登录");
    }

    fn cancel(&mut self) {
        if let Some(token) = self.pending.take() {
            token.cancel();
        }
        self.code = None;
        self.error = None;
    }
}

fn message(error: Error) -> &'static str {
    match error {
        Error::Invalid("Microsoft client ID") => "请配置 Microsoft 客户端 ID",
        Error::Auth("public client required") => "请在 Azure 启用公共客户端流",
        Error::Xbox(2148916233) => "请先创建 Xbox 档案",
        Error::Xbox(2148916238) => "请检查 Xbox 家庭账号限制",
        Error::Xbox(_) => "Xbox 授权失败，请检查账号设置",
        Error::Auth("Minecraft Java entitlement") => "当前账号没有 Java 版许可",
        Error::Auth("Minecraft Java profile not created") => "请先在官网创建 Java 版角色",
        Error::Auth("device code expired") => "设备码已过期，请重试",
        Error::Auth("authorization declined") => "已拒绝 Microsoft 授权",
        Error::Http(e) if e.status().is_some_and(|s| s.as_u16() == 403) => {
            "访问被拒绝，请检查应用权限"
        }
        Error::Http(e) if e.status().is_some_and(|s| s.as_u16() == 400) => {
            "请检查应用注册与公共客户端设置"
        }
        Error::Http(_) => "登录请求失败，请检查网络后重试",
        _ => "正版登录失败，请重试",
    }
}

impl Launcher {
    fn choose_account(&mut self, online: bool, cx: &mut Cx) {
        if self.session.busy() {
            return;
        }
        self.session = super::session::Session::Idle;
        self.login.cancel();
        self.login.online = online;
        cx.notify();
        if !online || self.login.account.is_some() {
            return;
        }
        let cancel = CancellationToken::new();
        self.login.pending = Some(cancel.clone());
        let stop = cancel.clone();
        let begin = tokio::spawn(async move {
            let id = std::env::var("COSY_MICROSOFT_CLIENT_ID")
                .ok()
                .or_else(|| option_env!("COSY_MICROSOFT_CLIENT_ID").map(str::to_owned))
                .unwrap_or_default();
            let service = Microsoft::from_client_id(&id)?;
            tokio::select! {
                _ = stop.cancelled() => Err(Error::Cancelled),
                device = service.begin_session() => Ok((service,device?)),
            }
        });
        cx.spawn(async move |this, cx| {
            let result = match begin.await.map_err(Error::from).and_then(|r| r) {
                Ok((service, device)) => {
                    if cancel.is_cancelled() {
                        return;
                    }
                    if this
                        .update(cx, |app, cx| {
                            app.login.code = Some(device.user_code.clone());
                            cx.notify();
                            cx.open_url(VERIFY);
                        })
                        .is_err()
                    {
                        return;
                    }
                    let stop = cancel.clone();
                    tokio::spawn(async move { service.finish(device, false, &stop).await })
                        .await
                        .map_err(Error::from)
                        .and_then(|r| r)
                }
                Err(e) => Err(e),
            };
            if cancel.is_cancelled() {
                return;
            }
            let _ = this.update(cx, |app, cx| {
                app.login.pending = None;
                app.login.code = None;
                match result {
                    Ok(account) => app.login.account = Some(Arc::new(account)),
                    Err(e) => app.login.error = Some(message(e)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn account_panel(&self, cx: &Cx) -> Div {
        let login = &self.login;
        let tab = |online, label: &'static str, path: &str| {
            let active = login.online == online;
            pill(active)
                .id(label)
                .child(icon(path).text_color(rgb(if active { WHITE } else { BLUE })))
                .child(label)
                .when(!active && !self.session.busy(), |s| {
                    s.cursor_pointer()
                        .on_click(cx.listener(move |app, _, _, cx| app.choose_account(online, cx)))
                })
        };
        let tabs = center()
            .child(tab(
                true,
                "正版",
                "M12 2 21 6V12Q21 18 12 22Q3 18 3 12V6Z M8 12 11 15 16 9",
            ))
            .child(tab(
                false,
                "离线",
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
        } else if let Some(error) = login.error {
            body.child(small(error)).child(
                button("重新登录")
                    .id("retry-login")
                    .cursor_pointer()
                    .on_click(cx.listener(|app, _, _, cx| app.choose_account(true, cx))),
            )
        } else {
            let body = if let Some(code) = &login.code {
                body.child(small("在 Microsoft 页面输入设备码"))
                    .child(
                        heading(code.clone())
                            .text_size(px(22.))
                            .text_color(rgb(BLUE)),
                    )
                    .child(
                        small("www.microsoft.com/devicelogin")
                            .id("verify")
                            .text_color(rgb(BLUE))
                            .cursor_pointer()
                            .on_click(|_, _, cx| cx.open_url(VERIFY)),
                    )
            } else {
                body.child(small("正在获取设备码…"))
            };
            body.child(
                button("取消登录")
                    .id("cancel-login")
                    .cursor_pointer()
                    .on_click(cx.listener(|app, _, _, cx| app.choose_account(false, cx))),
            )
        };
        column().flex_1().child(tabs).child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::{Account, Arc, CancellationToken, Login};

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
    fn switching_modes_preserves_the_selected_session() {
        let mut login = Login {
            account: Some(Arc::new(Account::offline("Alex").unwrap())),
            ..Default::default()
        };
        assert_eq!(login.selected("Steve").unwrap().name, "Steve");
        login.online = true;
        assert_eq!(login.selected("Steve").unwrap().name, "Alex");
        login.expired();
        assert!(login.selected("Steve").is_none());
    }
}
