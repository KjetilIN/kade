// Dioxus's `asset!` macro expands to code that `clippy::nursery`'s
// `volatile_composites` doesn't recognize as volatile-compatible; this is a
// false positive against generated code, not a real defect.
#![allow(clippy::volatile_composites)]

use dioxus::desktop::{
    icon_from_memory,
    tao::{
        dpi::LogicalSize,
        window::{Icon, Theme},
    },
    Config, WindowBuilder,
};
use dioxus::prelude::*;

use components::{
    use_dialog, DialogHost, DialogKind, DialogState, ToastHost, ToastQueue, ToastState,
};
use menu::{build_menu, use_menu_events};
use state::{HotkeyBindings, HotkeyCommand, ProjectStateManager, SettingsState};
use views::{Home, ProjectPage};

mod components;
mod db;
mod menu;
mod sql;
mod state;
#[allow(dead_code)]
mod theme;
mod views;

#[derive(Debug, Clone, Routable, PartialEq, Eq)]
#[rustfmt::skip]
pub enum Route {
    #[layout(AppLayout)]
    #[route("/")]
    Home {},
    #[route("/project/:id")]
    ProjectPage { id: String },
}

const FAVICON: Asset = asset!("/assets/favicon.ico");
const MAIN_CSS: Asset = asset!("/assets/styling/main.css");
const TAILWIND_CSS: Asset = asset!("/assets/tailwind.css");

/// Window/taskbar icon (256×256), embedded at compile time.
const APP_ICON: &[u8] = include_bytes!("../assets/icons/128x128@2x.png");

fn hotkey_event_key(key: Key) -> Option<String> {
    match key {
        Key::Enter => HotkeyBindings::normalize_key("Enter"),
        Key::Character(key) => HotkeyBindings::normalize_key(&key),
        _ => None,
    }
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
    use_context_provider(|| Signal::new(0_u64));
    let mut toast = use_context_provider(|| ToastState(Signal::new(ToastQueue::default())));
    use_context_provider(|| {
        let (settings, load_failure) = SettingsState::load();
        // Same startup warning as project files; the corrupt file stays on disk untouched.
        if let Some(failure) = load_failure {
            toast.warning(failure.user_message());
        }
        Signal::new(settings)
    });
    use_context_provider(|| {
        let (manager, load_failures) = ProjectStateManager::load();
        // Surface unreadable project files at startup, before any save can overwrite them.
        for failure in load_failures {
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
    let mut dialog = use_dialog();
    let settings = use_context::<Signal<SettingsState>>();
    use_menu_events();
    let hotkeys = settings.read().hotkeys.clone();
    let root_style = settings.read().root_style();
    let mut run_query_request = use_context::<Signal<u64>>();

    let dialog_open = *dialog.0.read() != DialogKind::None;
    let backdrop_class = if dialog_open {
        "filter saturate-[0.85]"
    } else {
        ""
    };

    rsx! {
        div {
            id: "app-theme-root",
            class: "min-h-screen bg-background text-foreground",
            style: "{root_style}",
            onkeydown: move |event| {
                let Some(key) = hotkey_event_key(event.key()) else {
                    return;
                };
                let modifiers = event.modifiers();
                let Some(command) = hotkeys.command_for_key(
                    &key,
                    modifiers.meta() || modifiers.ctrl(),
                    modifiers.shift(),
                    modifiers.alt(),
                ) else {
                    return;
                };
                event.prevent_default();
                match command {
                    HotkeyCommand::RunQuery => run_query_request.with_mut(|sequence| {
                        *sequence = sequence.wrapping_add(1);
                    }),
                    HotkeyCommand::NewProject => dialog.0.set(DialogKind::NewProject),
                    HotkeyCommand::OpenProject => dialog.0.set(DialogKind::OpenProject),
                    HotkeyCommand::Settings => dialog.0.set(DialogKind::Settings),
                }
            },
            div { class: "{backdrop_class}", Outlet::<Route> {} }
            DialogHost {}
            ToastHost {}
        }
    }
}
