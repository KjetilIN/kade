// Only compiled/run with --features e2e-testing: without it, target/debug/kade
// was not built with the embedded WebDriver bridge, so these would just
// hang waiting to connect. This also keeps plain `cargo test` fast.
#![cfg(feature = "e2e-testing")]
// Integration test helpers panic on failure by design, and these async
// end-to-end flows read more clearly as one linear function than split apart.
#![allow(clippy::unwrap_used, clippy::too_many_lines)]

mod support;

use fantoccini::{Client, Locator};
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4504;

// Submitting collapses the composer to Minimized, which unmounts
// #sql-editor — re-expand first if a prior step's submit left it collapsed.
async fn ensure_expanded(client: &Client) {
    let expand_xpath = locator::aria("Expand");
    if dom::exists_now(client, Locator::XPath(&expand_xpath)).await {
        dom::find(client, Locator::XPath(&expand_xpath))
            .await
            .click()
            .await
            .unwrap();
    }
}

async fn run_query(client: &Client, sql: &str) {
    ensure_expanded(client).await;
    dom::set_value(client, Locator::Css("#sql-editor"), sql).await;
    let run_xpath = locator::aria("Run query");
    dom::find(client, Locator::XPath(&run_xpath))
        .await
        .click()
        .await
        .unwrap();
}

// No regex crate available — matches "<N> row(s) · <N>ms" manually.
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

#[tokio::test(flavor = "current_thread")]
async fn project_page_connected_database() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;

    let open_project_xpath = locator::text_partial("button", "Open project");
    let project_name_xpath = locator::text_exact("button", "E2E Connected Project");
    let connected_pill = Locator::Css(r#"nav [title="Connected"]"#);
    let output_area = Locator::Css(".output-scroll");
    let sql_editor = Locator::Css("#sql-editor");

    eprintln!("== connects to the seeded project and shows the Connected status ==");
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

    let pill_text = dom::wait_for_text(&client, connected_pill, |t| t.contains("kade")).await;
    assert!(
        pill_text.contains("kade"),
        "expected Connected pill to mention 'kade', got: {pill_text}"
    );
    let output_text = dom::wait_for_text(&client, output_area, |t| {
        t.contains("Run a SQL query to see results.")
    })
    .await;
    assert!(
        output_text.contains("Run a SQL query to see results."),
        "expected placeholder output text, got: {output_text}"
    );

    eprintln!("== runs a SQL query and renders a results table with row-count/timing stats ==");
    run_query(
        &client,
        "SELECT id, email FROM customers ORDER BY id LIMIT 3",
    )
    .await;

    assert!(
        dom::displayed(&client, Locator::Css(".output-scroll table")).await,
        "results table should be displayed"
    );
    let thead_text = dom::wait_for_text(&client, Locator::Css(".output-scroll thead"), |t| {
        t.contains("email")
    })
    .await;
    assert!(
        thead_text.contains("email"),
        "expected thead to contain 'email', got: {thead_text}"
    );
    let rows = dom::find_all(&client, Locator::Css(".output-scroll tbody tr")).await;
    assert!(
        !rows.is_empty(),
        "expected at least one row in the results table"
    );
    // CSV/JSON export live behind a single "Export results" icon button
    // rather than being shown inline, so the menu needs opening first.
    let export_menu_xpath = locator::aria("Export results");
    dom::click(&client, Locator::XPath(&export_menu_xpath)).await;
    let export_csv_xpath = locator::aria("Export results to CSV");
    assert!(
        dom::displayed(&client, Locator::XPath(&export_csv_xpath)).await,
        "query results should expose a CSV export action"
    );
    let export_json_xpath = locator::aria("Export results to JSON");
    assert!(
        dom::displayed(&client, Locator::XPath(&export_json_xpath)).await,
        "query results should expose a JSON export action"
    );
    // Close the menu again so it doesn't shadow the resize-handle check
    // right below (same `.output-scroll` click-away behavior the app uses).
    dom::find(&client, Locator::Css(".output-scroll table"))
        .await
        .click()
        .await
        .unwrap();
    let resize_id_xpath = locator::aria("Resize id");
    assert!(
        dom::displayed(&client, Locator::XPath(&resize_id_xpath)).await,
        "each result column should expose a resize handle"
    );
    eprintln!("== opens cell copy actions from the context menu ==");
    client
        .execute(
            "const cell = document.querySelector('.output-scroll tbody tr:first-child td:first-child'); const rect = cell.getBoundingClientRect(); cell.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: rect.left, clientY: rect.top }));",
            vec![],
        )
        .await
        .unwrap();
    for action in ["Copy cell", "Copy row", "Copy table"] {
        let action_xpath = locator::aria(action);
        assert!(
            dom::displayed(&client, Locator::XPath(&action_xpath)).await,
            "the result-cell context menu should include {action}"
        );
    }

    eprintln!("== sorts result rows from the column header and clears sorting on third click ==");
    let first_cell = Locator::Css(".output-scroll tbody tr:first-child td:first-child");
    let initial_first_value = dom::text_of(&client, first_cell).await;
    let sort_id_xpath = locator::aria("Sort by id");
    let sort_id = Locator::XPath(&sort_id_xpath);

    dom::find(&client, sort_id).await.click().await.unwrap();
    dom::find(&client, sort_id).await.click().await.unwrap();
    let descending_first_value =
        dom::wait_for_text(&client, first_cell, |value| value != initial_first_value).await;
    assert_ne!(
        descending_first_value, initial_first_value,
        "the second header click should sort id values descending"
    );
    dom::find(&client, sort_id).await.click().await.unwrap();
    let restored_first_value =
        dom::wait_for_text(&client, first_cell, |value| value == initial_first_value).await;
    assert_eq!(
        restored_first_value, initial_first_value,
        "the third header click should restore the database row order"
    );

    eprintln!("== expands long result values in a detail modal ==");
    run_query(&client, "SELECT repeat('x', 161) AS long_value").await;
    let detail_xpath = locator::aria("View full cell value");
    dom::find(&client, Locator::XPath(&detail_xpath))
        .await
        .click()
        .await
        .unwrap();
    let detail_text = dom::wait_for_text(
        &client,
        Locator::Css(r#"button[aria-label="Close cell value"]"#),
        |value| value == "Close",
    )
    .await;
    assert_eq!(detail_text, "Close");
    dom::find(
        &client,
        Locator::Css(r#"button[aria-label="Close cell value"]"#),
    )
    .await
    .click()
    .await
    .unwrap();

    eprintln!("== paginates large result sets in 500-row pages ==");
    run_query(&client, "SELECT generate_series(1, 501) AS id").await;
    let next_page_xpath = locator::aria("Next results page");
    assert!(
        dom::displayed(&client, Locator::XPath(&next_page_xpath)).await,
        "large result sets should show pagination controls"
    );
    // Excludes the trailing `aria-hidden` spacer row that keeps the
    // scrollbar sized for the whole (virtualized) page rather than just
    // the rows actually mounted — a real row, not a data row.
    let first_page_rows = dom::find_all(
        &client,
        Locator::Css(".output-scroll tbody tr:not([aria-hidden])"),
    )
    .await;
    assert_eq!(
        first_page_rows.len(),
        30,
        "only the virtual render window should be mounted"
    );
    let page_summary = dom::wait_for_text(&client, output_area, |text| {
        text.contains("Displaying 1-500 of 501 rows")
    })
    .await;
    assert!(page_summary.contains("501 rows ·"));
    client
        .execute(
            "const viewport = document.getElementById('result-rows-viewport'); viewport.scrollTop = 440; viewport.dispatchEvent(new Event('scroll'));",
            vec![],
        )
        .await
        .unwrap();
    // Not `tr:first-child` — scrolling past the overscan window means the
    // *actual* first child is now the `aria-hidden` top spacer that keeps
    // the scrollbar sized correctly, not a data row.
    let first_virtual_row = dom::wait_for_text(
        &client,
        Locator::Css(".output-scroll tbody tr:not([aria-hidden]) td:first-child"),
        |value| value == "6",
    )
    .await;
    assert_eq!(
        first_virtual_row, "6",
        "scrolling should move the virtualized row window with five-row overscan"
    );

    dom::find(&client, Locator::XPath(&next_page_xpath))
        .await
        .click()
        .await
        .unwrap();
    let last_page_first_cell = Locator::Css(".output-scroll tbody tr:first-child td:first-child");
    assert_eq!(dom::text_of(&client, last_page_first_cell).await, "501");
    assert_eq!(
        dom::find_all(&client, Locator::Css(".output-scroll tbody tr"))
            .await
            .len(),
        1,
        "the last page should render only the remaining row"
    );
    let previous_page_xpath = locator::aria("Previous results page");
    dom::find(&client, Locator::XPath(&previous_page_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert_eq!(
        dom::text_of(
            &client,
            Locator::Css(".output-scroll tbody tr:first-child td:first-child")
        )
        .await,
        "1"
    );

    let output_text =
        dom::wait_for_text(&client, output_area, |t| t.contains("LATEST QUERY")).await;
    assert!(
        output_text.contains("LATEST QUERY"),
        "expected output to contain 'LATEST QUERY', got: {output_text}"
    );
    let output_text = dom::wait_for_text(&client, output_area, matches_row_timing_summary).await;
    assert!(
        matches_row_timing_summary(&output_text),
        "expected output to contain a row-count/timing summary (e.g. '3 rows · 12ms'), got: {output_text}"
    );

    eprintln!("== shows a classified error for a query against an undefined table ==");
    run_query(&client, "SELECT * FROM does_not_exist_table").await;

    let output_text =
        dom::wait_for_text(&client, output_area, |t| t.contains("UNDEFINED RELATION")).await;
    assert!(
        output_text.contains("UNDEFINED RELATION") && output_text.contains("does_not_exist_table"),
        "expected a classified undefined-relation error, got: {output_text}"
    );

    eprintln!("== shows the \"agent mode not implemented\" message for the agent model ==");
    ensure_expanded(&client).await;
    dom::find(&client, Locator::Css(r#"button[aria-label="Agent mode"]"#))
        .await
        .click()
        .await
        .unwrap();

    dom::set_value(
        &client,
        Locator::Css(r#"input[placeholder="Ask a follow-up…"]"#),
        "does this work?",
    )
    .await;
    let run_xpath = locator::aria("Run query");
    dom::find(&client, Locator::XPath(&run_xpath))
        .await
        .click()
        .await
        .unwrap();

    let output_text = dom::wait_for_text(&client, output_area, |t| {
        t.contains("Agent mode is not implemented yet.")
    })
    .await;
    assert!(
        output_text.contains("Agent mode is not implemented yet."),
        "expected agent-mode-not-implemented message, got: {output_text}"
    );

    // Agent mode clears its text and collapses on submit; restore SQL mode
    // so later steps see the editor (not the Agent input) once re-expanded.
    dom::find(&client, Locator::Css(r#"button[aria-label="SQL mode"]"#))
        .await
        .click()
        .await
        .unwrap();

    eprintln!("== highlights keywords, strings, and comments in the SQL editor ==");
    ensure_expanded(&client).await;
    dom::set_value(&client, sql_editor, "SELECT 'x' -- c").await;
    let overlay = Locator::Css(".pointer-events-none.absolute.inset-0");
    assert!(
        dom::exists(
            &client,
            Locator::Css(".pointer-events-none.absolute.inset-0 .text-syntax-keyword")
        )
        .await,
        "expected a highlighted keyword span"
    );
    assert!(
        dom::exists(
            &client,
            Locator::Css(".pointer-events-none.absolute.inset-0 .text-syntax-string")
        )
        .await,
        "expected a highlighted string literal span"
    );
    assert!(
        dom::exists(
            &client,
            Locator::Css(".pointer-events-none.absolute.inset-0 .text-syntax-comment")
        )
        .await,
        "expected a highlighted comment span"
    );
    let overlay_text = dom::text_of(&client, overlay).await;
    assert_eq!(overlay_text, "SELECT 'x' -- c");

    eprintln!("== Tab in the SQL editor appends the configured tab width in spaces ==");
    ensure_expanded(&client).await;
    dom::set_value(&client, sql_editor, "SELECT 1").await;
    dom::find(&client, sql_editor).await.click().await.unwrap();
    dom::press_tab(&client).await;
    let value_after_tab = dom::find(&client, sql_editor)
        .await
        .prop("value")
        .await
        .unwrap()
        .unwrap_or_default();
    // Default tab width is 4 spaces (no settings.json seeded by the fixture).
    assert_eq!(value_after_tab, "SELECT 1    ");

    eprintln!("== caps rendered rows to the default row limit (1000) ==");
    run_query(&client, "SELECT generate_series(1, 1500) AS n").await;
    assert!(
        dom::displayed(&client, Locator::Css(".output-scroll table")).await,
        "results table should be displayed"
    );
    let output_text = dom::wait_for_text(&client, output_area, matches_row_timing_summary).await;
    assert!(
        output_text.contains("1500 rows"),
        "expected stats to report every row the query returned, got: {output_text}"
    );
    // Only the data-level cap (`default_row_limit`) is being checked here —
    // not literal DOM row count, which virtualization (#100) now keeps
    // small (~30 mounted at a time) regardless of how many rows the capped
    // dataset actually has. Paging to the end and reading the last row's
    // value confirms the capped dataset stops at 1000, not 1500.
    // The "Next" button stays in the DOM on the last page too (just
    // `disabled`, per `render_pagination`) rather than disappearing, so
    // this can't loop on its mere existence — 1000 capped rows at 500 per
    // page is exactly 2 pages, so one click reaches the last one.
    let next_page_xpath = locator::aria("Next results page");
    dom::click(&client, Locator::XPath(&next_page_xpath)).await;
    // Still virtualized within this last page (500 rows, same as the
    // pagination test above) — scroll to the bottom of the viewport so the
    // page's actual last row (rather than a mid-page virtual window, or
    // the `aria-hidden` bottom spacer) is what's mounted as `:last-child`.
    client
        .execute(
            "const viewport = document.getElementById('result-rows-viewport'); viewport.scrollTop = viewport.scrollHeight; viewport.dispatchEvent(new Event('scroll'));",
            vec![],
        )
        .await
        .unwrap();
    let last_row_value = dom::wait_for_text(
        &client,
        Locator::Css(".output-scroll tbody tr:last-child td:first-child"),
        |value| value == "1000",
    )
    .await;
    assert_eq!(
        last_row_value, "1000",
        "expected the capped dataset's last row to be 1000, not 1500"
    );

    eprintln!("== submits the SQL editor with Cmd/Ctrl+Enter instead of plain Enter ==");
    ensure_expanded(&client).await;
    dom::find(&client, sql_editor).await.click().await.unwrap();
    dom::set_value(&client, sql_editor, "SELECT 1").await;
    dom::press_ctrl_enter(&client).await;

    let output_text = dom::wait_for_text(&client, output_area, |t| {
        t.contains("LATEST QUERY · SELECT 1")
    })
    .await;
    assert!(
        output_text.contains("LATEST QUERY · SELECT 1"),
        "expected output to contain 'LATEST QUERY · SELECT 1', got: {output_text}"
    );
}
