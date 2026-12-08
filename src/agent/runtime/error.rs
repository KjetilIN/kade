//! How a turn can fail, and what the user is told about it.

use std::fmt;

use super::message::{AgentNotice, NoticeAction, ToolCallId};
use crate::agent::provider::KadeAgentProvider;

#[derive(Debug)]
pub enum AgentError {
    /// No model is set up yet: this provider has no API key.
    NoModel(KadeAgentProvider),
    Provider(KadeAgentProvider, Box<rig::ProviderError>),
    /// The provider reported the turn failed (e.g. a refusal).
    Refused(String),
    Cancelled,
    IterationLimit(usize),
    /// A new message was sent while tool calls still await approval.
    AwaitingApproval,
    UnknownApproval(ToolCallId),
}

impl fmt::Display for AgentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoModel(provider) => {
                let name = provider.display_name();
                write!(
                    f,
                    "No {name} API key — add one in Settings → Providers → {name}."
                )
            }
            Self::Provider(_, error) => write!(f, "{error}"),
            Self::Refused(message) => write!(f, "the model ended the turn: {message}"),
            Self::Cancelled => write!(f, "cancelled"),
            Self::IterationLimit(limit) => {
                write!(f, "stopped after {limit} steps without a final answer")
            }
            Self::AwaitingApproval => write!(f, "approve or deny the pending tool calls first"),
            Self::UnknownApproval(id) => write!(f, "no pending tool call with id {}", id.0),
        }
    }
}

impl std::error::Error for AgentError {}

impl AgentError {
    /// What the user sees when a turn ends with this error. `Display` stays
    /// the developer-facing text (logs, and the result sent for unfinished
    /// tool calls).
    pub fn notice(&self) -> AgentNotice {
        match self {
            Self::NoModel(provider) => AgentNotice::alert(missing_key_message(*provider))
                .with_action(NoticeAction::OpenProviderSettings(*provider)),
            Self::Provider(provider, error) => provider_notice(*provider, error),
            Self::Refused(reason) => {
                AgentNotice::notice(format!("The model stopped here: {reason}"))
            }
            Self::Cancelled => AgentNotice::soft("Cancelled."),
            Self::IterationLimit(limit) => AgentNotice::notice(format!(
                "Stopped after {limit} steps without reaching an answer — try a narrower question."
            )),
            Self::AwaitingApproval => AgentNotice::notice(
                "Approve or deny the pending step above before sending a new message.",
            ),
            Self::UnknownApproval(_) => {
                AgentNotice::notice("That approval has expired — ask again if you still need it.")
            }
        }
    }
}

/// What to show when `provider` has no API key yet.
pub fn missing_key_message(provider: KadeAgentProvider) -> String {
    format!(
        "No {} API key yet — add one to use Agent mode.",
        provider.display_name()
    )
}

/// HTTP statuses a provider failure is sorted by.
mod status {
    pub const UNAUTHORIZED: u16 = 401;
    pub const FORBIDDEN: u16 = 403;
    pub const TOO_MANY_REQUESTS: u16 = 429;
    pub const SERVICE_UNAVAILABLE: u16 = 503;
    /// Anthropic's "overloaded".
    pub const OVERLOADED: u16 = 529;
}

/// The kinds of provider failure the user can do something about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProviderFailure {
    InvalidKey,
    QuotaExhausted,
    RateLimited,
    Overloaded,
    Network,
    Other,
}

/// Sorts a provider failure by its HTTP status and the provider's error
/// code. The code matters too: Anthropic can report `overloaded_error`
/// inside a reply that isn't a 529.
fn classify_provider_failure(
    kind: rig::ErrorKind,
    http_status: Option<u16>,
    code: Option<&str>,
) -> ProviderFailure {
    use status::{FORBIDDEN, OVERLOADED, SERVICE_UNAVAILABLE, TOO_MANY_REQUESTS, UNAUTHORIZED};

    match (http_status, code) {
        (Some(UNAUTHORIZED | FORBIDDEN), _)
        | (_, Some("authentication_error" | "permission_error")) => ProviderFailure::InvalidKey,
        (Some(TOO_MANY_REQUESTS), _) | (_, Some("rate_limit_error")) => {
            ProviderFailure::RateLimited
        }
        (Some(SERVICE_UNAVAILABLE | OVERLOADED), _) | (_, Some("overloaded_error")) => {
            ProviderFailure::Overloaded
        }
        _ if kind == rig::ErrorKind::Http => ProviderFailure::Network,
        _ => ProviderFailure::Other,
    }
}

fn is_opencode_quota(report: &rig::ErrorReport) -> bool {
    const QUOTA_CODE: &str = "GoUsageLimitError";

    report.http_status == Some(402)
        || (report.http_status == Some(429)
            && (report.code.as_deref() == Some(QUOTA_CODE)
                || report.provider_response.as_ref().is_some_and(|response| {
                    serde_json::from_str::<serde_json::Value>(&response.body).is_ok_and(|body| {
                        [&body, &body["error"]].iter().any(|envelope| {
                            ["type", "code"].iter().any(|field| {
                                envelope.get(*field).and_then(serde_json::Value::as_str)
                                    == Some(QUOTA_CODE)
                            })
                        })
                    })
                })))
}

fn provider_notice(provider: KadeAgentProvider, error: &rig::ProviderError) -> AgentNotice {
    let name = provider.display_name();
    let report = error.report();
    let failure = if provider == KadeAgentProvider::OpenCodeGo && is_opencode_quota(&report) {
        ProviderFailure::QuotaExhausted
    } else if matches!(error, rig::ProviderError::InvalidAuthentication(_)) {
        ProviderFailure::InvalidKey
    } else {
        classify_provider_failure(report.kind, report.http_status, report.code.as_deref())
    };
    match failure {
        ProviderFailure::InvalidKey => AgentNotice::alert(format!(
            "{name} rejected the request — the saved key looks invalid. Check it in Settings."
        ))
        .with_action(NoticeAction::OpenProviderSettings(provider)),
        ProviderFailure::QuotaExhausted => AgentNotice::alert(
            "OpenCode Go usage limit reached. Check your allowance in OpenCode Console.",
        ),
        ProviderFailure::RateLimited => AgentNotice::alert(format!(
            "Hit {name}'s rate limit — wait a moment and try again."
        )),
        ProviderFailure::Overloaded => AgentNotice::alert(format!(
            "{name} is temporarily overloaded — try again shortly."
        )),
        ProviderFailure::Network => AgentNotice::alert(format!(
            "Couldn't reach {name} — check your connection and try again."
        )),
        ProviderFailure::Other => AgentNotice::alert(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::runtime::message::NoticeTier;

    #[test]
    fn the_missing_key_error_says_where_to_add_one() {
        let error = AgentError::NoModel(KadeAgentProvider::OpenCodeGo);
        assert_eq!(
            error.to_string(),
            "No OpenCode Go API key — add one in Settings → Providers → OpenCode Go."
        );
    }

    #[test]
    fn the_missing_key_message_names_the_provider() {
        assert_eq!(
            missing_key_message(KadeAgentProvider::OpenAi),
            "No OpenAI API key yet — add one to use Agent mode."
        );
    }

    #[test]
    fn errors_display_developer_facing_text() {
        assert_eq!(
            AgentError::Refused("filtered".into()).to_string(),
            "the model ended the turn: filtered"
        );
        assert_eq!(AgentError::Cancelled.to_string(), "cancelled");
        assert_eq!(
            AgentError::IterationLimit(3).to_string(),
            "stopped after 3 steps without a final answer"
        );
        assert_eq!(
            AgentError::AwaitingApproval.to_string(),
            "approve or deny the pending tool calls first"
        );
        assert_eq!(
            AgentError::UnknownApproval(ToolCallId("c1".into())).to_string(),
            "no pending tool call with id c1"
        );
    }

    #[test]
    fn the_missing_key_notice_offers_to_open_settings() {
        let notice = AgentError::NoModel(KadeAgentProvider::Anthropic).notice();
        assert_eq!(notice.tier, NoticeTier::Alert);
        assert_eq!(
            notice.action,
            Some(NoticeAction::OpenProviderSettings(
                KadeAgentProvider::Anthropic
            ))
        );
    }

    #[test]
    fn notices_use_the_tier_for_how_the_turn_ended() {
        assert_eq!(
            AgentError::Cancelled.notice(),
            AgentNotice::soft("Cancelled.")
        );
        for error in [
            AgentError::IterationLimit(10),
            AgentError::Refused("content filter".into()),
            AgentError::AwaitingApproval,
            AgentError::UnknownApproval(ToolCallId("x".into())),
        ] {
            assert_eq!(error.notice().tier, NoticeTier::Notice, "{error}");
        }
        assert!(AgentError::IterationLimit(10)
            .notice()
            .message
            .starts_with("Stopped after 10 steps"));
        assert_eq!(
            AgentError::Refused("content filter".into())
                .notice()
                .message,
            "The model stopped here: content filter"
        );
    }

    #[test]
    fn provider_failures_are_sorted_by_status_and_code() {
        use rig::ErrorKind;
        let classify = classify_provider_failure;
        let response = ErrorKind::ProviderResponse;

        assert_eq!(
            classify(response, Some(401), None),
            ProviderFailure::InvalidKey
        );
        assert_eq!(
            classify(response, Some(403), None),
            ProviderFailure::InvalidKey
        );
        assert_eq!(
            classify(response, None, Some("authentication_error")),
            ProviderFailure::InvalidKey
        );
        assert_eq!(
            classify(response, None, Some("permission_error")),
            ProviderFailure::InvalidKey
        );
        assert_eq!(
            classify(response, Some(429), None),
            ProviderFailure::RateLimited
        );
        assert_eq!(
            classify(response, Some(400), Some("rate_limit_error")),
            ProviderFailure::RateLimited
        );
        assert_eq!(
            classify(response, Some(503), None),
            ProviderFailure::Overloaded
        );
        assert_eq!(
            classify(response, Some(529), None),
            ProviderFailure::Overloaded
        );
        assert_eq!(
            classify(response, Some(200), Some("overloaded_error")),
            ProviderFailure::Overloaded
        );
        assert_eq!(
            classify(ErrorKind::Http, None, None),
            ProviderFailure::Network
        );
        assert_eq!(classify(response, Some(400), None), ProviderFailure::Other);
    }

    #[test]
    fn opencode_quota_is_distinct_from_other_provider_failures() {
        use rig::http_client::{Error, HeaderMap, StatusCode};

        let notice = |provider, status, body: &str| {
            let error = rig::ProviderError::from(Error::InvalidStatusCodeWithDetails {
                status,
                body: body.into(),
                headers: HeaderMap::new(),
            });
            AgentError::Provider(provider, Box::new(error)).notice()
        };
        let go = KadeAgentProvider::OpenCodeGo;
        for (status, body) in [
            (StatusCode::PAYMENT_REQUIRED, "{}"),
            (
                StatusCode::TOO_MANY_REQUESTS,
                r#"{"type":"GoUsageLimitError"}"#,
            ),
            (
                StatusCode::TOO_MANY_REQUESTS,
                r#"{"error":{"type":"GoUsageLimitError"}}"#,
            ),
        ] {
            assert!(notice(go, status, body)
                .message
                .contains("Check your allowance"));
        }
        assert!(notice(go, StatusCode::TOO_MANY_REQUESTS, "{}")
            .message
            .contains("rate limit"));
        assert!(notice(
            KadeAgentProvider::OpenAi,
            StatusCode::TOO_MANY_REQUESTS,
            r#"{"type":"GoUsageLimitError"}"#
        )
        .message
        .contains("rate limit"));
        assert_eq!(
            notice(go, StatusCode::UNAUTHORIZED, "{}").action,
            Some(NoticeAction::OpenProviderSettings(go))
        );
        let transport = rig::ProviderError::Relayed(Box::new(rig::ErrorReport::new(
            rig::ErrorKind::Http,
            "connection reset",
        )));
        assert!(AgentError::Provider(go, Box::new(transport))
            .notice()
            .message
            .contains("Couldn't reach"));
    }

    #[test]
    fn provider_errors_from_rig_get_friendly_notices() {
        use rig::http_client::{Error, HeaderMap, StatusCode};

        let rate_limited = rig::ProviderError::from(Error::InvalidStatusCodeWithDetails {
            status: StatusCode::TOO_MANY_REQUESTS,
            body: "{}".into(),
            headers: HeaderMap::new(),
        });
        assert_eq!(
            AgentError::Provider(KadeAgentProvider::OpenCodeGo, Box::new(rate_limited))
                .notice()
                .message,
            "Hit OpenCode Go's rate limit — wait a moment and try again."
        );

        let unauthorized = rig::ProviderError::from(Error::InvalidStatusCodeWithDetails {
            status: StatusCode::UNAUTHORIZED,
            body: "{}".into(),
            headers: HeaderMap::new(),
        });
        let notice =
            AgentError::Provider(KadeAgentProvider::Anthropic, Box::new(unauthorized)).notice();
        assert_eq!(
            notice.action,
            Some(NoticeAction::OpenProviderSettings(
                KadeAgentProvider::Anthropic
            ))
        );

        let other = rig::ProviderError::Provider("weird".into());
        assert_eq!(
            AgentError::Provider(KadeAgentProvider::Anthropic, Box::new(other))
                .notice()
                .tier,
            NoticeTier::Alert
        );
    }
}
