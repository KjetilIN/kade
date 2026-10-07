use dioxus::desktop::{
    icon_from_memory,
    muda::{Menu, MenuItem, Submenu},
    tao::{
        dpi::LogicalSize,
        window::{Icon, Theme},
    },
    use_muda_event_handler, Config, WindowBuilder,
};
use dioxus::prelude::*;

use components::{
    use_dialog, DialogHost, DialogKind, DialogState, ToastHost, ToastQueue, ToastState,
};
use state::{Persistent, ProjectStateManager};
use views::{Home, ProjectPage};

mod components;
mod db;
mod state;
mod views;

#[derive(Debug, Clone, Routable, PartialEq)]
#[rustfmt::skip]
pub enum Route {
    #[layout(AppLayout)]
    #[route("/")]
    Home {},
    #[route("/project/:id")]
    ProjectPage { id: String },
}

const MENU_ID_HOME: &str = "kade.home";
const MENU_ID_OPEN_PROJECT: &str = "kade.open_project";

const FAVICON: Asset = asset!("/assets/favicon.ico");
const MAIN_CSS: Asset = asset!("/assets/styling/main.css");
const TAILWIND_CSS: Asset = asset!("/assets/tailwind.css");

/// Window/taskbar icon (256×256), embedded at compile time.
const APP_ICON: &[u8] = include_bytes!("../icons/128x128@2x.png");

/// Native menu bar: a single "Kade" menu with Home and Open Project.
fn build_menu() -> Menu {
    let menu = Menu::new();
    let kade = Submenu::new("Kade", true);
    let home = MenuItem::with_id(MENU_ID_HOME, "Home", true, None);
    let open_project = MenuItem::with_id(MENU_ID_OPEN_PROJECT, "Open Project", true, None);
    // Appending only fails on platform-level menu errors; the app is still usable without it.
    let _ = kade.append_items(&[&home, &open_project]);
    let _ = menu.append(&kade);
    menu
}

fn main() {
    let window = WindowBuilder::new()
        .with_title("Kade")
        .with_inner_size(LogicalSize::new(1200.0, 800.0))
        .with_theme(Some(Theme::Dark));
    let mut config = Config::new()
        .with_window(window)
        .with_background_color((0x10, 0x16, 0x13, 0xff))
        .with_menu(build_menu());

    // Replace the default Dioxus logo with the kade mark (falls back silently if decoding fails).
    if let Ok(icon) = icon_from_memory::<Icon>(APP_ICON) {
        config = config.with_icon(icon);
    }

    #[cfg(feature = "e2e-testing")]
    {
        config = wdio_dioxus_embedded_driver::install(config);
    }

    dioxus::LaunchBuilder::new().with_cfg(config).launch(App);
}

#[component]
fn App() -> Element {
    use_context_provider(|| DialogState(Signal::new(DialogKind::None)));
    let mut toast = use_context_provider(|| ToastState(Signal::new(ToastQueue::default())));
    use_context_provider(|| {
        let (manager, load_failure) = ProjectStateManager::load();
        // Surface a bad projects.json at startup, before any save can overwrite it.
        if let Some(failure) = load_failure {
            toast.warning(failure.user_message());
        }
        Signal::new(manager)
    });

    rsx! {
        document::Link { rel: "icon", href: FAVICON }
        document::Link { rel: "stylesheet", href: MAIN_CSS }
        document::Link { rel: "stylesheet", href: TAILWIND_CSS }

        Router::<Route> {}
    }
}

#[component]
fn AppLayout() -> Element {
    let navigator = use_navigator();
    let mut dialog = use_dialog();

    use_muda_event_handler(move |event| match event.id().0.as_str() {
        MENU_ID_HOME => {
            dialog.0.set(DialogKind::None);
            navigator.push(Route::Home {});
        }
        MENU_ID_OPEN_PROJECT => dialog.0.set(DialogKind::OpenProject),
        _ => {}
    });

    let dialog_open = *dialog.0.read() != DialogKind::None;
    let backdrop_class = if dialog_open {
        "filter saturate-[0.85]"
    } else {
        ""
    };

    rsx! {
        div { class: "{backdrop_class}", Outlet::<Route> {} }
        DialogHost {}
        ToastHost {}
    }
}
