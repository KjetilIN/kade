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

/// Bumped by the root `onkeydown` dispatcher on `HotkeyCommand::RefreshSchema`.
/// `SchemaBrowser` watches this (same shadow-signal idiom as the SQL editor's
/// `run_query_request`) since the refresh action is project-page-scoped
/// rather than a global dialog toggle like `NewProject`/`OpenProject`/`Settings`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct RefreshSchemaRequest(pub Signal<u64>);
