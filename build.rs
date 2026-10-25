//! Compiles `tailwind.css` into `assets/tailwind.css` with the project's own
//! Tailwind CLI (from `node_modules`), so every `cargo`/`dx` build — serve,
//! bundle, tests, CI — ships fresh CSS without a manual `npm run build:css`.

use std::path::Path;
use std::process::Command;

fn main() {
    // Tailwind scans `src` for class names, so any change there can affect the output.
    println!("cargo:rerun-if-changed=tailwind.css");
    println!("cargo:rerun-if-changed=assets/fonts.css");
    println!("cargo:rerun-if-changed=src");

    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR");
    let manifest_dir = Path::new(&manifest_dir);

    let binary = if cfg!(windows) {
        "node_modules/.bin/tailwindcss.cmd"
    } else {
        "node_modules/.bin/tailwindcss"
    };
    let binary = manifest_dir.join(binary);
    // The crates.io package has no node_modules but ships a prebuilt
    // assets/tailwind.css; use it as-is (cargo publish also forbids build
    // scripts writing into the source directory).
    if !binary.exists() && manifest_dir.join("assets/tailwind.css").exists() {
        println!("cargo:warning=Tailwind CLI not found; using the prebuilt assets/tailwind.css");
        return;
    }
    assert!(
        binary.exists(),
        "Tailwind CLI not found at {}. Run `npm install` first.",
        binary.display()
    );

    let output = Command::new(&binary)
        .current_dir(manifest_dir)
        .args([
            "-i",
            "tailwind.css",
            "-o",
            "assets/tailwind.css",
            "--minify",
        ])
        .output()
        .expect("failed to run the Tailwind CLI");

    assert!(
        output.status.success(),
        "Tailwind CSS build failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
