use crate::widgets::*;
use gpui::{prelude::*, *};
use std::ops::Range;

pub(super) struct Input {
    focus: FocusHandle,
    pub(super) borderless: bool,
    pub(super) username: bool,
    pub(super) hint: String,
    pub text: String,
    marked: Option<Range<usize>>,
}

impl Input {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            borderless: false,
            username: false,
            hint: String::new(),
            text: String::new(),
            marked: None,
        }
    }
    pub fn version(hint: String, cx: &mut Context<Self>) -> Self {
        Self {
            hint,
            ..Self::new(cx)
        }
    }
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.text.clear();
        self.marked = None;
        cx.notify();
    }
    fn len(&self) -> usize {
        self.text.encode_utf16().count()
    }
    fn bytes(&self, range: Range<usize>) -> Range<usize> {
        let offset = |n: usize| {
            let mut units = 0;
            for (i, c) in self.text.char_indices() {
                if units >= n {
                    return i;
                }
                units += c.len_utf16();
            }
            self.text.len()
        };
        offset(range.start)..offset(range.end.max(range.start))
    }
    fn replace(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        mark: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range
            .or(self.marked.take())
            .unwrap_or_else(|| self.len()..self.len());
        let bytes = self.bytes(range);
        let start = self.text[..bytes.start].encode_utf16().count();
        let value: String = text.chars().filter(|c| !c.is_control()).take(256).collect();
        self.text.replace_range(bytes, &value);
        self.marked = mark.then(|| start..start + value.encode_utf16().count());
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }
}

impl EntityInputHandler for Input {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let b = self.bytes(r);
        *actual = Some(
            self.text[..b.start].encode_utf16().count()..self.text[..b.end].encode_utf16().count(),
        );
        Some(self.text[b].to_owned())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.len()..self.len(),
            reversed: false,
        })
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.clone()
    }
    fn unmark_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        w.notify_text_input_changed(&self.focus);
        cx.notify();
    }
    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace(r, text, false, w, cx);
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace(r, text, true, w, cx);
    }
    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(bounds)
    }
    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.len())
    }
}
impl Render for Input {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focus = self.focus.clone();
        let entity = cx.entity();
        let focused = focus.is_focused(window);
        row()
            .id("search-input")
            .track_focus(&self.focus)
            .cursor_text()
            .relative()
            .w_full()
            .h(px(28.))
            .px_2()
            .rounded_sm()
            .when(self.username, |s| {
                s.pr(px(30.)).gap_0().when(focused, |s| s.bg(rgb(0xe4f1ff)))
            })
            .when(!self.borderless, |s| {
                s.border_1()
                    .border_color(rgb(if focused { BLUE } else { 0x78aff0 }))
            })
            .when(self.text.is_empty() && (!focused || self.username), |s| {
                s.text_color(rgb(0xa5a5a5))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    this.focus.focus(w, cx);
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, w, cx| {
                let k = &ev.keystroke;
                if k.key == "backspace" && this.marked.is_none() {
                    this.text.pop();
                    w.notify_text_input_changed(&this.focus);
                    cx.notify();
                } else if (k.modifiers.control || k.modifiers.platform)
                    && k.key == "v"
                    && let Some(item) = cx.read_from_clipboard()
                {
                    this.paste(item, w, cx);
                } else {
                    return;
                }
                cx.stop_propagation();
            }))
            .child(div().min_w_0().truncate().child(
                if self.text.is_empty() && (!focused || self.username) {
                    self.hint.to_owned()
                } else {
                    self.text.clone()
                },
            ))
            .when(focused && self.username && self.text.is_empty(), |s| {
                s.child(div().absolute().left_2().w(px(1.)).h(px(16.)).bg(rgb(BLUE)))
            })
            .when(focused && !(self.username && self.text.is_empty()), |s| {
                s.child(div().w(px(1.)).h(px(16.)).bg(rgb(BLUE)))
            })
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
                    },
                )
                .absolute()
                .size_full(),
            )
    }
}
