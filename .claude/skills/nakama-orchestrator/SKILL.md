---
name: nakama-orchestrator
description: "Entry point for all work in the nakama_bevy repo: invoke it before responding to any request here. It triages the request, hands specs, plans and execution to superpowers, assigns the nakama-porter, bevy-integrator and parity-qa agents, runs cross-boundary QA, enforces the AGENTS.md definition of done, and drafts GitHub issue updates. Triggers: porting Nakama endpoints or realtime messages, PARITY.md, the next phase (realtime, social, storage, leaderboards, purchases, mobile, release), Bevy plugin work, a bug or failing CI, specs, plans, reviews. Follow-ups: continue, resume the plan, next task, next phase, re-run QA, run again, update, modify, fix the review findings, improve the previous result, only the Bevy part again."
---

# nakama_bevy orchestrator

## Execution mode: subagent

Agents are spawned with the `Agent` tool, one at a time. The work is a sequence of tasks whose
results meet in git and in files, so agents never need to talk mid-task. The superpowers task
loop already runs one implementer and one reviewer per task. A team would add coordination
cost and nothing else.

## Agents

| Agent | `subagent_type` | Owns | Skill | Output |
|---|---|---|---|---|
| nakama-porter | `nakama-porter` | `crates/nakama-client/`, `PARITY.md` rows | `port-nakama-method` | commits and a report |
| bevy-integrator | `bevy-integrator` | `crates/bevy_nakama/` and its examples | `bevy-nakama-integration` | commits and a report |
| parity-qa | `parity-qa` | nothing; it reads and runs only | `nakama-contract-check` | `qa-<n>.md` report |

Work outside both crates (`xtask/`, CI, docs, community files) has no dedicated agent. Use
`general-purpose`. Agents name tools by role. The roles are in `references/tools.md`.

## Ownership

| Concern | Owner | Where it lives |
|---|---|---|
| Rules | `AGENTS.md` | `AGENTS.md` |
| Requirements and design | superpowers (`brainstorming`) | `docs/superpowers/specs/YYYY-MM-DD-<topic>-design.md` |
| Plan and task decomposition | superpowers (`writing-plans`) | `docs/superpowers/plans/YYYY-MM-DD-<feature>.md` |
| Task state, task reviews, final review | superpowers (`subagent-driven-development`) | plan checkboxes and the ledger `.superpowers/sdd/<plan-stem>/progress.md` |
| Feature, phase and bug state | GitHub Issues (human-gated) | https://github.com/WhaleCoderz/nakama_bevy/issues |
| Endpoint and message coverage | `PARITY.md`, checked by `cargo xtask parity` | `PARITY.md` |
| Agent assignment, cross-boundary QA, definition of done, issue drafts | this orchestrator | QA reports in `.superpowers/sdd/<plan-stem>/qa-<n>.md` |

Read specs, plans, ledgers and issues in place, and refer to them by path or number. Never copy
them into another file, and never keep a status file of your own: a second copy drifts from
the first.

## Workflow

### Phase 0: intake and triage (always first)

1. **Triage.**
   - A question, an explanation, a status report, or a one-line fix such as a typo: answer it
     or do it directly under the `AGENTS.md` rules, then stop.
   - A request unrelated to this repository: answer directly, then stop.
   - A change to the harness itself (`.claude/agents/`, `.claude/skills/`, the `CLAUDE.md`
     pointer): use `agentic-harness:harness-setup`, then stop.
   - Anything else that changes code, docs or CI: continue.
2. **Context check.** Find what already exists before you start anything:
   - `ls .superpowers/sdd/`, then read the matching `progress.md`. A ledger with an
     unfinished task means a plan is mid-flight.
   - `ls docs/superpowers/specs docs/superpowers/plans` to find the matching spec and plan.
     Plan checkboxes are not a progress signal: superpowers records task state in the ledger
     and never ticks them, so every committed plan shows its steps unchecked.
   - **No ledger for the plan** (a fresh clone, or another machine): the ledger is git-ignored
     and does not travel. If the plan's branch is merged into `main` (`git branch -a --merged
     main`), the plan is done. Otherwise, ask the maintainer where it stands before resuming
     it: rebuilding task state from `git log` alone risks re-dispatching finished tasks.
   - `grep '| todo |' PARITY.md` for the open rows in scope.

   Then route:

   | Situation | Route |
   |---|---|
   | A plan has open tasks, or the request is "continue", "next task" or "resume" | Phase 2 (resume) |
   | An approved spec covers the work but no plan does | Phase 1b |
   | A new phase, a new feature, or a public-API design question | Phase 1a |
   | A bug, a failing test, or failing CI | Phase D |
   | One `PARITY.md` row, or a few of the same shape, with no design choice open | Phase E |
   | "Run QA", "re-run QA", "check the contract" | Phase 3 only |

   Phase E needs no new spec, because
   `docs/superpowers/specs/2026-11-26-nakama-bevy-design.md` already covers every endpoint.
3. **Tracker (human-gated).** This machine's `gh` account cannot see
   `WhaleCoderz/nakama_bevy`, so the maintainer files and closes issues.
   - If the maintainer names an issue (`#n`), carry it through the run.
   - For a new phase, feature or bug, draft the issue in English: a title, then a body with the
     goal, the `PARITY.md` rows or the symptom in scope, and links to the spec and plan when
     they exist. Ask the maintainer to file it at
     https://github.com/WhaleCoderz/nakama_bevy/issues/new and to reply with the number, or
     with "skip". Pause until they answer.
   - Ask once per run. Tasks inside a plan never get their own issue: superpowers owns task
     state.
   - **Auto mode.** If `gh repo view WhaleCoderz/nakama_bevy` succeeds:
     1. Look for a match with
        `gh issue list --repo WhaleCoderz/nakama_bevy --state open --json number,title,labels`.
     2. If there is none, create the issue with
        `gh issue create --repo WhaleCoderz/nakama_bevy --title "<title>" --body-file <file>`.
     Creating an issue publishes it, so show the text and get the maintainer's yes first.

### Phase 1a: spec (SDD: `superpowers:brainstorming`)

Invoke `superpowers:brainstorming` with a prompt that already carries what you know:
- the goal in the maintainer's own words, and the issue number;
- the `PARITY.md` rows in scope;
- the relevant sections of `docs/superpowers/specs/2026-11-26-nakama-bevy-design.md`;
- the `AGENTS.md` constraints that bind the work: a Bevy-free core, no per-endpoint Bevy code,
  every proto field, the TLS stack, and mobile first.

The skill runs its own conversation with the maintainer. Do not pre-answer its questions.

**Hand-back:** a design doc at `docs/superpowers/specs/YYYY-MM-DD-<topic>-design.md`, approved
by the maintainer. Continue with Phase 1b.

### Phase 1b: plan (SDD: `superpowers:writing-plans`)

Invoke `superpowers:writing-plans` on the approved spec. Ask it to name the implementer for
each task (`nakama-porter`, `bevy-integrator` or `general-purpose`), chosen by the files the
task touches. Do not ask for QA tasks: this orchestrator owns QA.

**Hand-back:** a plan at `docs/superpowers/plans/YYYY-MM-DD-<feature>.md`, reviewed by the
maintainer, with an execution method chosen.

### Phase 2: execute (SDD: `superpowers:subagent-driven-development`)

superpowers owns the task loop: briefs, implementer dispatch, task reviews, the fix loop, the
ledger, the final whole-branch review, and model choice. This orchestrator adds exactly two
things.

1. **The implementer type.** When superpowers dispatches an implementer, set `subagent_type`
   by the files the task touches:

   | The task touches | `subagent_type` |
   |---|---|
   | `crates/nakama-client/` (methods, transport, socket, `PARITY.md` rows) | `nakama-porter` |
   | `crates/bevy_nakama/` (plugin, examples, plugin tests) | `bevy-integrator` |
   | both crates | `nakama-porter`, and name `bevy-nakama-integration` in the dispatch as a second skill to follow |
   | anything else (`xtask/`, CI, docs) | `general-purpose` |

   Task reviewers stay as superpowers defines them.
2. **QA checkpoints.** Run Phase 3:
   - when the last task of a `PARITY.md` area completes (friends, groups, storage, realtime
     socket, ...);
   - always once after the last task, before the superpowers final review.

   Add a ledger line: `QA <n>: <verdict> — .superpowers/sdd/<plan-stem>/qa-<n>.md`.

   Critical and Important findings go back to the owning implementer through the superpowers
   fix loop: the area's last task, or the final review's fix wave. This orchestrator never
   fixes code itself.

**Without superpowers** (a contributor who lacks the plugin): follow the plan's checkboxes task
by task, with the same agent mapping, one review per task, and Phase 3.

### Phase 3: cross-boundary QA (orchestrator-owned)

Spawn `parity-qa` with the `Agent` tool:

- `subagent_type: "parity-qa"`. Leave `model` unset, so the `claude-opus-5-5` pin in the agent
  file applies.
- Run it in the foreground. It runs cargo and the test server, which would contend with an
  implementer working at the same time.
- The prompt carries:
  - the plan path;
  - the range `BASE..HEAD`, where `BASE` is the commit before the area's first task (from the
    ledger);
  - the area name and the issue number;
  - the report path `.superpowers/sdd/<plan-stem>/qa-<n>.md`;
  - the instruction to follow `nakama-contract-check`.

Without a plan (Phases D and E), the range is this run's commits and the report comes back
inline.

When fixes land, re-run QA scoped to the boundaries that failed.

### Phase D: debug

1. Use `superpowers:systematic-debugging` to find the root cause.
2. The agent that owns the crate writes the failing test, then the fix.
3. Run Phase 3 scoped to the boundary you touched.
4. Go to Phase 4.

### Phase E: direct port

1. Spawn `nakama-porter` (`subagent_type: "nakama-porter"`, in the foreground). Use a mid-tier
   `model` such as `"sonnet"` when existing methods give the template. The prompt carries the
   `PARITY.md` row names, the issue number, and "follow `port-nakama-method`".
2. Run Phase 3 on its commits.
3. Go to Phase 4.

### Phase 4: integrate and finish (orchestrator-owned; finishing is SDD's)

1. **Definition of done.** Every command in `AGENTS.md` → Commands passes, and `PARITY.md` is
   updated. Run the commands yourself, following `superpowers:verification-before-completion`.
   If a command could not run (Docker is down, or a CI-only tool is missing locally), report it
   by name as not run, never as passed.

   Some CI jobs have no local equivalent: `mobile-ios` needs macOS, and `mobile-android` needs
   the Android toolchain in `references/tools.md` → mobile-build. Report each one as
   *CI-pending* until its result for the branch head is known. Read it with `gh run list` and
   `gh run view` when `gh repo view WhaleCoderz/nakama_bevy` succeeds; otherwise ask the
   maintainer to relay it. A branch is not finished while a CI job is pending or red.
2. **Tracker write-back (human-gated).** Draft a closing comment covering:
   - what shipped;
   - the commit range or the PR;
   - the `PARITY.md` rows moved to `done`;
   - the commands that ran.

   Hand it to the maintainer with the command to run:
   `gh issue close <n> --repo WhaleCoderz/nakama_bevy --comment "<text>"`, or
   `gh issue comment` when the issue stays open. Pause until they confirm or skip. In auto
   mode, run it yourself after the maintainer's yes. Never edit or delete the issue's own text.
3. **Finish (SDD: `superpowers:finishing-a-development-branch`).** A push, a PR, a merge or a
   crates.io publish each needs the maintainer's explicit go-ahead, every time (`AGENTS.md` →
   Boundaries).
4. **Report** to the maintainer in Brazilian Portuguese. Everything written to the repository
   stays in English.

## Data passing

Pass work through files, not prompt history:

- **Specs and plans:** `docs/superpowers/`, read in place.
- **The SDD workspace** `.superpowers/sdd/<plan-stem>/` (git-ignored): the ledger, briefs,
  implementer reports, review packages and `qa-<n>.md`.
- **Code:** it travels as commits, and QA receives commit ranges.
- **Issues:** the number travels in prompts and report headers. The issue text is never
  copied.

## Error handling

- **An agent fails or times out:** retry once with the same inputs. On a second failure,
  continue without it, record the gap in the ledger (or in the final report), and tell the
  maintainer.
- **Most agents in a phase fail:** stop and ask the maintainer.
- **QA and an implementer disagree:** keep both claims with their evidence in the ledger.
  superpowers' fix loop or the maintainer decides. Delete neither.
- **Docker is unavailable:** unit-level work continues. Report integration tests and
  `cargo xtask itest` as not run, and do not count an unrun live check as done.
- **A registered tool is missing:** use the role's alternative from `references/tools.md`, and
  say so in the report.
- **A spec or plan conflicts with `AGENTS.md`:** `AGENTS.md` wins on rules. Raise the conflict
  with the maintainer before you execute that part.

## Test scenarios

1. **Normal: a new phase.** "Let's start phase 3 (realtime)."
   - Phase 0 finds no realtime spec, drafts the issue and pauses.
   - Phase 1a runs brainstorming with the context, and the maintainer approves a spec.
   - Phase 1b produces the plan.
   - In Phase 2, socket tasks go to `nakama-porter` and plugin tasks to `bevy-integrator`.
   - QA runs after the socket area and again before the final review.
   - Phase 4 checks the definition of done, drafts the closing comment, and finishes the
     branch.
2. **Normal: a follow-up after compaction.** "Continue."
   - Phase 0 reads the ledger and finds Task 7 unfinished.
   - Phase 2 resumes at Task 7. No new issue is drafted.
3. **Error: Docker is down during QA.**
   - `parity-qa` lists B4 under *Not verified*.
   - Phase 4 reports `cargo xtask itest` as not run and tells the maintainer the live check is
     pending.
4. **Trivial: "What is PARITY.md?"** Phase 0 answers it directly, with no agents and no issue.
