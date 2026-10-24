use dioxus::prelude::*;

use crate::db::connection::ConnectionInfo;
use crate::db::driver::{DatabaseDriverType, SqlDriver};
use crate::state::{ProjectState, ProjectStateManager, SaveFailure};

// Captures a Dioxus `Signal` across an `.await`; Dioxus runs futures on a
// single-threaded local executor, so `Send` is never actually required here.
#[allow(clippy::future_not_send)]
pub(super) async fn handle_create_project(
    mut projects: Signal<ProjectStateManager>,
    name: String,
    driver_type: DatabaseDriverType,
    connection_info: ConnectionInfo,
) -> Result<Option<(String, Option<SaveFailure>)>, sqlx::Error> {
    let name = name.trim().to_string();

    if name.is_empty() {
        return Ok(None);
    }

    let driver = SqlDriver::new(driver_type, connection_info).await?;

    let project_id = new_project_id();
    let project = ProjectState::new(project_id.clone(), name, String::new(), driver);

    // `manager.save()` moves the project's password into the OS credential
    // store (see `ConnectionInfo::ensure_credential_stored`) before writing
    // project.json, so it's persisted as a credential_id, not plaintext.
    let save_failure = projects.with_mut(|manager| {
        manager.add_project(project);
        manager.save()
    });

    Ok(Some((project_id, save_failure)))
}

fn new_project_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();

    format!("project-{timestamp}")
}
