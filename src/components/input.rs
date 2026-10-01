use dioxus::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputModel {
    Sql,
    Agent,
}

impl InputModel {
    fn as_str(self) -> &'static str {
        match self {
            Self::Sql => "sql",
            Self::Agent => "agent",
        }
    }

    fn from_str(value: &str) -> Self {
        match value {
            "agent" => Self::Agent,
            _ => Self::Sql,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InputSubmission {
    pub value: String,
    pub model: InputModel,
}

#[component]
pub fn InputSection(on_submit: Option<EventHandler<InputSubmission>>) -> Element {
    let mut input_value = use_signal(String::new);
    let mut model = use_signal(|| InputModel::Sql);

    rsx! {
        form {
            style: "position: relative; flex-shrink: 0; width: 100%; padding: 1rem;",
            onsubmit: move |event| {
                event.prevent_default();

                let value = input_value().trim().to_string();
                if value.is_empty() {
                    return;
                }

                if let Some(handler) = on_submit.as_ref() {
                    handler.call(InputSubmission {
                        value,
                        model: model(),
                    });
                }

                input_value.set(String::new());
            },
            input {
                r#type: "text",
                value: input_value(),
                placeholder: "Ask Kade...",
                class: "w-full rounded-md border border-foreground/20 bg-background px-3.5 py-2.5 text-sm text-foreground outline-none transition placeholder:text-foreground/50 focus:border-foreground/60 focus:ring-2 focus:ring-foreground/10",
                style: "min-width: 20rem; padding-right: 10rem;",
                oninput: move |event| input_value.set(event.value()),
            }
            div {
                style: "position: absolute; right: 1.5rem; bottom: 1.5rem; display: flex; align-items: center; gap: 0.5rem;",
                select {
                    value: model().as_str(),
                    aria_label: "Model",
                    style: "border: 1px solid color-mix(in srgb, var(--color-foreground) 20%, transparent); border-radius: 0.375rem; background: var(--color-background); color: var(--color-foreground); font-size: 0.75rem; outline: none; padding: 0.25rem 0.5rem;",
                    oninput: move |event| model.set(InputModel::from_str(&event.value())),
                    option {
                        value: "sql",
                        "sql"
                    }
                    option {
                        value: "agent",
                        "agent"
                    }
                }
                button {
                    r#type: "submit",
                    aria_label: "Send input",
                    title: "Send",
                    style: "display: flex; align-items: center; justify-content: center; width: 1.75rem; height: 1.75rem; border: 1px solid color-mix(in srgb, var(--color-foreground) 20%, transparent); border-radius: 0.375rem; background: transparent; color: var(--color-foreground); cursor: pointer;",
                    svg {
                        width: "14",
                        height: "14",
                        view_box: "0 0 24 24",
                        fill: "none",
                        stroke: "currentColor",
                        stroke_width: "2",
                        stroke_linecap: "round",
                        stroke_linejoin: "round",
                        path { d: "m22 2-7 20-4-9-9-4Z" }
                        path { d: "M22 2 11 13" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_str_round_trips_through_from_str_for_every_variant() {
        for model in [InputModel::Sql, InputModel::Agent] {
            assert_eq!(InputModel::from_str(model.as_str()), model);
        }
    }

    #[test]
    fn as_str_returns_expected_values() {
        assert_eq!(InputModel::Sql.as_str(), "sql");
        assert_eq!(InputModel::Agent.as_str(), "agent");
    }
}
