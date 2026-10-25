//! Checking the connection form before it's tested or saved.

use crate::db::connection::ConnectionInfo;

/// What the form's fields say, as typed.
pub struct ConnectionInputs<'a> {
    pub host: &'a str,
    pub port: &'a str,
    pub database: &'a str,
    pub username: &'a str,
    pub password: &'a str,
}

/// The connection the inputs describe, or the error to show when a
/// required field is empty or the port isn't a number.
pub(super) fn validate(inputs: &ConnectionInputs<'_>) -> Result<ConnectionInfo, String> {
    if let Some(message) = missing_connection_fields(inputs.host, inputs.username, inputs.password)
    {
        return Err(message);
    }
    if let Some(message) = invalid_port_message(inputs.port) {
        return Err(message);
    }
    Ok(connection_info_from_inputs(
        inputs.host,
        inputs.port,
        inputs.username,
        inputs.password.to_string(),
        inputs.database,
    ))
}

pub(super) fn connection_info_from_inputs(
    host: &str,
    port: &str,
    username: &str,
    password: String,
    database: &str,
) -> ConnectionInfo {
    ConnectionInfo {
        host: host.trim().to_string(),
        port: port.trim().parse().unwrap_or(5432),
        username: username.trim().to_string(),
        password,
        credential_id: String::new(),
        database: database.trim().to_string(),
    }
}

pub(super) fn missing_connection_fields(
    host: &str,
    username: &str,
    password: &str,
) -> Option<String> {
    let mut missing = Vec::new();
    if host.trim().is_empty() {
        missing.push("Host");
    }
    if username.trim().is_empty() {
        missing.push("Username");
    }
    if password.is_empty() {
        missing.push("Password");
    }

    match missing.as_slice() {
        [] => None,
        [field] => Some(format!("Missing required field: {field}")),
        fields => Some(format!("Missing required fields: {}", fields.join(", "))),
    }
}

/// A non-empty port must parse as a `u16`; an empty port means "use the default".
pub(super) fn invalid_port_message(port: &str) -> Option<String> {
    let port = port.trim();
    if port.is_empty() || port.parse::<u16>().is_ok() {
        None
    } else {
        Some(format!(
            "Invalid port \"{port}\": must be a number between 0 and 65535"
        ))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn trims_host_username_port_and_database() {
        let info = connection_info_from_inputs(
            "  localhost  ",
            " 5433 ",
            "  postgres ",
            "password".to_string(),
            "  orders_db  ",
        );

        assert_eq!(info.host, "localhost");
        assert_eq!(info.port, 5433);
        assert_eq!(info.username, "postgres");
        assert_eq!(info.password, "password");
        assert_eq!(info.database, "orders_db");
    }

    #[test]
    fn does_not_trim_password() {
        let info = connection_info_from_inputs(
            "localhost",
            "5432",
            "postgres",
            "  secret  ".to_string(),
            "",
        );

        assert_eq!(info.password, "  secret  ");
    }

    #[test]
    fn valid_port_passthrough() {
        let info = connection_info_from_inputs(
            "localhost",
            "5433",
            "postgres",
            "password".to_string(),
            "",
        );

        assert_eq!(info.port, 5433);
    }

    #[test]
    fn non_numeric_port_defaults_to_5432() {
        let info =
            connection_info_from_inputs("localhost", "abc", "postgres", "password".to_string(), "");

        assert_eq!(info.port, 5432);
    }

    #[test]
    fn empty_or_whitespace_port_defaults_to_5432() {
        let empty =
            connection_info_from_inputs("localhost", "", "postgres", "password".to_string(), "");
        assert_eq!(empty.port, 5432);

        let whitespace =
            connection_info_from_inputs("localhost", "   ", "postgres", "password".to_string(), "");
        assert_eq!(whitespace.port, 5432);
    }

    #[test]
    fn out_of_range_port_defaults_to_5432() {
        let info = connection_info_from_inputs(
            "localhost",
            "99999",
            "postgres",
            "password".to_string(),
            "",
        );

        assert_eq!(info.port, 5432);
    }

    #[test]
    fn invalid_port_message_rejects_unparseable_ports() {
        for port in ["abc", "99999", "65536", "1.5", " 99999 "] {
            assert!(invalid_port_message(port).is_some(), "{port}");
        }
        assert!(invalid_port_message("99999").unwrap().contains("\"99999\""));
    }

    #[test]
    fn invalid_port_message_accepts_valid_or_empty_ports() {
        for port in ["5433", " 5433 ", "65535", "", "   "] {
            assert_eq!(invalid_port_message(port), None, "{port}");
        }
    }

    #[test]
    fn missing_connection_fields_all_empty() {
        assert_eq!(
            missing_connection_fields("", "", ""),
            Some("Missing required fields: Host, Username, Password".to_string())
        );
    }

    #[test]
    fn missing_connection_fields_host_filled_only() {
        assert_eq!(
            missing_connection_fields("localhost", "", ""),
            Some("Missing required fields: Username, Password".to_string())
        );
    }

    #[test]
    fn missing_connection_fields_trims_host_and_username() {
        assert_eq!(
            missing_connection_fields("   ", "   ", "password"),
            Some("Missing required fields: Host, Username".to_string())
        );
    }

    #[test]
    fn missing_connection_fields_does_not_trim_password() {
        assert_eq!(
            missing_connection_fields("localhost", "postgres", "  "),
            None
        );
    }

    #[test]
    fn missing_connection_fields_one_missing() {
        assert_eq!(
            missing_connection_fields("localhost", "postgres", ""),
            Some("Missing required field: Password".to_string())
        );
    }

    #[test]
    fn missing_connection_fields_all_filled() {
        assert_eq!(
            missing_connection_fields("localhost", "postgres", "secret"),
            None
        );
    }

    fn inputs<'a>(host: &'a str, port: &'a str, password: &'a str) -> ConnectionInputs<'a> {
        ConnectionInputs {
            host,
            port,
            database: " shop ",
            username: "kade",
            password,
        }
    }

    #[test]
    fn missing_fields_are_reported_before_the_port() {
        assert_eq!(
            validate(&inputs("", "abc", "")).unwrap_err(),
            "Missing required fields: Host, Password"
        );
        assert!(validate(&inputs("db", "abc", "pw"))
            .unwrap_err()
            .starts_with("Invalid port"));
    }

    #[test]
    fn valid_inputs_become_a_trimmed_connection() {
        let info = validate(&inputs(" db ", "", "pw")).unwrap();
        assert_eq!(info.host, "db");
        assert_eq!(info.port, 5432);
        assert_eq!(info.database, "shop");
        assert_eq!(info.password, "pw");
    }
}
