//! `expect-webdriverio`-style assertion/action helpers, with auto-waiting
//! since the app's DOM updates asynchronously after a click/setValue.

// Compiled fresh into every tests/e2e_*.rs binary — not every fn is used by
// every spec file.
#![allow(dead_code)]

use std::time::{Duration, Instant};

use fantoccini::actions::{InputSource, KeyAction, KeyActions};
use fantoccini::elements::Element;
use fantoccini::{Client, Locator};

const TIMEOUT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(100);

// Standard WebDriver Private-Use-Area key codepoints (W3C WebDriver spec /
// the same ones Selenium's Keys class uses).
const KEY_CONTROL: char = '\u{E009}';
const KEY_ENTER: char = '\u{E007}';
const KEY_TAB: char = '\u{E004}';
const KEY_ESCAPE: char = '\u{E00C}';
const KEY_ARROW_DOWN: char = '\u{E015}';

/// Holds Ctrl, presses Enter, releases both — the app's SQL editor submits
/// on `meta() || ctrl()` + Enter; Control alone satisfies that on any OS
/// since this is a synthesized DOM `KeyboardEvent`, not a real OS keypress.
pub async fn press_ctrl_enter(client: &Client) {
    let seq = KeyActions::new("keyboard".to_string())
        .then(KeyAction::Down { value: KEY_CONTROL })
        .then(KeyAction::Down { value: KEY_ENTER })
        .then(KeyAction::Up { value: KEY_ENTER })
        .then(KeyAction::Up { value: KEY_CONTROL });
    client
        .perform_actions(seq)
        .await
        .expect("failed to perform Ctrl+Enter");
}

/// Presses Tab alone (no modifier) — the SQL editor intercepts this to
/// insert a tab-width's worth of spaces instead of moving focus (or, with
/// the autocomplete dropdown open, accept the highlighted suggestion).
pub async fn press_tab(client: &Client) {
    let seq = KeyActions::new("keyboard".to_string())
        .then(KeyAction::Down { value: KEY_TAB })
        .then(KeyAction::Up { value: KEY_TAB });
    client
        .perform_actions(seq)
        .await
        .expect("failed to perform Tab");
}

/// Presses Enter alone (no modifier) — with the autocomplete dropdown open,
/// accepts the highlighted suggestion; otherwise inserts a newline.
pub async fn press_enter(client: &Client) {
    let seq = KeyActions::new("keyboard".to_string())
        .then(KeyAction::Down { value: KEY_ENTER })
        .then(KeyAction::Up { value: KEY_ENTER });
    client
        .perform_actions(seq)
        .await
        .expect("failed to perform Enter");
}

/// Presses the down arrow — moves a list's highlight down one row.
pub async fn press_arrow_down(client: &Client) {
    let seq = KeyActions::new("keyboard".to_string())
        .then(KeyAction::Down {
            value: KEY_ARROW_DOWN,
        })
        .then(KeyAction::Up {
            value: KEY_ARROW_DOWN,
        });
    client
        .perform_actions(seq)
        .await
        .expect("failed to perform ArrowDown");
}

/// Presses Escape — dismisses the autocomplete dropdown.
pub async fn press_escape(client: &Client) {
    let seq = KeyActions::new("keyboard".to_string())
        .then(KeyAction::Down { value: KEY_ESCAPE })
        .then(KeyAction::Up { value: KEY_ESCAPE });
    client
        .perform_actions(seq)
        .await
        .expect("failed to perform Escape");
}

async fn find_once(client: &Client, locator: Locator<'_>) -> Option<Element> {
    match client.find(locator).await {
        Ok(el) => Some(el),
        Err(e) if e.is_no_such_element() => None,
        Err(e) => panic!("find failed: {e}"),
    }
}

/// `await $(locator).isExisting()` — single check, no polling.
pub async fn exists_now(client: &Client, locator: Locator<'_>) -> bool {
    find_once(client, locator).await.is_some()
}

/// `await expect($(locator)).toExist()` — polls up to 10s.
pub async fn exists(client: &Client, locator: Locator<'_>) -> bool {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if find_once(client, locator).await.is_some() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(POLL).await;
    }
}

/// `WebdriverIO`'s `not.toExist()` — polls up to 10s for absence.
pub async fn not_exists(client: &Client, locator: Locator<'_>) -> bool {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if find_once(client, locator).await.is_none() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(POLL).await;
    }
}

/// `await expect($(locator)).toBeDisplayed()` — polls up to 10s.
pub async fn displayed(client: &Client, locator: Locator<'_>) -> bool {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Some(el) = find_once(client, locator).await {
            if el.is_displayed().await.unwrap_or(false) {
                return true;
            }
        }
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(POLL).await;
    }
}

/// Waits up to 10s, panics if never found — most callers assume it's there.
pub async fn find(client: &Client, locator: Locator<'_>) -> Element {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Some(el) = find_once(client, locator).await {
            return el;
        }
        assert!(
            Instant::now() < deadline,
            "element not found before timeout for locator: {locator:?}"
        );
        tokio::time::sleep(POLL).await;
    }
}

/// `WebdriverIO`'s `$$` — single shot, no retry.
pub async fn find_all(client: &Client, locator: Locator<'_>) -> Vec<Element> {
    client.find_all(locator).await.expect("find_all failed")
}

/// Focuses the element matching `selector` (a `document.querySelector`
/// argument, not a `Locator`) so a subsequent raw keyboard action has
/// something to bubble up from. Retries up to 10s, since with more than one
/// window open a script can land in one without a matching element.
pub async fn focus(client: &Client, selector: &str) {
    let script = format!(
        "var el = document.querySelector({selector:?}); if (el) {{ el.focus(); return true; }} return false;"
    );
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let focused: bool = client
            .execute(&script, vec![])
            .await
            .ok()
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if focused {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "could not focus {selector} in any window before timeout"
        );
        tokio::time::sleep(POLL).await;
    }
}

/// `await $(locator).click()` — finds and clicks, retrying the whole pair
/// (not just the find) up to 10s if the element goes stale in between.
pub async fn click(client: &Client, locator: Locator<'_>) {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Some(el) = find_once(client, locator).await {
            match el.click().await {
                Ok(()) => return,
                Err(e) if e.is_stale_element_reference() && Instant::now() < deadline => {}
                Err(e) => panic!("click failed: {e}"),
            }
        }
        assert!(
            Instant::now() < deadline,
            "element not found before timeout for locator: {locator:?}"
        );
        tokio::time::sleep(POLL).await;
    }
}

/// `await $(locator).getAttribute(name)` — finds and reads, retrying the
/// whole find-then-read pair (same staleness rationale as `click`).
pub async fn attr(client: &Client, locator: Locator<'_>, name: &str) -> Option<String> {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Some(el) = find_once(client, locator).await {
            match el.attr(name).await {
                Ok(value) => return value,
                Err(e) if e.is_stale_element_reference() && Instant::now() < deadline => {}
                Err(e) => panic!("attr failed: {e}"),
            }
        }
        assert!(
            Instant::now() < deadline,
            "element not found before timeout for locator: {locator:?}"
        );
        tokio::time::sleep(POLL).await;
    }
}

/// `await $(locator).setValue(text)` — clears then types, matching
/// `WebdriverIO`'s `setValue` (fantoccini's own `send_keys` only appends).
/// Retries the whole find-clear-type sequence if the element goes stale
/// (same rationale as `click`).
pub async fn set_value(client: &Client, locator: Locator<'_>, text: &str) {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let el = find(client, locator).await;
        let result = match el.clear().await {
            Ok(()) => el.send_keys(text).await,
            Err(e) => Err(e),
        };
        match result {
            Ok(()) => return,
            Err(e) if e.is_stale_element_reference() && Instant::now() < deadline => {}
            Err(e) => panic!("set_value failed: {e}"),
        }
        tokio::time::sleep(POLL).await;
    }
}

/// Waits for the element, then reads its text — the `toHaveText` base case.
/// Retries if the element goes stale in between.
pub async fn text_of(client: &Client, locator: Locator<'_>) -> String {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        match find(client, locator).await.text().await {
            Ok(text) => return text,
            Err(e) if e.is_stale_element_reference() && Instant::now() < deadline => {}
            Err(e) => panic!("failed to read element text: {e}"),
        }
        tokio::time::sleep(POLL).await;
    }
}

/// Polls up to 10s for `pred` to hold on the element's text — `WebdriverIO`'s
/// `toHaveText(expect.stringContaining(...))`/regex matchers.
pub async fn wait_for_text(
    client: &Client,
    locator: Locator<'_>,
    mut pred: impl FnMut(&str) -> bool,
) -> String {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Some(el) = find_once(client, locator).await {
            if let Ok(text) = el.text().await {
                if pred(&text) {
                    return text;
                }
                if Instant::now() >= deadline {
                    return text;
                }
            }
        }
        assert!(
            Instant::now() < deadline,
            "element never appeared for locator: {locator:?}"
        );
        tokio::time::sleep(POLL).await;
    }
}
