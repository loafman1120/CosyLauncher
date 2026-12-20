use super::{Cx, Launcher, Page, input::Input};
use crate::i18n::MessageId as M;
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
    pub status: Option<M>,
    pub loading: bool,
    pub transfer: Option<CancellationToken>,
    pub progress: Option<Transfer>,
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
        self.status = None;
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

pub(super) enum Transfer {
    Error(M),
    Preparing(String),
    Receiving {
        name: String,
        bytes: u64,
        total: f64,
    },
    Complete(String, std::path::PathBuf),
    Failed(String, M),
}
impl Transfer {
    pub fn text(&self, i18n: &crate::i18n::I18n) -> String {
        match self {
            Self::Error(id) => i18n.text(*id),
            Self::Preparing(name) => i18n.with(M::PreparingFile, &[("name", name)]),
            Self::Receiving { name, bytes, total } => i18n.with(
                M::TransferProgress,
                &[
                    ("name", name),
                    ("received", &format!("{:.2}", *bytes as f64 / 1048576.)),
                    ("total", &format!("{total:.2}")),
                ],
            ),
            Self::Complete(name, path) => i18n.with(
                M::DownloadComplete,
                &[("name", name), ("path", &path.display().to_string())],
            ),
            Self::Failed(name, error) => i18n.with(
                M::TransferError,
                &[("name", name), ("error", &i18n.text(*error))],
            ),
        }
    }
}

enum Response {
    Projects(Results<Project>),
    Files(Results<File>),
}

fn message(err: &Error) -> M {
    match err {
        Error::Http(e) if e.status().is_some_and(|s| matches!(s.as_u16(), 401 | 403)) => {
            M::AccessDenied
        }
        Error::Http(e) if e.status().is_some_and(|s| s.as_u16() == 429) => M::RateLimit,
        Error::Http(_) => M::RequestFailed,
        Error::Cancelled => M::Cancelled,
        Error::Conflict(_) => M::FileExists,
        Error::Integrity(_) => M::Integrity,
        Error::Io(e) if e.kind() == std::io::ErrorKind::AlreadyExists => M::FileExists,
        Error::Io(_) => M::DirectoryUnavailable,
        Error::Missing(_) => M::SelectLocal,
        _ => M::ResourceUnavailable,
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
            b.status = M::CurseKey.into();
            return;
        }
        b.loading = true;
        b.status = None;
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
                                    b.status = M::NoResults.into();
                                }
                            }
                            Response::Files(page) => {
                                b.files.extend(page.items);
                                b.more_files = page.next;
                                if b.files.is_empty() {
                                    b.status = M::NoFiles.into();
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
            b.progress = Some(Transfer::Error(M::DirectoryMissing));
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
        b.progress = Some(Transfer::Preparing(name.clone()));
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
                        app.community.progress = Some(Transfer::Receiving {
                            name: name.clone(),
                            bytes,
                            total,
                        });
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
                    Ok(dir) => Some(Transfer::Complete(name, dir)),
                    Err(e) => Some(Transfer::Failed(name, message(&e))),
                };
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{Transfer, message};
    use crate::i18n::{AppLocale, I18n};
    #[test]
    fn pending_transfer_errors_render_in_the_current_language() {
        let status = Transfer::Failed("mod.jar".into(), message(&launcher_core::Error::Cancelled));
        let en = I18n::from_locale(AppLocale::En).unwrap();
        let zh = I18n::from_locale(AppLocale::ZhHans).unwrap();
        assert_eq!(status.text(&en), "Cancelled · mod.jar");
        assert_ne!(status.text(&zh), status.text(&en));
        assert!(status.text(&zh).contains("mod.jar"));
    }
}
