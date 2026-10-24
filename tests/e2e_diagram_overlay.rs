#![cfg(feature = "e2e-testing")]
#![allow(clippy::unwrap_used)]

mod support;

use std::time::{Duration, Instant};

use fantoccini::{Client, Locator};
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4517;

const PAYMENTS_EDGE: &str =
    r#"#schema-diagram [data-edge][data-from="public.payments"][data-to="public.orders"] text"#;
const ORDERS_EDGE: &str =
    r#"#schema-diagram [data-edge][data-from="public.orders"][data-to="public.customers"] text"#;

/// Profiling runs one query per key and table, so give it longer than the
/// usual 10 seconds.
async fn wait_for_label(client: &Client, selector: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(label) = dom::attr(client, Locator::Css(selector), "data-cardinality").await {
            return label;
        }
        assert!(
            Instant::now() < deadline,
            "no cardinality label on {selector}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn diagram_overlay() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;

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
        Locator::XPath(&locator::text_partial("button", "Diagram")),
    )
    .await;
    assert!(dom::displayed(&client, Locator::Css("#schema-diagram-overlay")).await);
    assert!(dom::not_exists(&client, Locator::Css("[data-cardinality]")).await);

    eprintln!("== turning Relations on profiles the data and labels the edges ==");
    dom::click(&client, Locator::Css("#schema-diagram-overlay")).await;
    // payments.order_id is UNIQUE in the seed schema; orders have many per customer.
    assert_eq!(wait_for_label(&client, PAYMENTS_EDGE).await, "1:1");
    let orders = wait_for_label(&client, ORDERS_EDGE).await;
    assert!(orders.starts_with("1:N · avg "), "{orders}");
    let pressed = dom::attr(
        &client,
        Locator::Css("#schema-diagram-overlay"),
        "aria-checked",
    )
    .await;
    assert_eq!(pressed.as_deref(), Some("true"));
    let profiled = dom::wait_for_text(&client, Locator::Css("#schema-diagram-profile-age"), |t| {
        t.ends_with("ago") || t == "just now"
    })
    .await;
    assert_eq!(profiled, "just now");
    let cache = home
        .path()
        .join(".kade/projects/kade-e2e-connected/profile.json");
    let cached = std::fs::read_to_string(&cache).unwrap();
    assert!(cached.contains("payments_order_id_fkey"), "{cached}");

    eprintln!("== toggling the overlay off hides the labels ==");
    dom::click(&client, Locator::Css("#schema-diagram-overlay")).await;
    assert!(dom::not_exists(&client, Locator::Css("[data-cardinality]")).await);
    let pressed = dom::attr(
        &client,
        Locator::Css("#schema-diagram-overlay"),
        "aria-checked",
    )
    .await;
    assert_eq!(pressed.as_deref(), Some("false"));

    eprintln!("== and back on, from the cache, without profiling again ==");
    dom::click(&client, Locator::Css("#schema-diagram-overlay")).await;
    assert_eq!(wait_for_label(&client, PAYMENTS_EDGE).await, "1:1");
}
