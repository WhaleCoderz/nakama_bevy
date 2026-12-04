@AGENTS.md

## Harness: nakama_bevy

**Goal:** port the full Nakama 3.42 client API into `nakama-client` and surface it in Bevy through `bevy_nakama`, one task at a time, with cross-boundary QA and the `AGENTS.md` definition of done.

**Spec process:** superpowers (plugin `superpowers@claude-plugins-official` 7.0.2).
- The orchestrator activates `superpowers:brainstorming` and `superpowers:writing-plans` for specs and plans, and `superpowers:subagent-driven-development` for execution.
- Hand-back happens through the approved spec in `docs/superpowers/specs/`, the plan in `docs/superpowers/plans/`, and the ledger in `.superpowers/sdd/<plan-stem>/progress.md`.

**Issue tracking:** GitHub Issues (`WhaleCoderz/nakama_bevy`), human-gated.
- The orchestrator drafts the issues to file and the closing comments. The maintainer files and closes them.
- It switches to `gh` once `gh repo view WhaleCoderz/nakama_bevy` succeeds.

**Entry point (applies to every prompt in this repo):** you MUST invoke the `nakama-orchestrator` skill *before* responding to any request: new work, a follow-up, a re-run, a question, or a change to a previous result. It is the single entry point, so do not craft a response outside it. The orchestrator decides what happens next. It answers trivial or off-topic requests directly and runs the agents only when the work warrants it.

**Change history:**
| Date | Change | Target | Reason |
|------|--------|--------|--------|
| 2026-11-27 | Initial setup: 3 agents, 2 new skills, tool roles in `port-nakama-method`, orchestrator, tools registry | All | Plan task 15 (foundation-and-session) |
| 2026-11-27 | Activated the tools the maintainer installed; `cargo deny check` and `cargo xtask coverage` (98.20% lines) verified locally | `skills/nakama-orchestrator/references/tools.md` | pacman install done |
| 2026-12-03 | Mobile example checks and CI jobs in the definition of done. New boundaries: Docker scope, no real-store calls, private handling of security-sensitive findings. Orchestrator: plans without a ledger, CI-pending jobs. QA routes sensitive findings privately. Tools: coverage note, `mobile-build` role | `AGENTS.md`, `skills/nakama-orchestrator/` (SKILL.md, references/tools.md), `agents/parity-qa.md`, `skills/nakama-contract-check/SKILL.md` | Phase 5 lessons, before moving machines and making the repository public |
| 2026-12-03 | Tool review: every row re-dated, stale text fixed, `api-compat` now active. New planned roles: `release` (release-plz), `spell-check` (typos), `disk-hygiene` (cargo-sweep), `tool-install` (cargo-binstall) | `skills/nakama-orchestrator/references/tools.md` | Tool discovery and maintenance review, each tool accepted by the maintainer |
| 2026-12-04 | `cargo xtask itest` runs every example in `EXAMPLES`, not only login; a new example must be added there | `skills/bevy-nakama-integration/SKILL.md` | QA finding on PR #3: the text was stale since the realtime examples landed |
