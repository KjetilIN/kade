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
   UI changes should also pass the end-to-end suite, which runs locally rather than in CI (see `AGENTS.md`):
   ```bash
   ./scripts/run-e2e.sh
   ```
5. Open a pull request with a clear summary of what changed and why

Please follow the [Code of Conduct](CODE_OF_CONDUCT.md). Report security problems privately as described in [SECURITY.md](SECURITY.md), not in a public issue.

## Issue voting

Add a 👍 reaction to issues you want prioritized. The maintainer uses these reactions to help prioritize the backlog. You can browse [open issues sorted by thumbs-up count](https://github.com/KjetilIN/kade/issues?q=is%3Aissue%20is%3Aopen%20sort%3Areactions-%2B1-desc).

## Releases

Releases are cut by the maintainer with two manual workflows that only @KjetilIN can run:

- **Update changelog** regenerates the `[Unreleased]` section of `CHANGELOG.md` from merged PRs and opens a PR.
- **Bump version** takes a version, bumps `Cargo.toml`/`Cargo.lock`, moves `[Unreleased]` under it and opens a release PR.

Both use `scripts/changelog.sh` and `scripts/bump-version.sh`, which you can also run locally (they need [git-cliff](https://git-cliff.org/)). PR titles become changelog lines, so start them with a verb such as Add, Fix or Remove.

### Installer signing options

Reviewed December 2026.

- **SignPath Foundation (Windows)** offers free code signing for approved open-source projects. Its terms require an OSI-approved license and a build that can be traced to public source. Kade's repository is currently private. Revisit eligibility after the repository goes public. The Foundation program does not provide Apple Developer ID signing or notarization. [SignPath Foundation terms](https://signpath.org/terms)
- **Microsoft Artifact Signing (Windows)** offers publicly trusted signing on its Basic plan at US$9.99 per month. Public Trust requires identity validation. Microsoft lists Norway among the supported countries for organizations and limits individual validation to the US and Canada. Consider this if SignPath is unavailable and the publisher meets Microsoft's requirements. [Eligibility](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart) · [Pricing](https://learn.microsoft.com/en-us/azure/trusted-signing/how-to-change-sku)
- **Apple Developer ID (macOS)** is the route for signing and notarizing downloads distributed outside the Mac App Store. Budget US$99 per year for Apple Developer Program membership if Kade ships macOS installers. Fee waivers are available to qualifying nonprofits, educational institutions, and government entities. [Enrollment](https://developer.apple.com/help/account/membership/program-enrollment) · [Fee waivers](https://developer.apple.com/help/account/membership/fee-waivers) · [Notarization](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution)

## Scope

The goal of this project is a customizable Rust SQL client with AI features. Please keep contributions aligned with that goal.
