#![cfg(feature = "e2e-testing")]
#![allow(clippy::unwrap_used, clippy::too_many_lines)]

mod support;

use std::time::{Duration, Instant};

use fantoccini::{Client, Locator};
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4516;

const CUSTOMERS: &str = r#"#schema-diagram [data-table="public.customers"]"#;
const ORDERS: &str = r#"#schema-diagram [data-table="public.orders"]"#;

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
    let notes_file = home
        .path()
        .join(".kade/projects/kade-e2e-connected/notes.json");
    // A note the agent saved earlier, for the delete step.
    std::fs::create_dir_all(notes_file.parent().unwrap()).unwrap();
    std::fs::write(
        &notes_file,
        r#"{"notes":[{"target":"public.orders","text":"agent wrote this","author":"Agent","created_at":1}]}"#,
    )
    .unwrap();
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
    assert!(dom::displayed(&client, Locator::Css(CUSTOMERS)).await);
    assert!(dom::not_exists(&client, Locator::Css(&format!("{CUSTOMERS} .note-badge"))).await);
    assert!(dom::not_exists(&client, Locator::Css("#schema-diagram-side")).await);

    eprintln!("== a card's \"+\" opens the panel with the composer focused ==");
    // The "+" only shows on hover, which a synthetic event can't produce.
    client
        .execute(
            &format!(
                "document.querySelector({:?}).click();",
                format!("{CUSTOMERS} .note-ghost")
            ),
            vec![],
        )
        .await
        .unwrap();
    let title = dom::wait_for_text(&client, Locator::Css("#schema-diagram-side-title"), |t| {
        t == "customers"
    })
    .await;
    assert_eq!(title, "customers");
    let panel = dom::text_of(&client, Locator::Css("#schema-diagram-side")).await;
    assert!(panel.contains("No notes yet"), "{panel}");
    let deadline = Instant::now() + Duration::from_secs(5);
    while client
        .execute("return document.activeElement?.id ?? '';", vec![])
        .await
        .unwrap()
        .as_str()
        != Some("schema-diagram-note-input")
    {
        assert!(Instant::now() < deadline, "the composer never got focus");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    eprintln!("== Enter adds a note, badged on the card and saved ==");
    dom::set_value(
        &client,
        Locator::Css("#schema-diagram-note-input"),
        "unique per customer",
    )
    .await;
    dom::press_enter(&client).await;
    let card = dom::wait_for_text(
        &client,
        Locator::Css("#schema-diagram-side .note-card"),
        |t| t.contains("unique per customer"),
    )
    .await;
    assert!(card.contains("You"), "{card}");
    let badge = dom::wait_for_text(
        &client,
        Locator::Css(&format!("{CUSTOMERS} .note-badge")),
        |t| t.contains('1'),
    )
    .await;
    assert!(badge.contains('1'), "{badge}");
    wait_for_file(&notes_file, |text| {
        text.contains("public.customers") && text.contains("unique per customer")
    })
    .await;

    eprintln!("== clicking a note edits it in place, saved on blur ==");
    dom::click(&client, Locator::Css("#schema-diagram-side .note-text")).await;
    dom::set_value(
        &client,
        Locator::XPath(&locator::aria("Edit note")),
        "lower-cased and unique",
    )
    .await;
    dom::click(&client, Locator::Css("#schema-diagram-side-title")).await;
    let edited = dom::wait_for_text(
        &client,
        Locator::Css("#schema-diagram-side .note-text"),
        |t| t.contains("lower-cased and unique"),
    )
    .await;
    assert!(edited.contains("lower-cased and unique"), "{edited}");
    wait_for_file(&notes_file, |text| text.contains("lower-cased and unique")).await;

    eprintln!("== clearing a note deletes it and its badge ==");
    dom::click(&client, Locator::Css("#schema-diagram-side .note-text")).await;
    dom::set_value(&client, Locator::XPath(&locator::aria("Edit note")), " ").await;
    dom::click(&client, Locator::Css("#schema-diagram-side-title")).await;
    assert!(dom::not_exists(&client, Locator::Css("#schema-diagram-side .note-card")).await);
    assert!(dom::not_exists(&client, Locator::Css(&format!("{CUSTOMERS} .note-badge"))).await);
    wait_for_file(&notes_file, |text| !text.contains("lower-cased")).await;

    eprintln!("== Notes… on another table swaps the panel ==");
    mouse_on(&client, ORDERS, "contextmenu").await;
    dom::click(
        &client,
        Locator::XPath(&locator::text_exact("button", "Notes…")),
    )
    .await;
    let title = dom::wait_for_text(&client, Locator::Css("#schema-diagram-side-title"), |t| {
        t == "orders"
    })
    .await;
    assert_eq!(title, "orders");
    assert_eq!(
        dom::find_all(&client, Locator::Css("#schema-diagram-side"))
            .await
            .len(),
        1
    );

    eprintln!("== an agent note is deleted through the trash and a confirmation ==");
    let agent_card = r#"#schema-diagram-side .note-card[data-author="agent"]"#;
    let card = dom::text_of(&client, Locator::Css(agent_card)).await;
    assert!(card.contains("agent wrote this"), "{card}");
    // The trash only shows on hover, which a synthetic event can't produce.
    let press_trash = format!(
        "document.querySelector({:?}).click();",
        format!(r#"{agent_card} [aria-label="Delete note"]"#)
    );
    client.execute(&press_trash, vec![]).await.unwrap();
    let asking = dom::wait_for_text(&client, Locator::Css(agent_card), |t| {
        t.contains("Delete this note?")
    })
    .await;
    assert!(asking.contains("Cancel"), "{asking}");
    dom::click(
        &client,
        Locator::XPath(&locator::text_exact("button", "Cancel")),
    )
    .await;
    let kept = dom::wait_for_text(&client, Locator::Css(agent_card), |t| {
        t.contains("agent wrote this")
    })
    .await;
    assert!(kept.contains("agent wrote this"), "{kept}");
    client.execute(&press_trash, vec![]).await.unwrap();
    dom::click(
        &client,
        Locator::XPath(&locator::text_exact("button", "Delete")),
    )
    .await;
    assert!(dom::not_exists(&client, Locator::Css(agent_card)).await);
    assert!(dom::not_exists(&client, Locator::Css(&format!("{ORDERS} .note-badge"))).await);
    wait_for_file(&notes_file, |text| !text.contains("agent wrote this")).await;

    eprintln!("== the × closes it ==");
    dom::click(&client, Locator::XPath(&locator::aria("Close notes"))).await;
    assert!(dom::not_exists(&client, Locator::Css("#schema-diagram-side")).await);
}
