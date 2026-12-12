//! The new-connection form's state, and testing and saving it.

use std::time::Instant;

use dioxus::prelude::*;

use super::connection::handle_create_project;
use super::status::ConnectionStatus;
use super::validation::{validate, ConnectionInputs};
use crate::components::dialog::{DialogKind, DialogState};
use crate::contexts::toast::ToastState;
use crate::contexts::Navigation;
use crate::db::connection::ConnectionInfo;
use crate::db::driver::{DatabaseDriverType, SqlDriver};
use crate::state::ProjectStateManager;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ConnectionForm {
    pub project_name: Signal<String>,
    pub host: Signal<String>,
    pub port: Signal<String>,
    pub database: Signal<String>,
    pub username: Signal<String>,
    pub password: Signal<String>,
    pub show_password: Signal<bool>,
    pub status: Signal<ConnectionStatus>,
    pub error: Signal<Option<String>>,
    /// How long the last successful test took to connect.
    pub latency_ms: Signal<Option<u128>>,
}

pub fn use_connection_form() -> ConnectionForm {
    ConnectionForm {
        project_name: use_signal(String::new),
        host: use_signal(String::new),
        port: use_signal(String::new),
        database: use_signal(String::new),
        username: use_signal(String::new),
        password: use_signal(String::new),
        show_password: use_signal(|| false),
        status: use_signal(|| ConnectionStatus::NotTested),
        error: use_signal(|| None),
        latency_ms: use_signal(|| None),
    }
}

impl ConnectionForm {
    /// Sets a connection field. Any edit means the connection has to be
    /// tested again.
    pub fn edit(mut self, mut field: Signal<String>, value: String) {
        field.set(value);
        self.status.set(ConnectionStatus::NotTested);
    }

    pub fn connecting(self) -> bool {
        (self.status)() == ConnectionStatus::Connecting
    }

    /// The connection the fields describe, or a toast saying what's wrong.
    fn validated(self, mut toast: ToastState) -> Option<ConnectionInfo> {
        let (host, port, database, username, password) = (
            self.host.peek(),
            self.port.peek(),
            self.database.peek(),
            self.username.peek(),
            self.password.peek(),
        );
        let result = validate(&ConnectionInputs {
            host: &host,
            port: &port,
            database: &database,
            username: &username,
            password: &password,
        });
        result.map_err(|message| toast.error(message)).ok()
    }

    /// Connects once to check the details, timing it.
    pub fn test(mut self, toast: ToastState) {
        let Some(connection_info) = self.validated(toast) else {
            return;
        };
        self.status.set(ConnectionStatus::Connecting);
        self.error.set(None);

        spawn(async move {
            let started = Instant::now();
            match SqlDriver::new(DatabaseDriverType::default(), connection_info).await {
                Ok(_) => {
                    self.latency_ms.set(Some(started.elapsed().as_millis()));
                    self.status.set(ConnectionStatus::Connected);
                }
                Err(error) => self.fail(&error),
            }
        });
    }

    /// Creates the project and opens it, once the connection has been
    /// tested.
    pub fn create(
        mut self,
        projects: Signal<ProjectStateManager>,
        mut dialog: DialogState,
        mut toast: ToastState,
    ) {
        let Some(connection_info) = self.validated(toast) else {
            return;
        };
        if *self.status.peek() != ConnectionStatus::Connected {
            self.error.set(Some(
                "Test the database connection successfully before creating the project."
                    .to_string(),
            ));
            return;
        }
        self.status.set(ConnectionStatus::Connecting);
        self.error.set(None);
        let name = self.project_name.peek().clone();
        let navigation = consume_context::<Navigation>();

        spawn(async move {
            match handle_create_project(
                projects,
                name,
                DatabaseDriverType::default(),
                connection_info,
            )
            .await
            {
                Ok(Some((project_id, save_failure))) => {
                    if let Some(failure) = save_failure {
                        toast.warning(failure.user_message());
                    }
                    dialog.0.set(DialogKind::None);
                    navigation.open_project.call(project_id);
                }
                Ok(None) => self.status.set(ConnectionStatus::Connected),
                Err(error) => self.fail(&error),
            }
        });
    }

    fn fail(mut self, error: &sqlx::Error) {
        self.status.set(ConnectionStatus::Failed);
        self.error
            .set(Some(format!("Could not connect to database: {error}")));
    }
}
