//! Shared helpers for the Rust e2e suite (`tests/e2e_*.rs`).
//!
//! Each `e2e_*.rs` file pulls this in with `mod support;`. This file lives in
//! `tests/support/mod.rs` (a subdirectory) specifically so Cargo does not
//! treat it as its own standalone test binary.

pub mod dom;
pub mod fixtures;
pub mod locator;
pub mod process;
