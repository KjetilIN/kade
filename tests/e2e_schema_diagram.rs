#![cfg(feature = "e2e-testing")]
#![allow(clippy::unwrap_used, clippy::too_many_lines)]

mod support;

use std::time::{Duration, Instant};

use fantoccini::{Client, Locator};
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4513;

const ORDERS: &str = r#"#schema-diagram [data-table="public.orders"]"#;
const CUSTOMERS: &str = r#"#schema-diagram [data-table="public.customers"]"#;

async fn card_style(client: &Client, selector: &str) -> String {
    dom::attr(client, Locator::Css(selector), "style")
        .await
        .unwrap_or_default()
}

/// Synthesized DOM mouse events, the same way the context-menu case in
/// `e2e_project_page_connected.rs` drives the result grid: press on the
/// card, move over the diagram viewport (which owns the move/up handlers),
/// release.
async fn drag_card(client: &Client, selector: &str, dx: f64, dy: f64) {
    let script = format!(
        "const card = document.querySelector({selector:?});
         const view = document.getElementById('schema-diagram');
         const r = card.getBoundingClientRect();
         const x = r.left + 20, y = r.top + 12;
         const ev = (type, cx, cy) => new MouseEvent(type, {{ bubbles: true, cancelable: true, button: 0, buttons: 1, clientX: cx, clientY: cy }});
         card.dispatchEvent(ev('mousedown', x, y));
         view.dispatchEvent(ev('mousemove', x + {dx} / 2, y + {dy} / 2));
         view.dispatchEvent(ev('mousemove', x + {dx}, y + {dy}));
         view.dispatchEvent(ev('mouseup', x + {dx}, y + {dy}));"
    );
    client.execute(&script, vec![]).await.unwrap();
}

async fn wait_for_style_change(client: &Client, selector: &str, before: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let now = card_style(client, selector).await;
        if now != before {
            return now;
        }
        assert!(
            Instant::now() < deadline,
            "style of {selector} never changed from {before}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn open_tab(client: &Client, name: &str) {
    let tab = locator::text_partial("button", name);
    dom::click(client, Locator::XPath(&tab)).await;
}

#[tokio::test(flavor = "current_thread")]
async fn schema_diagram_tab() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;

    eprintln!("== the Diagram tab draws a card per table ==");
    let open_project_xpath = locator::text_partial("button", "Open project");
    dom::click(&client, Locator::XPath(&open_project_xpath)).await;
    let project_name_xpath = locator::text_exact("button", "E2E Connected Project");
    dom::click(&client, Locator::XPath(&project_name_xpath)).await;
    let _ = dom::wait_for_text(&client, Locator::Css(r#"nav [title="Connected"]"#), |t| {
        t.contains("kade")
    })
    .await;
    open_tab(&client, "Diagram").await;

    for table in ["customers", "orders", "order_items", "products", "payments"] {
        let selector = format!(r#"#schema-diagram [data-table="public.{table}"]"#);
        assert!(
            dom::displayed(&client, Locator::Css(&selector)).await,
            "expected a diagram card for public.{table}"
        );
    }

    eprintln!("== cards list columns with types and PK/FK markers ==");
    let orders_id = format!(r#"{ORDERS} [data-column="id"]"#);
    let id_text = dom::text_of(&client, Locator::Css(&orders_id)).await;
    assert!(
        id_text.contains("PK"),
        "orders.id should be PK, got: {id_text}"
    );
    let orders_customer = format!(r#"{ORDERS} [data-column="customer_id"]"#);
    let customer_text = dom::text_of(&client, Locator::Css(&orders_customer)).await;
    assert!(
        customer_text.contains("FK") && customer_text.contains("bigint"),
        "orders.customer_id should be an FK with its type, got: {customer_text}"
    );

    eprintln!("== foreign keys are drawn as edges between tables ==");
    assert!(
        dom::exists(
            &client,
            Locator::Css(
                r#"#schema-diagram [data-edge][data-from="public.orders"][data-to="public.customers"]"#
            )
        )
        .await,
        "expected an orders -> customers edge"
    );
    assert!(
        dom::exists(
            &client,
            Locator::Css(
                r#"#schema-diagram [data-edge][data-from="public.order_items"][data-to="public.products"]"#
            )
        )
        .await,
        "expected an order_items -> products edge"
    );

    eprintln!("== dragging a card moves it and saves the layout ==");
    let auto_style = card_style(&client, ORDERS).await;
    drag_card(&client, ORDERS, 160.0, 90.0).await;
    let dragged_style = wait_for_style_change(&client, ORDERS, &auto_style).await;
    let layout_file = home
        .path()
        .join(".kade/projects/kade-e2e-connected/diagram.json");
    let saved = std::fs::read_to_string(&layout_file).unwrap();
    assert!(
        saved.contains("public.orders"),
        "expected the layout file to hold orders' position, got: {saved}"
    );

    eprintln!("== the dragged position survives leaving and reopening the tab ==");
    open_tab(&client, "Query").await;
    assert!(dom::not_exists(&client, Locator::Css(ORDERS)).await);
    open_tab(&client, "Diagram").await;
    assert!(dom::displayed(&client, Locator::Css(ORDERS)).await);
    assert_eq!(card_style(&client, ORDERS).await, dragged_style);

    eprintln!("== clicking a card selects it ==");
    drag_card(&client, CUSTOMERS, 0.0, 0.0).await;
    let selected = dom::attr(&client, Locator::Css(CUSTOMERS), "data-selected").await;
    assert_eq!(selected.as_deref(), Some("true"));

    eprintln!("== the filter dims tables that don't match ==");
    dom::set_value(&client, Locator::Css("#schema-diagram-filter"), "payments").await;
    // Hover/selection would override filter dimming; clear both first.
    client
        .execute(
            "document.getElementById('schema-diagram').dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
             document.getElementById('schema-diagram').dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0 }));",
            vec![],
        )
        .await
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let class = dom::attr(&client, Locator::Css(CUSTOMERS), "class")
            .await
            .unwrap_or_default();
        if class.contains("opacity-35") {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "customers was never dimmed: {class}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    dom::set_value(&client, Locator::Css("#schema-diagram-filter"), "").await;

    eprintln!("== Auto-layout puts the dragged card back ==");
    let auto_layout = locator::aria("Auto-layout");
    dom::click(&client, Locator::XPath(&auto_layout)).await;
    let reset_style = wait_for_style_change(&client, ORDERS, &dragged_style).await;
    assert_eq!(reset_style, auto_style);
}
