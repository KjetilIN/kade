// Only compiled/run with --features e2e-testing: without it, target/debug/kade
// was not built with the embedded WebDriver bridge, so these would just
// hang waiting to connect. This also keeps plain `cargo test` fast.
#![cfg(feature = "e2e-testing")]
// Integration test helpers panic on failure by design, and these async
// end-to-end flows read more clearly as one linear function than split apart.
#![allow(clippy::unwrap_used, clippy::too_many_lines)]

mod support;

use fantoccini::Locator;
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4507;
const RENAME_INPUT: Locator = Locator::Css("#rename-project-name");

#[tokio::test(flavor = "current_thread")]
async fn rename_project_flows() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;

    let open_project_xpath = locator::text_partial("button", "Open project");
    let close_xpath = locator::text_exact("button", "×");
    let rename_submit_xpath = locator::text_exact("button", "Rename");
    let empty_name_error_xpath = locator::text_partial("p", "cannot be empty");
    let conflict_error_xpath = locator::text_partial("p", "already exists");

    // Row-pencil rename must run before navigating into any project: once on
    // a project page there is no in-UI way back home to reopen this dialog.
    eprintln!("== rejects an empty/conflicting name, then renames from the Open Project row ==");
    dom::find(&client, Locator::XPath(&open_project_xpath))
        .await
        .click()
        .await
        .unwrap();
    let row_rename_xpath = locator::aria("Rename E2E Unreachable Project");
    dom::find(&client, Locator::XPath(&row_rename_xpath))
        .await
        .click()
        .await
        .unwrap();

    dom::set_value(&client, RENAME_INPUT, "   ").await;
    dom::find(&client, Locator::XPath(&rename_submit_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::displayed(&client, Locator::XPath(&empty_name_error_xpath)).await,
        "expected an empty-name validation error"
    );

    dom::set_value(&client, RENAME_INPUT, "E2E Connected Project").await;
    dom::find(&client, Locator::XPath(&rename_submit_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::displayed(&client, Locator::XPath(&conflict_error_xpath)).await,
        "expected a name-conflict validation error"
    );

    dom::set_value(&client, RENAME_INPUT, "E2E Row Renamed").await;
    dom::find(&client, Locator::XPath(&rename_submit_xpath))
        .await
        .click()
        .await
        .unwrap();

    let renamed_row_xpath = locator::text_exact("button", "E2E Row Renamed");
    assert!(
        dom::displayed(&client, Locator::XPath(&renamed_row_xpath)).await,
        "Open Project dialog should show the renamed project, confirming the dialog returned to Open Project"
    );

    eprintln!("== renames the current project via the navbar pencil ==");
    dom::find(&client, Locator::XPath(&close_xpath))
        .await
        .click()
        .await
        .unwrap();
    dom::find(&client, Locator::XPath(&open_project_xpath))
        .await
        .click()
        .await
        .unwrap();
    let connected_project_xpath = locator::text_exact("button", "E2E Connected Project");
    dom::find(&client, Locator::XPath(&connected_project_xpath))
        .await
        .click()
        .await
        .unwrap();

    let nav_rename_xpath = locator::aria("Rename project");
    dom::find(&client, Locator::XPath(&nav_rename_xpath))
        .await
        .click()
        .await
        .unwrap();
    dom::set_value(&client, RENAME_INPUT, "E2E Nav Renamed").await;
    dom::find(&client, Locator::XPath(&rename_submit_xpath))
        .await
        .click()
        .await
        .unwrap();

    let renamed_name_xpath = locator::text_exact("span", "E2E Nav Renamed");
    assert!(
        dom::displayed(&client, Locator::XPath(&renamed_name_xpath)).await,
        "navbar should show the new project name"
    );
}
