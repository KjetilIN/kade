//! Renders a parsed Markdown reply (see [`crate::markdown`]) as elements.
//! Links aren't followed: clicking one would navigate the app's webview.

use dioxus::prelude::*;

use super::code_block::CodeBlock;
use crate::markdown::{parse, Inline, MdBlock};

const INLINE_CODE_CLASS: &str =
    "rounded border border-border bg-bg px-[5px] py-[1px] font-mono text-xs text-code-inline";

#[component]
pub fn MarkdownText(text: String) -> Element {
    let blocks = parse(&text);
    rsx! {
        div { class: "flex flex-col gap-2.5 text-[13.5px] leading-[1.65] text-fg",
            for block in blocks {
                {render_block(block)}
            }
        }
    }
}

fn render_block(block: MdBlock) -> Element {
    match block {
        MdBlock::Paragraph(inlines) => rsx! {
            p { class: "whitespace-pre-wrap", {render_inlines(inlines)} }
        },
        MdBlock::Heading(inlines) => rsx! {
            p { class: "font-display font-semibold text-fg", {render_inlines(inlines)} }
        },
        MdBlock::List { start, items } => rsx! {
            ul { class: "flex flex-col gap-1 pl-1",
                for (index, item) in items.into_iter().enumerate() {
                    li { class: "flex gap-2",
                        span { class: "flex-none select-none text-accent", {list_marker(start, index)} }
                        div { class: "flex min-w-0 flex-1 flex-col gap-1",
                            for block in item {
                                {render_block(block)}
                            }
                        }
                    }
                }
            }
        },
        MdBlock::Code { sql, code } => rsx! {
            CodeBlock { code, sql }
        },
        MdBlock::Quote(blocks) => rsx! {
            blockquote { class: "flex flex-col gap-2 border-l-2 border-border pl-3 text-fg-muted",
                for block in blocks {
                    {render_block(block)}
                }
            }
        },
        MdBlock::Table { head, rows } => rsx! {
            div { class: "overflow-x-auto rounded-lg border border-border",
                table { class: "w-full border-collapse text-left text-xs",
                    thead {
                        tr { class: "border-b border-border bg-surface",
                            for cell in head {
                                th { class: "px-3 py-1.5 font-mono font-normal text-fg-muted",
                                    {render_inlines(cell)}
                                }
                            }
                        }
                    }
                    tbody {
                        for row in rows {
                            tr { class: "border-b border-border last:border-b-0",
                                for cell in row {
                                    td { class: "px-3 py-1.5", {render_inlines(cell)} }
                                }
                            }
                        }
                    }
                }
            }
        },
        MdBlock::Rule => rsx! {
            hr { class: "border-border" }
        },
    }
}

fn list_marker(start: Option<u64>, index: usize) -> String {
    start.map_or_else(
        || "–".to_string(),
        |first| format!("{}.", first + index as u64),
    )
}

fn render_inlines(inlines: Vec<Inline>) -> Element {
    rsx! {
        for inline in inlines {
            {render_inline(inline)}
        }
    }
}

fn render_inline(inline: Inline) -> Element {
    match inline {
        Inline::Text(text) => rsx! { "{text}" },
        Inline::Code(code) => rsx! {
            code { class: INLINE_CODE_CLASS, "{code}" }
        },
        Inline::Strong(children) => rsx! {
            strong { class: "font-semibold", {render_inlines(children)} }
        },
        Inline::Emphasis(children) => rsx! {
            em { {render_inlines(children)} }
        },
        Inline::Strikethrough(children) => rsx! {
            s { {render_inlines(children)} }
        },
        Inline::Link { text, url } => rsx! {
            span {
                class: "underline decoration-fg-faint underline-offset-2",
                title: "{url}",
                {render_inlines(text)}
            }
        },
        Inline::Break => rsx! {
            br {}
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_lists_count_from_their_start() {
        assert_eq!(list_marker(Some(3), 1), "4.");
        assert_eq!(list_marker(Some(1), 0), "1.");
        assert_eq!(list_marker(None, 0), "–");
    }
}
