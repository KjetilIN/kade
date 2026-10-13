#![cfg(feature = "e2e-testing")]
#![allow(clippy::unwrap_used)]

mod support;

use fantoccini::actions::{InputSource, KeyAction, KeyActions};
use fantoccini::{Client, Locator};
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4510;
const KEY_CONTROL: char = '\u{E009}';
const KEY_SHIFT: char = '\u{E008}';
const KEY_ALT: char = '\u{E00A}';
const KEY_COMMA: char = ',';
const KEY_K: char = 'k';

async fn press_shortcut(client: &Client, key: char, shift: bool, alt: bool) {
    let mut actions =
        KeyActions::new("keyboard".to_string()).then(KeyAction::Down { value: KEY_CONTROL });
    if alt {
        actions = actions.then(KeyAction::Down { value: KEY_ALT });
    }
    if shift {
        actions = actions.then(KeyAction::Down { value: KEY_SHIFT });
    }
    actions = actions
        .then(KeyAction::Down { value: key })
        .then(KeyAction::Up { value: key });
    if shift {
        actions = actions.then(KeyAction::Up { value: KEY_SHIFT });
    }
    if alt {
        actions = actions.then(KeyAction::Up { value: KEY_ALT });
    }
    actions = actions.then(KeyAction::Up { value: KEY_CONTROL });
    client.perform_actions(actions).await.unwrap();
}

async fn open_keymap(client: &Client) {
    press_shortcut(client, KEY_COMMA, false, false).await;
    let keymap_xpath = locator::text_exact("button", "Keymap / Hotkeys");
    dom::find(client, Locator::XPath(&keymap_xpath))
        .await
        .click()
        .await
        .unwrap();
}

async fn record_ctrl_shift_k(client: &Client, command: &str) {
    let rebind_xpath = locator::aria(&format!("Rebind {command} shortcut"));
    dom::find(client, Locator::XPath(&rebind_xpath))
        .await
        .click()
        .await
        .unwrap();
    press_shortcut(client, KEY_K, true, true).await;
}

#[tokio::test(flavor = "current_thread")]
async fn keymap_rebinding_conflicts_and_reset_are_persisted() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;

    open_keymap(&client).await;
    record_ctrl_shift_k(&client, "New project").await;
    let save_xpath = locator::text_exact("button", "Save");
    dom::find(&client, Locator::XPath(&save_xpath))
        .await
        .click()
        .await
        .unwrap();
    let path = home.path().join(".kade/settings.json");
    let saved = std::fs::read_to_string(&path).unwrap();
    let settings: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(settings["hotkeys"]["new_project"], "CmdOrCtrl+Alt+Shift+K");

    open_keymap(&client).await;
    record_ctrl_shift_k(&client, "Open project").await;
    let conflict_xpath = locator::aria("Conflicting shortcuts");
    assert!(dom::displayed(&client, Locator::XPath(&conflict_xpath)).await);
    assert!(!dom::find(&client, Locator::XPath(&save_xpath))
        .await
        .is_enabled()
        .await
        .unwrap());

    let reset_xpath = locator::aria("Reset shortcuts to defaults");
    dom::find(&client, Locator::XPath(&reset_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(dom::not_exists(&client, Locator::XPath(&conflict_xpath)).await);
    dom::find(&client, Locator::XPath(&save_xpath))
        .await
        .click()
        .await
        .unwrap();

    let saved = std::fs::read_to_string(path).unwrap();
    let settings: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(settings["hotkeys"]["new_project"], "CmdOrCtrl+N");
    assert_eq!(settings["hotkeys"]["open_project"], "CmdOrCtrl+O");
}
