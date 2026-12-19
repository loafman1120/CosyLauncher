use super::{Cx, Launcher};
use crate::game::{self, Failure, Request};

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

    pub(super) fn label(&self, subtitle: String) -> (&'static str, String) {
        match self {
            Self::Idle => ("启动游戏", subtitle),
            Self::Preparing(name) => ("正在准备…", name.clone()),
            Self::Running(name) => ("游戏运行中", name.clone()),
            Self::Failed(reason) => (
                "重新启动",
                match reason {
                    Failure::Java(major) => format!("未找到 Java {major}"),
                    Failure::Expired => "请重新登录正版账号".into(),
                    Failure::Account => "离线昵称无效".into(),
                    Failure::Files => "本地游戏文件缺失、损坏或不可读".into(),
                    Failure::Version => "无法解析版本或启动参数".into(),
                    Failure::Incompatible => "此版本与当前系统不兼容".into(),
                    Failure::Spawn => "无法启动 Java 进程".into(),
                    Failure::Worker => "无法获取启动任务状态".into(),
                    Failure::Exit(Some(code)) => format!("游戏异常退出，退出码 {code}"),
                    Failure::Exit(None) => "游戏进程被中断".into(),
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
        let Some(account) = self.login.selected(&self.demo.account) else {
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
        let retry = (!renewed).then(|| request.clone());
        cx.notify();
        let start = tokio::spawn(request.start());
        cx.spawn(async move |this, cx| {
            let result = match start.await.unwrap_or(Err(Failure::Worker)) {
                Ok(running) => {
                    let wait = tokio::spawn(game::wait(running));
                    let _ = this.update(cx, |app, cx| {
                        if let Session::Preparing(name) = &mut app.session {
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
