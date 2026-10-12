use dioxus::prelude::*;

use super::status::ConnectionStatus;

pub(super) fn handle_project_name_input(mut project_name: Signal<String>, event: &FormEvent) {
    project_name.set(event.value());
}

pub(super) fn handle_host_input(
    mut host: Signal<String>,
    mut connection_status: Signal<ConnectionStatus>,
    event: &FormEvent,
) {
    host.set(event.value());
    connection_status.set(ConnectionStatus::NotTested);
}

pub(super) fn handle_port_input(
    mut port: Signal<String>,
    mut connection_status: Signal<ConnectionStatus>,
    event: &FormEvent,
) {
    port.set(event.value());
    connection_status.set(ConnectionStatus::NotTested);
}

pub(super) fn handle_database_input(
    mut database: Signal<String>,
    mut connection_status: Signal<ConnectionStatus>,
    event: &FormEvent,
) {
    database.set(event.value());
    connection_status.set(ConnectionStatus::NotTested);
}

pub(super) fn handle_username_input(
    mut username: Signal<String>,
    mut connection_status: Signal<ConnectionStatus>,
    event: &FormEvent,
) {
    username.set(event.value());
    connection_status.set(ConnectionStatus::NotTested);
}

pub(super) fn handle_password_input(
    mut password: Signal<String>,
    mut connection_status: Signal<ConnectionStatus>,
    event: &FormEvent,
) {
    password.set(event.value());
    connection_status.set(ConnectionStatus::NotTested);
}
