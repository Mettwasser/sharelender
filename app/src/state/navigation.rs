use gpui_kit::Context;

pub type GroupId = u32;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Welcome,
    Settings,
    Group(GroupId),
}

pub struct Navigation {
    active_page: Page,
}

impl Navigation {
    pub fn new() -> Self {
        Self {
            active_page: Page::Welcome,
        }
    }

    pub fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        self.active_page = page;
        cx.notify();
    }

    pub fn active_page(&self) -> Page {
        self.active_page
    }
}
