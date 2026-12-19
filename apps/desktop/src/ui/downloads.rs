use super::{Cx, Launcher, Page, link};
use crate::widgets::*;
use gpui::{prelude::*, *};
use launcher_core::addon::community::Kind;

const CATEGORIES: [(Kind, &str, &str); 5] = [
    (Kind::Mod, "Mod", MOD),
    (Kind::Pack, "整合包", CUBE),
    (Kind::Data, "数据包", GRID),
    (Kind::Resource, "资源包", GRID),
    (Kind::Shader, "光影包", GEAR),
];

impl Launcher {
    fn resource(&self, index: usize) -> Div {
        let p = &self.community.projects[index];
        row()
            .gap_3()
            .child(
                center()
                    .size(px(44.))
                    .rounded_md()
                    .bg(rgb(PALE))
                    .child(icon(MOD).text_color(rgb(BLUE))),
            )
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(heading(p.title.clone()).truncate())
                    .child(small(p.description.clone()).truncate())
                    .child(small(format!(
                        "{} · ↓ {}",
                        if self.community.curse {
                            "CurseForge"
                        } else {
                            "Modrinth"
                        },
                        p.downloads
                    ))),
            )
    }
    fn transfer_status(&self, cx: &Cx) -> Div {
        let b = &self.community;
        card()
            .flex_row()
            .items_center()
            .py_2()
            .child(
                small(b.progress.clone())
                    .truncate()
                    .flex_1()
                    .text_color(rgb(BLUE)),
            )
            .when_some(b.transfer.clone(), |s, token| {
                s.child(
                    button("取消下载")
                        .w(px(100.))
                        .id("stop-file")
                        .cursor_pointer()
                        .on_click(cx.listener(move |_, _, _, _| token.cancel())),
                )
            })
    }

    fn results_footer(&self, detail: Option<usize>, cx: &Cx) -> Div {
        let b = &self.community;
        let next = if detail.is_some() {
            b.more_files
        } else {
            b.more
        };
        if b.loading {
            return card().child(small("正在加载…"));
        }
        let mut footer = center();
        if !b.status.is_empty() {
            footer = footer.child(small(b.status.clone()).text_color(rgb(BLUE)));
        }
        if let Some(offset) = next {
            footer = footer.child(
                button("加载更多")
                    .id("more")
                    .bg(rgb(WHITE))
                    .cursor_pointer()
                    .on_click(
                        cx.listener(move |app, _, _, cx| app.request_resources(detail, offset, cx)),
                    ),
            );
        } else if detail.is_some() && !b.status.is_empty() {
            footer =
                footer.child(button("重试").id("retry-files").cursor_pointer().on_click(
                    cx.listener(move |app, _, _, cx| app.request_resources(detail, 0, cx)),
                ));
        }
        footer
    }

    pub(super) fn downloads(&self, cx: &Cx) -> Div {
        let vanilla = self.page == Page::Vanilla;
        let b = &self.community;
        let side = sidebar(135.)
            .child(link(
                option("原版游戏", CUBE, vanilla),
                "vanilla",
                Page::Vanilla,
                cx,
            ))
            .child(small("社区资源").mt_4().mx_3())
            .children(CATEGORIES.into_iter().map(|(kind, label, path)| {
                option(label, path, !vanilla && b.kind == kind)
                    .id(label)
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(PALE)))
                    .on_click(
                        cx.listener(move |app, _, _, cx| app.browse(kind, app.community.curse, cx)),
                    )
            }));
        let main = div().size_full().flex().child(side);
        if vanilla {
            return main.child(self.vanilla_page(cx));
        }
        let Some([name, version]) = &b.inputs else {
            return main;
        };
        let form =
            card()
                .child(
                    row()
                        .child(heading("搜索资源"))
                        .child(div().flex_1())
                        .children([(false, "Modrinth"), (true, "CurseForge")].into_iter().map(
                            |(curse, label)| {
                                pill(b.curse == curse)
                                    .child(label)
                                    .id(label)
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |app, _, _, cx| {
                                        app.browse(app.community.kind, curse, cx)
                                    }))
                            },
                        )),
                )
                .child(
                    row()
                        .child("名称")
                        .child(div().flex_1().min_w_0().child(name.clone()))
                        .child("游戏版本")
                        .child(div().w(px(132.)).child(version.clone())),
                )
                .child(
                    center()
                        .child(
                            button("搜索")
                                .id("search")
                                .cursor_pointer()
                                .bg(rgb(BLUE))
                                .text_color(rgb(WHITE))
                                .on_click(
                                    cx.listener(|app, _, _, cx| app.request_resources(None, 0, cx)),
                                ),
                        )
                        .child(button("重置条件").id("reset").cursor_pointer().on_click(
                            cx.listener(|app, _, _, cx| {
                                if let Some(inputs) = &app.community.inputs {
                                    for input in inputs {
                                        input.update(cx, |field, cx| field.reset(cx));
                                    }
                                }
                                app.request_resources(None, 0, cx);
                            }),
                        )),
                );
        main.child(
            content("results")
                .child(form)
                .when(!b.progress.is_empty(), |s| {
                    s.child(self.transfer_status(cx))
                })
                .when(!b.projects.is_empty(), |s| {
                    s.child(card().gap_0().children((0..b.projects.len()).map(|i| {
                        self.resource(i)
                            .id(("project", i))
                            .p_2()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(PALE)))
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.request_resources(Some(i), 0, cx)
                            }))
                    })))
                })
                .child(self.results_footer(None, cx)),
        )
    }

    pub(super) fn detail(&self, i: usize, cx: &Cx) -> Stateful<Div> {
        let b = &self.community;
        let project = &b.projects[i];
        let url = project.website.clone();
        let title = project.title.clone();
        let target = match b.kind {
            Kind::Pack | Kind::Data => "保存到游戏目录 downloads".to_string(),
            _ => self.catalog.current().map_or_else(
                || "请先选择本地版本".into(),
                |v| format!("{} · {}", v.name, b.kind.folder()),
            ),
        };
        let can_save =
            matches!(b.kind, Kind::Pack | Kind::Data) || self.catalog.current().is_some();
        let summary =
            card().child(self.resource(i)).child(
                row()
                    .child(
                        button("来源站")
                            .id("source")
                            .cursor_pointer()
                            .on_click(move |_, _, cx| cx.open_url(&url)),
                    )
                    .child(button("复制名称").id("copy").cursor_pointer().on_click(
                        move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(title.clone()))
                        },
                    ))
                    .child(small(target).truncate().flex_1()),
            );
        let active = b.downloading() || self.vanilla.installing() || self.session.busy();
        let files = uniform_list(
            "community-files",
            b.files.len(),
            cx.processor(move |app, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|index| {
                        let f = &app.community.files[index];
                        let allowed = app.community.projects[i].allowed && f.transfer.is_some();
                        row()
                            .h(px(60.))
                            .px_4()
                            .child(
                                column()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().truncate().child(f.name.clone()))
                                    .child(small(f.info.clone()).truncate()),
                            )
                            .child(
                                button(if allowed { "下载" } else { "不可分发" })
                                    .id(("file", index))
                                    .w(px(104.))
                                    .when(allowed && can_save && !active, |s| {
                                        s.bg(rgb(BLUE))
                                            .text_color(rgb(WHITE))
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |app, _, _, cx| {
                                                app.download_file(index, cx)
                                            }))
                                    }),
                            )
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .w_full()
        .min_h_0()
        .flex_1()
        .bg(rgb(WHITE))
        .rounded_md();
        column()
            .id("detail")
            .flex_1()
            .min_w_0()
            .p_6()
            .gap_3()
            .child(summary)
            .when(!b.progress.is_empty(), |s| {
                s.child(self.transfer_status(cx))
            })
            .when(!b.files.is_empty(), |s| s.child(files))
            .child(self.results_footer(Some(i), cx))
    }
}
