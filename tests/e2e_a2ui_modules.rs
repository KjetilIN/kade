#![cfg(feature = "e2e-testing")]
#![allow(clippy::unwrap_used, clippy::too_many_lines)]

//! The agent's `a2ui` modules against the docker sample DB. The suite can't
//! drive a real model, so the answer is seeded with `KADE_E2E_AGENT_REPLY`.

mod support;

use std::time::{Duration, Instant};

use fantoccini::{Client, Locator};
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4518;

const REPLY: &str = r#"Here are the categories.
```a2ui
{"v": 1, "title": "Products per category",
 "params": {"top": {"kind": "number", "label": "Categories", "default": 3, "min": 1, "max": 5, "step": 1}},
 "queries": {
   "per_category": "SELECT c.name AS category, COUNT(p.id)::float8 AS products FROM categories c JOIN products p ON p.category_id = c.id GROUP BY c.name ORDER BY products DESC, c.name LIMIT {{top}}",
   "total": "SELECT COUNT(*)::float8 AS n FROM categories"
 },
 "layout": [
   {"type": "metric", "label": "Categories", "query": "total", "column": "n"},
   {"type": "bar_chart", "query": "per_category", "label_column": "category", "value_column": "products"},
   {"type": "sql", "title": "All categories", "sql": "SELECT * FROM categories"},
   {"type": "choices", "prompt": "Next?", "options": [{"label": "Show the products"}]}
 ]}
```
And a closer look.
```a2ui
{"v": 1, "title": "A closer look",
 "params": {"sort": {"kind": "column", "label": "Sort by", "default": "products", "options": ["products", "category"]}},
 "queries": {
   "board": "SELECT c.name AS category, COUNT(p.id)::float8 AS products FROM categories c JOIN products p ON p.category_id = c.id GROUP BY c.name ORDER BY {{sort}} DESC LIMIT 5",
   "daily": "SELECT created_at::date::text AS day, COUNT(*)::float8 AS orders FROM orders GROUP BY 1 ORDER BY 1"
 },
 "layout": [
   {"type": "table", "query": "board"},
   {"type": "line_chart", "query": "daily", "x_column": "day", "y_column": "orders"},
   {"type": "distribution", "table": "orders", "column": "status"},
   {"type": "join_path", "from": "order_items", "to": "customers"},
   {"type": "choices", "options": [{"label": "Revenue"}], "allow_other": true}
 ]}
```
"#;

/// How many elements match `selector` right now.
async fn count(client: &Client, selector: &str) -> usize {
    let script = format!("return document.querySelectorAll({selector:?}).length;");
    let value = client.execute(&script, vec![]).await.unwrap();
    usize::try_from(value.as_u64().unwrap_or_default()).unwrap()
}

/// Polls until `selector` matches exactly `expected` elements.
async fn wait_for_count(client: &Client, selector: &str, expected: usize) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let found = count(client, selector).await;
        if found == expected {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "{selector}: expected {expected}, found {found}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a2ui_modules() {
    let home = fixtures::seeded_home();
    let (_app, client) =
        process::launch_with_env(PORT, home.path(), &[("KADE_E2E_AGENT_REPLY", REPLY)]).await;

    dom::click(
        &client,
        Locator::XPath(&locator::text_partial("button", "Open project")),
    )
    .await;
    dom::click(
        &client,
        Locator::XPath(&locator::text_exact("button", "E2E Connected Project")),
    )
    .await;
    let _ = dom::wait_for_text(&client, Locator::Css(r#"nav [title="Connected"]"#), |t| {
        t.contains("kade")
    })
    .await;
    dom::click(
        &client,
        Locator::XPath(&locator::text_exact("button", "Agent")),
    )
    .await;

    eprintln!("== the module renders in place of its block ==");
    assert!(dom::displayed(&client, Locator::Css(".a2ui-module")).await);
    let title = dom::text_of(&client, Locator::Css(".a2ui-title")).await;
    assert_eq!(title, "Products per category");
    let transcript = dom::text_of(&client, Locator::Css("#agent-transcript")).await;
    assert!(
        !transcript.contains("\"v\": 1"),
        "the block's JSON must not show: {transcript}"
    );

    eprintln!("== the metric and the chart show rows from the database ==");
    let metric = dom::wait_for_text(&client, Locator::Css(".a2ui-metric-value"), |t| {
        t.chars().any(|c| c.is_ascii_digit())
    })
    .await;
    assert!(
        metric.chars().all(|c| c.is_ascii_digit() || c == ','),
        "{metric}"
    );
    wait_for_count(&client, ".a2ui-bar", 3).await;

    eprintln!("== moving the slider re-runs the chart's query ==");
    client
        .execute(
            r#"const input = document.querySelector('.a2ui-params input[type="range"]');
               input.value = '1';
               input.dispatchEvent(new Event('input', { bubbles: true }));
               input.dispatchEvent(new Event('change', { bubbles: true }));"#,
            vec![],
        )
        .await
        .unwrap();
    wait_for_count(&client, ".a2ui-bar", 1).await;
    let shown = dom::text_of(&client, Locator::Css(".a2ui-param-value")).await;
    assert_eq!(shown, "1");

    eprintln!("== Open in editor puts the SQL in the composer ==");
    dom::click(
        &client,
        Locator::XPath(&locator::text_exact("button", "Open in editor")),
    )
    .await;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let value = client
            .execute(
                "return document.querySelector('#sql-editor')?.value ?? '';",
                vec![],
            )
            .await
            .unwrap();
        if value.as_str() == Some("SELECT * FROM categories") {
            break;
        }
        assert!(Instant::now() < deadline, "editor holds {value}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    eprintln!("== phase 2: a column param re-sorts, the rest renders from the DB ==");
    assert_eq!(count(&client, ".a2ui-module").await, 2);
    let first_row = || async {
        client
            .execute(
                "return document.querySelectorAll('.a2ui-table tbody tr')[0]?.innerText ?? '';",
                vec![],
            )
            .await
            .unwrap()
            .as_str()
            .unwrap_or_default()
            .to_string()
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while first_row().await.is_empty() {
        assert!(Instant::now() < deadline, "the leaderboard never filled");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let by_products = first_row().await;
    dom::click(
        &client,
        Locator::XPath(&locator::text_exact("button", "category")),
    )
    .await;
    let deadline = Instant::now() + Duration::from_secs(10);
    while first_row().await == by_products {
        assert!(
            Instant::now() < deadline,
            "sorting by category changed nothing"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(dom::displayed(&client, Locator::Css(".a2ui-line")).await);
    let summary = dom::wait_for_text(&client, Locator::Css(".a2ui-distribution"), |t| {
        t.contains("distinct values")
    })
    .await;
    assert!(summary.contains("orders.status"), "{summary}");
    let path = dom::text_of(&client, Locator::Css(".a2ui-join-path")).await;
    assert!(
        path.contains("order_items") && path.contains("orders") && path.contains("customers"),
        "{path}"
    );

    eprintln!("== a quick reply is sent as the next user message ==");
    dom::click(
        &client,
        Locator::XPath(&locator::text_exact("button", "Agent")),
    )
    .await;
    dom::click(
        &client,
        Locator::XPath(&locator::text_exact("button", "Show the products")),
    )
    .await;
    let transcript = dom::wait_for_text(&client, Locator::Css("#agent-transcript"), |t| {
        t.matches("Show the products").count() >= 2
    })
    .await;
    assert!(
        transcript.matches("Show the products").count() >= 2,
        "expected the reply as a user message: {transcript}"
    );
}
