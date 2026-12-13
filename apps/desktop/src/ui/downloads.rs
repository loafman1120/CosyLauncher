use super::{Cx, Launcher, Page, link};
use crate::widgets::*;
use gpui::{prelude::*, *};
impl Launcher {
    fn resource(&self, i: usize) -> Div {
        let item = &self.demo.mods[i];
        row()
            .gap_3()
            .child(
                center()
                    .size(px(46.))
                    .rounded_md()
                    .bg(rgb(item.color))
                    .text_color(rgb(WHITE))
                    .child(icon(MOD).size(px(26.)).text_color(rgb(WHITE))),
            )
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(heading(item.name.clone()))
                    .child(small(format!("{}    {}", item.category, item.description)).truncate())
                    .child(small(format!(
                        "{}    {}      ↓ {}      {}",
                        self.demo.loader,
                        item.versions.join(" / "),
                        item.downloads,
                        item.source
                    ))),
            )
    }

    pub(super) fn downloads(&self, cx: &Cx) -> Div {
        let vanilla = self.page == Page::Vanilla;
        let side = sidebar(135.)
            .child(link(
                option("原版游戏", CUBE, vanilla),
                "vanilla",
                Page::Vanilla,
                cx,
            ))
            .child(small("社区资源").mt_4().mx_3())
            .child(link(option("Mod", MOD, !vanilla), "mods", Page::Mods, cx))
            .child(option("整合包", CUBE, false))
            .child(option("数据包", GRID, false))
            .child(option(
                "资源包",
                "M2 4H22V20H2Z M2 17 9 10 13 14 17 10 22 15",
                false,
            ))
            .child(option("光影包", GEAR, false));
        let main = div().size_full().flex().child(side);
        if vanilla {
            return main.child(
                center().flex_1().child(
                    card()
                        .flex_row()
                        .items_center()
                        .text_color(rgb(0xc74a50))
                        .child(icon("M12 2 22 21H2Z M12 9V14 M12 16V18").text_color(rgb(0xc74a50)))
                        .child("原版游戏下载暂不可用"),
                ),
            );
        }
        let search = card()
            .child(heading("搜索 Mod"))
            .child(
                row()
                    .gap_8()
                    .child(field("名称", ""))
                    .child(row().w(px(190.)).child(field("来源", "全部"))),
            )
            .child(
                row()
                    .gap_8()
                    .child(field("版本", "全部"))
                    .child(row().w(px(190.)).child(field("类型", "全部"))),
            )
            .child(actions(&["搜索", "重置条件"]));
        main.child(
            content("results")
                .child(search)
                .child(card().gap_0().children((0..self.demo.mods.len()).map(|i| {
                    link(
                        self.resource(i).p_2().rounded_md(),
                        ("mod", i),
                        Page::Detail(i),
                        cx,
                    )
                }))),
        )
    }

    pub(super) fn detail(&self, i: usize, cx: &Cx) -> Stateful<Div> {
        let item = &self.demo.mods[i];
        let name = item.name.clone();
        let summary = card().child(self.resource(i)).child(
            actions(&["来源站", "MC 百科"]).child(
                button("复制名称")
                    .id("copy")
                    .cursor_pointer()
                    .text_color(rgb(BLUE))
                    .hover(|s| s.bg(rgb(PALE)))
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(name.clone()))
                    }),
            ),
        );
        let tabs = card().flex_row().flex_wrap().py_2().children(
            std::iter::once("全部")
                .chain(item.versions.iter().map(String::as_str))
                .enumerate()
                .map(|(n, label)| {
                    let filter = n.checked_sub(1);
                    pill(self.filter == filter)
                        .child(label.to_owned())
                        .id(("filter", n))
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.8))
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.filter = filter;
                            cx.notify();
                        }))
                }),
        );
        content("detail").child(summary).child(tabs).children(
            item.versions
                .iter()
                .enumerate()
                .filter(|(n, _)| self.filter.is_none_or(|index| index == *n))
                .map(|(_, version)| {
                    card()
                        .flex_row()
                        .py_3()
                        .justify_between()
                        .text_color(rgb(MUTED))
                        .child(version.clone())
                        .child(icon(DOWN))
                }),
        )
    }
}
