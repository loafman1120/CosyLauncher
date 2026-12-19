use super::Launcher;
use crate::i18n::{AppLocale, MessageId};
use crate::widgets::*;
use gpui::{prelude::*, *};

fn sidebar_item(label: &'static str, path: &str, active: bool) -> Div {
    row()
        .h(px(36.))
        .gap_3()
        .px_3()
        .text_color(rgb(if active { BLUE } else { 0x36414c }))
        .when(active, |s| s.bg(rgb(0xeaf4ff)))
        .child(
            div()
                .w(px(3.))
                .h(px(24.))
                .rounded_full()
                .when(active, |s| s.bg(rgb(BLUE))),
        )
        .child(icon(path).text_color(rgb(if active { BLUE } else { 0x36414c })))
        .child(label)
}

fn setting_row(name: &'static str, summary: &'static str, value: &'static str) -> Div {
    row()
        .w_full()
        .py_3()
        .justify_between()
        .border_b_1()
        .border_color(rgb(0xe8edf2))
        .child(column().gap_1().child(heading(name)).child(small(summary)))
        .child(
            div()
                .px_3()
                .py_2()
                .rounded_sm()
                .border_1()
                .border_color(rgb(0xb8cee4))
                .text_color(rgb(MUTED))
                .child(value),
        )
}

fn placeholder_card(title: &'static str, description: &'static str) -> Div {
    card()
        .w_full()
        .child(heading(title))
        .child(small(description))
        .child(
            div()
                .mt_2()
                .p_3()
                .rounded_sm()
                .bg(rgb(0xf4f8fc))
                .text_color(rgb(MUTED))
                .child("此区域为页面占位，相关内容尚未实现。"),
        )
}

impl Launcher {
    pub(super) fn settings(&self, cx: &super::Cx) -> Div {
        row()
            .size_full()
            .child(
                sidebar(138.)
                    .child(sidebar_item("启动", "M6 3 21 12 6 21Z", true))
                    .child(sidebar_item(
                        "个性化",
                        "M3 8 7 4 12 6 17 4 21 8 18 12 18 20 6 20 6 12Z",
                        false,
                    ))
                    .child(sidebar_item("其他", GRID, false)),
            )
            .child(
                content("settings-placeholder")
                    .child(
                        card()
                            .child(heading("启动选项"))
                            .child(small("全局启动行为与游戏窗口偏好"))
                            .child(setting_row(
                                "默认版本隔离",
                                "新建版本默认使用的运行目录策略",
                                "隔离所有版本",
                            ))
                            .child(setting_row("游戏窗口标题", "启动游戏时显示的标题", "默认"))
                            .child(setting_row(
                                "自定义信息",
                                "用于游戏窗口标题的附加文字",
                                "CosyLauncher",
                            ))
                            .child(setting_row(
                                "启动器可见性",
                                "游戏启动后的窗口行为",
                                "保持打开",
                            ))
                            .child(setting_row("进程优先级", "游戏进程的默认优先级", "普通"))
                            .child(setting_row("窗口大小", "游戏窗口的默认尺寸", "默认"))
                            .child(
                                row()
                                    .w_full()
                                    .py_3()
                                    .justify_between()
                                    .border_b_1()
                                    .border_color(rgb(0xe8edf2))
                                    .child(
                                        column()
                                            .gap_1()
                                            .child(heading(self.i18n.text(MessageId::Language))),
                                    )
                                    .child(
                                        div()
                                            .px_3()
                                            .py_2()
                                            .rounded_sm()
                                            .border_1()
                                            .border_color(rgb(0xb8cee4))
                                            .text_color(rgb(MUTED))
                                            .cursor_pointer()
                                            .child(self.i18n.locale().display_name())
                                            .id("language-setting")
                                            .on_click(cx.listener(|app, _, _, cx| {
                                                let next = match app.i18n.locale() {
                                                    AppLocale::ZhHans => AppLocale::En,
                                                    AppLocale::En => AppLocale::ZhHans,
                                                };
                                                app.i18n.set_locale(next);
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                    .child(placeholder_card(
                        "内存分配",
                        "设置游戏启动时使用的内存范围。",
                    ))
                    .child(placeholder_card(
                        "Java",
                        "管理 Java 运行环境和自动选择偏好。",
                    )),
            )
    }

    pub(super) fn more(&self) -> Div {
        let guide = |title: &'static str, description: &'static str| {
            row()
                .w_full()
                .gap_3()
                .py_2()
                .child(
                    center()
                        .size(px(42.))
                        .rounded_sm()
                        .bg(rgb(0xeaf4ff))
                        .child(icon(CUBE).text_color(rgb(BLUE))),
                )
                .child(
                    column()
                        .gap_1()
                        .child(heading(title))
                        .child(small(description)),
                )
        };
        row()
            .size_full()
            .child(
                sidebar(176.)
                    .child(sidebar_item(
                        "帮助",
                        "M12 18V18.1M9.1 9A3 3 0 1 1 14 11.5C12.7 12.3 12 13 12 15",
                        true,
                    ))
                    .child(sidebar_item(
                        "关于与鸣谢",
                        "M12 11V17M12 7V7.1M21 12A9 9 0 1 1 3 12A9 9 0 0 1 21 12Z",
                        false,
                    ))
                    .child(sidebar_item("百宝箱", CUBE, false))
                    .child(sidebar_item("反馈", "M3 4 21 4 13 13 12 21 9 13Z", false))
                    .child(sidebar_item(
                        "新功能投票",
                        "M4 20V12M10 20V5M16 20V9M22 20V3",
                        false,
                    )),
            )
            .child(
                content("more-placeholder")
                    .child(
                        card()
                            .child(heading("帮助中心"))
                            .child(
                                div()
                                    .px_3()
                                    .py_2()
                                    .border_1()
                                    .border_color(rgb(0xe1e8ef))
                                    .rounded_sm()
                                    .text_color(rgb(MUTED))
                                    .child("⌕  搜索帮助（占位）"),
                            )
                            .child(guide("Minecraft 教程", "由社区编写的 Minecraft 教程"))
                            .child(guide(
                                "整合包制作指南",
                                "介绍整合包制作可能有用的 PCL 相关功能",
                            ))
                            .child(guide(
                                "资源安装指南",
                                "介绍如何安装游戏资源，例如 Mod、存档、材质包与光影",
                            ))
                            .child(guide("赞助与内测指南", "介绍赞助福利与内测相关信息")),
                    )
                    .child(placeholder_card("Minecraft", "游戏相关的帮助和资料。"))
                    .child(placeholder_card("百科", "常见名词与问题说明。"))
                    .child(placeholder_card("启动器", "CosyLauncher 的使用说明。")),
            )
    }
}
