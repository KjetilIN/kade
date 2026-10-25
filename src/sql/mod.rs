//! SQL as text: tokenizing, a small parser, splitting a submission into
//! statements, classifying what a statement does, highlighting and
//! autocomplete. Nothing here talks to a database.

pub mod ast;
pub mod autocomplete;
pub mod classify;
pub mod edit_distance;
pub mod highlight;
pub mod ident;
pub mod lexer;
pub mod parser;
pub mod span;
pub mod statements;
pub mod tables;
