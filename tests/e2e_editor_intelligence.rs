#![cfg(feature = "e2e-testing")]
#![allow(clippy::unwrap_used, clippy::too_many_lines)]

mod support;

use fantoccini::Locator;
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4509;

async fn connect(client: &fantoccini::Client) {
    let open_project_xpath = locator::text_partial("button", "Open project");
    let project_name_xpath = locator::text_exact("button", "E2E Connected Project");
    dom::find(client, Locator::XPath(&open_project_xpath))
        .await
        .click()
        .await
        .unwrap();
    dom::find(client, Locator::XPath(&project_name_xpath))
        .await
        .click()
        .await
        .unwrap();
    let _ = dom::wait_for_text(client, Locator::Css(r#"nav [title="Connected"]"#), |t| {
        t.contains("kade")
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn editor_autocomplete() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;
    connect(&client).await;

    let sql_editor = Locator::Css("#sql-editor");

    eprintln!("== typing a partial keyword shows a matching suggestion ==");
    dom::find(&client, sql_editor).await.click().await.unwrap();
    dom::set_value(&client, sql_editor, "sel").await;
    let select_suggestion = locator::text_exact("button", "SELECT");
    assert!(
        dom::displayed(&client, Locator::XPath(&select_suggestion)).await,
        "expected a SELECT suggestion to be visible"
    );

    eprintln!("== pressing Enter accepts the highlighted suggestion ==");
    dom::press_enter(&client).await;
    let editor_value = dom::find(&client, sql_editor)
        .await
        .prop("value")
        .await
        .unwrap()
        .unwrap_or_default();
    assert_eq!(editor_value, "SELECT ");
    assert!(
        dom::not_exists(&client, Locator::XPath(&select_suggestion)).await,
        "dropdown should close once a suggestion is accepted"
    );

    eprintln!("== Escape dismisses the dropdown without accepting ==");
    dom::set_value(&client, sql_editor, "SELECT * FROM cou").await;
    let count_suggestion = locator::text_exact("button", "COUNT");
    assert!(
        dom::displayed(&client, Locator::XPath(&count_suggestion)).await,
        "expected a COUNT suggestion to be visible"
    );
    dom::press_escape(&client).await;
    assert!(
        dom::not_exists(&client, Locator::XPath(&count_suggestion)).await,
        "Escape should dismiss the dropdown"
    );

    eprintln!("== schema-aware suggestions prioritize real table names after FROM ==");
    dom::set_value(&client, sql_editor, "SELECT * FROM cu").await;
    let customers_suggestion = locator::text_exact("button", "customers");
    assert!(
        dom::displayed(&client, Locator::XPath(&customers_suggestion)).await,
        "expected a 'customers' table suggestion after FROM"
    );
    dom::press_enter(&client).await;
    let editor_value = dom::find(&client, sql_editor)
        .await
        .prop("value")
        .await
        .unwrap()
        .unwrap_or_default();
    assert_eq!(editor_value, "SELECT * FROM customers ");
}
