# Public services, additions to contract v1

**Proposed on 2026-12-22, approved with changes by Patrick Mill on 2026-12-23**, after Codex's review for the client
(`75949a44`). They add operations and optional fields. A client that knows only the first v1 keeps working: its fixtures
are unchanged, and what it doesn't know it ignores. The schema lists the new operations under `additions`, their fixtures
say `"status": "addition"`, and a new field says so in its description.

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
  It only takes setups (`protocol` and `profile`) the operator listed as vanilla, others are refused as `not_vanilla`. The list
  comes with a release of the game client and is empty until one is certified, then the answer is `no_vanilla_profiles`. CPUs are the client's business, `humans` counts people only.
- **Latency**: time a TCP connection to the `relay` of each region from `service`, before asking.
- **Groups**: `reserve_group`, or `friend_ids` in quick join, takes a seat for the one who asks and keeps one for each friend for
  60 s, all or none. Each friend finds an invitation with `seat_for_ms` and takes the seat with `reserve`, or declines, which frees it at once. Everybody is checked on their own; a leader can't bring somebody the room wouldn't let in.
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
- quick join: it never puts the two together, nor two friends who come with somebody.

In **somebody else's room** they can meet. A block gives nobody a say over another host's room, and refusing would tell the
blocked one. A block doesn't remove anybody either. The one who blocked is warned, and the blocked one sees nothing:

- `blocked_player` in the listing, and `blocked` on the member in every answer that has the room, `reserve` first of all. No path skips `reserve` or what stands in for it.
- The first `join` with such a seat is refused as `blocked_player` unless `seen_revision` is the room's revision, so there is no grant before
  the player was shown who is there and agreed. If somebody came in between, look again. The client asks, with Cancel as the default, and Cancel is `leave`.
- If the blocked one comes later, `seat_room` says so at the next poll, and the client can offer to leave. Reconnecting isn't held up.

What can't be hidden: somebody blocked can compare with a second account, or come as a guest with a code they were given.

## Joining from Discord

For Discord's Join and Ask to Join buttons and its game invitations. The service never talks to Discord about any of this: the client
puts what `party` answers into the player's presence, and Discord hands the secret to the client of whoever is accepted,
maybe as that client starts.

**Publishing.** `party`, with the seat token of a connected member, says what to publish:

- `party_id` as Discord's party ID, the same for the whole room. It isn't the room's ID, and knowing it lets nobody in.
- `humans` and `capacity` as the party's size.
- `secret` as the join secret, this member's own. Publish one **only when it is there**, and no joinable presence otherwise.
  A client whose player **appears offline publishes no joinable presence at all**; the service gives it no secret either.
- Ask once connected, and again when the room's `revision` changes or the player's settings did. Send the `secret` you have, and the
  same one comes back as long as it works. Without it the answer has a new one, and the last one ends. Keep it in memory, never in a log.
- Clear the presence on leaving, on being removed, and when the seat is lost. While reconnecting, leave it as it is.

**Who gets one.** In public rooms every member. In others only the host, unless the host sets `members_invite` in `room_settings`, which is off at first.

**What it is.** `kiup1.<service_id>.<43 characters>`, 128 characters at most, random and kept only as a hash. It is no grant, token,
room ID or password. The middle part is the `service_id` from `service`: a client looks it up **among the services it already knows**, and
for any other says that this community isn't set up here. It never contains an address, and a client never connects anywhere because a secret said so.
A version it doesn't know (`kiup2.`) needs a newer game.

**How long.** For any number of people while the member it belongs to holds their seat, so also while they reconnect. It ends for good when they leave
or are removed, when the room is locked or closes, when a code is revoked or rotated, when the host
removes somebody who came with it, and when they may not invite any more: another host in a
room where only the host invites, or `members_invite` turned off. It doesn't work while they appear offline.
Unknown and ended ones get the same answer, `expired` with reason `party`.

**Using it.** `resolve_party` shows the room, and `reserve` with `{"party_secret": ...}` takes a seat. From there it is `join` as always, which
gives the one short-lived grant. Everything that holds for a code holds here: capacity, compatibility, lock, password, suspension, being removed, blocks with their
warning before the grant, and the rate limits. Guests get into invite-only rooms, never into others (`account_required`). A friends-only
room takes confirmed friends of the **host**, others hear `not_friends`, whoever invited them.

**What to know.** A party secret can be passed on: whoever has it can use it, like a code. The service doesn't know or ask who it went to on Discord, and the
one who comes needs no Discord sign-in. Lock the room to end all of them at once.

## Rounds

All of this is optional and apart from playing. Nothing about joining, being ready, a rematch or who is host waits for
a round or fails because of one. A client that can't tell when a round starts leaves it out, and rooms work the same.

1. The host says `start_round` as the game starts one. The service notes who is connected, nobody is added later. `room.round` tells the others.
2. When it ends, each client sends what it saw. One result per seat and round, the same again is fine.
3. It is over when all who are still connected have answered, 30 s after the first result, 30 s after the next round starts, or after an hour.

**Unknown is left out**, never sent as 0. Only `completed` and the list of players are needed. A result is `won`, `lost`, `drew` or `left`.
`place`, 1 to 6, is for somebody who finished a free-for-all. CPUs have places too, so those of the people may have gaps and need not start at 1, and
two can share one. If a CPU won, nobody here `won`. With `light_vs_dark`, `left` or a round that was broken off, a `place` is refused.

What counts, from the results that came:

- Lengths may differ by 5 s from the one in the middle (`timing.round_tolerance_ms`). A result further off, or without the same `completed`, isn't part of the agreement.
- More than half of the people who started have to be part of it, and to say the same about each `outcome` and `place`. What fewer say stays unknown. If they contradict each other and no side has
  more than half, the round isn't counted.
- `kills`, `deaths` and `weapon` go by more than half of those who gave one for that player.
- A round that was broken off is never counted, whatever came with it.

The service checks what it can see: the round is this room's and open, the sender and exactly these players started it, the mode is the room's,
and it didn't last longer than it could have. **It can't check anything that happened in the game**: a relay forwards packets it doesn't
understand, and clients that agree can agree on something false. So nothing here gives rewards or rankings, and odd results are only flagged
for a moderator. Rules about the game itself are Codex's, see [service/rules/README.md](../service/rules/README.md).

**Statistics** are off until the player turns them on. Only sums are kept, only for that player to read. Turning them off deletes them at once.
Each figure has its own number of `rounds`, those that had it, for an average that doesn't count unknown as 0. `total` is null without any.

## Moderation

A report goes to the service the players met on, and no other; `report` says its name. Suspended accounts can sign in, see why, appeal once,
and delete the account. They can't use rooms as that account, friends or reports. A suspension is by one service and means nothing to another, or to anything offline.

## Decisions

1. Codex owns the vanilla list. None is certified, so it is empty. Synthetic profiles are for tests and the local setup only.
2. Round boundaries, kills, deaths and weapon names aren't known to be available, so all are optional.
3. `place` for free-for-all, beside the four outcomes.
4. A friend's seat is kept for 60 s and freed when they decline.
5. `why_not` with the compatibility is enough for the Screen.
6. The client asks before joining a room with somebody the player blocked.

`seen_revision` is how the service does its part of the sixth, and the client's side hasn't seen it yet. Codex also asked for the vanilla list on creating
and entering every public room. That isn't part of what was approved, so only quick join has it.
