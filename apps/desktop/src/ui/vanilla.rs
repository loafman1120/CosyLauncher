use super::{Cx, Launcher};
use crate::{discovery, widgets::*};
use gpui::{prelude::*, *};
use launcher_core::{
    CancellationToken, Error,
    download::{DownloadStats, Downloader},
    install::{Installer, Release},
    manifest::Platform,
};
use std::time::Duration;

use crate::i18n::MessageId as M;
enum Notice {
    Plain(M),
    ListError(M),
    Installed(String, M),
    Failed(String, M),
}
impl Notice {
    fn text(&self, i18n: &crate::i18n::I18n) -> String {
        match self {
            Self::Plain(id) => i18n.text(*id),
            Self::ListError(error) => {
                i18n.with(M::VersionsFailed, &[("error", &i18n.text(*error))])
            }
            Self::Installed(id, message) => i18n.with(*message, &[("id", id)]),
            Self::Failed(id, error) => i18n.with(
                M::InstallError,
                &[("id", id), ("error", &i18n.text(*error))],
            ),
        }
    }
}

pub(super) struct Vanilla {
    pub(super) versions: Vec<Release>,
    network: Option<Downloader>,
    loading: bool,
    active: Option<Installation>,
    message: Option<Notice>,
    expanded: [bool; 5],
}

impl Default for Vanilla {
    fn default() -> Self {
        Self {
            versions: Vec::new(),
            network: None,
            loading: false,
            active: None,
            message: None,
            expanded: [true, false, false, false, false],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReleaseGroup {
    Latest,
    Release,
    Snapshot,
    Old,
    AprilFools,
}

impl ReleaseGroup {
    const ALL: [Self; 5] = [
        Self::Latest,
        Self::Release,
        Self::Snapshot,
        Self::Old,
        Self::AprilFools,
    ];
    fn label(self) -> M {
        match self {
            Self::Latest => M::LatestVersion,
            Self::Release => M::ReleaseGroup,
            Self::Snapshot => M::SnapshotGroup,
            Self::Old => M::OldGroup,
            Self::AprilFools => M::AprilFoolsGroup,
        }
    }
}

fn is_april_fools(id: &str) -> bool {
    id == "1.RV-Pre1" || id == "15w14a" || id.contains("potato") || id.contains("craftmine")
}

fn release_group(release: &Release, is_latest: bool) -> ReleaseGroup {
    if is_latest {
        return ReleaseGroup::Latest;
    }
    match release.kind.as_str() {
        "release" => ReleaseGroup::Release,
        "snapshot" if is_april_fools(&release.id) => ReleaseGroup::AprilFools,
        "snapshot" => ReleaseGroup::Snapshot,
        "old_beta" | "old_alpha" => ReleaseGroup::Old,
        _ => ReleaseGroup::Old,
    }
}

struct Installation {
    id: String,
    token: CancellationToken,
    stats: DownloadStats,
}

impl Drop for Installation {
    fn drop(&mut self) {
        self.token.cancel();
    }
}

impl Vanilla {
    pub(super) fn installing(&self) -> bool {
        self.active.is_some()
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

    pub(super) fn vanilla_page(&self, cx: &Cx) -> Div {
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
        let body = column().flex_1().min_w_0().p_6().gap_4().child(top);
        if page.versions.is_empty() {
            return body;
        }
        let groups = ReleaseGroup::ALL.map(|group| {
            page.versions
                .iter()
                .enumerate()
                .filter_map(|(index, release)| {
                    (release_group(release, index == 0) == group).then_some(index)
                })
                .collect::<Vec<_>>()
        });
        let list = column()
            .gap_3()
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
                            .h(px(48.))
                            .px_4()
                            .rounded_md()
                            .bg(rgb(WHITE))
                            .shadow_sm()
                            .cursor_pointer()
                            .justify_between()
                            .child(heading(self.i18n.text(group.label())).text_size(px(16.)))
                            .child(icon(if expanded { UP } else { DOWN }).text_color(rgb(0x344250)))
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.vanilla.expanded[group_index] =
                                    !app.vanilla.expanded[group_index];
                                cx.notify();
                            }));
                        let card = column().flex_none().child(header);
                        Some(if expanded {
                            card.child(
                                column()
                                    .mt_1()
                                    .p_2()
                                    .gap_1()
                                    .bg(rgb(WHITE))
                                    .rounded_lg()
                                    .shadow_md()
                                    .children(
                                        indices
                                            .into_iter()
                                            .map(|index| self.release_row(index, cx)),
                                    ),
                            )
                        } else {
                            card
                        })
                    }),
            );
        body.child(list)
    }

    fn release_row(&self, index: usize, cx: &Cx) -> Div {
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
        let date = release.release_time.split('T').next().unwrap_or_default();
        row()
            .h(px(64.))
            .px_3()
            .gap_3()
            .rounded_md()
            .hover(|s| s.bg(rgb(0xf4f8fc)))
            .child(
                center()
                    .size(px(38.))
                    .flex_none()
                    .rounded_md()
                    .bg(rgb(0xeaf4ff))
                    .child(icon(CUBE).size(px(21.)).text_color(rgb(BLUE))),
            )
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(heading(release.id.clone()).text_size(px(15.)).truncate())
                    .child(
                        row()
                            .gap_2()
                            .child(
                                small(kind)
                                    .px_2()
                                    .rounded_full()
                                    .bg(rgb(PALE))
                                    .text_color(rgb(BLUE)),
                            )
                            .child(small(date)),
                    ),
            )
            .child(
                button(if installed {
                    self.i18n.text(M::Installed)
                } else {
                    self.i18n.text(M::Install)
                })
                .id(("install", index))
                .w(px(82.))
                .h(px(32.))
                .rounded_full()
                .when(enabled, |s| {
                    s.bg(rgb(BLUE))
                        .border_color(rgb(BLUE))
                        .text_color(rgb(WHITE))
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.85))
                        .on_click(cx.listener(move |app, _, _, cx| app.install_vanilla(index, cx)))
                }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Release, ReleaseGroup, release_group};

    fn release(id: &str, kind: &str) -> Release {
        Release {
            id: id.into(),
            url: String::new(),
            sha1: String::new(),
            kind: kind.into(),
            release_time: String::new(),
        }
    }

    #[test]
    fn release_group_keeps_latest_separate_from_formal_releases() {
        assert_eq!(
            release_group(&release("1.21.4", "release"), true),
            ReleaseGroup::Latest
        );
        assert_eq!(
            release_group(&release("1.20.6", "release"), false),
            ReleaseGroup::Release
        );
    }

    #[test]
    fn release_group_classifies_snapshot_variants() {
        assert_eq!(
            release_group(&release("24w14potato", "snapshot"), false),
            ReleaseGroup::AprilFools
        );
        assert_eq!(
            release_group(&release("24w13a", "snapshot"), false),
            ReleaseGroup::Snapshot
        );
        assert_eq!(
            release_group(&release("b1.7.3", "old_beta"), false),
            ReleaseGroup::Old
        );
    }
}
