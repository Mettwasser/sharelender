use gpui_kit::{
    Context, IntoElement, ParentElement, Render, Styled, Window, base::StyledExt,
    component::ActiveTheme, div,
};

pub struct Sidebar;

impl Render for Sidebar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();

        div()
            .size_full()
            .bg(theme.sidebar)
            .p_3()
            .child(div().text_sm().font_medium().child("Groups"))
            .child(
                div()
                    .mt_2()
                    .text_sm()
                    .text_color(theme.foreground)
                    .child("Sidebar content"),
            )
    }
}
