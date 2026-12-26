use super::{Cx, Launcher};
use crate::game::{self, Failure, Request};
use crate::i18n::MessageId as M;

pub(super) enum Session {
    Idle,
    Preparing(String),
    Running(String),
    Failed(Failure),
}

impl Session {
    pub(super) fn busy(&self) -> bool {
        matches!(self, Self::Preparing(_) | Self::Running(_))
    }

    pub(super) fn label(&self, i18n: &crate::i18n::I18n, subtitle: String) -> (String, String) {
        match self {
            Self::Idle => (i18n.text(M::LaunchGame), subtitle),
            Self::Preparing(name) => (i18n.text(M::Preparing), name.clone()),
            Self::Running(name) => (i18n.text(M::Running), name.clone()),
            Self::Failed(reason) => (
                i18n.text(M::Restart),
                match reason {
                    Failure::Java(major) => {
                        i18n.with(M::JavaMissing, &[("major", &major.to_string())])
                    }
                    Failure::Expired => i18n.text(M::LoginRequired),
                    Failure::Account => i18n.text(M::InvalidName),
                    Failure::Files => i18n.text(M::FilesInvalid),
                    Failure::Version => i18n.text(M::InvalidVersion),
                    Failure::Incompatible => i18n.text(M::Incompatible),
                    Failure::Spawn => i18n.text(M::SpawnFailed),
                    Failure::Worker => i18n.text(M::WorkerFailed),
                    Failure::Exit(Some(code)) => {
                        i18n.with(M::ExitCode, &[("code", &code.to_string())])
                    }
                    Failure::Exit(None) => i18n.text(M::Interrupted),
                },
            ),
        }
    }
}

impl Launcher {
    pub(super) fn launch_game(&mut self, cx: &mut Cx) {
        if !self.login.ready()
            || self.session.busy()
            || self.vanilla.installing()
            || self.community.downloading()
        {
            return;
        }
        let (Some(root), Some(item)) = (self.catalog.directory(), self.catalog.current()) else {
            return;
        };
        let Some(account) = self.login.selected(self.offline.name(cx)) else {
            self.session = Session::Failed(Failure::Account);
            cx.notify();
            return;
        };
        let request = Request {
            root: root.to_owned(),
            version: item.name.clone(),
            account,
            isolation: launcher_core::launch::Isolation::default(),
        };
        if request.account.is_expired() {
            self.renew_for_launch(request, cx);
        } else {
            self.start_game(request, false, cx);
        }
    }

    pub(super) fn start_game(&mut self, request: Request, renewed: bool, cx: &mut Cx) {
        self.session = Session::Preparing(request.version.clone());
        let offline_name = self
            .login
            .is_offline()
            .then(|| request.account.name.clone());
        let retry = (!renewed).then(|| request.clone());
        cx.notify();
        let start = tokio::spawn(
            request.start([self.i18n.text(M::LogRunning), self.i18n.text(M::LogExit)]),
        );
        cx.spawn(async move |this, cx| {
            let result = match start.await.unwrap_or(Err(Failure::Worker)) {
                Ok(running) => {
                    let wait = tokio::spawn(game::wait(running));
                    let _ = this.update(cx, |app, cx| {
                        if let Session::Preparing(name) = &mut app.session {
                            if let Some(name) = offline_name {
                                app.offline.remember(name);
                            }
                            app.session = Session::Running(std::mem::take(name));
                            cx.notify();
                        }
                    });
                    wait.await.unwrap_or(Err(Failure::Worker))
                }
                Err(error) => Err(error),
            };
            let _ = this.update(cx, |app, cx| {
                app.session = match result {
                    Ok(()) => Session::Idle,
                    Err(Failure::Expired) => {
                        if let Some(request) = retry {
                            app.session = Session::Idle;
                            app.renew_for_launch(request, cx);
                            return;
                        }
                        Session::Failed(Failure::Expired)
                    }
                    Err(error) => Session::Failed(error),
                };
                if matches!(app.session, Session::Idle) {
                    app.renew_if_expired(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
}
