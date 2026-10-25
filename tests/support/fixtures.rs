//! JSON schema verified against `src/state/project.rs`/`src/db/driver.rs`/`src/db/connection.rs`
//! (`ProjectStateManager`/`SqlDriver`), not guessed.

// Compiled fresh into every tests/e2e_*.rs binary — not every fn is used by
// every spec file.
#![allow(dead_code)]

use std::fs;

use serde_json::json;
use tempfile::TempDir;

/// Dropping this deletes the temp directory.
pub struct Home(TempDir);

impl Home {
    pub fn path(&self) -> &std::path::Path {
        self.0.path()
    }
}

fn env_or(var: &str, default: &str) -> String {
    std::env::var(var).unwrap_or_else(|_| default.to_string())
}

/// `E2E Unreachable Project` uses the reserved-invalid `nonexistent.invalid`
/// host so DNS fails almost instantly instead of hanging on a TCP timeout.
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

    seed_model_cache(&kade_dir);
    Home(dir)
}

/// The placeholder keys E2E runs pass as `ANTHROPIC_API_KEY` /
/// `OPENCODE_API_KEY`.
pub const ANTHROPIC_PLACEHOLDER_KEY: &str = "sk-ant-e2e-placeholder";
pub const OPENCODE_PLACEHOLDER_KEY: &str = "sk-opencode-e2e-placeholder";

/// A model only OpenCode Go's (seeded) live list has, not the catalog.
pub const GO_LIVE_ONLY_MODEL: &str = "e2e-live-only";

/// Same FNV-1a fingerprint as `agent::models::cache::key_fingerprint`.
fn key_fingerprint(api_key: &str) -> String {
    let hash = api_key
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        });
    format!("{hash:016x}")
}

/// A fresh model cache for the placeholder keys, so the app never fetches
/// model lists over the network during E2E runs. Anthropic's is its
/// catalog; Go's is its catalog plus [`GO_LIVE_ONLY_MODEL`].
fn seed_model_cache(kade_dir: &std::path::Path) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock before 1970")
        .as_secs();
    let models = |ids: &[(&str, &str)]| -> Vec<serde_json::Value> {
        ids.iter()
            .map(|(id, wire)| json!({ "id": id, "wire": wire }))
            .collect()
    };
    let cache = json!({
        "providers": {
            "anthropic": {
                "fetched_at": now,
                "key_fingerprint": key_fingerprint(ANTHROPIC_PLACEHOLDER_KEY),
                "models": models(&[
                    ("claude-sonnet-4-5", "Anthropic"),
                    ("claude-opus-4-5", "Anthropic"),
                    ("claude-haiku-4-5", "Anthropic"),
                ]),
            },
            "opencode-go": {
                "fetched_at": now,
                "key_fingerprint": key_fingerprint(OPENCODE_PLACEHOLDER_KEY),
                "models": models(&[
                    ("kimi-k3", "OpenAiChat"),
                    ("kimi-k2.7-code", "OpenAiChat"),
                    ("glm-5.3", "OpenAiChat"),
                    ("glm-5.3-flash", "OpenAiChat"),
                    ("deepseek-v4-pro", "OpenAiChat"),
                    ("deepseek-v4.1-flash", "OpenAiChat"),
                    ("mimo-v2.6-pro", "OpenAiChat"),
                    ("minimax-m3", "Anthropic"),
                    ("qwen3.8-max", "Anthropic"),
                    ("qwen3.8-flash", "Anthropic"),
                    (GO_LIVE_ONLY_MODEL, "OpenAiChat"),
                ]),
            },
        }
    });
    fs::write(
        kade_dir.join("model-cache.json"),
        serde_json::to_string_pretty(&cache).expect("failed to serialize the model cache"),
    )
    .expect("failed to write model-cache.json");
}

/// Writes `settings` as `~/.kade/settings.json`.
pub fn write_settings(home: &Home, settings: &serde_json::Value) {
    fs::write(
        home.path().join(".kade/settings.json"),
        serde_json::to_string_pretty(settings).expect("failed to serialize settings"),
    )
    .expect("failed to write settings.json");
}
