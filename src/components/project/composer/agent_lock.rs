//! Why the agent input can't take a message right now, and what shows in
//! its place.

use dioxus::prelude::*;

use crate::agent::message::NoticeTier;
use crate::agent::transcript::TurnState;
use crate::agent::{missing_key_message, KadeAgentProvider};
use crate::components::project::transcript::notice_icon;
use crate::components::{Button, ButtonVariant, Spinner};

/// SQL mode is never locked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum AgentLock {
    #[default]
    Open,
    /// A turn is running; `action` is what it's doing.
    Working {
        action: String,
    },
    AwaitingApproval,
    /// The selected model's provider has no API key, so a message could
    /// only fail.
    MissingKey(KadeAgentProvider),
}

impl AgentLock {
    /// `missing_key` is the selected model's provider when it has no key.
    pub fn new(state: &TurnState, missing_key: Option<KadeAgentProvider>) -> Self {
        match state {
            TurnState::Running { action } => Self::Working {
                action: action.clone(),
            },
            TurnState::AwaitingApproval => Self::AwaitingApproval,
            TurnState::Idle | TurnState::Failed => missing_key.map_or(Self::Open, Self::MissingKey),
        }
    }

    /// The line explaining the lock.
    pub fn message(&self) -> String {
        match self {
            Self::Working { .. } => {
                "Agent is working — new messages are disabled until it finishes".to_string()
            }
            Self::AwaitingApproval => "Waiting on your approval above".to_string(),
            Self::MissingKey(provider) => missing_key_message(*provider),
            Self::Open => String::new(),
        }
    }
}

/// What replaces the agent input while it's locked. `compact` is the
/// minimized pill's one-line version.
#[component]
pub fn AgentLockNotice(
    lock: AgentLock,
    compact: bool,
    on_open_settings: EventHandler<KadeAgentProvider>,
) -> Element {
    let message = lock.message();
    match lock {
        AgentLock::Open => rsx! {},
        AgentLock::MissingKey(provider) => rsx! {
            div {
                id: "agent-missing-key",
                role: "alert",
                class: if compact { "flex min-w-0 flex-1 items-center gap-2 text-xs text-fg" } else { "flex items-center gap-2.5 rounded-lg border border-error-border px-3 py-2 text-[13px] text-fg" },
                {notice_icon(NoticeTier::Alert)}
                span { class: "min-w-0 flex-1 truncate", "{message}" }
                Button {
                    variant: ButtonVariant::Primary,
                    button_type: "button",
                    disabled: false,
                    small: true,
                    onclick: move |_| on_open_settings.call(provider),
                    "Open Settings"
                }
            }
        },
        AgentLock::Working { action } => rsx! {
            div {
                id: "agent-working",
                role: "status",
                class: if compact { "flex min-w-0 flex-1 items-center gap-2 text-xs" } else { "flex items-center gap-2.5 pr-9" },
                Spinner { class: "h-3.5 w-3.5" }
                if compact {
                    span { class: "animate-shimmer truncate", "{action}" }
                } else {
                    div { class: "flex min-w-0 flex-col",
                        span { class: "animate-shimmer w-fit text-[13px]", "{action}" }
                        span { class: "truncate text-xs text-fg-faint", "{message}" }
                    }
                }
            }
        },
        AgentLock::AwaitingApproval => rsx! {
            div {
                id: "agent-awaiting-approval",
                role: "status",
                class: if compact { "flex min-w-0 flex-1 items-center gap-2 text-xs text-fg-muted" } else { "flex items-center gap-2.5 py-1 text-[13px] text-fg-muted" },
                span { class: "h-2 w-2 flex-none rounded-full bg-accent" }
                span { class: "truncate", "{message}" }
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_lock_follows_the_turn_and_the_key() {
        let running = TurnState::Running {
            action: "Running read_schema…".into(),
        };
        assert_eq!(
            AgentLock::new(&running, Some(KadeAgentProvider::Anthropic)),
            AgentLock::Working {
                action: "Running read_schema…".into()
            }
        );
        assert_eq!(
            AgentLock::new(&TurnState::AwaitingApproval, None),
            AgentLock::AwaitingApproval
        );
        let go = KadeAgentProvider::OpenCodeGo;
        assert_eq!(
            AgentLock::new(&TurnState::Idle, Some(go)),
            AgentLock::MissingKey(go)
        );
        assert_eq!(
            AgentLock::new(&TurnState::Failed, Some(go)),
            AgentLock::MissingKey(go)
        );
        assert_eq!(AgentLock::new(&TurnState::Idle, None), AgentLock::Open);
        assert_eq!(AgentLock::new(&TurnState::Failed, None), AgentLock::Open);
        assert_eq!(
            AgentLock::MissingKey(go).message(),
            "No OpenCode Go API key yet — add one to use Agent mode."
        );
    }

    #[test]
    fn each_lock_explains_itself() {
        assert!(AgentLock::Working { action: "x".into() }
            .message()
            .starts_with("Agent is working"));
        assert_eq!(
            AgentLock::AwaitingApproval.message(),
            "Waiting on your approval above"
        );
        assert_eq!(AgentLock::Open.message(), "");
    }
}
