// Compiled fresh into every tests/e2e_*.rs binary — not every fn is used by
// every spec file.
#![allow(dead_code)]

use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use fantoccini::{Client, ClientBuilder};

/// Owns the spawned `kade` process. Killed on drop, including when a test
/// panics, so a failing assertion never leaves the app running in the
/// background.
pub struct AppProcess(Child);

impl Drop for AppProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Uses `std::process::Command` (not `tokio::process`) so `Drop` can kill the
/// child synchronously even from within a panicking async test.
pub async fn launch(port: u16, home: &Path) -> (AppProcess, Client) {
    launch_with_env(port, home, &[]).await
}

/// `launch`, plus extra environment variables for the app (set after the
/// isolation defaults, so they can override them).
pub async fn launch_with_env(port: u16, home: &Path, env: &[(&str, &str)]) -> (AppProcess, Client) {
    let bin = std::env::var("KADE_BIN")
        .unwrap_or_else(|_| format!("{}/target/debug/kade", env!("CARGO_MANIFEST_DIR")));

    let mut command = Command::new(&bin);
    command
        .env("HOME", home)
        .env("WDIO_EMBEDDED_PORT", port.to_string())
        // Keep runs away from a developer's real setup: no agent API key from
        // the shell, and credentials in a keychain service of their own.
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("OPENCODE_API_KEY")
        .env_remove("OPENAI_API_KEY")
        .env("KADE_CREDENTIAL_SERVICE", "kade-e2e")
        .envs(env.iter().copied());
    let child = command
        .spawn()
        .unwrap_or_else(|e| panic!("failed to launch {bin}: {e}"));

    let guard = AppProcess(child);
    let url = format!("http://127.0.0.1:{port}");
    let deadline = Instant::now() + Duration::from_secs(60);

    loop {
        match ClientBuilder::native().connect(&url).await {
            Ok(client) => return (guard, client),
            Err(e) if Instant::now() < deadline => {
                let _ = e;
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            Err(e) => panic!("could not connect to embedded WebDriver server at {url}: {e}"),
        }
    }
}
