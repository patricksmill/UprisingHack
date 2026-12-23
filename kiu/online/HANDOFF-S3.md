# S3 handoff: public services

Public rooms, friends, blocking, moderation and private statistics on top of [S2](HANDOFF-S2.md).

**Only ever run on one computer, with made-up accounts and no game.** Nothing is deployed, no real provider was contacted, and
there are no rate limits yet, so it isn't ready for the internet. That is S4.

| Commit | |
|---|---|
| `6c5dd523` | Contract additions as proposed |
| `3545c13f` | **Contract as approved** with Patrick's decisions of 2026-12-23. The one to build against; `a6a450c4` only repairs a link in it |
| `a6a450c4` | The service |

All on the local branch `claude/multiplayer-services`, not pushed.

## Start it

The same as S2, in `kiu/online`:

```
cargo run --release --locked -p uprising-local
cargo run --release --locked -p uprising-local --example walkthrough
```

The walkthrough now goes through private and public sessions. An S2 database is upgraded when the service opens it, and an older
service then refuses it, so copy `data/` first to go back.

The first admin is made at the computer, the service can be running:

```
cargo run --release --locked -p uprising-service -- --config config/service-local.toml --make-admin <friend code>
```

## For the client

The rules are in [contract/PUBLIC.md](contract/PUBLIC.md), the 38 new operations in `contract/v1/`. The first 17 fixtures are unchanged.

- **Ask before joining somebody blocked.** `reserve` says who is there. The first `join` is then refused as `conflict`/`blocked_player`
  unless `seen_revision` is the room's revision. Codex hasn't seen this field yet. An account that never blocked anybody never meets it.
- **Quick join** needs the list of vanilla setups in `[[matchmaking.vanilla]]`, pairs of `protocol` and `profile`. Without one it answers `no_vanilla_profiles`.
  The local config has two synthetic ones, for tests only.
- **Rounds are optional.** Leave out what the client can't tell, never send 0 for it.
- `GET /v1/service` says what a service has. Rules about the game go into [service/rules](service/rules/README.md).

Where this differs from Codex's review (`75949a44`): Codex asked for the vanilla list on creating and entering every public room, by any path. What Patrick
approved has it for quick join, so only quick join does it.

## What was run

On Windows, 2026-12-22, on `a6a450c4`:

| Command | Result |
|---|---|
| `cargo fmt --check` | Clean |
| `cargo clippy --locked --all-targets -- -D warnings` | Clean |
| `cargo test --locked`, one run for each package | 185 passed, 0 failed, 1 ignored |
| The ignored one by itself (S1's proof that the original server stalls) | Passed |
| The service's integration tests five more times, `uprising-local`'s three more | 415 and 42 passed, 0 failed |
| Release programs started apart, then the walkthrough twice | Both passed. It ran on the database the S2 programs had left, which went from version 1 to 2 |
| S1's smoke test on the release relay, fixed-password rooms | Passed on both ports |
| The service set to listen beyond this computer without TLS | Refused to start, as it should |
| Codex's `external_relay` at `df0213d0`, on the S2 relay's fixed-password rooms, twice on each port | 4 passed. The relay hasn't changed since |

On the way, three new tests failed at first. All three were mistakes in the tests: a clock that stood still, a sign-in used twice, and a
fourth account that had also agreed to be found. No check was loosened for it.

| Path | What |
|---|---|
| `service/tests/find.rs` | Directory, quick join, groups, invitations, locks, passwords, codes, removal; 12 quick joins and 4 groups at once |
| `service/tests/people.rs` | Friends, presence, blocking on every path, both ways, answers compared whole; deleting an account |
| `service/tests/moderation.rs` | Who may do what, suspensions, appeals, the log, ways around a suspension |
| `service/tests/rounds.rs` | Unknown figures, places, agreement, consent, a rematch without results |
| `service/tests/upgrade.rs` | An S2 database keeps every row; rooms work with everything about rounds deleted; a guest's seat smuggled into a public room is refused at the relay |
| `local/tests/communities.rs` | Two deployments share nothing, and one goes on while the other is down |
| `local/tests/session.rs` | All 55 operations that succeed against the schema, and no secret in the log or database |

**Simulated:** Steam (sign-in and friends list), Discord, every account, the vanilla setups, and all round results. Packets went through the real relay with the game's own `room::Connection`, but no game was running.

## What it doesn't do

- **A removed guest** can't get back on the code they came with, which ends for everybody who hasn't used it. Guests have no account, so one who is given *another* code gets in.
  A removed account is kept out whatever code it has, but its owner could sign out and be a guest with another code. Blocks and suspensions have the same limit.
- **A new account** gets around blocks, and around a suspension too if it comes from a new Steam or Discord account.
- **A blocked player can find out** by comparing with a second account, or as a guest with a code. No answer tells them.
- **A result proves nothing.** Clients that agree can agree on something untrue. It only changes private sums, there are no rankings.
- **No rate limits:** guessing passwords, asking for friends, reports and keeping seats for groups are only limited per account, or not at all.
- One relay and region for each service. Quick join's order by latency is only tested as arithmetic.
- Moderation has no screen, only the API. The audit log can't be changed through the service, but whoever has the database can.
- Backups, abuse protection and running it for real are S4.

## For Patrick to decide

None of it is urgent, each has a working default.

1. **How long things are kept** (`[retention]`, in days). Is this right?

| What | Now |
|---|---|
| Who was in a room, to report or block them afterwards | 1 day |
| Friend requests nobody answered | 30 days |
| Oddities about rounds | 30 days |
| Closed reports | 90 days |
| Ended suspensions | 365 days after they end |
| Audit log | 365 days |
| Statistics | 365 days after the last round, or at once when turned off |

2. **Vanilla list on every public room**, as Codex asked, or on quick join only, as now? With it, no public room can exist until Codex has certified a setup.
3. **A Steam Web API key and a privacy policy** before finding friends works for real. See [PROVIDERS.md](service/PROVIDERS.md).
4. **5 seconds** is how far clients may differ about the length of a round (`round_tolerance_ms`). Codex should confirm it with real matches.
