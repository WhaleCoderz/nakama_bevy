---
name: nakama-contract-check
description: "Cross-boundary contract check for nakama_bevy. It compares each producer with its consumer: client requests against the swagger routes and proto JSON, responses against the deserializing types, live Nakama 3.42 status codes against the test assertions, PARITY.md rows against code and tests, client futures against the Bevy bridge, and token-holding types against their Debug output. Use it when running parity QA after a PARITY area lands, before a final branch review, or when asked to 'check the contract', 'run QA' or 're-run parity QA'. Not a per-diff code review (superpowers handles that) and not for writing endpoints (use port-nakama-method)."
---

# Nakama contract check

Per-task reviews read one diff. This check reads **both sides of a seam at once**. The bugs it
looks for compile, pass their own unit tests, and are still wrong on the wire. For every
boundary below:

1. Open the producer and the consumer together.
2. Compare them field by field.
3. Record the result.

"The method exists" is not a check. "The method's body matches the swagger's body schema" is.

## Scope

Start from the range or area you were given:
`git log --oneline BASE..HEAD` and `git diff --stat BASE..HEAD`. List every `Client` method,
realtime message and Bevy item that the range adds or changes. Each one goes through every
boundary that applies.

## Boundaries

### B1. Request ↔ route (swagger)

- **Producer:** the method body in `crates/nakama-client/src/client/*.rs`.
- **Consumers:** the route const in `src/generated/routes.rs`, and the operation in
  `proto/apigrpc.swagger.json`.
- **Compare:**
  - HTTP method and path;
  - every path parameter (`{groupId}`, `{leaderboardId}`, ...), checking that it is substituted
    and percent-encoded, not sent literally;
  - query parameter names, and repeated parameters such as `ids` and `usernames`;
  - the auth scheme: Basic for `authenticate*` and `SessionRefresh`, none for `Healthcheck`,
    Bearer for everything else.
- **Then:** check that the fake-transport unit test asserts the same values the swagger states,
  not just whatever the code happens to send.

### B2. Body ↔ proto JSON

- **Producer:** the request struct the method serializes.
- **Consumer:** the proto message in `proto/api/api.proto`, as Nakama's gateway reads it.
- **Compare:**
  - proto field names, not camelCase;
  - `int64`/`uint64` as JSON strings;
  - enums as numbers;
  - wrapper types (`google.protobuf.BoolValue`, ...) as bare values;
  - absent fields versus fields sent as defaults;
  - whether the method takes every proto field (`AGENTS.md`: parameters follow the full 3.42
    proto).
- **Check:** whether any field the server reads is silently dropped.

### B3. Response ↔ consumer

- **Producer:** the swagger's 200 schema, and the live response.
- **Consumer:** the type the method deserializes into, and its `Result` type.
- **Check:**
  - empty-body endpoints use `call_unit` / `bearer_call_unit`;
  - errors map `{"code","message"}` to `Error::Api` with the right gRPC code;
  - a 200 with an empty object parses.

### B4. Live server ↔ test assertions

- **Producer:** Nakama 3.42 in Docker.
- **Consumer:** the `#[ignore]` tests in `crates/nakama-client/tests/`.
- **Run:** `cargo xtask itest` (needs Docker).
- **Compare:**
  - the status each test asserts against what the server actually returns;
  - for credential-dependent endpoints, the assertion pins the 4xx status, not just
    `is_err()`.
- **Then:** list the endpoints in scope that have no integration test, and whether the test
  server could have exercised them.

### B5. Session ↔ refresh

- **Producer:** the method's call helper.
- **Consumer:** the refresh rules in `src/client/refresh.rs`.
- **Check:**
  - bearer endpoints use `bearer_call*`, so they auto-refresh and retry once on 401;
  - `session_logout` also goes through `with_bearer` (refresh first when expiring, one retry
    after a 401), and its body carries the same post-refresh tokens as its header;
  - methods that verify a third-party credential (social `link_*`/`unlink_*`, generic
    `link`/`unlink`) use `credential_call_unit`, so a credential 401 does not trigger a
    session refresh and resend, and their rustdoc says so.

### B6. PARITY.md ↔ code ↔ tests

- **Producer:** the `PARITY.md` rows.
- **Consumers:** the code and the tests.
- **Run:** `cargo xtask parity`.
- **Then, by hand, check that:**
  - every `done` row's Rust cell names a method that exists;
  - every `done` row's Test cell names a test function that exists and exercises that method;
  - every `pub fn` on `Client` appears in some row;
  - the nakama-cpp cell matches nakama-cpp's actual method name.

### B7. Client futures ↔ Bevy bridge

- **Producers:** the client's public futures and broadcast channels.
- **Consumer:** `crates/bevy_nakama`.
- **Check:**
  - every new future is `Send + 'static` (`+ Send + use<>`), so `spawn_nakama_task` accepts it.
    A doc test or a compile test proves it;
  - every new broadcast channel has a Bevy forwarder;
  - the public types a game needs are re-exported in `bevy_nakama::prelude`.

### B8. Secrets ↔ Debug and logs

- **Producers:** every type that holds a token, refresh token, server key, password, receipt or
  credential.
- **Consumers:** its `Debug` impl, every `tracing`/`log` call, and test fixtures.
- **Check:**
  - `Debug` is hand-written and redacts;
  - nothing logs those values;
  - no fixture holds a real-looking secret;
  - `format!("{:?}")` of a populated value in a test shows the redaction.

### B9. Realtime envelope ↔ handlers (phase 3 onward)

- **Producers:** the `Envelope` `oneof` field in `proto/rtapi/realtime.proto`.
- **Consumers:** the socket's send and dispatch code, and the `PARITY.md` realtime row.
- **Check:**
  - the `cid` pairs requests to responses;
  - every server-pushed message reaches a handler;
  - unknown messages are logged and do not kill the socket.

## Report

Write the report to the path your dispatcher gave, in this format:

```markdown
# parity-qa report <n>
plan: <plan path or none> | range: <base7>..<head7> | area: <area> | issue: <#n or none>

## Verdict: clean | findings (C critical, I important, M minor)

## Findings
| # | Severity | Boundary | Producer (file:line) | Consumer (file:line) | Mismatch | Evidence |
|---|---|---|---|---|---|---|

## Checked and clean
- B1 <method>: <what was compared>

## Not verified
- <check>: <why, e.g. Docker unavailable>
```

Severity:
- **Critical:** a wrong request on the wire, or a leaked secret.
- **Important:** a wrong `PARITY.md` claim, or a mismatch that a test hides.
- **Minor:** naming, docs, or a weak assertion.

Every finding names both sides. A finding with only one side is a guess, so drop it or go back
and verify it.

### Security-sensitive findings

Some findings are security-sensitive: a possible vulnerability in the Nakama server or in a
dependency, or a way that client input could reach something it should not. They follow
`AGENTS.md` → Boundaries, because this report is not private. Implementers copy its wording into
commits, rustdoc and PRs, and the repository is public.

- Write the details, the reproduction and the upstream code references to a git-ignored report
  at `.superpowers/security/<date>-<slug>/qa-<n>.md`.
- In the main report, keep the finding's row with its severity and the fix to make, and point to
  the private file. Describe what the fix changes, not how the problem could be exploited.
- A server-side issue is never filed as an issue or written into `docs/follow-ups.md`. The
  maintainer decides how to disclose it.
