use dioxus::prelude::*;

use crate::components::dialog::host::use_dialog;
use crate::components::dialog::host::DialogKind;
use crate::components::dialog::Dialog;
use crate::components::status_dot::{STATUS_DOT_COLOR_CONNECTED, STATUS_DOT_COLOR_INACTIVE};
use crate::components::use_toast;
use crate::db::driver::{ConnectionInfo, DatabaseDriverType, SqlDriver};
use crate::state::{Persistent, ProjectState, ProjectStateManager};
use crate::Route;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ConnectionStatus {
    NotTested,
    Connecting,
    Connected,
    Failed,
}

impl ConnectionStatus {
    fn dot_style(self) -> String {
        let color = match self {
            Self::NotTested => STATUS_DOT_COLOR_INACTIVE,
            Self::Connecting => "#eab308",
            Self::Connected => STATUS_DOT_COLOR_CONNECTED,
            Self::Failed => "#ef4444",
        };
        format!(
            "display: inline-block; width: 0.625rem; height: 0.625rem; border-radius: 9999px; background-color: {color};"
        )
    }

    fn label(self) -> &'static str {
        match self {
            Self::NotTested => "Not tested",
            Self::Connecting => "Connecting...",
            Self::Connected => "Connected",
            Self::Failed => "Connection failed",
        }
    }
}

fn connection_info_from_inputs(
    host: String,
    port: String,
    username: String,
    password: String,
) -> ConnectionInfo {
    ConnectionInfo {
        host: host.trim().to_string(),
        port: port.trim().parse().unwrap_or(5432),
        username: username.trim().to_string(),
        password,
    }
}

fn missing_connection_fields(host: &str, username: &str, password: &str) -> Option<String> {
    let mut missing = Vec::new();
    if host.trim().is_empty() {
        missing.push("Host");
    }
    if username.trim().is_empty() {
        missing.push("Username");
    }
    if password.is_empty() {
        missing.push("Password");
    }

    match missing.as_slice() {
        [] => None,
        [field] => Some(format!("Missing required field: {field}")),
        fields => Some(format!("Missing required fields: {}", fields.join(", "))),
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_create_project(
    mut projects: Signal<ProjectStateManager>,
    name: String,
    description: String,
    driver_type: DatabaseDriverType,
    host: String,
    port: String,
    username: String,
    password: String,
) -> Result<Option<String>, sqlx::Error> {
    let name = name.trim().to_string();

    if name.is_empty() {
        return Ok(None);
    }

    let connection_info = connection_info_from_inputs(host, port, username, password);
    let driver = SqlDriver::new(driver_type, connection_info).await?;

    let project_id = new_project_id();
    let project = ProjectState::new(
        project_id.clone(),
        name,
        description.trim().to_string(),
        driver,
    );

    projects.with_mut(|manager| {
        manager.add_project(project);
        manager.save();
    });

    Ok(Some(project_id))
}

fn new_project_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();

    format!("project-{timestamp}")
}

fn handle_project_name_input(mut project_name: Signal<String>, event: FormEvent) {
    project_name.set(event.value());
}

fn handle_description_input(mut description: Signal<String>, event: FormEvent) {
    description.set(event.value());
}

fn handle_driver_type_input(
    mut driver_type: Signal<DatabaseDriverType>,
    mut connection_status: Signal<ConnectionStatus>,
    event: FormEvent,
) {
    driver_type.set(
        event
            .get("db_driver")
            .into_iter()
            .filter_map(|value| match value {
                FormValue::Text(text) => text.parse::<DatabaseDriverType>().ok(),
                FormValue::File(_) => None,
            })
            .next()
            .unwrap_or_default(),
    );
    connection_status.set(ConnectionStatus::NotTested);
}

fn handle_host_input(
    mut host: Signal<String>,
    mut connection_status: Signal<ConnectionStatus>,
    event: FormEvent,
) {
    host.set(event.value());
    connection_status.set(ConnectionStatus::NotTested);
}

fn handle_port_input(
    mut port: Signal<String>,
    mut connection_status: Signal<ConnectionStatus>,
    event: FormEvent,
) {
    port.set(event.value());
    connection_status.set(ConnectionStatus::NotTested);
}

fn handle_username_input(
    mut username: Signal<String>,
    mut connection_status: Signal<ConnectionStatus>,
    event: FormEvent,
) {
    username.set(event.value());
    connection_status.set(ConnectionStatus::NotTested);
}

fn handle_password_input(
    mut password: Signal<String>,
    mut connection_status: Signal<ConnectionStatus>,
    event: FormEvent,
) {
    password.set(event.value());
    connection_status.set(ConnectionStatus::NotTested);
}

#[component]
pub fn CreateNewProjectDialog() -> Element {
    // Get the dialog state
    let mut dialog = use_dialog();
    let toast = use_toast();
    let projects = use_context::<Signal<ProjectStateManager>>();
    let navigator = use_navigator();

    // class intputs
    let input_class = "w-full rounded-md border border-foreground/20 bg-background px-3.5 py-2.5 text-sm text-foreground outline-none transition placeholder:text-foreground/50 focus:border-foreground/60 focus:ring-2 focus:ring-foreground/10";
    let label_class = "text-sm font-medium";

    // State management
    let project_name = use_signal(|| "".to_string());
    let description = use_signal(|| "".to_string());
    let driver_type = use_signal(DatabaseDriverType::default);
    let host = use_signal(|| "".to_string());
    let port = use_signal(|| "".to_string());
    let username = use_signal(|| "".to_string());
    let password = use_signal(|| "".to_string());
    let connection_status = use_signal(|| ConnectionStatus::NotTested);
    let connection_error = use_signal(|| None::<String>);

    rsx! {
        Dialog {
            title: "Create New Project".to_string(),
            on_close: move |_| dialog.0.set(DialogKind::None),

            form {
                class: "flex flex-col gap-5",
                onsubmit: move |event| {
                    event.prevent_default();

                    let mut connection_error = connection_error;
                    let mut connection_status = connection_status;
                    let mut toast = toast;

                    if let Some(message) =
                        missing_connection_fields(&host(), &username(), &password())
                    {
                        toast.error(message);
                        return;
                    }

                    if connection_status() != ConnectionStatus::Connected {
                        connection_error.set(Some(
                            "Test the database connection successfully before creating the project."
                                .to_string(),
                        ));
                        return;
                    }

                    connection_status.set(ConnectionStatus::Connecting);
                    connection_error.set(None);

                    let name = project_name();
                    let description = description();
                    let driver_type = driver_type();
                    let host = host();
                    let port = port();
                    let username = username();
                    let password = password();

                    spawn(async move {
                        match handle_create_project(
                            projects,
                            name,
                            description,
                            driver_type,
                            host,
                            port,
                            username,
                            password,
                        )
                        .await
                        {
                            Ok(Some(project_id)) => {
                                dialog.0.set(DialogKind::None);
                                navigator.push(Route::ProjectPage { id: project_id });
                            }
                            Ok(None) => connection_status.set(ConnectionStatus::Connected),
                            Err(error) => {
                                connection_status.set(ConnectionStatus::Failed);
                                connection_error
                                    .set(Some(format!("Could not connect to database: {error}")));
                            }
                        }
                    });
                },
                div {
                    class: "flex flex-col gap-2",
                    label {
                        r#for: "project-name",
                        class: label_class,
                        "Name"
                    }
                    input {
                        id: "project-name",
                        class: input_class,
                        oninput: move |event| handle_project_name_input(project_name, event),
                        name: "name",
                        placeholder: "Enter a project name"
                    }
                }
                div {
                    class: "flex flex-col gap-2",
                    label {
                        r#for: "project-description",
                        class: label_class,
                        "Description"
                    }
                    input {
                        id: "project-description",
                        class: input_class,
                        name: "description",
                        placeholder: "Briefly describe the project",
                        oninput: move |event| handle_description_input(description, event)
                    }
                }

                div { class: "h-px w-full bg-foreground/10" }

                div {
                    class: "flex flex-col gap-4",
                    div {
                        class: "flex flex-col gap-2",
                        label {
                            r#for: "db-driver",
                            class: label_class,
                            "Database driver"
                        }
                        select {
                            id: "db-driver",
                            class: input_class,
                            style: "height: 42px;",
                            name: "db-driver",
                            value: driver_type().as_str(),
                            disabled: connection_status() == ConnectionStatus::Connecting,
                            oninput: move |event| {
                                handle_driver_type_input(driver_type, connection_status, event)
                            },
                            for driver in DatabaseDriverType::ALL {
                                option {
                                    value: driver.as_str(),
                                    "{driver.as_str()}",
                                }
                            }
                        }
                    }
                    div {
                        class: "grid grid-cols-2 gap-4",
                        div {
                            class: "flex flex-col gap-2",
                            label {
                                r#for: "db-host",
                                class: label_class,
                                "Host"
                            }
                            input {
                                id: "db-host",
                                class: input_class,
                                name: "host",
                                placeholder: "localhost",
                                disabled: connection_status() == ConnectionStatus::Connecting,
                                oninput: move |event| {
                                    handle_host_input(host, connection_status, event)
                                }
                            }
                        }
                        div {
                            class: "flex flex-col gap-2",
                            label {
                                r#for: "db-port",
                                class: label_class,
                                "Port"
                            }
                            input {
                                id: "db-port",
                                class: input_class,
                                name: "port",
                                r#type: "number",
                                placeholder: "5432",
                                disabled: connection_status() == ConnectionStatus::Connecting,
                                oninput: move |event| {
                                    handle_port_input(port, connection_status, event)
                                }
                            }
                        }
                    }
                    div {
                        class: "flex flex-col gap-2",
                        label {
                            r#for: "db-username",
                            class: label_class,
                            "Username"
                        }
                        input {
                            id: "db-username",
                            class: input_class,
                            name: "username",
                            autocomplete: "username",
                            placeholder: "Database username",
                            disabled: connection_status() == ConnectionStatus::Connecting,
                            oninput: move |event| {
                                handle_username_input(username, connection_status, event)
                            }
                        }
                    }
                    div {
                        class: "flex flex-col gap-2",
                        label {
                            r#for: "db-password",
                            class: label_class,
                            "Password"
                        }
                        input {
                            id: "db-password",
                            class: input_class,
                            name: "password",
                            r#type: "password",
                            autocomplete: "current-password",
                            placeholder: "Database password",
                            disabled: connection_status() == ConnectionStatus::Connecting,
                            oninput: move |event| {
                                handle_password_input(password, connection_status, event)
                            }
                        }
                    }
                }

                div {
                    class: "flex items-center gap-2",
                    button {
                        r#type: "button",
                        class: "rounded-md border border-foreground/20 px-3 py-2 text-sm text-foreground transition",
                        disabled: connection_status() == ConnectionStatus::Connecting,
                        onclick: move |_| {
                            let mut toast = toast;
                            if let Some(message) =
                                missing_connection_fields(&host(), &username(), &password())
                            {
                                toast.error(message);
                                return;
                            }

                            let driver_type = driver_type();
                            let connection_info = connection_info_from_inputs(
                                host(),
                                port(),
                                username(),
                                password(),
                            );
                            let mut connection_status = connection_status;
                            let mut connection_error = connection_error;

                            connection_status.set(ConnectionStatus::Connecting);
                            connection_error.set(None);

                            spawn(async move {
                                match SqlDriver::new(driver_type, connection_info).await {
                                    Ok(_) => connection_status.set(ConnectionStatus::Connected),
                                    Err(error) => {
                                        connection_status.set(ConnectionStatus::Failed);
                                        connection_error.set(Some(format!(
                                            "Could not connect to database: {error}"
                                        )));
                                    }
                                }
                            });
                        },
                        if connection_status() == ConnectionStatus::Connecting {
                            "Testing..."
                        } else {
                            "Test connection"
                        }
                    }
                    span {
                        style: connection_status().dot_style(),
                        aria_label: connection_status().label(),
                    }
                    span {
                        class: "text-sm text-foreground/80",
                        "{connection_status().label()}"
                    }
                }

                if let Some(error) = connection_error() {
                    p {
                        class: "text-sm text-error",
                        "{error}"
                    }
                }

                button {
                    r#type: "submit",
                    class: "mt-1 rounded-md bg-foreground px-4 py-2.5 text-sm font-medium text-background transition hover:opacity-90 focus:outline-none focus:ring-2 focus:ring-foreground/30",
                    disabled: connection_status() != ConnectionStatus::Connected,
                    "Create project"
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_host_username_and_port() {
        let info = connection_info_from_inputs(
            "  localhost  ".to_string(),
            " 5433 ".to_string(),
            "  postgres ".to_string(),
            "password".to_string(),
        );

        assert_eq!(info.host, "localhost");
        assert_eq!(info.port, 5433);
        assert_eq!(info.username, "postgres");
        assert_eq!(info.password, "password");
    }

    #[test]
    fn does_not_trim_password() {
        let info = connection_info_from_inputs(
            "localhost".to_string(),
            "5432".to_string(),
            "postgres".to_string(),
            "  secret  ".to_string(),
        );

        assert_eq!(info.password, "  secret  ");
    }

    #[test]
    fn valid_port_passthrough() {
        let info = connection_info_from_inputs(
            "localhost".to_string(),
            "5433".to_string(),
            "postgres".to_string(),
            "password".to_string(),
        );

        assert_eq!(info.port, 5433);
    }

    #[test]
    fn non_numeric_port_defaults_to_5432() {
        let info = connection_info_from_inputs(
            "localhost".to_string(),
            "abc".to_string(),
            "postgres".to_string(),
            "password".to_string(),
        );

        assert_eq!(info.port, 5432);
    }

    #[test]
    fn empty_or_whitespace_port_defaults_to_5432() {
        let empty = connection_info_from_inputs(
            "localhost".to_string(),
            "".to_string(),
            "postgres".to_string(),
            "password".to_string(),
        );
        assert_eq!(empty.port, 5432);

        let whitespace = connection_info_from_inputs(
            "localhost".to_string(),
            "   ".to_string(),
            "postgres".to_string(),
            "password".to_string(),
        );
        assert_eq!(whitespace.port, 5432);
    }

    #[test]
    fn out_of_range_port_defaults_to_5432() {
        let info = connection_info_from_inputs(
            "localhost".to_string(),
            "99999".to_string(),
            "postgres".to_string(),
            "password".to_string(),
        );

        assert_eq!(info.port, 5432);
    }

    #[test]
    fn dot_styles_use_shared_colors() {
        assert_eq!(
            ConnectionStatus::Connected.dot_style(),
            "display: inline-block; width: 0.625rem; height: 0.625rem; border-radius: 9999px; background-color: #22c55e;"
        );
        assert_eq!(
            ConnectionStatus::NotTested.dot_style(),
            "display: inline-block; width: 0.625rem; height: 0.625rem; border-radius: 9999px; background-color: #6b7280;"
        );
    }

    #[test]
    fn missing_connection_fields_all_empty() {
        assert_eq!(
            missing_connection_fields("", "", ""),
            Some("Missing required fields: Host, Username, Password".to_string())
        );
    }

    #[test]
    fn missing_connection_fields_host_filled_only() {
        assert_eq!(
            missing_connection_fields("localhost", "", ""),
            Some("Missing required fields: Username, Password".to_string())
        );
    }

    #[test]
    fn missing_connection_fields_trims_host_and_username() {
        assert_eq!(
            missing_connection_fields("   ", "   ", "password"),
            Some("Missing required fields: Host, Username".to_string())
        );
    }

    #[test]
    fn missing_connection_fields_does_not_trim_password() {
        assert_eq!(
            missing_connection_fields("localhost", "postgres", "  "),
            None
        );
    }

    #[test]
    fn missing_connection_fields_one_missing() {
        assert_eq!(
            missing_connection_fields("localhost", "postgres", ""),
            Some("Missing required field: Password".to_string())
        );
    }

    #[test]
    fn missing_connection_fields_all_filled() {
        assert_eq!(
            missing_connection_fields("localhost", "postgres", "secret"),
            None
        );
    }
}
