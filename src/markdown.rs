//! Agent replies as Markdown. pulldown-cmark's events are parsed into a
//! small tree, which the agent panel renders as elements (see
//! `components::project::transcript::markdown_view`). Raw HTML in a reply
//! is kept as text, never injected.

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

/// Whether a fenced block's language tag is SQL.
pub fn is_sql_language(language: &str) -> bool {
    matches!(
        language.trim().to_ascii_lowercase().as_str(),
        "sql" | "postgres" | "postgresql" | "psql" | "pgsql"
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdBlock {
    Paragraph(Vec<Inline>),
    Heading(Vec<Inline>),
    List {
        /// The first number of an ordered list.
        start: Option<u64>,
        items: Vec<Vec<Self>>,
    },
    Code {
        sql: bool,
        code: String,
    },
    Quote(Vec<Self>),
    Table {
        head: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
    },
    Rule,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    Text(String),
    Code(String),
    Strong(Vec<Self>),
    Emphasis(Vec<Self>),
    Strikethrough(Vec<Self>),
    Link { text: Vec<Self>, url: String },
    Break,
}

pub fn parse(markdown: &str) -> Vec<MdBlock> {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let mut events = Parser::new_ext(markdown, options);
    parse_blocks(&mut events)
}

/// Block-level content up to the end of the enclosing container. Loose
/// inline content (tight list items have no paragraph) becomes a
/// paragraph of its own.
fn parse_blocks<'a>(events: &mut impl Iterator<Item = Event<'a>>) -> Vec<MdBlock> {
    let mut blocks = Vec::new();
    let mut loose = Vec::new();
    while let Some(event) = events.next() {
        let block = match event {
            Event::End(_) => break,
            Event::Start(Tag::Paragraph) => MdBlock::Paragraph(parse_inlines(events)),
            Event::Start(Tag::Heading { .. }) => MdBlock::Heading(parse_inlines(events)),
            Event::Start(Tag::BlockQuote(_)) => MdBlock::Quote(parse_blocks(events)),
            Event::Start(Tag::CodeBlock(kind)) => {
                let sql =
                    matches!(&kind, CodeBlockKind::Fenced(language) if is_sql_language(language));
                MdBlock::Code {
                    sql,
                    code: collect_text(events),
                }
            }
            Event::Start(Tag::HtmlBlock) => {
                MdBlock::Paragraph(vec![Inline::Text(collect_text(events))])
            }
            Event::Start(Tag::List(start)) => MdBlock::List {
                start,
                items: parse_items(events),
            },
            Event::Start(Tag::Table(_)) => parse_table(events),
            Event::Rule => MdBlock::Rule,
            Event::Start(
                Tag::FootnoteDefinition(_)
                | Tag::DefinitionList
                | Tag::DefinitionListTitle
                | Tag::DefinitionListDefinition
                | Tag::MetadataBlock(_)
                | Tag::Item,
            ) => {
                flush(&mut loose, &mut blocks);
                blocks.extend(parse_blocks(events));
                continue;
            }
            inline => {
                if let Some(inline) = parse_inline(inline, events) {
                    loose.push(inline);
                }
                continue;
            }
        };
        flush(&mut loose, &mut blocks);
        blocks.push(block);
    }
    flush(&mut loose, &mut blocks);
    blocks
}

fn flush(loose: &mut Vec<Inline>, blocks: &mut Vec<MdBlock>) {
    if !loose.is_empty() {
        blocks.push(MdBlock::Paragraph(std::mem::take(loose)));
    }
}

fn parse_items<'a>(events: &mut impl Iterator<Item = Event<'a>>) -> Vec<Vec<MdBlock>> {
    let mut items = Vec::new();
    while let Some(event) = events.next() {
        match event {
            Event::Start(Tag::Item) => items.push(parse_blocks(events)),
            Event::End(_) => break,
            _ => {}
        }
    }
    items
}

fn parse_table<'a>(events: &mut impl Iterator<Item = Event<'a>>) -> MdBlock {
    let mut head = Vec::new();
    let mut rows = Vec::new();
    while let Some(event) = events.next() {
        match event {
            Event::Start(Tag::TableHead) => head = parse_cells(events),
            Event::Start(Tag::TableRow) => rows.push(parse_cells(events)),
            Event::End(TagEnd::Table) => break,
            _ => {}
        }
    }
    MdBlock::Table { head, rows }
}

fn parse_cells<'a>(events: &mut impl Iterator<Item = Event<'a>>) -> Vec<Vec<Inline>> {
    let mut cells = Vec::new();
    while let Some(event) = events.next() {
        match event {
            Event::Start(Tag::TableCell) => cells.push(parse_inlines(events)),
            Event::End(_) => break,
            _ => {}
        }
    }
    cells
}

fn parse_inlines<'a>(events: &mut impl Iterator<Item = Event<'a>>) -> Vec<Inline> {
    let mut inlines = Vec::new();
    while let Some(event) = events.next() {
        if matches!(event, Event::End(_)) {
            break;
        }
        if let Some(inline) = parse_inline(event, events) {
            inlines.push(inline);
        }
    }
    inlines
}

fn parse_inline<'a>(
    event: Event<'a>,
    events: &mut impl Iterator<Item = Event<'a>>,
) -> Option<Inline> {
    Some(match event {
        Event::Text(text)
        | Event::Html(text)
        | Event::InlineHtml(text)
        | Event::InlineMath(text) => Inline::Text(text.into_string()),
        Event::Code(code) | Event::DisplayMath(code) => Inline::Code(code.into_string()),
        Event::SoftBreak => Inline::Text(" ".to_string()),
        Event::HardBreak => Inline::Break,
        Event::TaskListMarker(done) => Inline::Text(if done { "☑ " } else { "☐ " }.to_string()),
        Event::FootnoteReference(name) => Inline::Text(format!("[{name}]")),
        Event::Start(Tag::Strong) => Inline::Strong(parse_inlines(events)),
        Event::Start(Tag::Strikethrough) => Inline::Strikethrough(parse_inlines(events)),
        Event::Start(Tag::Link { dest_url, .. }) => Inline::Link {
            text: parse_inlines(events),
            url: dest_url.into_string(),
        },
        // Emphasis, and the span-level tags this panel doesn't style.
        // Images aren't loaded, so their alt text stands in.
        Event::Start(_) => Inline::Emphasis(parse_inlines(events)),
        _ => return None,
    })
}

fn collect_text<'a>(events: &mut impl Iterator<Item = Event<'a>>) -> String {
    let mut text = String::new();
    for event in events.by_ref() {
        match event {
            Event::Text(chunk) | Event::Html(chunk) => text.push_str(&chunk),
            Event::End(_) => break,
            _ => {}
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> Inline {
        Inline::Text(value.to_string())
    }

    #[test]
    fn paragraphs_keep_inline_code_and_emphasis() {
        assert_eq!(
            parse("Use `users` and **only** that."),
            vec![MdBlock::Paragraph(vec![
                text("Use "),
                Inline::Code("users".into()),
                text(" and "),
                Inline::Strong(vec![text("only")]),
                text(" that."),
            ])]
        );
    }

    #[test]
    fn tight_list_items_become_paragraphs() {
        assert_eq!(
            parse("- one\n- two"),
            vec![MdBlock::List {
                start: None,
                items: vec![
                    vec![MdBlock::Paragraph(vec![text("one")])],
                    vec![MdBlock::Paragraph(vec![text("two")])],
                ],
            }]
        );
    }

    #[test]
    fn ordered_lists_keep_their_start() {
        let blocks = parse("3. c\n4. d");
        assert!(matches!(&blocks[0], MdBlock::List { start: Some(3), items } if items.len() == 2));
    }

    #[test]
    fn sql_fences_are_highlighted_and_others_are_not() {
        assert_eq!(
            parse("```sql\nSELECT 1;\n```\n\n```\nplain\n```"),
            vec![
                MdBlock::Code {
                    sql: true,
                    code: "SELECT 1;\n".into()
                },
                MdBlock::Code {
                    sql: false,
                    code: "plain\n".into()
                },
            ]
        );
    }

    #[test]
    fn tables_are_parsed_into_cells() {
        let blocks = parse("| a | b |\n|---|---|\n| 1 | 2 |");
        assert_eq!(
            blocks,
            vec![MdBlock::Table {
                head: vec![vec![text("a")], vec![text("b")]],
                rows: vec![vec![vec![text("1")], vec![text("2")]]],
            }]
        );
    }

    #[test]
    fn raw_html_is_kept_as_text() {
        let blocks = parse("<script>alert(1)</script>");
        assert!(matches!(&blocks[0], MdBlock::Paragraph(inlines)
            if inlines == &vec![text("<script>alert(1)</script>")]));
    }

    #[test]
    fn links_keep_their_text_and_url() {
        assert_eq!(
            parse("[docs](https://example.com)"),
            vec![MdBlock::Paragraph(vec![Inline::Link {
                text: vec![text("docs")],
                url: "https://example.com".into(),
            }])]
        );
    }

    #[test]
    fn sql_languages_are_recognised() {
        for language in ["sql", "SQL", " postgresql ", "psql"] {
            assert!(is_sql_language(language), "{language}");
        }
        for language in ["", "rust", "json"] {
            assert!(!is_sql_language(language), "{language}");
        }
    }
}
