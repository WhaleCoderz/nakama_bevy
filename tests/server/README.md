# Nakama test server

A Nakama 3.42.0 server (plus Postgres) with a small Go runtime module used by
the integration tests. The module is adapted from
[nakama-cpp](https://github.com/heroiclabs/nakama-cpp) (Apache-2.0); it
registers `test_match` and the `clientrpc.*` RPCs found in `main.go`.
`clientrpc.create_leaderboard` takes `{"id", "authoritative", "sort_order",
"operator", "reset_schedule"}` (only `id` is required) and returns
`{"leaderboard_id"}`.

The server listens on `127.0.0.1:7350` with server key `defaultkey`.
Requires Docker with Compose v2.

## Run the integration tests

```sh
cargo xtask itest                  # start server, run ignored tests, tear down
cargo xtask itest -- <test args>   # extra args go to the test binaries
```

`itest` always runs `docker compose down -v` afterwards and exits with the
test exit code. Tests that need the server are marked
`#[ignore = "needs Nakama server: cargo xtask itest"]`.

## Run the server by hand

```sh
docker compose -f tests/server/docker-compose.yml up -d --build --wait
curl -sf http://127.0.0.1:7350/healthcheck
docker compose -f tests/server/docker-compose.yml down -v
```

The plugin is built against `nakama-common` v1.49.0; Nakama rejects plugins
built against a different version, so keep `go.mod` and `NAKAMA_VERSION` in
sync.

## The `fakestore` IAP provider

`iap.go` registers `fakestore`, a runtime IAP provider that trusts its payload,
so tests exercise the generic purchase and subscription flow without a real
store. Its code is `100`, outside the built-in `StoreProvider` values. Its
validation error codes are `InvalidArgument` (3) and `Internal` (13).

- Purchases (`/v2/iap/purchase/fakestore`) read `transaction_id` and
  `product_id` from the payload. Both are required.
- Subscriptions (`/v2/iap/subscription/fakestore`) read
  `original_transaction_id` and `product_id`, both required, and
  `expiry_seconds`, seconds from now (negative: already expired).
- The raw response this provider returns is the payload re-encoded as JSON; this describes what `fakestore` returns, not what the client receives: a stored subscription comes back double-encoded (a JSON string that holds this JSON). The environment is
  sandbox. It handles notifications by returning no updates.
