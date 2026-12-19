mod downloads;
mod launch;
mod login;
mod session;
mod vanilla;
use crate::{catalog::Catalog, demo::Demo, discovery, widgets::*};
use gpui::{prelude::*, *};
#[derive(Debug, PartialEq, Clone, Copy)]
enum Page {
    Home,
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
    demo: Demo,
    catalog: Catalog,
    vanilla: vanilla::Vanilla,
    session: session::Session,
    page: Page,
    collapsed: bool,
    filter: Option<usize>,
}

impl Launcher {
    fn new(demo: Demo) -> Self {
        Self {
            login: login::Login::default(),
            demo,
            catalog: Catalog::new(discovery::default_directory()),
            vanilla: vanilla::Vanilla::default(),
            session: session::Session::Idle,
            page: Page::Home,
            collapsed: false,
            filter: None,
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

    pub fn start(demo: Demo, cx: &mut Cx) -> Self {
        let app = Self::new(demo);
        if let Some(root) = app.catalog.directory().map(ToOwned::to_owned) {
            let worker = tokio::task::spawn_blocking(move || discovery::scan(&root));
            cx.spawn(async move |this, cx| {
                let result = worker
                    .await
                    .map_err(launcher_core::Error::from)
                    .and_then(|r| r);
                let _ = this.update(cx, |app, cx| {
                    if app.catalog.loading() {
                        app.catalog.finish(result);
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
                app.load_versions(cx);
            }
            app.filter = None;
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
                    || "版本设置".into(),
                    |item| format!("版本设置 - {}", item.name),
                ),
                Page::Detail(i) => self.demo.mods[i].name.clone(),
                _ => "版本选择".into(),
            };
            bar = bar
                .child(link(
                    row()
                        .rounded_md()
                        .p_1()
                        .child(icon("M20 12H4M11 5 4 12 11 19").text_color(rgb(WHITE)))
                        .child(title),
                    "back",
                    parent,
                    cx,
                ))
                .child(drag());
        } else {
            let home = self.page == Page::Home;
            let tab = |active, label: &'static str, path: &str| {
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
                        .child("CosyLauncher"),
                )
                .child(link(
                    tab(home, "启动", "M6 3 21 12 6 21Z"),
                    "home",
                    Page::Home,
                    cx,
                ))
                .child(link(
                    tab(!home, "下载", "M12 2V16M6 10 12 16 18 10M3 16V21H21V16"),
                    "downloads",
                    Page::Vanilla,
                    cx,
                ))
                .child(tab(false, "设置", GEAR).opacity(0.6))
                .child(tab(false, "更多", GRID).opacity(0.6))
                .child(drag().mr(px(-64.)));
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
    }
}
#[cfg(test)]
mod tests {
    use super::{Demo, Launcher, Page, discovery};

    #[test]
    fn version_selection_returns_home_and_ignores_invalid_indices() {
        let mut launcher = Launcher::new(Demo::load().unwrap());
        launcher.page = Page::Versions;
        let versions = (0..2)
            .map(|i| launcher_core::InstanceSummary {
                name: i.to_string(),
                game_version: String::new(),
                loader_version: String::new(),
            })
            .collect();
        launcher.catalog.finish(Ok(discovery::ScanReport {
            versions,
            issues: 0,
        }));
        let count = launcher.catalog.items().len();
        launcher.select(count);
        assert_eq!(launcher.page, Page::Versions);
        launcher.select(count - 1);
        assert!(launcher.catalog.is_selected(count - 1));
        assert_eq!(launcher.page, Page::Home);
    }

    #[test]
    fn detail_returns_to_mod_list() {
        assert_eq!(Page::Detail(0).parent(), Some(Page::Mods));
        assert_eq!(Page::Mods.parent(), None);
    }
}
