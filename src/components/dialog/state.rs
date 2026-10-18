use dioxus::desktop::DesktopContext;
use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DialogKind {
    None,
    NewProject,
    OpenProject,
    RenameProject,
}

/// The project the rename dialog targets: `(project id, return_to_open_list)`.
/// When the flag is set, closing the rename dialog goes back to Open Project.
#[derive(Clone, Copy)]
pub struct RenameTarget(pub Signal<Option<(String, bool)>>);

#[derive(Clone, Copy)]
pub struct DialogState(pub Signal<DialogKind>);

pub fn use_dialog() -> DialogState {
    use_context::<DialogState>()
}

/// Handle to the Settings window, created once (hidden) at app startup and
/// reused for the rest of the app's life — see `main.rs`. `None` only for
/// the brief startup window before that creation finishes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SettingsWindowHandle(pub Signal<Option<DesktopContext>>);

/// Bumped each time the Settings window is shown (first creation included).
/// The window is never recreated — just hidden/shown — so its own component
/// tree doesn't naturally remount to pick up the latest saved values; it
/// watches this counter instead and resyncs its in-progress edits whenever
/// it changes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SettingsShowGeneration(pub Signal<u64>);

/// Where an "Open Settings" action should land in the Settings window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTarget {
    /// Providers → this provider, with the API key field focused.
    ProviderKey(crate::agent::core::KadeAgentProvider),
}

/// Set just before the Settings window is shown; the window takes it on
/// its next reopen.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SettingsTargetRequest(pub Signal<Option<SettingsTarget>>);

/// Bumped to show the Settings window from outside the root hotkey
/// dispatcher (e.g. an "Open Settings" button on the project page).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct OpenSettingsRequest(pub Signal<u64>);

/// Where each provider's API key comes from. Shared by both windows: the
/// Settings pages update it on Save/Remove, so the main window's composer
/// reacts without a restart.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ProviderKeyStatus(pub Signal<crate::agent::core::ProviderKeySources>);

/// Bumped by the root `onkeydown` dispatcher on `HotkeyCommand::RefreshSchema`.
/// `SchemaBrowser` watches this rather than getting a dialog toggle like
/// `NewProject`/`OpenProject`/`Settings`, since refreshing is project-page-scoped.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct RefreshSchemaRequest(pub Signal<u64>);

/// Bumped by the root `onkeydown` dispatcher on `HotkeyCommand::SwitchModel`.
/// The composer watches this (same pattern as `RefreshSchemaRequest`) and
/// opens its model picker, since the picker lives with the composer's text.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ModelPickerRequest(pub Signal<u64>);
