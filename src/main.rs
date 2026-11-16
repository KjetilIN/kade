// Dioxus's `asset!` macro expands to code that `clippy::nursery`'s
// `volatile_composites` doesn't recognize as volatile-compatible; this is a
// false positive against generated code, not a real defect.
#![allow(clippy::volatile_composites)]
// The `Routable` derive on `Route` expands to an unreachable call; generated
// code, not a real defect.
#![allow(unreachable_code)]

mod agent;
mod app;
mod components;
mod contexts;
mod db;
mod markdown;
mod secrets;
mod session;
mod sql;
mod state;
mod theme;
mod views;

/// The log filter used when `RUST_LOG` isn't set. Dioxus's default logger
/// logs at DEBUG in debug builds, where the HTTP/2 stack behind the model
/// list and agent requests logs every frame it receives.
const DEFAULT_LOG_FILTER: &str = "debug,h2=info,hyper=info,reqwest=info,rustls=info";

fn main() {
    if cfg!(debug_assertions) && std::env::var_os("RUST_LOG").is_none() {
        std::env::set_var("RUST_LOG", DEFAULT_LOG_FILTER);
    }

    dioxus::LaunchBuilder::new()
        .with_cfg(app::window::main_window_config())
        .launch(app::App);
}
