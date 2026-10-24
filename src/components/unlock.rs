//! The screen kade opens on: the user confirms it's them once (Touch ID,
//! Windows Hello or the login password), then kade reads its saved secrets
//! from the system credential store in one go. Until then nothing reads the
//! store, so the system doesn't prompt once per secret.

use dioxus::prelude::*;

use crate::agent::core::{KadeAgentProvider, ProviderKeySources};
use crate::components::{HexagonMark, ProviderKeyStatus, Spinner, ToastState};
use crate::secrets::auth::{authenticate, AuthError, PROMPTS};
use crate::secrets::{unlock, StoreError};
use crate::state::ProjectStateManager;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockState {
    /// Waiting for the user, with why the last attempt didn't unlock.
    Locked(Option<String>),
    Unlocking,
    Unlocked,
}

/// Whether kade has been unlocked this launch. Provided by `App`.
#[derive(Clone, Copy)]
pub struct VaultLock(pub Signal<LockState>);

/// Every credential id that may still have its own store entry from before
/// the vault: each project's password and each provider's key.
fn legacy_ids(projects: &ProjectStateManager) -> Vec<String> {
    projects
        .list_projects()
        .values()
        .map(|project| project.driver().credential_id().to_string())
        .filter(|id| !id.is_empty())
        .chain(
            KadeAgentProvider::ALL
                .iter()
                .map(|provider| provider.credential_id().to_string()),
        )
        .collect()
}

/// Authenticates, then reads the vault off the UI thread.
fn start_unlock(
    mut lock: Signal<LockState>,
    projects: Signal<ProjectStateManager>,
    mut provider_keys: Signal<ProviderKeySources>,
    mut toast: ToastState,
) {
    if *lock.peek() == LockState::Unlocking {
        return;
    }
    lock.set(LockState::Unlocking);
    let ids = legacy_ids(&projects.peek());
    spawn(async move {
        if let Err(error) = authenticate().await {
            let message = match error {
                AuthError::Canceled => None,
                AuthError::Failed(_) => Some(error.to_string()),
            };
            lock.set(LockState::Locked(message));
            return;
        }
        let (sender, receiver) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(unlock(&ids));
        });
        match receiver.await {
            Ok(Ok(outcome)) => {
                if !outcome.unreadable.is_empty() {
                    toast.warning(format!(
                        "{} saved secret(s) couldn't be moved from the keychain; enter them again where needed.",
                        outcome.unreadable.len()
                    ));
                }
                provider_keys.set(ProviderKeySources::load());
                lock.set(LockState::Unlocked);
            }
            Ok(Err(StoreError::Unavailable(_))) => {
                toast.warning(
                    "No system credential store is available, so database passwords are kept in the project files.",
                );
                lock.set(LockState::Unlocked);
            }
            Ok(Err(error)) => lock.set(LockState::Locked(Some(error.to_string()))),
            Err(_) => lock.set(LockState::Locked(Some(
                "Unlocking stopped unexpectedly.".to_string(),
            ))),
        }
    });
}

#[component]
pub fn UnlockScreen() -> Element {
    let lock = use_context::<VaultLock>().0;
    let projects = use_context::<Signal<ProjectStateManager>>();
    let provider_keys = use_context::<ProviderKeyStatus>().0;
    let toast = use_context::<ToastState>();
    let mut started = use_signal(|| false);
    use_effect(move || {
        if !*started.peek() {
            started.set(true);
            start_unlock(lock, projects, provider_keys, toast);
        }
    });
    let state = lock();
    let unlocking = state == LockState::Unlocking;
    let label = if PROMPTS {
        "Unlock with Touch ID or password"
    } else {
        "Unlock"
    };
    let label = if cfg!(target_os = "windows") && PROMPTS {
        "Unlock with Windows Hello"
    } else {
        label
    };

    rsx! {
        div { id: "unlock-screen", class: "flex min-h-screen flex-col bg-bg text-fg",
            main { class: "flex flex-1 flex-col items-center justify-center gap-6 px-6 text-center",
                div { class: "flex flex-col items-center gap-3",
                    HexagonMark { class: "h-11 w-11 text-accent" }
                    h1 { class: "font-display text-[28px] font-bold leading-none text-fg", "Unlock kade" }
                    p { class: "max-w-sm text-[13px] leading-relaxed text-fg-faint",
                        "Your database passwords and API keys are kept in the system keychain. Confirm it's you to use them."
                    }
                }
                button {
                    id: "unlock-button",
                    r#type: "button",
                    class: "flex h-9 items-center gap-2 rounded-[6px] border border-accent-border bg-accent px-4 text-[13px] font-medium text-bg transition hover:opacity-90 disabled:cursor-default disabled:opacity-60",
                    disabled: unlocking,
                    onclick: move |_| start_unlock(lock, projects, provider_keys, toast),
                    if unlocking {
                        Spinner { class: "h-3.5 w-3.5" }
                        "Waiting for you…"
                    } else {
                        "{label}"
                    }
                }
                if let LockState::Locked(Some(message)) = &state {
                    p { id: "unlock-error", role: "alert", class: "max-w-sm text-xs text-error-text", "{message}" }
                }
            }
        }
    }
}
