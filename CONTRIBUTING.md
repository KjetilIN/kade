# Contributing

Thanks for contributing to `kade`.

## Getting started

1. Fork the repository
2. Create a branch for your change
3. Make your change small and focused
4. Run checks before opening a PR:
   ```bash
   cargo fmt --check
   cargo clippy --all-targets --all-features -- -D warnings
   cargo test
   ```
5. Open a pull request with a clear summary of what changed and why

## Scope

The goal of this project is a customizable Rust SQL client with AI features. Please keep contributions aligned with that goal.
