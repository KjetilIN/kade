use dioxus::prelude::*;

use super::ToastCard;
use crate::contexts::toast::use_toast;

#[component]
pub fn ToastHost() -> Element {
    let mut toast = use_toast();
    let toasts = toast.0.read().toasts.clone();

    rsx! {
        div { class: "pointer-events-none fixed inset-x-0 top-[22px] z-50 flex flex-col items-center gap-[10px]",
            for t in toasts {
                ToastCard { key: "{t.id}", toast: t, on_dismiss: move |id| toast.dismiss(id) }
            }
        }
    }
}
