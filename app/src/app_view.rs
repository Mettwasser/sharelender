use gpui_kit::{Entity, Subscription};

use crate::{app::shell::MainView, login_view::LoginView, session::Session};

enum ActiveScreen {
    Loading,
    Login(Entity<LoginView>),
    Main(Entity<MainView>),
}

pub struct AppView {
    session: Entity<Session>,
    screen: ActiveScreen,
    _subscription: Subscription,
}
