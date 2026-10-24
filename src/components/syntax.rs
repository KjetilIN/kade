//! The colors SQL is highlighted with.

use crate::sql::highlight::Syntax;

/// The Tailwind text color for `syntax`.
pub const fn syntax_class(syntax: Syntax) -> &'static str {
    match syntax {
        Syntax::Keyword => "text-syntax-keyword",
        Syntax::String => "text-syntax-string",
        Syntax::Number => "text-syntax-number",
        Syntax::Operator => "text-syntax-operator",
        Syntax::Comment => "text-syntax-comment",
        Syntax::Plain => "text-fg",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_uses_the_default_foreground() {
        assert_eq!(syntax_class(Syntax::Plain), "text-fg");
        assert_eq!(syntax_class(Syntax::Keyword), "text-syntax-keyword");
    }
}
