//! App-wide keyboard shortcuts, dispatched from the root element.

use dioxus::prelude::*;

use crate::components::{DialogKind, DialogState};
use crate::contexts::{ModelPickerRequest, RefreshSchemaRequest};
use crate::state::{HotkeyBindings, HotkeyCommand, HotkeyScope};

/// The global command `event` is bound to, if any.
pub fn global_command(hotkeys: &HotkeyBindings, event: &KeyboardEvent) -> Option<HotkeyCommand> {
    let key = HotkeyBindings::event_key(event.key())?;
    let modifiers = event.modifiers();
    hotkeys.command_for_key(
        HotkeyScope::Global,
        &key,
        modifiers.meta() || modifiers.ctrl(),
        modifiers.shift(),
        modifiers.alt(),
    )
}

/// What the global commands act on.
#[derive(Clone, Copy)]
pub struct GlobalTargets {
    pub dialog: DialogState,
    pub refresh_schema: RefreshSchemaRequest,
    pub model_picker: ModelPickerRequest,
}

/// Runs a global command. `open_settings` shows the Settings window, which
/// needs more than these targets.
pub fn run_global_command(
    command: HotkeyCommand,
    targets: GlobalTargets,
    open_settings: impl FnOnce(),
) {
    let mut dialog = targets.dialog.0;
    match command {
        HotkeyCommand::NewProject => dialog.set(DialogKind::NewProject),
        HotkeyCommand::OpenProject => dialog.set(DialogKind::OpenProject),
        HotkeyCommand::Settings => open_settings(),
        HotkeyCommand::RefreshSchema => targets.refresh_schema.0.fire(),
        HotkeyCommand::SwitchModel => targets.model_picker.0.fire(),
        // Handled by the project page while a statement waits.
        HotkeyCommand::ApproveAgentStatement | HotkeyCommand::RejectAgentStatement => {}
    }
}
