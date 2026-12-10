mod app;
pub mod app_view;
pub mod login_view;
pub mod session;
pub mod state;
mod theme;

use app::shell::MainView;
use gpui_kit::{assets::AllAssets, *};

use theme::init_themes;

fn main() {
    application().with_assets(AllAssets).run(|cx| {
        init(cx);
        init_themes(cx);

        cx.open_window(WindowOptions::default(), |_, cx| cx.new(MainView::new))
            .detach_and_log_err(cx);

        cx.activate(true);
    });
}
