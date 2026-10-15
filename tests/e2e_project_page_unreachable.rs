// Only compiled/run with --features e2e-testing: without it, target/debug/kade
// was not built with the embedded WebDriver bridge, so these would just
// hang waiting to connect. This also keeps plain `cargo test` fast.
#![cfg(feature = "e2e-testing")]
// Integration test helpers panic on failure by design.
#![allow(clippy::unwrap_used)]

mod support;

use fantoccini::Locator;
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4505;

#[tokio::test(flavor = "current_thread")]
async fn project_page_unreachable() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;

    let open_project_xpath = locator::text_partial("button", "Open project");
    let project_name_xpath = locator::text_exact("button", "E2E Unreachable Project");
    let run_query_xpath = locator::aria("Run query");
    let disconnected = Locator::Css(r#"nav [title="Disconnected"]"#);

    eprintln!("== stays Disconnected and reports a query failure ==");

    dom::find(&client, Locator::XPath(&open_project_xpath))
        .await
        .click()
        .await
        .unwrap();
    dom::find(&client, Locator::XPath(&project_name_xpath))
        .await
        .click()
        .await
        .unwrap();

    assert!(
        dom::displayed(&client, disconnected).await,
        "should be displayed as Disconnected"
    );

    let browser_text = dom::wait_for_text(&client, Locator::Css("#schema-browser"), |t| {
        t.contains("Not connected")
    })
    .await;
    assert!(
        browser_text.contains("Not connected"),
        "schema browser should show a disconnected state, got: {browser_text}"
    );

    dom::set_value(&client, Locator::Css("#sql-editor"), "SELECT 1").await;
    dom::find(&client, Locator::XPath(&run_query_xpath))
        .await
        .click()
        .await
        .unwrap();

    let output_text = dom::wait_for_text(&client, Locator::Css(".output-scroll"), |t| {
        t.contains("Query failed:")
    })
    .await;
    assert!(output_text.contains("Query failed:"), "got: {output_text}");

    // Still disconnected afterwards — the failed query must not have been
    // mistaken for a successful (re)connection.
    assert!(
        dom::displayed(&client, disconnected).await,
        "should still be displayed as Disconnected"
    );
}
