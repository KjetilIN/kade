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

/// `text` split into Markdown and modules. Only a fence whose info string
/// is `a2ui` starts a module, and not inside another code block (an answer
/// can show a module's JSON as an example). A block left unclosed runs to
/// the end of the text, like Markdown's own fences.
pub fn split(text: &str) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut markdown = String::new();
    let mut module: Option<(Fence, String)> = None;
    // An ordinary code block the text is inside of.
    let mut code: Option<Fence> = None;

    for line in text.split_inclusive('\n') {
        if let Some((open, source)) = module.as_mut() {
            if open.is_closed_by(line) {
                let source = std::mem::take(source);
                module = None;
                segments.push(module_segment(source));
            } else {
                source.push_str(line);
            }
            continue;
        }
        if let Some(open) = code {
            if open.is_closed_by(line) {
                code = None;
            }
            markdown.push_str(line);
            continue;
        }
        match Fence::open(line) {
            Some((fence, info)) if info.eq_ignore_ascii_case(FENCE_LANGUAGE) => {
                flush(&mut segments, &mut markdown);
                module = Some((fence, String::new()));
            }
            Some((fence, _)) => {
                code = Some(fence);
                markdown.push_str(line);
            }
            None => markdown.push_str(line),
        }
    }
    if let Some((_, source)) = module {
        segments.push(module_segment(source));
    }
    flush(&mut segments, &mut markdown);
    segments
}

/// A code fence's marker: backticks or tildes, at least three of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Fence {
    marker: char,
    length: usize,
}

impl Fence {
    /// The fence `line` opens, with its info string, if it opens one.
    fn open(line: &str) -> Option<(Self, &str)> {
        let rest = fence_line(line)?;
        let marker = rest.chars().next()?;
        if marker != '`' && marker != '~' {
            return None;
        }
        let length = rest.chars().take_while(|c| *c == marker).count();
        let info = rest[length..].trim();
        // A backtick fence's info string can't hold a backtick.
        if length < 3 || (marker == '`' && info.contains('`')) {
            return None;
        }
        Some((Self { marker, length }, info))
    }

    /// Whether `line` closes this fence: the same marker, at least as
    /// long, and nothing after it.
    fn is_closed_by(self, line: &str) -> bool {
        fence_line(line).is_some_and(|rest| {
            let rest = rest.trim_end();
            let length = rest.chars().take_while(|c| *c == self.marker).count();
            length >= self.length && length == rest.chars().count()
        })
    }
}

/// `line` without its indent, when that's at most three spaces (more makes
/// it an indented code line, not a fence).
fn fence_line(line: &str) -> Option<&str> {
    let rest = line.trim_start_matches(' ');
    (line.len() - rest.len() <= 3).then_some(rest)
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
