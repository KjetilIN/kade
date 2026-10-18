use crate::agent::core::KadeAgentProvider;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    General,
    Appearance,
    ProviderAnthropic,
    ProviderOpenCodeGo,
    ProviderOpenAi,
    ProviderLocal,
    AgentCheckpoints,
    Connections,
    Editor,
    Keymap,
    Advanced,
}

impl Page {
    pub(super) const fn title(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::ProviderAnthropic => "Anthropic",
            Self::ProviderOpenCodeGo => "OpenCode Go",
            Self::ProviderOpenAi => "OpenAI",
            Self::ProviderLocal => "Local / custom",
            Self::AgentCheckpoints => "Checkpoints",
            Self::Connections => "Connections",
            Self::Editor => "Editor",
            Self::Keymap => "Keymap / Hotkeys",
            Self::Advanced => "Advanced",
        }
    }

    pub(super) const fn eyebrow(self) -> &'static str {
        match self {
            Self::ProviderAnthropic
            | Self::ProviderOpenCodeGo
            | Self::ProviderOpenAi
            | Self::ProviderLocal => "PROVIDERS",
            Self::AgentCheckpoints => "AGENT",
            Self::General
            | Self::Appearance
            | Self::Connections
            | Self::Editor
            | Self::Keymap
            | Self::Advanced => "SETTINGS",
        }
    }
}

impl Page {
    /// The agent provider whose key this page manages, if any.
    pub(super) const fn provider(self) -> Option<KadeAgentProvider> {
        match self {
            Self::ProviderAnthropic => Some(KadeAgentProvider::Anthropic),
            Self::ProviderOpenCodeGo => Some(KadeAgentProvider::OpenCodeGo),
            _ => None,
        }
    }

    pub(super) const fn for_provider(provider: KadeAgentProvider) -> Self {
        match provider {
            KadeAgentProvider::Anthropic => Self::ProviderAnthropic,
            KadeAgentProvider::OpenCodeGo => Self::ProviderOpenCodeGo,
        }
    }
}

/// Top-level tree entries: a leaf page, or a group with child pages.
pub(super) struct TreeEntry {
    pub(super) label: &'static str,
    pub(super) page: Option<Page>,
    pub(super) children: &'static [Page],
}

pub(super) const TREE: [TreeEntry; 8] = [
    TreeEntry {
        label: "General",
        page: Some(Page::General),
        children: &[],
    },
    TreeEntry {
        label: "Appearance",
        page: Some(Page::Appearance),
        children: &[],
    },
    TreeEntry {
        label: "Providers",
        page: None,
        children: &[
            Page::ProviderAnthropic,
            Page::ProviderOpenCodeGo,
            Page::ProviderOpenAi,
            Page::ProviderLocal,
        ],
    },
    TreeEntry {
        label: "Agent",
        page: None,
        children: &[Page::AgentCheckpoints],
    },
    TreeEntry {
        label: "Connections",
        page: Some(Page::Connections),
        children: &[],
    },
    TreeEntry {
        label: "Editor",
        page: Some(Page::Editor),
        children: &[],
    },
    TreeEntry {
        label: "Keymap / Hotkeys",
        page: Some(Page::Keymap),
        children: &[],
    },
    TreeEntry {
        label: "Advanced",
        page: Some(Page::Advanced),
        children: &[],
    },
];

pub(super) const fn row_class(selected: bool) -> &'static str {
    if selected {
        "flex w-full items-center gap-2.5 rounded-[6px] bg-accent/12 px-2.5 py-1.5 text-left text-[13px] text-fg"
    } else {
        "flex w-full items-center gap-2.5 rounded-[6px] px-2.5 py-1.5 text-left text-[13px] text-fg-muted transition hover:bg-fg/5"
    }
}
