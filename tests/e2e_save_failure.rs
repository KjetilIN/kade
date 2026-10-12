// Only compiled/run with --features e2e-testing: without it, target/debug/kade
// was not built with the embedded WebDriver bridge, so these would just
// hang waiting to connect. This also keeps plain `cargo test` fast.
#![cfg(feature = "e2e-testing")]
// Integration test helpers panic on failure by design, and these async
// end-to-end flows read more clearly as one linear function than split apart.
#![allow(clippy::unwrap_used, clippy::too_many_lines)]

mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;

use fantoccini::Locator;
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4508;

fn env_or(var: &str, default: &str) -> String {
    std::env::var(var).unwrap_or_else(|_| default.to_string())
}

// Regression test for issue #28: a project-save failure must be surfaced to
// the user (not just logged to stderr), while still letting the project be
// used from memory for the current session.
#[tokio::test(flavor = "current_thread")]
async fn save_failure_shows_warning_toast() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;

    let test_db_host = env_or("TEST_DB_HOST", "127.0.0.1");
    let test_db_port = env_or("TEST_DB_PORT", "5432");
    let test_db_username = env_or("TEST_DB_USER", "kade");
    let test_db_password = env_or("TEST_DB_PASSWORD", "kade_dev_password");
    let test_db_database = env_or("TEST_DB_NAME", "kade");

    let new_project_xpath = locator::text_partial("button", "New project");
    let test_connection_xpath = locator::text_exact("button", "Test connection");
    let connect_xpath = locator::text_exact("button", "Connect");
    let connected_status = Locator::Css(r#"span[aria-label="Connected"]"#);
    let save_warning_xpath = locator::text_partial("span", "Could not save projects to");
    let created_project_nav_xpath = locator::text_partial("nav", "E2E Save Failure Project");

    // Waiting for the home screen confirms startup (including migrating the
    // seeded legacy projects.json into ~/.kade/projects) has finished before
    // blocking further writes to that directory.
    dom::find(&client, Locator::XPath(&new_project_xpath)).await;

    let projects_dir = home.path().join(".kade").join("projects");
    let mut perms = fs::metadata(&projects_dir).unwrap().permissions();
    perms.set_mode(0o555);
    fs::set_permissions(&projects_dir, perms).unwrap();

    dom::find(&client, Locator::XPath(&new_project_xpath))
        .await
        .click()
        .await
        .unwrap();
    dom::set_value(
        &client,
        Locator::Css("#project-name"),
        "E2E Save Failure Project",
    )
    .await;
    dom::set_value(&client, Locator::Css("#db-host"), &test_db_host).await;
    dom::set_value(&client, Locator::Css("#db-port"), &test_db_port).await;
    dom::set_value(&client, Locator::Css("#db-username"), &test_db_username).await;
    dom::set_value(&client, Locator::Css("#db-password"), &test_db_password).await;
    dom::set_value(&client, Locator::Css("#db-database"), &test_db_database).await;

    dom::find(&client, Locator::XPath(&test_connection_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::displayed(&client, connected_status).await,
        "Connected status not displayed"
    );

    dom::find(&client, Locator::XPath(&connect_xpath))
        .await
        .click()
        .await
        .unwrap();

    eprintln!("== still navigates to the project despite the save failure ==");
    assert!(
        dom::exists(&client, Locator::XPath(&created_project_nav_xpath)).await,
        "nav should show the created project name even though saving it failed"
    );

    eprintln!("== shows a warning toast naming the failed save location ==");
    let toast_text = dom::wait_for_text(&client, Locator::XPath(&save_warning_xpath), |t| {
        t.contains("only in memory")
    })
    .await;
    assert!(
        toast_text.contains("Could not save projects to") && toast_text.contains("only in memory"),
        "got: {toast_text}"
    );
}
