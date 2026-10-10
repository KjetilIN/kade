use dioxus::prelude::*;

/// Shared styling for a labeled form input, also used directly by call sites
/// that need the same look but don't fit `TextField`'s shape (e.g. a field
/// with a trailing icon adornment).
pub const INPUT_CLASS: &str = "w-full rounded-[6px] border border-border bg-bg px-3.5 py-2.5 font-mono text-sm text-fg outline-none transition placeholder:text-fg-faint focus:border-accent-border focus:ring-2 focus:ring-accent/10";
pub const LABEL_CLASS: &str = "text-[12px] font-medium text-fg-muted";

/// A labeled text input. `extra_class` appends to `INPUT_CLASS` (e.g. for a
/// `max-w` constraint); pass `""` for none. `name`/`placeholder`/
/// `autocomplete`/`min`/`max`/`value` are omitted from the rendered input
/// when `None`.
#[component]
pub fn TextField(
    id: String,
    label: String,
    input_type: String,
    extra_class: String,
    #[props(default)] wrapper_class: String,
    name: Option<String>,
    placeholder: Option<String>,
    autocomplete: Option<String>,
    min: Option<String>,
    max: Option<String>,
    value: Option<String>,
    disabled: bool,
    oninput: EventHandler<FormEvent>,
) -> Element {
    rsx! {
        div {
            class: "flex flex-col gap-2 {wrapper_class}",
            label { r#for: "{id}", class: LABEL_CLASS, "{label}" }
            input {
                id: "{id}",
                class: "{INPUT_CLASS} {extra_class}",
                r#type: "{input_type}",
                name,
                placeholder,
                autocomplete,
                min,
                max,
                value,
                disabled,
                oninput: move |event| oninput.call(event),
            }
        }
    }
}
