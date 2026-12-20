use super::{Cx, Launcher, Page, link};
use crate::i18n::MessageId as M;
use crate::widgets::*;
use gpui::{prelude::*, *};
use launcher_core::addon::community::Kind;

const CATEGORIES: [(Kind, M, &str); 5] = [
    (Kind::Mod, M::KindMod, MOD),
    (Kind::Pack, M::KindPack, CUBE),
    (Kind::Data, M::KindData, GRID),
    (Kind::Resource, M::KindResource, GRID),
    (Kind::Shader, M::KindShader, GEAR),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Menu {
    Source,
    Category,
    Version,
}

const TYPES: &[(&str, &str, M)] = &[
    ("optimization", "6814", M::CategoryOptimization),
    ("decoration", "424", M::CategoryDecoration),
    ("library", "421", M::CategoryLibrary),
    ("adventure", "422", M::CategoryAdventure),
    ("equipment", "434", M::CategoryEquipment),
    ("food", "436", M::CategoryFood),
    ("magic", "419", M::CategoryMagic),
    ("mobs", "411", M::CategoryMobs),
    ("storage", "420", M::CategoryStorage),
    ("technology", "412", M::CategoryTechnology),
    ("transportation", "414", M::CategoryTransportation),
    ("worldgen", "406", M::CategoryWorldgen),
    ("utility", "", M::CategoryUtility),
    ("game-mechanics", "", M::CategoryGameMechanics),
    ("management", "", M::CategoryManagement),
    ("social", "", M::CategorySocial),
    ("economy", "", M::CategoryEconomy),
    ("minigame", "", M::CategoryMinigame),
    ("cursed", "", M::CategoryCursed),
];

fn types(curse: bool) -> impl Iterator<Item = (&'static str, M)> {
    TYPES
        .iter()
        .map(move |&(mr, cf, label)| (if curse { cf } else { mr }, label))
        .filter(|(key, _)| !key.is_empty())
}

fn downloads(i18n: &crate::i18n::I18n, count: u64) -> String {
    use crate::i18n::AppLocale::{En, ZhHans};
    let (scale, key) = match (i18n.locale(), count) {
        (ZhHans, 100_000_000..) => (100_000_000., M::CompactLarge),
        (ZhHans, 10_000..) => (10_000., M::CompactSmall),
        (En, 1_000_000_000..) => (1_000_000_000., M::CompactBillion),
        (En, 1_000_000..) => (1_000_000., M::CompactLarge),
        (En, 1_000..) => (1_000., M::CompactSmall),
        _ => return count.to_string(),
    };
    i18n.with(key, &[("value", &format!("{:.2}", count as f64 / scale))])
}

fn updated(i18n: &crate::i18n::I18n, value: &str) -> Option<String> {
    use time::{OffsetDateTime, format_description::well_known::Rfc3339};
    let date = OffsetDateTime::parse(value, &Rfc3339).ok()?;
    let elapsed = OffsetDateTime::now_utc() - date;
    Some(match elapsed.whole_hours() {
        ..=0 => i18n.text(M::JustNow),
        h @ 1..24 => i18n.text_count(M::HoursAgo, h as usize),
        _ => i18n.text_count(M::DaysAgo, elapsed.whole_days() as usize),
    })
}

fn placeholder() -> AnyElement {
    center()
        .size(px(50.))
        .flex_none()
        .rounded_md()
        .bg(rgb(PALE))
        .child(icon(MOD).text_color(rgb(BLUE)))
        .into_any_element()
}

fn meta(path: &str, text: String) -> Div {
    row()
        .flex_1()
        .min_w_0()
        .gap_1()
        .child(icon(path).size(px(14.)))
        .child(small(text).min_w_0().truncate())
}

impl Launcher {
    fn resource(&self, index: usize) -> Div {
        let b = &self.community;
        let p = &b.projects[index];
        let artwork = p
            .image
            .as_deref()
            .map(str::trim)
            .filter(|url| url.starts_with("https://"))
            .map_or_else(placeholder, |url| {
                img(url)
                    .size(px(50.))
                    .flex_none()
                    .rounded_md()
                    .object_fit(ObjectFit::Contain)
                    .with_loading(placeholder)
                    .with_fallback(placeholder)
                    .into_any_element()
            });
        let tags = types(b.curse)
            .filter(|(key, _)| b.kind == Kind::Mod && p.categories.iter().any(|c| c == key))
            .take(2)
            .map(|(_, name)| {
                small(self.i18n.text(name))
                    .flex_none()
                    .px_1()
                    .rounded_sm()
                    .bg(rgb(0xeeeeee))
            });
        let mut compatibility = p
            .categories
            .iter()
            .filter_map(|c| match c.as_str() {
                "fabric" => Some(self.i18n.text(M::Fabric)),
                "forge" => Some(self.i18n.text(M::Forge)),
                "neoforge" => Some(self.i18n.text(M::Neoforge)),
                "quilt" => Some(self.i18n.text(M::Quilt)),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" / ");
        if let Some(latest) = p
            .versions
            .iter()
            .filter(|v| {
                v.starts_with(|c: char| c.is_ascii_digit())
                    && v.chars().all(|c| c.is_ascii_digit() || c == '.')
            })
            .max_by(|a, b| {
                let parts = |v: &String| {
                    v.split('.')
                        .filter_map(|n| n.parse::<u32>().ok())
                        .collect::<Vec<_>>()
                };
                parts(a).cmp(&parts(b))
            })
        {
            if !compatibility.is_empty() {
                compatibility.push(' ');
            }
            compatibility.push_str(latest);
        }
        row().gap_2().min_w_0().flex_none()
            .child(artwork)
            .child(column().flex_1().min_w_0()
                .child(div().text_size(px(15.)).line_height(px(20.)).truncate().child(p.title.clone()))
                .child(row().gap_1().children(tags).child(small(p.description.clone()).min_w_0().flex_1().truncate()))
                .child(row().gap_2()
                    .when(!compatibility.is_empty(),|s| s.child(meta(GEAR,compatibility).w(px(175.)).flex_none()))
                    .child(meta("M12 3V15 M7 10L12 15L17 10 M4 15V21H20V15",downloads(&self.i18n,p.downloads)))
                    .when_some(p.modified.as_deref().and_then(|v|updated(&self.i18n,v)),|s,t|s.child(meta("M12 21V3 M5 10L12 3L19 10",t)))
                    .child(meta("M2 12H22 M12 2A10 10 0 1 1 12 22A10 10 0 1 1 12 2 M12 2Q3 12 12 22Q21 12 12 2",self.i18n.text(if b.curse {M::Curseforge} else {M::Modrinth})))))
    }
    fn filter(&self, menu: Menu, cx: &Cx) -> Div {
        let b = &self.community;
        let open = b.menu == Some(menu);
        let (id, label) = match menu {
            Menu::Category => (
                "category",
                self.i18n.text(
                    types(b.curse)
                        .find(|(key, _)| *key == b.category)
                        .map_or(M::All, |(_, label)| label),
                ),
            ),
            Menu::Source => (
                "source",
                self.i18n
                    .text(if b.curse { M::Curseforge } else { M::Modrinth }),
            ),
            Menu::Version => ("version", String::new()),
        };
        let mut field = div().relative().flex_1().min_w_0();
        let toggle = if menu == Menu::Version {
            let Some([_, input]) = &b.inputs else {
                return field;
            };
            field = field.child(input.clone());
            row()
                .absolute()
                .right_0()
                .top_0()
                .h(px(28.))
                .px_2()
                .child(icon(DOWN).text_color(rgb(0x78aff0)))
        } else {
            select_field(label)
        };
        field = field.child(toggle.id(id).cursor_pointer().on_click(cx.listener(
            move |app, _, _, cx| {
                app.community.menu = (!open).then_some(menu);
                cx.notify();
            },
        )));
        if !open {
            return field;
        }
        let mut popup = column()
            .id(("options", menu as usize))
            .bg(rgb(WHITE))
            .rounded_md()
            .shadow_md()
            .max_h(px(210.))
            .overflow_y_scroll()
            .occlude()
            .py_1()
            .on_mouse_down_out(cx.listener(|app, _, _, cx| {
                app.community.menu = None;
                cx.notify();
            }));
        let item = |i: usize| {
            row()
                .id(("choice", i))
                .flex_none()
                .px_2()
                .h(px(28.))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(PALE)).text_color(rgb(BLUE)))
        };
        match menu {
            Menu::Source => {
                popup = popup.children([M::Modrinth, M::Curseforge].into_iter().enumerate().map(
                    |(i, label)| {
                        item(i).child(self.i18n.text(label)).on_click(cx.listener(
                            move |app, _, _, cx| app.browse(app.community.kind, i == 1, cx),
                        ))
                    },
                ));
            }
            Menu::Category => {
                popup = popup.children(
                    std::iter::once(("", M::All))
                        .chain(types(b.curse))
                        .enumerate()
                        .map(|(i, (key, label))| {
                            item(i).child(self.i18n.text(label)).on_click(cx.listener(
                                move |app, _, _, cx| {
                                    app.community.category = key;
                                    app.community.menu = None;
                                    app.request_resources(None, 0, cx);
                                },
                            ))
                        }),
                );
            }
            Menu::Version => {
                let mut seen = std::collections::HashSet::new();
                let versions = self
                    .catalog
                    .items()
                    .iter()
                    .map(|v| v.game_version.as_str())
                    .chain(
                        self.vanilla
                            .versions
                            .iter()
                            .filter(|v| v.kind == "release")
                            .map(|v| v.id.as_str()),
                    )
                    .chain(
                        b.projects
                            .iter()
                            .flat_map(|p| p.versions.iter().rev().map(String::as_str)),
                    )
                    .filter(|v| !v.is_empty() && seen.insert(*v));
                popup = popup.children(std::iter::once("").chain(versions).enumerate().map(
                    |(i, v)| {
                        let value = v.to_owned();
                        item(i)
                            .child(if v.is_empty() {
                                self.i18n.text(M::All)
                            } else {
                                value.clone()
                            })
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.community.menu = None;
                                if let Some([_, version]) = &app.community.inputs {
                                    version.update(cx, |field, cx| {
                                        field.reset(cx);
                                        field.text.clone_from(&value);
                                    });
                                }
                                cx.notify();
                            }))
                    },
                ));
            }
        }
        field.child(deferred(
            div()
                .absolute()
                .top(px(30.))
                .left_0()
                .right_0()
                .child(popup),
        ))
    }
    fn transfer_status(&self, progress: &super::community::Transfer, cx: &Cx) -> Div {
        let b = &self.community;
        card()
            .flex_row()
            .items_center()
            .py_2()
            .child(
                small(progress.text(&self.i18n))
                    .truncate()
                    .flex_1()
                    .text_color(rgb(BLUE)),
            )
            .when_some(b.transfer.clone(), |s, token| {
                s.child(
                    button(self.i18n.text(M::CancelDownload))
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
            return card().child(small(self.i18n.text(M::Loading)));
        }
        let mut footer = center();
        if let Some(status) = b.status {
            footer = footer.child(small(self.i18n.text(status)).text_color(rgb(BLUE)));
        }
        if let Some(offset) = next {
            footer = footer.child(
                button(self.i18n.text(M::LoadMore))
                    .id("more")
                    .bg(rgb(WHITE))
                    .cursor_pointer()
                    .on_click(
                        cx.listener(move |app, _, _, cx| app.request_resources(detail, offset, cx)),
                    ),
            );
        } else if detail.is_some() && b.status.is_some() {
            footer = footer.child(
                button(self.i18n.text(M::Retry))
                    .id("retry-files")
                    .cursor_pointer()
                    .on_click(
                        cx.listener(move |app, _, _, cx| app.request_resources(detail, 0, cx)),
                    ),
            );
        }
        footer
    }

    pub(super) fn downloads(&self, cx: &Cx) -> Div {
        let vanilla = self.page == Page::Vanilla;
        let b = &self.community;
        let side = sidebar(135.)
            .child(link(
                option(self.i18n.text(M::Vanilla), CUBE, vanilla),
                "vanilla",
                Page::Vanilla,
                cx,
            ))
            .child(small(self.i18n.text(M::Community)).mt_4().mx_3())
            .children(CATEGORIES.into_iter().map(|(kind, label, path)| {
                option(self.i18n.text(label), path, !vanilla && b.kind == kind)
                    .id(label.key())
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(PALE)))
                    .on_click(
                        cx.listener(move |app, _, _, cx| app.browse(kind, app.community.curse, cx)),
                    )
            }));
        let main = sidebar_page(side);
        if vanilla {
            return main.child(self.vanilla_page(cx));
        }
        let Some([name, _]) = &b.inputs else {
            return main;
        };
        let title = CATEGORIES
            .iter()
            .find(|(kind, _, _)| *kind == b.kind)
            .map_or(M::Resources, |(_, label, _)| *label);
        let line = |label: String, control: Div| {
            row().flex_1().min_w_0().gap_4().child(label).child(control)
        };
        let form = card()
            .gap(px(10.))
            .pb(px(20.))
            .child(heading(
                self.i18n
                    .with(M::SearchKind, &[("title", &self.i18n.text(title))]),
            ))
            .child(
                row()
                    .mx_2()
                    .gap(px(48.))
                    .child(line(
                        self.i18n.text(M::Name),
                        div().flex_1().min_w_0().child(name.clone()),
                    ))
                    .child(
                        line(self.i18n.text(M::Source), self.filter(Menu::Source, cx))
                            .flex_none()
                            .w(px(184.)),
                    ),
            )
            .child(
                row()
                    .mx_2()
                    .gap(px(48.))
                    .child(line(
                        self.i18n.text(M::Version),
                        self.filter(Menu::Version, cx),
                    ))
                    .when(b.kind == Kind::Mod, |s| {
                        s.child(
                            line(self.i18n.text(M::Type), self.filter(Menu::Category, cx))
                                .flex_none()
                                .w(px(184.)),
                        )
                    })
                    .when(b.kind != Kind::Mod, |s| s.child(div().w(px(184.)))),
            )
            .child(
                row()
                    .mx_2()
                    .mt_1()
                    .gap(px(20.))
                    .child(
                        button(self.i18n.text(M::Search))
                            .id("search")
                            .cursor_pointer()
                            .border_color(rgb(BLUE))
                            .text_color(rgb(BLUE))
                            .hover(|s| s.bg(rgb(PALE)))
                            .on_click(
                                cx.listener(|app, _, _, cx| app.request_resources(None, 0, cx)),
                            ),
                    )
                    .child(
                        button(self.i18n.text(M::Reset))
                            .id("reset")
                            .cursor_pointer()
                            .border_color(rgb(0x344250))
                            .text_color(rgb(0x344250))
                            .hover(|s| s.bg(rgb(PALE)))
                            .on_click(cx.listener(|app, _, _, cx| {
                                if let Some(inputs) = &app.community.inputs {
                                    for input in inputs {
                                        input.update(cx, |field, cx| field.reset(cx));
                                    }
                                }
                                app.community.category = "";
                                app.browse(app.community.kind, false, cx);
                            })),
                    ),
            );
        main.child(
            content("results")
                .child(form)
                .when_some(b.progress.as_ref(), |s, progress| {
                    s.child(self.transfer_status(progress, cx))
                })
                .when(!b.projects.is_empty(), |s| {
                    s.child(card().gap_0().children((0..b.projects.len()).map(|i| {
                        self.resource(i)
                            .id(("project", i))
                            .px_1()
                            .py(px(5.))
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
            Kind::Pack | Kind::Data => self.i18n.text(M::SaveDownloads),
            _ => self.catalog.current().map_or_else(
                || self.i18n.text(M::SelectLocal),
                |v| {
                    self.i18n.with(
                        M::TargetFolder,
                        &[("name", &v.name), ("folder", b.kind.folder())],
                    )
                },
            ),
        };
        let can_save =
            matches!(b.kind, Kind::Pack | Kind::Data) || self.catalog.current().is_some();
        let summary = card().child(self.resource(i)).child(
            row()
                .child(
                    button(self.i18n.text(M::Website))
                        .id("source")
                        .cursor_pointer()
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                )
                .child(
                    button(self.i18n.text(M::CopyName))
                        .id("copy")
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(title.clone()))
                        }),
                )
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
                                button(app.i18n.text(if allowed {
                                    M::Download
                                } else {
                                    M::Restricted
                                }))
                                .id(("file", index))
                                .w(px(104.))
                                .when(
                                    allowed && can_save && !active,
                                    |s| {
                                        s.bg(rgb(BLUE))
                                            .text_color(rgb(WHITE))
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |app, _, _, cx| {
                                                app.download_file(index, cx)
                                            }))
                                    },
                                ),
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
            .when_some(b.progress.as_ref(), |s, progress| {
                s.child(self.transfer_status(progress, cx))
            })
            .when(!b.files.is_empty(), |s| s.child(files))
            .child(self.results_footer(Some(i), cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{M, downloads, updated};
    use crate::i18n::{AppLocale, I18n};

    #[test]
    fn compact_counts_follow_locale_thresholds() {
        let en = I18n::from_locale(AppLocale::En).unwrap();
        let zh = I18n::from_locale(AppLocale::ZhHans).unwrap();
        assert_eq!(downloads(&en, 999), "999");
        assert_eq!(downloads(&en, 1000), "1.00K");
        assert_eq!(downloads(&en, 180_000_000), "180.00M");
        assert_eq!(downloads(&en, 1_000_000_000), "1.00B");
        assert_eq!(downloads(&zh, 9999), "9999");
        assert!(downloads(&zh, 10_000).starts_with("1.00 "));
        assert!(downloads(&zh, 180_000_000).starts_with("1.80 "));
    }

    #[test]
    fn relative_time_handles_invalid_dates_and_plural_forms() {
        let en = I18n::from_locale(AppLocale::En).unwrap();
        assert_eq!(updated(&en, "invalid"), None);
        assert_eq!(en.text_count(M::HoursAgo, 1), "1 hour ago");
        assert_eq!(en.text_count(M::DaysAgo, 2), "2 days ago");
    }
}
