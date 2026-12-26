use super::{Cx, Launcher};
use crate::{discovery, widgets::*};
use gpui::{prelude::*, *};
use launcher_core::{
    CancellationToken, Error,
    download::{DownloadStats, Downloader},
    install::{Installer, Release},
    manifest::Platform,
};
use std::{
    sync::{Arc, LazyLock},
    time::Duration,
};

static GRASS: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../../assets/grass.png").to_vec(),
    ))
});

use crate::i18n::MessageId as M;
mod catalog;
#[cfg(test)]
pub(crate) use catalog::release_group;
pub(crate) use catalog::{ReleaseGroup, group_indices, release_date};
mod state;
pub(crate) use state::{Installation, Notice, Vanilla};

impl Launcher {
    fn install_fabric(&mut self, cx: &mut Cx) {
        if self.session.busy() || self.vanilla.installing() || self.community.downloading() {
            return;
        }
        let (Some(index), Some(loader_version), Some(root), Some(network)) = (
            self.vanilla.selected,
            self.vanilla.fabric_versions.first(),
            self.catalog.directory(),
            self.vanilla.network.as_ref(),
        ) else {
            return;
        };
        let Some(release) = self.vanilla.versions.get(index) else {
            return;
        };
        let id = format!("{}-Fabric-{}", release.id, loader_version);
        if self.catalog.items().iter().any(|item| item.name == id) {
            return;
        }
        let release = release.clone();
        let loader_version = loader_version.clone();
        let root = root.to_owned();
        let (network, progress) = network.tracked();
        let cancel = CancellationToken::new();
        self.vanilla.active = Some(Installation {
            id: id.clone(),
            token: cancel.clone(),
            stats: DownloadStats::default(),
        });
        cx.notify();
        let task = tokio::spawn(async move {
            let installer = Installer {
                root: &root,
                network: &network,
                cancel: &cancel,
            };
            if !root.join("versions").join(&release.id).try_exists()? {
                installer.vanilla(&release, &Platform::current()).await?;
            }
            installer
                .loader(
                    &id,
                    &release.id,
                    launcher_core::install::Loader::Fabric,
                    &loader_version,
                    &Platform::current(),
                )
                .await?;
            let report = tokio::task::spawn_blocking(move || discovery::scan(&root)).await??;
            Ok::<_, Error>(report)
        });
        cx.spawn(async move |this, cx| {
            while !task.is_finished() {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                let stats = *progress.borrow();
                if this
                    .update(cx, |app, cx| {
                        if let Some(active) = &mut app.vanilla.active {
                            active.stats = stats;
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    return;
                }
            }
            let result = task.await.map_err(Error::from).and_then(|result| result);
            let _ = this.update(cx, |app, cx| {
                let Some(mut active) = app.vanilla.active.take() else {
                    return;
                };
                let id = std::mem::take(&mut active.id);
                app.vanilla.message = match result {
                    Ok(report) => {
                        app.catalog.finish(&app.i18n, Ok(report));
                        Some(Notice::Installed(id, M::InstallSuccess))
                    }
                    Err(error) => Some(Notice::Failed(id, describe(&error))),
                };
                cx.notify();
            });
        })
        .detach();
    }
}

fn describe(error: &Error) -> M {
    match error {
        Error::Cancelled => M::InstallCancelled,
        Error::Conflict(_) => M::VersionConflict,
        Error::Http(e) if e.is_timeout() => M::Timeout,
        Error::Http(_) => M::DownloadFailed,
        Error::Integrity(_) => M::VerifyFailed,
        Error::Io(_) => M::InstallIo,
        Error::Incompatible => M::InstallIncompatible,
        Error::Worker(_) => M::WorkerStopped,
        _ => M::ManifestInvalid,
    }
}

impl Launcher {
    pub(super) fn load_versions(&mut self, cx: &mut Cx) {
        if self.vanilla.loading || !self.vanilla.versions.is_empty() {
            return;
        }
        let Some(root) = self.catalog.directory().map(ToOwned::to_owned) else {
            self.vanilla.message = Some(Notice::Plain(M::NoDirectory));
            return;
        };
        self.vanilla.loading = true;
        self.vanilla.message = Some(Notice::Plain(M::FetchingVersions));
        cx.notify();
        let task = tokio::spawn(async move {
            let network = Downloader::new(8, 2, None)?;
            let cancel = CancellationToken::new();
            let installer = Installer {
                root: &root,
                network: &network,
                cancel: &cancel,
            };
            let catalog = installer.catalog().await?;
            Ok::<_, Error>((network, catalog.versions))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await.map_err(Error::from).and_then(|r| r);
            let _ = this.update(cx, |app, cx| {
                let page = &mut app.vanilla;
                page.loading = false;
                match result {
                    Ok((network, versions)) if !versions.is_empty() => {
                        page.network = Some(network);
                        page.versions = versions;
                        page.message = None;
                    }
                    Ok(_) => page.message = Some(Notice::Plain(M::VersionsEmpty)),
                    Err(e) => page.message = Some(Notice::ListError(describe(&e))),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn install_vanilla(&mut self, index: usize, cx: &mut Cx) {
        if self.session.busy() || self.vanilla.installing() || self.community.downloading() {
            return;
        }
        let (Some(root), Some(release), Some(network)) = (
            self.catalog.directory(),
            self.vanilla.versions.get(index),
            self.vanilla.network.as_ref(),
        ) else {
            return;
        };
        if self.catalog.items().iter().any(|v| v.name == release.id) {
            return;
        }
        let root = root.to_owned();
        let release = release.clone();
        let (network, progress) = network.tracked();
        let cancel = CancellationToken::new();
        self.vanilla.active = Some(Installation {
            id: release.id.clone(),
            token: cancel.clone(),
            stats: DownloadStats::default(),
        });
        cx.notify();
        let task = tokio::spawn(async move {
            let installer = Installer {
                root: &root,
                network: &network,
                cancel: &cancel,
            };
            installer.vanilla(&release, &Platform::current()).await?;
            let refresh = tokio::task::spawn_blocking(move || discovery::scan(&root))
                .await
                .map_err(Error::from)
                .and_then(|r| r);
            Ok::<_, Error>(refresh)
        });
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            while !task.is_finished() {
                executor.timer(Duration::from_millis(150)).await;
                let stats = *progress.borrow();
                if this
                    .update(cx, |app, cx| {
                        if let Some(active) = &mut app.vanilla.active {
                            active.stats = stats;
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    return;
                }
            }
            let result = task.await.map_err(Error::from).and_then(|r| r);
            let _ = this.update(cx, |app, cx| {
                let Some(mut active) = app.vanilla.active.take() else {
                    return;
                };
                let id = std::mem::take(&mut active.id);
                app.vanilla.message = match result {
                    Ok(Ok(report)) => {
                        let selected = app.catalog.current().map(|v| v.name.clone());
                        app.catalog.finish(&app.i18n, Ok(report));
                        if let Some(index) = app
                            .catalog
                            .items()
                            .iter()
                            .position(|v| Some(&v.name) == selected.as_ref())
                        {
                            app.catalog.select(index);
                        }
                        app.collapsed = false;
                        Some(Notice::Installed(id, M::InstallSuccess))
                    }
                    Ok(_) => Some(Notice::Installed(id, M::RefreshFailed)),
                    Err(e) => Some(Notice::Failed(id, describe(&e))),
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn vanilla_download_page(&self, cx: &Cx) -> Stateful<Div> {
        let page = &self.vanilla;
        let selected = page.selected.unwrap_or(0);
        let version = page
            .versions
            .get(selected)
            .map(|release| release.id.clone())
            .unwrap_or_else(|| self.i18n.text(M::FetchingVersions));
        let top = card()
            .h(px(64.))
            .p_3()
            .flex_row()
            .items_center()
            .gap_3()
            .child(
                div()
                    .id("back-download")
                    .cursor_pointer()
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.vanilla.selected = None;
                        cx.notify();
                    }))
                    .child(
                        icon("M20 12H4M11 5 4 12 11 19")
                            .size(px(22.))
                            .text_color(rgb(0x9aa1aa)),
                    ),
            )
            .child(img(Arc::clone(&GRASS)).size(px(32.)).flex_none())
            .child(
                div()
                    .h(px(30.))
                    .flex_1()
                    .min_w_0()
                    .px_3()
                    .border_1()
                    .border_color(rgb(0x78aff0))
                    .rounded(px(4.))
                    .child(version),
            );
        let loader_card = |name: String, status: String, arrow: bool| {
            card()
                .h(px(40.))
                .p_0()
                .px_4()
                .flex_row()
                .items_center()
                .gap_4()
                .child(div().w(px(116.)).child(name))
                .child(small(status).text_size(px(16.)).flex_1())
                .when(arrow, |s| {
                    s.child(
                        icon("M9 5 16 12 9 19")
                            .size(px(19.))
                            .text_color(rgb(0x34404c)),
                    )
                })
        };
        let fabric_status = if page.fabric_loading {
            self.i18n.text(M::Loading)
        } else if let Some(version) = page.fabric_versions.first() {
            format!("{} · {}", self.i18n.text(M::CanAdd), version)
        } else {
            self.i18n.text(M::CanAdd)
        };
        let fabric = loader_card(self.i18n.text(M::Fabric), fabric_status, true)
            .id("fabric-loader-row")
            .cursor_pointer()
            .on_click(cx.listener(|app, _, _, cx| app.vanilla.load_fabric(cx)));
        let list = column()
            .gap(px(12.))
            .child(loader_card(
                self.i18n.text(M::Forge),
                self.i18n.text(M::Loading),
                false,
            ))
            .child(loader_card(
                self.i18n.text(M::Neoforge),
                self.i18n.text(M::CanAdd),
                true,
            ))
            .child(fabric)
            .child(loader_card(
                "OptiFine".to_owned(),
                self.i18n.text(M::NotAvailable),
                false,
            ));
        let button = button(self.i18n.text(M::StartDownload))
            .id("start-vanilla-download")
            .w(px(136.))
            .h(px(42.))
            .rounded_full()
            .bg(rgb(BLUE))
            .border_color(rgb(BLUE))
            .text_color(rgb(WHITE))
            .cursor_pointer()
            .hover(|s| s.opacity(0.86))
            .when(page.versions.is_empty() || page.active.is_some(), |s| {
                s.opacity(0.55).cursor_default()
            })
            .when(!page.versions.is_empty() && page.active.is_none(), |s| {
                s.on_click(cx.listener(move |app, _, _, cx| {
                    if app.vanilla.fabric_selected && !app.vanilla.fabric_versions.is_empty() {
                        app.install_fabric(cx);
                    } else {
                        app.install_vanilla(selected, cx);
                    }
                }))
            });
        content("vanilla-download")
            .child(top)
            .child(list)
            .child(div().flex_1())
            .child(center().child(button))
    }

    fn vanilla_version_catalog_page(&self, cx: &Cx) -> Stateful<Div> {
        let page = &self.vanilla;
        let mut status = column()
            .flex_1()
            .min_w_0()
            .gap_1()
            .child(heading(self.i18n.text(M::VanillaTitle)).text_size(px(18.)));
        if let Some(root) = self.catalog.directory() {
            status = status.child(
                small(
                    self.i18n
                        .with(M::Official, &[("path", &root.display().to_string())]),
                )
                .truncate()
                .text_color(rgb(MUTED)),
            );
        }
        let mut top = card()
            .flex_row()
            .items_center()
            .gap_3()
            .p_5()
            .rounded_lg()
            .shadow_md()
            .child(
                center()
                    .size(px(48.))
                    .flex_none()
                    .rounded_lg()
                    .bg(rgb(PALE))
                    .child(icon(CUBE).size(px(27.)).text_color(rgb(BLUE))),
            );
        if let Some(active) = &page.active {
            let stats = active.stats;
            let stopping = active.token.is_cancelled();
            let label = if stopping {
                self.i18n.text(M::Cancelling)
            } else {
                self.i18n.text(M::Installing)
            };
            status = status.child(
                small(self.i18n.with(
                    M::InstallProgress,
                    &[
                        ("label", &label),
                        ("id", &active.id),
                        ("done", &stats.completed.to_string()),
                        ("total", &stats.planned.to_string()),
                        (
                            "received",
                            &format!("{:.1}", stats.received as f64 / 1048576.),
                        ),
                    ],
                ))
                .text_color(rgb(BLUE)),
            );
            top = top.child(status).child(
                button(self.i18n.text(M::CancelInstall))
                    .id("cancel-install")
                    .w(px(104.))
                    .rounded_full()
                    .when(!stopping, |s| {
                        s.cursor_pointer()
                            .hover(|s| s.bg(rgb(PALE)))
                            .on_click(cx.listener(|app, _, _, cx| {
                                if let Some(active) = &app.vanilla.active {
                                    active.token.cancel();
                                    cx.notify();
                                }
                            }))
                    }),
            );
        } else {
            if let Some(message) = &page.message {
                status = status.child(
                    small(message.text(&self.i18n)).text_color(rgb(if page.loading {
                        BLUE
                    } else {
                        MUTED
                    })),
                );
            }
            top = top.child(status);
            if !page.loading && page.versions.is_empty() && self.catalog.directory().is_some() {
                top = top.child(
                    button(self.i18n.text(M::Retry))
                        .id("retry-catalog")
                        .w(px(88.))
                        .rounded_full()
                        .bg(rgb(PALE))
                        .border_color(rgb(PALE))
                        .text_color(rgb(BLUE))
                        .cursor_pointer()
                        .on_click(cx.listener(|app, _, _, cx| app.load_versions(cx))),
                );
            }
        }
        let body = content("vanilla-versions").text_color(rgb(0x34404c)).when(
            page.versions.is_empty() || page.active.is_some() || page.message.is_some(),
            |s| s.child(top),
        );
        if page.versions.is_empty() {
            return body;
        }
        let groups = ReleaseGroup::ALL.map(|group| group_indices(&page.versions, group));
        let list =
            column()
                .flex_none()
                .gap(px(14.))
                .children(
                    groups
                        .into_iter()
                        .enumerate()
                        .filter_map(|(group_index, indices)| {
                            if indices.is_empty() {
                                return None;
                            }
                            let group = ReleaseGroup::ALL[group_index];
                            let expanded = page.expanded[group_index];
                            let header = row()
                                .id(("release-group", group_index))
                                .h(px(20.))
                                .flex_none()
                                .cursor_pointer()
                                .justify_between()
                                .child(heading(self.i18n.text(group.label())).text_size(px(14.)))
                                .child(
                                    icon(if expanded { UP } else { DOWN })
                                        .size(px(16.))
                                        .text_color(rgb(0x34404c)),
                                )
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    app.vanilla.expanded[group_index] =
                                        !app.vanilla.expanded[group_index];
                                    cx.notify();
                                }));
                            let card = card()
                                .id(("version-card", group_index))
                                .p(px(14.))
                                .gap_0()
                                .child(header);
                            Some(if expanded {
                                card.child(
                                    column().pt(px(10.)).gap_0().children(
                                        indices
                                            .into_iter()
                                            .map(|index| self.release_row(index, group, cx)),
                                    ),
                                )
                            } else {
                                card
                            })
                        }),
                );
        body.child(list)
    }

    fn release_row(&self, index: usize, group: ReleaseGroup, cx: &Cx) -> Stateful<Div> {
        let release = &self.vanilla.versions[index];
        let kind = match release.kind.as_str() {
            "release" => self.i18n.text(M::Release),
            "snapshot" => self.i18n.text(M::Snapshot),
            "old_beta" => self.i18n.text(M::OldBeta),
            "old_alpha" => self.i18n.text(M::OldAlpha),
            other => other.to_owned(),
        };
        let installed = self.catalog.items().iter().any(|v| v.name == release.id);
        let enabled = !installed
            && !self.session.busy()
            && !self.vanilla.installing()
            && !self.community.downloading();
        let date = release_date(&release.release_time);
        let description = if date.is_empty() {
            kind
        } else if group == ReleaseGroup::Latest {
            self.i18n.with(
                M::LatestReleaseDescription,
                &[("kind", &kind), ("date", &date)],
            )
        } else {
            date
        };
        row()
            .id(("release-row", index))
            .group("release-row")
            .h(px(42.))
            .flex_none()
            .px_3()
            .gap_2()
            .rounded_md()
            .hover(|s| s.bg(rgb(0xf4f8fc)))
            .child(
                img(Arc::clone(&GRASS))
                    .w(px(28.))
                    .h(px(32.))
                    .flex_none()
                    .object_fit(ObjectFit::Contain),
            )
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(14.))
                            .line_height(px(18.))
                            .child(release.id.clone())
                            .truncate(),
                    )
                    .child(small(description).text_color(rgb(0x868e99)).truncate()),
            )
            .when(installed, |s| {
                s.child(small(self.i18n.text(M::Installed)).flex_none())
            })
            .when(enabled, |s| {
                s.child(
                    row()
                        .flex_none()
                        .invisible()
                        .group_hover("release-row", |s| s.visible())
                        .child(small(self.i18n.text(M::Install)).text_color(rgb(BLUE)))
                        .child(icon("M9 5 16 12 9 19").text_color(rgb(BLUE))),
                )
                .cursor_pointer()
                .on_click(cx.listener(move |app, _, _, cx| app.vanilla.select_version(index, cx)))
            })
    }

    pub(super) fn vanilla_page(&self, cx: &Cx) -> Stateful<Div> {
        if self.vanilla.selected.is_some() {
            self.vanilla_download_page(cx)
        } else {
            self.vanilla_version_catalog_page(cx)
        }
    }
}

#[cfg(test)]
mod tests;
