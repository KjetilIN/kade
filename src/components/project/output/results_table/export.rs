//! The download button and its CSV/JSON menu. The file text is built
//! only when an export is picked, not on every render.

use std::rc::Rc;

use dioxus::prelude::*;

use super::ResultRows;
use crate::components::IconDownload;
use crate::contexts::toast::ToastState;
use crate::db::result::{format_csv, format_json};

const ITEM_CLASS: &str = "rounded px-3 py-2 text-left text-xs text-fg hover:bg-bg";

pub fn render_export_button(
    result: Rc<ResultRows>,
    toast: ToastState,
    mut menu_open: Signal<bool>,
) -> Element {
    let json_result = result.clone();
    rsx! {
        div { class: "relative flex flex-none",
            button {
                r#type: "button",
                class: "flex h-5 w-5 flex-none items-center justify-center border-none text-fg-faint transition hover:text-fg",
                aria_label: "Export results",
                aria_expanded: menu_open(),
                onclick: move |event| {
                    event.stop_propagation();
                    menu_open.set(!menu_open());
                },
                IconDownload { class: "h-3.5 w-3.5" }
            }
            if menu_open() {
                div {
                    class: "absolute right-0 top-full z-10 mt-1 flex min-w-36 flex-col rounded-[6px] border border-border bg-surface p-1 shadow-xl",
                    onclick: move |event| event.stop_propagation(),
                    button {
                        r#type: "button",
                        class: ITEM_CLASS,
                        aria_label: "Export results to CSV",
                        onclick: move |_| {
                            menu_open.set(false);
                            let csv = format_csv(&result.columns, &result.rows);
                            save_export(ExportFormat::Csv, csv, toast);
                        },
                        "Export CSV"
                    }
                    button {
                        r#type: "button",
                        class: ITEM_CLASS,
                        aria_label: "Export results to JSON",
                        onclick: move |_| {
                            menu_open.set(false);
                            match format_json(&json_result.columns, &json_result.rows) {
                                Ok(json) => save_export(ExportFormat::Json, json, toast),
                                Err(error) => {
                                    let mut toast = toast;
                                    toast.error(format!("Could not serialize JSON: {error}"));
                                }
                            }
                        },
                        "Export JSON"
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
enum ExportFormat {
    Csv,
    Json,
}

impl ExportFormat {
    const fn name(self) -> &'static str {
        match self {
            Self::Csv => "CSV",
            Self::Json => "JSON",
        }
    }

    const fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
        }
    }
}

/// Asks where to save, then writes `contents` there.
fn save_export(format: ExportFormat, contents: String, mut toast: ToastState) {
    spawn(async move {
        let extension = format.extension();
        let Some(file) = rfd::AsyncFileDialog::new()
            .set_title("Export query results")
            .set_file_name(format!("query-results.{extension}"))
            .add_filter(format.name(), &[extension])
            .save_file()
            .await
        else {
            return;
        };

        if let Err(error) = file.write(contents.as_bytes()).await {
            toast.error(format!("Could not export {}: {error}", format.name()));
        }
    });
}
