use dioxus::desktop::{
    tao::{dpi::LogicalSize, window::Theme},
    Config, WindowBuilder,
};
use dioxus::prelude::*;

use components::{DialogHost, DialogKind, DialogState, LoadFailureBanner};
use state::{Persistent, ProjectStateManager};
use views::{Home, ProjectPage};

mod components;
mod db;
mod state;
mod views;

#[derive(Debug, Clone, Routable, PartialEq)]
#[rustfmt::skip]
pub enum Route {
    #[layout(AppLayout)]
    #[route("/")]
    Home {},
    #[route("/project/:id")]
    ProjectPage { id: String },
}

const FAVICON: Asset = asset!("/assets/favicon.ico");
const MAIN_CSS: Asset = asset!("/assets/styling/main.css");
const TAILWIND_CSS: Asset = asset!("/assets/tailwind.css");

fn main() {
    let window = WindowBuilder::new()
        .with_title("Kade")
        .with_inner_size(LogicalSize::new(1200.0, 800.0))
        .with_theme(Some(Theme::Dark));
    let config = Config::new()
        .with_window(window)
        .with_background_color((0x10, 0x16, 0x13, 0xff));

    dioxus::LaunchBuilder::new().with_cfg(config).launch(App);
}

#[component]
fn App() -> Element {
    use_context_provider(|| DialogState(Signal::new(DialogKind::None)));
    let (manager, load_failure) = ProjectStateManager::load();
    use_context_provider(|| Signal::new(manager));
    use_context_provider(|| Signal::new(load_failure));

    rsx! {
        document::Link { rel: "icon", href: FAVICON }
        document::Link { rel: "stylesheet", href: MAIN_CSS }
        document::Link { rel: "stylesheet", href: TAILWIND_CSS }

        Router::<Route> {}
    }
}

#[component]
fn AppLayout() -> Element {
    rsx! {
        LoadFailureBanner {}
        Outlet::<Route> {}
        DialogHost {}
    }
}
