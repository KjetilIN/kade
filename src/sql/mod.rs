pub mod lexer;

// Not called by any non-test code yet: Batch 2 (#79, inline syntax-error
// markers) is the first consumer. Groundwork landing ahead of its consumer,
// same pattern as e.g. `ProjectStateManager::new` in state/project.rs.
#[allow(dead_code)]
pub mod ast;
#[allow(dead_code)]
pub mod parser;
