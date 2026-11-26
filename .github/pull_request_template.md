## Summary

<!-- What changes and why. -->

## Checklist

The definition of done is in [AGENTS.md](../AGENTS.md).

- [ ] Commit subjects are conventional: `feat|fix|refactor|docs|test|chore|perf|ci: <description>`
- [ ] Tests were written first and cover the change
- [ ] `cargo fmt --all --check` passes
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes
- [ ] `cargo test --workspace` passes
- [ ] `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` passes
- [ ] `cargo xtask itest` passes
- [ ] `cargo xtask parity` passes and `PARITY.md` is updated
- [ ] `cargo deny check` and `cargo xtask coverage` pass (CI enforces both)
- [ ] No tokens, credentials or receipts are committed
