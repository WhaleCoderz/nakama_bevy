# Tools registry

Agents and skills name a tool by its **role**, never by a hard tool name. When the preferred
tool is unavailable, use the alternative and say so in the report. Each tool was accepted
explicitly by the maintainer. Everything except the issue tracker is installed on the
maintainer's machine only and is not a project requirement: contributors use the alternatives.

| Role | Preferred tool | Alternative (if unavailable) | Status | Last reviewed |
|------|----------------|------------------------------|--------|---------------|
| code-navigation | CodeGraph MCP `codegraph_explore` (index in `.codegraph/`, refresh with `codegraph sync`) | rust-analyzer LSP, then grep and Read | active | 2026-11-27 |
| rust-diagnostics | rust-analyzer LSP plugin `rust-analyzer-lsp` (needs the `rust-analyzer` and `rust-src` packages) | `cargo check --workspace` / `cargo clippy --workspace --all-targets` | active | 2026-11-27 |
| library-docs | Context7 plugin `context7` (hosted; queries leave the machine, never send secrets) | crate source in `~/.cargo/registry/src/*/<crate>-<version>/`, then docs.rs | active | 2026-11-27 |
| upstream-sources | `gh api repos/heroiclabs/<repo>/contents/<path>` and `gh search code --repo heroiclabs/<repo> <query>` (public repos) | web fetch of `raw.githubusercontent.com/heroiclabs/<repo>/master/<path>` | active | 2026-11-27 |
| bevy-runtime-inspection | bevy_brp MCP (`bevy_brp_mcp` 0.23.0, which supports Bevy 0.20) | example logs and headless `App` tests like `crates/bevy_nakama/tests/plugin.rs` | planned: needs an example with Bevy's `RemotePlugin` (phase 3) | 2026-11-27 |
| test-runner | cargo-nextest: `cargo nextest run --workspace` | `cargo test --workspace`. Doctests always run with `cargo test --workspace --doc`, because nextest skips them | active | 2026-11-27 |
| supply-chain | cargo-deny: `cargo deny check` | CI only; report it as not run locally | active | 2026-11-27 |
| coverage | cargo-llvm-cov, through `cargo xtask coverage`. Without rustup's `llvm-tools-preview` component, point it at the system LLVM: `LLVM_COV=/usr/bin/llvm-cov LLVM_PROFDATA=/usr/bin/llvm-profdata` | CI only; report it as not run locally | active | 2026-12-03 |
| proto-check | buf: `buf lint proto/`, and `buf breaking` when bumping the Nakama server version | `cargo xtask codegen`, then `git diff` on `src/generated/` | active | 2026-11-27 |
| ci-replay | act: `act -j <job>` (Android and service-container jobs replay poorly) | push the branch with the maintainer's go-ahead, then read CI | active | 2026-11-27 |
| api-compat | cargo-semver-checks: `cargo semver-checks --workspace` | review the public API diff by hand | planned: useful after the first crates.io release | 2026-11-27 |
| mobile-build | Android: rustup targets `aarch64-linux-android` and `x86_64-linux-android`, `cargo-ndk` 4, an Android SDK with an NDK, a JDK from 17 to 21 for Gradle (`JAVA_HOME`), and an emulator AVD. Commands are in `examples/mobile/README.md`. iOS needs macOS and Xcode | Android: CI `mobile-android`. iOS: CI `mobile-ios` only, with no local alternative on Linux. Report either as *CI-pending* until its result is known | active | 2026-12-03 |
| issue-tracker | GitHub Issues, human-gated: the maintainer files and closes from the orchestrator's drafts | `gh issue ...` once `gh repo view WhaleCoderz/nakama_bevy` succeeds | active (human-gated) | 2026-11-27 |
