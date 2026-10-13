use dioxus::prelude::*;

use crate::components::TextField;
use crate::state::{
    SettingsState, MAX_DEFAULT_ROW_LIMIT, MAX_FONT_SIZE, MAX_QUERY_TIMEOUT_SECS,
    MIN_DEFAULT_ROW_LIMIT, MIN_FONT_SIZE, MIN_QUERY_TIMEOUT_SECS,
};

#[component]
pub(super) fn GeneralPage(
    mut draft: Signal<SettingsState>,
    mut font_text: Signal<String>,
    mut query_timeout_text: Signal<String>,
    mut row_limit_text: Signal<String>,
) -> Element {
    rsx! {
        div { class: "flex max-w-[600px] flex-col gap-[18px]",
            TextField {
                id: "settings-font-size".to_string(),
                label: format!("Font size ({MIN_FONT_SIZE}–{MAX_FONT_SIZE} px)"),
                input_type: "number".to_string(),
                extra_class: "max-w-[140px]".to_string(),
                min: Some(MIN_FONT_SIZE.to_string()),
                max: Some(MAX_FONT_SIZE.to_string()),
                value: Some(font_text()),
                disabled: false,
                oninput: move |event: FormEvent| {
                    let text = event.value();
                    draft.with_mut(|d| d.set_font_size_from_input(&text));
                    font_text.set(text);
                },
            }
            TextField {
                id: "settings-query-timeout".to_string(),
                label: format!(
                    "Query timeout ({MIN_QUERY_TIMEOUT_SECS}–{MAX_QUERY_TIMEOUT_SECS} seconds)",
                ),
                input_type: "number".to_string(),
                extra_class: "max-w-[140px]".to_string(),
                min: Some(MIN_QUERY_TIMEOUT_SECS.to_string()),
                max: Some(MAX_QUERY_TIMEOUT_SECS.to_string()),
                value: Some(query_timeout_text()),
                disabled: false,
                oninput: move |event: FormEvent| {
                    let text = event.value();
                    draft.with_mut(|d| d.set_query_timeout_from_input(&text));
                    query_timeout_text.set(text);
                },
            }
            TextField {
                id: "settings-row-limit".to_string(),
                label: format!(
                    "Default row limit ({MIN_DEFAULT_ROW_LIMIT}–{MAX_DEFAULT_ROW_LIMIT} rows)",
                ),
                input_type: "number".to_string(),
                extra_class: "max-w-[140px]".to_string(),
                min: Some(MIN_DEFAULT_ROW_LIMIT.to_string()),
                max: Some(MAX_DEFAULT_ROW_LIMIT.to_string()),
                value: Some(row_limit_text()),
                disabled: false,
                oninput: move |event: FormEvent| {
                    let text = event.value();
                    draft.with_mut(|d| d.set_default_row_limit_from_input(&text));
                    row_limit_text.set(text);
                },
            }
        }
    }
}
