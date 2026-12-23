# S4 handoff: operations, and joining from Discord

Limits, backups, packaging and measurements on top of [S3](HANDOFF-S3.md), and the service's part of joining a game from Discord.

**The live deployment is not done**, nothing was published, and no real provider or game was involved. The images were built
and checked on Linux with [`deploy/verify.sh`](deploy/verify.sh), all 20 steps, on throwaway secrets: [see below](#on-linux-in-containers).

| Commit | |
|---|---|
| `158347d5` | Contract: `rate_limited`, and finding friends through a provider is not offered |
| `d00b6771` | Limits, backup, health, packaging, guides |
| `124aaf62` | **Contract: joining from Discord** |
| `12878ceb` | Contract: two more refusals in the fixtures, one more reason for a secret to end |
| `87833997` | The service's part of it |
| `8cfba039` | Two fixes from the Linux run: the first backup makes its folder, and a setting for the open file limit |
| `f5e58a6c` | A check that asked too often no longer runs into the limits |

All on the branch `claude/multiplayer-services`. Codex builds against `12878ceb`.

## On a clean Linux machine

```sh
kiu/online/deploy/verify.sh
```

Behind an HTTPS proxy with a root of its own: `HTTPS_PROXY=http://proxy:3128 BUILD_CA_FILE=/path/root.pem kiu/online/deploy/verify.sh`. Docker's daemon
pulls the two base images itself and needs both in its own settings. For a proxy on the machine's own loopback add `BUILD_NETWORK=host`. `--keep` leaves everything there to look at.
If Docker may not set the open file limit ("error setting rlimits"), set a lower `UPRISING_OPEN_FILES`.

It has 20 steps with PASS or FAIL each: images, walkthrough with a join as from Discord, two rooms of six, service and relay restarts, backup, a lost
database, a new key, stopping, and a relay by itself. [OPERATIONS.md](deploy/OPERATIONS.md) is the guide, [CI.md](deploy/CI.md) has the commands for the workflows Codex owns.

## What is there now

- **Limits** per address, per person and per code, on requests, connections, handshakes and bandwidth. Six players behind one address
  doing everything for an hour stay under all of them. `X-Forwarded-For` counts only from addresses in `trusted_proxies`.
- **Backup** while running, **restore** while stopped, a copy before each database upgrade. A database from a newer version is refused untouched.
- **A new relay key** or **new certificates** disconnect nobody. Nothing here is signed, so there is no signing key; the relay's key is the one there is to rotate.
- **Health and numbers** inside the container only, without names, addresses, codes or IDs.
- **Joining from Discord:** [PUBLIC.md](contract/PUBLIC.md#joining-from-discord). The buttons and the Discord app are the client's part.
- **Finding Steam friends is off everywhere**, as Patrick decided. No config asks for a Web API key, and by default Steam is never asked. The code is still there for its tests.

## What was run

On Windows, 2026-12-23, on `87833997` unless it says otherwise:

| What | Result |
|---|---|
| `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings` | clean |
| `cargo test --locked`, each package | 232 passed, 0 failed, 1 ignored (it only describes the game's own server) |
| Repeats: `party` 15 times, `rooms` 10, `backup` 8, relay `limits` and `tls` 5 each | 597 passed, 0 failed |
| Release walkthrough, twice over plain TCP, and twice over HTTPS and TLS on a database from S2, which was upgraded with a copy | passed |
| Codex's `external_relay` with their code at `1816b486`, twice on each of two fixed-password rooms | 4 passed |
| `deploy/measure.py` | below |
| `verify.sh` with a **stand-in for Docker** that builds and starts nothing | 20 of 20, and a failure in one step ends in FAIL. This checks the script's own flow and the configs it writes, nothing else |

Failed on the way, and fixed:

- `verify.sh` took a step that passed for a failed one. The stand-in found it.
- My limit on finding friends was too low for an existing test. The limit was raised, not the test.
- The test that every operation is used expected `DiscoverFriends`. It is now the one named exception, with a test of its own that it is refused.
- A relay test sends several MB at once, far more than a console does, and ran into the new bandwidth limit. That test and the one with a stalled member run without that limit; it has its own tests.

### On Linux, in containers

2026-12-23, x86-64 Ubuntu 24.04 with Docker 29.10.1 and Compose 5.8.1, from a fresh clone, behind a proxy, with
`UPRISING_OPEN_FILES=20000` because that machine allows no more:

| What | Result |
|---|---|
| `cargo test --locked` for the workspace, on `8cfba039`, not in a container of ours | 233 passed, 0 failed, 1 ignored |
| `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, same commit | clean |
| `verify.sh` on `f5e58a6c`, three times | 20 of 20 each time, `RESULT: PASS` |

What earlier runs of `verify.sh` found:

- **A real fault:** on a new deployment `--backup /data/backups/…` failed, because nothing had made the folder. The service makes its own folder now, and no other, with a test.
- The default open file limit of 65536 can't be set everywhere. It is a setting now.
- Once, the service restart step failed on the invitation limit. The check made a new code every 20 ms while the relay noticed the service again. It uses one code now; the limit is unchanged.

## Measurements

Release programs on one PC (Ryzen 5 5600, 32 GB, Windows 11), everything over loopback, so without any real network. Service over HTTPS, relay over TLS 1.3, the game's
own client code in the clients. **The traffic is an assumption**: nobody has recorded what the game sends. Taken were 60 packets a second from each of six
players to everybody, with 1478 bytes, the most `uds.rs` lets a console send, and with 256.

| | |
|---|---|
| One room of six, 1478 bytes | 10,800 of 10,800 packets arrived in order. Relay: 0.53 MB/s in, **2.7 MB/s (21 Mbit/s) out** |
| The same, 256 bytes | all arrived. 0.09 MB/s in, 0.46 MB/s (3.7 Mbit/s) out, plus TLS and TCP |
| Four rooms of six at once, 1478 bytes | 43,200 of 43,200, none in another room. 10.7 MB/s out, about a third of one core |
| Memory at most | service 13 MiB, relay 14 MiB |
| One way from client to client, median and 99th percentile | relay with TLS 0.18 and 0.25 ms, relay with plain TCP 0.08 and 0.11 ms, the game's own room without a relay 0.09 and 0.14 ms |
| Service restarted | rooms played on, 319 packets with never more than 17 ms between two; new players could join afterwards |
| Relay restarted | everybody was cut off, and had the same seat back 5.2 s later, 3 s of which it was down on purpose |
| Relay without the service | rooms go on, nobody new gets in, `--health` says so |
| Fixed rooms with no service at all, two of six | 21,600 of 21,600 |

So the relay adds well under a millisecond, and the distance to it is what players will feel. Windows counts processor time coarsely, so take that one as a rough figure.

## Not run, or not known

- **A real server.** The Linux run was on one machine with made-up certificates and sign-ins. macOS and ARM were not tried.
- **The real Discord, Steam and game.** The join from Discord was tested from the secret on, not with Discord's app.
- **More than 24 players**, a real network, and hours of running. How many rooms a server takes is not known beyond that.
- A flood that fills the line is for the hosting provider. If Docker hides players' addresses, all share one address's limits; the guide says when.
- Fixed-password rooms are plain text, for a LAN or VPN only.
- A restored backup brings back accounts deleted since, and undoes blocks and suspensions made since.
- A party secret can be passed on, like a code. Locking the room ends all of them.
- The limits of [S3](HANDOFF-S3.md) stand: guests who were removed, second accounts, statistics resting on what clients say. One relay and one region.

## For Patrick to decide

1. **Do Discord invites end when a code is revoked or changed?** Now they do, for the whole room, and also when it is locked.
2. **How long things are kept**, the table in [HANDOFF-S3.md](HANDOFF-S3.md). Backups need a time too: deleted accounts are still in them.
3. **Vanilla list on every public room**, or on Quick Join only, as now.
4. **For going live:** a server in US East, a domain with two names and certificates, a Discord application, who moderates, and a privacy policy. [OPERATIONS.md](deploy/OPERATIONS.md) has sizes and ports.
5. **Recording real traffic** of one match before paying for bandwidth, since the size of the server depends on it.
