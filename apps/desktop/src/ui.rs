mod community;
mod downloads;
mod input;
mod launch;
mod login;
mod offline;
mod preferences;
mod session;
mod vanilla;
use crate::i18n::{I18n, MessageId};
use crate::{catalog::Catalog, discovery, widgets::*};
use gpui::{prelude::*, *};
#[derive(Debug, PartialEq, Clone, Copy)]
enum Page {
    Home,
    Settings,
    More,
    Versions,
    Overview,
    Vanilla,
    Mods,
    Detail(usize),
}

impl Page {
    fn parent(self) -> Option<Self> {
        match self {
            Self::Versions | Self::Overview => Some(Self::Home),
            Self::Detail(_) => Some(Self::Mods),
            _ => None,
        }
    }
}

pub(crate) struct Launcher {
    login: login::Login,
    offline: offline::Offline,
    catalog: Catalog,
    vanilla: vanilla::Vanilla,
    session: session::Session,
    page: Page,
    preferences: preferences::Preferences,
    collapsed: bool,
    community: community::Browser,
    pub(crate) i18n: I18n,
}

impl Launcher {
    fn new(i18n: I18n) -> Self {
        Self {
            login: login::Login::default(),
            offline: Default::default(),
            catalog: Catalog::new(discovery::default_directory()),
            vanilla: vanilla::Vanilla::default(),
            session: session::Session::Idle,
            page: Page::Home,
            preferences: Default::default(),
            collapsed: false,
            community: community::Browser::default(),
            i18n,
        }
    }

    fn select(&mut self, index: usize) {
        if self.catalog.select(index) {
            if !self.session.busy() {
                self.session = session::Session::Idle;
            }
            self.page = Page::Home;
        }
    }

    pub fn start(i18n: I18n, cx: &mut Cx) -> Self {
        let mut app = Self::new(i18n);
        app.init_offline(cx);
        app.restore_login(cx);
        app.init_preferences(cx);
        app.community.inputs = Some([
            cx.new(input::Input::new),
            cx.new(|cx| input::Input::version(app.i18n.text(MessageId::VersionHint), cx)),
        ]);
        if let Some(root) = app.catalog.directory().map(ToOwned::to_owned) {
            let worker = tokio::task::spawn_blocking(move || discovery::scan(&root));
            cx.spawn(async move |this, cx| {
                let result = worker
                    .await
                    .map_err(launcher_core::Error::from)
                    .and_then(|r| r);
                let _ = this.update(cx, |app, cx| {
                    if app.catalog.loading() {
                        app.catalog.finish(&app.i18n, result);
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        app
    }
}
type Cx<'a> = Context<'a, Launcher>;

fn link(view: Div, id: impl Into<ElementId>, page: Page, cx: &Cx) -> Stateful<Div> {
    view.id(id)
        .cursor_pointer()
        .hover(|s| s.bg(rgb(PALE)).text_color(rgb(BLUE)))
        .on_click(cx.listener(move |app, _, _, cx| {
            app.page = page;
            if page == Page::Vanilla {
                app.vanilla.selected = None;
                app.load_versions(cx);
            }
            app.community.leave_detail();
            cx.notify();
        }))
}

impl Launcher {
    fn header(&self, cx: &Cx) -> Div {
        let drag = || {
            div()
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag)
        };
        let mut bar = row()
            .px_4()
            .h(px(48.))
            .flex_none()
            .bg(rgb(BLUE))
            .text_color(rgb(WHITE));
        if let Some(parent) = self.page.parent() {
            let title = match self.page {
                Page::Overview => self.catalog.current().map_or_else(
                    || self.i18n.text(MessageId::VersionSettings),
                    |item| {
                        self.i18n
                            .with(MessageId::SettingsTitle, &[("name", &item.name)])
                    },
                ),
                Page::Detail(i) => self.community.projects[i].title.clone(),
                _ => self.i18n.text(MessageId::VersionSelection),
            };
            bar = bar
                .child(link(
                    row()
                        .rounded_md()
                        .p_1()
                        .items_center()
                        .gap_3()
                        .text_size(px(19.))
                        .child(
                            icon("M20 12H4M11 5 4 12 11 19")
                                .size(px(22.))
                                .text_color(rgb(WHITE)),
                        )
                        .child(title),
                    "back",
                    parent,
                    cx,
                ))
                .child(drag());
        } else {
            let home = self.page == Page::Home;
            let tab = |active, label: String, path: &str| {
                center()
                    .px_3()
                    .h(px(28.))
                    .rounded_full()
                    .when(active, |s| s.bg(rgb(WHITE)).text_color(rgb(BLUE)))
                    .child(icon(path).text_color(rgb(if active { BLUE } else { WHITE })))
                    .child(label)
            };
            bar = bar
                .child(
                    drag()
                        .flex()
                        .items_center()
                        .text_size(px(19.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.i18n.text(MessageId::AppTitle)),
                )
                .child(link(
                    tab(home, self.i18n.text(MessageId::NavHome), "M6 3 21 12 6 21Z"),
                    "home",
                    Page::Home,
                    cx,
                ))
                .child(link(
                    tab(
                        matches!(self.page, Page::Vanilla | Page::Mods),
                        self.i18n.text(MessageId::NavDownloads),
                        "M12 2V16M6 10 12 16 18 10M3 16V21H21V16",
                    ),
                    "downloads",
                    Page::Vanilla,
                    cx,
                ))
                .child(link(
                    tab(
                        self.page == Page::Settings,
                        self.i18n.text(MessageId::NavSettings),
                        GEAR,
                    ),
                    "settings",
                    Page::Settings,
                    cx,
                ))
                .child(link(
                    tab(
                        self.page == Page::More,
                        self.i18n.text(MessageId::NavMore),
                        GRID,
                    ),
                    "more",
                    Page::More,
                    cx,
                ));
        }
        let control = |id: &'static str, path: &str| {
            center()
                .id(id)
                .size(px(28.))
                .rounded_full()
                .cursor_pointer()
                .hover(|s| s.bg(white().opacity(0.2)))
                .child(icon(path).text_color(rgb(WHITE)))
        };
        bar.child(control("min", "M4 13H20").on_click(|_, window, _| window.minimize_window()))
            .child(
                control("close", "M4 4 20 20M4 20 20 4")
                    .on_click(|_, window, _| window.remove_window()),
            )
    }
}
impl Render for Launcher {
    fn render(&mut self, _: &mut Window, cx: &mut Cx) -> impl IntoElement {
        let body = match self.page {
            Page::Home => self.home(cx).into_any_element(),
            Page::Settings => self.settings(cx).into_any_element(),
            Page::More => self.more(cx).into_any_element(),
            Page::Versions => self.versions(cx).into_any_element(),
            Page::Overview => self.overview().into_any_element(),
            Page::Vanilla | Page::Mods => self.downloads(cx).into_any_element(),
            Page::Detail(i) => self.detail(i, cx).into_any_element(),
        };
        column()
            .size_full()
            .text_size(px(14.))
            .line_height(px(20.))
            .text_color(rgb(0x233545))
            .when(cfg!(windows), |s| s.font_family("Microsoft YaHei UI"))
            .bg(linear_gradient(
                55.,
                linear_color_stop(rgb(0xdde2fa), 0.),
                linear_color_stop(rgb(0xc9ebf5), 1.),
            ))
            .child(self.header(cx))
            .child(div().flex().flex_1().min_h_0().child(body))
            .children(self.login_dialog(cx))
    }
}
#[cfg(test)]
mod tests {
    use super::{I18n, Launcher, Page, discovery};

    #[test]
    fn version_selection_returns_home_and_ignores_invalid_indices() {
        let mut launcher = Launcher::new(I18n::new().unwrap());
        launcher.page = Page::Versions;
        let versions = (0..2)
            .map(|i| launcher_core::InstanceSummary {
                name: i.to_string(),
                game_version: String::new(),
                loader_version: String::new(),
            })
            .collect();
        launcher.catalog.finish(
            &launcher.i18n,
            Ok(discovery::ScanReport {
                versions,
                issues: 0,
            }),
        );
        let count = launcher.catalog.items().len();
        launcher.select(count);
        assert_eq!(launcher.page, Page::Versions);
        launcher.select(count - 1);
        assert_eq!(
            launcher.catalog.current().map(|item| item.name.as_str()),
            Some("1")
        );
        assert_eq!(launcher.page, Page::Home);
    }

    #[test]
    fn detail_returns_to_mod_list() {
        assert_eq!(Page::Detail(0).parent(), Some(Page::Mods));
        assert_eq!(Page::Mods.parent(), None);
    }
}
