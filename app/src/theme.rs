use gpui_kit::component::{Theme, ThemeRegistry};
use gpui_kit::{App, SharedString};
use std::path::PathBuf;

pub fn init_themes(cx: &mut App) {
    let theme_name = SharedString::from("Catppuccin Macchiato");
    // Load and watch themes from ./themes directory
    if let Err(err) = ThemeRegistry::watch_dir(PathBuf::from("./themes"), cx, move |cx| {
        if let Some(theme) = ThemeRegistry::global(cx).themes().get(&theme_name).cloned() {
            Theme::update(cx, |current| current.apply_config(&theme));
        }
    }) {
        tracing::error!("Failed to watch themes directory: {}", err);
    }
}
