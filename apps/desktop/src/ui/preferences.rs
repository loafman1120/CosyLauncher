use super::{Cx, Launcher, input::Input};
use crate::i18n::{AppLocale, MessageId as M};
use crate::widgets::*;
use gpui::{prelude::*, *};
use std::{
    cell::Cell,
    rc::Rc,
    sync::{Arc, LazyLock},
};

#[derive(Default)]
pub(super) struct Preferences {
    fields: Option<[Entity<Input>; 3]>,
    custom: bool,
    optimize: bool,
    fraction: Option<f32>,
    expanded: [bool; 4],
}

fn setting(name: String, control: impl IntoElement, english: bool) -> Div {
    row()
        .h(px(28.))
        .child(
            div()
                .flex_none()
                .w(px(if english { 138. } else { 96. }))
                .child(name),
        )
        .child(div().min_w_0().flex_1().child(control))
}

impl Launcher {
    pub(super) fn init_preferences(&mut self, cx: &mut Cx) {
        let title = cx.new(|cx| Input::version(self.i18n.text(M::Default), cx));
        let info = cx.new(|cx| {
            let mut input = Input::new(cx);
            input.text = self.i18n.text(M::AppTitle);
            input
        });
        let search = cx.new(|cx| {
            let mut input = Input::version(self.i18n.text(M::HelpSearch), cx);
            input.borderless = true;
            input
        });
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        self.preferences.fields = Some([title, info, search]);
        self.preferences.expanded[0] = true;
    }

    pub(super) fn settings(&self, cx: &Cx) -> Div {
        let t = |id| self.i18n.text(id);
        let english = self.i18n.locale() == AppLocale::En;
        let select = |name, value| setting(t(name), select_field(t(value)), english);
        let mut options = column()
            .mx(px(10.))
            .gap(px(9.))
            .child(select(M::Isolation, M::IsolateAll));
        if let Some([title, info, _]) = &self.preferences.fields {
            options = options
                .child(setting(t(M::WindowTitle), title.clone(), english))
                .child(setting(t(M::CustomInfo), info.clone(), english));
        }
        options = options
            .child(select(M::Visibility, M::KeepOpen))
            .child(select(M::Priority, M::Normal))
            .child(select(M::WindowSize, M::Default));
        let language = select_field(t(M::LanguageName))
            .id("language-setting")
            .cursor_pointer()
            .on_click(cx.listener(|app, _, _, cx| {
                let next = match app.i18n.locale() {
                    AppLocale::ZhHans => AppLocale::En,
                    AppLocale::En => AppLocale::ZhHans,
                };
                app.i18n.set_locale(next);
                app.offline.update_hint(app.i18n.text(M::OfflineName), cx);
                if let Some([_, version]) = &app.community.inputs {
                    version.update(cx, |field, cx| {
                        field.hint = app.i18n.text(M::VersionHint);
                        cx.notify();
                    });
                }
                cx.notify();

                if let Some([title, _, search]) = &app.preferences.fields {
                    for (input, id) in [(title, M::Default), (search, M::HelpSearch)] {
                        input.update(cx, |field, cx| {
                            field.hint = app.i18n.text(id);
                            cx.notify();
                        });
                    }
                }
            }));
        let side = sidebar(if english { 155. } else { 121. })
            .child(option(t(M::NavHome), "M5 3 20 12 5 21Z", true))
            .child(option(
                t(M::Personalize),
                "M1 8 7 3Q12 6 17 3L23 8 20 12 18 11V21H6V11L4 12Z",
                false,
            ))
            .child(option(t(M::Other), GRID, false));
        sidebar_page(side).child(
            content("launch-preferences")
                .text_size(px(13.))
                .child(
                    card()
                        .pt(px(10.))
                        .pb(px(25.))
                        .gap(px(10.))
                        .border_1()
                        .border_color(rgb(0x99cbff))
                        .child(heading(t(M::LaunchOptions)).text_color(rgb(BLUE)))
                        .child(options),
                )
                .child(self.memory_card(cx))
                .child(card().child(setting(t(M::Language), language, english))),
        )
    }

    fn memory_card(&self, cx: &Cx) -> Div {
        let p = &self.preferences;
        let radio = |custom: bool, id| {
            let active = p.custom == custom;
            row()
                .id(id)
                .h(px(22.))
                .cursor_pointer()
                .child(
                    center()
                        .size(px(18.))
                        .border_1()
                        .rounded_full()
                        .border_color(rgb(if active { BLUE } else { 0x36414c }))
                        .when(active, |s| {
                            s.child(div().size(px(9.)).rounded_full().bg(rgb(BLUE)))
                        }),
                )
                .child(self.i18n.text(if custom {
                    M::CustomMemory
                } else {
                    M::AutoMemory
                }))
                .on_click(cx.listener(move |app, _, _, cx| {
                    app.preferences.custom = custom;
                    cx.notify();
                }))
        };
        let check = row()
            .id("optimize")
            .cursor_pointer()
            .h(px(22.))
            .child(
                center()
                    .size(px(18.))
                    .border_1()
                    .rounded_sm()
                    .when(p.optimize, |s| {
                        s.bg(rgb(BLUE))
                            .child(icon("M4 12 10 18 20 6").text_color(rgb(WHITE)))
                    }),
            )
            .child(self.i18n.text(M::OptimizeMemory))
            .on_click(cx.listener(|app, _, _, cx| {
                app.preferences.optimize = !app.preferences.optimize;
                cx.notify();
            }));
        card()
            .pt(px(10.))
            .gap(px(8.))
            .child(heading(self.i18n.text(M::Memory)))
            .child(
                column()
                    .mx(px(10.))
                    .gap(px(7.))
                    .child(radio(false, "automatic"))
                    .child(
                        row()
                            .child(div().w(px(122.)).child(radio(true, "custom")))
                            .child(self.memory_slider(cx)),
                    )
                    .child(check)
                    .child(
                        row()
                            .mt_1()
                            .justify_between()
                            .child(small(self.i18n.text(M::UsedMemory)).flex_1())
                            .child(small(self.i18n.text(M::GameMemory)))
                            .child(div().w_1_5()),
                    ),
            )
    }

    fn memory_slider(&self, cx: &Cx) -> Stateful<Div> {
        let fraction = self.preferences.fraction.unwrap_or(0.375);
        let color = if self.preferences.custom {
            BLUE
        } else {
            0xcccccc
        };
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let measured = bounds.clone();
        let adjust = move |app: &mut Launcher, x: Pixels, cx: &mut Cx| {
            let area = bounds.get();
            if area.size.width > px(0.) {
                app.preferences.fraction =
                    Some(((x - area.origin.x) / area.size.width).clamp(0., 1.));
                cx.notify();
            }
        };
        row()
            .id("memory-slider")
            .relative()
            .flex_1()
            .h(px(22.))
            .child(div().w_full().h(px(1.)).bg(rgb(0xd2e4f8)))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .w(relative(fraction))
                    .h(px(2.))
                    .bg(rgb(color)),
            )
            .child(
                div()
                    .absolute()
                    .left(relative(fraction))
                    .ml(px(-5.))
                    .size(px(10.))
                    .rounded_full()
                    .bg(rgb(color)),
            )
            .child(
                canvas(move |area, _, _| measured.set(area), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            )
            .when(self.preferences.custom, |s| {
                let click = adjust.clone();
                s.cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |app, e: &MouseDownEvent, _, cx| {
                            click(app, e.position.x, cx)
                        }),
                    )
                    .on_mouse_move(cx.listener(move |app, e: &MouseMoveEvent, _, cx| {
                        if e.pressed_button == Some(MouseButton::Left) {
                            adjust(app, e.position.x, cx)
                        }
                    }))
            })
    }
    pub(super) fn more(&self, cx: &Cx) -> Div {
        let t = |id| self.i18n.text(id);
        let side = sidebar(if self.i18n.locale() == AppLocale::En {178.} else {149.})
            .children([
                (M::Help, "M23 12A11 11 0 1 1 1 12A11 11 0 1 1 23 12M12 18V18.1M9 9A3 3 0 1 1 14 11.5Q12 13 12 15"),
                (M::Credits, "M12 11V17M12 7V7.1M23 12A11 11 0 1 1 1 12A11 11 0 1 1 23 12Z"),
                (M::Toolbox, CUBE),
                (M::Feedback, "M2 22H22M2 13 13 2 22 11 11 22Z M2 13 12 12 13 2"),
                (M::Vote, "M2 22H22 M2 18V7H6V18Z M10 18V11H14V18Z M18 18V3H22V18Z"),
            ].into_iter().map(|(label,path)| option(t(label),path,label==M::Help)));
        let mut body = content("help-topics");
        if let Some([_, _, search]) = &self.preferences.fields {
            let query = search.read(cx).text.trim().to_lowercase();
            body = body.child(
                card()
                    .flex_row()
                    .items_center()
                    .h(px(40.))
                    .py_0()
                    .px_3()
                    .gap_0()
                    .child(
                        icon("M17 10A7 7 0 1 1 3 10A7 7 0 1 1 17 10M15 15 21 21")
                            .text_color(rgb(0x343f4b)),
                    )
                    .child(div().flex_1().min_w_0().child(search.clone())),
            );
            let mut found = false;
            for (index, (title, summary)) in [
                (M::Guides, None),
                (M::Minecraft, Some(M::MinecraftSummary)),
                (M::Glossary, Some(M::GlossarySummary)),
                (M::Launcher, Some(M::LauncherSummary)),
            ]
            .into_iter()
            .enumerate()
            {
                let title = t(title);
                let matches = |text: &str| text.to_lowercase().contains(&query);
                let mut details = column().mx(px(6.)).mb(px(18.));
                if let Some(summary) = summary {
                    let description = t(summary);
                    if !matches(&title) && !matches(&description) {
                        continue;
                    }
                    details = details.child(small(description));
                } else {
                    let mut any = false;
                    for (name, desc, block) in [
                        (M::Tutorials, M::TutorialsSummary, &COMMAND),
                        (M::PackGuide, M::PackSummary, &GRASS),
                        (M::ResourceGuide, M::ResourceSummary, &GRASS),
                        (M::SponsorGuide, M::SponsorSummary, &COMMAND),
                    ] {
                        let name = t(name);
                        let desc = t(desc);
                        if matches(&title) || matches(&name) || matches(&desc) {
                            any = true;
                            details = details.child(guide(name, desc, block));
                        }
                    }
                    if !any {
                        continue;
                    }
                }
                found = true;
                let open = !query.is_empty() || self.preferences.expanded[index];
                let header = row()
                    .id(("help-group", index))
                    .h(px(40.))
                    .justify_between()
                    .child(heading(title).text_size(px(13.)))
                    .when(query.is_empty(), |s| {
                        s.cursor_pointer()
                            .hover(|s| s.text_color(rgb(BLUE)))
                            .child(
                                icon(if open { "M6 15 12 9 18 15" } else { DOWN })
                                    .text_color(rgb(0x343f4b)),
                            )
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.preferences.expanded[index] = !open;
                                cx.notify();
                            }))
                    });
                body = body.child(
                    card()
                        .py_0()
                        .gap_0()
                        .child(header)
                        .when(open, |s| s.child(details)),
                );
            }
            if !found {
                body = body.child(card().child(small(t(M::NoHelp))));
            }
        }
        sidebar_page(side).child(body)
    }
}

static GRASS: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../../assets/grass.png").to_vec(),
    ))
});
static COMMAND: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../../assets/command.png").to_vec(),
    ))
});

fn guide(title: String, description: String, block: &Arc<Image>) -> Div {
    row()
        .h(px(42.))
        .px(px(6.))
        .rounded_md()
        .hover(|s| s.bg(rgb(0xf1f7fc)))
        .child(img(Arc::clone(block)).flex_none().w(px(28.)).h(px(32.)))
        .child(
            column()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(title))
                .child(small(description).truncate()),
        )
}
