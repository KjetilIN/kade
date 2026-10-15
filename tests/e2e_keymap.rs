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
async fn press_shortcut(client: &Client, key: char, shift: bool, alt: bool) {
    for _ in 0..8 {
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
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

async fn open_keymap(client: &Client) {
    // A global shortcut only reaches `#app-theme-root`'s `onkeydown` by
    // bubbling up from whatever's focused — nothing, right after launch (or
    // after the Settings window was last closed) — so give it focus first.
    // A WebDriver-native click doesn't move focus here (it's a synthesized
    // event, not a real platform click), so focus it directly instead —
    // waiting for it to exist first, since `process::launch` only waits for
    // the embedded WebDriver server, not Dioxus's first render.
    dom::find(client, Locator::Css("#app-theme-root")).await;
    dom::focus(client, "#app-theme-root").await;
    press_shortcut(client, KEY_COMMA, false, false).await;
    let keymap_xpath = locator::text_exact("button", "Keymap / Hotkeys");
    dom::click(client, Locator::XPath(&keymap_xpath)).await;
}

async fn record_ctrl_shift_k(client: &Client, command: &str) {
    let rebind_selector = format!("[aria-label=\"Rebind {command} shortcut\"]");
    let rebind_xpath = locator::aria(&format!("Rebind {command} shortcut"));
    dom::click(client, Locator::XPath(&rebind_xpath)).await;
    // The click enters "recording" mode (which button sets `onclick`
    // handles), but a WebDriver-native click doesn't move focus (it's a
    // synthesized event, not a real platform click) — without this, the
    // keydown below never reaches the capture handler, which only sees
    // events that bubble up from a focused descendant.
    dom::focus(client, &rebind_selector).await;
    press_shortcut(client, KEY_K, true, true).await;
}

#[tokio::test(flavor = "current_thread")]
async fn keymap_rebinding_conflicts_and_reset_are_persisted() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;

    open_keymap(&client).await;
    record_ctrl_shift_k(&client, "New project").await;
    let save_xpath = locator::text_exact("button", "Save");
    dom::click(&client, Locator::XPath(&save_xpath)).await;
    let path = home.path().join(".kade/settings.json");
    let saved = std::fs::read_to_string(&path).unwrap();
    let settings: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(settings["hotkeys"]["new_project"], "CmdOrCtrl+Alt+Shift+K");

    open_keymap(&client).await;

    eprintln!("== clicking elsewhere on the page cancels an in-progress recording ==");
    let open_project_rebind_xpath = locator::aria("Rebind Open project shortcut");
    dom::click(&client, Locator::XPath(&open_project_rebind_xpath)).await;
    assert_eq!(
        dom::attr(
            &client,
            Locator::XPath(&open_project_rebind_xpath),
            "aria-pressed"
        )
        .await
        .as_deref(),
        Some("true"),
        "should enter recording mode"
    );
    let other_row_xpath = locator::text_exact("span", "Refresh schema");
    dom::click(&client, Locator::XPath(&other_row_xpath)).await;
    assert_eq!(
        dom::attr(
            &client,
            Locator::XPath(&open_project_rebind_xpath),
            "aria-pressed"
        )
        .await
        .as_deref(),
        Some("false"),
        "clicking away should cancel the in-progress recording"
    );

    record_ctrl_shift_k(&client, "Open project").await;
    let conflict_xpath = locator::aria("Conflicting shortcuts");
    assert!(dom::displayed(&client, Locator::XPath(&conflict_xpath)).await);
    // `is_enabled` isn't retried by `dom::find` itself, so a stale element
    // (same first-paint-settling cause as elsewhere in this Settings
    // window) needs its own retry here.
    let mut save_disabled = None;
    for _ in 0..20 {
        if let Ok(enabled) = dom::find(&client, Locator::XPath(&save_xpath))
            .await
            .is_enabled()
            .await
        {
            save_disabled = Some(!enabled);
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(save_disabled.expect("Save button never settled"));

    let reset_xpath = locator::aria("Reset shortcuts to defaults");
    dom::click(&client, Locator::XPath(&reset_xpath)).await;
    assert!(dom::not_exists(&client, Locator::XPath(&conflict_xpath)).await);
    dom::click(&client, Locator::XPath(&save_xpath)).await;

    let saved = std::fs::read_to_string(path).unwrap();
    let settings: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(settings["hotkeys"]["new_project"], "CmdOrCtrl+N");
    assert_eq!(settings["hotkeys"]["open_project"], "CmdOrCtrl+O");
}
