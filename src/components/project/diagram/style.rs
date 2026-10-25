//! Class strings shared by the diagram's toolbar, menus and panels.

/// A rounded box holding a few toolbar controls.
pub const TOOL_GROUP: &str =
    "flex h-9 flex-none items-center rounded-[8px] border border-border bg-surface";
pub const ICON_BUTTON: &str = "flex h-7 w-7 items-center justify-center rounded-[5px] text-fg-muted transition hover:bg-bg hover:text-fg";
pub const SWITCH: &str =
    "relative flex h-5 w-9 flex-none items-center rounded-full p-0.5 transition-colors";
pub const SWITCH_KNOB: &str = "h-4 w-4 rounded-full shadow transition-transform";
pub const TOOL_BUTTON: &str = "flex h-7 items-center rounded-[6px] border border-border bg-surface px-2 text-xs text-fg-muted transition hover:text-fg";
pub const MENU_ITEM: &str = "flex w-full items-center gap-2.5 rounded-[6px] px-2.5 py-1.5 text-left text-xs text-fg transition hover:bg-bg";
pub const MENU_ICON: &str = "h-4 w-4 flex-none text-fg-muted";
pub const MENU_HEADING: &str = "font-mono text-[10px] uppercase tracking-[0.14em] text-fg-faint";

/// Group region colours, cycled by group index. Spelled out in full so
/// Tailwind sees every class.
const GROUP_STYLES: [&str; 4] = [
    "border-accent/50 bg-accent/5 text-accent",
    "border-steel/50 bg-steel/5 text-steel",
    "border-success/50 bg-success/5 text-success",
    "border-error/50 bg-error/5 text-error-text",
];

/// The colours of the group at `index` in the layout.
pub const fn group_style(index: usize) -> &'static str {
    GROUP_STYLES[index % GROUP_STYLES.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_colours_cycle() {
        assert_eq!(group_style(0), group_style(4));
        assert_ne!(group_style(0), group_style(1));
    }
}
