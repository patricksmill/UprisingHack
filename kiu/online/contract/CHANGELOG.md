# Contract change log

A field or operation that is added keeps the version. Anything a client written for
the previous state would get wrong takes a new version and a new folder beside `v1/`.
Change the schema, the fixtures and `src/lib.rs` together, and agree on it with
the client's side first.

## v1, agreed 2026-12-22

Changed since the proposal:

- `relay.transport` can be `tls`, with `server_name`. `tcp` only names a loopback address, the
  operator's exception for plain text is gone.
- How nicknames compare, and that they tell which MAC a seat has.
- The durations are settled and configurable. A reservation lives 2 minutes at most, in total,
  as proposed.
- Reconnecting returns to the lobby. Mode never changes. Polling every 2 seconds.

## v1, proposed 2026-12-22

- Rooms: create, list, resolve invite, reserve, join, reconnect, leave, read.
- Host: create and revoke invitations, hand over the room, remove a member.
- Accounts: start and finish a sign-in, read the account, unlink, sign out.
