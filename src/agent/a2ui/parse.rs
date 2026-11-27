//! Finding modules in an answer: each `a2ui` fenced block is one module,
//! and the text around the blocks stays Markdown.

use super::spec::UiSpec;
use super::validate::validate;

/// The fence language that marks a module.
pub const FENCE_LANGUAGE: &str = "a2ui";

/// One piece of an answer, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum Segment {
    Markdown(String),
    Module {
        /// The block's JSON as the model wrote it, shown when it's broken.
        source: String,
        /// The module, or every problem found with it.
        spec: Result<UiSpec, Vec<String>>,
    },
}

/// `text` split into Markdown and modules. A block left unclosed runs to
/// the end of the text, like Markdown's own fences.
pub fn split(text: &str) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut markdown = String::new();
    let mut module: Option<String> = None;

    for line in text.split_inclusive('\n') {
        match module.as_mut() {
            Some(source) if is_fence_end(line) => {
                let source = std::mem::take(source);
                module = None;
                segments.push(module_segment(source));
            }
            Some(source) => source.push_str(line),
            None if is_module_start(line) => {
                flush(&mut segments, &mut markdown);
                module = Some(String::new());
            }
            None => markdown.push_str(line),
        }
    }
    if let Some(source) = module {
        segments.push(module_segment(source));
    }
    flush(&mut segments, &mut markdown);
    segments
}

/// Parses and checks one block's JSON.
pub fn parse_module(source: &str) -> Result<UiSpec, Vec<String>> {
    let spec: UiSpec = serde_json::from_str(source)
        .map_err(|error| vec![format!("The JSON doesn't match the protocol: {error}.")])?;
    let errors = validate(&spec);
    if errors.is_empty() {
        Ok(spec)
    } else {
        Err(errors)
    }
}

fn module_segment(source: String) -> Segment {
    let spec = parse_module(&source);
    Segment::Module { source, spec }
}

fn flush(segments: &mut Vec<Segment>, markdown: &mut String) {
    if !markdown.trim().is_empty() {
        segments.push(Segment::Markdown(std::mem::take(markdown)));
    }
    markdown.clear();
}

fn is_module_start(line: &str) -> bool {
    line.trim()
        .strip_prefix("```")
        .is_some_and(|language| language.trim().eq_ignore_ascii_case(FENCE_LANGUAGE))
}

fn is_fence_end(line: &str) -> bool {
    line.trim() == "```"
}
