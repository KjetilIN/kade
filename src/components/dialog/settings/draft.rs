//! The Settings window's in-memory edits; only written to the saved
//! settings (and disk) on Save.

use dioxus::prelude::*;

use crate::state::SettingsState;

/// The window is never recreated once shown, so these don't get a fresh
/// `use_signal` initializer each time it reopens — `reset` resyncs them
/// from the saved settings on every reopen instead.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SettingsDraft {
    pub draft: Signal<SettingsState>,
    /// The numeric fields as typed, so an unfinished number can sit in the
    /// field without being applied.
    pub font_text: Signal<String>,
    pub query_timeout_text: Signal<String>,
    pub row_limit_text: Signal<String>,
    pub editor_font_size_text: Signal<String>,
    pub tab_width_text: Signal<String>,
}

pub fn use_settings_draft(saved: Signal<SettingsState>) -> SettingsDraft {
    SettingsDraft {
        draft: use_signal(|| saved.read().clone()),
        font_text: use_signal(|| saved.read().font_size.to_string()),
        query_timeout_text: use_signal(|| saved.read().query_timeout_secs.to_string()),
        row_limit_text: use_signal(|| saved.read().default_row_limit.to_string()),
        editor_font_size_text: use_signal(|| saved.read().editor_font_size.to_string()),
        tab_width_text: use_signal(|| saved.read().tab_width.to_string()),
    }
}

impl SettingsDraft {
    /// Starts over from `current`, dropping unsaved edits.
    pub fn reset(mut self, current: SettingsState) {
        self.font_text.set(current.font_size.to_string());
        self.query_timeout_text
            .set(current.query_timeout_secs.to_string());
        self.row_limit_text
            .set(current.default_row_limit.to_string());
        self.editor_font_size_text
            .set(current.editor_font_size.to_string());
        self.tab_width_text.set(current.tab_width.to_string());
        self.draft.set(current);
    }

    /// The edits to save over `saved`. The model is picked from the
    /// composer's `/model` picker, not edited here, so `saved`'s is kept
    /// rather than the possibly stale copy in the draft.
    pub fn to_save(self, saved: &SettingsState) -> SettingsState {
        let mut next = self.draft.read().clone();
        next.selected_model.clone_from(&saved.selected_model);
        next.selected_provider.clone_from(&saved.selected_provider);
        next
    }
}
