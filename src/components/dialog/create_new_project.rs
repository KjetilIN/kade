
use dioxus::prelude::*;

use crate::components::dialog::Dialog;
use crate::components::dialog::host::use_dialog;
use crate::components::dialog::host::DialogKind;


pub fn handle_create_project() {
    
}

#[component]
pub fn CreateNewProjectDialog() -> Element {
    // Get the dialog state
    let mut dialog = use_dialog();

    let input_class = "w-full rounded-md border border-foreground/20 bg-background px-3.5 py-2.5 text-sm text-foreground outline-none transition placeholder:text-foreground/50 focus:border-foreground/60 focus:ring-2 focus:ring-foreground/10";

    let label_class = "text-sm font-medium";
 
    rsx! {
        Dialog {
            title: "Create New Project".to_string(),
            on_close: move |_| dialog.0.set(DialogKind::None),
    
            form {
                class: "flex flex-col gap-5",
                onsubmit: move |_| handle_create_project(),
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
                        placeholder: "Briefly describe the project"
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
                        input {
                            id: "db-driver",
                            class: input_class,
                            name: "db_driver",
                            placeholder: "PostgreSQL"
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
                                placeholder: "localhost"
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
                                placeholder: "5432"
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
                            placeholder: "Database username"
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
                            placeholder: "Database password"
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
