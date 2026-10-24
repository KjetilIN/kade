#![cfg(feature = "e2e-testing")]
#![allow(clippy::unwrap_used, clippy::too_many_lines)]

mod support;

use std::time::{Duration, Instant};

use fantoccini::{Client, Locator};
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4515;

const ORDERS: &str = r#"#schema-diagram [data-table="public.orders"]"#;
const CUSTOMERS: &str = r#"#schema-diagram [data-table="public.customers"]"#;

/// Dispatches a synthesized mouse event of `kind` on `selector`.
async fn mouse_on(client: &Client, selector: &str, kind: &str) {
    let script = format!(
        "const el = document.querySelector({selector:?});
         const r = el.getBoundingClientRect();
         el.dispatchEvent(new MouseEvent({kind:?}, {{ bubbles: true, cancelable: true, button: {button}, buttons: 1, clientX: r.left + 20, clientY: r.top + 12 }}));",
        button = if kind == "contextmenu" { 2 } else { 0 },
    );
    client.execute(&script, vec![]).await.unwrap();
}

async fn select_only(client: &Client, selector: &str) {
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
    mouse_on(client, selector, "mousedown").await;
    mouse_on(client, "#schema-diagram", "mouseup").await;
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

#[tokio::test(flavor = "current_thread")]
async fn diagram_groups() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;
    let layout_file = home
        .path()
        .join(".kade/projects/kade-e2e-connected/diagram.json");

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
    assert!(dom::displayed(&client, Locator::Css(ORDERS)).await);

    eprintln!("== New group… puts the selected table in a named region ==");
    select_only(&client, ORDERS).await;
    mouse_on(&client, ORDERS, "contextmenu").await;
    dom::click(
        &client,
        Locator::XPath(&locator::text_exact("button", "New group…")),
    )
    .await;
    dom::set_value(&client, Locator::Css("#schema-diagram-new-group"), "Sales").await;
    dom::press_enter(&client).await;
    assert!(
        dom::displayed(
            &client,
            Locator::Css(r#"#schema-diagram [data-group="Sales"]"#)
        )
        .await,
        "expected a Sales region"
    );
    wait_for_file(&layout_file, |text| {
        text.contains("\"Sales\"") && text.contains("public.orders")
    })
    .await;

    eprintln!("== another table can join the group from the menu ==");
    select_only(&client, CUSTOMERS).await;
    mouse_on(&client, CUSTOMERS, "contextmenu").await;
    dom::click(
        &client,
        Locator::XPath(&locator::text_exact("button", "Sales")),
    )
    .await;
    wait_for_file(&layout_file, |text| {
        let groups = text.split("\"groups\"").nth(1).unwrap_or_default();
        groups.contains("public.customers") && groups.contains("public.orders")
    })
    .await;

    eprintln!("== double-clicking the label renames the group ==");
    client
        .execute(
            r#"document.querySelector('[data-group="Sales"] .group-label')
                 .dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));"#,
            vec![],
        )
        .await
        .unwrap();
    dom::set_value(&client, Locator::Css(".group-rename"), "Orders and Billing").await;
    dom::press_enter(&client).await;
    assert!(
        dom::displayed(
            &client,
            Locator::Css(r#"#schema-diagram [data-group="Orders and Billing"]"#)
        )
        .await
    );
    wait_for_file(&layout_file, |text| text.contains("Orders and Billing")).await;

    eprintln!("== removing every table from a group removes the region ==");
    for card in [ORDERS, CUSTOMERS] {
        select_only(&client, card).await;
        mouse_on(&client, card, "contextmenu").await;
        dom::click(
            &client,
            Locator::XPath(&locator::text_exact("button", "Remove from group")),
        )
        .await;
    }
    assert!(dom::not_exists(&client, Locator::Css("#schema-diagram [data-group]")).await);
    wait_for_file(&layout_file, |text| !text.contains("Orders and Billing")).await;
}
