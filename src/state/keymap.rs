use dioxus::prelude::Key;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyCommand {
    NewProject,
    OpenProject,
    Settings,
    RefreshSchema,
    SwitchModel,
    ApproveAgentStatement,
    RejectAgentStatement,
}

/// Where a shortcut is listened for. Shortcuts in different scopes may
/// share a binding: while the agent's approval dialog is open it takes the
/// key first, so ⌘N rejects there and opens a new project everywhere else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyScope {
    /// The app-wide dispatcher on the root element.
    Global,
    /// Only while the agent statement approval dialog is open.
    AgentApproval,
}

impl HotkeyCommand {
    pub const ALL: [Self; 7] = [
        Self::NewProject,
        Self::OpenProject,
        Self::Settings,
        Self::RefreshSchema,
        Self::SwitchModel,
        Self::ApproveAgentStatement,
        Self::RejectAgentStatement,
    ];

    pub const fn scope(self) -> HotkeyScope {
        match self {
            Self::NewProject
            | Self::OpenProject
            | Self::Settings
            | Self::RefreshSchema
            | Self::SwitchModel => HotkeyScope::Global,
            Self::ApproveAgentStatement | Self::RejectAgentStatement => HotkeyScope::AgentApproval,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::NewProject => "New project",
            Self::OpenProject => "Open project",
            Self::Settings => "Settings",
            Self::RefreshSchema => "Refresh schema",
            Self::SwitchModel => "Switch model",
            Self::ApproveAgentStatement => "Approve agent statement",
            Self::RejectAgentStatement => "Reject agent statement",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct HotkeyBindings {
    new_project: String,
    open_project: String,
    settings: String,
    refresh_schema: String,
    switch_model: String,
    approve_agent_statement: String,
    reject_agent_statement: String,
}

impl Default for HotkeyBindings {
    fn default() -> Self {
        Self {
            new_project: "CmdOrCtrl+N".to_string(),
            open_project: "CmdOrCtrl+O".to_string(),
            settings: "CmdOrCtrl+,".to_string(),
            refresh_schema: "CmdOrCtrl+R".to_string(),
            switch_model: "CmdOrCtrl+M".to_string(),
            approve_agent_statement: "CmdOrCtrl+Y".to_string(),
            reject_agent_statement: "CmdOrCtrl+N".to_string(),
        }
    }
}

impl HotkeyBindings {
    pub fn binding(&self, command: HotkeyCommand) -> &str {
        match command {
            HotkeyCommand::NewProject => &self.new_project,
            HotkeyCommand::OpenProject => &self.open_project,
            HotkeyCommand::Settings => &self.settings,
            HotkeyCommand::RefreshSchema => &self.refresh_schema,
            HotkeyCommand::SwitchModel => &self.switch_model,
            HotkeyCommand::ApproveAgentStatement => &self.approve_agent_statement,
            HotkeyCommand::RejectAgentStatement => &self.reject_agent_statement,
        }
    }

    pub fn set_binding(&mut self, command: HotkeyCommand, binding: String) {
        match command {
            HotkeyCommand::NewProject => self.new_project = binding,
            HotkeyCommand::OpenProject => self.open_project = binding,
            HotkeyCommand::Settings => self.settings = binding,
            HotkeyCommand::RefreshSchema => self.refresh_schema = binding,
            HotkeyCommand::SwitchModel => self.switch_model = binding,
            HotkeyCommand::ApproveAgentStatement => self.approve_agent_statement = binding,
            HotkeyCommand::RejectAgentStatement => self.reject_agent_statement = binding,
        }
    }

    pub fn normalize_key(key: &str) -> Option<String> {
        if key.eq_ignore_ascii_case("Enter") {
            return Some("Enter".to_string());
        }
        if key.len() == 1
            && key.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, ',' | '.')
            })
        {
            return Some(key.to_ascii_uppercase());
        }
        None
    }

    /// The normalized key name of a keydown, if it's one shortcuts can use.
    pub fn event_key(key: Key) -> Option<String> {
        match key {
            Key::Enter => Self::normalize_key("Enter"),
            Key::Character(key) => Self::normalize_key(&key),
            _ => None,
        }
    }

    pub fn binding_for_key(key: &str, shift: bool, alt: bool) -> String {
        let mut parts = vec!["CmdOrCtrl"];
        if alt {
            parts.push("Alt");
        }
        if shift {
            parts.push("Shift");
        }
        parts.push(key);
        parts.join("+")
    }

    pub fn display_binding(binding: &str, is_macos: bool) -> String {
        let parts = binding.split('+').map(|part| match part {
            "CmdOrCtrl" if is_macos => "⌘",
            "CmdOrCtrl" => "Ctrl",
            "Alt" if is_macos => "⌥",
            "Shift" if is_macos => "⇧",
            "Enter" if is_macos => "↵",
            part => part,
        });
        if is_macos {
            parts.collect()
        } else {
            parts.collect::<Vec<_>>().join("+")
        }
    }

    /// The `scope` command bound to this key combination, if any.
    pub fn command_for_key(
        &self,
        scope: HotkeyScope,
        key: &str,
        primary_modifier: bool,
        shift: bool,
        alt: bool,
    ) -> Option<HotkeyCommand> {
        HotkeyCommand::ALL.into_iter().find(|command| {
            command.scope() == scope
                && binding_matches(self.binding(*command), key, primary_modifier, shift, alt)
        })
    }

    pub fn conflicts(&self) -> Vec<HotkeyConflict> {
        let mut conflicts = Vec::new();
        for (index, first) in HotkeyCommand::ALL.iter().enumerate() {
            for second in HotkeyCommand::ALL.iter().skip(index + 1) {
                if first.scope() != second.scope() {
                    continue;
                }
                let first_binding = self.binding(*first);
                let second_binding = self.binding(*second);
                if first_binding.eq_ignore_ascii_case(second_binding) {
                    conflicts.push(HotkeyConflict {
                        first: *first,
                        second: *second,
                        binding: first_binding.to_string(),
                    });
                }
            }
        }
        conflicts
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyConflict {
    pub first: HotkeyCommand,
    pub second: HotkeyCommand,
    pub binding: String,
}

fn binding_matches(
    binding: &str,
    key: &str,
    primary_modifier: bool,
    shift: bool,
    alt: bool,
) -> bool {
    let mut parts = binding.split('+');
    let binding_key = parts.next_back().unwrap_or_default();
    let modifiers = parts.collect::<Vec<_>>();
    primary_modifier
        && binding_key.eq_ignore_ascii_case(key)
        && modifiers.contains(&"CmdOrCtrl")
        && modifiers.contains(&"Shift") == shift
        && modifiers.contains(&"Alt") == alt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_preserve_existing_shortcuts() {
        let bindings = HotkeyBindings::default();
        assert_eq!(bindings.binding(HotkeyCommand::NewProject), "CmdOrCtrl+N");
        assert_eq!(bindings.binding(HotkeyCommand::OpenProject), "CmdOrCtrl+O");
        assert_eq!(bindings.binding(HotkeyCommand::Settings), "CmdOrCtrl+,");
        assert_eq!(
            bindings.binding(HotkeyCommand::RefreshSchema),
            "CmdOrCtrl+R"
        );
        assert_eq!(bindings.binding(HotkeyCommand::SwitchModel), "CmdOrCtrl+M");
        assert_eq!(
            bindings.binding(HotkeyCommand::ApproveAgentStatement),
            "CmdOrCtrl+Y"
        );
        assert_eq!(
            bindings.binding(HotkeyCommand::RejectAgentStatement),
            "CmdOrCtrl+N"
        );
        assert!(bindings.conflicts().is_empty());
    }

    #[test]
    fn detects_case_insensitive_conflicts() {
        let mut bindings = HotkeyBindings::default();
        bindings.set_binding(HotkeyCommand::NewProject, "CmdOrCtrl+r".to_string());

        assert_eq!(
            bindings.conflicts(),
            vec![HotkeyConflict {
                first: HotkeyCommand::NewProject,
                second: HotkeyCommand::RefreshSchema,
                binding: "CmdOrCtrl+r".to_string(),
            }]
        );
    }

    #[test]
    fn matches_platform_modifier_and_optional_modifiers() {
        let mut bindings = HotkeyBindings::default();
        bindings.set_binding(
            HotkeyCommand::RefreshSchema,
            HotkeyBindings::binding_for_key("K", true, true),
        );

        assert_eq!(
            bindings.command_for_key(HotkeyScope::Global, "k", true, true, true),
            Some(HotkeyCommand::RefreshSchema)
        );
        assert_eq!(
            bindings.command_for_key(HotkeyScope::Global, "k", true, true, false),
            None
        );
        assert_eq!(
            bindings.command_for_key(HotkeyScope::Global, "k", false, true, true),
            None
        );
    }

    #[test]
    fn the_same_key_means_different_things_in_each_scope() {
        let bindings = HotkeyBindings::default();

        assert_eq!(
            bindings.command_for_key(HotkeyScope::Global, "N", true, false, false),
            Some(HotkeyCommand::NewProject)
        );
        assert_eq!(
            bindings.command_for_key(HotkeyScope::AgentApproval, "N", true, false, false),
            Some(HotkeyCommand::RejectAgentStatement)
        );
        assert_eq!(
            bindings.command_for_key(HotkeyScope::AgentApproval, "y", true, false, false),
            Some(HotkeyCommand::ApproveAgentStatement)
        );
        assert_eq!(
            bindings.command_for_key(HotkeyScope::Global, "Y", true, false, false),
            None,
            "approve must never fire outside the dialog"
        );
    }

    #[test]
    fn approve_and_reject_on_one_key_conflict() {
        let mut bindings = HotkeyBindings::default();
        bindings.set_binding(
            HotkeyCommand::ApproveAgentStatement,
            "CmdOrCtrl+N".to_string(),
        );

        assert_eq!(
            bindings.conflicts(),
            vec![HotkeyConflict {
                first: HotkeyCommand::ApproveAgentStatement,
                second: HotkeyCommand::RejectAgentStatement,
                binding: "CmdOrCtrl+N".to_string(),
            }]
        );
    }

    #[test]
    fn formats_shortcuts_for_each_platform() {
        assert_eq!(
            HotkeyBindings::display_binding("CmdOrCtrl+Alt+Shift+Enter", true),
            "⌘⌥⇧↵"
        );
        assert_eq!(
            HotkeyBindings::display_binding("CmdOrCtrl+Alt+Shift+Enter", false),
            "Ctrl+Alt+Shift+Enter"
        );
    }
}
