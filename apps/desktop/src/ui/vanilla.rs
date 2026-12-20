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

#[derive(Default)]
pub(super) struct Vanilla {
    pub(super) versions: Vec<Release>,
    network: Option<Downloader>,
    loading: bool,
    active: Option<Installation>,
    message: String,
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

fn describe(error: &Error) -> &'static str {
    match error {
        Error::Cancelled => "已取消安装",
        Error::Conflict(_) => "版本目录存在冲突，请检查本地版本",
        Error::Http(e) if e.is_timeout() => "连接超时，请重试",
        Error::Http(_) => "下载失败，请检查网络后重试",
        Error::Integrity(_) => "文件校验失败，请重试",
        Error::Io(_) => "无法读写游戏目录，请检查权限和磁盘空间",
        Error::Incompatible => "该版本与当前系统不兼容",
        Error::Worker(_) => "后台任务异常结束",
        _ => "无法解析版本或资源清单",
    }
}

impl Launcher {
    pub(super) fn load_versions(&mut self, cx: &mut Cx) {
        if self.vanilla.loading || !self.vanilla.versions.is_empty() {
            return;
        }
        let Some(root) = self.catalog.directory().map(ToOwned::to_owned) else {
            self.vanilla.message = "未找到游戏目录".into();
            return;
        };
        self.vanilla.loading = true;
        self.vanilla.message = "正在读取官方版本列表…".into();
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
                        page.message.clear();
                    }
                    Ok(_) => page.message = "官方版本列表为空".into(),
                    Err(e) => page.message = format!("获取版本列表失败 · {}", describe(&e)),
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
                let Some(active) = app.vanilla.active.take() else {
                    return;
                };
                let id = &active.id;
                app.vanilla.message = match result {
                    Ok(Ok(report)) => {
                        let selected = app.catalog.current().map(|v| v.name.clone());
                        app.catalog.finish(Ok(report));
                        if let Some(index) = app
                            .catalog
                            .items()
                            .iter()
                            .position(|v| Some(&v.name) == selected.as_ref())
                        {
                            app.catalog.select(index);
                        }
                        app.collapsed = false;
                        format!("{id} 安装完成，已刷新本地版本")
                    }
                    Ok(_) => format!("{id} 安装完成，但未能刷新本地版本"),
                    Err(e) => format!("{id} · {}", describe(&e)),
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
            .child(heading("Minecraft 原版").text_size(px(18.)));
        if let Some(root) = self.catalog.directory() {
            status = status.child(
                small(format!("官方版本 · {}", root.display()))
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
                "正在取消"
            } else {
                "正在安装"
            };
            status = status.child(
                small(format!(
                    "{label} {} · 已完成 {}/{} 个已发现文件 · 已接收 {:.1} MiB",
                    active.id,
                    stats.completed,
                    stats.planned,
                    stats.received as f64 / 1048576.
                ))
                .text_color(rgb(BLUE)),
            );
            top = top.child(status).child(
                button("取消安装")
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
            if !page.message.is_empty() {
                status =
                    status.child(small(page.message.clone()).text_color(rgb(if page.loading {
                        BLUE
                    } else {
                        MUTED
                    })));
            }
            top = top.child(status);
            if !page.loading && page.versions.is_empty() && self.catalog.directory().is_some() {
                top = top.child(
                    button("重试")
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
        body.child(
            uniform_list(
                "official-versions",
                page.versions.len(),
                cx.processor(|app, range: std::ops::Range<usize>, _, cx| {
                    range.map(|i| app.release_row(i, cx)).collect::<Vec<_>>()
                }),
            )
            .flex_1()
            .min_h_0()
            .w_full()
            .p_2()
            .gap_1()
            .bg(rgb(WHITE))
            .rounded_lg()
            .shadow_md(),
        )
    }

    fn release_row(&self, index: usize, cx: &Cx) -> Div {
        let release = &self.vanilla.versions[index];
        let kind = match release.kind.as_str() {
            "release" => "正式版",
            "snapshot" => "快照版",
            "old_beta" => "早期 Beta",
            "old_alpha" => "早期 Alpha",
            other => other,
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
                button(if installed { "已安装" } else { "安装" })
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
                            .on_click(
                                cx.listener(move |app, _, _, cx| app.install_vanilla(index, cx)),
                            )
                    }),
            )
    }
}
