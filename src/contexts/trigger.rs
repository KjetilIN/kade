//! A counter one component bumps to ask another to do something once,
//! e.g. a hotkey handled at the app root opening the composer's model
//! picker. Watching a counter (rather than a flag) means asking twice in a
//! row still acts twice.

use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Trigger(Signal<u64>);

impl Trigger {
    /// A new trigger, owned by the current component's scope.
    pub fn new() -> Self {
        Self(Signal::new(0))
    }

    /// Asks every watcher to act.
    pub fn fire(mut self) {
        self.0.with_mut(|count| *count = count.wrapping_add(1));
    }

    /// Subscribes the current effect or component to this trigger without
    /// acting on it.
    pub fn track(self) {
        self.0.read();
    }
}

/// Runs `handler` each time `trigger` fires after this hook first runs.
pub fn use_on_trigger(trigger: Trigger, mut handler: impl FnMut() + 'static) {
    let mut last_seen = use_signal(|| *trigger.0.peek());
    use_effect(move || {
        let current = (trigger.0)();
        if current != *last_seen.peek() {
            last_seen.set(current);
            handler();
        }
    });
}
