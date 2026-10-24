//! Finds the tables a SQL statement reads or writes, for showing which
//! tables the agent touched (#211). A light scan rather than a parse: it
//! reads the names after `FROM`, `JOIN`, `UPDATE`, `INTO` and `TABLE` (and
//! after commas in a `FROM` list), skips strings, comments and subqueries in
//! table position, and leaves out names the statement defines itself with
//! `WITH`. Good enough to light up a diagram; not a security boundary.

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    /// A bare word, lower-cased.
    Word(String),
    /// A `"quoted"` identifier, kept as written.
    Quoted(String),
    Punct(char),
}

/// Keywords that end a `FROM` list, so a comma after them isn't another
/// table.
const END_OF_FROM: [&str; 20] = [
    "where",
    "group",
    "order",
    "limit",
    "having",
    "window",
    "union",
    "except",
    "intersect",
    "returning",
    "set",
    "on",
    "using",
    "offset",
    "fetch",
    "for",
    "values",
    "select",
    "do",
    "conflict",
];

/// Words that may sit between a table keyword and the table's name.
const NAME_PREFIXES: [&str; 3] = ["only", "lateral", "if"];

fn tokenize(sql: &str) -> Vec<Token> {
    let chars: Vec<char> = sql.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c.is_whitespace() {
            i += 1;
        } else if c == '-' && next == Some('-') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            i += 2;
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            i += 2;
        } else if c == '\'' {
            i += 1;
            while i < chars.len() {
                if chars[i] == '\'' && chars.get(i + 1) == Some(&'\'') {
                    i += 2;
                } else if chars[i] == '\'' {
                    break;
                } else {
                    i += 1;
                }
            }
            i += 1;
        } else if c == '"' {
            let mut name = String::new();
            i += 1;
            while i < chars.len() {
                if chars[i] == '"' && chars.get(i + 1) == Some(&'"') {
                    name.push('"');
                    i += 2;
                } else if chars[i] == '"' {
                    break;
                } else {
                    name.push(chars[i]);
                    i += 1;
                }
            }
            i += 1;
            tokens.push(Token::Quoted(name));
        } else if c == '$' {
            // A dollar-quoted string ($$…$$ or $tag$…$tag$), or a parameter.
            let start = i;
            let mut end = i + 1;
            while end < chars.len() && (chars[end].is_alphanumeric() || chars[end] == '_') {
                end += 1;
            }
            if chars.get(end) == Some(&'$') {
                let tag: String = chars[start..=end].iter().collect();
                let tag: Vec<char> = tag.chars().collect();
                i = end + 1;
                while i < chars.len() && chars[i..].iter().take(tag.len()).ne(tag.iter()) {
                    i += 1;
                }
                i += tag.len();
            } else {
                i = end;
            }
        } else if c.is_alphanumeric() || c == '_' {
            let start = i;
            while i < chars.len()
                && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '$')
            {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            tokens.push(Token::Word(word.to_lowercase()));
        } else {
            tokens.push(Token::Punct(c));
            i += 1;
        }
    }
    tokens
}

fn name_part(token: Option<&Token>) -> Option<String> {
    match token? {
        Token::Word(word) => Some(word.clone()),
        Token::Quoted(name) => Some(name.clone()),
        Token::Punct(_) => None,
    }
}

fn is_word(token: Option<&Token>, word: &str) -> bool {
    matches!(token, Some(Token::Word(w)) if w == word)
}

/// The names (`table` or `schema.table`) of the tables `sql` refers to, in
/// order of first appearance, without duplicates.
pub fn referenced_tables(sql: &str) -> Vec<String> {
    let tokens = tokenize(sql);
    let mut found: Vec<String> = Vec::new();
    let mut defined: Vec<String> = Vec::new();
    let mut depth = 0_i32;
    // Depth of the FROM list a comma would continue, if any. Parentheses
    // start a fresh context, restored when they close.
    let mut from_list: Option<i32> = None;
    let mut outer: Vec<Option<i32>> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let token = &tokens[i];
        let mut table_at = None;
        match token {
            Token::Punct('(') => {
                outer.push(from_list.take());
                depth += 1;
            }
            Token::Punct(')') => {
                depth -= 1;
                from_list = outer.pop().flatten();
            }
            Token::Punct(',') if from_list == Some(depth) => table_at = Some((i + 1, false)),
            Token::Word(word) => match word.as_str() {
                "from" | "join" => {
                    from_list = Some(depth);
                    table_at = Some((i + 1, false));
                }
                // A column list may follow these (`INSERT INTO t (a, b)`).
                "update" | "into" | "table" => table_at = Some((i + 1, true)),
                "with" | "recursive" => {
                    // `WITH name AS (` and `, name AS (` define CTE names.
                    if let Some(name) = name_part(tokens.get(i + 1)) {
                        if is_word(tokens.get(i + 2), "as")
                            || matches!(tokens.get(i + 2), Some(Token::Punct('(')))
                        {
                            defined.push(name);
                        }
                    }
                }
                _ if END_OF_FROM.contains(&word.as_str()) && from_list == Some(depth) => {
                    from_list = None;
                }
                _ => {}
            },
            Token::Punct(',') => {
                // `, name AS (` after a CTE defines another CTE.
                if let (Some(name), true) = (
                    name_part(tokens.get(i + 1)),
                    is_word(tokens.get(i + 2), "as")
                        && matches!(tokens.get(i + 3), Some(Token::Punct('('))),
                ) {
                    defined.push(name);
                }
            }
            Token::Quoted(_) | Token::Punct(_) => {}
        }

        if let Some((mut at, paren_allowed)) = table_at {
            while tokens
                .get(at)
                .is_some_and(|t| matches!(t, Token::Word(w) if NAME_PREFIXES.contains(&w.as_str()) || w == "not" || w == "exists"))
            {
                at += 1;
            }
            if let Some(first) = name_part(tokens.get(at)) {
                let is_keyword_word = matches!(tokens.get(at), Some(Token::Word(w)) if w == "select" || w == "values");
                let mut name = first;
                let mut end = at + 1;
                if matches!(tokens.get(end), Some(Token::Punct('.'))) {
                    if let Some(second) = name_part(tokens.get(end + 1)) {
                        name = format!("{name}.{second}");
                        end += 2;
                    }
                }
                // A function call in table position (`FROM generate_series(…)`).
                let is_call = !paren_allowed && matches!(tokens.get(end), Some(Token::Punct('(')));
                if !is_keyword_word && !is_call && !found.contains(&name) {
                    found.push(name);
                }
            }
        }
        i += 1;
    }
    found.retain(|name| !defined.contains(name));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_from_and_join_targets_with_aliases() {
        assert_eq!(
            referenced_tables(
                "SELECT o.id FROM orders o JOIN customers AS c ON c.id = o.customer_id \
                 LEFT JOIN public.addresses a ON a.id = o.billing_address_id WHERE o.id > 3"
            ),
            ["orders", "customers", "public.addresses"]
        );
    }

    #[test]
    fn comma_joins_continue_the_from_list_but_not_the_select_list() {
        assert_eq!(
            referenced_tables("SELECT a.x, b.y FROM a, b WHERE a.id = b.id"),
            ["a", "b"]
        );
        assert_eq!(
            referenced_tables("SELECT x FROM a WHERE y IN (1, 2) ORDER BY x, y"),
            ["a"]
        );
    }

    #[test]
    fn quoted_names_keep_their_case_and_names_are_unique() {
        assert_eq!(
            referenced_tables(
                r#"SELECT * FROM "Sales"."Order Items" s JOIN users u ON true JOIN users v ON true"#
            ),
            ["Sales.Order Items", "users"]
        );
    }

    #[test]
    fn strings_comments_and_dollar_quotes_are_skipped() {
        assert_eq!(
            referenced_tables(
                "SELECT 'from fake' -- from comment\n /* join other */ FROM real_one \
                 WHERE note = $$ from nope $$"
            ),
            ["real_one"]
        );
    }

    #[test]
    fn subqueries_functions_and_ctes_are_not_tables() {
        assert_eq!(
            referenced_tables(
                "WITH recent AS (SELECT * FROM orders), totals AS (SELECT 1) \
                 SELECT * FROM recent JOIN (SELECT id FROM customers) c ON true, \
                 generate_series(1, 3) g JOIN totals ON true"
            ),
            ["orders", "customers"]
        );
    }

    #[test]
    fn writes_name_their_target_table() {
        assert_eq!(
            referenced_tables("INSERT INTO audit_log (x) VALUES (1)"),
            ["audit_log"]
        );
        assert_eq!(
            referenced_tables("UPDATE ONLY orders SET total = 0 FROM customers WHERE true"),
            ["orders", "customers"]
        );
        assert_eq!(referenced_tables("DELETE FROM sessions"), ["sessions"]);
        assert_eq!(referenced_tables("TABLE products"), ["products"]);
    }

    #[test]
    fn a_subquery_in_the_from_list_doesnt_end_it() {
        assert_eq!(
            referenced_tables("SELECT * FROM (SELECT 1 FROM a) x, b WHERE true"),
            ["a", "b"]
        );
    }
}
