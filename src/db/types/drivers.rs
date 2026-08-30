#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum DatabaseDriverType {
    Postgres,
}

impl Default for DatabaseDriverType {
    fn default() -> Self {
        Self::Postgres
    }
}
