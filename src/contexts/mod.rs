//! State the app root provides as Dioxus contexts and any component can
//! read: the vault lock, the Settings window, provider key status, and
//! the triggers hotkeys use to reach components below the root.

pub mod toast;
mod trigger;

use std::collections::HashMap;

use dioxus::desktop::DesktopContext;
use dioxus::prelude::*;

pub use trigger::{use_on_trigger, Trigger};

use crate::agent::{KadeAgentProvider, ProviderKeySources};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockState {
    /// Waiting for the user, with why the last attempt didn't unlock.
    Locked(Option<String>),
    Unlocking,
    Unlocked,
}

/// Whether kade has been unlocked this launch.
#[derive(Clone, Copy)]
pub struct VaultLock(pub Signal<LockState>);

/// Where each provider's API key comes from. Shared by both windows: the
/// Settings pages update it on Save/Remove, so the main window's composer
/// reacts without a restart.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ProviderKeyStatus(pub Signal<ProviderKeySources>);

/// Handle to the Settings window, created once (hidden) and reused for the
/// rest of the app's life — see `app::settings_window`. `None` until that
/// creation finishes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SettingsWindowHandle(pub Signal<Option<DesktopContext>>);

/// Fired each time the Settings window is shown (first creation included).
/// The window is never recreated — just hidden/shown — so its own component
/// tree doesn't naturally remount to pick up the latest saved values; it
/// watches this instead and resyncs its in-progress edits whenever it fires.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SettingsShowGeneration(pub Trigger);

/// Where an "Open Settings" action should land in the Settings window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTarget {
    /// Providers → this provider, with the API key field focused.
    ProviderKey(KadeAgentProvider),
}

/// Set just before the Settings window is shown; the window takes it on
/// its next reopen.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SettingsTargetRequest(pub Signal<Option<SettingsTarget>>);

/// Shows the Settings window from outside the root hotkey dispatcher (e.g.
/// an "Open Settings" button on the project page).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct OpenSettingsRequest(pub Trigger);

/// Fired by the `RefreshSchema` hotkey. The schema browser watches it,
/// since refreshing is project-page-scoped.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct RefreshSchemaRequest(pub Trigger);

/// Fired by the `SwitchModel` hotkey. The composer watches it and opens its
/// model picker, since the picker lives with the composer's text.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ModelPickerRequest(pub Trigger);

/// Moving between pages. The app shell owns the routes and provides this,
/// so dialogs and pages can navigate without importing `app`.
#[derive(Clone, Copy, PartialEq)]
pub struct Navigation {
    /// Opens the project with this id.
    pub open_project: Callback<String>,
    /// Goes to the Home page.
    pub go_home: Callback<()>,
}

/// Whether each project's schema browser is open, by project id. Kept at
/// the root so it survives leaving and reopening a project.
#[derive(Clone, Copy)]
pub struct SchemaBrowserOpen(pub Signal<HashMap<String, bool>>);
