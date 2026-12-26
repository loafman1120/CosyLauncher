use gpui::{prelude::*, *};

pub const BLUE: u32 = 0x1676d2;
pub const WHITE: u32 = 0xffffff;
pub const MUTED: u32 = 0x788899;
pub const PALE: u32 = 0xe6f3ff;
pub const CUBE: &str = "M12 2 22 7 22 17 12 22 2 17 2 7Z M2 7 12 12 22 7 M12 12V22";
pub const PAPER: &str = "M6 3H14L19 8V21H6Z M14 3V8H19 M9 12H16 M9 16H16";
pub const DOWN: &str = "M6 9 12 15 18 9";
pub const UP: &str = "M6 15 12 9 18 15";
pub const GRID: &str = "M3 3H10V10H3Z M14 3H21V10H14Z M3 14H10V21H3Z M14 14H21V21H14Z";
pub const GEAR: &str = "M7 3H17L22 12 17 21H7L2 12Z M16 12A4 4 0 1 1 8 12A4 4 0 1 1 16 12";
pub const MOD: &str =
    "M3 4H9A3 3 0 1 1 15 4H20V10A3 3 0 1 1 20 16V21H14A3 3 0 1 0 8 21H3V15A3 3 0 1 0 3 9Z";

pub fn icon(path: &str) -> Svg {
    // GPUI skips SVG painting when the element has no explicit color.
    svg().text_color(rgb(MUTED)).size(px(17.)).data(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="none" stroke="black" stroke-width="1.8" stroke-linejoin="round" stroke-linecap="round" d="{path}"/></svg>"#).as_bytes())
}
pub fn row() -> Div {
    div().flex().items_center().gap_2()
}
pub fn column() -> Div {
    div().flex().flex_col()
}
pub fn center() -> Div {
    row().justify_center()
}
pub fn small(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(17.))
        .text_color(rgb(MUTED))
        .child(text.into())
}
pub fn card() -> Div {
    column()
        .flex_none()
        .p_4()
        .gap_3()
        .rounded(px(8.))
        .bg(rgb(WHITE))
        .shadow_md()
}
pub fn heading(text: impl Into<SharedString>) -> Div {
    div().font_weight(FontWeight::SEMIBOLD).child(text.into())
}
// Keep the sidebar and the scroll viewport stretched to the available height.
pub fn sidebar_page(side: Div) -> Div {
    div().flex().size_full().min_h_0().min_w_0().child(side)
}

pub fn sidebar(width: f32) -> Div {
    column()
        .flex_none()
        .py_3()
        .w(px(width))
        .bg(rgb(WHITE))
        .border_r_1()
        .border_color(rgb(0xd8e4f1))
}
pub fn content(id: &'static str) -> Stateful<Div> {
    column()
        .id(id)
        .flex_1()
        .min_w_0()
        .p_6()
        .gap(px(14.))
        .min_h_0()
        .overflow_y_scroll()
}
pub fn pill(active: bool) -> Div {
    center()
        .px_3()
        .h(px(28.))
        .rounded_full()
        .text_color(rgb(BLUE))
        .when(active, |s| s.bg(rgb(BLUE)).text_color(rgb(WHITE)))
}
pub fn option(label: String, path: &str, active: bool) -> Div {
    row()
        .h(px(36.))
        .flex_none()
        .text_color(rgb(MUTED))
        .when(active, |s| s.text_color(rgb(BLUE)))
        .child(
            div()
                .w(px(4.))
                .mr_1()
                .h(px(24.))
                .rounded_full()
                .when(active, |s| s.bg(rgb(BLUE))),
        )
        .child(icon(path).text_color(rgb(if active { BLUE } else { MUTED })))
        .child(label)
}
pub fn button(label: String) -> Div {
    center()
        .w(px(140.))
        .h(px(35.))
        .rounded(px(4.))
        .border_1()
        .border_color(rgb(0xc5d0dc))
        .text_color(rgb(MUTED))
        .child(label)
}
pub fn actions(labels: impl IntoIterator<Item = String>) -> Div {
    row()
        .gap_4()
        .flex_wrap()
        .children(labels.into_iter().map(button))
}
pub fn select_field(value: String) -> Div {
    row()
        .h(px(28.))
        .px_2()
        .rounded_sm()
        .border_1()
        .border_color(rgb(0x78aff0))
        .justify_between()
        .child(div().min_w_0().truncate().child(value))
        .child(icon(DOWN).flex_none().text_color(rgb(0x78aff0)))
}

pub fn field(label: String, value: String) -> Div {
    let filled = !value.is_empty();
    row().flex_1().child(div().w(px(44.)).child(label)).child(
        row()
            .flex_1()
            .px_2()
            .h(px(28.))
            .border_1()
            .border_color(rgb(0xb8cee4))
            .rounded_sm()
            .text_color(rgb(MUTED))
            .justify_between()
            .child(value)
            .when(filled, |s| s.child(icon(DOWN))),
    )
}
