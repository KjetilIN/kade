//! Cardinality and data-health profiling (#219): how the data behaves, as
//! opposed to how the schema is declared. Every query is read-only, runs
//! through `SqlDriver::query_read_only` under the query timeout, and samples
//! large tables.

mod health;
mod heuristics;
mod model;
mod run;
mod sql;

pub use model::{HealthIssue, HealthKind, Profile, RelationProfile};
pub use run::run;

/// Schemas bigger than this are only partly profiled.
const MAX_TABLES: usize = 200;
