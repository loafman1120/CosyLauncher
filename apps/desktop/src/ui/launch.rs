use super::{Cx, Launcher, Page, link};
use crate::catalog::CatalogNotice;
use crate::i18n::MessageId as M;
use crate::i18n::MessageId;
use crate::widgets::*;
use gpui::{prelude::*, *};
use launcher_core::InstanceSummary;
impl Launcher {
    fn catalog_notice(&self, notice: CatalogNotice) -> String {
        match notice {
            CatalogNotice::MissingDirectory => self.i18n.text(MessageId::CatalogMissingDirectory),
            CatalogNotice::Loading => self.i18n.text(MessageId::CatalogLoading),
            CatalogNotice::Failed => self.i18n.text(MessageId::CatalogFailed),
            CatalogNotice::Issues(count) => self.i18n.text_count(MessageId::CatalogIssues, count),
            CatalogNotice::Empty => self.i18n.text(MessageId::CatalogEmpty),
        }
    }
    pub(super) fn home(&self, cx: &Cx) -> Div {
        let current = self.catalog.current();
        let subtitle = match current {
            Some(item) => self.i18n.with(
                M::CurrentVersion,
                &[("name", &item.name), ("version", &item.game_version)],
            ),
            None => self
                .catalog
                .notice()
                .map(|notice| self.catalog_notice(notice))
                .unwrap_or_default(),
        };
        let settings = button(self.i18n.text(M::VersionSettings)).flex_1();
        let settings = if current.is_some() {
            link(
                settings
                    .border_color(rgb(0x354251))
                    .text_color(rgb(0x354251)),
                "overview",
                Page::Overview,
                cx,
            )
            .into_any_element()
        } else {
            settings.into_any_element()
        };
        let (title, subtitle) = self.session.label(&self.i18n, subtitle);
        let launch = column()
            .id("launch-game")
            .h(px(54.))
            .items_center()
            .justify_center()
            .border_1()
            .border_color(rgb(0xadc6df))
            .rounded_sm()
            .text_color(rgb(MUTED))
            .when(
                self.login.ready()
                    && current.is_some()
                    && !self.session.busy()
                    && !self.vanilla.installing()
                    && !self.community.downloading(),
                |s| {
                    s.cursor_pointer()
                        .border_color(rgb(BLUE))
                        .text_color(rgb(BLUE))
                        .hover(|s| s.bg(rgb(PALE)))
                        .on_click(cx.listener(|app, _, _, cx| app.launch_game(cx)))
                },
            )
            .child(title)
            .child(small(subtitle).max_w_full().truncate());
        sidebar(300.)
            .p_5()
            .child(self.account_panel(cx))
            .child(launch)
            .child(
                row()
                    .mt_2()
                    .child(link(
                        button(self.i18n.text(M::VersionSelection))
                            .flex_1()
                            .border_color(rgb(0x354251))
                            .text_color(rgb(0x354251)),
                        "versions",
                        Page::Versions,
                        cx,
                    ))
                    .child(settings),
            )
    }

    fn instance(&self, item: &InstanceSummary) -> Div {
        let description = if item.loader_version.is_empty() {
            self.i18n
                .with(M::Instance, &[("version", &item.game_version)])
        } else {
            self.i18n.with(
                M::InstanceLoader,
                &[
                    ("version", &item.game_version),
                    ("loader", &item.loader_version),
                ],
            )
        };
        row()
            .h(px(52.))
            .gap_3()
            .child(
                center()
                    .size(px(38.))
                    .rounded(px(8.))
                    .bg(rgb(PALE))
                    .child(icon(PAPER).size(px(25.)).text_color(rgb(BLUE))),
            )
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(px(15.)).truncate().child(item.name.clone()))
                    .child(small(description).truncate()),
            )
    }

    pub(super) fn versions(&self, cx: &Cx) -> Div {
        let side = sidebar(296.)
            .child(small(self.i18n.text(M::Folders)).mx_4().mb_2())
            .child(
                column()
                    .border_l_4()
                    .border_color(rgb(BLUE))
                    .mx_4()
                    .pl_3()
                    .text_color(rgb(BLUE))
                    .child(self.i18n.text(M::GameFolder))
                    .when_some(self.catalog.directory(), |s, path| {
                        s.child(small(path.display().to_string()).truncate())
                    }),
            )
            .child(small(self.i18n.text(M::AddImport)).mx_4().mt_5().mb_1())
            .child(option(
                self.i18n.text(M::NewFolder),
                "M2 6V20H22V6H11L9 3H2Z M2 10H22",
                false,
            ))
            .child(option(
                self.i18n.text(M::AddFolder),
                "M12 4V20M4 12H20",
                false,
            ))
            .child(option(self.i18n.text(M::ImportPack), CUBE, false));
        let loader = self
            .catalog
            .items()
            .first()
            .and_then(|item| item.loader_version.split_whitespace().next())
            .map(|name| {
                let mut chars = name.chars();
                chars
                    .next()
                    .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
                    .unwrap_or_else(|| name.to_owned())
            })
            .unwrap_or_else(|| self.i18n.text(M::LocalVersions));
        let group_title = self.i18n.with(
            M::LoaderVersions,
            &[
                ("loader", &loader),
                ("count", &self.catalog.items().len().to_string()),
            ],
        );
        let group = row()
            .id("group")
            .cursor_pointer()
            .justify_between()
            .hover(|s| s.text_color(rgb(BLUE)))
            .child(heading(group_title).text_size(px(16.)))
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
                self.instance(item)
                    .id(("instance", i))
                    .px_2()
                    .py_3()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(0xdaf0ff)))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.select(i);
                        cx.notify();
                    }))
            }))
        });
        let notice = self
            .catalog
            .notice()
            .filter(|notice| !matches!(notice, CatalogNotice::Issues(_)));
        sidebar_page(side).child(
            content("versions-list")
                .when_some(notice, |s, notice| {
                    s.child(card().child(small(self.catalog_notice(notice))))
                })
                .when(!self.catalog.items().is_empty(), |s| s.child(list)),
        )
    }

    pub(super) fn overview(&self) -> Div {
        let side = sidebar(138.)
            .child(option(self.i18n.text(M::Overview), CUBE, true))
            .child(option(self.i18n.text(M::NavSettings), GEAR, false))
            .child(option(
                self.i18n.text(M::Modify),
                "M3 21 5 15 17 3 21 7 9 19Z M14 6 18 10",
                false,
            ))
            .child(option(self.i18n.text(M::ManageMods), MOD, false))
            .child(option(self.i18n.text(M::Export), CUBE, false));
        let body = content("overview-list")
            .child(
                card()
                    .py_3()
                    .children(self.catalog.current().map(|item| self.instance(item))),
            )
            .child(
                card()
                    .child(heading(self.i18n.text(M::Personalize)).text_size(px(16.)))
                    .child(field(self.i18n.text(M::Icon), self.i18n.text(M::Auto)))
                    .child(field(self.i18n.text(M::Category), self.i18n.text(M::Auto)))
                    .child(actions([
                        self.i18n.text(M::Rename),
                        self.i18n.text(M::EditDescription),
                        self.i18n.text(M::Favorite),
                    ])),
            )
            .child(
                card()
                    .child(heading(self.i18n.text(M::Shortcuts)).text_size(px(16.)))
                    .child(actions([
                        self.i18n.text(M::VersionFolder),
                        self.i18n.text(M::SavesFolder),
                        self.i18n.text(M::ModsFolder),
                        self.i18n.text(M::ScreenshotsFolder),
                    ])),
            )
            .child(
                card()
                    .child(heading(self.i18n.text(M::Advanced)).text_size(px(16.)))
                    .child(
                        actions([self.i18n.text(M::ExportScript), self.i18n.text(M::Repair)])
                            .child(
                                button(self.i18n.text(M::DeleteVersion))
                                    .text_color(rgb(0xc37979))
                                    .border_color(rgb(0xeacaca)),
                            ),
                    ),
            );
        sidebar_page(side).child(body)
    }
}
