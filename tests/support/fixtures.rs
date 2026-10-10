//! Seeds an isolated `$HOME` with the two e2e fixture projects, mirroring
//! what `wdio.conf.ts` seeds for the (still-TypeScript) screenshot harness.
//! Schema verified against `src/state/project.rs` / `src/db/driver.rs`
//! (`ProjectStateManager { id_to_state }`, `SqlDriver { driver_type,
//! connection_info }`, `DatabaseDriverType::Postgres` serializing as the
//! plain string `"Postgres"`).

use std::fs;

use serde_json::json;
use tempfile::TempDir;

/// A fresh, isolated `$HOME` seeded with `.kade/projects.json`. Dropping this
/// deletes the temp directory.
pub struct Home(TempDir);

impl Home {
    pub fn path(&self) -> &std::path::Path {
        self.0.path()
    }
}

fn env_or(var: &str, default: &str) -> String {
    std::env::var(var).unwrap_or_else(|_| default.to_string())
}

/// Create a fresh temp `$HOME` with the two seeded fixture projects:
/// `E2E Connected Project` (a real Postgres, configurable via
/// `TEST_DB_HOST`/`PORT`/`USER`/`PASSWORD`/`NAME`) and `E2E Unreachable
/// Project` (points at the reserved-invalid `nonexistent.invalid` host, which
/// fails DNS resolution almost instantly instead of hanging on a TCP
/// timeout).
pub fn seeded_home() -> Home {
    let dir = tempfile::Builder::new()
        .prefix("kade-e2e-home-")
        .tempdir()
        .expect("failed to create temp $HOME");

    let kade_dir = dir.path().join(".kade");
    fs::create_dir_all(&kade_dir).expect("failed to create .kade dir");

    let host = env_or("TEST_DB_HOST", "127.0.0.1");
    let port: u16 = env_or("TEST_DB_PORT", "5432")
        .parse()
        .expect("TEST_DB_PORT must be a u16");
    let username = env_or("TEST_DB_USER", "kade");
    let password = env_or("TEST_DB_PASSWORD", "kade_dev_password");
    let database = env_or("TEST_DB_NAME", "kade");

    let projects = json!({
        "id_to_state": {
            "kade-e2e-connected": {
                "id": "kade-e2e-connected",
                "name": "E2E Connected Project",
                "description": "Seeded by the Rust E2E suite",
                "driver": {
                    "driver_type": "Postgres",
                    "connection_info": {
                        "host": host,
                        "port": port,
                        "username": username,
                        "password": password,
                        "database": database,
                    }
                }
            },
            "kade-e2e-unreachable": {
                "id": "kade-e2e-unreachable",
                "name": "E2E Unreachable Project",
                "description": "Seeded by the Rust E2E suite",
                "driver": {
                    "driver_type": "Postgres",
                    "connection_info": {
                        "host": "nonexistent.invalid",
                        "port": 5432,
                        "username": "kade",
                        "password": "wrong",
                        "database": "",
                    }
                }
            }
        }
    });

    fs::write(
        kade_dir.join("projects.json"),
        serde_json::to_string_pretty(&projects).expect("failed to serialize fixture projects"),
    )
    .expect("failed to write projects.json");

    Home(dir)
}
