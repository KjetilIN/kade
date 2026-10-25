//! Every bit of JavaScript the app runs in the webview, in one place.
//! `document::eval` is the only way to reach browser APIs (clipboard,
//! focus, scrolling) that Dioxus doesn't expose directly.

use dioxus::prelude::*;

use crate::contexts::toast::ToastState;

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

/// Within this many pixels of the bottom, the agent transcript keeps
/// following new content.
const FOLLOW_THRESHOLD_PX: u32 = 40;

/// Keeps the scroll container pinned to the bottom as the agent transcript
/// grows, until the user scrolls up; scrolling back down resumes following.
/// Only an upward scroll stops it, since the scroll event of our own jump to
/// the bottom can arrive after more content was added. The container is
/// shared with the Query tab and outlives the transcript, so its scroll
/// listener is only added once.
pub fn follow_transcript_bottom() {
    let _ = document::eval(&format!(
        "const transcript = document.getElementById('agent-transcript');
        const el = transcript?.closest('.output-scroll');
        if (el) {{
            el.dataset.follow = 'true';
            if (!el.dataset.followListener) {{
                el.dataset.followListener = 'true';
                let lastTop = el.scrollTop;
                el.addEventListener('scroll', () => {{
                    const gap = el.scrollHeight - el.scrollTop - el.clientHeight;
                    if (gap < {FOLLOW_THRESHOLD_PX}) el.dataset.follow = 'true';
                    else if (el.scrollTop < lastTop) el.dataset.follow = 'false';
                    lastTop = el.scrollTop;
                }});
            }}
            new ResizeObserver(() => {{
                if (el.dataset.follow !== 'false') el.scrollTop = el.scrollHeight;
            }}).observe(transcript);
        }}"
    ));
}

/// Jumps to the bottom of the agent transcript and follows it again, e.g.
/// after the user sends a message.
pub fn follow_agent_transcript() {
    let _ = document::eval(
        "const el = document.getElementById('agent-transcript')?.closest('.output-scroll');
        if (el) { el.dataset.follow = 'true'; el.scrollTop = el.scrollHeight; }",
    );
}

/// Scrolls the element with `id` to the middle of its scroll container.
pub fn scroll_into_view(id: &str) {
    document::eval(&format!(
        "document.getElementById({id:?})?.scrollIntoView({{block:'center'}})"
    ));
}

/// Focuses the element with `id`, if it's there.
pub fn focus(id: &str) {
    document::eval(&format!("document.getElementById({id:?})?.focus()"));
}

/// Focuses the input with `id` and puts the caret at the end of its text.
/// Dioxus desktop has no Rust-side caret API, and `MountedData::set_focus`
/// alone leaves the caret wherever the webview decides.
pub fn focus_at_end(id: &str) {
    let _ = document::eval(&format!(
        "const el = document.getElementById('{id}'); \
         if (el) {{ el.focus(); const end = el.value.length; el.setSelectionRange(end, end); }}"
    ));
}

/// Scrolls the element with `id` just far enough to be visible.
pub fn scroll_into_view_nearest(id: &str) {
    let _ = document::eval(&format!(
        "document.getElementById({id:?})?.scrollIntoView({{block: 'nearest'}})"
    ));
}
