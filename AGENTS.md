# AGENTS.md

## Purpose

An unofficial, community Nakama client for Bevy, ported from `heroiclabs/nakama-cpp`. It targets Nakama server 3.42.0 and aims to cover every client REST endpoint and realtime message.

- Spec: `docs/superpowers/specs/2026-11-26-nakama-bevy-design.md`
- Current plan: `docs/superpowers/plans/2026-11-26-foundation-and-session.md`
- Progress: `PARITY.md`

## Layout

- `crates/nakama-client/`: the core client. No Bevy dependency. Endpoints live in `src/client/`, generated code in `src/generated/`.
- `crates/bevy_nakama/`: the Bevy plugin. Generic bridge from client futures to entity events. No per-endpoint code.
- `xtask/`: `codegen`, `itest`, `parity`, `coverage`, `commits`.
- `proto/`: pinned protos and REST swagger. Do not edit.
- `tests/server/`: Docker test server for integration tests.

## Commands

Run from the repository root.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
cargo xtask itest        # ignored integration tests + login example; needs Docker
cargo xtask codegen      # regenerate src/generated/
cargo xtask parity       # PARITY.md must match the protos
cargo deny check         # CI-enforced
cargo xtask coverage     # CI-enforced; starts the test server, then runs cargo llvm-cov (>= 80% lines, excluding src/generated/ and xtask/)
cargo xtask commits <base>   # lint commit subjects in <base>..HEAD, e.g. `main`; CI-enforced on PRs
```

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

Every command in Commands passes, and `PARITY.md` is updated.

## Porting endpoints

Follow `.claude/skills/port-nakama-method/SKILL.md`.

## Boundaries

- Never edit `crates/nakama-client/src/generated/`. Run `cargo xtask codegen`.
- Never publish to crates.io or push to a remote without the maintainer's explicit go-ahead.
- Never commit credentials, tokens or receipts.
