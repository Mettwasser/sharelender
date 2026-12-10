use gpui_kit::{base::StyledExt, component::ActiveTheme, *};

#[derive(IntoElement)]
pub struct TitleBar;

impl TitleBar {
    pub fn new() -> Self {
        Self
    }
}

impl RenderOnce for TitleBar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();

        div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(50.))
            .w_full()
            .px_4()
            .bg(theme.sidebar)
            .border_b_1()
            .border_color(theme.border)
            .child(div().text_sm().font_semibold().child("Sharelender"))
            .child(div().text_xs().text_color(theme.foreground).child("Login"))
    }
}
