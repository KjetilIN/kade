//! The "New connection" dialog: a project name and connection details,
//! tested before the project is created.

mod connection;
mod form;
mod status;
mod validation;

use dioxus::prelude::*;

use crate::components::dialog::{use_dialog, Dialog, DialogKind};
use crate::components::{
    Button, ButtonVariant, IconCheck, IconEyeOff, IconEyeOpen, TextField, INPUT_CLASS, LABEL_CLASS,
};
use crate::contexts::toast::use_toast;
use crate::state::ProjectStateManager;
use form::{use_connection_form, ConnectionForm};
use status::ConnectionStatus;

#[component]
pub fn CreateNewProjectDialog() -> Element {
    let mut dialog = use_dialog();
    let toast = use_toast();
    let projects = use_context::<Signal<ProjectStateManager>>();
    let form = use_connection_form();
    let ConnectionForm {
        mut project_name,
        host,
        port,
        database,
        username,
        status,
        error,
        ..
    } = form;
    let connecting = form.connecting();

    rsx! {
        Dialog {
            title: "New connection".to_string(),
            on_close: move |()| dialog.0.set(DialogKind::None),

            form {
                class: "flex flex-col gap-5",
                onsubmit: move |event| {
                    event.prevent_default();
                    form.create(projects, dialog, toast);
                },
                TextField {
                    id: "project-name".to_string(),
                    label: "Name".to_string(),
                    name: Some("name".to_string()),
                    input_type: "text".to_string(),
                    placeholder: Some("Enter a project name".to_string()),
                    extra_class: String::new(),
                    disabled: false,
                    oninput: move |event: FormEvent| project_name.set(event.value()),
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
                            disabled: connecting,
                            oninput: move |event: FormEvent| form.edit(host, event.value()),
                        }
                        TextField {
                            id: "db-port".to_string(),
                            label: "Port".to_string(),
                            name: Some("port".to_string()),
                            input_type: "number".to_string(),
                            placeholder: Some("5432".to_string()),
                            extra_class: String::new(),
                            disabled: connecting,
                            oninput: move |event: FormEvent| form.edit(port, event.value()),
                        }
                    }
                    TextField {
                        id: "db-database".to_string(),
                        label: "Database".to_string(),
                        name: Some("database".to_string()),
                        input_type: "text".to_string(),
                        placeholder: Some("orders_db".to_string()),
                        extra_class: String::new(),
                        disabled: connecting,
                        oninput: move |event: FormEvent| form.edit(database, event.value()),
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
                            disabled: connecting,
                            oninput: move |event: FormEvent| form.edit(username, event.value()),
                        }
                        PasswordField { form }
                    }
                }

                ConnectionTestRow { form }

                if let Some(error) = error() {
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
                        disabled: status() != ConnectionStatus::Connected,
                        "Connect"
                    }
                }
            }
        }
    }
}

/// The password input, with a button to show or hide what's typed.
#[component]
fn PasswordField(form: ConnectionForm) -> Element {
    let ConnectionForm {
        password,
        mut show_password,
        ..
    } = form;
    rsx! {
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
                    disabled: form.connecting(),
                    oninput: move |event| form.edit(password, event.value()),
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

/// "Test connection" and how the last test went.
#[component]
fn ConnectionTestRow(form: ConnectionForm) -> Element {
    let toast = use_toast();
    let status = (form.status)();
    let latency_ms = (form.latency_ms)();
    rsx! {
        div {
            class: "flex items-center gap-2",
            button {
                r#type: "button",
                class: "rounded-[6px] border border-border px-3 py-2 text-sm text-fg transition",
                disabled: status == ConnectionStatus::Connecting,
                onclick: move |_| form.test(toast),
                if status == ConnectionStatus::Connecting {
                    "Testing..."
                } else {
                    "Test connection"
                }
            }
            if status == ConnectionStatus::Connected {
                span {
                    aria_label: status.label(),
                    class: "flex items-center gap-2 text-sm text-success",
                    IconCheck { class: "h-4 w-4" }
                    if let Some(ms) = latency_ms {
                        "Connected in {ms}ms"
                    } else {
                        "Connected"
                    }
                }
            } else {
                span {
                    style: status.dot_style(),
                    aria_label: status.label(),
                }
                span {
                    class: "text-sm text-fg-muted",
                    "{status.label()}"
                }
            }
        }
    }
}
