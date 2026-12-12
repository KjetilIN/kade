//! The app shell: routes, the root component that provides every app-wide
//! context, and the layout around each page (global hotkeys, dialogs,
//! toasts, the unlock screen).

mod hotkeys;
mod menu;
mod settings_window;
pub mod window;

use std::collections::HashMap;

use dioxus::prelude::*;

use crate::agent::ProviderKeySources;
use crate::components::{
    use_dialog, DialogHost, DialogKind, DialogState, RenameTarget, ToastHost, UnlockScreen,
};
use crate::contexts::toast::{ToastQueue, ToastState};
use crate::contexts::{
    use_on_trigger, LockState, ModelPickerRequest, Navigation, OpenSettingsRequest,
    ProviderKeyStatus, RefreshSchemaRequest, SchemaBrowserOpen, SettingsShowGeneration,
    SettingsTargetRequest, SettingsWindowHandle, Trigger, VaultLock,
};
use crate::session::use_model_lists_provider;
use crate::state::{ProjectStateManager, SettingsState};
use crate::views::{Home, ProjectPage};
use hotkeys::{global_command, run_global_command, GlobalTargets};
use menu::use_menu_events;
use settings_window::{
    create_settings_window, reveal_or_spawn_settings_window, SettingsWindowContexts,
};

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

#[component]
pub fn App() -> Element {
    use_context_provider(|| DialogState(Signal::new(DialogKind::None)));
    use_context_provider(|| RenameTarget(Signal::new(None)));
    use_context_provider(|| RefreshSchemaRequest(Trigger::new()));
    use_context_provider(|| ModelPickerRequest(Trigger::new()));
    let mut toast = use_context_provider(|| ToastState(Signal::new(ToastQueue::default())));
    let settings = use_context_provider(|| {
        let (settings, load_failure) = SettingsState::load();
        // Same startup warning as project files; the corrupt file stays on disk untouched.
        if let Some(failure) = load_failure {
            toast.warning(failure.user_message());
        }
        Signal::new(settings)
    });
    let window_handle = use_context_provider(|| SettingsWindowHandle(Signal::new(None)));
    let show_generation = use_context_provider(|| SettingsShowGeneration(Trigger::new()));
    // Locked until `UnlockScreen` reads the credential vault: no keychain
    // access before that, so keys show as missing (unless set in the
    // environment) until then.
    use_context_provider(|| VaultLock(Signal::new(LockState::Locked(None))));
    let provider_keys =
        use_context_provider(|| ProviderKeyStatus(Signal::new(ProviderKeySources::load())));
    use_model_lists_provider(provider_keys.0);
    let target = use_context_provider(|| SettingsTargetRequest(Signal::new(None)));
    use_context_provider(|| OpenSettingsRequest(Trigger::new()));

    // Pre-create the Settings window hidden, right away, rather than on the
    // user's first `CmdOrCtrl+,` — creating a *new* native webview always
    // briefly shows the OS's own "loading" spinner before any of our HTML
    // exists, which no amount of in-page CSS can hide (not even inlined
    // critical CSS: that's still HTML, rendered *after* this). Doing it now
    // means that moment happens off-screen, long before the user ever
    // presses the shortcut — the window is just shown/hidden afterward,
    // never recreated (`WindowCloseBehaviour::WindowHides`).
    //
    // Debug-only skip: `dx serve`'s hot-reload hard-kills and relaunches
    // this process on every rebuild; a second native window already open
    // at that exact moment reliably wedges the relaunch (observed: every
    // other rebuild gets SIGKILLed and never comes back). Release builds
    // never go through that kill/relaunch cycle, so they keep the pre-warm;
    // debug builds fall back to `AppLayout`'s on-demand creation instead —
    // the native spinner is an acceptable, known trade-off during active
    // development, a wedged dev server is not.
    if !cfg!(debug_assertions) {
        let contexts = SettingsWindowContexts {
            settings,
            show_generation,
            provider_keys,
            target,
        };
        use_effect(move || {
            let mut window_handle = window_handle;
            spawn(async move {
                let context = create_settings_window(contexts).await;
                window_handle.0.set(Some(context));
            });
        });
    }

    use_context_provider(|| {
        let (manager, load_failures) = ProjectStateManager::load();
        // Surface unreadable project files at startup, before any save can overwrite them.
        for failure in load_failures {
            toast.warning(failure.user_message());
        }
        Signal::new(manager)
    });
    use_context_provider(|| SchemaBrowserOpen(Signal::new(HashMap::new())));

    rsx! {
        document::Link { rel: "icon", href: FAVICON }
        document::Link { rel: "stylesheet", href: MAIN_CSS }
        document::Link { rel: "stylesheet", href: TAILWIND_CSS }

        Router::<Route> {}
    }
}

#[component]
fn AppLayout() -> Element {
    let dialog = use_dialog();
    // Pages and dialogs navigate through this; only `app` names the routes.
    let navigator = use_navigator();
    let open_project = use_callback(move |id: String| {
        navigator.push(Route::ProjectPage { id });
    });
    let go_home = use_callback(move |()| {
        navigator.push(Route::Home {});
    });
    use_context_provider(|| Navigation {
        open_project,
        go_home,
    });
    let settings = use_context::<Signal<SettingsState>>();
    let window_handle = use_context::<SettingsWindowHandle>();
    let settings_window = SettingsWindowContexts::from_context();
    use_menu_events();
    let hotkeys = settings.read().hotkeys.clone();
    let root_style = settings.read().root_style();
    let targets = GlobalTargets {
        dialog,
        refresh_schema: use_context(),
        model_picker: use_context(),
    };
    let open_settings_request = use_context::<OpenSettingsRequest>().0;
    let unlocked = *use_context::<VaultLock>().0.read() == LockState::Unlocked;

    let open_settings = move || reveal_or_spawn_settings_window(window_handle, settings_window);
    // "Open Settings" buttons elsewhere fire this (after setting a target).
    use_on_trigger(open_settings_request, open_settings);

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
            // Global shortcuts dispatch from here, so this needs to be
            // focusable in its own right — a bare `div` never is, and the
            // keydown below only fires once something inside has focus.
            // `-1` just keeps it out of the Tab order.
            tabindex: "-1",
            onkeydown: move |event| {
                if !unlocked {
                    return;
                }
                let Some(command) = global_command(&hotkeys, &event) else {
                    return;
                };
                event.prevent_default();
                run_global_command(command, targets, open_settings);
            },
            if unlocked {
                div { class: "{backdrop_class}", Outlet::<Route> {} }
                DialogHost {}
            } else {
                UnlockScreen {}
            }
            ToastHost {}
        }
    }
}
