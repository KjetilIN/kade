//! Shared helpers for `tests/e2e_*.rs`. Lives in a subdirectory so Cargo
//! doesn't treat this as its own test binary.

pub mod dom;
pub mod fixtures;
pub mod locator;
pub mod process;
