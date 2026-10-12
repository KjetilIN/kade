// Only compiled/run with --features e2e-testing: without it, target/debug/kade
// was not built with the embedded WebDriver bridge, so these would just
// hang waiting to connect. This also keeps plain `cargo test` fast.
#![cfg(feature = "e2e-testing")]
// Integration test helpers panic on failure by design.
#![allow(clippy::unwrap_used)]

mod support;

use fantoccini::Locator;
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4506;

#[tokio::test(flavor = "current_thread")]
async fn delete_project_removes_it() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;

    let open_project_xpath = locator::text_partial("button", "Open project");
    let unreachable_project_xpath = locator::text_exact("button", "E2E Unreachable Project");
    let connected_project_xpath = locator::text_exact("button", "E2E Connected Project");
    let confirm_text_xpath = locator::text_partial("*", "E2E Unreachable Project");

    eprintln!("== opens the project, deletes it via the confirmation dialog ==");
    dom::find(&client, Locator::XPath(&open_project_xpath))
        .await
        .click()
        .await
        .unwrap();
    dom::find(&client, Locator::XPath(&unreachable_project_xpath))
        .await
        .click()
        .await
        .unwrap();

    dom::find(&client, Locator::Css("#delete-project"))
        .await
        .click()
        .await
        .unwrap();

    assert!(
        dom::displayed(&client, Locator::XPath(&confirm_text_xpath)).await,
        "confirmation dialog should mention the project name"
    );

    dom::find(&client, Locator::Css("#confirm-delete-project"))
        .await
        .click()
        .await
        .unwrap();

    eprintln!("== navigates back home and the project is gone from the list ==");
    assert!(
        dom::displayed(&client, Locator::XPath(&open_project_xpath)).await,
        "should navigate back to the home screen"
    );

    dom::find(&client, Locator::XPath(&open_project_xpath))
        .await
        .click()
        .await
        .unwrap();

    assert!(
        dom::not_exists(&client, Locator::XPath(&unreachable_project_xpath)).await,
        "deleted project should no longer be listed"
    );
    assert!(
        dom::displayed(&client, Locator::XPath(&connected_project_xpath)).await,
        "the other seeded project should still be listed"
    );
}
