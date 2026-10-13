/// `⌘` on macOS, `Ctrl` elsewhere — shared by every place in the UI that
/// shows a keyboard shortcut hint (the composer, the home screen's project
/// options, and the Keymap settings page).
pub const fn modifier_label(is_macos: bool) -> &'static str {
    if is_macos {
        "⌘"
    } else {
        "Ctrl"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifier_label_returns_cmd_on_macos() {
        assert_eq!(modifier_label(true), "⌘");
    }

    #[test]
    fn modifier_label_returns_ctrl_on_other_platforms() {
        assert_eq!(modifier_label(false), "Ctrl");
    }
}
