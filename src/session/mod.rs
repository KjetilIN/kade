//! Controllers for the project page: state and actions that outlive any one
//! component (switching tabs unmounts them), with no markup of their own.

pub mod a2ui;
pub mod agent;
pub mod diagram;
mod model_lists;
pub mod query;

pub use model_lists::{use_model_lists_provider, ModelLists};
