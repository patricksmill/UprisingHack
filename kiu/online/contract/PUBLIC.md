# Public services, additions to contract v1

**Proposed on 2026-12-22, not agreed yet.** They add operations and optional fields. A client that knows only
the agreed v1 keeps working: its fixtures are unchanged, and what it doesn't know it ignores. The schema lists
the new operations under `proposed`, their fixtures say `"status": "proposed"`, and a new field says so in its description.

## New fields on what there was

- `RoomSummary.locked` and `.password`, absent when false. `Room.round`. `Member.blocked`, only for the one who blocked them.
- `ReserveRequest.password`, and `target` can be `{"invitation_id": ...}`.
- `Account.profile`: friend code, name, appearing offline, being found, role.
- `create` takes visibility `friends`. New reasons where a seat is refused: `password_required`, `password_wrong`, `locked`, `removed`, `suspended`.

## Rooms

| Visibility | Who sees it in the directory | Who gets in |
|---|---|---|
| `public` | Every account | Every account |
| `friends` | Confirmed friends of whoever is host now | The same |
| `invite` | Nobody | Holders of a code, guests included, and friends the host invites |

- **Directory**: rooms with somebody connected, on a relay that reports. A listing counts for `fresh_for_ms`; after that, or
  when the service doesn't answer, never show it as live. A room that doesn't fit is there with `why_not`. The service
  can't read `profile`, so for `profile` compare the two to say whether it is the game region, timing or mods.
- **Quick join** takes public rooms with the same mode and compatibility, no lock and no password. Lowest latency first (in steps
  of 25 ms, so a slightly nearer room doesn't beat a fuller one), then the fullest, then the oldest. If none fits, `offer` is what to `create`.
  The operator can list the profiles that count as vanilla; others are refused as `not_vanilla`. CPUs are the client's business, `humans` counts people only.
- **Latency**: time a TCP connection to the `relay` of each region from `service`, before asking.
- **Groups**: `reserve_group`, or `friend_ids` in quick join, takes a seat for the one who asks and keeps one for each friend for
  60 s, all or none. Each friend finds an invitation with `seat_for_ms` and takes the seat with `reserve`. Everybody is checked on their own; a leader can't bring somebody the room wouldn't let in.
- **Lock** keeps everybody new out, invited or not, and gives up kept seats. **Password** applies to everybody new except friends the host invited by name.
  Neither touches members and their reconnects.
- **Removing** somebody bars their account from the room and ends the code they came with, for everybody who hasn't used it yet. Inviting
  them by name lets them in again. A guest has no account, so one who is given *another* code gets in again.
- **Rotating** gives an invitation a new code. The old one is unknown from then on.

## People

- A friend code is permanent and says nothing else. A friendship takes both sides.
- Say `presence` every 30 s while signed in; 90 s without it is offline. Being connected to a room counts too. Appearing offline looks exactly like it, and shows no room.
- `Friend.room` is there only if the one asking could join it by its ID. For an invite-only room it just says `in_room`.
- **Being found** through a provider needs both people to have turned it on. It asks the provider when the player asks, and keeps nothing.
  Steam only: Discord gives friends lists only to applications approved for its Social SDK.

**Blocking** ends the friendship, requests and invitations between the two, and from then on each is missing from the other's:

- directory and `friends`, if the other is the host: the room answers as if it didn't exist, by ID, code or invitation;
- requests: one sent to somebody who blocked you looks sent and stays unanswered;
- quick join: it never puts the two together.

In **somebody else's room** they can meet. A block gives nobody a say over another host's room, and refusing would tell the blocked one. The one who blocked is warned:
`blocked_player` in the listing, `blocked` on the member. The blocked one sees nothing. A block doesn't remove anybody who is already in a room.
What can't be hidden: somebody blocked can compare with a second account, or come as a guest with a code they were given.

## Rounds

1. The host says `start_round` as the game starts one. The service notes who is connected. Everybody sees it in `room.round`.
2. When it ends, each client sends what it saw. One result per seat and round, the same again is fine.
3. When all who are still connected have answered, or 30 s after the first, it is over. More than half of the people who
   started it have to agree for it to count, once.

The service checks what it can see: the round is this room's and open, the sender and exactly these players started it, the mode is the room's,
and it didn't last longer than it could have. **It can't check anything that happened in the game**: a relay forwards packets it doesn't
understand, and clients that agree can agree on something false. So nothing here gives rewards or rankings, and odd results are only flagged
for a moderator. Rules about the game itself are Codex's, see `service/rules/README.md` once the code is there.

**Statistics** are off until the player turns them on. Only sums are kept, only for that player to read. Turning them off deletes them at once.

## Moderation

A report goes to the service the players met on, and no other; `report` says its name. Suspended accounts can sign in, see why, appeal once,
and delete the account. They can't use rooms as that account, friends or reports. A suspension is by one service and means nothing to another, or to anything offline.

## Questions for Codex

1. Which profiles are vanilla? The operator needs the list for each release.
2. Can the client tell, at the same moment for everybody, that a round started and ended, and for each human the outcome, kills and deaths? Which names do weapons get (`^[a-z0-9_]+$`)?
3. Is "won, lost, drew, left" enough for both modes, or does free-for-all need a place?
4. Is 60 s enough for a friend to answer an invitation with a seat, with the game running?
5. Is `why_not` with the compatibility in the listing enough for the "specific reason" on the Screen?
6. Should the one who blocked be asked before joining a room with `blocked_player`? The service leaves it to the client.
