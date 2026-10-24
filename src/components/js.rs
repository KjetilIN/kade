//! Every bit of JavaScript the app runs in the webview, in one place.
//! `document::eval` is the only way to reach browser APIs (clipboard,
//! focus, scrolling) that Dioxus doesn't expose directly.

use dioxus::prelude::*;

use crate::components::ToastState;

/// Copies `text`, showing an error toast if the webview refuses.
pub fn copy_to_clipboard(text: String, mut toast: ToastState) {
    spawn(async move {
        if let Err(error) = write_clipboard(text).await {
            toast.error(format!("Could not copy to clipboard: {error}"));
        }
    });
}

/// Tries the async Clipboard API first, then falls back to a hidden
/// textarea and `execCommand("copy")`.
// The renderer's evaluator is a webview-local handle and must stay on Dioxus' local task.
#[allow(clippy::future_not_send)]
async fn write_clipboard(text: String) -> Result<(), String> {
    let serialized = serde_json::to_string(&text).map_err(|error| error.to_string())?;
    let script = format!(
        r#"
            const text = {serialized};
            try {{
                if (navigator.clipboard?.writeText) {{
                    await navigator.clipboard.writeText(text);
                    return "";
                }}
            }} catch (_) {{}}
            try {{
                const textarea = document.createElement("textarea");
                textarea.value = text;
                textarea.style.position = "fixed";
                textarea.style.opacity = "0";
                document.body.appendChild(textarea);
                textarea.focus();
                textarea.select();
                const copied = document.execCommand("copy");
                textarea.remove();
                return copied ? "" : "Clipboard access was denied";
            }} catch (error) {{
                return String(error);
            }}
        "#
    );
    match document::eval(&script).join::<String>().await {
        Ok(error) if error.is_empty() => Ok(()),
        Ok(error) => Err(error),
        Err(error) => Err(error.to_string()),
    }
}
