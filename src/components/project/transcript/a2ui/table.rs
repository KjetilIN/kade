//! A small table of a query's rows.

use dioxus::prelude::*;

use super::View;
use crate::agent::a2ui::TableData;
use crate::components::Spinner;

#[component]
pub fn TableModule(view: View<TableData>) -> Element {
    match view {
        View::Loading => rsx! {
            div { class: "flex items-center gap-2 text-[11px] text-fg-muted",
                Spinner { class: "h-3 w-3" }
                "Loading…"
            }
        },
        View::Problem(error) => rsx! {
            p { class: "text-[11px] text-error-text", "{error}" }
        },
        View::Ready(data) if data.rows.is_empty() => rsx! {
            p { class: "text-[11px] text-fg-faint", "No rows." }
        },
        View::Ready(data) => rsx! {
            div { class: "a2ui-table overflow-x-auto rounded-lg border border-border",
                table { class: "w-full border-collapse text-left text-xs",
                    thead {
                        tr { class: "border-b border-border bg-bg",
                            for column in data.columns {
                                th { class: "px-3 py-1.5 font-mono font-normal text-fg-muted", "{column}" }
                            }
                        }
                    }
                    tbody {
                        for row in data.rows {
                            tr { class: "border-b border-border last:border-b-0",
                                for cell in row {
                                    td { class: "max-w-[240px] truncate px-3 py-1.5 font-mono", title: "{cell}", "{cell}" }
                                }
                            }
                        }
                    }
                }
            }
            if data.hidden > 0 {
                p { class: "-mt-1 text-[11px] text-fg-faint", "{hidden_label(data.hidden)}" }
            }
        },
    }
}

fn hidden_label(hidden: usize) -> String {
    if hidden == 1 {
        "1 more row not shown".to_string()
    } else {
        format!("{hidden} more rows not shown")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_rows_are_counted() {
        assert_eq!(hidden_label(1), "1 more row not shown");
        assert_eq!(hidden_label(4), "4 more rows not shown");
    }
}
