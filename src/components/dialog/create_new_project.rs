use std::time::Instant;

use dioxus::prelude::*;

use crate::components::dialog::{use_dialog, Dialog, DialogKind};
use crate::components::use_toast;
use crate::components::{
    Button, ButtonVariant, IconCheck, IconEyeOff, IconEyeOpen, TextField, INPUT_CLASS, LABEL_CLASS,
};
use crate::db::driver::{ConnectionInfo, DatabaseDriverType, SqlDriver};
use crate::state::{ProjectState, ProjectStateManager};
use crate::Route;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ConnectionStatus {
    NotTested,
    Connecting,
    Connected,
    Failed,
}

impl ConnectionStatus {
    const fn dot_style(self) -> &'static str {
        match self {
            Self::NotTested => "display: inline-block; width: 0.625rem; height: 0.625rem; border-radius: 9999px; background-color: #6b7280;",
            Self::Connecting => "display: inline-block; width: 0.625rem; height: 0.625rem; border-radius: 9999px; background-color: #eab308;",
            Self::Connected => "display: inline-block; width: 0.625rem; height: 0.625rem; border-radius: 9999px; background-color: #22c55e;",
            Self::Failed => "display: inline-block; width: 0.625rem; height: 0.625rem; border-radius: 9999px; background-color: #ef4444;",
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::NotTested => "Not tested",
            Self::Connecting => "Connecting...",
            Self::Connected => "Connected",
            Self::Failed => "Connection failed",
        }
    }
}

fn connection_info_from_inputs(
    host: &str,
    port: &str,
    username: &str,
    password: String,
    database: &str,
) -> ConnectionInfo {
    ConnectionInfo {
        host: host.trim().to_string(),
        port: port.trim().parse().unwrap_or(5432),
        username: username.trim().to_string(),
        password,
        database: database.trim().to_string(),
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

/// A non-empty port must parse as a `u16`; an empty port means "use the default".
fn invalid_port_message(port: &str) -> Option<String> {
    let port = port.trim();
    if port.is_empty() || port.parse::<u16>().is_ok() {
        None
    } else {
        Some(format!(
            "Invalid port \"{port}\": must be a number between 0 and 65535"
        ))
    }
}

// Captures a Dioxus `Signal` across an `.await`; Dioxus runs futures on a
// single-threaded local executor, so `Send` is never actually required here.
#[allow(clippy::future_not_send)]
async fn handle_create_project(
    mut projects: Signal<ProjectStateManager>,
    name: String,
    driver_type: DatabaseDriverType,
    connection_info: ConnectionInfo,
) -> Result<Option<String>, sqlx::Error> {
    let name = name.trim().to_string();

    if name.is_empty() {
        return Ok(None);
    }

    let driver = SqlDriver::new(driver_type, connection_info).await?;

    let project_id = new_project_id();
    let project = ProjectState::new(project_id.clone(), name, String::new(), driver);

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

fn handle_project_name_input(mut project_name: Signal<String>, event: &FormEvent) {
    project_name.set(event.value());
}

fn handle_host_input(
    mut host: Signal<String>,
    mut connection_status: Signal<ConnectionStatus>,
    event: &FormEvent,
) {
    host.set(event.value());
    connection_status.set(ConnectionStatus::NotTested);
}

fn handle_port_input(
    mut port: Signal<String>,
    mut connection_status: Signal<ConnectionStatus>,
    event: &FormEvent,
) {
    port.set(event.value());
    connection_status.set(ConnectionStatus::NotTested);
}

fn handle_database_input(
    mut database: Signal<String>,
    mut connection_status: Signal<ConnectionStatus>,
    event: &FormEvent,
) {
    database.set(event.value());
    connection_status.set(ConnectionStatus::NotTested);
}

fn handle_username_input(
    mut username: Signal<String>,
    mut connection_status: Signal<ConnectionStatus>,
    event: &FormEvent,
) {
    username.set(event.value());
    connection_status.set(ConnectionStatus::NotTested);
}

fn handle_password_input(
    mut password: Signal<String>,
    mut connection_status: Signal<ConnectionStatus>,
    event: &FormEvent,
) {
    password.set(event.value());
    connection_status.set(ConnectionStatus::NotTested);
}

#[component]
pub fn CreateNewProjectDialog() -> Element {
    let mut dialog = use_dialog();
    let toast = use_toast();
    let projects = use_context::<Signal<ProjectStateManager>>();
    let navigator = use_navigator();

    let project_name = use_signal(String::new);
    let host = use_signal(String::new);
    let port = use_signal(String::new);
    let database = use_signal(String::new);
    let username = use_signal(String::new);
    let password = use_signal(String::new);
    let mut show_password = use_signal(|| false);
    let connection_status = use_signal(|| ConnectionStatus::NotTested);
    let connection_error = use_signal(|| None::<String>);
    let connection_latency_ms = use_signal(|| None::<u128>);

    rsx! {
        Dialog {
            title: "New connection".to_string(),
            on_close: move |()| dialog.0.set(DialogKind::None),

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

                    if let Some(message) = invalid_port_message(&port()) {
                        toast.error(message);
                        return;
                    }

                    if connection_status() !=ConnectionStatus::Connected {
                        connection_error.set(Some(
                            "Test the database connection successfully before creating the project."
                                .to_string(),
                        ));
                        return;
                    }

                    connection_status.set(ConnectionStatus::Connecting);
                    connection_error.set(None);

                    let name = project_name();
                    let connection_info = connection_info_from_inputs(
                        &host(),
                        &port(),
                        &username(),
                        password(),
                        &database(),
                    );

                    spawn(async move {
                        match handle_create_project(
                            projects,
                            name,
                            DatabaseDriverType::default(),
                            connection_info,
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
                TextField {
                    id: "project-name".to_string(),
                    label: "Name".to_string(),
                    name: Some("name".to_string()),
                    input_type: "text".to_string(),
                    placeholder: Some("Enter a project name".to_string()),
                    extra_class: String::new(),
                    disabled: false,
                    oninput: move |event| handle_project_name_input(project_name, &event),
                }
                div {
                    class: "flex flex-col gap-4",
                    div {
                        class: "grid grid-cols-4 gap-4",
                        TextField {
                            id: "db-host".to_string(),
                            label: "Host".to_string(),
                            name: Some("host".to_string()),
                            input_type: "text".to_string(),
                            placeholder: Some("localhost".to_string()),
                            extra_class: String::new(),
                            wrapper_class: "col-span-3".to_string(),
                            disabled: connection_status() == ConnectionStatus::Connecting,
                            oninput: move |event| {
                                handle_host_input(host, connection_status, &event);
                            },
                        }
                        TextField {
                            id: "db-port".to_string(),
                            label: "Port".to_string(),
                            name: Some("port".to_string()),
                            input_type: "number".to_string(),
                            placeholder: Some("5432".to_string()),
                            extra_class: String::new(),
                            disabled: connection_status() == ConnectionStatus::Connecting,
                            oninput: move |event| {
                                handle_port_input(port, connection_status, &event);
                            },
                        }
                    }
                    TextField {
                        id: "db-database".to_string(),
                        label: "Database".to_string(),
                        name: Some("database".to_string()),
                        input_type: "text".to_string(),
                        placeholder: Some("orders_db".to_string()),
                        extra_class: String::new(),
                        disabled: connection_status() == ConnectionStatus::Connecting,
                        oninput: move |event| {
                            handle_database_input(database, connection_status, &event);
                        },
                    }
                    div {
                        class: "grid grid-cols-2 gap-4",
                        TextField {
                            id: "db-username".to_string(),
                            label: "Username".to_string(),
                            name: Some("username".to_string()),
                            input_type: "text".to_string(),
                            placeholder: Some("Database username".to_string()),
                            extra_class: String::new(),
                            autocomplete: Some("username".to_string()),
                            disabled: connection_status() == ConnectionStatus::Connecting,
                            oninput: move |event| {
                                handle_username_input(username, connection_status, &event);
                            },
                        }
                        div {
                            class: "flex flex-col gap-2",
                            label {
                                r#for: "db-password",
                                class: LABEL_CLASS,
                                "Password"
                            }
                            div {
                                class: "relative",
                                input {
                                    id: "db-password",
                                    class: "{INPUT_CLASS} pr-10",
                                    name: "password",
                                    r#type: if show_password() { "text" } else { "password" },
                                    autocomplete: "current-password",
                                    placeholder: "Database password",
                                    disabled: connection_status() == ConnectionStatus::Connecting,
                                    oninput: move |event| {
                                        handle_password_input(password, connection_status, &event);
                                    }
                                }
                                button {
                                    r#type: "button",
                                    class: "absolute right-2.5 top-1/2 -translate-y-1/2 border-none text-fg-faint transition hover:text-fg",
                                    aria_label: if show_password() { "Hide password" } else { "Show password" },
                                    onclick: move |_| show_password.set(!show_password()),
                                    if show_password() {
                                        IconEyeOff { class: "h-4 w-4" }
                                    } else {
                                        IconEyeOpen { class: "h-4 w-4" }
                                    }
                                }
                            }
                        }
                    }
                }

                div {
                    class: "flex items-center gap-2",
                    button {
                        r#type: "button",
                        class: "rounded-[6px] border border-border px-3 py-2 text-sm text-fg transition",
                        disabled: connection_status() == ConnectionStatus::Connecting,
                        onclick: move |_| {
                            let mut toast = toast;
                            if let Some(message) =
                                missing_connection_fields(&host(), &username(), &password())
                            {
                                toast.error(message);
                                return;
                            }

                            if let Some(message) = invalid_port_message(&port()) {
                                toast.error(message);
                                return;
                            }

                            let connection_info = connection_info_from_inputs(
                                &host(),
                                &port(),
                                &username(),
                                password(),
                                &database(),
                            );
                            let mut connection_status = connection_status;
                            let mut connection_error = connection_error;
                            let mut connection_latency_ms = connection_latency_ms;

                            connection_status.set(ConnectionStatus::Connecting);
                            connection_error.set(None);

                            spawn(async move {
                                let started = Instant::now();
                                match SqlDriver::new(DatabaseDriverType::default(), connection_info).await {
                                    Ok(_) => {
                                        connection_latency_ms.set(Some(started.elapsed().as_millis()));
                                        connection_status.set(ConnectionStatus::Connected);
                                    }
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
                    if connection_status() == ConnectionStatus::Connected {
                        span {
                            aria_label: connection_status().label(),
                            class: "flex items-center gap-2 text-sm text-success",
                            IconCheck { class: "h-4 w-4" }
                            if let Some(ms) = connection_latency_ms() {
                                "Connected in {ms}ms"
                            } else {
                                "Connected"
                            }
                        }
                    } else {
                        span {
                            style: connection_status().dot_style(),
                            aria_label: connection_status().label(),
                        }
                        span {
                            class: "text-sm text-fg-muted",
                            "{connection_status().label()}"
                        }
                    }
                }

                if let Some(error) = connection_error() {
                    p {
                        class: "text-sm text-error",
                        "{error}"
                    }
                }

                div {
                    class: "mt-1 flex items-center justify-end gap-2",
                    Button {
                        variant: ButtonVariant::Secondary,
                        button_type: "button".to_string(),
                        disabled: false,
                        onclick: move |_| dialog.0.set(DialogKind::None),
                        "Cancel"
                    }
                    Button {
                        variant: ButtonVariant::Primary,
                        button_type: "submit".to_string(),
                        disabled: connection_status() != ConnectionStatus::Connected,
                        "Connect"
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn trims_host_username_port_and_database() {
        let info = connection_info_from_inputs(
            "  localhost  ",
            " 5433 ",
            "  postgres ",
            "password".to_string(),
            "  orders_db  ",
        );

        assert_eq!(info.host, "localhost");
        assert_eq!(info.port, 5433);
        assert_eq!(info.username, "postgres");
        assert_eq!(info.password, "password");
        assert_eq!(info.database, "orders_db");
    }

    #[test]
    fn does_not_trim_password() {
        let info = connection_info_from_inputs(
            "localhost",
            "5432",
            "postgres",
            "  secret  ".to_string(),
            "",
        );

        assert_eq!(info.password, "  secret  ");
    }

    #[test]
    fn valid_port_passthrough() {
        let info = connection_info_from_inputs(
            "localhost",
            "5433",
            "postgres",
            "password".to_string(),
            "",
        );

        assert_eq!(info.port, 5433);
    }

    #[test]
    fn non_numeric_port_defaults_to_5432() {
        let info =
            connection_info_from_inputs("localhost", "abc", "postgres", "password".to_string(), "");

        assert_eq!(info.port, 5432);
    }

    #[test]
    fn empty_or_whitespace_port_defaults_to_5432() {
        let empty =
            connection_info_from_inputs("localhost", "", "postgres", "password".to_string(), "");
        assert_eq!(empty.port, 5432);

        let whitespace =
            connection_info_from_inputs("localhost", "   ", "postgres", "password".to_string(), "");
        assert_eq!(whitespace.port, 5432);
    }

    #[test]
    fn out_of_range_port_defaults_to_5432() {
        let info = connection_info_from_inputs(
            "localhost",
            "99999",
            "postgres",
            "password".to_string(),
            "",
        );

        assert_eq!(info.port, 5432);
    }

    #[test]
    fn invalid_port_message_rejects_unparseable_ports() {
        for port in ["abc", "99999", "65536", "1.5", " 99999 "] {
            assert!(invalid_port_message(port).is_some(), "{port}");
        }
        assert!(invalid_port_message("99999").unwrap().contains("\"99999\""));
    }

    #[test]
    fn invalid_port_message_accepts_valid_or_empty_ports() {
        for port in ["5433", " 5433 ", "65535", "", "   "] {
            assert_eq!(invalid_port_message(port), None, "{port}");
        }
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
