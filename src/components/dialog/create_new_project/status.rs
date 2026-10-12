#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ConnectionStatus {
    NotTested,
    Connecting,
    Connected,
    Failed,
}

impl ConnectionStatus {
    pub(super) const fn dot_style(self) -> &'static str {
        match self {
            Self::NotTested => "display: inline-block; width: 0.625rem; height: 0.625rem; border-radius: 9999px; background-color: #6b7280;",
            Self::Connecting => "display: inline-block; width: 0.625rem; height: 0.625rem; border-radius: 9999px; background-color: #eab308;",
            Self::Connected => "display: inline-block; width: 0.625rem; height: 0.625rem; border-radius: 9999px; background-color: #22c55e;",
            Self::Failed => "display: inline-block; width: 0.625rem; height: 0.625rem; border-radius: 9999px; background-color: #ef4444;",
        }
    }

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::NotTested => "Not tested",
            Self::Connecting => "Connecting...",
            Self::Connected => "Connected",
            Self::Failed => "Connection failed",
        }
    }
}
