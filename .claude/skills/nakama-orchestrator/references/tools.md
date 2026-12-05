# Tools registry

Agents and skills name a tool by its **role**, never by a hard tool name. When the preferred
tool is unavailable, use the alternative and say so in the report. Each tool was accepted
explicitly by the maintainer. Everything except the issue tracker is installed on the
maintainer's machine only and is not a project requirement: contributors use the alternatives.
A row marked *planned: install* was accepted but is not installed yet; use its alternative
until it is.

| Role | Preferred tool | Alternative (if unavailable) | Status | Last reviewed |
|------|----------------|------------------------------|--------|---------------|
| code-navigation | CodeGraph MCP `codegraph_explore` (index in `.codegraph/`, refresh with `codegraph sync`) | rust-analyzer LSP, then grep and Read | active | 2026-12-03 |
| rust-diagnostics | rust-analyzer LSP plugin `rust-analyzer-lsp` (needs the `rust-analyzer` binary and rustup's `rust-src` component) | `cargo check --workspace` / `cargo clippy --workspace --all-targets` | active | 2026-12-03 |
| library-docs | Context7 plugin `context7` (hosted; queries leave the machine, never send secrets). When `claude mcp list` shows it needs authentication, re-authenticate or use the alternative | crate source in `~/.cargo/registry/src/*/<crate>-<version>/`, then docs.rs | active | 2026-12-03 |
| upstream-sources | `gh api repos/heroiclabs/<repo>/contents/<path>` and `gh search code --repo heroiclabs/<repo> <query>` (public repos) | web fetch of `raw.githubusercontent.com/heroiclabs/<repo>/master/<path>` | active | 2026-12-03 |
| bevy-runtime-inspection | bevy_brp MCP (`bevy_brp_mcp`; check that the installed version supports the project's Bevy version) | example logs and headless `App` tests like `crates/bevy_nakama/tests/plugin.rs` | planned: needs an example with Bevy's `RemotePlugin`, and none has one yet | 2026-12-03 |
| test-runner | cargo-nextest: `cargo nextest run --workspace` | `cargo test --workspace`. Doctests always run with `cargo test --workspace --doc`, because nextest skips them | active | 2026-12-03 |
| supply-chain | cargo-deny: `cargo deny check` | CI only; report it as not run locally | active | 2026-12-03 |
| coverage | cargo-llvm-cov, through `cargo xtask coverage`. Without rustup's `llvm-tools-preview` component, point it at the system LLVM: `LLVM_COV=/usr/bin/llvm-cov LLVM_PROFDATA=/usr/bin/llvm-profdata` | CI only; report it as not run locally | active | 2026-12-03 |
| proto-check | buf: `buf lint proto/`, and `buf breaking` when bumping the Nakama server version | `cargo xtask codegen`, then `git diff` on `src/generated/` | active | 2026-12-03 |
| ci-replay | act: `act -j <job>` (Android and service-container jobs replay poorly) | push the branch with the maintainer's go-ahead, then read CI | active | 2026-12-03 |
| api-compat | cargo-semver-checks: `cargo semver-checks --workspace` | review the public API diff by hand | active: it has no baseline until the first crates.io release | 2026-12-03 |
| mobile-build | Android: rustup targets `aarch64-linux-android` and `x86_64-linux-android`, `cargo-ndk` 4, an Android SDK with an NDK, a JDK from 17 to 21 for Gradle (`JAVA_HOME`), and an emulator AVD. Commands are in `examples/mobile/README.md`. iOS needs macOS and Xcode | Android: CI `mobile-android`. iOS: CI `mobile-ios` only, with no local alternative on Linux. Report either as *CI-pending* until its result is known | active | 2026-12-03 |
| release | release-plz: release PRs with version bumps, a `CHANGELOG.md` from the conventional commits, and semver checks (spec §6). Publishing to crates.io still needs the maintainer's explicit go-ahead | bump versions and write `CHANGELOG.md` by hand, then `cargo publish --dry-run` | planned: install and configure before the first crates.io release | 2026-12-03 |
| spell-check | typos: `typos` over code and docs (add a `_typos.toml` for proto and Nakama names it flags) | careful proofreading in review | planned: install | 2026-12-03 |
| disk-hygiene | cargo-sweep: `cargo sweep --time <days>` in the workspace and in `examples/mobile/`. The maintainer approves any deletion first | `cargo clean`, and `cargo clean --manifest-path examples/mobile/Cargo.toml`, with the maintainer's approval | planned: install | 2026-12-03 |
| tool-install | cargo-binstall: `cargo binstall <tool>` installs prebuilt binaries instead of compiling each tool | `cargo install --locked <tool>` | planned: install | 2026-12-03 |
| issue-tracker | GitHub Issues, human-gated: the maintainer files and closes from the orchestrator's drafts | `gh issue ...` once `gh repo view WhaleCoderz/nakama_bevy` succeeds (expected once the repository is public). CI results then come from `gh run list` and `gh run view --log-failed` instead of the maintainer's relay | active (human-gated) | 2026-12-03 |
