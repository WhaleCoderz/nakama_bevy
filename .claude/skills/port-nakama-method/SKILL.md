---
name: port-nakama-method
description: Use when implementing a Nakama REST endpoint or realtime message in nakama-client, porting it from nakama-cpp, or marking a PARITY.md row done.
---

# Port a Nakama method

Repeat these steps for every endpoint or message. Pick the next `todo` row in `PARITY.md`.

Tools are named by role (`code-navigation`, `upstream-sources`, `library-docs`, `test-runner`). The roles, their preferred tools and the fallback for each are in `.claude/skills/nakama-orchestrator/references/tools.md`.

1. **Find the contract.** Look up the route const in `crates/nakama-client/src/generated/routes.rs` and the request and response messages in `proto/api/api.proto` (or `proto/rtapi/realtime.proto`). Parameters follow every proto field, even ones nakama-cpp omits.
   - Check the rpc's HTTP `body:` binding in upstream nakama v3.42.0 `apigrpc/apigrpc.proto` (`upstream-sources` role). With `body: "*"` every field goes in the JSON body. With `body: "account"` only that field is the body, and every other request field (`create`, `username`, `sync`, `import_email`, ...) goes in the query string.
   - The vendored `proto/apigrpc.swagger.json` can lag upstream `apigrpc.proto`. For example, it has no `import_email` and shows old body types for LinkApple and LinkGoogle. Take the field list from the proto, not from the swagger.
2. **Find the reference.** Read the nakama-cpp interface doc comment, implementation and test (the `nakama-cpp` column names the method), using the `upstream-sources` role. If nakama-cpp lacks it (`—`), use nakama-dotnet or nakama-js and the proto/swagger.
3. **Write the tests first.**
   - Unit test with the fake transport (`src/testing.rs`): assert route, method, query, body and auth header.
   - If the test server can exercise it, add an `#[ignore]` integration test in `crates/nakama-client/tests/`.
   - Endpoints needing real credentials (social logins, purchase and subscription validation): never commit credentials or receipts. Against the server, send an invalid token or receipt and pin the exact HTTP status and `GrpcCode` the live server returns (`common::assert_api_error`), not just "some 4xx": a broken auth header or body gets another answer. Where status and code are ambiguous, also pin the message (`common::assert_api_error_message`). Nakama answers a rejected credential, a rejected session and a wrong server key all with 401 Unauthenticated.
   - Run the tests and see them fail.
4. **Implement** as a `Client` method, copying the template:
   - Bearer endpoint: `src/client/account.rs` (`get_account`), using `bearer_call`. It auto-refreshes the session and retries once on 401.
   - Bearer endpoint that also verifies a third-party credential (social link and unlink): `src/client/link/mod.rs` (`link_google`), using `credential_call_unit`. Nakama answers a bad credential with 401, as it does a bad session, so it skips the 401 retry. The pre-call refresh still applies.
   - Basic-auth endpoint: `src/client/auth.rs` (`authenticate_device`).
   - Signature: `-> impl Future<Output = Result<T, Error>> + Send + use<>`. Take `&self` and borrowed args, clone or own everything before the `self.run(move |inner| async move { ... })` call.
   - Why `use<>`: in edition 2024, return-position `impl Trait` captures every in-scope lifetime. `use<>` plus owned args makes the future `'static`, so it can be spawned and polled off the tokio runtime.
   - `session_logout` refreshes like every bearer call (spec §5.4), through `with_bearer`. Nakama rejects an expired bearer before its logout handler runs, so without the refresh a game could not log out after idling past the token's lifetime. It builds its body from the same post-refresh snapshot as its `Authorization` header.
   - Put each method in the file for its area (`auth.rs`, `link.rs`, `account.rs`, ...). Keep files under 800 lines.
5. **Document.** Write rustdoc on the method and mention the nakama-cpp name.
6. **Update `PARITY.md`.** Set the Rust cell (`` `Client::method` ``), the Test cell (`` `tests/file.rs::test_name` `` or the unit test path) and status `done`.
7. **Verify.** Run every command in the AGENTS.md Commands section. Then commit with a conventional message.
