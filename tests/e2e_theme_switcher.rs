#![cfg(feature = "e2e-testing")]
#![allow(clippy::unwrap_used)]

mod support;

use fantoccini::actions::{InputSource, KeyAction, KeyActions};
use fantoccini::{Client, Locator};
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4509;
const KEY_CONTROL: char = '\u{E009}';
const KEY_COMMA: char = ',';

async fn open_settings(client: &Client) {
    let actions = KeyActions::new("keyboard".to_string())
        .then(KeyAction::Down { value: KEY_CONTROL })
        .then(KeyAction::Down { value: KEY_COMMA })
        .then(KeyAction::Up { value: KEY_COMMA })
        .then(KeyAction::Up { value: KEY_CONTROL });
    client.perform_actions(actions).await.unwrap();
}

async fn css_variable(client: &Client, name: &str) -> String {
    let script = format!(
        "return getComputedStyle(document.querySelector('#app-theme-root')).getPropertyValue('{name}').trim()"
    );
    client
        .execute(&script, vec![])
        .await
        .unwrap()
        .as_str()
        .unwrap()
        .to_string()
}

#[tokio::test(flavor = "current_thread")]
async fn selecting_light_theme_saves_and_applies_without_restart() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;
    assert_eq!(css_variable(&client, "--color-bg").await, "#15140F");

    open_settings(&client).await;
    let appearance_xpath = locator::text_exact("button", "Appearance");
    dom::find(&client, Locator::XPath(&appearance_xpath))
        .await
        .click()
        .await
        .unwrap();

    let light_theme_xpath = locator::aria("Light theme");
    dom::find(&client, Locator::XPath(&light_theme_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert_eq!(
        dom::find(&client, Locator::XPath(&light_theme_xpath))
            .await
            .attr("aria-pressed")
            .await
            .unwrap()
            .as_deref(),
        Some("true")
    );
    assert_eq!(css_variable(&client, "--color-bg").await, "#15140F");

    let save_xpath = locator::text_exact("button", "Save");
    dom::find(&client, Locator::XPath(&save_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert_eq!(css_variable(&client, "--color-bg").await, "#FAF7F0");

    let saved = std::fs::read_to_string(home.path().join(".kade/settings.json")).unwrap();
    let settings: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(settings["theme"], "Light");
}
