//! Ported from `test/specs/dialogs.e2e.ts`.
//!
//! Regression coverage for the "always-mounted dialog backdrop silently
//! swallows every click" bug: an invisible, full-viewport `.fixed.inset-0.z-50`
//! overlay was kept mounted at all times (even with no dialog open) and ended
//! up intercepting clicks meant for the "Open project"/"New project" buttons.
//! `DialogHost` now renders nothing at all while no dialog is open, so this
//! selector only ever exists in the DOM while a dialog is actually displayed.

// Only compiled/run with --features e2e-testing: without it, target/debug/kade
// was not built with the embedded WebDriver bridge, so these would just
// hang waiting to connect. This also keeps plain `cargo test` fast.
#![cfg(feature = "e2e-testing")]

mod support;

use fantoccini::Locator;
use support::{dom, fixtures, locator, process};

const PORT: u16 = 4501;

const DIALOG_BACKDROP: Locator = Locator::Css(".fixed.inset-0.z-50");
const DIALOG_TITLE: Locator = Locator::Css("span.font-display.font-bold");

#[tokio::test(flavor = "current_thread")]
async fn home_screen() {
    let home = fixtures::seeded_home();
    let (_app, client) = process::launch(PORT, home.path()).await;

    let title_xpath = locator::text_partial("h1", "kade");
    let open_project_xpath = locator::text_partial("button", "Open project");
    let new_project_xpath = locator::text_partial("button", "New project");
    let close_xpath = locator::text_exact("button", "×");

    eprintln!("== renders the title and both project buttons ==");
    assert!(
        dom::displayed(&client, Locator::XPath(&title_xpath)).await,
        "title not displayed"
    );
    assert!(
        dom::displayed(&client, Locator::XPath(&open_project_xpath)).await,
        "Open project button not displayed"
    );
    assert!(
        dom::displayed(&client, Locator::XPath(&new_project_xpath)).await,
        "New project button not displayed"
    );
    assert!(
        dom::not_exists(&client, DIALOG_BACKDROP).await,
        "backdrop should not exist yet"
    );

    eprintln!("== opens the Open Project dialog on click ==");
    dom::find(&client, Locator::XPath(&open_project_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::displayed(&client, DIALOG_BACKDROP).await,
        "backdrop should be displayed"
    );
    assert_eq!(dom::text_of(&client, DIALOG_TITLE).await, "Open Project");
    dom::find(&client, Locator::XPath(&close_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::not_exists(&client, DIALOG_BACKDROP).await,
        "backdrop should be gone after close"
    );

    eprintln!("== opens the New Connection dialog with the expected form fields ==");
    dom::find(&client, Locator::XPath(&new_project_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::displayed(&client, DIALOG_BACKDROP).await,
        "backdrop should be displayed"
    );
    assert_eq!(dom::text_of(&client, DIALOG_TITLE).await, "New connection");
    for id in [
        "#project-name",
        "#db-host",
        "#db-port",
        "#db-database",
        "#db-username",
        "#db-password",
    ] {
        assert!(
            dom::exists(&client, Locator::Css(id)).await,
            "{id} should exist"
        );
    }
    dom::find(&client, Locator::XPath(&close_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::not_exists(&client, DIALOG_BACKDROP).await,
        "backdrop should be gone after close"
    );

    eprintln!("== still responds to clicks after a dialog has been opened and closed ==");
    dom::find(&client, Locator::XPath(&open_project_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::displayed(&client, DIALOG_BACKDROP).await,
        "backdrop should be displayed"
    );
    dom::find(&client, Locator::XPath(&close_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::not_exists(&client, DIALOG_BACKDROP).await,
        "backdrop should be gone after close"
    );

    dom::find(&client, Locator::XPath(&new_project_xpath))
        .await
        .click()
        .await
        .unwrap();
    assert!(
        dom::displayed(&client, DIALOG_BACKDROP).await,
        "backdrop should be displayed again"
    );
    assert_eq!(dom::text_of(&client, DIALOG_TITLE).await, "New connection");
}
