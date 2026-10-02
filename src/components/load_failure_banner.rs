use crate::state::LoadFailure;
use dioxus::prelude::*;

pub fn banner_message(failure: &LoadFailure) -> String {
    format!(
        "Could not load saved projects from {}: {}. \
         Kade started with an empty project list. The file on disk was left unchanged.",
        failure.path.display(),
        failure.message
    )
}

#[component]
pub fn LoadFailureBanner() -> Element {
    let mut failure = use_context::<Signal<Option<LoadFailure>>>();
    let Some(current) = failure.read().clone() else {
        return rsx! {};
    };
    let message = banner_message(&current);
    rsx! {
        div {
            class: "m-4 flex items-start justify-between gap-4 rounded-md border border-foreground/20 bg-background px-4 py-3 font-mono text-sm text-foreground",
            role: "alert",
            span { "{message}" }
            button {
                class: "border-none shrink-0",
                onclick: move |_| *failure.write() = None,
                "×"
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn banner_message_includes_path_error_and_reassurance() {
        let failure = LoadFailure {
            path: PathBuf::from("/home/user/.kade/projects.json"),
            message: "expected value at line 1 column 1".to_string(),
        };
        let message = banner_message(&failure);
        assert!(message.contains("/home/user/.kade/projects.json"));
        assert!(message.contains("expected value at line 1 column 1"));
        assert!(message.contains("empty project list"));
        assert!(message.contains("left unchanged"));
    }
}
