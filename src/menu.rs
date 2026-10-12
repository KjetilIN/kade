use dioxus::desktop::{
    muda::{Menu, MenuItem, Submenu},
    use_muda_event_handler,
};
use dioxus::prelude::*;

use crate::components::{use_dialog, DialogKind};
use crate::Route;

const MENU_ID_HOME: &str = "kade.home";
const MENU_ID_OPEN_PROJECT: &str = "kade.open_project";

/// Native menu bar: a single "Kade" menu with Home and Open Project.
pub fn build_menu() -> Menu {
    let menu = Menu::new();
    let kade = Submenu::new("Kade", true);
    let home = MenuItem::with_id(MENU_ID_HOME, "Home", true, None);
    let open_project = MenuItem::with_id(MENU_ID_OPEN_PROJECT, "Open Project", true, None);
    // Appending only fails on platform-level menu errors; the app is still usable without it.
    let _ = kade.append_items(&[&home, &open_project]);
    let _ = menu.append(&kade);
    menu
}

/// Routes native menu clicks to navigation and dialogs. Call from inside the router.
pub fn use_menu_events() {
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
}
