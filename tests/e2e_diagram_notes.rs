#![cfg(feature = "e2e-testing")]
#![allow(clippy::unwrap_used, clippy::too_many_lines)]

mod support;

use std::time::{Duration, Instant};

use fantoccini::{Client, Locator};
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4516;

const CUSTOMERS: &str = r#"#schema-diagram [data-table="public.customers"]"#;

async fn mouse_on(client: &Client, selector: &str, kind: &str) {
    let script = format!(
        "const el = document.querySelector({selector:?});
         const r = el.getBoundingClientRect();
         el.dispatchEvent(new MouseEvent({kind:?}, {{ bubbles: true, cancelable: true, button: {button}, buttons: 1, clientX: r.left + 20, clientY: r.top + 12 }}));",
        button = if kind == "contextmenu" { 2 } else { 0 },
    );
    client.execute(&script, vec![]).await.unwrap();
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
async fn diagram_notes() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;
    let notes_file = home
        .path()
        .join(".kade/projects/kade-e2e-connected/notes.json");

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
    assert!(dom::displayed(&client, Locator::Css(CUSTOMERS)).await);
    assert!(dom::not_exists(&client, Locator::Css(".note-badge")).await);

    eprintln!("== Notes… opens the notes panel for one table ==");
    mouse_on(&client, CUSTOMERS, "contextmenu").await;
    dom::click(
        &client,
        Locator::XPath(&locator::text_exact("button", "Notes…")),
    )
    .await;
    let panel = dom::wait_for_text(&client, Locator::Css("#schema-diagram-notes"), |t| {
        t.contains("customers")
    })
    .await;
    assert!(panel.contains("No notes yet"), "{panel}");

    eprintln!("== a note on a column is saved and badged ==");
    client
        .execute(
            "const s = document.getElementById('schema-diagram-note-column');
             s.value = 'email';
             s.dispatchEvent(new Event('change', { bubbles: true }));",
            vec![],
        )
        .await
        .unwrap();
    dom::set_value(
        &client,
        Locator::Css("#schema-diagram-note-text"),
        "unique per customer",
    )
    .await;
    dom::click(&client, Locator::XPath(&locator::aria("Add note"))).await;
    let note = r#"#schema-diagram-notes [data-note="public.customers.email"]"#;
    let text = dom::wait_for_text(&client, Locator::Css(note), |t| {
        t.contains("unique per customer")
    })
    .await;
    assert!(text.contains("email · you"), "{text}");
    let badge = dom::wait_for_text(
        &client,
        Locator::Css(&format!("{CUSTOMERS} .note-badge")),
        |t| t.contains('1'),
    )
    .await;
    assert!(badge.contains('1'), "{badge}");
    assert!(
        dom::exists(
            &client,
            Locator::Css(&format!(
                r#"{CUSTOMERS} [data-column="email"] .column-note"#
            ))
        )
        .await
    );
    wait_for_file(&notes_file, |text| {
        text.contains("public.customers.email") && text.contains("unique per customer")
    })
    .await;

    eprintln!("== a note can be edited ==");
    dom::click(&client, Locator::XPath(&locator::aria("Edit note"))).await;
    dom::set_value(
        &client,
        Locator::Css(".note-edit"),
        "lower-cased and unique",
    )
    .await;
    dom::click(
        &client,
        Locator::XPath(&locator::text_exact("button", "Save")),
    )
    .await;
    let edited = dom::wait_for_text(&client, Locator::Css(note), |t| {
        t.contains("lower-cased and unique")
    })
    .await;
    assert!(edited.contains("lower-cased and unique"), "{edited}");
    wait_for_file(&notes_file, |text| text.contains("lower-cased and unique")).await;

    eprintln!("== deleting the note removes it and its badge ==");
    dom::click(&client, Locator::XPath(&locator::aria("Delete note"))).await;
    assert!(dom::not_exists(&client, Locator::Css(note)).await);
    assert!(dom::not_exists(&client, Locator::Css(".note-badge")).await);
    wait_for_file(&notes_file, |text| !text.contains("lower-cased")).await;

    eprintln!("== the panel closes ==");
    dom::click(&client, Locator::XPath(&locator::aria("Close notes"))).await;
    assert!(dom::not_exists(&client, Locator::Css("#schema-diagram-notes")).await);
}
