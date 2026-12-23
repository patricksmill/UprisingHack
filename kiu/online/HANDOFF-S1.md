# S1 handoff: relay and conformance harness

A standalone relay that speaks version 1 of the room protocol in
`crates/zakuro-core/src/room.rs`, and one test suite that runs against both the
game's own `room::Server` and the relay.

**Plaintext TCP, for loopback only, not for the internet.** Passwords, nicknames
and packets cross the wire readable by anyone on the path. Never use an account
password or token as a room password.

## Layout

| Path | What |
|---|---|
| `relay/` | Library and `uprising-relay` program |
| `relay/tests/conformance.rs` | 18 cases, each run as `game::` (original server) and `relay::` |
| `relay/tests/limits.rs` | Where the relay is stricter |
| `relay/tests/fixtures.rs`, `relay/tests/binary.rs` | Wire bytes, and the built program as its own process |
| `relay/examples/smoke.rs` | Checks a running relay with the game's client |
| `conformance/` | Compiles the real `room.rs` through `#[path]`, no copy and no emulator |
| `fixtures/protocol-v1.json` | Exact bytes of each message and refusal, plus invalid frames |
| `config/example.toml` | The two rooms below |

This is a Cargo workspace of its own. It needs the repository around it only to
test: `conformance/` reads `crates/zakuro-core/src/room.rs`. No ROM is involved.

## Start it

From the repository root, PowerShell:

```powershell
Set-Location kiu/online; cargo run --release --locked --bin uprising-relay -- --config config/example.toml
```

Bash:

```bash
cd kiu/online && cargo run --release --locked --bin uprising-relay -- --config config/example.toml
```

It prints each address, then `ready`. Ctrl+C closes the rooms.

| Room | Address | Password (synthetic) | Seats |
|---|---|---|---|
| Synthetic Room A | `127.0.0.1:24901` | `synthetic-room-a` | 6 |
| Synthetic Room B | `127.0.0.1:24902` | `synthetic-room-b` | 6 |

With it running and both rooms empty, check it from a second terminal in `kiu/online`
(the same command in both shells):

```
cargo run --release --locked --example smoke -- config/example.toml
```

Codex's `external_relay` test (`codex/multiplayer-client`, from the repository
root), PowerShell:

```powershell
$env:KIU_TEST_RELAY_PORT = '24901'; $env:KIU_TEST_RELAY_PASSWORD = 'synthetic-room-a'; cargo test --locked -p zakuro-core --test together_room -- --ignored --exact external_relay
```

Bash:

```bash
KIU_TEST_RELAY_PORT=24901 KIU_TEST_RELAY_PASSWORD=synthetic-room-a cargo test --locked -p zakuro-core --test together_room -- --ignored --exact external_relay
```

## Test it

In `kiu/online`, the same in PowerShell and bash:

```
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

`cargo test --locked --test limits -- --ignored --nocapture` also shows the
original server freezing behind a member that stops reading.

## Differences from the original server

The framing, handshake, refusals, their order and their texts, MACs, addressing
and announcements are the same. On purpose, the relay differs here:

- **Stalled members.** The original writes to every member with the room locked, so
  one that stops reading freezes the room. The relay queues up to 4 MiB per member
  and drops a member whose queue is full, or whose write takes over 5 s. The others
  get a new member list.
- **Hello deadline.** 5 s for the whole Hello. The original allows 5 s per read, so a
  trickle can hold a connection open.
- **Unjoined connections.** At most 32 per room, more are closed without an answer.
- **Length limits.** A nickname over 256 bytes is refused with "the nickname is too
  long", and a game over 512 bytes ends the connection. In the original, long enough
  ones make a member list over 64 KiB, which every client hangs up on.
- **Capacity.** At most 64. The config refuses under 2, the library raises it to 2
  like the original.
- **MACs.** After 16,777,215 members a room refuses newcomers. The original wraps
  around and can reuse a MAC.
- **Address.** Loopback unless configured, the original takes every interface. Another
  address needs `allow_plaintext = true`.
- **Log.** Member numbers and room names only. The original logs nicknames and
  addresses.

No incompatibility with `room::Connection` is known.

## Limitations

- One listener, so one port, per room. Rooms are fixed when the relay starts.
- No encryption, accounts, invitations, expiry, reconnect, room owner, rate limits
  or bandwidth figures. Those are S2 to S4.
- A member whose machine vanishes without closing its connection keeps its seat and
  nickname until a write to it fails. The original does the same.
- Closing a room can take up to 5 s if a write to a stalled member is under way.
- Each member costs two threads. Fine for a few rooms, not measured for many.

## What was covered

**By raw sockets:** the bytes of each fixture in both directions, refusal order,
version mismatch, malformed, oversized, truncated, trickled and silent connections,
late Hello, list-before-packet order, and the stalled reader.

**By the game's real `room::Connection`:** joining, wrong password, full room, taken
nickname, directed and broadcast packets, six members, two rooms with the same
nicknames and MACs, disconnect and seat reuse, a 2,000 packet burst, the largest
packet, room closing, and the built program on both example ports.

**By real Zakuro `System`s:** Codex's `external_relay` test at `2769bfbd`, unchanged,
passed against this relay on both ports. Two `System`s create, find and join a UDS
network through it and exchange packets, and the host sees an abrupt drop. Six
`Connection`s follow. The UDS calls are scripted by the test, no game code runs.

**Not covered:** the game itself. No gameplay, Together Screens, gear, results or
rematch, no second PC, no Linux or macOS run, no latency, jitter or loss, no long run.
