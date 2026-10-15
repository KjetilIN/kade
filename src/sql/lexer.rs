use std::str::FromStr;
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
    // Only called from `sql::parser`, which isn't reachable from `main` yet
    // (see the `#[allow(dead_code)]` on `sql::parser` in sql/mod.rs).
    #[allow(dead_code)]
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

struct Lexer<'a> {
    source: &'a str,
    chars: std::iter::Peekable<std::str::CharIndices<'a>>,
    len: usize,
}

impl<'a> Lexer<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            chars: source.char_indices().peekable(),
            len: source.len(),
        }
    }

    fn peek_char(&mut self) -> Option<char> {
        self.chars.peek().map(|(_, c)| *c)
    }

    fn slice(&self, start: usize, end: usize) -> &'a str {
        &self.source[start..end]
    }

    fn current_pos(&mut self) -> usize {
        self.chars.peek().map_or(self.len, |(i, _)| *i)
    }

    fn bump(&mut self) -> Option<(usize, char)> {
        self.chars.next()
    }

    fn take_while(&mut self, mut predicate: impl FnMut(char) -> bool) {
        while let Some(c) = self.peek_char() {
            if predicate(c) {
                self.bump();
            } else {
                break;
            }
        }
    }

    fn lex_line_comment(&mut self, start: usize) -> Token {
        self.take_while(|c| c != '\n');
        let end = self.current_pos();
        Token {
            kind: TokenKind::LineComment,
            text: self.slice(start, end).to_string(),
            span: Span { start, end },
        }
    }

    /// Unterminated block comments run to end-of-input rather than erroring,
    /// so a comment opened mid-edit still highlights instead of blocking the
    /// rest of the token stream (needed for live syntax highlighting).
    fn lex_block_comment(&mut self, start: usize) -> Token {
        let mut prev = '\0';
        loop {
            match self.bump() {
                Some((_, '/')) if prev == '*' => break,
                Some((_, c)) => prev = c,
                None => break,
            }
        }
        let end = self.current_pos();
        Token {
            kind: TokenKind::BlockComment,
            text: self.slice(start, end).to_string(),
            span: Span { start, end },
        }
    }

    /// Unterminated string literals run to end-of-input (see
    /// `lex_block_comment`) instead of failing the whole tokenize call.
    fn lex_string_literal(&mut self, start: usize) -> Token {
        loop {
            match self.bump() {
                Some((_, '\'')) => {
                    if self.peek_char() == Some('\'') {
                        self.bump();
                    } else {
                        break;
                    }
                }
                Some(_) => {}
                None => break,
            }
        }
        let end = self.current_pos();
        Token {
            kind: TokenKind::StringLiteral,
            text: self.slice(start, end).to_string(),
            span: Span { start, end },
        }
    }

    fn lex_quoted_identifier(&mut self, start: usize) -> Token {
        loop {
            match self.bump() {
                Some((_, '"')) => {
                    if self.peek_char() == Some('"') {
                        self.bump();
                    } else {
                        break;
                    }
                }
                Some(_) => {}
                None => break,
            }
        }
        let end = self.current_pos();
        Token {
            kind: TokenKind::QuotedIdentifier,
            text: self.slice(start, end).to_string(),
            span: Span { start, end },
        }
    }

    fn lex_number(&mut self, start: usize) -> Token {
        self.take_while(|c| c.is_ascii_digit());
        let mut is_float = false;
        if self.peek_char() == Some('.') {
            is_float = true;
            self.bump();
            self.take_while(|c| c.is_ascii_digit());
        }
        if matches!(self.peek_char(), Some('e' | 'E')) {
            is_float = true;
            self.bump();
            if matches!(self.peek_char(), Some('+' | '-')) {
                self.bump();
            }
            self.take_while(|c| c.is_ascii_digit());
        }
        let end = self.current_pos();
        Token {
            kind: if is_float {
                TokenKind::FloatLiteral
            } else {
                TokenKind::IntegerLiteral
            },
            text: self.slice(start, end).to_string(),
            span: Span { start, end },
        }
    }

    fn lex_word(&mut self, start: usize) -> Token {
        self.take_while(|c| c.is_alphanumeric() || c == '_');
        let end = self.current_pos();
        let text = self.slice(start, end);
        let kind = Keyword::from_str(text).map_or(TokenKind::Identifier, TokenKind::Keyword);
        Token {
            kind,
            text: text.to_string(),
            span: Span { start, end },
        }
    }

    fn two_char_operator(&mut self, start: usize, first: char) -> Option<Token> {
        let (operator, consumes_second) = match (first, self.peek_char()) {
            ('<', Some('>')) | ('!', Some('=')) => (Operator::NotEq, true),
            ('<', Some('=')) => (Operator::Le, true),
            ('>', Some('=')) => (Operator::Ge, true),
            ('<', _) => (Operator::Lt, false),
            ('>', _) => (Operator::Gt, false),
            _ => return None,
        };
        if consumes_second {
            self.bump();
        }
        let end = self.current_pos();
        Some(Token {
            kind: TokenKind::Operator(operator),
            text: self.slice(start, end).to_string(),
            span: Span { start, end },
        })
    }

    fn next_token(&mut self) -> Result<Option<Token>, LexError> {
        self.take_while(char::is_whitespace);
        let Some((start, c)) = self.bump() else {
            return Ok(None);
        };

        let token = match c {
            '-' if self.peek_char() == Some('-') => {
                self.bump();
                self.lex_line_comment(start)
            }
            '/' if self.peek_char() == Some('*') => {
                self.bump();
                self.lex_block_comment(start)
            }
            '\'' => self.lex_string_literal(start),
            '"' => self.lex_quoted_identifier(start),
            c if c.is_ascii_digit() => self.lex_number(start),
            c if c.is_alphabetic() || c == '_' => self.lex_word(start),
            '=' => self.simple_operator(start, Operator::Eq),
            '!' | '<' | '>' => self.two_char_operator(start, c).ok_or_else(|| LexError {
                message: format!("unexpected character '{c}'"),
                span: Span {
                    start,
                    end: start + c.len_utf8(),
                },
            })?,
            '+' => self.simple_operator(start, Operator::Plus),
            '-' => self.simple_operator(start, Operator::Minus),
            '*' => self.simple_operator(start, Operator::Star),
            '/' => self.simple_operator(start, Operator::Slash),
            '%' => self.simple_operator(start, Operator::Percent),
            ',' => self.simple_punctuation(start, Punctuation::Comma),
            '(' => self.simple_punctuation(start, Punctuation::LParen),
            ')' => self.simple_punctuation(start, Punctuation::RParen),
            ';' => self.simple_punctuation(start, Punctuation::Semicolon),
            '.' => self.simple_punctuation(start, Punctuation::Dot),
            other => {
                return Err(LexError {
                    message: format!("unexpected character '{other}'"),
                    span: Span {
                        start,
                        end: start + other.len_utf8(),
                    },
                })
            }
        };

        Ok(Some(token))
    }

    fn simple_operator(&mut self, start: usize, operator: Operator) -> Token {
        let end = self.current_pos();
        Token {
            kind: TokenKind::Operator(operator),
            text: self.slice(start, end).to_string(),
            span: Span { start, end },
        }
    }

    fn simple_punctuation(&mut self, start: usize, punctuation: Punctuation) -> Token {
        let end = self.current_pos();
        Token {
            kind: TokenKind::Punctuation(punctuation),
            text: self.slice(start, end).to_string(),
            span: Span { start, end },
        }
    }
}

/// Tokenizes raw SQL text into a stream of typed tokens, terminated by a
/// trailing `Eof` token. Comments are emitted (not dropped) so callers like
/// the syntax highlighter can render them; the parser filters them out.
///
/// Unterminated string literals/block comments degrade gracefully (the token
/// runs to end-of-input) rather than failing, since this also tokenizes
/// partial SQL while the user is still typing. Only a genuinely unrecognized
/// character (e.g. `@`, `` ` ``, `~`) is a hard error.
pub fn tokenize(input: &str) -> Result<Vec<Token>, LexError> {
    let mut lexer = Lexer::new(input);
    let mut tokens = Vec::new();
    while let Some(token) = lexer.next_token()? {
        tokens.push(token);
    }
    let eof_pos = input.len();
    tokens.push(Token {
        kind: TokenKind::Eof,
        text: String::new(),
        span: Span {
            start: eof_pos,
            end: eof_pos,
        },
    });
    Ok(tokens)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn kinds(input: &str) -> Vec<TokenKind> {
        tokenize(input)
            .expect("tokenize should succeed")
            .into_iter()
            .map(|t| t.kind)
            .collect()
    }

    #[test]
    fn tokenizes_keywords_case_insensitively() {
        assert_eq!(
            kinds("select Select SELECT"),
            vec![
                TokenKind::Keyword(Keyword::Select),
                TokenKind::Keyword(Keyword::Select),
                TokenKind::Keyword(Keyword::Select),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn tokenizes_identifiers_and_quoted_identifiers() {
        let tokens = tokenize(r#"users "My Table""#).unwrap();
        assert_eq!(tokens[0].kind, TokenKind::Identifier);
        assert_eq!(tokens[0].text, "users");
        assert_eq!(tokens[1].kind, TokenKind::QuotedIdentifier);
        assert_eq!(tokens[1].text, r#""My Table""#);
    }

    #[test]
    fn tokenizes_string_literal_with_escaped_quote() {
        let tokens = tokenize(r"'it''s here'").unwrap();
        assert_eq!(tokens[0].kind, TokenKind::StringLiteral);
        assert_eq!(tokens[0].text, "'it''s here'");
        assert_eq!(tokens[0].unescaped_string_value().unwrap(), "it's here");
    }

    #[test]
    fn tokenizes_integer_and_float_literals() {
        let tokens = tokenize("42 3.14 1e10 2.5e-3").unwrap();
        assert_eq!(tokens[0].kind, TokenKind::IntegerLiteral);
        assert_eq!(tokens[1].kind, TokenKind::FloatLiteral);
        assert_eq!(tokens[2].kind, TokenKind::FloatLiteral);
        assert_eq!(tokens[3].kind, TokenKind::FloatLiteral);
    }

    #[test]
    fn tokenizes_boolean_and_null_keywords() {
        assert_eq!(
            kinds("true false null"),
            vec![
                TokenKind::Keyword(Keyword::True),
                TokenKind::Keyword(Keyword::False),
                TokenKind::Keyword(Keyword::Null),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn tokenizes_operators() {
        assert_eq!(
            kinds("= <> != < > <= >= + - * / %"),
            vec![
                TokenKind::Operator(Operator::Eq),
                TokenKind::Operator(Operator::NotEq),
                TokenKind::Operator(Operator::NotEq),
                TokenKind::Operator(Operator::Lt),
                TokenKind::Operator(Operator::Gt),
                TokenKind::Operator(Operator::Le),
                TokenKind::Operator(Operator::Ge),
                TokenKind::Operator(Operator::Plus),
                TokenKind::Operator(Operator::Minus),
                TokenKind::Operator(Operator::Star),
                TokenKind::Operator(Operator::Slash),
                TokenKind::Operator(Operator::Percent),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn tokenizes_punctuation() {
        assert_eq!(
            kinds(", ( ) ; ."),
            vec![
                TokenKind::Punctuation(Punctuation::Comma),
                TokenKind::Punctuation(Punctuation::LParen),
                TokenKind::Punctuation(Punctuation::RParen),
                TokenKind::Punctuation(Punctuation::Semicolon),
                TokenKind::Punctuation(Punctuation::Dot),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn tokenizes_line_and_block_comments() {
        let tokens = tokenize("-- a comment\n/* block */ SELECT").unwrap();
        assert_eq!(tokens[0].kind, TokenKind::LineComment);
        assert_eq!(tokens[0].text, "-- a comment");
        assert_eq!(tokens[1].kind, TokenKind::BlockComment);
        assert_eq!(tokens[1].text, "/* block */");
        assert_eq!(tokens[2].kind, TokenKind::Keyword(Keyword::Select));
    }

    #[test]
    fn unterminated_block_comment_runs_to_end_of_input() {
        let tokens = tokenize("SELECT /* oops").unwrap();
        assert_eq!(tokens[1].kind, TokenKind::BlockComment);
        assert_eq!(tokens[1].text, "/* oops");
    }

    #[test]
    fn unterminated_string_literal_runs_to_end_of_input() {
        let tokens = tokenize("'oops").unwrap();
        assert_eq!(tokens[0].kind, TokenKind::StringLiteral);
        assert_eq!(tokens[0].text, "'oops");
    }

    #[test]
    fn unexpected_character_is_a_lex_error() {
        let error = tokenize("SELECT @foo").unwrap_err();
        assert_eq!(error.span, Span { start: 7, end: 8 });
    }

    #[test]
    fn full_select_statement() {
        let tokens =
            tokenize("SELECT id, name FROM users WHERE id = 1 ORDER BY id LIMIT 10;").unwrap();
        let kinds: Vec<_> = tokens.iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds,
            vec![
                TokenKind::Keyword(Keyword::Select),
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::Comma),
                TokenKind::Identifier,
                TokenKind::Keyword(Keyword::From),
                TokenKind::Identifier,
                TokenKind::Keyword(Keyword::Where),
                TokenKind::Identifier,
                TokenKind::Operator(Operator::Eq),
                TokenKind::IntegerLiteral,
                TokenKind::Keyword(Keyword::Order),
                TokenKind::Keyword(Keyword::By),
                TokenKind::Identifier,
                TokenKind::Keyword(Keyword::Limit),
                TokenKind::IntegerLiteral,
                TokenKind::Punctuation(Punctuation::Semicolon),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn full_insert_statement() {
        let tokens = tokenize("INSERT INTO users (id, name) VALUES (1, 'Ada')").unwrap();
        let kinds: Vec<_> = tokens.iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds,
            vec![
                TokenKind::Keyword(Keyword::Insert),
                TokenKind::Keyword(Keyword::Into),
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LParen),
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::Comma),
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::RParen),
                TokenKind::Keyword(Keyword::Values),
                TokenKind::Punctuation(Punctuation::LParen),
                TokenKind::IntegerLiteral,
                TokenKind::Punctuation(Punctuation::Comma),
                TokenKind::StringLiteral,
                TokenKind::Punctuation(Punctuation::RParen),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn full_update_statement() {
        let tokens = tokenize("UPDATE users SET name = 'Bob' WHERE id = 2").unwrap();
        let kinds: Vec<_> = tokens.iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds,
            vec![
                TokenKind::Keyword(Keyword::Update),
                TokenKind::Identifier,
                TokenKind::Keyword(Keyword::Set),
                TokenKind::Identifier,
                TokenKind::Operator(Operator::Eq),
                TokenKind::StringLiteral,
                TokenKind::Keyword(Keyword::Where),
                TokenKind::Identifier,
                TokenKind::Operator(Operator::Eq),
                TokenKind::IntegerLiteral,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn full_delete_statement() {
        let tokens = tokenize("DELETE FROM users WHERE id = 3 AND active = false").unwrap();
        let kinds: Vec<_> = tokens.iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds,
            vec![
                TokenKind::Keyword(Keyword::Delete),
                TokenKind::Keyword(Keyword::From),
                TokenKind::Identifier,
                TokenKind::Keyword(Keyword::Where),
                TokenKind::Identifier,
                TokenKind::Operator(Operator::Eq),
                TokenKind::IntegerLiteral,
                TokenKind::Keyword(Keyword::And),
                TokenKind::Identifier,
                TokenKind::Operator(Operator::Eq),
                TokenKind::Keyword(Keyword::False),
                TokenKind::Eof,
            ]
        );
    }
}
