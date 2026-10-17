#![cfg(feature = "e2e-testing")]
#![allow(clippy::unwrap_used)]

mod support;

use fantoccini::actions::{InputSource, KeyAction, KeyActions};
use fantoccini::{Client, Locator};
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4512;
const KEY_CONTROL: char = '\u{E009}';
const KEY_COMMA: char = ',';

// Same approach as e2e_theme_switcher.rs: raw key actions can't target a
// window, so the shortcut is sent several times and only needs to land once.
async fn open_settings(client: &Client) {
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
}

// Never saves a real key: the e2e binary isn't built with the test-only fake
// keychain, so a save would write to the OS keychain (under the isolated
// `kade-e2e` service, but still real).
#[tokio::test(flavor = "current_thread")]
async fn anthropic_page_shows_key_status_and_rejects_an_empty_key() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;

    open_settings(&client).await;
    let anthropic_xpath = locator::text_exact("button", "Anthropic");
    dom::click(&client, Locator::XPath(&anthropic_xpath)).await;

    let status = Locator::Css("#anthropic-key-status");
    let status_text = dom::wait_for_text(&client, status, |t| t.starts_with("No API key")).await;
    assert!(
        status_text.starts_with("No API key"),
        "expected the missing-key status, got: {status_text}"
    );

    let remove_xpath = locator::text_exact("button", "Remove key");
    assert!(
        dom::attr(&client, Locator::XPath(&remove_xpath), "disabled")
            .await
            .is_some(),
        "Remove key should be disabled when no key is saved"
    );

    let save_xpath = locator::text_exact("button", "Save key");
    dom::click(&client, Locator::XPath(&save_xpath)).await;
    let alert = Locator::Css(r#"[role="alert"]"#);
    let alert_text =
        dom::wait_for_text(&client, alert, |t| t.contains("Paste an API key first.")).await;
    assert!(alert_text.contains("Paste an API key first."), "got: {alert_text}");
}
