//! The tokens the lexer produces.

use strum::{EnumString, VariantArray};

/// SQL keywords needed for SELECT/INSERT/UPDATE/DELETE and basic WHERE
/// expressions. Matched case-insensitively against identifier-shaped text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumString, VariantArray)]
#[strum(ascii_case_insensitive)]
pub enum Keyword {
    Select,
    From,
    Where,
    Insert,
    Into,
    Values,
    Update,
    Set,
    Delete,
    And,
    Or,
    Not,
    Null,
    Order,
    By,
    Limit,
    As,
    True,
    False,
}

impl Keyword {
    /// Every keyword, for a fuzzy "did you mean a keyword?" typo guess —
    /// not for parsing (`FromStr` above is already case-insensitive).
    pub const ALL: &'static [Self] = Self::VARIANTS;

    /// The canonical uppercase SQL spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Select => "SELECT",
            Self::From => "FROM",
            Self::Where => "WHERE",
            Self::Insert => "INSERT",
            Self::Into => "INTO",
            Self::Values => "VALUES",
            Self::Update => "UPDATE",
            Self::Set => "SET",
            Self::Delete => "DELETE",
            Self::And => "AND",
            Self::Or => "OR",
            Self::Not => "NOT",
            Self::Null => "NULL",
            Self::Order => "ORDER",
            Self::By => "BY",
            Self::Limit => "LIMIT",
            Self::As => "AS",
            Self::True => "TRUE",
            Self::False => "FALSE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operator {
    Eq,
    NotEq,
    Lt,
    Gt,
    Le,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Punctuation {
    Comma,
    LParen,
    RParen,
    Semicolon,
    Dot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Keyword(Keyword),
    Identifier,
    QuotedIdentifier,
    StringLiteral,
    IntegerLiteral,
    FloatLiteral,
    Operator(Operator),
    Punctuation(Punctuation),
    LineComment,
    BlockComment,
    Eof,
}

/// Byte-offset range into the tokenized source, for error/highlight reporting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    /// Raw source slice for this token, quotes/comment markers included.
    pub text: String,
    pub span: Span,
}

impl Token {
    /// Unescapes a `StringLiteral`'s content (strips the surrounding quotes
    /// and collapses `''` to `'`). Returns `None` for any other token kind.
    pub fn unescaped_string_value(&self) -> Option<String> {
        if self.kind != TokenKind::StringLiteral {
            return None;
        }
        let inner = self.text.strip_prefix('\'')?.strip_suffix('\'')?;
        Some(inner.replace("''", "'"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexError {
    pub message: String,
    pub span: Span,
}
