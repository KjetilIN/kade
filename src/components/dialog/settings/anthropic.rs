//! Settings → Providers → Anthropic: saving the API key the agent uses.
//! The key goes straight to the OS keychain from here — never through the
//! settings draft, so it can't end up in `settings.json` — and is never
//! read back into the UI.

use dioxus::prelude::*;

use crate::agent::core::{validate_api_key, ApiKeySource, KadeAgentProvider};
use crate::components::{Button, ButtonVariant, IconEyeOff, IconEyeOpen, INPUT_CLASS, LABEL_CLASS};

const PROVIDER: KadeAgentProvider = KadeAgentProvider::Anthropic;

/// The result of the last Save/Remove, shown under the buttons.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Feedback {
    Done(&'static str),
    Failed(String),
}

const fn status_text(source: ApiKeySource) -> &'static str {
    match source {
        ApiKeySource::Environment => {
            "Using ANTHROPIC_API_KEY from the environment (it overrides a saved key)."
        }
        ApiKeySource::Keychain => "An API key is saved in the system keychain.",
        ApiKeySource::Missing => "No API key yet. Kade's agent needs one to answer questions.",
    }
}

/// Validates and stores a pasted key.
fn save_key(input: &str) -> Result<(), String> {
    let key = validate_api_key(input).map_err(str::to_string)?;
    PROVIDER
        .save_api_key(&key)
        .map_err(|error| format!("Could not save the key: {error}"))
}

/// `key_source` is owned by the settings panel, which also shows it as the
/// sidebar's "configured" dot.
#[component]
pub(super) fn AnthropicPage(mut key_source: Signal<ApiKeySource>) -> Element {
    let mut key_input = use_signal(String::new);
    let mut show_key = use_signal(|| false);
    let mut feedback = use_signal(|| None::<Feedback>);
    let source = key_source();

    rsx! {
        div { class: "flex max-w-[600px] flex-col gap-[18px]",
            p { id: "anthropic-key-status", class: "text-[13px] text-fg-muted", "{status_text(source)}" }
            div { class: "flex flex-col gap-2",
                label { r#for: "anthropic-api-key", class: LABEL_CLASS,
                    if source == ApiKeySource::Keychain { "Replace API key" } else { "API key" }
                }
                div { class: "relative",
                    input {
                        id: "anthropic-api-key",
                        class: "{INPUT_CLASS} pr-10",
                        r#type: if show_key() { "text" } else { "password" },
                        autocomplete: "off",
                        spellcheck: "false",
                        placeholder: "sk-ant-…",
                        value: key_input(),
                        oninput: move |event| {
                            key_input.set(event.value());
                            feedback.set(None);
                        },
                    }
                    button {
                        r#type: "button",
                        class: "absolute right-2.5 top-1/2 -translate-y-1/2 border-none text-fg-faint transition hover:text-fg",
                        aria_label: if show_key() { "Hide API key" } else { "Show API key" },
                        onclick: move |_| show_key.set(!show_key()),
                        if show_key() {
                            IconEyeOff { class: "h-4 w-4" }
                        } else {
                            IconEyeOpen { class: "h-4 w-4" }
                        }
                    }
                }
                p { class: "text-[12px] text-fg-faint",
                    "Create a key at console.anthropic.com. It's stored in your system keychain, not in Kade's settings file."
                }
            }
            div { class: "flex gap-2",
                Button {
                    variant: ButtonVariant::Primary,
                    button_type: "button".to_string(),
                    disabled: false,
                    onclick: move |_| {
                        let result = save_key(&key_input.read());
                        match result {
                            Ok(()) => {
                                key_input.set(String::new());
                                key_source.set(PROVIDER.api_key_source());
                                feedback.set(Some(Feedback::Done("API key saved.")));
                            }
                            Err(message) => feedback.set(Some(Feedback::Failed(message))),
                        }
                    },
                    "Save key"
                }
                Button {
                    variant: ButtonVariant::Secondary,
                    button_type: "button".to_string(),
                    disabled: source != ApiKeySource::Keychain,
                    onclick: move |_| match PROVIDER.delete_api_key() {
                        Ok(()) => {
                            key_source.set(PROVIDER.api_key_source());
                            feedback.set(Some(Feedback::Done("API key removed.")));
                        }
                        Err(error) => feedback.set(Some(Feedback::Failed(format!(
                            "Could not remove the key: {error}"
                        )))),
                    },
                    "Remove key"
                }
            }
            match feedback() {
                Some(Feedback::Done(message)) => rsx! {
                    p { role: "status", class: "text-[12px] text-fg-muted", "{message}" }
                },
                Some(Feedback::Failed(message)) => rsx! {
                    p { role: "alert", class: "text-[12px] text-error", "{message}" }
                },
                None => rsx! {},
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_source_has_its_own_status() {
        let texts = [
            status_text(ApiKeySource::Environment),
            status_text(ApiKeySource::Keychain),
            status_text(ApiKeySource::Missing),
        ];
        assert!(texts[0].contains("ANTHROPIC_API_KEY"));
        assert!(texts[1].contains("keychain"));
        assert!(texts[2].starts_with("No API key"));
    }

    #[test]
    fn an_invalid_key_is_rejected_before_anything_is_stored() {
        assert_eq!(save_key("   "), Err("Paste an API key first.".to_string()));
        assert!(save_key("sk-ant one").is_err());
    }
}
