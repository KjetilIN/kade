//! Launches and tears down the `kade` desktop binary (built with
//! `--features e2e-testing`) for one e2e test file, and connects a
//! `fantoccini` client to its embedded WebDriver server.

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

/// Launches `kade` with `HOME` pointed at the given (already-seeded) isolated
/// directory and the embedded WebDriver server bound to `port`, then
/// retries connecting a WebDriver session until the server is ready.
///
/// Uses `std::process::Command` rather than `tokio::process` so `Drop` can
/// kill the child synchronously even when called from within a panicking
/// async test.
pub async fn launch(port: u16, home: &Path) -> (AppProcess, Client) {
    let bin = std::env::var("KADE_BIN")
        .unwrap_or_else(|_| format!("{}/target/debug/kade", env!("CARGO_MANIFEST_DIR")));

    let child = Command::new(&bin)
        .env("HOME", home)
        .env("WDIO_EMBEDDED_PORT", port.to_string())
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
