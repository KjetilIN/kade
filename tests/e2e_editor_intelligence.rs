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

    eprintln!("== a DELETE without WHERE prompts for confirmation naming the table ==");
    let dialog_title = Locator::Css("span.font-display.font-bold");
    ensure_expanded(&client).await;
    dom::set_value(&client, sql_editor, "DELETE FROM customers").await;
    dom::press_ctrl_enter(&client).await;
    let title_text =
        dom::wait_for_text(&client, dialog_title, |t| t.contains("Confirm Query")).await;
    assert!(
        title_text.contains("Confirm Query"),
        "expected a confirmation dialog, got title: {title_text}"
    );
    assert!(
        dom::exists(&client, Locator::Css("#confirm-unsafe-query")).await,
        "expected a 'Run anyway' confirmation button"
    );
    let body_text =
        dom::wait_for_text(&client, Locator::Css("body"), |t| t.contains("customers")).await;
    assert!(
        body_text.contains("customers"),
        "expected the confirmation dialog to name the 'customers' table"
    );

    eprintln!("== cancelling the confirmation runs nothing ==");
    let cancel_xpath = locator::text_exact("button", "Cancel");
    dom::find(&client, Locator::XPath(&cancel_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::not_exists(&client, dialog_title).await,
        "expected the confirmation dialog to close on Cancel"
    );
    let output_text = dom::text_of(&client, output_area).await;
    assert!(
        !output_text.contains("rows ·") && !output_text.contains("statements executed"),
        "cancelling should not have run the statement, got: {output_text}"
    );

    eprintln!("== a DELETE with a WHERE matching nothing runs without a confirmation ==");
    ensure_expanded(&client).await;
    dom::set_value(&client, sql_editor, "DELETE FROM customers WHERE id = -1").await;
    dom::press_ctrl_enter(&client).await;
    let output_text = dom::wait_for_text(&client, output_area, matches_row_timing_summary).await;
    assert!(
        matches_row_timing_summary(&output_text),
        "expected the DELETE with WHERE to run directly, got: {output_text}"
    );
    assert!(
        !dom::exists_now(&client, dialog_title).await,
        "no confirmation dialog should have appeared for a DELETE with WHERE"
    );
}

// No regex crate available — matches "<N> row(s) · <N>ms" manually (same
// helper as e2e_project_page_connected.rs).
fn matches_row_timing_summary(text: &str) -> bool {
    for line in text.split(['\n', '\r']) {
        let Some((before, after)) = line.split_once(" · ") else {
            continue;
        };
        let before = before.trim();
        let after = after.trim();

        let rows_part = before
            .strip_suffix("rows")
            .or_else(|| before.strip_suffix("row"));
        let Some(count_part) = rows_part else {
            continue;
        };
        let count_part = count_part.trim_end();
        if count_part.is_empty() || !count_part.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }

        let Some(ms_part) = after.strip_suffix("ms") else {
            continue;
        };
        if ms_part.is_empty() || !ms_part.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }

        return true;
    }
    false
}
