//! A module's controls: a slider per number param, chips per choice
//! param. A change re-runs the queries that use it (a slider only once
//! it's let go of, not on every step of the drag).

use dioxus::prelude::*;

use crate::agent::a2ui::{format_value, slider_step, Param, ParamValue, ParamValues};
use crate::contexts::a2ui::ModuleHost;

#[component]
pub fn ParamBar(source: String, params: Vec<(String, Param)>, values: ParamValues) -> Element {
    rsx! {
        div { class: "a2ui-params flex flex-wrap gap-x-5 gap-y-2",
            for (name, param) in params {
                match param {
                    Param::Number { label, default, min, max, step } => {
                        let value = match values.get(&name) {
                            Some(ParamValue::Number(value)) => *value,
                            _ => default,
                        };
                        let step = slider_step(&Param::Number { label: label.clone(), default, min, max, step });
                        rsx! {
                            NumberControl { key: "{name}", source: source.clone(), name, label, min, max, step, value }
                        }
                    }
                    Param::Choice { label, default, options } | Param::Column { label, default, options } => {
                        let value = match values.get(&name) {
                            Some(ParamValue::Choice(value)) => value.clone(),
                            _ => default,
                        };
                        rsx! {
                            ChoiceControl { key: "{name}", source: source.clone(), name, label, options, value }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn NumberControl(
    source: String,
    name: String,
    label: String,
    min: f64,
    max: f64,
    step: f64,
    value: f64,
) -> Element {
    let host = use_context::<ModuleHost>();
    // The value under the thumb while it's dragged, before it's applied.
    let mut dragging = use_signal(|| None::<f64>);
    let shown = format_value("", Some(dragging().unwrap_or(value)), None, None, None);
    let id = format!("a2ui-param-{name}");
    rsx! {
        div { class: "a2ui-param flex min-w-[180px] flex-1 flex-col gap-1",
            div { class: "flex items-baseline justify-between gap-2 text-[11px]",
                label { r#for: "{id}", class: "text-fg-muted", "{label}" }
                span { class: "a2ui-param-value font-mono text-fg", "{shown}" }
            }
            input {
                id: "{id}",
                r#type: "range",
                class: "w-full accent-accent",
                min: "{min}",
                max: "{max}",
                step: "{step}",
                value: "{value}",
                oninput: move |event| dragging.set(event.value().parse().ok()),
                onchange: move |event| {
                    dragging.set(None);
                    if let Ok(value) = event.value().parse::<f64>() {
                        host.session.set_value(&source, &name, ParamValue::Number(value));
                    }
                },
            }
        }
    }
}

#[component]
fn ChoiceControl(
    source: String,
    name: String,
    label: String,
    options: Vec<String>,
    value: String,
) -> Element {
    let host = use_context::<ModuleHost>();
    rsx! {
        div { class: "a2ui-param flex flex-col gap-1",
            span { class: "text-[11px] text-fg-muted", "{label}" }
            div { class: "flex flex-wrap gap-1", role: "group", aria_label: "{label}",
                for option in options {
                    {
                        let selected = option == value;
                        let (source, name, picked) = (source.clone(), name.clone(), option.clone());
                        rsx! {
                            button {
                                key: "{option}",
                                r#type: "button",
                                class: if selected { "a2ui-param-option rounded-full border border-accent bg-accent/15 px-2 py-0.5 text-[11px] text-accent" } else { "a2ui-param-option rounded-full border border-border px-2 py-0.5 text-[11px] text-fg-muted transition hover:text-fg" },
                                aria_pressed: "{selected}",
                                onclick: move |_| host.session.set_value(&source, &name, ParamValue::Choice(picked.clone())),
                                "{option}"
                            }
                        }
                    }
                }
            }
        }
    }
}
