#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ConnectionInfo {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub enum DatabaseDriverType {
    #[default]
    Postgres,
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
