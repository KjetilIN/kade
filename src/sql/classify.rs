//! One place that decides what a statement does — read, change rows, or
//! change the schema — and which tables it targets (#129). Shared by the
//! agent's tools and the editor's no-WHERE warning so the two can't drift.

use crate::sql::statements::split_statements;

/// First words of statements that only read. `WITH` can still hide a
/// data-modifying CTE — that's caught by the read-only transaction, not here.
const READ_ONLY_LEADING_WORDS: &[&str] = &["SELECT", "VALUES", "WITH", "EXPLAIN", "SHOW", "TABLE"];

/// First words of statements that change rows but not the schema.
const MUTATING_LEADING_WORDS: &[&str] = &["INSERT", "UPDATE", "DELETE", "MERGE"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StatementKind {
    ReadOnly,
    /// INSERT/UPDATE/DELETE/MERGE.
    Mutating,
    /// DDL, DROP, TRUNCATE — or anything that can't be classified.
    Destructive,
}

/// The highest kind among the statements in `sql`. Anything unrecognized
/// counts as destructive. This is a first filter, not the safety boundary:
/// when the lexer can't split `sql` it comes back as one statement, so only
/// its first word is seen — the read-only transaction is what guarantees
/// nothing is written.
pub fn classify_sql(sql: &str) -> StatementKind {
    split_statements(sql)
        .iter()
        .map(|statement| classify_statement(statement))
        .max()
        .unwrap_or(StatementKind::ReadOnly)
}

/// Looks only at the statement's first word. Kade's lexer doesn't cover all
/// of Postgres (e.g. `::` casts), so a full tokenize would wrongly reject
/// ordinary reads.
pub fn classify_statement(statement: &str) -> StatementKind {
    let rest = skip_leading_comments(statement);
    if rest.is_empty() {
        return StatementKind::ReadOnly;
    }
    let word_end = rest
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(rest.len());
    let word = &rest[..word_end];
    let is = |words: &[&str]| words.iter().any(|w| w.eq_ignore_ascii_case(word));

    if word.is_empty() {
        StatementKind::Destructive
    } else if is(READ_ONLY_LEADING_WORDS) {
        StatementKind::ReadOnly
    } else if is(MUTATING_LEADING_WORDS) {
        StatementKind::Mutating
    } else {
        StatementKind::Destructive
    }
}

/// The tables a single write statement targets, as written (quotes and
/// schema prefix kept). Empty when the statement isn't one of the shapes
/// below or the name can't be read — callers show that as "unknown", never
/// as "nothing affected".
///
/// Only the statement's head is scanned, for the same reason as
/// [`classify_statement`]: the target always comes before anything Kade's
/// lexer might trip on.
pub fn affected_tables(statement: &str) -> Vec<String> {
    let mut head = HeadWords::new(skip_leading_comments(statement)).peekable();
    let head = &mut head;

    if eat(head, "INSERT") || eat(head, "MERGE") {
        if eat(head, "INTO") {
            return qualified_name(head).into_iter().collect();
        }
    } else if eat(head, "UPDATE") {
        eat(head, "ONLY");
        return qualified_name(head).into_iter().collect();
    } else if eat(head, "DELETE") {
        if eat(head, "FROM") {
            eat(head, "ONLY");
            return qualified_name(head).into_iter().collect();
        }
    } else if eat(head, "TRUNCATE") {
        eat(head, "TABLE");
        eat(head, "ONLY");
        return name_list(head);
    } else if eat(head, "DROP") {
        if eat(head, "TABLE") && if_exists(head) {
            return name_list(head);
        }
    } else if eat(head, "ALTER") {
        if eat(head, "TABLE") && if_exists(head) {
            eat(head, "ONLY");
            return qualified_name(head).into_iter().collect();
        }
    } else if eat(head, "CREATE") {
        let _ = eat(head, "TEMP") || eat(head, "TEMPORARY") || eat(head, "UNLOGGED");
        if eat(head, "TABLE") && if_exists(head) {
            return qualified_name(head).into_iter().collect();
        }
    }
    Vec::new()
}

type Head<'a> = std::iter::Peekable<HeadWords<'a>>;

/// Consumes the next word if it's `wanted` (case-insensitive).
fn eat(head: &mut Head<'_>, wanted: &str) -> bool {
    head.next_if(|w| matches!(w, HeadItem::Word(word) if word.eq_ignore_ascii_case(wanted)))
        .is_some()
}

/// Skips an optional `IF EXISTS` / `IF NOT EXISTS`; false if it's malformed.
fn if_exists(head: &mut Head<'_>) -> bool {
    if !eat(head, "IF") {
        return true;
    }
    eat(head, "NOT");
    eat(head, "EXISTS")
}

/// A comma-separated list of names, as in `DROP TABLE a, b`.
fn name_list(head: &mut Head<'_>) -> Vec<String> {
    let mut names = Vec::new();
    while let Some(name) = qualified_name(head) {
        names.push(name);
        if head.next_if_eq(&HeadItem::Comma).is_none() {
            break;
        }
    }
    names
}

/// `name` or `schema.name`, either part optionally double-quoted.
fn qualified_name(head: &mut Head<'_>) -> Option<String> {
    let Some(HeadItem::Word(mut name)) = head.next() else {
        return None;
    };
    while head.next_if_eq(&HeadItem::Dot).is_some() {
        let Some(HeadItem::Word(part)) = head.next() else {
            return None;
        };
        name = format!("{name}.{part}");
    }
    Some(name)
}

#[derive(Debug, PartialEq, Eq)]
enum HeadItem {
    /// A bare word or a double-quoted identifier, quotes kept.
    Word(String),
    Dot,
    Comma,
}

/// Reads words, quoted identifiers, dots and commas from the start of a
/// statement, stopping at the first thing that isn't one of those.
struct HeadWords<'a> {
    rest: &'a str,
}

impl<'a> HeadWords<'a> {
    const fn new(sql: &'a str) -> Self {
        Self { rest: sql }
    }
}

impl Iterator for HeadWords<'_> {
    type Item = HeadItem;

    fn next(&mut self) -> Option<HeadItem> {
        self.rest = skip_leading_comments(self.rest);
        let first = self.rest.chars().next()?;
        let (item, len) = match first {
            '.' => (HeadItem::Dot, 1),
            ',' => (HeadItem::Comma, 1),
            '"' => {
                // `""` inside a quoted identifier is an escaped quote.
                let mut end = None;
                let mut chars = self.rest.char_indices().skip(1).peekable();
                while let Some((index, c)) = chars.next() {
                    if c == '"' && chars.next_if(|&(_, c)| c == '"').is_none() {
                        end = Some(index + 1);
                        break;
                    }
                }
                let end = end?;
                (HeadItem::Word(self.rest[..end].to_string()), end)
            }
            c if c.is_alphabetic() || c == '_' => {
                let end = self
                    .rest
                    .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
                    .unwrap_or(self.rest.len());
                (HeadItem::Word(self.rest[..end].to_string()), end)
            }
            _ => return None,
        };
        self.rest = &self.rest[len..];
        Some(item)
    }
}

fn skip_leading_comments(mut sql: &str) -> &str {
    loop {
        sql = sql.trim_start();
        if let Some(after) = sql.strip_prefix("--") {
            sql = after.split_once('\n').map_or("", |(_, rest)| rest);
        } else if let Some(after) = sql.strip_prefix("/*") {
            sql = after.split_once("*/").map_or("", |(_, rest)| rest);
        } else {
            return sql;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statements_without_any_code_classify_as_read_only() {
        assert_eq!(classify_sql(""), StatementKind::ReadOnly);
        assert_eq!(classify_sql("-- just a comment"), StatementKind::ReadOnly);
    }

    #[test]
    fn common_postgres_reads_classify_as_read_only() {
        for sql in [
            "SELECT id::text FROM users",
            "SELECT data->>'name' FROM events",
            "SELECT * FROM users WHERE email ILIKE '%@example.com'",
            "SELECT now() - interval '1 day'",
            "SELECT $$quoted$$",
            "SELECT ARRAY[1, 2]",
        ] {
            assert_eq!(classify_sql(sql), StatementKind::ReadOnly, "{sql}");
        }
    }

    #[test]
    fn statements_not_starting_with_a_word_classify_as_destructive() {
        assert_eq!(classify_sql("(SELECT 1)"), StatementKind::Destructive);
        assert_eq!(classify_sql("\\d users"), StatementKind::Destructive);
    }

    #[test]
    fn leading_comments_are_skipped() {
        assert_eq!(
            classify_sql("/* note */ -- more\nDELETE FROM users"),
            StatementKind::Mutating
        );
        assert_eq!(classify_sql("/* unterminated"), StatementKind::ReadOnly);
    }

    #[test]
    fn reads_classify_as_read_only() {
        for sql in [
            "SELECT 1",
            "select * from users",
            "-- comment\nSELECT 1",
            "WITH t AS (SELECT 1) SELECT * FROM t",
            "EXPLAIN SELECT 1",
            "SHOW search_path",
            "TABLE users",
            "VALUES (1)",
        ] {
            assert_eq!(classify_sql(sql), StatementKind::ReadOnly, "{sql}");
        }
    }

    #[test]
    fn row_changes_classify_as_mutating() {
        for sql in [
            "INSERT INTO users (id) VALUES (1)",
            "UPDATE users SET a = 1",
            "DELETE FROM users",
            "MERGE INTO users USING staged ON users.id = staged.id WHEN MATCHED THEN DELETE",
            "delete from users",
        ] {
            assert_eq!(classify_sql(sql), StatementKind::Mutating, "{sql}");
        }
    }

    #[test]
    fn schema_changes_and_unknown_statements_classify_as_destructive() {
        for sql in [
            "DROP TABLE users",
            "TRUNCATE users",
            "ALTER TABLE users ADD COLUMN a int",
            "CREATE TABLE t (id int)",
            "GRANT ALL ON users TO bob",
            "VACUUM",
        ] {
            assert_eq!(classify_sql(sql), StatementKind::Destructive, "{sql}");
        }
    }

    #[test]
    fn the_most_dangerous_statement_wins() {
        assert_eq!(
            classify_sql("SELECT 1; DROP TABLE users"),
            StatementKind::Destructive
        );
        assert_eq!(
            classify_sql("SELECT 1; DELETE FROM users"),
            StatementKind::Mutating
        );
    }

    #[test]
    fn row_changes_name_their_table() {
        for (sql, table) in [
            ("INSERT INTO users (id) VALUES (1)", "users"),
            ("UPDATE users SET a = 1 WHERE id = 1", "users"),
            ("UPDATE ONLY users SET a = 1", "users"),
            ("DELETE FROM users WHERE id = 1", "users"),
            ("MERGE INTO users USING staged ON true", "users"),
            ("-- why\ndelete from users", "users"),
            ("UPDATE users SET a = b::int", "users"),
        ] {
            assert_eq!(affected_tables(sql), vec![table.to_string()], "{sql}");
        }
    }

    #[test]
    fn schema_qualified_and_quoted_names_are_kept_whole() {
        assert_eq!(
            affected_tables("DELETE FROM app.users"),
            vec!["app.users".to_string()]
        );
        assert_eq!(
            affected_tables(r#"UPDATE "App"."User ""x""" SET a = 1"#),
            vec![r#""App"."User ""x""""#.to_string()]
        );
    }

    #[test]
    fn schema_changes_name_their_tables() {
        for (sql, tables) in [
            ("DROP TABLE users", vec!["users"]),
            ("DROP TABLE IF EXISTS a, app.b CASCADE", vec!["a", "app.b"]),
            ("TRUNCATE users", vec!["users"]),
            ("TRUNCATE TABLE ONLY a, b", vec!["a", "b"]),
            (
                "ALTER TABLE IF EXISTS users ADD COLUMN a int",
                vec!["users"],
            ),
            ("CREATE TABLE t (id int)", vec!["t"]),
            ("CREATE TEMP TABLE IF NOT EXISTS t (id int)", vec!["t"]),
        ] {
            assert_eq!(affected_tables(sql), tables, "{sql}");
        }
    }

    #[test]
    fn unknown_targets_come_back_empty() {
        for sql in [
            "SELECT * FROM users",
            "DROP INDEX users_idx",
            "CREATE VIEW v AS SELECT 1",
            "DELETE users",
            "GRANT ALL ON users TO bob",
            "",
        ] {
            assert!(affected_tables(sql).is_empty(), "{sql}");
        }
    }

    #[test]
    fn an_unterminated_block_comment_hides_the_rest() {
        assert_eq!(skip_leading_comments("/* never closed SELECT 1"), "");
        assert_eq!(
            classify_statement("/* never closed DROP TABLE x"),
            StatementKind::ReadOnly
        );
    }

    #[test]
    fn a_line_comment_without_a_newline_hides_the_rest() {
        assert_eq!(skip_leading_comments("-- DROP TABLE x"), "");
    }

    #[test]
    fn an_unterminated_quoted_name_has_no_target() {
        assert!(affected_tables("DELETE FROM \"orders").is_empty());
    }

    #[test]
    fn escaped_quotes_stay_inside_a_quoted_name() {
        assert_eq!(
            affected_tables("UPDATE \"a\"\"b\" SET x = 1"),
            ["\"a\"\"b\""]
        );
    }
}
