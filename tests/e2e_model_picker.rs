// Only compiled/run with --features e2e-testing: without it, target/debug/kade
// was not built with the embedded WebDriver bridge, so these would just
// hang waiting to connect. This also keeps plain `cargo test` fast.
#![cfg(feature = "e2e-testing")]
// Integration test helpers panic on failure by design.
#![allow(clippy::unwrap_used)]

mod support;

use std::time::Duration;

use fantoccini::actions::{InputSource, KeyAction, KeyActions};
use fantoccini::{Client, Locator};
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4511;

const KEY_CONTROL: char = '\u{E009}';

const AGENT_INPUT: Locator<'static> = Locator::Css("#agent-input");
const PICKER_INPUT: Locator<'static> = Locator::Css("#model-picker-input");
const PICKER: Locator<'static> = Locator::Css(r#"[role="dialog"][aria-label="Switch model"]"#);

/// Ctrl+M — the default `CmdOrCtrl+M` "Switch model" hotkey (Control alone
/// satisfies `meta() || ctrl()` on any OS for a synthesized DOM event).
async fn press_ctrl_m(client: &Client) {
    let seq = KeyActions::new("keyboard".to_string())
        .then(KeyAction::Down { value: KEY_CONTROL })
        .then(KeyAction::Down { value: 'm' })
        .then(KeyAction::Up { value: 'm' })
        .then(KeyAction::Up { value: KEY_CONTROL });
    client
        .perform_actions(seq)
        .await
        .expect("failed to perform Ctrl+M");
}

/// Reads the input's live `.value` property (the `value` *attribute* only
/// reflects the initial markup, not what's been typed since).
async fn value_of(client: &Client, selector: &str) -> String {
    let script = format!("return document.querySelector({selector:?})?.value ?? '';");
    client
        .execute(&script, vec![])
        .await
        .ok()
        .and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_default()
}

#[tokio::test(flavor = "current_thread")]
async fn model_picker() {
    let home = fixtures::seeded_home();
    // The agent input only shows once there's a key. This placeholder is
    // never sent anywhere: the test only types slash commands.
    let (_app, client) = process::launch_with_env(
        PORT,
        home.path(),
        &[("ANTHROPIC_API_KEY", "sk-ant-e2e-placeholder")],
    )
    .await;

    dom::click(
        &client,
        Locator::XPath(&locator::text_partial("button", "Open project")),
    )
    .await;
    dom::click(
        &client,
        Locator::XPath(&locator::text_exact("button", "E2E Unreachable Project")),
    )
    .await;

    eprintln!("== the hotkey does nothing in SQL mode ==");
    dom::focus(&client, "#sql-editor").await;
    press_ctrl_m(&client).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        !dom::exists_now(&client, PICKER).await,
        "the model picker must not open in SQL mode"
    );

    eprintln!("== typing /model in agent mode opens the picker ==");
    dom::click(&client, Locator::Css(r#"button[aria-label="Agent mode"]"#)).await;
    dom::set_value(&client, AGENT_INPUT, "/model").await;
    assert!(dom::exists(&client, PICKER).await, "picker should open");
    // OpenAI is supported but has no key here, so it's listed only as a
    // way to add one.
    let list = dom::wait_for_text(&client, PICKER, |t| {
        t.contains("Settings → Providers → OpenAI")
    })
    .await;
    assert!(
        list.contains("Settings → Providers → OpenAI"),
        "got: {list}"
    );
    assert!(
        !dom::exists_now(&client, Locator::Css("#model-option-openai-gpt-6-sol")).await,
        "a model without a key must not be offered"
    );

    eprintln!("== typing filters, and Enter selects ==");
    dom::find(&client, PICKER_INPUT)
        .await
        .send_keys(" opus")
        .await
        .unwrap();
    let list_text = dom::wait_for_text(&client, PICKER, |t| !t.contains("claude-haiku-4-5")).await;
    assert!(list_text.contains("claude-opus-4-5"), "got: {list_text}");
    dom::press_enter(&client).await;
    assert!(
        dom::not_exists(&client, PICKER).await,
        "picker should close"
    );
    let chip = dom::wait_for_text(&client, Locator::Css("form"), |t| {
        t.contains("claude-opus-4-5")
    })
    .await;
    assert!(chip.contains("claude-opus-4-5"), "got: {chip}");
    assert_eq!(value_of(&client, "#agent-input").await, "");

    eprintln!("== deleting past /model closes the picker and keeps the text ==");
    dom::set_value(&client, AGENT_INPUT, "/model").await;
    assert!(dom::exists(&client, PICKER).await, "picker should reopen");
    // The seeded "/model" has no trailing space here, so one Backspace
    // already breaks the command.
    // Backspace via a synthesized key action isn't supported by the embedded
    // driver, so do what it would: drop the last char and fire `input`.
    client
        .execute(
            "const el = document.querySelector('#model-picker-input'); \
             el.value = el.value.slice(0, -1); \
             el.dispatchEvent(new Event('input', { bubbles: true }));",
            vec![],
        )
        .await
        .unwrap();
    assert!(
        dom::not_exists(&client, PICKER).await,
        "picker should auto-close"
    );
    assert_eq!(value_of(&client, "#agent-input").await, "/mode");

    eprintln!("== the hotkey opens the picker with /model prefilled; Escape closes ==");
    dom::set_value(&client, AGENT_INPUT, "").await;
    dom::focus(&client, "#agent-input").await;
    press_ctrl_m(&client).await;
    assert!(
        dom::exists(&client, PICKER).await,
        "hotkey should open picker"
    );
    assert_eq!(value_of(&client, "#model-picker-input").await, "/model ");
    dom::press_escape(&client).await;
    assert!(
        dom::not_exists(&client, PICKER).await,
        "Escape should close"
    );
    assert_eq!(value_of(&client, "#agent-input").await, "");
}

const OPENCODE_PORT: u16 = 4515;
const OPENCODE_KEY_PORT: u16 = 4516;

/// Opens the first seeded project in Agent mode.
async fn open_agent_mode(client: &Client) {
    dom::click(
        client,
        Locator::XPath(&locator::text_partial("button", "Open project")),
    )
    .await;
    dom::click(
        client,
        Locator::XPath(&locator::text_exact("button", "E2E Unreachable Project")),
    )
    .await;
    dom::click(client, Locator::Css(r#"button[aria-label="Agent mode"]"#)).await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_provider_without_a_key_offers_no_models() {
    let home = fixtures::seeded_home();
    // Only the Anthropic key is set.
    let (_app, client) = process::launch_with_env(
        OPENCODE_PORT,
        home.path(),
        &[("ANTHROPIC_API_KEY", "sk-ant-e2e-placeholder")],
    )
    .await;
    open_agent_mode(&client).await;

    eprintln!("== OpenCode Go is listed, but only as a way to add its key ==");
    dom::set_value(&client, AGENT_INPUT, "/model").await;
    assert!(dom::exists(&client, PICKER).await, "picker should open");
    dom::find(&client, PICKER_INPUT)
        .await
        .send_keys(" kimi-k3")
        .await
        .unwrap();
    let list = dom::wait_for_text(&client, PICKER, |t| t.contains("No API key")).await;
    assert!(
        list.contains("Settings → Providers → OpenCode Go"),
        "got: {list}"
    );
    assert!(
        !dom::exists_now(&client, Locator::Css("#model-option-opencode-go-kimi-k3")).await,
        "a model without a key must not be offered"
    );

    eprintln!("== Enter on the exact id selects nothing ==");
    dom::press_enter(&client).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        dom::exists_now(&client, PICKER).await,
        "nothing was selectable, so the picker stays open"
    );
    dom::press_escape(&client).await;
    assert!(
        dom::not_exists(&client, PICKER).await,
        "Escape should close"
    );
    let chip = dom::wait_for_text(&client, Locator::Css("form"), |t| {
        t.contains("claude-sonnet-4-5")
    })
    .await;
    assert!(chip.contains("claude-sonnet-4-5"), "got: {chip}");
}

#[tokio::test(flavor = "current_thread")]
async fn arrow_keys_scroll_to_and_pick_an_opencode_go_model() {
    let home = fixtures::seeded_home();
    // A model Go's (seeded) live list no longer has.
    fixtures::write_settings(
        &home,
        &serde_json::json!({
            "selected_model": "kimi-k1-retired",
            "selected_provider": "opencode-go",
        }),
    );
    let (_app, client) = process::launch_with_env(
        OPENCODE_KEY_PORT,
        home.path(),
        &[
            ("ANTHROPIC_API_KEY", "sk-ant-e2e-placeholder"),
            ("OPENCODE_API_KEY", "sk-opencode-e2e-placeholder"),
        ],
    )
    .await;
    open_agent_mode(&client).await;

    dom::set_value(&client, AGENT_INPUT, "/model").await;
    assert!(dom::exists(&client, PICKER).await, "picker should open");
    dom::focus(&client, "#model-picker-input").await;

    eprintln!("== a selected model the provider dropped is shown, not replaced ==");
    let retired = dom::wait_for_text(&client, Locator::Css("#model-unavailable"), |t| {
        t.contains("kimi-k1-retired")
    })
    .await;
    assert!(
        retired.contains("No longer offered by OpenCode Go"),
        "got: {retired}"
    );
    assert_eq!(
        dom::attr(&client, Locator::Css("#model-unavailable"), "aria-disabled")
            .await
            .as_deref(),
        Some("true")
    );

    eprintln!("== a model only the live list has comes after the curated ones ==");
    let live_only = format!("#model-option-opencode-go-{}", fixtures::GO_LIVE_ONLY_MODEL);
    assert!(dom::exists(&client, Locator::Css(&live_only)).await);
    let order = client
        .execute(
            &format!(
                "const ids = [...document.querySelectorAll('[id^=\"model-option-opencode-go-\"]')].map(e => e.id); \
                 return ids.indexOf('model-option-opencode-go-qwen3.8-flash') < ids.indexOf({:?});",
                &live_only[1..]
            ),
            vec![],
        )
        .await
        .unwrap();
    assert_eq!(order, serde_json::Value::Bool(true));

    eprintln!("== the highlight stays in view as it moves down the list ==");
    // From claude-sonnet-4-5 (first), nine rows down is mimo-v2.6-pro —
    // well below the list's fold.
    for _ in 0..9 {
        dom::press_arrow_down(&client).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    let visible = client
        .execute(
            "const row = document.getElementById('model-option-opencode-go-mimo-v2.6-pro'); \
             const list = row.closest('.overflow-y-auto'); \
             const r = row.getBoundingClientRect(), l = list.getBoundingClientRect(); \
             return list.scrollTop > 0 && r.top >= l.top && r.bottom <= l.bottom;",
            vec![],
        )
        .await
        .unwrap();
    assert_eq!(visible, serde_json::Value::Bool(true));

    eprintln!("== Enter picks it, and the composer stays usable ==");
    dom::press_enter(&client).await;
    assert!(
        dom::not_exists(&client, PICKER).await,
        "picker should close"
    );
    let chip = dom::wait_for_text(&client, Locator::Css("form"), |t| {
        t.contains("mimo-v2.6-pro")
    })
    .await;
    assert!(chip.contains("mimo-v2.6-pro"), "got: {chip}");
    assert!(
        !dom::exists_now(&client, Locator::Css("#agent-missing-key")).await,
        "a model with a key must not lock the composer"
    );
}

const CLEAR_PORT: u16 = 4514;

#[tokio::test(flavor = "current_thread")]
async fn clear_command() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch_with_env(
        CLEAR_PORT,
        home.path(),
        &[("ANTHROPIC_API_KEY", "sk-ant-e2e-placeholder")],
    )
    .await;
    dom::click(
        &client,
        Locator::XPath(&locator::text_partial("button", "Open project")),
    )
    .await;
    dom::click(
        &client,
        Locator::XPath(&locator::text_exact("button", "E2E Unreachable Project")),
    )
    .await;
    dom::click(&client, Locator::Css(r#"button[aria-label="Agent mode"]"#)).await;

    eprintln!("== /clear is handled by kade, not sent to the agent ==");
    dom::set_value(&client, AGENT_INPUT, "/clear").await;
    assert!(
        !dom::exists_now(&client, PICKER).await,
        "/clear must not open the model picker"
    );
    dom::focus(&client, "#agent-input").await;
    dom::press_ctrl_enter(&client).await;
    let transcript = Locator::Css("#agent-transcript");
    let transcript_text = dom::wait_for_text(&client, transcript, |t| {
        t.contains("Ask a question about your database")
    })
    .await;
    assert!(
        transcript_text.contains("Ask a question about your database")
            && !transcript_text.contains("/clear"),
        "expected an empty conversation, got: {transcript_text}"
    );
}
