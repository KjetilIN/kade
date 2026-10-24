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

/// Dispatches a synthesized mouse event of `kind` at the centre of the
/// element `selector`, with Shift held when `shift`.
async fn mouse_on(client: &Client, selector: &str, kind: &str, shift: bool) {
    let script = format!(
        "const el = document.querySelector({selector:?});
         const r = el.getBoundingClientRect();
         el.dispatchEvent(new MouseEvent({kind:?}, {{ bubbles: true, cancelable: true, button: {button}, buttons: 1, shiftKey: {shift}, clientX: r.left + 20, clientY: r.top + 12 }}));",
        button = if kind == "contextmenu" { 2 } else { 0 },
    );
    client.execute(&script, vec![]).await.unwrap();
}

/// A click as the diagram sees it: press on the element, release over the
/// viewport.
async fn click_card(client: &Client, selector: &str, shift: bool) {
    mouse_on(client, selector, "mousedown", shift).await;
    mouse_on(client, "#schema-diagram", "mouseup", shift).await;
}

/// Clears the selection by clicking the empty background.
async fn click_background(client: &Client) {
    client
        .execute(
            "const v = document.getElementById('schema-diagram');
             const r = v.getBoundingClientRect();
             const ev = (type) => new MouseEvent(type, { bubbles: true, button: 0, buttons: 1, clientX: r.right - 5, clientY: r.bottom - 5 });
             v.dispatchEvent(ev('mousedown'));
             v.dispatchEvent(ev('mouseup'));",
            vec![],
        )
        .await
        .unwrap();
}

async fn is_selected(client: &Client, selector: &str) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let value = dom::attr(client, Locator::Css(selector), "data-selected").await;
        if value.as_deref() == Some("true") {
            return true;
        }
        if Instant::now() > deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn diagram_json(home: &fixtures::Home) -> std::path::PathBuf {
    home.path()
        .join(".kade/projects/kade-e2e-connected/diagram.json")
}

async fn wait_for_file(path: &std::path::Path, pred: impl Fn(&str) -> bool) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        if pred(&text) {
            return text;
        }
        assert!(
            Instant::now() < deadline,
            "{} never matched: {text}",
            path.display()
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
    // The agent input only shows once there's a key. The placeholder is never
    // sent anywhere: the test only drafts a message.
    let (_app, client) = process::launch_with_env(
        PORT,
        home.path(),
        &[("ANTHROPIC_API_KEY", fixtures::ANTHROPIC_PLACEHOLDER_KEY)],
    )
    .await;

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

    eprintln!("== shift-click adds a table to the selection ==");
    click_background(&client).await;
    click_card(&client, CUSTOMERS, false).await;
    click_card(&client, ORDERS, true).await;
    assert!(
        is_selected(&client, CUSTOMERS).await,
        "customers stays selected"
    );
    assert!(
        is_selected(&client, ORDERS).await,
        "orders joins the selection"
    );
    click_card(&client, ORDERS, true).await;
    let deadline = Instant::now() + Duration::from_secs(10);
    while dom::attr(&client, Locator::Css(ORDERS), "data-selected")
        .await
        .as_deref()
        != Some("false")
    {
        assert!(
            Instant::now() < deadline,
            "shift-click never deselected orders"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    eprintln!("== a shift-drag lasso selects every card it crosses ==");
    click_background(&client).await;
    let lasso = format!(
        "const a = document.querySelector({CUSTOMERS:?}).getBoundingClientRect();
         const b = document.querySelector({ORDERS:?}).getBoundingClientRect();
         const v = document.getElementById('schema-diagram');
         const left = Math.min(a.left, b.left) + 4, top = Math.min(a.top, b.top) + 4;
         const right = Math.max(a.left, b.left) + 8, bottom = Math.max(a.top, b.top) + 8;
         const ev = (type, x, y) => new MouseEvent(type, {{ bubbles: true, button: 0, buttons: 1, shiftKey: true, clientX: x, clientY: y }});
         v.dispatchEvent(ev('mousedown', left, top));
         v.dispatchEvent(ev('mousemove', right, bottom));
         v.dispatchEvent(ev('mouseup', right, bottom));"
    );
    client.execute(&lasso, vec![]).await.unwrap();
    assert!(
        is_selected(&client, CUSTOMERS).await,
        "the lasso catches customers"
    );
    assert!(
        is_selected(&client, ORDERS).await,
        "the lasso catches orders"
    );

    eprintln!("== right-click opens the menu for the selection ==");
    mouse_on(&client, ORDERS, "contextmenu", false).await;
    let menu = dom::wait_for_text(&client, Locator::Css("#schema-diagram-menu"), |t| {
        t.to_lowercase().contains("2 tables selected")
    })
    .await;
    assert!(
        menu.contains("customers · orders") || menu.contains("orders · customers"),
        "{menu}"
    );
    assert!(menu.contains("Explain how these relate"), "{menu}");
    assert!(dom::displayed(&client, Locator::Css("#schema-diagram-ask")).await);

    eprintln!("== Escape in the ask field closes the menu ==");
    client
        .execute(
            "document.getElementById('schema-diagram-ask').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));",
            vec![],
        )
        .await
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !dom::not_exists(&client, Locator::Css("#schema-diagram-menu")).await {
        assert!(Instant::now() < deadline, "Escape never closed the menu");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    eprintln!("== Show only these opens a view that can be saved ==");
    mouse_on(&client, ORDERS, "contextmenu", false).await;
    dom::click(
        &client,
        Locator::XPath(&locator::text_exact("button", "Show only these")),
    )
    .await;
    assert!(dom::displayed(&client, Locator::Css("#schema-diagram-view")).await);
    let payments = r#"#schema-diagram [data-table="public.payments"]"#;
    assert!(dom::not_exists(&client, Locator::Css(payments)).await);
    assert!(dom::displayed(&client, Locator::Css(ORDERS)).await);
    dom::set_value(&client, Locator::Css("#schema-diagram-view-name"), "Buyers").await;
    dom::click(&client, Locator::XPath(&locator::aria("Save view"))).await;
    wait_for_file(&diagram_json(&home), |text| text.contains("\"Buyers\"")).await;

    eprintln!("== leaving the view shows every table again ==");
    dom::click(&client, Locator::XPath(&locator::aria("Exit view"))).await;
    assert!(dom::displayed(&client, Locator::Css(payments)).await);

    eprintln!("== the saved view reopens from the Views menu ==");
    client
        .execute(
            "const s = document.getElementById('schema-diagram-views');
             s.value = 'Buyers';
             s.dispatchEvent(new Event('change', { bubbles: true }));",
            vec![],
        )
        .await
        .unwrap();
    let banner = dom::wait_for_text(&client, Locator::Css("#schema-diagram-view"), |t| {
        t.contains("Buyers")
    })
    .await;
    assert!(banner.contains("2 tables"), "{banner}");
    assert!(dom::not_exists(&client, Locator::Css(payments)).await);

    eprintln!("== deleting the view removes it from diagram.json ==");
    dom::click(&client, Locator::XPath(&locator::aria("Delete view"))).await;
    assert!(dom::displayed(&client, Locator::Css(payments)).await);
    wait_for_file(&diagram_json(&home), |text| !text.contains("Buyers")).await;
    assert!(dom::not_exists(&client, Locator::Css("#schema-diagram-views")).await);
}
