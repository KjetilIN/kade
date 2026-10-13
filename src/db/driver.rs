use sqlx::PgPool;
use strum::EnumString;
use strum::IntoStaticStr;
use strum::VariantArray;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ConnectionInfo {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub database: String,
}

impl ConnectionInfo {
    fn connection_string(&self, driver: DatabaseDriverType) -> Result<String, sqlx::Error> {
        let mut url = url::Url::parse(&format!("{}://localhost", driver.scheme()))
            .map_err(|error| sqlx::Error::Configuration(Box::new(error)))?;
        url.set_host(Some(&self.host))
            .map_err(|error| sqlx::Error::Configuration(Box::new(error)))?;
        url.set_port(Some(self.port))
            .map_err(|()| sqlx::Error::InvalidArgument("invalid database port".to_string()))?;
        url.set_username(&self.username)
            .map_err(|()| sqlx::Error::InvalidArgument("invalid database username".to_string()))?;
        url.set_password(Some(&self.password))
            .map_err(|()| sqlx::Error::InvalidArgument("invalid database password".to_string()))?;
        if !self.database.is_empty() {
            url.set_path(&format!("/{}", self.database));
        }

        Ok(url.to_string())
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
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
    pub const ALL: &'static [Self] = Self::VARIANTS;

    pub fn as_str(self) -> &'static str {
        self.into()
    }

    const fn scheme(self) -> &'static str {
        match self {
            Self::Postgres => "postgres",
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SqlDriver {
    #[serde(skip)]
    connection_pool: Option<PgPool>,
    driver_type: DatabaseDriverType,
    connection_info: ConnectionInfo,
}

impl PartialEq for SqlDriver {
    fn eq(&self, other: &Self) -> bool {
        self.driver_type == other.driver_type && self.connection_info == other.connection_info
    }
}

impl SqlDriver {
    pub async fn new(
        driver_type: DatabaseDriverType,
        connection_info: ConnectionInfo,
    ) -> Result<Self, sqlx::Error> {
        let mut driver = Self {
            connection_pool: None,
            driver_type,
            connection_info,
        };
        driver.connect().await?;
        Ok(driver)
    }

    pub fn is_connected(&self) -> bool {
        self.connection_pool
            .as_ref()
            .is_some_and(|pool| !pool.is_closed())
    }

    pub fn database_name(&self) -> &str {
        &self.connection_info.database
    }

    pub async fn connect(&mut self) -> Result<(), sqlx::Error> {
        if self.is_connected() {
            return Ok(());
        }

        let connection_string = self.connection_info.connection_string(self.driver_type)?;
        self.connection_pool = Some(PgPool::connect(&connection_string).await?);
        Ok(())
    }

    pub async fn query(
        &mut self,
        statement: &str,
    ) -> Result<Vec<sqlx::postgres::PgRow>, sqlx::Error> {
        self.connect().await?;
        let pool = self
            .connection_pool
            .as_ref()
            .ok_or(sqlx::Error::PoolClosed)?;

        sqlx::query(sqlx::AssertSqlSafe(statement.to_owned()))
            .fetch_all(pool)
            .await
    }

    pub async fn fetch_schema(&mut self) -> Result<super::schema::SchemaSnapshot, sqlx::Error> {
        self.connect().await?;
        let pool = self
            .connection_pool
            .as_ref()
            .ok_or(sqlx::Error::PoolClosed)?;
        super::schema::fetch_schema(pool).await
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn scheme_returns_postgres_for_postgres_variant() {
        assert_eq!(DatabaseDriverType::Postgres.scheme(), "postgres");
    }

    #[test]
    fn connection_string_includes_database_path_when_set() {
        let info = ConnectionInfo {
            host: "localhost".to_string(),
            port: 5432,
            username: "postgres".to_string(),
            password: "password".to_string(),
            database: "orders_db".to_string(),
        };

        let connection_string = info
            .connection_string(DatabaseDriverType::Postgres)
            .unwrap();
        assert!(connection_string.ends_with("/orders_db"));
    }

    #[test]
    fn connection_string_omits_path_when_database_empty() {
        let info = ConnectionInfo {
            host: "localhost".to_string(),
            port: 5432,
            username: "postgres".to_string(),
            password: "password".to_string(),
            database: String::new(),
        };

        let connection_string = info
            .connection_string(DatabaseDriverType::Postgres)
            .unwrap();
        assert!(connection_string.ends_with(":5432"));
    }

    #[test]
    fn as_str_returns_postgres_label() {
        // `#[strum(serialize = "PostGres")]` drives `IntoStaticStr`,
        // which `as_str` delegates to.
        assert_eq!(DatabaseDriverType::Postgres.as_str(), "PostGres");
    }

    #[test]
    fn every_variant_has_scheme_and_str() {
        // Guards exhaustiveness: if a variant is added without a scheme
        // mapping, `scheme` won't compile; this additionally pins that
        // ALL is non-empty and every mapping is non-empty.
        assert!(!DatabaseDriverType::ALL.is_empty());
        for variant in DatabaseDriverType::ALL {
            assert!(!variant.scheme().is_empty());
            assert!(!variant.as_str().is_empty());
        }
    }

    #[test]
    fn all_matches_variants_in_declaration_order() {
        assert_eq!(DatabaseDriverType::ALL, &[DatabaseDriverType::Postgres]);
    }
}
