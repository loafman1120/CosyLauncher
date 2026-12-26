use super::{Cx, Launcher, input::Input, session::Session};
use crate::{game::Failure, i18n::MessageId as M, widgets::*};
use gpui::{prelude::*, *};
use launcher_core::account::Account;
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, LazyLock},
};

static ALEX: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../../assets/alex.png").to_vec(),
    ))
});
static STEVE: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../../assets/steve.png").to_vec(),
    ))
});

#[derive(Default)]
pub(super) struct Offline {
    field: Option<Entity<Input>>,
    names: Vec<String>,
    open: bool,
}

fn history_path() -> Option<PathBuf> {
    Some(dirs::config_local_dir()?.join("CosyLauncher/offline-names.json"))
}

fn read_history(path: &std::path::Path) -> Vec<String> {
    let mut names = fs::read(path)
        .ok()
        .and_then(|data| serde_json::from_slice::<Vec<String>>(&data).ok())
        .unwrap_or_default();
    names.retain(|name| Account::offline_id(name).is_ok());
    names
}

fn save_history(path: &std::path::Path, names: &[String]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temp, serde_json::to_vec(names)?)?;
    fs::rename(temp, path)
}

impl Offline {
    pub(super) fn name<'a>(&'a self, cx: &'a Cx) -> &'a str {
        self.field
            .as_ref()
            .map_or("", |field| field.read(cx).text.as_str())
    }

    pub(super) fn update_hint(&self, hint: String, cx: &mut Cx) {
        if let Some(input) = &self.field {
            input.update(cx, |field, cx| {
                field.hint = hint;
                cx.notify();
            });
        }
    }

    fn move_to_front(&mut self, name: String) {
        self.names.retain(|saved| saved != &name);
        self.names.insert(0, name);
    }

    pub(super) fn remember(&mut self, name: String) {
        self.move_to_front(name);
        let Some(path) = history_path() else {
            tracing::warn!("no configuration directory for offline names");
            return;
        };
        if let Err(error) = save_history(&path, &self.names) {
            tracing::warn!(%error, "could not save offline names");
        }
    }
}

impl Launcher {
    pub(super) fn init_offline(&mut self, cx: &mut Cx) {
        self.offline.names = history_path()
            .as_deref()
            .map(read_history)
            .unwrap_or_default();
        let input = cx.new(|cx| {
            let mut field = Input::version(self.i18n.text(M::OfflineName), cx);
            field.username = true;
            if let Some(name) = self.offline.names.first() {
                field.text.clone_from(name);
            }
            field
        });
        cx.observe(&input, |app, _, cx| {
            app.offline.open = false;
            if matches!(app.session, Session::Failed(Failure::Account)) {
                app.session = Session::Idle;
            }
            cx.notify();
        })
        .detach();
        self.offline.field = Some(input);
    }

    pub(super) fn offline_panel(&self, cx: &Cx) -> Div {
        let offline = &self.offline;
        let name = offline.name(cx);
        let avatar = if Account::offline_uses_alex(name).unwrap_or(true) {
            &ALEX
        } else {
            &STEVE
        };
        let open = offline.open;
        let mut field = div()
            .relative()
            .w_full()
            .children(offline.field.clone())
            .child(
                center()
                    .id("offline-names-toggle")
                    .absolute()
                    .right_0()
                    .top_0()
                    .size(px(28.))
                    .child(
                        icon(if open { UP } else { DOWN })
                            .size(px(13.))
                            .text_color(rgb(BLUE)),
                    )
                    .when(!offline.names.is_empty(), |s| {
                        s.cursor_pointer()
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.offline.open = !open;
                                cx.notify();
                            }))
                    }),
            );
        if open {
            let menu = column()
                .id("offline-names")
                .max_h(px(126.))
                .overflow_y_scroll()
                .bg(rgb(WHITE))
                .border_1()
                .border_color(rgb(BLUE))
                .rounded_sm()
                .occlude()
                .shadow_sm()
                .on_mouse_down_out(cx.listener(|app, _, _, cx| {
                    app.offline.open = false;
                    cx.notify();
                }))
                .children(offline.names.iter().enumerate().map(|(i, saved)| {
                    row()
                        .id(("offline-name", i))
                        .flex_none()
                        .px_2()
                        .h(px(25.))
                        .cursor_pointer()
                        .when(saved == name, |s| s.bg(rgb(0xcfe6fc)))
                        .hover(|s| s.bg(rgb(PALE)))
                        .child(saved.clone())
                        .on_click(cx.listener(move |app, _, _, cx| {
                            if let (Some(field), Some(saved)) =
                                (&app.offline.field, app.offline.names.get(i))
                            {
                                field.update(cx, |input, cx| {
                                    input.reset(cx);
                                    input.text.clone_from(saved);
                                });
                            }
                            app.offline.open = false;
                            cx.notify();
                        }))
                }));
            field = field.child(deferred(
                div().absolute().top(px(27.)).left_0().right_0().child(menu),
            ));
        }
        column()
            .items_center()
            .w_full()
            .gap(px(24.))
            .child(
                div()
                    .size(px(48.))
                    .shadow_md()
                    .child(img(Arc::clone(avatar)).size_full()),
            )
            .child(field)
    }
}

#[cfg(test)]
mod tests {
    use super::Offline;

    #[test]
    fn history_preserves_case_and_moves_repeated_names_to_the_front() {
        let mut state = Offline::default();
        for name in ["Alex", "alex", "Steve", "Alex"] {
            state.move_to_front(name.into());
        }
        assert_eq!(state.names, ["Alex", "Steve", "alex"]);
    }
}
