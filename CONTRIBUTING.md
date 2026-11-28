# Contributing

Thanks for helping with this unofficial Nakama client for Bevy.

By taking part you agree to the [Code of Conduct](CODE_OF_CONDUCT.md). Report security problems as described in [SECURITY.md](SECURITY.md), not in public issues.

## Rules and commands

[AGENTS.md](AGENTS.md) is the single source of truth for the project rules, the layout, the commands to run and the definition of done. Read it first. This file does not repeat it.

## Running the test server

Integration tests need Docker. `cargo xtask itest` starts the Nakama test server in `tests/server/`, runs the ignored tests and the `login`, `realtime_match` and `realtime_chat` examples, and always tears the server down. See `tests/server/README.md` for details.

## Commits

Commit subjects follow conventional commits: `feat|fix|refactor|docs|test|chore|perf|ci: <description>`, with an optional scope and `!` for breaking changes. CI checks every commit in a pull request with `cargo xtask commits <base>`.

## Porting endpoints and PARITY.md

[PARITY.md](PARITY.md) tracks every Nakama endpoint and message. When you add or change an endpoint, update its row in the same pull request; `cargo xtask parity` checks the file against the protos. New endpoints follow `.claude/skills/port-nakama-method/SKILL.md`.

## Pull requests

Write the test first, keep functions and files small, and complete the checklist in the pull request template.
