# S2 handoff: private sessions

A room service with accounts, private rooms and invitations, and the S1 relay, which now can
let people in by single-use grant. Built against service contract v1, commit `0e6b5627`.

**Only ever run on one computer, with made-up accounts.** Nothing is deployed, and
[no real sign-in provider was contacted](service/PROVIDERS.md).

## Start it

In `kiu/online`, the same in PowerShell and bash:

```
cargo run --release --locked -p uprising-local
```

It prints the addresses, then `ready`. Ctrl+C stops it. No accounts, keys, database or Docker to set up.

| | Address |
|---|---|
| Room service | `http://127.0.0.1:24910` |
| Relay | `127.0.0.1:24903` |
| Test sign-ins, in place of Steam and Discord | `http://127.0.0.1:24911` |

With it running, in a second terminal, take a host and a guest through everything with the
game's own `room::Connection`:

```
cargo run --release --locked -p uprising-local --example walkthrough
```

To sign in by hand, open an `authorize_url` and pick one of four made-up players. A test can add
`&account=0` to `3`, or `&account=cancel`, and skip the page. Data is in `data/`
(ignored by git); delete it to start over.

The three also run apart, in this order, each in its own terminal:

```
cargo run --release --locked -p uprising-test-providers
cargo run --release --locked -p uprising-service -- --config config/service-local.toml
cargo run --release --locked -p uprising-relay -- --config config/relay-service.toml
```

## Test it

```
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

| Path | What |
|---|---|
| `service/tests/rooms.rs` | Every rule of seats, codes, grants and hosts with a clock the test moves, each duration one millisecond before and exactly at its end. Races from 8 threads, 20 rounds each |
| `service/tests/accounts.rs` | Sign-in, linking, conflicts, relinking, replays |
| `relay/tests/grants.rs`, `tls.rs` | The grant listener with the game's client; TLS with a wrong name, an untrusted root, TLS 1.2, plain TCP |
| `local/tests/session.rs` | Everything together: the walkthrough, each answer against the schema, no secret in the finest log or in the database, the service gone and back during a session |
| `local/tests/sign_in.rs` | Forged, changed, repeated and swapped answers of both providers |
| `local/tests/https.rs` | The service over HTTPS and the relay over TLS |
| `relay/tests/` others | S1, unchanged |

Last run, on Windows, 2026-12-22: 135 passed, none failed, one ignored by default (S1's demonstration that
the original server freezes), which passed when run by itself. Five more runs of the relay, service and local
suites passed too. The release programs, started apart as above, passed the walkthrough, and the S1 rooms its smoke test.
Codex's `external_relay` was last run against the S1 relay, not since.

## For the client

- **Addresses.** Take the relay from `grant.relay`, never from a setting. `transport` is `tcp` only
  for this computer; anything it doesn't know, the client has to refuse.
- **TLS.** 1.3 only. Relay: SNI and certificate name are `grant.relay.server_name`, ALPN
  `uprising-room/1`, then the room protocol, framing unchanged. A client that offers another ALPN is refused.
  Service: ordinary HTTPS, ALPN `http/1.1`.
- **Trust.** The system's roots, name checked, no way around it. For local tests, make a root in the test,
  as `relay/tests/tls.rs` does with `rcgen`, and trust it in the test only. No certificate or key is in the repository.
- **No pin.** `docs/multiplayer-service-v1.md` says to fail closed on a "pin mismatch". v1 has no pin
  to compare. It can come later as an added field.
- **Reconnect** to the same seat and the relay replaces the old connection, even one that never hung up.
- **A relay that isn't there** makes create, join and reconnect answer `unavailable`/`relay_offline`. Right after a start, for up to a second.

## Decisions Patrick can change

- **SQLite, in the service's own file.** Someone who hosts it runs one program, and all of it can be tested here:
  this computer has no Docker or PostgreSQL. The plan named Supabase as a candidate, not a decision.
  Storage is behind the `Store` trait in `service/src/store.rs`, with its tables in
  `service/migrations/`. PostgreSQL would be a second implementation of it, and is needed only for more than one
  copy of the service.
- **Durations** are in `[timing]` of the service's config, with the agreed defaults.

## Security, in short

- Tokens and codes are 256 random bits (invitation codes 60), stored only as SHA-256. There are no signing
  keys: the relay asks the service about each grant. The relay's own key is made on first start in `data/relay.key`.
- Two values are stored readable, for at most 10 minutes: a sign-in's PKCE verifier and return port.
- Neither the service nor a grant listener starts beyond loopback without TLS, and no setting changes that.
  Rooms with a fixed password work as in S1, and refuse a grant.
- `RUST_LOG=trace` made the HTTP library write out raw traffic, grants included. The programs now block that
  whatever `RUST_LOG` says. Found by the test for it.

## Limits

- One relay and region per service. No limits on requests or on rooms per account (S4), so
  `rate_limited` is never sent. Don't put it on the internet before that.
- Not built: friends, friends-only rooms, blocking, matchmaking (S3), and deleting an account.
- A removed guest can come back with a code that still has uses. Revoke it too.
- A connection that vanishes without a word (power, network) shows as connected until a write to it fails or its
  player reconnects.
- Steam players have no name or avatar without a Web API key. Letters that look alike across scripts aren't caught in nicknames.
- The game's client has no TLS yet, so over TLS it was tested through a small bridge in the test.
- Only tried on Windows.
