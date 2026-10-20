// Only compiled/run with --features e2e-testing: without it, target/debug/kade
// was not built with the embedded WebDriver bridge, so these would just
// hang waiting to connect. This also keeps plain `cargo test` fast.
#![cfg(feature = "e2e-testing")]
// Integration test helpers panic on failure by design.
#![allow(clippy::unwrap_used)]

mod support;

use fantoccini::Locator;
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4503;

#[tokio::test(flavor = "current_thread")]
async fn open_project_dialog() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;

    let open_project_xpath = locator::text_partial("button", "Open project");
    let connected_project_xpath = locator::text_exact("button", "E2E Connected Project");
    let unreachable_project_xpath = locator::text_exact("button", "E2E Unreachable Project");
    let no_saved_projects_xpath = locator::text_exact("*", "No saved projects yet.");
    let close_xpath = locator::text_exact("button", "×");

    eprintln!("== the home footer shows the Cargo.toml version and nothing else ==");
    let footer = dom::wait_for_text(&client, Locator::Css("#app-version"), |t| !t.is_empty()).await;
    assert_eq!(footer, format!("v{}", env!("CARGO_PKG_VERSION")));

    eprintln!("== lists every saved project by name ==");
    dom::find(&client, Locator::XPath(&open_project_xpath))
        .await
        .click()
        .await
        .unwrap();

    assert!(
        dom::displayed(&client, Locator::XPath(&connected_project_xpath)).await,
        "E2E Connected Project button not displayed"
    );
    assert!(
        dom::displayed(&client, Locator::XPath(&unreachable_project_xpath)).await,
        "E2E Unreachable Project button not displayed"
    );
    assert!(
        dom::not_exists(&client, Locator::XPath(&no_saved_projects_xpath)).await,
        "'No saved projects yet.' should not exist"
    );

    dom::find(&client, Locator::XPath(&close_xpath))
        .await
        .click()
        .await
        .unwrap();
}
