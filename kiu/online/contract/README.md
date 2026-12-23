# Service contract v1 (proposed)

What the game client and the room service say to each other. **Proposed: it
becomes v1 when Codex, who owns the client, agrees.** Change log: [CHANGELOG.md](CHANGELOG.md).

- `v1/schema.json`: JSON Schema of every body, `<Operation>Request`, `<Operation>Response` and `Error`.
- `v1/fixtures/*.json`: per operation the method, path, authorization and synthetic
  success and error cases, for client tests without a service.
- `src/lib.rs`: the same as Rust types, crate `uprising-contract`, needs only `serde`.

`cargo test --locked -p uprising-contract`, in `kiu/online`, checks the three against each other.

## Rules

- JSON over HTTP. A GET has no body, every other request has one, `{}` if there is nothing to say.
- `Authorization: Bearer <token>`: a session token (`kius_`) for an account, a seat token
  (`kiut_`) for one place in one room.
- Clients ignore fields they don't know. The service refuses them.
- Act on `error.code`. `reason` is the precise case and new ones will come, `message` is English for a log.
- Times are durations from the answer (`..._ms`), so the player's clock doesn't matter.
  Something is expired from the moment it reaches 0.
- IDs are opaque. A `player_id` is one seat in one room and never shows the account behind it.

## From nothing to playing

1. **Create**, with an account, makes the room and the host's seat. Or **reserve** takes a
   seat in a public room by its ID, or in a private one by invitation code. A guest reserves
   without a session. A code only ever opens rooms that aren't public.
2. **Join** with the seat token gives a **grant**. Only join and reconnect ever give one.
3. `room::Connection::join(relay host:port, nickname, grant)`, the grant as the password.
4. The connection dropped: the seat is held for a while. **Reconnect** gives a new grant for
   the same seat. It doesn't use up the invitation again or take a second seat.
5. **Leave** gives the seat up at once. Hanging up without it holds the seat.

| Proposed duration | |
|---|---|
| Reserved seat waits for its first connection | 30 s, each join starts them again, 2 min in all |
| Grant | 30 s, one use, a newer grant for the seat ends it |
| Seat held after a drop | 60 s |
| Host may be away before the room gets another | 10 s |
| Room with nobody in it closes | 5 min |

`humans` counts every seat people hold, so also those joining or away. The service knows
nothing of CPUs.

**Host.** `host_id` owns the room: invitations, removing members, handing over. When the
host leaves, or is away for too long, the longest-seated connected member gets the room, and
`host_epoch` goes up by exactly one. It stays none while nobody is connected. Who runs
the game's own host duties is the client's decision; `host_epoch` is there to act on each
change once.

**Reading the room.** The relay announces who is connected, as now. `seat_room` has the rest;
poll it every few seconds in the lobby and compare `revision`.

**Sign-in.** Listen on a free port on 127.0.0.1, call start, open `authorize_url` in
the browser. It comes back to `http://127.0.0.1:<return_port>/signed-in?code=...`, or `?error=...`.
Send `code` and `flow_secret` to finish. The code reaches only the computer the browser
runs on, so a sign-in link sent to somebody else gives the sender nothing.
Linking and unlinking need a sign-in from the last 10 minutes.

## How a grant reaches the relay

**Proposed for v1, loopback only.** The grant is 256 random bits, single use, and goes in the
password field of the existing Hello. No framing changes and `room::Connection` works as
it is. It names the room by itself, so one relay port serves any number of rooms. The relay
shows the nickname of the seat, whatever Hello says. Refusals come as the existing `Refused` text.
A session or seat token must never go there. The relay refuses both unread.

**Proposed for the internet, not built.** The same bytes inside TLS 1.3, on another port:

- `relay.transport` gets a second value, `tls`, with `server_name`, and for self-hosted
  relays a SHA-256 pin of the certificate's key. The client gets the pin from the
  service, whose own HTTPS it already checked.
- `room::Connection` wraps its socket and nothing above that changes. Until it does, the
  service hands out only `tcp`, and only for a loopback relay unless its operator allows plain text.
- A client refuses a transport it doesn't know. It never falls back to `tcp`.

QUIC would also avoid stalls between streams. It changes much more, so it should wait for
the plan's network measurements.

## Open questions for Codex

1. Is a grant in Hello's password field fine for the first integration?
2. TLS inside `room::Connection` for the internet: agreed, and who adds it? Until then nothing
   leaves loopback.
3. A reconnect gets a **new MAC**, as the relay never reuses one. Can the game go on from
   that, or is a reconnect a return to the lobby? If the MAC has to stay, tell us before UDS code relies on it.
4. Is 10 s the right wait before a lost host is replaced? Shorter suits a battle, longer a bad Wi-Fi.
5. Host order: the longest-seated connected member. Does the game need another, such as by latency?
6. `profile` is one opaque string of up to 128 characters, equal or incompatible. Is that
   enough, or do you need the parts to name what differs? Is the game region in it?
7. `mode` is `light_vs_dark` or `free_for_all`, fixed when the room is made. Does it need to change between rounds?
8. Nickname: 1 to 32 characters here. What is the game's own limit?
9. Can the client listen on a loopback port for the browser on every platform you ship, Android included?
10. Is polling `seat_room` enough for the lobby, or do you want a long poll?
