//! `~/.kade/settings.json`: the user's preferences, edited in the Settings
//! window.

mod appearance;
mod limits;

use std::path::Path;

pub use appearance::{AccentColor, ThemeMode};
pub use limits::*;

use super::storage::{self, LoadFailure};
use super::HotkeyBindings;
use crate::agent::models::ModelRef;
use crate::agent::provider::catalog::{find_model, DEFAULT_MODEL_ID};
use crate::agent::KadeAgentProvider;

const FILENAME: &str = "settings.json";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SettingsState {
    pub font_size: u8,
    pub accent: AccentColor,
    pub theme: ThemeMode,
    /// Query editor font size — distinct from `font_size` (the general UI
    /// font size) so the editor can be tuned independently.
    pub editor_font_size: u8,
    pub editor_font_family: String,
    pub tab_width: u8,
    /// Max seconds a query may run before it's cancelled.
    pub query_timeout_secs: u16,
    /// Max rows rendered for a new query result. Changing it doesn't
    /// retroactively repaginate an already-displayed result.
    pub default_row_limit: u32,
    pub hotkeys: HotkeyBindings,
    /// Id of the agent model picked via `/model`. It may be a model only the
    /// provider's live list knows (#206), so it's paired with the provider.
    pub selected_model: String,
    /// `selected_model`'s provider, saved as its slug
    /// (`KadeAgentProvider::slug`). Settings saved before it existed get it
    /// from the catalog on load, so a missing or unknown slug reads as
    /// `None` rather than the default provider.
    #[serde(default, with = "provider_slug")]
    pub selected_provider: Option<KadeAgentProvider>,
    /// Whether a finished turn's tool calls fold into one "N steps" line.
    /// Off by default: they stay listed one by one.
    pub collapse_tool_calls: bool,
    /// Whether the agent's statements that write (INSERT/UPDATE/DELETE/DDL)
    /// run without asking. Off by default: each one waits for the user to
    /// approve it in a dialog (#127, #128).
    pub allow_agent_destructive_queries: bool,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            font_size: DEFAULT_FONT_SIZE,
            accent: AccentColor::default(),
            theme: ThemeMode::default(),
            editor_font_size: DEFAULT_EDITOR_FONT_SIZE,
            editor_font_family: DEFAULT_EDITOR_FONT_FAMILY.to_string(),
            tab_width: DEFAULT_TAB_WIDTH,
            query_timeout_secs: DEFAULT_QUERY_TIMEOUT_SECS,
            default_row_limit: DEFAULT_DEFAULT_ROW_LIMIT,
            hotkeys: HotkeyBindings::default(),
            selected_model: DEFAULT_MODEL_ID.to_string(),
            selected_provider: Some(KadeAgentProvider::Anthropic),
            collapse_tool_calls: false,
            allow_agent_destructive_queries: false,
        }
    }
}

impl SettingsState {
    /// Loads `~/.kade/settings.json`. A missing file gives defaults silently;
    /// a corrupt one gives defaults plus a failure, leaving the file untouched.
    pub fn load() -> (Self, Option<LoadFailure>) {
        Self::load_from(&storage::base_dir())
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&storage::base_dir())
    }

    fn load_from(base: &Path) -> (Self, Option<LoadFailure>) {
        let (mut settings, failure): (Self, _) = storage::load_from(&base.join(FILENAME));
        settings.normalize_selected_model();
        (settings, failure)
    }

    fn save_to(&self, base: &Path) -> std::io::Result<()> {
        storage::save_file_in(base, FILENAME, self)
    }

    /// Applies text typed into the font size field. Unparseable input is
    /// ignored (the field keeps its last valid value); valid input is clamped.
    pub fn set_font_size_from_input(&mut self, input: &str) {
        if let Some(size) = parse_clamped(input, MIN_FONT_SIZE, MAX_FONT_SIZE) {
            self.font_size = size;
        }
    }

    pub const fn set_accent(&mut self, accent: AccentColor) {
        self.accent = accent;
    }

    /// The model picked via `/model`, with its provider.
    pub fn selected(&self) -> ModelRef {
        self.selected_provider.map_or_else(
            || ModelRef::new(KadeAgentProvider::Anthropic, DEFAULT_MODEL_ID),
            |provider| ModelRef::new(provider, self.selected_model.clone()),
        )
    }

    pub fn set_selected_model(&mut self, model: &ModelRef) {
        self.selected_model.clone_from(&model.id);
        self.selected_provider = Some(model.provider);
    }

    /// Fills in the provider of a selection saved before it was stored, from
    /// the catalog. A selection that can't be placed (unknown provider, or an
    /// id the catalog doesn't know and no provider) goes back to the default.
    /// A live-only id with a known provider is kept as is.
    fn normalize_selected_model(&mut self) {
        let provider = self.selected_provider.or_else(|| {
            let (provider, _) = find_model(&self.selected_model)?;
            KadeAgentProvider::from_catalog_name(provider.name)
        });
        match provider {
            Some(provider) if !self.selected_model.trim().is_empty() => {
                self.selected_provider = Some(provider);
            }
            _ => {
                let default = Self::default();
                self.selected_model = default.selected_model;
                self.selected_provider = default.selected_provider;
            }
        }
    }

    pub const fn set_theme(&mut self, theme: ThemeMode) {
        self.theme = theme;
    }

    /// Mirrors `set_font_size_from_input`, for the editor's own font size.
    pub fn set_editor_font_size_from_input(&mut self, input: &str) {
        if let Some(size) = parse_clamped(input, MIN_EDITOR_FONT_SIZE, MAX_EDITOR_FONT_SIZE) {
            self.editor_font_size = size;
        }
    }

    pub fn set_editor_font_family(&mut self, family: &str) {
        self.editor_font_family = family.to_string();
    }

    /// Unparseable/out-of-range input is ignored, same as the font-size
    /// fields above.
    pub fn set_tab_width_from_input(&mut self, input: &str) {
        if let Some(width) = parse_clamped(input, MIN_TAB_WIDTH, MAX_TAB_WIDTH) {
            self.tab_width = width;
        }
    }

    /// Unparseable/out-of-range input is ignored, same as the other numeric
    /// settings fields.
    pub fn set_query_timeout_from_input(&mut self, input: &str) {
        if let Some(secs) = parse_clamped(input, MIN_QUERY_TIMEOUT_SECS, MAX_QUERY_TIMEOUT_SECS) {
            self.query_timeout_secs = secs;
        }
    }

    pub const fn query_timeout(&self) -> std::time::Duration {
        // `as` is lossless here (u16 -> u64); `u64::from` isn't `const fn`
        // for this pair, so the cast is kept instead of dropping `const`.
        std::time::Duration::from_secs(self.query_timeout_secs as u64)
    }

    /// Unparseable/out-of-range input is ignored, same as the other numeric
    /// settings fields.
    pub fn set_default_row_limit_from_input(&mut self, input: &str) {
        if let Some(limit) = parse_clamped(input, MIN_DEFAULT_ROW_LIMIT, MAX_DEFAULT_ROW_LIMIT) {
            self.default_row_limit = limit;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::fs;

    use super::*;

    /// A fresh `~/.kade` that's deleted when the guard drops.
    fn temp_base() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join(".kade");
        (dir, base)
    }

    #[test]
    fn first_run_returns_defaults_without_failure() {
        let (_dir, base) = temp_base();
        let (settings, failure) = SettingsState::load_from(&base);
        assert_eq!(settings, SettingsState::default());
        assert_eq!(settings.font_size, DEFAULT_FONT_SIZE);
        assert_eq!(settings.accent, AccentColor::Amber);
        assert_eq!(settings.theme, ThemeMode::Dark);
        assert_eq!(failure, None);
    }

    #[test]
    fn save_then_load_round_trips() {
        let (_dir, base) = temp_base();
        let mut settings = SettingsState {
            font_size: 18,
            accent: AccentColor::Steel,
            theme: ThemeMode::Light,
            allow_agent_destructive_queries: true,
            ..SettingsState::default()
        };
        settings.hotkeys.set_binding(
            super::super::keymap::HotkeyCommand::RefreshSchema,
            "CmdOrCtrl+Shift+R".to_string(),
        );
        settings.set_selected_model(&ModelRef::new(KadeAgentProvider::OpenAi, "gpt-7-nova"));
        settings.save_to(&base).unwrap();

        let (loaded, failure) = SettingsState::load_from(&base);

        assert_eq!(failure, None);
        assert_eq!(loaded, settings);
        assert!(base.join(FILENAME).is_file());
    }

    #[test]
    fn settings_saved_before_a_field_existed_load_its_default() {
        let (_dir, base) = temp_base();
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join(FILENAME), r#"{ "font_size": 16 }"#).unwrap();

        let (settings, failure) = SettingsState::load_from(&base);

        assert_eq!(failure, None);
        assert_eq!(settings.font_size, 16);
        assert!(!settings.collapse_tool_calls);
        assert!(!settings.allow_agent_destructive_queries);
    }

    #[test]
    fn corrupt_file_falls_back_to_defaults_and_is_left_untouched() {
        let (_dir, base) = temp_base();
        fs::create_dir_all(&base).unwrap();
        let path = base.join(FILENAME);
        fs::write(&path, "{ nope").unwrap();

        let (settings, failure) = SettingsState::load_from(&base);

        assert_eq!(settings, SettingsState::default());
        assert_eq!(failure.expect("expected failure").path, path);
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ nope");
    }

    #[test]
    fn empty_file_is_reported_as_failure() {
        let (_dir, base) = temp_base();
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join(FILENAME), "").unwrap();

        let (settings, failure) = SettingsState::load_from(&base);

        assert_eq!(settings, SettingsState::default());
        assert!(failure.is_some());
    }

    #[test]
    fn missing_fields_use_defaults() {
        let (_dir, base) = temp_base();
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join(FILENAME), r#"{"font_size":16}"#).unwrap();

        let (settings, failure) = SettingsState::load_from(&base);

        assert_eq!(failure, None);
        assert_eq!(settings.font_size, 16);
        assert_eq!(settings.accent, AccentColor::default());
        assert_eq!(settings.theme, ThemeMode::Dark);
        assert_eq!(settings.hotkeys, HotkeyBindings::default());
        assert_eq!(settings.selected_model, DEFAULT_MODEL_ID);
    }

    #[test]
    fn unselectable_saved_model_falls_back_to_default() {
        let (_dir, base) = temp_base();
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join(FILENAME), r#"{"selected_model":"gpt-5"}"#).unwrap();

        let (settings, failure) = SettingsState::load_from(&base);

        assert_eq!(failure, None);
        assert_eq!(settings.selected_model, DEFAULT_MODEL_ID);
    }

    #[test]
    fn a_selection_saved_without_its_provider_gets_it_from_the_catalog() {
        let (_dir, base) = temp_base();
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join(FILENAME), r#"{"selected_model":"kimi-k3"}"#).unwrap();

        let (settings, _) = SettingsState::load_from(&base);

        assert_eq!(
            settings.selected(),
            ModelRef::new(KadeAgentProvider::OpenCodeGo, "kimi-k3")
        );
    }

    #[test]
    fn a_live_only_model_survives_loading() {
        let (_dir, base) = temp_base();
        fs::create_dir_all(&base).unwrap();
        fs::write(
            base.join(FILENAME),
            r#"{"selected_model":"gpt-7-nova","selected_provider":"openai"}"#,
        )
        .unwrap();

        let (settings, _) = SettingsState::load_from(&base);

        assert_eq!(
            settings.selected(),
            ModelRef::new(KadeAgentProvider::OpenAi, "gpt-7-nova")
        );
    }

    #[test]
    fn an_unknown_provider_falls_back_to_the_default() {
        let (_dir, base) = temp_base();
        fs::create_dir_all(&base).unwrap();
        fs::write(
            base.join(FILENAME),
            r#"{"selected_model":"llama-9","selected_provider":"someday"}"#,
        )
        .unwrap();

        let (settings, _) = SettingsState::load_from(&base);

        assert_eq!(settings.selected(), SettingsState::default().selected());
        assert_eq!(settings.selected_model, DEFAULT_MODEL_ID);
    }

    #[test]
    fn the_same_id_on_two_providers_stays_two_selections() {
        let mut settings = SettingsState::default();
        settings.set_selected_model(&ModelRef::new(KadeAgentProvider::OpenCodeGo, "gpt-6-luna"));
        assert_eq!(settings.selected().provider, KadeAgentProvider::OpenCodeGo);
        settings.set_selected_model(&ModelRef::new(KadeAgentProvider::OpenAi, "gpt-6-luna"));
        assert_eq!(settings.selected().provider, KadeAgentProvider::OpenAi);
    }

    #[test]
    fn font_size_input_is_parsed_and_clamped() {
        let mut settings = SettingsState::default();
        settings.set_font_size_from_input(" 18 ");
        assert_eq!(settings.font_size, 18);
        settings.set_font_size_from_input("3");
        assert_eq!(settings.font_size, MIN_FONT_SIZE);
        settings.set_font_size_from_input("500");
        assert_eq!(settings.font_size, MAX_FONT_SIZE);
    }

    #[test]
    fn invalid_font_size_input_keeps_previous_value() {
        let mut settings = SettingsState::default();
        settings.set_font_size_from_input("17");
        for bad in ["", "abc", "-", "1.5"] {
            settings.set_font_size_from_input(bad);
            assert_eq!(settings.font_size, 17, "{bad:?}");
        }
    }

    #[test]
    fn editor_font_size_input_is_parsed_and_clamped() {
        let mut settings = SettingsState::default();
        settings.set_editor_font_size_from_input(" 20 ");
        assert_eq!(settings.editor_font_size, 20);
        settings.set_editor_font_size_from_input("1");
        assert_eq!(settings.editor_font_size, MIN_EDITOR_FONT_SIZE);
        settings.set_editor_font_size_from_input("999");
        assert_eq!(settings.editor_font_size, MAX_EDITOR_FONT_SIZE);
    }

    #[test]
    fn invalid_editor_font_size_input_keeps_previous_value() {
        let mut settings = SettingsState::default();
        settings.set_editor_font_size_from_input("16");
        for bad in ["", "abc", "-", "1.5"] {
            settings.set_editor_font_size_from_input(bad);
            assert_eq!(settings.editor_font_size, 16, "{bad:?}");
        }
    }

    #[test]
    fn set_editor_font_family_updates_the_field() {
        let mut settings = SettingsState::default();
        settings.set_editor_font_family("Fira Code");
        assert_eq!(settings.editor_font_family, "Fira Code");
    }

    #[test]
    fn tab_width_input_is_parsed_and_clamped() {
        let mut settings = SettingsState::default();
        settings.set_tab_width_from_input(" 2 ");
        assert_eq!(settings.tab_width, 2);
        settings.set_tab_width_from_input("0");
        assert_eq!(settings.tab_width, MIN_TAB_WIDTH);
        settings.set_tab_width_from_input("99");
        assert_eq!(settings.tab_width, MAX_TAB_WIDTH);
    }

    #[test]
    fn invalid_tab_width_input_keeps_previous_value() {
        let mut settings = SettingsState::default();
        settings.set_tab_width_from_input("2");
        for bad in ["", "abc", "-", "1.5"] {
            settings.set_tab_width_from_input(bad);
            assert_eq!(settings.tab_width, 2, "{bad:?}");
        }
    }

    #[test]
    fn query_timeout_input_is_parsed_and_clamped() {
        let mut settings = SettingsState::default();
        settings.set_query_timeout_from_input(" 60 ");
        assert_eq!(settings.query_timeout_secs, 60);
        settings.set_query_timeout_from_input("0");
        assert_eq!(settings.query_timeout_secs, MIN_QUERY_TIMEOUT_SECS);
        settings.set_query_timeout_from_input("99999");
        assert_eq!(settings.query_timeout_secs, MAX_QUERY_TIMEOUT_SECS);
    }

    #[test]
    fn invalid_query_timeout_input_keeps_previous_value() {
        let mut settings = SettingsState::default();
        settings.set_query_timeout_from_input("45");
        for bad in ["", "abc", "-", "1.5"] {
            settings.set_query_timeout_from_input(bad);
            assert_eq!(settings.query_timeout_secs, 45, "{bad:?}");
        }
    }

    #[test]
    fn query_timeout_converts_seconds_to_a_duration() {
        let mut settings = SettingsState::default();
        settings.set_query_timeout_from_input("12");
        assert_eq!(settings.query_timeout(), std::time::Duration::from_secs(12));
    }

    #[test]
    fn default_row_limit_input_is_parsed_and_clamped() {
        let mut settings = SettingsState::default();
        settings.set_default_row_limit_from_input(" 500 ");
        assert_eq!(settings.default_row_limit, 500);
        settings.set_default_row_limit_from_input("0");
        assert_eq!(settings.default_row_limit, MIN_DEFAULT_ROW_LIMIT);
        settings.set_default_row_limit_from_input("999999999");
        assert_eq!(settings.default_row_limit, MAX_DEFAULT_ROW_LIMIT);
    }

    #[test]
    fn invalid_default_row_limit_input_keeps_previous_value() {
        let mut settings = SettingsState::default();
        settings.set_default_row_limit_from_input("250");
        for bad in ["", "abc", "-", "1.5"] {
            settings.set_default_row_limit_from_input(bad);
            assert_eq!(settings.default_row_limit, 250, "{bad:?}");
        }
    }

    #[test]
    fn the_provider_is_saved_as_its_slug() {
        let mut settings = SettingsState::default();
        settings.set_selected_model(&ModelRef::new(KadeAgentProvider::OpenCodeGo, "kimi-k3"));
        let json = serde_json::to_value(&settings).unwrap();
        assert_eq!(json["selected_provider"], "opencode-go");
        assert_eq!(json["selected_model"], "kimi-k3");
    }

    #[test]
    fn a_settings_file_in_todays_format_loads_unchanged() {
        let (_dir, base) = temp_base();
        fs::create_dir_all(&base).unwrap();
        fs::write(
            base.join(FILENAME),
            r#"{
                "font_size": 15,
                "accent": "Green",
                "theme": "Light",
                "editor_font_size": 13,
                "editor_font_family": "Fira Code",
                "tab_width": 2,
                "query_timeout_secs": 45,
                "default_row_limit": 200,
                "selected_model": "gpt-6-sol",
                "selected_provider": "openai",
                "collapse_tool_calls": true,
                "allow_agent_destructive_queries": true
            }"#,
        )
        .unwrap();

        let (settings, failure) = SettingsState::load_from(&base);

        assert_eq!(failure, None);
        assert_eq!(settings.font_size, 15);
        assert_eq!(settings.accent, AccentColor::Green);
        assert_eq!(settings.theme, ThemeMode::Light);
        assert_eq!(settings.editor_font_family, "Fira Code");
        assert_eq!(settings.tab_width, 2);
        assert_eq!(settings.query_timeout_secs, 45);
        assert_eq!(settings.default_row_limit, 200);
        assert_eq!(
            settings.selected(),
            ModelRef::new(KadeAgentProvider::OpenAi, "gpt-6-sol")
        );
        assert!(settings.collapse_tool_calls);
        assert!(settings.allow_agent_destructive_queries);
    }

    #[test]
    fn an_empty_provider_slug_is_filled_in_from_the_catalog() {
        let (_dir, base) = temp_base();
        fs::create_dir_all(&base).unwrap();
        fs::write(
            base.join(FILENAME),
            r#"{"selected_model":"glm-5.3","selected_provider":""}"#,
        )
        .unwrap();

        let (settings, _) = SettingsState::load_from(&base);

        assert_eq!(
            settings.selected_provider,
            Some(KadeAgentProvider::OpenCodeGo)
        );
    }
}

/// (De)serializes the selected provider as its slug, so settings files keep
/// the shape they had when it was a plain string: an empty or unknown slug
/// reads as `None`, and `None` is written as `""`.
mod provider_slug {
    use serde::{Deserialize, Deserializer, Serializer};

    use crate::agent::KadeAgentProvider;

    // serde's `with` hands the field over by reference.
    #[allow(clippy::ref_option, clippy::trivially_copy_pass_by_ref)]
    pub fn serialize<S: Serializer>(
        provider: &Option<KadeAgentProvider>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(provider.map_or("", KadeAgentProvider::slug))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<KadeAgentProvider>, D::Error> {
        let slug = String::deserialize(deserializer)?;
        Ok(KadeAgentProvider::from_slug(&slug))
    }
}
