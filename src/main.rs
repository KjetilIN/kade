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
    Config, WindowBuilder, WindowCloseBehaviour,
};
use dioxus::prelude::*;

use agent::ProviderKeySources;
use components::{
    use_dialog, DialogHost, DialogKind, DialogState, LockState, ModelPickerRequest,
    OpenSettingsRequest, ProviderKeyStatus, RefreshSchemaRequest, RenameTarget, SchemaBrowserOpen,
    SettingsShowGeneration, SettingsTargetRequest, SettingsWindowHandle, SettingsWindowRoot,
    SettingsWindowRootProps, ToastHost, ToastQueue, ToastState, UnlockScreen, VaultLock,
};
use menu::{build_menu, use_menu_events};
use state::{HotkeyBindings, HotkeyCommand, HotkeyScope, ProjectStateManager, SettingsState};
use views::{use_model_lists_provider, Home, ProjectPage};

mod agent;
mod components;
mod db;
mod markdown;
mod menu;
mod secrets;
mod sql;
mod state;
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

/// Matches the dark theme's `--color-bg`. Set as each window's native
/// background so the brief gap between the webview's first paint and the
/// stylesheets finishing load shows this instead of a white flash.
const WINDOW_BACKGROUND: (u8, u8, u8, u8) = (0x10, 0x16, 0x13, 0xff);

/// Builds (but doesn't yet reveal) the Settings window — hidden, and set to
/// hide rather than close, so it's reused instead of destroyed. Shared by
/// `App`'s eager startup creation and `AppLayout`'s on-demand fallback (see
/// their call sites for why there are two).
// Captures a Dioxus `Signal` across an `.await`; Dioxus runs futures on a
// single-threaded local executor, so `Send` is never actually required here.
#[allow(clippy::future_not_send)]
async fn create_settings_window(
    settings: Signal<SettingsState>,
    show_generation: SettingsShowGeneration,
    provider_keys: ProviderKeyStatus,
    target: SettingsTargetRequest,
) -> dioxus::desktop::DesktopContext {
    let window = WindowBuilder::new()
        .with_title("Kade Settings")
        .with_inner_size(LogicalSize::new(1040.0, 680.0))
        .with_theme(Some(Theme::Dark))
        .with_visible(false);
    let mut config = Config::new()
        .with_window(window)
        .with_background_color(WINDOW_BACKGROUND)
        .with_close_behaviour(WindowCloseBehaviour::WindowHides);
    // Each native window gets its own `Config`, so the bridge installed on
    // the main window doesn't cover this one — install it again here.
    #[cfg(feature = "e2e-testing")]
    {
        config = wdio_dioxus_embedded_driver::install(config);
    }
    let dom = VirtualDom::new_with_props(
        SettingsWindowRoot,
        SettingsWindowRootProps {
            saved: settings,
            show_generation,
            provider_keys,
            target,
        },
    );
    dioxus::desktop::window().new_window(dom, config).await
}

/// The log filter used when `RUST_LOG` isn't set. Dioxus's default logger
/// logs at DEBUG in debug builds, where the HTTP/2 stack behind the model
/// list and agent requests logs every frame it receives.
const DEFAULT_LOG_FILTER: &str = "debug,h2=info,hyper=info,reqwest=info,rustls=info";

fn main() {
    if cfg!(debug_assertions) && std::env::var_os("RUST_LOG").is_none() {
        std::env::set_var("RUST_LOG", DEFAULT_LOG_FILTER);
    }

    let window = WindowBuilder::new()
        .with_title("Kade")
        .with_inner_size(LogicalSize::new(1200.0, 800.0))
        .with_theme(Some(Theme::Dark));
    let mut config = Config::new()
        .with_window(window)
        .with_background_color(WINDOW_BACKGROUND)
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
    use_context_provider(|| RenameTarget(Signal::new(None)));
    use_context_provider(|| RefreshSchemaRequest(Signal::new(0_u64)));
    use_context_provider(|| ModelPickerRequest(Signal::new(0_u64)));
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
    let show_generation = use_context_provider(|| SettingsShowGeneration(Signal::new(0_u64)));
    // Locked until `UnlockScreen` reads the credential vault: no keychain
    // access before that, so keys show as missing (unless set in the
    // environment) until then.
    use_context_provider(|| VaultLock(Signal::new(LockState::Locked(None))));
    let provider_keys =
        use_context_provider(|| ProviderKeyStatus(Signal::new(ProviderKeySources::load())));
    use_model_lists_provider(provider_keys.0);
    let settings_target = use_context_provider(|| SettingsTargetRequest(Signal::new(None)));
    use_context_provider(|| OpenSettingsRequest(Signal::new(0_u64)));

    // Pre-create the Settings window hidden, right away, rather than on the
    // user's first `CmdOrCtrl+,` — creating a *new* native webview always
    // briefly shows the OS's own "loading" spinner before any of our HTML
    // exists, which no amount of in-page CSS can hide (not even inlined
    // critical CSS: that's still HTML, rendered *after* this). Doing it now
    // means that moment happens off-screen, long before the user ever
    // presses the shortcut — the window is just shown/hidden afterward,
    // never recreated (`WindowCloseBehaviour::WindowHides`, see below).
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
        use_effect(move || {
            let mut window_handle = window_handle;
            spawn(async move {
                let context = create_settings_window(
                    settings,
                    show_generation,
                    provider_keys,
                    settings_target,
                )
                .await;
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
    use_context_provider(|| SchemaBrowserOpen(Signal::new(std::collections::HashMap::new())));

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
    let window_handle = use_context::<SettingsWindowHandle>();
    let mut show_generation = use_context::<SettingsShowGeneration>().0;
    use_menu_events();
    let hotkeys = settings.read().hotkeys.clone();
    let root_style = settings.read().root_style();
    let mut refresh_schema_request = use_context::<RefreshSchemaRequest>().0;
    let mut model_picker_request = use_context::<ModelPickerRequest>().0;
    let provider_keys = use_context::<ProviderKeyStatus>();
    let settings_target = use_context::<SettingsTargetRequest>();
    let open_settings_request = use_context::<OpenSettingsRequest>().0;
    let unlocked = *use_context::<VaultLock>().0.read() == LockState::Unlocked;

    // In release builds the Settings window already exists (created once,
    // hidden, at app startup — see `App`), so this just reveals/focuses it.
    // Debug builds skip that eager creation (see `App`'s comment on why),
    // so the first press here creates it instead — on demand, same as
    // before the eager-creation change, still hidden-not-closed afterward
    // so a second press just reveals/focuses it too.
    //
    // `show_generation` bumps either way so the window resyncs its
    // in-progress edits from the latest saved values — it doesn't remount
    // when un-hidden, so it wouldn't otherwise notice `settings` changed
    // since it was last shown.
    let mut reveal_or_spawn_settings_window = move || {
        show_generation.with_mut(|generation| *generation += 1);

        if let Some(existing) = window_handle.0.read().clone() {
            existing.set_visible(true);
            existing.set_focus();
            return;
        }

        let mut window_handle = window_handle;
        spawn(async move {
            let context = create_settings_window(
                settings,
                SettingsShowGeneration(show_generation),
                provider_keys,
                settings_target,
            )
            .await;
            context.set_visible(true);
            context.set_focus();
            window_handle.0.set(Some(context));
        });
    };

    // "Open Settings" buttons elsewhere bump this (after setting a target).
    let mut last_open_settings_request = use_signal(|| *open_settings_request.peek());
    use_effect(move || {
        let request = open_settings_request();
        if request != *last_open_settings_request.peek() {
            last_open_settings_request.set(request);
            reveal_or_spawn_settings_window();
        }
    });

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
                let Some(key) = HotkeyBindings::event_key(event.key()) else {
                    return;
                };
                let modifiers = event.modifiers();
                let Some(command) = hotkeys.command_for_key(
                    HotkeyScope::Global,
                    &key,
                    modifiers.meta() || modifiers.ctrl(),
                    modifiers.shift(),
                    modifiers.alt(),
                ) else {
                    return;
                };
                event.prevent_default();
                match command {
                    HotkeyCommand::NewProject => dialog.0.set(DialogKind::NewProject),
                    HotkeyCommand::OpenProject => dialog.0.set(DialogKind::OpenProject),
                    HotkeyCommand::Settings => reveal_or_spawn_settings_window(),
                    HotkeyCommand::RefreshSchema => {
                        refresh_schema_request.with_mut(|sequence| {
                            *sequence = sequence.wrapping_add(1);
                        });
                    }
                    HotkeyCommand::SwitchModel => {
                        model_picker_request.with_mut(|sequence| {
                            *sequence = sequence.wrapping_add(1);
                        });
                    }
                    // Handled by the project page while a statement waits.
                    HotkeyCommand::ApproveAgentStatement
                    | HotkeyCommand::RejectAgentStatement => {}
                }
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
