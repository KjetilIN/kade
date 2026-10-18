//! Settings → Providers → Anthropic. The key is written straight to the OS
//! keychain — it never goes through the settings draft or the window's
//! Save button, and the stored key is never read back into the UI.

use std::time::Duration;

use dioxus::prelude::*;

use crate::agent::core::{validate_api_key, ApiKeySource, KadeAgentProvider};
use crate::components::{
    Button, ButtonVariant, IconCheck, IconEyeOff, IconEyeOpen, IconX, INPUT_CLASS, LABEL_CLASS,
};

const PROVIDER: KadeAgentProvider = KadeAgentProvider::Anthropic;

/// How long a success message stays before it's cleared (it fades over
/// its last second, see `animate-fade-out`).
const SUCCESS_VISIBLE_FOR: Duration = Duration::from_secs(3);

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

/// The status line's dot and text color: hollow for none, green for a
/// saved key, steel blue for the environment override.
const fn status_classes(source: ApiKeySource) -> (&'static str, &'static str) {
    match source {
        ApiKeySource::Missing => ("border border-fg-faint", "text-fg-muted"),
        ApiKeySource::Keychain => ("bg-success", "text-success"),
        ApiKeySource::Environment => ("bg-steel", "text-fg-muted"),
    }
}

const fn field_label(source: ApiKeySource) -> &'static str {
    match source {
        ApiKeySource::Missing => "API key",
        ApiKeySource::Keychain => "Replace API key",
        ApiKeySource::Environment => "Replace API key (fallback)",
    }
}

const fn placeholder(source: ApiKeySource) -> &'static str {
    match source {
        ApiKeySource::Missing => "Paste your Anthropic API key",
        ApiKeySource::Keychain | ApiKeySource::Environment => {
            "Paste a new key to replace the saved one"
        }
    }
}

/// Remove needs a key in the keychain — with the environment override, that
/// is the fallback key, if there is one.
const fn can_remove(source: ApiKeySource, stored: bool) -> bool {
    match source {
        ApiKeySource::Keychain => true,
        ApiKeySource::Environment => stored,
        ApiKeySource::Missing => false,
    }
}

fn save_key(input: &str) -> Result<(), String> {
    let key = validate_api_key(input).map_err(str::to_string)?;
    PROVIDER
        .save_api_key(&key)
        .map_err(|_| "Couldn't save to the system keychain — try again.".to_string())
}

#[component]
pub(super) fn AnthropicPage(mut key_source: Signal<ApiKeySource>) -> Element {
    let mut key_input = use_signal(String::new);
    let mut show_key = use_signal(|| false);
    let mut feedback = use_signal(|| None::<Feedback>);
    let mut feedback_generation = use_signal(|| 0_u64);
    let mut stored = use_signal(|| PROVIDER.has_stored_api_key());
    // Re-checked whenever the source is refreshed (a save, a remove, or
    // the window reopening).
    use_effect(move || {
        key_source();
        stored.set(PROVIDER.has_stored_api_key());
    });

    let mut show_feedback = move |next: Feedback| {
        let generation = *feedback_generation.peek() + 1;
        feedback_generation.set(generation);
        let fades = matches!(next, Feedback::Done(_));
        feedback.set(Some(next));
        if fades {
            spawn(async move {
                tokio::time::sleep(SUCCESS_VISIBLE_FOR).await;
                if feedback_generation() == generation {
                    feedback.set(None);
                }
            });
        }
    };

    let source = key_source();
    let (dot_class, status_class) = status_classes(source);
    let has_input = !key_input.read().trim().is_empty();
    rsx! {
        div { class: "flex max-w-[600px] flex-col gap-[18px]",
            div { class: "flex flex-col gap-1",
                p {
                    id: "anthropic-key-status",
                    class: "flex items-center gap-2 text-[13px] {status_class}",
                    span { class: "h-2 w-2 flex-none rounded-full {dot_class}" }
                    "{status_text(source)}"
                }
                if source == ApiKeySource::Environment {
                    p { class: "pl-4 text-[12px] text-fg-faint",
                        "A key saved below won't be used while this environment variable is set — it's kept as a fallback."
                    }
                }
            }
            div { class: "flex flex-col gap-2",
                label { r#for: "anthropic-api-key", class: LABEL_CLASS, "{field_label(source)}" }
                div { class: "relative",
                    input {
                        id: "anthropic-api-key",
                        class: "{INPUT_CLASS} pr-10",
                        r#type: if show_key() { "text" } else { "password" },
                        autocomplete: "off",
                        spellcheck: "false",
                        placeholder: placeholder(source),
                        value: key_input(),
                        oninput: move |event| {
                            key_input.set(event.value());
                            feedback.set(None);
                        },
                    }
                    button {
                        r#type: "button",
                        class: "absolute right-2.5 top-1/2 -translate-y-1/2 border-none text-fg-faint transition hover:text-fg disabled:cursor-default disabled:opacity-40 disabled:hover:text-fg-faint",
                        disabled: !has_input,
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
                    disabled: !has_input,
                    onclick: move |_| {
                        let result = save_key(&key_input.read());
                        match result {
                            Ok(()) => {
                                key_input.set(String::new());
                                show_key.set(false);
                                key_source.set(PROVIDER.api_key_source());
                                show_feedback(Feedback::Done("API key saved."));
                            }
                            Err(message) => show_feedback(Feedback::Failed(message)),
                        }
                    },
                    "Save key"
                }
                Button {
                    variant: ButtonVariant::Secondary,
                    button_type: "button".to_string(),
                    disabled: !can_remove(source, stored()),
                    onclick: move |_| match PROVIDER.delete_api_key() {
                        Ok(()) => {
                            key_source.set(PROVIDER.api_key_source());
                            show_feedback(Feedback::Done("API key removed."));
                        }
                        Err(_) => show_feedback(Feedback::Failed(
                            "Couldn't remove the key from the system keychain — try again.".to_string(),
                        )),
                    },
                    "Remove key"
                }
            }
            match feedback() {
                Some(Feedback::Done(message)) => rsx! {
                    p {
                        key: "{feedback_generation}",
                        role: "status",
                        class: "animate-fade-out flex items-center gap-1.5 text-[12px] text-success",
                        IconCheck { class: "h-3.5 w-3.5" }
                        "{message}"
                    }
                },
                Some(Feedback::Failed(message)) => rsx! {
                    p { role: "alert", class: "flex items-center gap-1.5 text-[12px] text-error-text",
                        IconX { class: "h-3.5 w-3.5" }
                        "{message}"
                    }
                },
                None => rsx! {},
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCES: [ApiKeySource; 3] = [
        ApiKeySource::Environment,
        ApiKeySource::Keychain,
        ApiKeySource::Missing,
    ];

    #[test]
    fn every_source_has_its_own_status() {
        let texts = SOURCES.map(status_text);
        assert!(texts[0].contains("ANTHROPIC_API_KEY"));
        assert!(texts[1].contains("keychain"));
        assert!(texts[2].starts_with("No API key"));
    }

    #[test]
    fn every_source_has_its_own_dot() {
        let dots = SOURCES.map(|source| status_classes(source).0);
        assert_eq!(dots, ["bg-steel", "bg-success", "border border-fg-faint"]);
    }

    #[test]
    fn the_field_says_what_saving_does() {
        assert_eq!(field_label(ApiKeySource::Missing), "API key");
        assert_eq!(field_label(ApiKeySource::Keychain), "Replace API key");
        assert_eq!(
            field_label(ApiKeySource::Environment),
            "Replace API key (fallback)"
        );
        assert_eq!(
            placeholder(ApiKeySource::Missing),
            "Paste your Anthropic API key"
        );
        assert_eq!(
            placeholder(ApiKeySource::Keychain),
            "Paste a new key to replace the saved one"
        );
    }

    #[test]
    fn remove_needs_a_key_in_the_keychain() {
        assert!(can_remove(ApiKeySource::Keychain, true));
        assert!(can_remove(ApiKeySource::Environment, true));
        assert!(!can_remove(ApiKeySource::Environment, false));
        assert!(!can_remove(ApiKeySource::Missing, false));
    }

    #[test]
    fn an_invalid_key_is_rejected_before_anything_is_stored() {
        assert_eq!(save_key("   "), Err("Paste an API key first.".to_string()));
        assert!(save_key("sk-ant one").is_err());
    }
}
