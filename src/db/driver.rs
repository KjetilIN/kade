use strum::EnumString;
use strum::IntoStaticStr;
use strum::VariantArray;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ConnectionInfo {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    VariantArray,
    IntoStaticStr,
    EnumString,
)]
#[strum(ascii_case_insensitive)]
pub enum DatabaseDriverType {
    #[default]
    #[strum(serialize = "PostGres")]
    Postgres,
}

impl DatabaseDriverType {
    /// Every variant, in declaration order.
    pub const ALL: &'static [Self] = Self::VARIANTS;

    pub fn as_str(&self) -> &'static str {
        self.into()
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SqlDriver {
    driver_type: DatabaseDriverType,
    connection_info: ConnectionInfo,
}

impl SqlDriver {
    pub fn new(driver_type: DatabaseDriverType, connection_info: ConnectionInfo) -> Self {
        Self {
            driver_type,
            connection_info,
        }
    }
}
