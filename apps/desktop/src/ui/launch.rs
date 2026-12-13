use super::{Cx, Launcher, Page, link};
use crate::widgets::*;
use gpui::{prelude::*, *};
use launcher_core::InstanceSummary;
impl Launcher {
    pub(super) fn home(&self, cx: &Cx) -> Div {
        let current = self.catalog.current();
        let subtitle = match current {
            Some(item) => format!("{} · {}", item.name, item.game_version),
            None => self.catalog.notice().unwrap_or_default(),
        };
        let settings = button("版本设置").flex_1();
        let settings = if current.is_some() {
            link(
                settings.border_color(rgb(BLUE)).text_color(rgb(BLUE)),
                "overview",
                Page::Overview,
                cx,
            )
            .into_any_element()
        } else {
            settings.into_any_element()
        };
        let (title, subtitle) = self.session.label(subtitle);
        let launch = column()
            .id("launch-game")
            .h(px(54.))
            .items_center()
            .justify_center()
            .border_1()
            .border_color(rgb(0xadc6df))
            .rounded_sm()
            .text_color(rgb(MUTED))
            .when(current.is_some() && !self.session.busy(), |s| {
                s.cursor_pointer()
                    .border_color(rgb(BLUE))
                    .text_color(rgb(BLUE))
                    .hover(|s| s.bg(rgb(PALE)))
                    .on_click(cx.listener(|app, _, _, cx| app.launch_game(cx)))
            })
            .child(title)
            .child(small(subtitle).max_w_full().truncate());
        sidebar(300.).p_5()
        .child(center().child(pill(false).text_color(rgb(MUTED)).child(icon("M12 2 21 6V12Q21 18 12 22Q3 18 3 12V6Z M8 12 11 15 16 9")).child("正版"))
        .child(pill(true).child(icon("M4 4 20 20M7 14 5 16A3 3 0 1 0 9 20L12 17M12 7 15 4A3 3 0 1 1 20 8L18 10").text_color(rgb(WHITE))).child("离线")))
        .child(column().flex_1().items_center().justify_center().gap_3()
        .child(center().size(px(70.)).rounded_lg().bg(rgb(PALE)).text_color(rgb(BLUE))
        .child(icon("M4 4H20V20H4Z M8 10V12 M16 10V12 M10 16H14").size(px(48.)).text_color(rgb(BLUE))))
        .child(heading(self.demo.account.clone()).text_size(px(17.))))
        .child(launch)
        .child(row().mt_2().child(link(button("版本选择").flex_1().border_color(rgb(BLUE)).text_color(rgb(BLUE)),"versions",Page::Versions,cx))
        .child(settings))
    }

    fn instance(item: &InstanceSummary) -> Div {
        let description = if item.loader_version.is_empty() {
            format!("Minecraft {}", item.game_version)
        } else {
            format!("Minecraft {}，{}", item.game_version, item.loader_version)
        };
        row()
            .gap_3()
            .child(icon(CUBE).size(px(28.)).text_color(rgb(BLUE)))
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(item.name.clone()))
                    .child(small(description).truncate()),
            )
    }

    pub(super) fn versions(&self, cx: &Cx) -> Div {
        let side = sidebar(296.)
            .child(small("文件夹列表").mx_3().mb_2())
            .child(
                column()
                    .border_l_4()
                    .border_color(rgb(BLUE))
                    .pl_3()
                    .text_color(rgb(BLUE))
                    .child("游戏文件夹")
                    .when_some(self.catalog.directory(), |s, path| {
                        s.child(small(path.display().to_string()).truncate())
                    }),
            )
            .child(small("添加或导入").mx_3().mt_4())
            .child(option(
                "新建 .minecraft 文件夹",
                "M2 6V20H22V6H11L9 3H2Z M2 10H22",
                false,
            ))
            .child(option("添加已有文件夹", "M12 4V20M4 12H20", false))
            .child(option("导入整合包", CUBE, false));
        let group = row()
            .id("group")
            .cursor_pointer()
            .justify_between()
            .hover(|s| s.text_color(rgb(BLUE)))
            .child(heading(format!(
                "本地版本 ({})",
                self.catalog.items().len()
            )))
            .child(icon(if self.collapsed {
                DOWN
            } else {
                "M6 15 12 9 18 15"
            }))
            .on_click(cx.listener(|app, _, _, cx| {
                app.collapsed = !app.collapsed;
                cx.notify();
            }));
        let list = card().gap_1().child(group).when(!self.collapsed, |s| {
            s.children(self.catalog.items().iter().enumerate().map(|(i, item)| {
                Self::instance(item)
                    .id(("instance", i))
                    .p_2()
                    .rounded_md()
                    .cursor_pointer()
                    .when(self.catalog.is_selected(i), |s| {
                        s.bg(rgb(PALE)).text_color(rgb(BLUE))
                    })
                    .hover(|s| s.bg(rgb(0xdaf0ff)))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.select(i);
                        cx.notify();
                    }))
            }))
        });
        div().flex().size_full().child(side).child(
            content("versions-list")
                .when_some(self.catalog.notice(), |s, notice| {
                    s.child(card().child(small(notice)))
                })
                .when(!self.catalog.items().is_empty(), |s| s.child(list)),
        )
    }

    pub(super) fn overview(&self) -> Div {
        let side = sidebar(138.)
            .child(option("概览", CUBE, true))
            .child(option("设置", GEAR, false))
            .child(option(
                "修改",
                "M3 21 5 15 17 3 21 7 9 19Z M14 6 18 10",
                false,
            ))
            .child(option("Mod 管理", MOD, false))
            .child(option("导出", CUBE, false));
        let body = content("overview-list")
            .child(
                card()
                    .py_3()
                    .children(self.catalog.current().map(Self::instance)),
            )
            .child(
                card()
                    .child(heading("个性化"))
                    .child(field("图标", "自动"))
                    .child(field("分类", "自动"))
                    .child(actions(&["修改版本名", "修改版本描述", "加入收藏夹"])),
            )
            .child(card().child(heading("快捷方式")).child(actions(&[
                "版本文件夹",
                "存档文件夹",
                "Mod 文件夹",
                "截图文件夹",
            ])))
            .child(
                card().child(heading("高级管理")).child(
                    actions(&["导出启动脚本", "补全文件"]).child(
                        button("删除版本")
                            .text_color(rgb(0xc37979))
                            .border_color(rgb(0xeacaca)),
                    ),
                ),
            );
        div().flex().size_full().child(side).child(body)
    }
}
