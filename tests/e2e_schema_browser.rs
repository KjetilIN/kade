#![cfg(feature = "e2e-testing")]
#![allow(clippy::unwrap_used, clippy::too_many_lines)]

mod support;

use fantoccini::Locator;
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4507;

#[tokio::test(flavor = "current_thread")]
async fn schema_browser_tree() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;

    let open_project_xpath = locator::text_partial("button", "Open project");
    let project_name_xpath = locator::text_exact("button", "E2E Connected Project");
    let connected_pill = Locator::Css(r#"nav [title="Connected"]"#);
    let browser = Locator::Css("#schema-browser");
    let customers = Locator::Css(r#"[data-table="customers"]"#);
    let orders = Locator::Css(r#"[data-table="orders"]"#);

    eprintln!("== lists tables grouped under the public schema ==");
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

    let _ = dom::wait_for_text(&client, connected_pill, |t| t.contains("kade")).await;
    let browser_text = dom::wait_for_text(&client, browser, |t| t.contains("customers")).await;
    assert!(
        browser_text.contains("public"),
        "expected schema name 'public', got: {browser_text}"
    );
    assert!(
        browser_text.contains("customers"),
        "expected table 'customers', got: {browser_text}"
    );
    assert!(
        browser_text.contains("orders"),
        "expected table 'orders', got: {browser_text}"
    );
    assert!(
        browser_text.contains("addresses"),
        "expected table 'addresses', got: {browser_text}"
    );
    assert!(
        dom::displayed(&client, customers).await,
        "customers table row should be displayed"
    );
    assert!(
        dom::displayed(&client, orders).await,
        "orders table row should be displayed"
    );

    eprintln!("== shows an approximate row-count badge per table ==");
    // Can't assert an exact number — pg_class.reltuples depends on
    // autovacuum/ANALYZE timing in the fresh test DB — just that some
    // estimate renders.
    let customers_text = dom::text_of(&client, customers).await;
    assert!(
        customers_text.contains("rows"),
        "expected a row-count estimate badge on customers, got: {customers_text}"
    );

    eprintln!("== expanding a table lists columns with types and PK ==");
    let expand_customers = locator::aria("Expand table public.customers");
    dom::find(&client, Locator::XPath(&expand_customers))
        .await
        .click()
        .await
        .unwrap();
    let id_col = Locator::Css(r#"[data-column="id"]"#);
    let email_col = Locator::Css(r#"[data-column="email"]"#);
    let id_text = dom::wait_for_text(&client, id_col, |t| t.contains("id")).await;
    assert!(
        id_text.contains("PK"),
        "expected PK badge on customers.id, got: {id_text}"
    );
    let email_text = dom::text_of(&client, email_col).await;
    assert!(
        email_text.contains("email"),
        "expected column name email, got: {email_text}"
    );
    assert!(
        !email_text.contains("PK"),
        "email should not be marked PK, got: {email_text}"
    );

    eprintln!("== clicking a table name inserts it into the query editor ==");
    let insert_customers = locator::aria("Insert customers");
    dom::find(&client, Locator::XPath(&insert_customers))
        .await
        .click()
        .await
        .unwrap();
    let sql_editor = Locator::Css("#sql-editor");
    let editor_value = dom::find(&client, sql_editor)
        .await
        .prop("value")
        .await
        .unwrap()
        .unwrap_or_default();
    assert_eq!(editor_value, "customers");

    eprintln!("== clicking a column name inserts it into the query editor ==");
    let insert_id = locator::aria("Insert id");
    dom::find(&client, Locator::XPath(&insert_id))
        .await
        .click()
        .await
        .unwrap();
    let editor_value = dom::find(&client, sql_editor)
        .await
        .prop("value")
        .await
        .unwrap()
        .unwrap_or_default();
    assert_eq!(editor_value, "customers id");

    eprintln!("== collapsing a table hides its columns ==");
    let collapse_customers = locator::aria("Collapse table public.customers");
    dom::find(&client, Locator::XPath(&collapse_customers))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::not_exists(&client, id_col).await,
        "id column should be hidden after collapsing the table"
    );

    eprintln!("== collapsing a schema hides its tables ==");
    let collapse_xpath = locator::aria("Collapse schema public");
    dom::find(&client, Locator::XPath(&collapse_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::not_exists(&client, customers).await,
        "customers should be hidden after collapsing public"
    );

    eprintln!("== expanding a schema shows its tables again ==");
    let expand_xpath = locator::aria("Expand schema public");
    dom::find(&client, Locator::XPath(&expand_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::displayed(&client, customers).await,
        "customers should be visible after expanding public"
    );

    eprintln!("== hiding the sidebar removes the tree ==");
    let hide_xpath = locator::aria("Hide schema browser");
    dom::find(&client, Locator::XPath(&hide_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::not_exists(&client, customers).await,
        "customers should be hidden when the sidebar is collapsed"
    );

    eprintln!("== showing the sidebar restores the tree ==");
    let show_xpath = locator::aria("Show schema browser");
    dom::find(&client, Locator::XPath(&show_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::displayed(&client, customers).await,
        "customers should be visible after reopening the sidebar"
    );

    eprintln!("== filtering narrows the tree to matching tables ==");
    let filter_input = Locator::Css("#schema-browser-filter");
    dom::set_value(&client, filter_input, "ord").await;
    assert!(
        dom::displayed(&client, orders).await,
        "orders should still be displayed while filtering for 'ord'"
    );
    assert!(
        dom::not_exists(&client, customers).await,
        "customers should be hidden while filtering for 'ord'"
    );
    dom::set_value(&client, filter_input, "").await;
    assert!(
        dom::displayed(&client, customers).await,
        "customers should reappear once the filter is cleared"
    );

    eprintln!("== clicking refresh re-fetches without losing the tree ==");
    let refresh_xpath = locator::aria("Refresh schema");
    dom::find(&client, Locator::XPath(&refresh_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::displayed(&client, customers).await,
        "customers should still be visible after a manual refresh"
    );
}
