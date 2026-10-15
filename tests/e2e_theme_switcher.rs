#![cfg(feature = "e2e-testing")]
#![allow(clippy::unwrap_used)]

mod support;

use fantoccini::actions::{InputSource, KeyAction, KeyActions};
use fantoccini::{Client, Locator};
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4509;
const KEY_CONTROL: char = '\u{E009}';
const KEY_COMMA: char = ',';

// The embedded driver's IPC channel pops each queued script to whichever
// window's guest-js polls it first (an exclusive pop, not a broadcast —
// see `wdio-dioxus-bridge`'s `embedded::poll_next`), with no per-window
// targeting once more than one window is open (its own doc: "the IPC
// channel is not per-window ... requires a bridge-level change outside
// this driver"). `find`/`click` ride this out via their own retry loop —
// a script that lands in the wrong window just reports "not found" and
// tries again — but a raw keyboard action has no result to retry on, so
// it's sent several times instead: harmless if it lands in a window with
// nothing listening, and only needs to land correctly once.
async fn open_settings(client: &Client) {
    // A global shortcut only reaches `#app-theme-root`'s `onkeydown` by
    // bubbling up from whatever's focused — nothing, right after launch —
    // so give it focus first. A WebDriver-native click doesn't move focus
    // here (it's a synthesized event, not a real platform click), so focus
    // it directly instead — waiting for it to exist first, since
    // `process::launch` only waits for the embedded WebDriver server, not
    // Dioxus's first render.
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

// Returns `null` (not a thrown error) when run in a window without
// `#app-theme-root` — with more than one window open, this script can land
// in either one (see `open_settings`'s comment), and a thrown error would
// otherwise fail the whole command instead of just leaving this one query
// unanswered.
async fn css_variable(client: &Client, name: &str) -> String {
    let script = format!(
        "var el = document.querySelector('#app-theme-root'); return el ? getComputedStyle(el).getPropertyValue('{name}').trim() : null;"
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        if let Ok(value) = client.execute(&script, vec![]).await {
            if let Some(text) = value.as_str() {
                return text.to_string();
            }
        }
        assert!(
            std::time::Instant::now() < deadline,
            "could not read {name} from #app-theme-root in any window before timeout"
        );
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn selecting_light_theme_saves_and_applies_without_restart() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;
    // `process::launch` only waits for the embedded WebDriver server to
    // accept connections, not for Dioxus's first render — without this, a
    // script querying `#app-theme-root` can run before it exists yet.
    dom::find(&client, Locator::Css("#app-theme-root")).await;
    assert_eq!(css_variable(&client, "--color-bg").await, "#15140F");

    open_settings(&client).await;
    let appearance_xpath = locator::text_exact("button", "Appearance");
    dom::click(&client, Locator::XPath(&appearance_xpath)).await;

    let light_theme_xpath = locator::aria("Light theme");
    dom::click(&client, Locator::XPath(&light_theme_xpath)).await;
    assert_eq!(
        dom::attr(&client, Locator::XPath(&light_theme_xpath), "aria-pressed")
            .await
            .as_deref(),
        Some("true")
    );
    assert_eq!(css_variable(&client, "--color-bg").await, "#15140F");

    let save_xpath = locator::text_exact("button", "Save");
    dom::click(&client, Locator::XPath(&save_xpath)).await;
    assert_eq!(css_variable(&client, "--color-bg").await, "#FAF7F0");

    let saved = std::fs::read_to_string(home.path().join(".kade/settings.json")).unwrap();
    let settings: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(settings["theme"], "Light");
}
