//! Native window configuration for the main window and the Settings window.

use dioxus::desktop::{
    icon_from_memory,
    tao::{
        dpi::LogicalSize,
        window::{Icon, Theme},
    },
    Config, WindowBuilder, WindowCloseBehaviour,
};

use super::menu::build_menu;

/// Window/taskbar icon (256×256), embedded at compile time.
const APP_ICON: &[u8] = include_bytes!("../../assets/icons/128x128@2x.png");

/// Matches the dark theme's `--color-bg`. Set as each window's native
/// background so the brief gap between the webview's first paint and the
/// stylesheets finishing load shows this instead of a white flash.
const WINDOW_BACKGROUND: (u8, u8, u8, u8) = (0x10, 0x16, 0x13, 0xff);

/// Initial size of the main window, in logical pixels.
const MAIN_WINDOW_SIZE: (f64, f64) = (1200.0, 800.0);

/// Initial size of the Settings window, in logical pixels.
const SETTINGS_WINDOW_SIZE: (f64, f64) = (1040.0, 680.0);

/// The main window: menu bar, kade's icon, and (in the e2e build) the
/// embedded `WebDriver` bridge.
pub fn main_window_config() -> Config {
    let (width, height) = MAIN_WINDOW_SIZE;
    let window = WindowBuilder::new()
        .with_title("Kade")
        .with_inner_size(LogicalSize::new(width, height))
        .with_theme(Some(Theme::Dark));
    let mut config = Config::new()
        .with_window(window)
        .with_background_color(WINDOW_BACKGROUND)
        .with_menu(build_menu());

    // Replace the default Dioxus logo with the kade mark (falls back silently if decoding fails).
    if let Ok(icon) = icon_from_memory::<Icon>(APP_ICON) {
        config = config.with_icon(icon);
    }

    with_e2e_bridge(config)
}

/// The Settings window: created hidden, and hidden rather than closed so
/// it's reused instead of destroyed.
pub fn settings_window_config() -> Config {
    let (width, height) = SETTINGS_WINDOW_SIZE;
    let window = WindowBuilder::new()
        .with_title("Kade Settings")
        .with_inner_size(LogicalSize::new(width, height))
        .with_theme(Some(Theme::Dark))
        .with_visible(false);
    let config = Config::new()
        .with_window(window)
        .with_background_color(WINDOW_BACKGROUND)
        .with_close_behaviour(WindowCloseBehaviour::WindowHides);
    // Each native window gets its own `Config`, so the bridge installed on
    // the main window doesn't cover this one — install it again here.
    with_e2e_bridge(config)
}

/// Wires the embedded `WebDriver` server for the e2e suite into `config`;
/// a no-op in normal builds.
#[cfg(feature = "e2e-testing")]
fn with_e2e_bridge(config: Config) -> Config {
    wdio_dioxus_embedded_driver::install(config)
}

#[cfg(not(feature = "e2e-testing"))]
const fn with_e2e_bridge(config: Config) -> Config {
    config
}
