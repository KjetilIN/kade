//! Thin convenience wrappers over `fantoccini`, mirroring the
//! `expect-webdriverio` ergonomics (`toBeDisplayed`, `not.toExist`,
//! `toHaveText`) the original TypeScript specs relied on — including their
//! auto-waiting, since the app's DOM updates asynchronously (through the
//! bridge's IPC eval loop) relative to a preceding click/setValue.
//!
//! This module is compiled fresh into every `tests/e2e_*.rs` binary (each
//! does `mod support;`), so not every function is used by every spec file.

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

async fn find_once(client: &Client, locator: Locator<'_>) -> Option<Element> {
    match client.find(locator).await {
        Ok(el) => Some(el),
        Err(e) if e.is_no_such_element() => None,
        Err(e) => panic!("find failed: {e}"),
    }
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

/// `await expect($(locator)).not.toExist()` — polls up to 10s for the
/// element to disappear (mirrors `not.toExist`'s own auto-waiting).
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

/// `await $(locator)` — waits up to 10s for the element, then panics with a
/// clear message if it never appears (most call sites assume it's there,
/// same as the original specs' reliance on auto-waiting).
pub async fn find(client: &Client, locator: Locator<'_>) -> Element {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Some(el) = find_once(client, locator).await {
            return el;
        }
        if Instant::now() >= deadline {
            panic!("element not found before timeout for locator: {locator:?}");
        }
        tokio::time::sleep(POLL).await;
    }
}

/// `await $$(locator)` — single shot (WebdriverIO's `$$` doesn't auto-wait
/// either; callers that need a non-empty result wait on something else
/// first, as the original specs do).
pub async fn find_all(client: &Client, locator: Locator<'_>) -> Vec<Element> {
    client.find_all(locator).await.expect("find_all failed")
}

/// `await $(locator).setValue(text)` — clears then types, matching
/// WebdriverIO's `setValue` (fantoccini's own `send_keys` only appends).
pub async fn set_value(client: &Client, locator: Locator<'_>, text: &str) {
    let el = find(client, locator).await;
    el.clear().await.expect("failed to clear element");
    el.send_keys(text).await.expect("failed to send keys");
}

/// `await expect($(locator)).toHaveText(...)` base: waits for the element,
/// then reads its text.
pub async fn text_of(client: &Client, locator: Locator<'_>) -> String {
    find(client, locator)
        .await
        .text()
        .await
        .expect("failed to read element text")
}

/// Polls `text_of` up to 10s for the predicate to hold — mirrors
/// `toHaveText(expect.stringContaining(...))`/regex matchers, which retry
/// until the text settles (e.g. after a query result comes back).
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
        if Instant::now() >= deadline {
            panic!("element never appeared for locator: {locator:?}");
        }
        tokio::time::sleep(POLL).await;
    }
}
