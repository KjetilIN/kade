#![cfg(feature = "e2e-testing")]
#![allow(clippy::unwrap_used)]

mod support;

use fantoccini::actions::{InputSource, KeyAction, KeyActions};
use fantoccini::{Client, Locator};
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4514;
const KEY_CONTROL: char = '\u{E009}';
const KEY_COMMA: char = ',';

const TOGGLE: &str = "#settings-allow-destructive-queries";
const CONFIRM_PANEL: &str = "#confirm-allow-destructive";

// Same approach as e2e_settings_anthropic.rs: raw key actions can't target a
// window, so the shortcut is sent several times and only needs to land once.
async fn open_agent_settings(client: &Client) {
    dom::find(client, Locator::Css("#app-theme-root")).await;
    dom::focus(client, "#app-theme-root").await;
    for _ in 0..8 {
        let actions = KeyActions::new("keyboard".to_string())
            .then(KeyAction::Down { value: KEY_CONTROL })
            .then(KeyAction::Down { value: KEY_COMMA })
            .then(KeyAction::Up { value: KEY_COMMA })
            .then(KeyAction::Up { value: KEY_CONTROL });
        client.perform_actions(actions).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let agent_xpath = locator::text_exact("button", "Agent");
    dom::click(client, Locator::XPath(&agent_xpath)).await;
    dom::find(client, Locator::Css(TOGGLE)).await;
}

async fn toggle_checked(client: &Client) -> String {
    dom::attr(client, Locator::Css(TOGGLE), "aria-checked")
        .await
        .unwrap_or_default()
}

async fn save(client: &Client) {
    let save_xpath = locator::text_exact("button", "Save");
    dom::click(client, Locator::XPath(&save_xpath)).await;
}

fn saved_setting(home: &fixtures::Home) -> serde_json::Value {
    let saved = std::fs::read_to_string(home.path().join(".kade/settings.json")).unwrap();
    let settings: serde_json::Value = serde_json::from_str(&saved).unwrap();
    settings["allow_agent_destructive_queries"].clone()
}

#[tokio::test(flavor = "current_thread")]
async fn destructive_queries_are_off_by_default_and_need_confirming_to_turn_on() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;

    eprintln!("== off by default ==");
    open_agent_settings(&client).await;
    assert_eq!(toggle_checked(&client).await, "false");
    assert!(dom::not_exists(&client, Locator::Css(CONFIRM_PANEL)).await);

    eprintln!("== turning it on asks first, and cancel leaves it off ==");
    dom::click(&client, Locator::Css(TOGGLE)).await;
    assert!(dom::displayed(&client, Locator::Css(CONFIRM_PANEL)).await);
    assert_eq!(toggle_checked(&client).await, "false");
    dom::click(&client, Locator::Css("#cancel-allow-destructive")).await;
    assert!(dom::not_exists(&client, Locator::Css(CONFIRM_PANEL)).await);
    assert_eq!(toggle_checked(&client).await, "false");

    eprintln!("== confirming turns it on and saving keeps it ==");
    dom::click(&client, Locator::Css(TOGGLE)).await;
    dom::click(&client, Locator::Css("#confirm-allow-destructive-button")).await;
    assert!(dom::not_exists(&client, Locator::Css(CONFIRM_PANEL)).await);
    assert_eq!(toggle_checked(&client).await, "true");
    save(&client).await;
    assert_eq!(saved_setting(&home), serde_json::Value::Bool(true));

    eprintln!("== reopening shows it on; turning it off needs no confirmation ==");
    open_agent_settings(&client).await;
    assert_eq!(toggle_checked(&client).await, "true");
    dom::click(&client, Locator::Css(TOGGLE)).await;
    assert_eq!(toggle_checked(&client).await, "false");
    assert!(dom::not_exists(&client, Locator::Css(CONFIRM_PANEL)).await);
    save(&client).await;
    assert_eq!(saved_setting(&home), serde_json::Value::Bool(false));
}
