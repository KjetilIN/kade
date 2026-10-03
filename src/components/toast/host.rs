use super::ToastCard;
use dioxus::core::spawn_forever;
use dioxus::prelude::*;
use std::time::Duration;
use tokio::time::sleep;

/// How long a toast stays on screen before dismissing itself.
const AUTO_DISMISS_AFTER: Duration = Duration::from_secs(5);

/// Slightly longer than the 200ms CSS exit animation so it finishes before the toast is removed.
const EXIT_ANIMATION: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastSeverity {
    Error,
    Warning,
}

#[derive(Clone, PartialEq)]
pub struct Toast {
    pub id: u64,
    pub severity: ToastSeverity,
    pub message: String,
    pub dismissing: bool,
}

#[derive(Default)]
pub struct ToastQueue {
    pub toasts: Vec<Toast>,
    next_id: u64,
}

/// Mirrors `DialogState(pub Signal<DialogKind>)`.
#[derive(Clone, Copy)]
pub struct ToastState(pub Signal<ToastQueue>);

fn enqueue(queue: &mut ToastQueue, severity: ToastSeverity, message: String) -> u64 {
    queue.next_id += 1;
    let id = queue.next_id;
    queue.toasts.push(Toast {
        id,
        severity,
        message,
        dismissing: false,
    });
    id
}

fn begin_dismiss(queue: &mut ToastQueue, id: u64) -> bool {
    let Some(toast) = queue.toasts.iter_mut().find(|toast| toast.id == id) else {
        return false;
    };
    if toast.dismissing {
        return false;
    }
    toast.dismissing = true;
    true
}

fn drop_toast(queue: &mut ToastQueue, id: u64) {
    queue.toasts.retain(|toast| toast.id != id);
}

pub fn use_toast() -> ToastState {
    use_context::<ToastState>()
}

impl ToastState {
    /// Public API for surfacing errors; call sites land with follow-up issues — see #52.
    #[allow(dead_code)]
    pub fn error(&mut self, message: impl Into<String>) {
        self.push(ToastSeverity::Error, message);
    }

    /// Public API for surfacing warnings; call sites land with follow-up issues — see #52.
    #[allow(dead_code)]
    pub fn warning(&mut self, message: impl Into<String>) {
        self.push(ToastSeverity::Warning, message);
    }

    #[allow(dead_code)]
    fn push(&mut self, severity: ToastSeverity, message: impl Into<String>) {
        let id = self
            .0
            .with_mut(|queue| enqueue(queue, severity, message.into()));
        let mut state = *self;
        spawn_forever(async move {
            sleep(AUTO_DISMISS_AFTER).await;
            if state.0.with_mut(|queue| begin_dismiss(queue, id)) {
                sleep(EXIT_ANIMATION).await;
                state.0.with_mut(|queue| drop_toast(queue, id));
            }
        });
    }

    pub fn dismiss(&mut self, id: u64) {
        if self.0.with_mut(|queue| begin_dismiss(queue, id)) {
            let mut state = *self;
            spawn_forever(async move {
                sleep(EXIT_ANIMATION).await;
                state.0.with_mut(|queue| drop_toast(queue, id));
            });
        }
    }
}

#[component]
pub fn ToastHost() -> Element {
    let mut toast = use_toast();
    let toasts = toast.0.read().toasts.clone();

    rsx! {
        div { class: "pointer-events-none fixed inset-x-0 top-0 z-50 flex flex-col items-center gap-2 pt-4",
            for t in toasts {
                ToastCard { key: "{t.id}", toast: t, on_dismiss: move |id| toast.dismiss(id) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enqueue_appends_with_increasing_ids() {
        let mut queue = ToastQueue::default();
        let id1 = enqueue(&mut queue, ToastSeverity::Error, "first".into());
        let id2 = enqueue(&mut queue, ToastSeverity::Warning, "second".into());
        let id3 = enqueue(&mut queue, ToastSeverity::Error, "third".into());

        assert_eq!(id1, 1);
        assert_eq!(id2, 2);
        assert_eq!(id3, 3);
        assert_ne!(id1, id2);
        assert_ne!(id2, id3);
        assert_eq!(queue.toasts.len(), 3);
        assert_eq!(queue.toasts[0].message, "first");
        assert_eq!(queue.toasts[1].message, "second");
        assert_eq!(queue.toasts[2].message, "third");
    }

    #[test]
    fn begin_dismiss_marks_once_and_is_idempotent() {
        let mut queue = ToastQueue::default();
        enqueue(&mut queue, ToastSeverity::Error, "a".into());
        let id_b = enqueue(&mut queue, ToastSeverity::Warning, "b".into());
        enqueue(&mut queue, ToastSeverity::Error, "c".into());

        assert!(begin_dismiss(&mut queue, id_b));
        assert!(queue.toasts[1].dismissing);
        assert!(!queue.toasts[0].dismissing);
        assert!(!queue.toasts[2].dismissing);

        assert!(!begin_dismiss(&mut queue, id_b));
        assert!(!begin_dismiss(&mut queue, 9999));
    }

    #[test]
    fn drop_toast_removes_only_target_preserving_order() {
        let mut queue = ToastQueue::default();
        let id1 = enqueue(&mut queue, ToastSeverity::Error, "1".into());
        let id2 = enqueue(&mut queue, ToastSeverity::Warning, "2".into());
        let id3 = enqueue(&mut queue, ToastSeverity::Error, "3".into());

        drop_toast(&mut queue, id2);
        assert_eq!(queue.toasts.len(), 2);
        assert_eq!(queue.toasts[0].id, id1);
        assert_eq!(queue.toasts[1].id, id3);

        drop_toast(&mut queue, id2);
        assert_eq!(queue.toasts.len(), 2);
    }

    #[test]
    fn enqueue_after_drop_does_not_reuse_ids() {
        let mut queue = ToastQueue::default();
        let id1 = enqueue(&mut queue, ToastSeverity::Error, "1".into());
        let id2 = enqueue(&mut queue, ToastSeverity::Warning, "2".into());

        drop_toast(&mut queue, id1);
        let id3 = enqueue(&mut queue, ToastSeverity::Error, "3".into());

        assert!(id3 > id2);
        assert_eq!(queue.toasts.len(), 2);
        assert_eq!(queue.toasts[0].id, id2);
        assert_eq!(queue.toasts[1].id, id3);
    }
}
