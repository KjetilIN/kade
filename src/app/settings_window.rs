//! The Settings window: a second native window, created once and then only
//! hidden and shown.

use dioxus::desktop::DesktopContext;
use dioxus::prelude::*;

use super::window::settings_window_config;
use crate::components::{SettingsWindowRoot, SettingsWindowRootProps};
use crate::contexts::{
    ProviderKeyStatus, SettingsShowGeneration, SettingsTargetRequest, SettingsWindowHandle,
};
use crate::state::SettingsState;

/// Everything the Settings window shares with the main window.
#[derive(Clone, Copy)]
pub struct SettingsWindowContexts {
    pub settings: Signal<SettingsState>,
    pub show_generation: SettingsShowGeneration,
    pub provider_keys: ProviderKeyStatus,
    pub target: SettingsTargetRequest,
}

impl SettingsWindowContexts {
    /// Reads the contexts the app root provides.
    pub fn from_context() -> Self {
        Self {
            settings: use_context(),
            show_generation: use_context(),
            provider_keys: use_context(),
            target: use_context(),
        }
    }
}

/// Builds (but doesn't yet reveal) the Settings window — hidden, and set to
/// hide rather than close, so it's reused instead of destroyed.
// Captures a Dioxus `Signal` across an `.await`; Dioxus runs futures on a
// single-threaded local executor, so `Send` is never actually required here.
#[allow(clippy::future_not_send)]
pub async fn create_settings_window(contexts: SettingsWindowContexts) -> DesktopContext {
    let dom = VirtualDom::new_with_props(
        SettingsWindowRoot,
        SettingsWindowRootProps {
            saved: contexts.settings,
            show_generation: contexts.show_generation,
            provider_keys: contexts.provider_keys,
            target: contexts.target,
        },
    );
    dioxus::desktop::window()
        .new_window(dom, settings_window_config())
        .await
}

/// Shows the Settings window, creating it first if it doesn't exist yet.
///
/// In release builds it already exists (created once, hidden, at app
/// startup — see `App`), so this just reveals and focuses it. Debug builds
/// skip that eager creation (see `App`'s comment on why), so the first call
/// creates it instead; it's still hidden rather than closed afterward, so a
/// second call just reveals it too.
///
/// `show_generation` fires either way so the window resyncs its in-progress
/// edits from the latest saved values — it doesn't remount when un-hidden,
/// so it wouldn't otherwise notice `settings` changed since it was last
/// shown.
pub fn reveal_or_spawn_settings_window(
    window_handle: SettingsWindowHandle,
    contexts: SettingsWindowContexts,
) {
    contexts.show_generation.0.fire();

    if let Some(existing) = window_handle.0.read().clone() {
        existing.set_visible(true);
        existing.set_focus();
        return;
    }

    let mut window_handle = window_handle;
    spawn(async move {
        let context = create_settings_window(contexts).await;
        context.set_visible(true);
        context.set_focus();
        window_handle.0.set(Some(context));
    });
}
