#![cfg(feature = "e2e-testing")]
#![allow(clippy::unwrap_used)]

mod support;

use fantoccini::Locator;
use support::{dom, fixtures, process};

const PORT: u16 = 4507;

#[tokio::test(flavor = "current_thread")]
async fn light_theme_uses_saved_theme_and_accent_tokens() {
    let home = fixtures::seeded_home();
    let settings_dir = home.path().join(".kade");
    std::fs::create_dir_all(&settings_dir).unwrap();
    std::fs::write(
        settings_dir.join("settings.json"),
        r#"{"font_size":14,"accent":"Amber","theme":"Light"}"#,
    )
    .unwrap();

    let (_app, client) = process::launch(PORT, home.path()).await;
    // `process::launch` only waits for the embedded WebDriver server to
    // accept connections, not for Dioxus's first render — without this, a
    // script querying `#app-theme-root` can run before it exists yet.
    dom::find(&client, Locator::Css("#app-theme-root")).await;
    let colors = client
        .execute(
            "const style = getComputedStyle(document.querySelector('#app-theme-root')); return { background: style.getPropertyValue('--color-bg').trim(), accent: style.getPropertyValue('--color-accent').trim() };",
            vec![],
        )
        .await
        .unwrap();

    assert_eq!(
        colors.get("background").and_then(serde_json::Value::as_str),
        Some("#FAF7F0")
    );
    assert_eq!(
        colors.get("accent").and_then(serde_json::Value::as_str),
        Some("#A85D00")
    );
}
