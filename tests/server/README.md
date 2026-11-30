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
