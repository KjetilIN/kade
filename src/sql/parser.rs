use crate::sql::ast::{
    BinaryOperator, DeleteStatement, Expr, InsertStatement, Literal, SelectColumns,
    SelectStatement, Statement, UpdateStatement,
};
use crate::sql::lexer::{Keyword, Operator, Punctuation, Span, Token, TokenKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub span: Span,
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    const fn new(tokens: &'a [Token]) -> Self {
        Self { tokens, pos: 0 }
    }

    const fn current(&self) -> &'a Token {
        &self.tokens[self.pos]
    }

    const fn advance(&mut self) -> &'a Token {
        let token = &self.tokens[self.pos];
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        token
    }

    fn error(&self, message: impl Into<String>) -> ParseError {
        ParseError {
            message: message.into(),
            span: self.current().span,
        }
    }

    fn is_keyword(&self, keyword: Keyword) -> bool {
        self.current().kind == TokenKind::Keyword(keyword)
    }

    fn is_punct(&self, punct: Punctuation) -> bool {
        self.current().kind == TokenKind::Punctuation(punct)
    }

    fn is_operator(&self, operator: Operator) -> bool {
        self.current().kind == TokenKind::Operator(operator)
    }

    fn eat_keyword(&mut self, keyword: Keyword) -> Result<(), ParseError> {
        if self.is_keyword(keyword) {
            self.advance();
            Ok(())
        } else {
            Err(self.error(format!("expected {keyword:?}, found {:?}", self.current().kind)))
        }
    }

    fn eat_punct(&mut self, punct: Punctuation) -> Result<(), ParseError> {
        if self.is_punct(punct) {
            self.advance();
            Ok(())
        } else {
            Err(self.error(format!(
                "expected {punct:?}, found {:?}",
                self.current().kind
            )))
        }
    }

    /// Consumes a trailing `AS alias`, if present. The alias itself isn't
    /// modeled in the AST yet (not part of this issue's scope) — this just
    /// keeps `AS` from breaking the surrounding parse.
    fn skip_optional_as_alias(&mut self) -> Result<(), ParseError> {
        if self.is_keyword(Keyword::As) {
            self.advance();
            self.parse_identifier_segment()?;
        }
        Ok(())
    }

    /// Reads `ident(.ident)*` (e.g. a schema-qualified table/column name),
    /// unquoting any quoted-identifier segments.
    fn parse_qualified_identifier(&mut self) -> Result<String, ParseError> {
        let mut parts = vec![self.parse_identifier_segment()?];
        while self.is_punct(Punctuation::Dot) {
            self.advance();
            parts.push(self.parse_identifier_segment()?);
        }
        Ok(parts.join("."))
    }

    fn parse_identifier_segment(&mut self) -> Result<String, ParseError> {
        let token = self.current();
        match token.kind {
            TokenKind::Identifier => {
                let text = token.text.clone();
                self.advance();
                Ok(text)
            }
            TokenKind::QuotedIdentifier => {
                let inner = token
                    .text
                    .strip_prefix('"')
                    .and_then(|t| t.strip_suffix('"'))
                    .unwrap_or(&token.text)
                    .replace("\"\"", "\"");
                self.advance();
                Ok(inner)
            }
            _ => Err(self.error(format!("expected an identifier, found {:?}", token.kind))),
        }
    }

    fn parse_literal(&mut self) -> Result<Literal, ParseError> {
        let token = self.current();
        let literal = match token.kind {
            TokenKind::IntegerLiteral => Literal::Integer(token.text.clone()),
            TokenKind::FloatLiteral => Literal::Float(token.text.clone()),
            TokenKind::StringLiteral => {
                Literal::String(token.unescaped_string_value().unwrap_or_default())
            }
            TokenKind::Keyword(Keyword::True) => Literal::Boolean(true),
            TokenKind::Keyword(Keyword::False) => Literal::Boolean(false),
            TokenKind::Keyword(Keyword::Null) => Literal::Null,
            _ => return Err(self.error(format!("expected a literal, found {:?}", token.kind))),
        };
        self.advance();
        Ok(literal)
    }

    // expr := or_expr
    fn parse_expr(&mut self) -> Result<Expr, ParseError> {
        self.parse_or_expr()
    }

    fn parse_or_expr(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_and_expr()?;
        while self.is_keyword(Keyword::Or) {
            self.advance();
            let right = self.parse_and_expr()?;
            left = Expr::BinaryOp {
                left: Box::new(left),
                op: BinaryOperator::Or,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_and_expr(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_not_expr()?;
        while self.is_keyword(Keyword::And) {
            self.advance();
            let right = self.parse_not_expr()?;
            left = Expr::BinaryOp {
                left: Box::new(left),
                op: BinaryOperator::And,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_not_expr(&mut self) -> Result<Expr, ParseError> {
        if self.is_keyword(Keyword::Not) {
            self.advance();
            let inner = self.parse_not_expr()?;
            return Ok(Expr::Not(Box::new(inner)));
        }
        self.parse_comparison_expr()
    }

    fn parse_comparison_expr(&mut self) -> Result<Expr, ParseError> {
        let left = self.parse_primary_expr()?;
        let op = match self.current().kind {
            TokenKind::Operator(Operator::Eq) => BinaryOperator::Eq,
            TokenKind::Operator(Operator::NotEq) => BinaryOperator::NotEq,
            TokenKind::Operator(Operator::Lt) => BinaryOperator::Lt,
            TokenKind::Operator(Operator::Gt) => BinaryOperator::Gt,
            TokenKind::Operator(Operator::Le) => BinaryOperator::Le,
            TokenKind::Operator(Operator::Ge) => BinaryOperator::Ge,
            _ => return Ok(left),
        };
        self.advance();
        let right = self.parse_primary_expr()?;
        Ok(Expr::BinaryOp {
            left: Box::new(left),
            op,
            right: Box::new(right),
        })
    }

    fn parse_primary_expr(&mut self) -> Result<Expr, ParseError> {
        if self.is_punct(Punctuation::LParen) {
            self.advance();
            let inner = self.parse_expr()?;
            self.eat_punct(Punctuation::RParen)?;
            return Ok(Expr::Paren(Box::new(inner)));
        }
        if self.is_keyword(Keyword::Not) {
            self.advance();
            let inner = self.parse_primary_expr()?;
            return Ok(Expr::Not(Box::new(inner)));
        }
        match self.current().kind {
            TokenKind::Identifier | TokenKind::QuotedIdentifier => {
                Ok(Expr::Identifier(self.parse_qualified_identifier()?))
            }
            TokenKind::IntegerLiteral
            | TokenKind::FloatLiteral
            | TokenKind::StringLiteral
            | TokenKind::Keyword(Keyword::True | Keyword::False | Keyword::Null) => {
                Ok(Expr::Literal(self.parse_literal()?))
            }
            _ => Err(self.error(format!(
                "expected an identifier, literal or '(', found {:?}",
                self.current().kind
            ))),
        }
    }

    fn parse_where_clause(&mut self) -> Result<Option<Expr>, ParseError> {
        if self.is_keyword(Keyword::Where) {
            self.advance();
            Ok(Some(self.parse_expr()?))
        } else {
            Ok(None)
        }
    }

    fn parse_select(&mut self) -> Result<Statement, ParseError> {
        self.eat_keyword(Keyword::Select)?;

        let columns = if self.is_operator(Operator::Star) {
            self.advance();
            SelectColumns::All
        } else {
            let mut columns = vec![self.parse_qualified_identifier()?];
            self.skip_optional_as_alias()?;
            while self.is_punct(Punctuation::Comma) {
                self.advance();
                columns.push(self.parse_qualified_identifier()?);
                self.skip_optional_as_alias()?;
            }
            SelectColumns::Columns(columns)
        };

        self.eat_keyword(Keyword::From)?;
        let from = self.parse_qualified_identifier()?;
        self.skip_optional_as_alias()?;
        let where_clause = self.parse_where_clause()?;

        let mut order_by = Vec::new();
        if self.is_keyword(Keyword::Order) {
            self.advance();
            self.eat_keyword(Keyword::By)?;
            order_by.push(self.parse_qualified_identifier()?);
            while self.is_punct(Punctuation::Comma) {
                self.advance();
                order_by.push(self.parse_qualified_identifier()?);
            }
        }

        let limit = if self.is_keyword(Keyword::Limit) {
            self.advance();
            let token = self.current();
            let TokenKind::IntegerLiteral = token.kind else {
                return Err(self.error(format!(
                    "expected an integer after LIMIT, found {:?}",
                    token.kind
                )));
            };
            let text = token.text.clone();
            self.advance();
            Some(text.parse::<i64>().map_err(|_| ParseError {
                message: format!("LIMIT value {text:?} is out of range"),
                span: token.span,
            })?)
        } else {
            None
        };

        Ok(Statement::Select(SelectStatement {
            columns,
            from,
            where_clause,
            order_by,
            limit,
        }))
    }

    fn parse_insert(&mut self) -> Result<Statement, ParseError> {
        self.eat_keyword(Keyword::Insert)?;
        self.eat_keyword(Keyword::Into)?;
        let table = self.parse_qualified_identifier()?;

        let mut columns = Vec::new();
        if self.is_punct(Punctuation::LParen) {
            self.advance();
            columns.push(self.parse_identifier_segment()?);
            while self.is_punct(Punctuation::Comma) {
                self.advance();
                columns.push(self.parse_identifier_segment()?);
            }
            self.eat_punct(Punctuation::RParen)?;
        }

        self.eat_keyword(Keyword::Values)?;
        let mut values = vec![self.parse_value_tuple()?];
        while self.is_punct(Punctuation::Comma) {
            self.advance();
            values.push(self.parse_value_tuple()?);
        }

        Ok(Statement::Insert(InsertStatement {
            table,
            columns,
            values,
        }))
    }

    fn parse_value_tuple(&mut self) -> Result<Vec<Literal>, ParseError> {
        self.eat_punct(Punctuation::LParen)?;
        let mut values = vec![self.parse_literal()?];
        while self.is_punct(Punctuation::Comma) {
            self.advance();
            values.push(self.parse_literal()?);
        }
        self.eat_punct(Punctuation::RParen)?;
        Ok(values)
    }

    fn parse_update(&mut self) -> Result<Statement, ParseError> {
        self.eat_keyword(Keyword::Update)?;
        let table = self.parse_qualified_identifier()?;
        self.eat_keyword(Keyword::Set)?;

        let mut assignments = vec![self.parse_assignment()?];
        while self.is_punct(Punctuation::Comma) {
            self.advance();
            assignments.push(self.parse_assignment()?);
        }

        let where_clause = self.parse_where_clause()?;

        Ok(Statement::Update(UpdateStatement {
            table,
            assignments,
            where_clause,
        }))
    }

    fn parse_assignment(&mut self) -> Result<(String, Expr), ParseError> {
        let column = self.parse_identifier_segment()?;
        if !self.is_operator(Operator::Eq) {
            return Err(self.error(format!(
                "expected '=' in SET assignment, found {:?}",
                self.current().kind
            )));
        }
        self.advance();
        let value = self.parse_primary_expr()?;
        Ok((column, value))
    }

    fn parse_delete(&mut self) -> Result<Statement, ParseError> {
        self.eat_keyword(Keyword::Delete)?;
        self.eat_keyword(Keyword::From)?;
        let table = self.parse_qualified_identifier()?;
        let where_clause = self.parse_where_clause()?;

        Ok(Statement::Delete(DeleteStatement {
            table,
            where_clause,
        }))
    }

    fn parse_statement(&mut self) -> Result<Statement, ParseError> {
        match self.current().kind {
            TokenKind::Keyword(Keyword::Select) => self.parse_select(),
            TokenKind::Keyword(Keyword::Insert) => self.parse_insert(),
            TokenKind::Keyword(Keyword::Update) => self.parse_update(),
            TokenKind::Keyword(Keyword::Delete) => self.parse_delete(),
            _ => Err(self.error(format!(
                "expected SELECT, INSERT, UPDATE or DELETE, found {:?}",
                self.current().kind
            ))),
        }
    }
}

/// Parses a single SELECT/INSERT/UPDATE/DELETE statement from a lexer token
/// stream (comment tokens are ignored). Out of scope by design: JOINs,
/// subqueries, CTEs, window functions, GROUP BY/HAVING, and multiple
/// statements in one input (a trailing `;` is allowed, but anything after it
/// is a parse error).
pub fn parse(tokens: &[Token]) -> Result<Statement, ParseError> {
    let filtered: Vec<Token> = tokens
        .iter()
        .filter(|t| !matches!(t.kind, TokenKind::LineComment | TokenKind::BlockComment))
        .cloned()
        .collect();

    let mut parser = Parser::new(&filtered);
    let statement = parser.parse_statement()?;

    if parser.is_punct(Punctuation::Semicolon) {
        parser.advance();
    }
    if parser.current().kind != TokenKind::Eof {
        return Err(parser.error(format!(
            "unexpected trailing input: {:?}",
            parser.current().kind
        )));
    }

    Ok(statement)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::sql::lexer::tokenize;

    fn parse_sql(sql: &str) -> Result<Statement, ParseError> {
        parse(&tokenize(sql).unwrap())
    }

    #[test]
    fn parses_simple_select() {
        let statement = parse_sql("SELECT id, name FROM users").unwrap();
        assert_eq!(
            statement,
            Statement::Select(SelectStatement {
                columns: SelectColumns::Columns(vec!["id".to_string(), "name".to_string()]),
                from: "users".to_string(),
                where_clause: None,
                order_by: vec![],
                limit: None,
            })
        );
    }

    #[test]
    fn parses_select_star_with_where_order_and_limit() {
        let statement =
            parse_sql("SELECT * FROM users WHERE id = 1 ORDER BY name LIMIT 10").unwrap();
        let Statement::Select(select) = statement else {
            panic!("expected a SELECT statement");
        };
        assert_eq!(select.columns, SelectColumns::All);
        assert_eq!(select.from, "users");
        assert_eq!(
            select.where_clause,
            Some(Expr::BinaryOp {
                left: Box::new(Expr::Identifier("id".to_string())),
                op: BinaryOperator::Eq,
                right: Box::new(Expr::Literal(Literal::Integer("1".to_string()))),
            })
        );
        assert_eq!(select.order_by, vec!["name".to_string()]);
        assert_eq!(select.limit, Some(10));
    }

    #[test]
    fn parses_select_with_qualified_table_and_dotted_column() {
        let statement = parse_sql("SELECT u.id FROM public.users AS u").unwrap();
        let Statement::Select(select) = statement else {
            panic!("expected a SELECT statement");
        };
        assert_eq!(
            select.columns,
            SelectColumns::Columns(vec!["u.id".to_string()])
        );
        // `AS u` isn't modeled as an alias yet (out of scope); it just needs
        // to not break parsing of the qualified FROM target.
        assert_eq!(select.from, "public.users");
    }

    #[test]
    fn parses_where_with_and_or_not_and_parens() {
        let statement =
            parse_sql("SELECT id FROM t WHERE NOT (a = 1 AND b = 2) OR c <> 3").unwrap();
        let Statement::Select(select) = statement else {
            panic!("expected a SELECT statement");
        };
        assert!(select.where_clause.is_some());
    }

    #[test]
    fn parses_insert_with_columns_and_multiple_tuples() {
        let statement =
            parse_sql("INSERT INTO users (id, name) VALUES (1, 'Ada'), (2, 'Bob')").unwrap();
        assert_eq!(
            statement,
            Statement::Insert(InsertStatement {
                table: "users".to_string(),
                columns: vec!["id".to_string(), "name".to_string()],
                values: vec![
                    vec![
                        Literal::Integer("1".to_string()),
                        Literal::String("Ada".to_string())
                    ],
                    vec![
                        Literal::Integer("2".to_string()),
                        Literal::String("Bob".to_string())
                    ],
                ],
            })
        );
    }

    #[test]
    fn parses_insert_without_column_list() {
        let statement = parse_sql("INSERT INTO t VALUES (1, true, null)").unwrap();
        assert_eq!(
            statement,
            Statement::Insert(InsertStatement {
                table: "t".to_string(),
                columns: vec![],
                values: vec![vec![
                    Literal::Integer("1".to_string()),
                    Literal::Boolean(true),
                    Literal::Null,
                ]],
            })
        );
    }

    #[test]
    fn parses_update_with_multiple_assignments_and_where() {
        let statement = parse_sql("UPDATE users SET name = 'Bob', active = false WHERE id = 1")
            .unwrap();
        assert_eq!(
            statement,
            Statement::Update(UpdateStatement {
                table: "users".to_string(),
                assignments: vec![
                    (
                        "name".to_string(),
                        Expr::Literal(Literal::String("Bob".to_string()))
                    ),
                    (
                        "active".to_string(),
                        Expr::Literal(Literal::Boolean(false))
                    ),
                ],
                where_clause: Some(Expr::BinaryOp {
                    left: Box::new(Expr::Identifier("id".to_string())),
                    op: BinaryOperator::Eq,
                    right: Box::new(Expr::Literal(Literal::Integer("1".to_string()))),
                }),
            })
        );
    }

    #[test]
    fn parses_delete_without_where() {
        let statement = parse_sql("DELETE FROM users").unwrap();
        assert_eq!(
            statement,
            Statement::Delete(DeleteStatement {
                table: "users".to_string(),
                where_clause: None,
            })
        );
    }

    #[test]
    fn parses_delete_with_where() {
        let statement = parse_sql("DELETE FROM users WHERE id = 1").unwrap();
        let Statement::Delete(delete) = statement else {
            panic!("expected a DELETE statement");
        };
        assert!(delete.where_clause.is_some());
    }

    #[test]
    fn rejects_statement_not_starting_with_a_known_keyword() {
        let error = parse_sql("MERGE INTO t").unwrap_err();
        assert!(error.message.contains("expected SELECT"));
    }

    #[test]
    fn rejects_select_missing_from() {
        let error = parse_sql("SELECT id").unwrap_err();
        assert!(error.message.contains("From"));
    }

    #[test]
    fn rejects_unterminated_parenthesis() {
        let error = parse_sql("SELECT id FROM t WHERE (a = 1").unwrap_err();
        assert!(error.message.contains("RParen"));
    }

    #[test]
    fn rejects_trailing_input_after_statement() {
        let error = parse_sql("SELECT id FROM t; SELECT id FROM t").unwrap_err();
        assert!(error.message.contains("trailing"));
    }

    #[test]
    fn allows_single_trailing_semicolon() {
        assert!(parse_sql("DELETE FROM t;").is_ok());
    }
}
