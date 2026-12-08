#![cfg(feature = "e2e-testing")]
#![allow(clippy::unwrap_used)]

mod support;

use fantoccini::Locator;
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4510;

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

async fn run_query(client: &fantoccini::Client, sql: &str) {
    ensure_expanded(client).await;
    dom::set_value(client, Locator::Css("#sql-editor"), sql).await;
    let run_xpath = locator::aria("Run query");
    dom::find(client, Locator::XPath(&run_xpath))
        .await
        .click()
        .await
        .unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn query_errors_are_classified_and_actionable() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;
    connect(&client).await;

    let output_area = Locator::Css(".output-scroll");

    eprintln!(
        "== A: undefined relation in a multi-statement submission notes the earlier success =="
    );
    run_query(&client, "SELECT 1; SELECT * FROM does_not_exist_table").await;
    let output_text =
        dom::wait_for_text(&client, output_area, |t| t.contains("UNDEFINED RELATION")).await;
    assert!(
        output_text.contains("Statement 1 of 2 ran successfully"),
        "expected the earlier-success note, got: {output_text}"
    );
    assert!(
        output_text.contains("Statement 2 failed") && output_text.contains("does_not_exist_table"),
        "expected the undefined-relation headline naming the table, got: {output_text}"
    );

    eprintln!("== B: undefined column suggests the real column and fixes+reruns on click ==");
    run_query(&client, "SELECT id, statuss FROM orders WHERE id = 4021").await;
    let output_text =
        dom::wait_for_text(&client, output_area, |t| t.contains("UNDEFINED COLUMN")).await;
    assert!(
        output_text.contains("Did you mean status?"),
        "expected a 'did you mean status?' suggestion, got: {output_text}"
    );

    let suggestion_xpath = locator::text_partial("button", "Did you mean status?");
    dom::find(&client, Locator::XPath(&suggestion_xpath))
        .await
        .click()
        .await
        .unwrap();
    // Clicking the suggestion re-runs the corrected query — the error
    // should be gone, replaced by a normal (possibly empty) result.
    let _ = dom::wait_for_text(&client, output_area, |t| !t.contains("UNDEFINED COLUMN")).await;
    let output_text = dom::text_of(&client, output_area).await;
    assert!(
        !output_text.contains("UNDEFINED COLUMN"),
        "expected the error to clear after the one-click fix, got: {output_text}"
    );

    eprintln!("== C: syntax error underlines the offending token in the submitted query ==");
    run_query(&client, "SELECT * FORM orders").await;
    let output_text =
        dom::wait_for_text(&client, output_area, |t| t.contains("SYNTAX ERROR")).await;
    assert!(
        output_text.contains("FORM") && output_text.contains("FROM"),
        "expected the headline to name the bad token and its keyword guess, got: {output_text}"
    );
    assert!(
        dom::exists(&client, Locator::Css(".output-scroll .decoration-wavy")).await,
        "expected a wavy-underline marker on the offending token"
    );

    eprintln!("== Copy error is present and clickable for a generic failure ==");
    run_query(&client, "SELECT 1 / 0").await;
    let copy_xpath = locator::text_exact("button", "Copy error");
    assert!(
        dom::exists(&client, Locator::XPath(&copy_xpath)).await,
        "expected a 'Copy error' button on any classified error"
    );
    let ask_xpath = locator::text_exact("button", "Ask kade to fix this");
    assert!(!dom::exists_now(&client, Locator::XPath(&ask_xpath)).await);
    dom::find(&client, Locator::XPath(&copy_xpath))
        .await
        .click()
        .await
        .unwrap();
    let _ = dom::wait_for_text(&client, output_area, |t| t.contains("Copied!")).await;
}
