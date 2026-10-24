//! Asks the operating system to confirm it's the user — Touch ID or the
//! login password on macOS, Windows Hello on Windows — before kade unlocks
//! its secrets at launch (see `credentials::unlock`).
//!
//! Linux has no prompt here (its polkit backend needs an installed policy
//! file), so unlocking there is just the vault read. The e2e build skips
//! the prompt too, since no one is there to answer it.

/// Why authentication didn't go through.
// Never built where there's no prompt (Linux, the e2e build).
#[cfg_attr(
    not(all(
        any(target_os = "macos", target_os = "windows"),
        not(feature = "e2e-testing")
    )),
    allow(dead_code)
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// The user, or the system, dismissed the prompt.
    Canceled,
    Failed(String),
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Canceled => write!(f, "Unlocking was cancelled."),
            Self::Failed(reason) => write!(f, "Couldn't confirm it's you: {reason}"),
        }
    }
}

/// Whether this build asks the system to confirm the user. Without it,
/// unlocking is only the vault read.
pub const PROMPTS: bool = cfg!(all(
    any(target_os = "macos", target_os = "windows"),
    not(feature = "e2e-testing")
));

/// Shows the system's authentication prompt and waits for the answer.
/// When the machine has no way to authenticate (no password, no
/// biometrics), it lets the unlock go ahead.
#[cfg(all(
    any(target_os = "macos", target_os = "windows"),
    not(feature = "e2e-testing")
))]
pub async fn authenticate() -> Result<(), AuthError> {
    use std::sync::{Mutex, PoisonError};

    use robius_authentication::{AndroidText, Context, Error, PolicyBuilder, Text, WindowsText};

    let Some(policy) = PolicyBuilder::new().build() else {
        return Ok(());
    };
    let text = Text {
        android: AndroidText {
            title: "Unlock kade",
            subtitle: None,
            description: None,
        },
        // Shown as "kade is trying to <this>".
        apple: "unlock your saved database passwords and API keys",
        windows: WindowsText::new_truncated(
            "Unlock kade",
            "Unlock your saved database passwords and API keys.",
        ),
    };
    let (sender, receiver) = tokio::sync::oneshot::channel();
    // The callback is `Fn`, but it's only ever called once.
    let sender = Mutex::new(Some(sender));
    let started = Context::new(()).authenticate(text, &policy, move |result| {
        let sender = sender.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(sender) = sender {
            let _ = sender.send(result);
        }
    });
    let result = match started {
        Ok(()) => receiver.await.unwrap_or(Err(Error::Unknown)),
        Err(error) => Err(error),
    };
    match result {
        Ok(())
        | Err(
            Error::Unavailable | Error::PasscodeNotSet | Error::NotEnrolled | Error::NotConfigured,
        ) => Ok(()),
        Err(Error::UserCanceled | Error::AppCanceled | Error::SystemCanceled) => {
            Err(AuthError::Canceled)
        }
        Err(error) => Err(AuthError::Failed(error.to_string())),
    }
}

#[cfg(not(all(
    any(target_os = "macos", target_os = "windows"),
    not(feature = "e2e-testing")
)))]
#[allow(clippy::unused_async)]
pub async fn authenticate() -> Result<(), AuthError> {
    Ok(())
}
