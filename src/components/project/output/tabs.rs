//! The Query / Agent / Diagram tab switcher above the output canvas.

use dioxus::prelude::*;

use super::OutputView;
use crate::agent::transcript::TurnState;
use crate::components::{HexagonMark, IconDiagram, IconGrid, Spinner};

/// The marker on the Agent tab while another tab is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AgentTabMarker {
    Error,
    NeedsApproval,
    Running,
    Unread,
}

/// `unseen` is set when a turn ends while another tab is showing. The
/// turn states are exclusive, so at most one marker shows.
const fn agent_tab_marker(state: &TurnState, unseen: bool) -> Option<AgentTabMarker> {
    match state {
        TurnState::Running { .. } => Some(AgentTabMarker::Running),
        TurnState::AwaitingApproval => Some(AgentTabMarker::NeedsApproval),
        TurnState::Failed if unseen => Some(AgentTabMarker::Error),
        TurnState::Idle if unseen => Some(AgentTabMarker::Unread),
        TurnState::Failed | TurnState::Idle => None,
    }
}

const fn tab_class(active: bool) -> &'static str {
    if active {
        "flex items-center gap-1.5 rounded-[6px] bg-surface px-3 py-1.5 text-xs font-medium text-fg"
    } else {
        "flex items-center gap-1.5 rounded-[6px] px-3 py-1.5 text-xs text-fg-muted transition hover:text-fg"
    }
}

#[component]
pub fn OutputTabs(
    active_view: Signal<OutputView>,
    agent_state: TurnState,
    /// A turn ended while another tab was showing.
    agent_unseen: bool,
) -> Element {
    let current = active_view();
    let marker = if current == OutputView::Agent {
        None
    } else {
        agent_tab_marker(&agent_state, agent_unseen)
    };

    rsx! {
        div {
            id: "view-switcher",
            class: "flex h-[42px] flex-shrink-0 items-center gap-1 border-b border-border px-2",
            button {
                r#type: "button",
                class: tab_class(current == OutputView::Query),
                onclick: move |_| active_view.set(OutputView::Query),
                IconGrid { class: "h-3.5 w-3.5" }
                "Query"
            }
            button {
                r#type: "button",
                class: tab_class(current == OutputView::Agent),
                onclick: move |_| active_view.set(OutputView::Agent),
                HexagonMark { class: "h-3.5 w-3.5" }
                "Agent"
                match marker {
                    Some(AgentTabMarker::Running) => rsx! {
                        Spinner { class: "h-[11px] w-[11px]" }
                    },
                    Some(AgentTabMarker::NeedsApproval | AgentTabMarker::Unread) => rsx! {
                        span { class: "h-1.5 w-1.5 rounded-full bg-accent" }
                    },
                    Some(AgentTabMarker::Error) => rsx! {
                        span { class: "h-1.5 w-1.5 rounded-full bg-error" }
                    },
                    None => rsx! {},
                }
            }
            button {
                r#type: "button",
                class: tab_class(current == OutputView::Diagram),
                onclick: move |_| active_view.set(OutputView::Diagram),
                IconDiagram { class: "h-3.5 w-3.5" }
                "Diagram"
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_tab_marker_follows_the_turn() {
        let running = TurnState::Running {
            action: "Thinking…".into(),
        };
        assert_eq!(
            agent_tab_marker(&running, false),
            Some(AgentTabMarker::Running)
        );
        assert_eq!(
            agent_tab_marker(&TurnState::AwaitingApproval, false),
            Some(AgentTabMarker::NeedsApproval)
        );
        assert_eq!(
            agent_tab_marker(&TurnState::Failed, true),
            Some(AgentTabMarker::Error)
        );
        assert_eq!(
            agent_tab_marker(&TurnState::Idle, true),
            Some(AgentTabMarker::Unread)
        );
        assert_eq!(agent_tab_marker(&TurnState::Idle, false), None);
        assert_eq!(agent_tab_marker(&TurnState::Failed, false), None);
    }

    #[test]
    fn running_and_approval_markers_ignore_unseen() {
        let running = TurnState::Running {
            action: "Thinking…".into(),
        };
        assert_eq!(
            agent_tab_marker(&running, true),
            Some(AgentTabMarker::Running)
        );
        assert_eq!(
            agent_tab_marker(&TurnState::AwaitingApproval, true),
            Some(AgentTabMarker::NeedsApproval)
        );
    }
}
