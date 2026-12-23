# Service contract v1

What the game client and the room service say to each other. Agreed on 2026-12-22, the
decisions are at the end. Change log: [CHANGELOG.md](CHANGELOG.md). Additions for public
services are in [PUBLIC.md](PUBLIC.md).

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
   the same seat. It doesn't use up the invitation again or take a second seat. The new
   connection has a new MAC and replaces the old one, should that still be there. The player
   is back in the lobby: nothing here promises to go on with a match.
5. **Leave** gives the seat up at once. Hanging up without it holds the seat.

| Duration, the service's configuration can change them | |
|---|---|
| Reserved seat waits for its first connection | 30 s, each join starts them again |
| Longest a reservation lives without a connection | 2 min in total, from when it was made |
| Grant | 30 s, one use, a newer grant for the seat ends it |
| Seat held after a drop | 60 s |
| Host may be away before the room gets another | 10 s |
| Room with no seat taken closes | 5 min |

A grant never outlives the seat it is for.

`humans` counts every seat people hold, so also those joining or away. The service knows
nothing of CPUs.

**Host.** `host_id` owns the room: invitations, removing members, handing over. When the
host leaves, at once, or is away for too long, the longest-seated connected member gets the room, and
`host_epoch` goes up by exactly one. It stays none while nobody is connected. Who runs
the game's own host duties is the client's decision; `host_epoch` is there to act on each
change once.

**Reading the room.** The relay announces who is connected, as now. `seat_room` has the rest:
ask every 2 seconds in the lobby, and whenever the relay announces its members. There is no
long poll. `mode`, `visibility`, `capacity` and `compatibility` never change, another mode
is another room.

**Nicknames** are unique in a room, and the relay shows exactly the one the seat was reserved with,
whatever Hello says. So `nickname` in `members` here and in the relay's member list name the
same person, and that list has their MAC. There is no other seat-to-MAC mapping.

- Two are the same if they are equal after Unicode NFKC, lowercasing and NFKC again: `Pit`, `pit` and
  `Ｐｉｔ` are one nickname. It is shown as it was typed. Letters of different scripts that only look alike
  are not the same.
- Control, zero-width and direction-changing characters are refused, and a space at either end.
- A seat keeps its nickname while it is held. Its own reconnect never collides with it.
- The game's field holds 10 UTF-16 units. The client makes the shorter alias.

**Sign-in.** Listen on a free port on 127.0.0.1, call start, open `authorize_url` in
the browser. It comes back to `http://127.0.0.1:<return_port>/signed-in?code=...`, or `?error=...`.
Send `code` and `flow_secret` to finish. The code reaches only the computer the browser
runs on, so a sign-in link sent to somebody else gives the sender nothing.
Windows, Linux and macOS do this, Android is not in the launch. Linking and unlinking need a sign-in from the last 10 minutes.

## How a grant reaches the relay

The grant is 256 random bits, single use, and goes in the password field of the existing Hello.
No framing changes. It names the room by itself, so one relay port serves any number of rooms.
Refusals come as the existing `Refused` text. A session or seat token must never go there,
the relay refuses both without passing them on.

`relay.transport` says how to connect:

- **`tls`**: TLS 1.3 and nothing older, then the room protocol as it is. Send `server_name` as SNI
  and check the certificate for it, against the system's trusted roots. ALPN is `uprising-room/1`.
- **`tcp`**: only for a relay on 127.0.0.1 or ::1. Refuse it with any other host.

There is no fallback. A client that can't do what `transport` says doesn't connect, and never sends
a grant over plain TCP to another computer. Neither the service nor the relay can be
configured to allow it. Beyond loopback the service itself speaks only HTTPS, TLS 1.3 too.

Rooms with a fixed password, for a LAN or direct connection, are separate. They stay plain TCP,
know nothing of the service, and refuse anything that starts with `kiug_`.

To test TLS against certificates of your own, give the client an extra trusted root, in
tests and development builds only. Never turn the check off.

## Too much at once

Any request can be answered `429 rate_limited`, with `retry_after_ms` and the same in whole seconds as
`Retry-After`. Nothing was done, so the same request can be sent again after that time, and not before.
The reason says what there was too much of: `requests`, `sign_in`, `create_room`, `reserve`, `join`,
`search`, `guesses` (wrong codes and passwords), `invite`, `friend_requests`, `discover_friends`, `reports`
or `code` (one invitation code, used by everybody together). There can be more reasons, treat them alike.
A client that asks as often as this document says never gets there, with six players in one home.
`503 unavailable` has the reasons `busy` and `too_slow`, for the service as a whole. What was asked for may
have been done then: send it again with the same request ID.

## Not used yet

Clients should handle this, no answer has it today: `expired` with reason `room`. A service without the
additions refuses rooms with visibility `friends` as `not_supported`.

## Decisions

Patrick approved v1 with these on 2026-12-22, they answer the questions of the first proposal.

1. The single-use grant goes in Hello's password. No framing change.
2. The client gets TLS 1.3 inside `room::Connection`, the relay and service their side. Loopback
   only until both have it. No plaintext fallback for grants.
3. A reconnect gets a new MAC and returns to the lobby in its seat. No mid-match recovery.
4. A lost host is replaced after 10 s, one who leaves at once.
5. The longest-seated connected member owns the room next. Owning it and the game's host duties are separate.
6. `profile` is opaque. The client makes it from game region, timing, gameplay rules and gameplay mods.
7. The mode is fixed, another one means a new room.
8. Nicknames are 1 to 32 characters, the client handles the game's shorter field.
9. Browser sign-in through loopback on Windows, Linux and macOS. No Android at launch.
10. Lobby polling every 2 s and on membership changes.

Read into them, and open to correction: how nicknames compare, that 2 minutes is a reservation's
whole life, and that nicknames serve as the seat-to-MAC mapping.
