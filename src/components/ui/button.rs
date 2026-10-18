use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
}

impl ButtonVariant {
    const fn class(self) -> &'static str {
        match self {
            Self::Primary => "rounded-[6px] border border-accent-border bg-accent font-medium text-bg transition hover:opacity-90 focus:outline-none focus:ring-2 focus:ring-accent/30 disabled:cursor-not-allowed disabled:opacity-40",
            Self::Secondary => "rounded-[6px] border border-border text-fg transition disabled:cursor-not-allowed disabled:opacity-40",
        }
    }
}

const fn size_class(small: bool) -> &'static str {
    if small {
        "px-2.5 py-1 text-xs"
    } else {
        "px-4 py-2.5 text-sm"
    }
}

#[component]
pub fn Button(
    variant: ButtonVariant,
    button_type: String,
    disabled: bool,
    /// The compact size used inline, e.g. on a tool call's row.
    #[props(default)]
    small: bool,
    onclick: Option<EventHandler<MouseEvent>>,
    children: Element,
) -> Element {
    rsx! {
        button {
            r#type: "{button_type}",
            class: "{variant.class()} {size_class(small)}",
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
