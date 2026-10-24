use std::time::Instant;

use dioxus::prelude::*;

use crate::app::Route;
use crate::components::dialog::{use_dialog, Dialog, DialogKind};
use crate::components::use_toast;
use crate::components::{
    Button, ButtonVariant, IconCheck, IconEyeOff, IconEyeOpen, TextField, INPUT_CLASS, LABEL_CLASS,
};
use crate::db::driver::{DatabaseDriverType, SqlDriver};
use crate::state::ProjectStateManager;

mod connection;
mod fields;
mod status;
mod validation;

use connection::handle_create_project;
use fields::{
    handle_database_input, handle_host_input, handle_password_input, handle_port_input,
    handle_project_name_input, handle_username_input,
};
use status::ConnectionStatus;
use validation::{connection_info_from_inputs, invalid_port_message, missing_connection_fields};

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
                            Ok(Some((project_id, save_failure))) => {
                                if let Some(failure) = save_failure {
                                    toast.warning(failure.user_message());
                                }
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
