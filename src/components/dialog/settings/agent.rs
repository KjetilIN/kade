use dioxus::prelude::*;

use crate::components::Toggle;
use crate::state::SettingsState;

#[component]
pub(super) fn AgentPage(mut draft: Signal<SettingsState>) -> Element {
    rsx! {
        div { class: "flex max-w-[600px] flex-col gap-[18px]",
            Toggle {
                id: "settings-collapse-tool-calls".to_string(),
                label: "Collapse tool calls when a turn finishes".to_string(),
                description: "When on, a finished answer's tool calls fold into a single \"N steps\" line you can click to expand. When off, they stay listed one by one."
                    .to_string(),
                checked: draft.read().collapse_tool_calls,
                onchange: move |value| draft.with_mut(|d| d.collapse_tool_calls = value),
            }
        }
    }
}
