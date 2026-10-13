#![cfg(feature = "e2e-testing")]
#![allow(clippy::unwrap_used, clippy::too_many_lines)]

mod support;

use std::time::Duration;

use fantoccini::Locator;
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4509;

// Submitting collapses the composer to Minimized, which unmounts
// #sql-editor — re-expand first if a prior step's submit left it collapsed.
async fn ensure_expanded(client: &fantoccini::Client) {
    let expand_xpath = locator::aria("Expand");
    if dom::exists_now(client, Locator::XPath(&expand_xpath)).await {
        dom::find(client, Locator::XPath(&expand_xpath))
            .await
            .click()
            .await
            .unwrap();
    }
}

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
async fn editor_intelligence() {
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

    eprintln!("== multiple ;-separated statements execute in order ==");
    let output_area = Locator::Css(".output-scroll");
    ensure_expanded(&client).await;
    dom::set_value(&client, sql_editor, "SELECT 1; SELECT 2").await;
    dom::press_ctrl_enter(&client).await;
    let output_text =
        dom::wait_for_text(&client, output_area, |t| t.contains("statements executed")).await;
    assert!(
        output_text.contains("2 statements executed"),
        "expected '2 statements executed', got: {output_text}"
    );

    eprintln!("== a failing statement stops execution and names its index ==");
    ensure_expanded(&client).await;
    dom::set_value(
        &client,
        sql_editor,
        "SELECT 1; SELECT * FROM does_not_exist_table",
    )
    .await;
    dom::press_ctrl_enter(&client).await;
    let output_text =
        dom::wait_for_text(&client, output_area, |t| t.contains("Statement 2 failed")).await;
    assert!(
        output_text.contains("Statement 2 failed"),
        "expected 'Statement 2 failed', got: {output_text}"
    );

    eprintln!("== an invalid statement gets an inline error marker after the debounce ==");
    let marker = Locator::Css(".pointer-events-none.absolute.inset-0 .decoration-wavy");
    ensure_expanded(&client).await;
    dom::set_value(&client, sql_editor, "SELECT FROM").await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(
        dom::exists(&client, marker).await,
        "expected an inline error marker for invalid SQL"
    );

    eprintln!("== fixing the statement clears the marker immediately ==");
    dom::set_value(&client, sql_editor, "SELECT id FROM users").await;
    assert!(
        dom::not_exists(&client, marker).await,
        "expected the marker to clear as soon as the text changes"
    );
}
