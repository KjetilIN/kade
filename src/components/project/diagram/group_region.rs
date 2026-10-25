//! The dashed box behind a group's cards (#217), with its name; double-click
//! the name to rename the group.

use dioxus::prelude::*;

use super::style::group_style;
use crate::contexts::toast::use_toast;
use crate::session::diagram::use_diagram;
use crate::state::diagram::{GroupRegion, GROUP_LABEL_HEIGHT};

#[component]
pub fn GroupRegionBox(
    region: GroupRegion,
    /// The group being renamed and the name typed so far.
    renaming: Signal<Option<(String, String)>>,
) -> Element {
    let session = use_diagram();
    let mut layout = session.layout;
    let toast = use_toast();
    let mut renaming = renaming;
    let style = group_style(region.index);
    let editing = renaming().filter(|(from, _)| *from == region.name);
    let name = region.name.clone();

    rsx! {
        div {
            "data-group": "{region.name}",
            class: "absolute rounded-[10px] border border-dashed {style}",
            style: "left: {region.x}px; top: {region.y}px; width: {region.width}px; height: {region.height}px;",
            if let Some((from, draft)) = editing {
                input {
                    class: "group-rename m-1 h-6 rounded-[4px] border border-border bg-bg px-2 text-xs text-fg outline-none",
                    value: "{draft}",
                    autofocus: true,
                    onmousedown: move |event| event.stop_propagation(),
                    oninput: move |event| renaming.set(Some((from.clone(), event.value()))),
                    onkeydown: move |event| {
                        match event.key() {
                            Key::Enter => {
                                if let Some((from, to)) = renaming() {
                                    if layout.with_mut(|layout| layout.rename_group(&from, &to)) {
                                        session.save_layout_or_warn(toast);
                                    }
                                }
                                renaming.set(None);
                            }
                            Key::Escape => renaming.set(None),
                            _ => {}
                        }
                    },
                }
            } else {
                div {
                    class: "group-label px-3 text-xs font-medium",
                    style: "height: {GROUP_LABEL_HEIGHT}px; line-height: {GROUP_LABEL_HEIGHT}px;",
                    title: "Double-click to rename",
                    ondoubleclick: move |event| {
                        event.stop_propagation();
                        renaming.set(Some((name.clone(), name.clone())));
                    },
                    "{region.name}"
                }
            }
        }
    }
}
