use dioxus::prelude::*;

use crate::components::TextField;
use crate::state::{
    SettingsState, MAX_EDITOR_FONT_SIZE, MAX_TAB_WIDTH, MIN_EDITOR_FONT_SIZE, MIN_TAB_WIDTH,
};

#[component]
pub(super) fn EditorPage(
    mut draft: Signal<SettingsState>,
    mut editor_font_size_text: Signal<String>,
    mut tab_width_text: Signal<String>,
) -> Element {
    rsx! {
        div { class: "flex max-w-[600px] flex-col gap-[18px]",
            TextField {
                id: "settings-editor-font-size".to_string(),
                label: format!("Editor font size ({MIN_EDITOR_FONT_SIZE}–{MAX_EDITOR_FONT_SIZE} px)"),
                input_type: "number".to_string(),
                extra_class: "max-w-[140px]".to_string(),
                min: Some(MIN_EDITOR_FONT_SIZE.to_string()),
                max: Some(MAX_EDITOR_FONT_SIZE.to_string()),
                value: Some(editor_font_size_text()),
                disabled: false,
                oninput: move |event: FormEvent| {
                    let text = event.value();
                    draft.with_mut(|d| d.set_editor_font_size_from_input(&text));
                    editor_font_size_text.set(text);
                },
            }
            TextField {
                id: "settings-editor-font-family".to_string(),
                label: "Editor font family".to_string(),
                input_type: "text".to_string(),
                extra_class: "max-w-[260px]".to_string(),
                value: Some(draft.read().editor_font_family.clone()),
                disabled: false,
                oninput: move |event: FormEvent| {
                    draft.with_mut(|d| d.set_editor_font_family(&event.value()));
                },
            }
            TextField {
                id: "settings-tab-width".to_string(),
                label: format!("Tab width ({MIN_TAB_WIDTH}–{MAX_TAB_WIDTH} spaces)"),
                input_type: "number".to_string(),
                extra_class: "max-w-[140px]".to_string(),
                min: Some(MIN_TAB_WIDTH.to_string()),
                max: Some(MAX_TAB_WIDTH.to_string()),
                value: Some(tab_width_text()),
                disabled: false,
                oninput: move |event: FormEvent| {
                    let text = event.value();
                    draft.with_mut(|d| d.set_tab_width_from_input(&text));
                    tab_width_text.set(text);
                },
            }
        }
    }
}
