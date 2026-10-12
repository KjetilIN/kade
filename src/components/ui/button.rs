use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
}

impl ButtonVariant {
    const fn class(self) -> &'static str {
        match self {
            Self::Primary => "rounded-[6px] border border-accent-border bg-accent px-4 py-2.5 text-sm font-medium text-bg transition hover:opacity-90 focus:outline-none focus:ring-2 focus:ring-accent/30",
            Self::Secondary => "rounded-[6px] border border-border px-4 py-2.5 text-sm text-fg transition",
        }
    }
}

#[component]
pub fn Button(
    variant: ButtonVariant,
    button_type: String,
    disabled: bool,
    onclick: Option<EventHandler<MouseEvent>>,
    children: Element,
) -> Element {
    rsx! {
        button {
            r#type: "{button_type}",
            class: variant.class(),
            disabled,
            onclick: move |event| {
                if let Some(handler) = &onclick {
                    handler.call(event);
                }
            },
            {children}
        }
    }
}
