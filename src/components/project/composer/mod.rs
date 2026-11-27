//! The composer docked under the output: SQL or a message to the agent,
//! shown expanded or as a one-line pill, with the `/model` picker.

mod agent_lock;
mod expanded;
mod keys;
mod minimized;
mod mode_toggle;
mod model_picker;
mod sql_editor;
mod state;

use dioxus::prelude::*;

pub use agent_lock::AgentLock;
pub use state::{InputMode, InputSubmission};

use expanded::ExpandedComposer;
use minimized::MinimizedComposer;
use model_picker::{focus_input_at_end, ModelPicker, AGENT_INPUT_ID};
use state::use_composer;

use crate::agent::models::ModelRef;
use crate::agent::KadeAgentProvider;
use crate::contexts::toast::use_toast;
use crate::contexts::{use_on_trigger, ModelPickerRequest};
use crate::db::schema::SchemaSnapshot;
use crate::sql::autocomplete;
use crate::state::SettingsState;

const STOP_BUTTON_CLASS: &str = "flex items-center justify-center rounded-[6px] border border-accent-border text-error-text transition hover:bg-fg/5";

#[component]
pub fn InputSection(
    on_submit: Option<EventHandler<InputSubmission>>,
    /// Text the schema browser asks to insert (#85).
    insert_request: Signal<Option<String>>,
    /// SQL to replace the composer's text with (an agent module's "Open
    /// in editor").
    open_request: Signal<Option<String>>,
    schema: Option<SchemaSnapshot>,
    /// Applies in Agent mode only.
    #[props(default)]
    agent_lock: AgentLock,
    on_agent_stop: Option<EventHandler<()>>,
    on_open_settings: Option<EventHandler<KadeAgentProvider>>,
) -> Element {
    let on_agent_stop = on_agent_stop.unwrap_or_default();
    let on_open_settings = on_open_settings.unwrap_or_default();
    let composer = use_composer();
    let mut settings = use_context::<Signal<SettingsState>>();
    let mut toast = use_toast();
    let (mut text, mode, expanded, mut picker_open) = (
        composer.text,
        composer.mode,
        composer.expanded,
        composer.picker_open,
    );

    let select_model = move |model: ModelRef| {
        // The picker only offers models whose provider has a key.
        settings.with_mut(|settings| settings.set_selected_model(&model));
        if let Err(error) = settings.read().save() {
            toast.warning(format!("Could not save settings: {error}"));
        }
        text.set(String::new());
        picker_open.set(false);
        focus_input_at_end(AGENT_INPUT_ID);
    };

    // The `SwitchModel` hotkey fires this from the app root's dispatcher.
    use_on_trigger(use_context::<ModelPickerRequest>().0, move || {
        composer.open_model_picker();
    });

    // Clicking a table/column in the schema browser requests an insert.
    let mut insert_request = insert_request;
    use_effect(move || {
        let Some(inserted) = insert_request() else {
            return;
        };
        composer.insert(&inserted);
        insert_request.set(None);
    });
    let mut open_request = open_request;
    use_effect(move || {
        let Some(sql) = open_request() else {
            return;
        };
        composer.open(&sql);
        open_request.set(None);
    });

    let editor_style = settings.read().editor_style();
    let tab_spaces = " ".repeat(usize::from(settings.read().tab_width));
    let selected = settings.read().selected();
    let selected_model = selected.id.clone();
    let in_agent_mode = mode() == InputMode::Agent;
    let locked = in_agent_mode && agent_lock != AgentLock::Open;
    let working = in_agent_mode && matches!(agent_lock, AgentLock::Working { .. });
    let suggestions = if (composer.suggestions_dismissed)() {
        Vec::new()
    } else {
        autocomplete::suggestions(&text(), schema.as_ref())
    };

    rsx! {
        if picker_open() {
            ModelPicker {
                query: text,
                selected,
                on_select: select_model,
                on_close: move |()| composer.close_model_picker(),
                on_open_settings: move |provider| {
                    text.set(String::new());
                    picker_open.set(false);
                    on_open_settings.call(provider);
                },
            }
        }
        form {
            class: "flex flex-shrink-0 flex-col border-t border-border bg-surface p-3",
            onsubmit: move |event| {
                event.prevent_default();
                // Blocked, not queued: nothing is sent while the agent is locked.
                if !locked {
                    composer.submit(on_submit);
                }
            },
            if expanded() {
                ExpandedComposer {
                    composer,
                    selected_model,
                    suggestions,
                    editor_style,
                    tab_spaces,
                    agent_lock,
                    locked,
                    working,
                    on_submit,
                    on_agent_stop,
                    on_open_settings,
                }
            } else {
                MinimizedComposer {
                    composer,
                    selected_model,
                    agent_lock,
                    locked,
                    working,
                    on_submit,
                    on_agent_stop,
                    on_open_settings,
                }
            }
        }
    }
}
