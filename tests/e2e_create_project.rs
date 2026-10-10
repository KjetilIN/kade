//! Ported from `test/specs/create-project.e2e.ts`.
//!
//! All five original `it()` blocks run in order inside a single test
//! function against one shared app session: this app has no in-UI way back
//! to the Home screen, and the final case navigates away to the Workspace
//! page, so it must run last and no other case can run after it.

// Only compiled/run with --features e2e-testing: without it, target/debug/kade
// was not built with the embedded WebDriver bridge, so these would just
// hang waiting to connect. This also keeps plain `cargo test` fast.
#![cfg(feature = "e2e-testing")]

mod support;

use fantoccini::Locator;
use support::{dom, locator, process};

const PORT: u16 = 4502;

const PROJECT_NAME: Locator = Locator::Css("#project-name");
const DB_HOST: Locator = Locator::Css("#db-host");
const DB_PORT: Locator = Locator::Css("#db-port");
const DB_USERNAME: Locator = Locator::Css("#db-username");
const DB_PASSWORD: Locator = Locator::Css("#db-password");
const DB_DATABASE: Locator = Locator::Css("#db-database");
const NOT_TESTED: Locator = Locator::Css(r#"span[aria-label="Not tested"]"#);
const CONNECTION_FAILED: Locator = Locator::Css(r#"span[aria-label="Connection failed"]"#);
const CONNECTED: Locator = Locator::Css(r#"span[aria-label="Connected"]"#);
const DIALOG_BACKDROP: Locator = Locator::Css(".fixed.inset-0.z-50");
const NAV_CONNECTED_TITLE: Locator = Locator::Css(r#"nav [title="Connected"]"#);

fn env_or(var: &str, default: &str) -> String {
    std::env::var(var).unwrap_or_else(|_| default.to_string())
}

async fn fill_connection(
    client: &fantoccini::Client,
    host: &str,
    port: &str,
    username: &str,
    password: &str,
    database: &str,
) {
    dom::set_value(client, DB_HOST, host).await;
    dom::set_value(client, DB_PORT, port).await;
    dom::set_value(client, DB_USERNAME, username).await;
    dom::set_value(client, DB_PASSWORD, password).await;
    if !database.is_empty() {
        dom::set_value(client, DB_DATABASE, database).await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn create_project_dialog() {
    let home = support::fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;

    let test_db_host = env_or("TEST_DB_HOST", "127.0.0.1");
    let test_db_port = env_or("TEST_DB_PORT", "5432");
    let test_db_username = env_or("TEST_DB_USER", "kade");
    let test_db_password = env_or("TEST_DB_PASSWORD", "kade_dev_password");
    let test_db_database = env_or("TEST_DB_NAME", "kade");

    let new_project_xpath = locator::text_partial("button", "New project");
    let open_project_xpath = locator::text_partial("button", "Open project");
    let test_connection_xpath = locator::text_exact("button", "Test connection");
    let close_xpath = locator::text_exact("button", "×");
    let cancel_xpath = locator::text_exact("button", "Cancel");
    let connect_xpath = locator::text_exact("button", "Connect");
    let missing_fields_toast_xpath = locator::text_partial("span", "Missing required fields");
    let invalid_port_toast_xpath = locator::text_partial("span", "Invalid port");
    let could_not_connect_xpath = locator::text_partial("p", "Could not connect to database");
    let cancelled_project_button_xpath = locator::text_partial("button", "E2E Cancelled Project");
    let created_project_nav_xpath = locator::text_partial("nav", "E2E Created Project");

    eprintln!("== blocks Test connection with a toast naming missing host/username/password ==");
    dom::find(&client, Locator::XPath(&new_project_xpath))
        .await
        .click()
        .await
        .unwrap();
    dom::set_value(&client, PROJECT_NAME, "E2E Missing Fields").await;
    // host/username/password deliberately left empty

    dom::find(&client, Locator::XPath(&test_connection_xpath))
        .await
        .click()
        .await
        .unwrap();

    let toast_locator = Locator::XPath(&missing_fields_toast_xpath);
    assert!(
        dom::displayed(&client, toast_locator).await,
        "missing fields toast not displayed"
    );
    let toast_text = dom::wait_for_text(&client, toast_locator, |t| {
        t.contains("Missing required fields: Host, Username, Password")
    })
    .await;
    assert!(
        toast_text.contains("Missing required fields: Host, Username, Password"),
        "got: {toast_text}"
    );
    // Regression assertion: previously the click synchronously flipped the
    // status to Connecting (then Failed) and attempted a connection with
    // empty fields; with validation it must stay Not tested.
    assert!(
        dom::displayed(&client, NOT_TESTED).await,
        "status should stay Not tested"
    );

    // Dismiss the toast first so the dialog close button is unambiguous for
    // the remaining tests in this file. DialogHost renders before ToastHost,
    // so the dialog's close button is the first match.
    let close_buttons = dom::find_all(&client, Locator::XPath(&close_xpath)).await;
    close_buttons[1].clone().click().await.unwrap();
    close_buttons[0].clone().click().await.unwrap();

    eprintln!("== blocks Test connection with a toast for an invalid port ==");
    dom::find(&client, Locator::XPath(&new_project_xpath))
        .await
        .click()
        .await
        .unwrap();
    fill_connection(
        &client,
        &test_db_host,
        "99999",
        &test_db_username,
        &test_db_password,
        "",
    )
    .await;

    dom::find(&client, Locator::XPath(&test_connection_xpath))
        .await
        .click()
        .await
        .unwrap();

    assert!(
        dom::displayed(&client, Locator::XPath(&invalid_port_toast_xpath)).await,
        "invalid port toast not displayed"
    );
    assert!(
        dom::displayed(&client, NOT_TESTED).await,
        "status should stay Not tested"
    );

    // Same dismissal order as the missing-fields test above.
    let close_buttons = dom::find_all(&client, Locator::XPath(&close_xpath)).await;
    close_buttons[1].clone().click().await.unwrap();
    close_buttons[0].clone().click().await.unwrap();

    eprintln!(
        "== shows Connection failed and keeps Create project disabled for a bad connection =="
    );
    dom::find(&client, Locator::XPath(&new_project_xpath))
        .await
        .click()
        .await
        .unwrap();
    dom::set_value(&client, PROJECT_NAME, "E2E Should Not Be Created").await;
    // A reserved invalid TLD (RFC 2606) fails DNS resolution almost
    // instantly and consistently, unlike an unreachable host:port which can
    // hang for many seconds waiting on a TCP-level timeout.
    fill_connection(&client, "nonexistent.invalid", "5432", "kade", "wrong", "").await;

    dom::find(&client, Locator::XPath(&test_connection_xpath))
        .await
        .click()
        .await
        .unwrap();

    assert!(
        dom::displayed(&client, CONNECTION_FAILED).await,
        "Connection failed status not displayed"
    );
    let error_message_locator = Locator::XPath(&could_not_connect_xpath);
    assert!(
        dom::displayed(&client, error_message_locator).await,
        "error message not displayed"
    );
    let error_message_class = dom::find(&client, error_message_locator)
        .await
        .attr("class")
        .await
        .expect("failed to read error message class");
    assert!(
        error_message_class
            .map(|c| c.split_whitespace().any(|tok| tok == "text-error"))
            .unwrap_or(false),
        "error message should have the text-error class"
    );
    let connect_enabled = dom::find(&client, Locator::XPath(&connect_xpath))
        .await
        .is_enabled()
        .await
        .expect("failed to read Connect button enabled state");
    assert!(!connect_enabled, "Connect button should be disabled");

    dom::find(&client, Locator::XPath(&close_xpath))
        .await
        .click()
        .await
        .unwrap();

    eprintln!("== closes the dialog without creating a project when Cancel is clicked ==");
    dom::find(&client, Locator::XPath(&new_project_xpath))
        .await
        .click()
        .await
        .unwrap();
    dom::set_value(&client, PROJECT_NAME, "E2E Cancelled Project").await;

    dom::find(&client, Locator::XPath(&cancel_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::not_exists(&client, DIALOG_BACKDROP).await,
        "dialog backdrop should not exist after Cancel"
    );

    dom::find(&client, Locator::XPath(&open_project_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::not_exists(&client, Locator::XPath(&cancelled_project_button_xpath)).await,
        "cancelled project should not have been created"
    );
    dom::find(&client, Locator::XPath(&close_xpath))
        .await
        .click()
        .await
        .unwrap();

    // Must run last: it navigates away to the Workspace page, and this app
    // has no in-UI way back to the home screen within the same session, so
    // no later case in this file can reach the home screen's New/Open
    // project buttons again.
    eprintln!("== tests a real connection and creates the project ==");
    dom::find(&client, Locator::XPath(&new_project_xpath))
        .await
        .click()
        .await
        .unwrap();
    dom::set_value(&client, PROJECT_NAME, "E2E Created Project").await;
    fill_connection(
        &client,
        &test_db_host,
        &test_db_port,
        &test_db_username,
        &test_db_password,
        &test_db_database,
    )
    .await;

    dom::find(&client, Locator::XPath(&test_connection_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::displayed(&client, CONNECTED).await,
        "Connected status not displayed"
    );
    let connected_text = dom::wait_for_text(&client, CONNECTED, |t| {
        t.starts_with("Connected in ") && t.ends_with("ms")
    })
    .await;
    assert!(
        connected_text.starts_with("Connected in ") && connected_text.ends_with("ms"),
        "got: {connected_text}"
    );
    let connect_enabled = dom::find(&client, Locator::XPath(&connect_xpath))
        .await
        .is_enabled()
        .await
        .expect("failed to read Connect button enabled state");
    assert!(connect_enabled, "Connect button should be enabled");

    dom::find(&client, Locator::XPath(&connect_xpath))
        .await
        .click()
        .await
        .unwrap();

    assert!(
        dom::exists(&client, Locator::XPath(&created_project_nav_xpath)).await,
        "nav should show the created project name"
    );
    assert!(
        dom::displayed(&client, NAV_CONNECTED_TITLE).await,
        "nav should show the Connected title"
    );
}
