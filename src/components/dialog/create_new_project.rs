use dioxus::prelude::*;

use crate::components::dialog::host::use_dialog;
use crate::components::dialog::host::DialogKind;
use crate::components::dialog::Dialog;
use crate::db::driver::{ConnectionInfo, DatabaseDriverType, SqlDriver};
use crate::state::{Persistent, ProjectState, ProjectStateManager};
use crate::Route;

fn handle_create_project(
    mut projects: Signal<ProjectStateManager>,
    name: String,
    description: String,
    driver_type: DatabaseDriverType,
    host: String,
    port: String,
    username: String,
    password: String,
) -> Option<String> {
    let name = name.trim().to_string();

    if name.is_empty() {
        return None;
    }

    let connection_info = ConnectionInfo {
        host: host.trim().to_string(),
        port: port.trim().parse().unwrap_or(5432),
        username: username.trim().to_string(),
        password,
    };
    let driver = SqlDriver::new(driver_type, connection_info);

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

    Some(project_id)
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

fn handle_driver_type_input(mut driver_type: Signal<DatabaseDriverType>, event: FormEvent) {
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
}

fn handle_host_input(mut host: Signal<String>, event: FormEvent) {
    host.set(event.value());
}

fn handle_port_input(mut port: Signal<String>, event: FormEvent) {
    port.set(event.value());
}

fn handle_username_input(mut username: Signal<String>, event: FormEvent) {
    username.set(event.value());
}

fn handle_password_input(mut password: Signal<String>, event: FormEvent) {
    password.set(event.value());
}

#[component]
pub fn CreateNewProjectDialog() -> Element {
    // Get the dialog state
    let mut dialog = use_dialog();
    let projects = use_context::<Signal<ProjectStateManager>>();
    let navigator = use_navigator();

    // class intputs
    let input_class = "w-full rounded-md border border-foreground/20 bg-background px-3.5 py-2.5 text-sm text-foreground outline-none transition placeholder:text-foreground/50 focus:border-foreground/60 focus:ring-2 focus:ring-foreground/10";
    let label_class = "text-sm font-medium";

    // State management
    let project_name = use_signal(|| "".to_string());
    let description = use_signal(|| "".to_string());
    let driver_type = use_signal(|| DatabaseDriverType::default());
    let host = use_signal(|| "".to_string());
    let port = use_signal(|| "".to_string());
    let username = use_signal(|| "".to_string());
    let password = use_signal(|| "".to_string());

    rsx! {
        Dialog {
            title: "Create New Project".to_string(),
            on_close: move |_| dialog.0.set(DialogKind::None),

            form {
                class: "flex flex-col gap-5",
                onsubmit: move |event| {
                    event.prevent_default();

                    if let Some(project_id) = handle_create_project(
                        projects,
                        project_name(),
                        description(),
                        driver_type(),
                        host(),
                        port(),
                        username(),
                        password(),
                    ) {
                        dialog.0.set(DialogKind::None);
                        navigator.push(Route::ProjectPage { id: project_id });
                    }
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
                            oninput: move |event| handle_driver_type_input(driver_type, event),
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
                                oninput: move |event| handle_host_input(host, event)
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
                                oninput: move |event| handle_port_input(port, event)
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
                            oninput: move |event| handle_username_input(username, event)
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
                            oninput: move |event| handle_password_input(password, event)
                        }
                    }
                }

                button {
                    r#type: "submit",
                    class: "mt-1 rounded-md bg-foreground px-4 py-2.5 text-sm font-medium text-background transition hover:opacity-90 focus:outline-none focus:ring-2 focus:ring-foreground/30",
                    "Create project"
                }
            }
        }
    }
}
