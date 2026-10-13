pub mod autocomplete;
pub mod lexer;
pub mod statements;

// `sql::ast` is consumed by `sql::parser`; `sql::parser` itself isn't called
// by any non-test code yet — #79 (inline syntax-error markers) is its first
// consumer, still to come in this batch.
#[allow(dead_code)]
pub mod ast;
#[allow(dead_code)]
pub mod parser;
