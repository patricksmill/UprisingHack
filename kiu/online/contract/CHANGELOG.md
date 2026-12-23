# Contract change log

A field or operation that is added keeps the version. Anything a client written for
the previous state would get wrong takes a new version and a new folder beside `v1/`.
Change the schema, the fixtures and `src/lib.rs` together, and agree on it with
the client's side first.

## Joining from Discord, added 2026-12-23

The owner wants it in the first release. Additions only, see [PUBLIC.md](PUBLIC.md#joining-from-discord).

- Operations `Party` (`POST /v1/seat/party`) and `ResolveParty` (`POST /v1/parties/resolve`), both in `features`.
- `reserve` takes `{"party_secret": ...}`. New reasons `party` (with `expired`), `not_friends`, `not_connected`.
- `room_settings` takes `members_invite`, and `Room` has it when it is on.

## Not offered, decided 2026-12-23

Nothing in the schema or the fixtures changed.

- **`DiscoverFriends`, finding friends by a provider's friends list, is not offered.** No service lists it in
  `features`, and it answers `unavailable` with reason `not_supported`. Don't build a Screen for it. The account
  setting `discoverable` has no effect. Friend codes and both sign-ins stay.
- Requests can now be answered `rate_limited`, see [README.md](README.md#too-much-at-once).

## v1 additions, approved 2026-12-23

Changes to what was proposed:

- A result needs only `completed` and the players, everything else can be unknown. `place` for free-for-all.
- Statistics have the number of rounds behind each figure, and `drew` and `left`. `completed` is gone, only completed rounds count.
- `join` takes `seen_revision`, needed when somebody the player blocked is in the room.
- Quick join says `no_vanilla_profiles` while the operator has listed none.

## v1 additions, proposed 2026-12-22

Public services, all in [PUBLIC.md](PUBLIC.md). Nothing that was agreed changed.

- 38 operations: directory, quick join, groups, room settings, rounds, friends, presence, invitations, blocks,
  settings, account deletion, statistics, reports, moderation, and what a service says about itself.
- Optional fields on rooms, members, accounts and `reserve`.
- `create` with visibility `friends` works. Its fixture `friends_not_yet` stays, a service without this still says it.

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
