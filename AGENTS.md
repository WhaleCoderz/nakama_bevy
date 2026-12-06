# AGENTS.md

## Purpose

An unofficial, community Nakama client for Bevy, ported from `heroiclabs/nakama-cpp`. It targets Nakama server 3.42.0 and aims to cover every client REST endpoint and realtime message.

- Spec: `docs/superpowers/specs/2026-11-26-nakama-bevy-design.md`
- Current plan: `docs/superpowers/plans/2026-11-26-foundation-and-session.md`
- Progress: `PARITY.md`

## Layout

- `crates/nakama-client/`: the core client. No Bevy dependency. Endpoints live in `src/client/`, generated code in `src/generated/`.
- `crates/bevy_nakama/`: the Bevy plugin. Generic bridge from client futures to entity events. No per-endpoint code.
- `xtask/`: `codegen`, `itest`, `parity`, `coverage`, `commits`, `package`.
- `proto/`: pinned protos and REST swagger. Do not edit.
- `tests/server/`: Docker test server for integration tests.

## Commands

Run from the repository root.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
cargo xtask itest        # ignored integration tests + 3 examples; needs Docker
cargo xtask codegen      # regenerate src/generated/
cargo xtask parity       # PARITY.md must match the protos
cargo deny check         # CI-enforced
cargo xtask coverage     # CI-enforced; starts the test server, then runs cargo llvm-cov (>= 80% lines, excluding src/generated/ and xtask/)
cargo xtask commits <base>   # lint commit subjects in <base>..HEAD, e.g. `main`; CI-enforced on PRs
cargo xtask package      # CI-enforced; packages and verifies both crates, and fails if a package lacks its README, licenses or NOTICE, or a README link does not start with `/`. Add --allow-dirty with uncommitted changes
```

The mobile example in `examples/mobile/` is excluded from the workspace, so it has its own checks:

```sh
cargo fmt --manifest-path examples/mobile/Cargo.toml --check
cargo clippy --manifest-path examples/mobile/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path examples/mobile/Cargo.toml
cargo deny --manifest-path examples/mobile/Cargo.toml check
```

Android and iOS builds follow `examples/mobile/README.md`. Android needs `cargo-ndk` 4, the Android NDK, and a JDK from 17 to 21. CI builds iOS; a local iOS build needs macOS.

## Rules

- Everything public is in English: code, comments, docs, commits, PR and issue text.
- Conventional commits: `feat|fix|refactor|docs|test|chore|perf|ci: <description>`.
- `edition = "2024"`, `rust-version = "1.97.1"`, license `MIT OR Apache-2.0`.
- `nakama-client` must not depend on Bevy. `bevy_nakama` has no per-endpoint code.
- Bevy `0.20` with `default-features = false`. Nakama server `3.42.0`.
- TLS is rustls `0.23` with `ring` and `webpki-roots`. `aws-lc-rs` and `aws-lc-sys` are banned. Use reqwest with `default-features = false`. rustls must match reqwest's major version.
- Method parameters follow the full 3.42 proto fields, not nakama-cpp's narrower signatures.
- Files: 200-400 lines typical, 800 max. Functions under 50 lines. No `unsafe`.
- Write the test first. Coverage is at least 80% of lines, excluding `src/generated/` and `xtask/`.
- Tokens never appear in `Debug` output or logs. Never commit real credentials or store receipts.

## Definition of done

Every command in Commands passes, the mobile example's checks included, and `PARITY.md` is updated. CI's `mobile-android` and `mobile-ios` jobs pass on the branch head.

## Porting endpoints

Follow `.claude/skills/port-nakama-method/SKILL.md`.

## Boundaries

- Never edit `crates/nakama-client/src/generated/`. Run `cargo xtask codegen`.
- Never publish to crates.io or push to a remote without the maintainer's explicit go-ahead.
- Never commit credentials, tokens or receipts.
- Docker: touch only the `tests/server` compose project. `cargo xtask itest` and `cargo xtask coverage` tear it down with `down -v` by design. Never stop, remove or prune any other container, image or volume.
- Integration tests never make the server call a real store (Apple, Google, Huawei, Facebook Instant). Use the test server's fake providers in `tests/server/iap.go`.
- Security-sensitive findings stay private until the maintainer decides how to disclose them (see `SECURITY.md`). This covers a possible vulnerability in the Nakama server or a dependency, and a way to misuse this client. Write them only to the git-ignored `.superpowers/security/<date>-<slug>/`, never to code, rustdoc, tests, commit messages, PRs, issues or `docs/`. A public fix may describe what it changes, not how the problem could be exploited. Read that folder only when your dispatch points you to it.
