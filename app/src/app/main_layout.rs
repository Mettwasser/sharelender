use gpui_kit::{
    base::{StyledExt, resizable_panel},
    component::{ActiveTheme, h_resizable},
    *,
};

use crate::app::sidebar::Sidebar;

#[derive(IntoElement)]
pub struct ContentLayout {
    sidebar: Entity<Sidebar>,
}

impl ContentLayout {
    pub fn new(sidebar: Entity<Sidebar>) -> Self {
        Self { sidebar }
    }
}

impl RenderOnce for ContentLayout {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();

        div().flex_1().child(
            h_resizable("main-layout")
                .child(
                    resizable_panel()
                        .size(px(250.))
                        .size_range(px(180.)..px(400.))
                        .child(self.sidebar),
                )
                .child(
                    resizable_panel().child(
                        div()
                            .size_full()
                            .bg(theme.background)
                            .p_6()
                            .child(div().text_lg().font_semibold().child("Right Panel"))
                            .child(
                                div()
                                    .mt_2()
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child("Your main content goes here."),
                            ),
                    ),
                ),
        )
    }
}
