use super::{Cx, Launcher, Page, input::Input};
use gpui::{App, Entity};
use launcher_core::{
    CancellationToken, Error, Result,
    addon::{
        CurseForge,
        community::{File, Kind, Page as Results, Project, Service},
    },
    download::Downloader,
    launch::Isolation,
    repository::Repository,
};
use std::{sync::Arc, time::Duration};

// Placeholder for a future credential provider. Do not embed an API key in the binary.
fn curseforge_key() -> Option<String> {
    std::env::var("COSY_CURSEFORGE_API_KEY")
        .ok()
        .filter(|k| !k.trim().is_empty())
}

#[derive(Default)]
pub(super) struct Browser {
    pub inputs: Option<[Entity<Input>; 2]>,
    pub curse: bool,
    pub category: &'static str,
    pub menu: Option<super::downloads::Menu>,
    applied_category: &'static str,
    pub kind: Kind,
    pub projects: Vec<Project>,
    pub files: Vec<File>,
    pub query: String,
    pub game: String,
    pub more: Option<u32>,
    pub more_files: Option<u32>,
    pub status: String,
    pub loading: bool,
    pub transfer: Option<CancellationToken>,
    pub progress: String,
    request: CancellationToken,
    generation: u64,
    service: Option<Arc<Service>>,
    network: Option<Downloader>,
}
impl Drop for Browser {
    fn drop(&mut self) {
        self.request.cancel();
        if let Some(token) = &self.transfer {
            token.cancel();
        }
    }
}
impl Browser {
    pub fn downloading(&self) -> bool {
        self.transfer.is_some()
    }
    pub fn leave_detail(&mut self) {
        self.request.cancel();
        self.generation += 1;
        self.loading = false;
        self.status.clear();
        self.files.clear();
        self.more_files = None;
    }
    fn read_inputs(&mut self, cx: &App) {
        if let Some([name, version]) = &self.inputs {
            self.query = name.read(cx).text.trim().to_owned();
            self.game = version.read(cx).text.trim().to_owned();
        }
    }
}

enum Response {
    Projects(Results<Project>),
    Files(Results<File>),
}

fn message(err: &Error) -> &'static str {
    match err {
        Error::Http(e) if e.status().is_some_and(|s| matches!(s.as_u16(), 401 | 403)) => {
            "服务拒绝访问，请检查授权或分发权限"
        }
        Error::Http(e) if e.status().is_some_and(|s| s.as_u16() == 429) => {
            "请求过于频繁，请稍后重试"
        }
        Error::Http(_) => "网络请求失败，请稍后重试",
        Error::Cancelled => "已取消",
        Error::Conflict(_) => "同名文件已存在，未覆盖",
        Error::Integrity(_) => "文件校验失败",
        Error::Io(e) if e.kind() == std::io::ErrorKind::AlreadyExists => "同名文件已存在，未覆盖",
        Error::Io(_) => "目录不可用，请检查权限和剩余空间",
        Error::Missing(_) => "请先选择本地版本",
        _ => "无法读取资源信息",
    }
}

impl Launcher {
    pub(super) fn browse(&mut self, kind: Kind, curse: bool, cx: &mut Cx) {
        self.page = Page::Mods;
        let b = &mut self.community;
        b.menu = None;
        if b.kind != kind || b.curse != curse {
            b.category = "";
        }
        if b.curse != curse {
            b.service = None;
        }
        b.kind = kind;
        b.curse = curse;
        self.request_resources(None, 0, cx);
    }

    pub(super) fn request_resources(&mut self, detail: Option<usize>, offset: u32, cx: &mut Cx) {
        let b = &mut self.community;
        b.request.cancel();
        b.request = CancellationToken::new();
        b.generation += 1;
        let generation = b.generation;
        let token = b.request.clone();
        let project = if let Some(index) = detail {
            let Some(p) = b.projects.get(index) else {
                return;
            };
            self.page = Page::Detail(index);
            if offset == 0 {
                b.files.clear();
                b.more_files = None;
            }
            Some(p.id.clone())
        } else {
            if offset == 0 {
                b.read_inputs(cx);
                b.applied_category = b.category;
                b.projects.clear();
                b.more = None;
            }
            None
        };
        cx.notify();
        let key = b.curse.then(curseforge_key).flatten();
        if b.curse && key.is_none() {
            b.loading = false;
            b.status = "CurseForge API Key 尚未配置，可切换到 Modrinth".into();
            return;
        }
        b.loading = true;
        b.status.clear();
        let (kind, curse, query, game, service) = (
            b.kind,
            b.curse,
            b.query.clone(),
            b.game.clone(),
            b.service.clone(),
        );
        let category = b.applied_category;
        let network = b.network.clone();
        let task = tokio::spawn(async move {
            let network = match network {
                Some(client) => client,
                None => Downloader::new(8, 2, None)?,
            };
            let service = match service {
                Some(service) => service,
                None if curse => Arc::new(Service::CurseForge(CurseForge::new(
                    key.as_deref().ok_or(Error::Invalid("API key"))?,
                )?)),
                None => Arc::new(Service::Modrinth(network.clone())),
            };
            let result = match project {
                Some(id) => Response::Files(service.files(kind, &id, &game, offset, &token).await?),
                None => Response::Projects(
                    service
                        .search(kind, &query, category, &game, offset, &token)
                        .await?,
                ),
            };
            Ok::<_, Error>((network, service, result))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await.map_err(Error::from).and_then(|r| r);
            let _ = this.update(cx, |app, cx| {
                let b = &mut app.community;
                if generation != b.generation {
                    return;
                }
                b.loading = false;
                match result {
                    Ok((network, service, response)) => {
                        b.network = Some(network);
                        b.service = Some(service);
                        match response {
                            Response::Projects(page) => {
                                b.projects.extend(page.items);
                                b.more = page.next;
                                if b.projects.is_empty() {
                                    b.status = "没有找到符合条件的资源".into();
                                }
                            }
                            Response::Files(page) => {
                                b.files.extend(page.items);
                                b.more_files = page.next;
                                if b.files.is_empty() {
                                    b.status = "当前结果中没有可用文件".into();
                                }
                            }
                        }
                    }
                    Err(e) => b.status = message(&e).into(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn download_file(&mut self, index: usize, cx: &mut Cx) {
        let Page::Detail(project) = self.page else {
            return;
        };
        let b = &mut self.community;
        if self.session.busy()
            || self.vanilla.installing()
            || b.downloading()
            || !b.projects[project].allowed
        {
            return;
        }
        let Some(mut job) = b.files.get(index).and_then(|f| f.transfer.clone()) else {
            return;
        };
        let Some(root) = self.catalog.directory().map(ToOwned::to_owned) else {
            b.progress = "无法定位游戏目录".into();
            cx.notify();
            return;
        };
        let Some(network) = &b.network else { return };
        let (http, progress) = network.tracked();
        let total = job.size.unwrap_or_default() as f64 / 1048576.;
        let kind = b.kind;
        let instance = self.catalog.current().map(|v| v.name.clone());
        let name = b.files[index].name.clone();
        let token = CancellationToken::new();
        b.transfer = Some(token.clone());
        b.progress = format!("正在准备 {name}");
        cx.notify();
        let task = tokio::spawn(async move {
            let dir = tokio::task::spawn_blocking({
                let token = token.clone();
                move || -> Result<_> {
                    let base = match kind {
                        Kind::Pack | Kind::Data => root,
                        _ => {
                            let id = instance.ok_or_else(|| Error::Missing("instance".into()))?;
                            let repo = Repository::scan(&root, || token.is_cancelled())?;
                            let game = repo.resolve(&id)?;
                            Isolation::default().directory(
                                &root,
                                &id,
                                crate::game::is_modded(&game),
                            )?
                        }
                    };
                    Ok(base.join(kind.folder()))
                }
            })
            .await??;
            job.path = dir.join(&job.path);
            http.fetch_new(&job, &token).await?;
            Ok::<_, Error>(dir)
        });
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            while !task.is_finished() {
                executor.timer(Duration::from_millis(150)).await;
                let bytes = progress.borrow().received;
                if this
                    .update(cx, |app, cx| {
                        app.community.progress = format!(
                            "已接收 {:.2} MiB · 文件大小 {total:.2} MiB · {name}",
                            bytes as f64 / 1048576.
                        );
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let result = task.await.map_err(Error::from).and_then(|r| r);
            let _ = this.update(cx, |app, cx| {
                app.community.transfer = None;
                app.community.progress = match result {
                    Ok(dir) => format!("下载完成 · {name} · {}", dir.display()),
                    Err(e) => format!("{} · {name}", message(&e)),
                };
                cx.notify();
            });
        })
        .detach();
    }
}
