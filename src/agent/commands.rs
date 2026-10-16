//! Slash commands typed into the agent composer (e.g. `/model`).

use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlashCommand {
    Model,
}

impl SlashCommand {
    pub const ALL: [Self; 1] = [Self::Model];

    /// The name typed after the `/`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Model => "model",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Model => "Switch model",
        }
    }
}

/// What the composer should do in response to a recognized slash command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandOutcome {
    OpenModelPicker,
}

/// Kade's handling for slash commands. A stub for now: every command is
/// purely UI-driven (handled by the composer), so this only maps a command
/// to the UI action it triggers. Once the agent runtime exists, commands
/// that need it get dispatched from here.
pub const fn handle(command: SlashCommand) -> CommandOutcome {
    match command {
        SlashCommand::Model => CommandOutcome::OpenModelPicker,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCommand<'a> {
    pub command: SlashCommand,
    /// Everything after the command name, trimmed — e.g. `"opus"` for
    /// `"/model opus"`.
    pub args: &'a str,
    /// Byte range of the `/name` token itself within the original text, for
    /// highlighting it.
    pub span: Range<usize>,
}

/// Recognizes `text` as a slash command when it starts (ignoring leading
/// whitespace) with `/<name>` followed by either nothing or whitespace —
/// so `/model` and `/model opus` match, `/models` and `SELECT /model` don't.
pub fn parse_slash_command(text: &str) -> Option<ParsedCommand<'_>> {
    let start = text.len() - text.trim_start().len();
    let rest = text[start..].strip_prefix('/')?;
    let name_len = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let name = &rest[..name_len];
    let command = SlashCommand::ALL
        .into_iter()
        .find(|command| command.name() == name)?;
    Some(ParsedCommand {
        command,
        args: rest[name_len..].trim(),
        span: start..start + 1 + name_len,
    })
}

pub fn is_command(text: &str, command: SlashCommand) -> bool {
    parse_slash_command(text).is_some_and(|parsed| parsed.command == command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bare_command() {
        let parsed = parse_slash_command("/model").expect("expected a command");
        assert_eq!(parsed.command, SlashCommand::Model);
        assert_eq!(parsed.args, "");
        assert_eq!(parsed.span, 0..6);
    }

    #[test]
    fn parses_command_with_args_and_leading_whitespace() {
        let parsed = parse_slash_command("  /model  opus ").expect("expected a command");
        assert_eq!(parsed.command, SlashCommand::Model);
        assert_eq!(parsed.args, "opus");
        assert_eq!(parsed.span, 2..8);
    }

    #[test]
    fn rejects_non_commands() {
        for text in [
            "",
            "/",
            "/mode",
            "/models",
            "model",
            "SELECT /model",
            "/unknown",
        ] {
            assert_eq!(parse_slash_command(text), None, "{text:?}");
        }
    }

    #[test]
    fn model_command_opens_the_picker() {
        assert_eq!(handle(SlashCommand::Model), CommandOutcome::OpenModelPicker);
        assert!(is_command("/model ", SlashCommand::Model));
    }
}
