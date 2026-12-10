use gpui_kit::{component::ActiveTheme, *};

use crate::app::sidebar::Sidebar;
use crate::app::{main_layout::ContentLayout, title_bar::TitleBar};

pub struct MainView {
    sidebar: Entity<Sidebar>,
}

impl MainView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            sidebar: cx.new(|_| Sidebar),
        }
    }
}

impl Render for MainView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(TitleBar::new())
            .child(ContentLayout::new(self.sidebar.clone()))
    }
}
