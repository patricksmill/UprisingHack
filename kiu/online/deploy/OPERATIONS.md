# Running the room service and its relay

**The live deployment is not done.** No server, domain, certificate or provider registration exists. The images
were never built where this was written, there is no Docker there: [`verify.sh`](verify.sh) does that on a clean
Linux machine, and until it passed somewhere, treat this guide as untested.

Two programs, each in its own image and released on its own:

| | Service | Relay |
|---|---|---|
| Does | accounts, rooms, invitations, moderation | carries the packets of the rooms |
| Open to players | 443/tcp, HTTPS | 24903/tcp, TLS 1.3 |
| Keeps | volume `data`: the database, `backups/` | nothing |
| Needs the other | to open rooms | to let anybody in |

They share the volume `relay-key`, with the key the relay shows to the service. Only one copy of each can run.

## What a deployment in US East needs

- **A machine**, Linux, x86-64 or arm64, with Docker 24 and Compose 2.20 or newer. The programs themselves took under
  20 MiB of memory each with 24 made-up players (see `HANDOFF-S4.md`), so 1 GiB and 1 or 2 processors are plenty to start. 10 GB of disk.
- **Bandwidth.** This decides the size. A room of six sends out 21 Mbit/s if every console sends the largest packet 60 times a
  second, and 4 Mbit/s with 256-byte ones. Both are **assumptions**, real game traffic was never captured. Plan with
  the first, and look at `uprising_relay_sent_bytes_total` with real games before paying for more.
- **Ports** 443/tcp and 24903/tcp open to everybody. Nothing else: no database, no metrics.
- **A domain** with two names, here `rooms.example` and `relay.example`. They can lead to the same address.
- **Certificates** for both names from a public authority. The client has to support TLS 1.3 to the relay.
- **A Discord application**, for signing in with Discord and for joining games from Discord, one for both. For signing in it needs `https://rooms.example/v1/auth/discord/callback` as its redirect,
  and its client secret in a file. Joining needs only its public ID, in the game client.
  Steam needs no registration. Neither needs any permission for friends. See [PROVIDERS.md](../service/PROVIDERS.md).
- **Somewhere else** for copies of the backups, and somebody who moderates.

## First start

Everything below runs in `kiu/online/deploy`.

1. `cp .env.example .env`, and set `SERVICE_NAME` to the service's name.
2. `cp files/service/service.example.toml files/service/service.toml` and
   `cp files/relay/relay.example.toml files/relay/relay.toml`, and change every "example" in them.
3. Put `fullchain.pem` and `privkey.pem` for each name into `files/service/` and `files/relay/`, and Discord's client secret into
   `files/service/discord-secret.txt`. The programs run as user 10001 and need to read them, nobody else does:
   `sudo chown -R 10001:10001 files/service files/relay && sudo chmod -R go= files/service files/relay`
4. `docker compose build && docker compose up -d --wait`
5. From another computer, `curl https://rooms.example/v1/service` says the community's name.
6. Sign in with the game, then make that account the first administrator with its friend code:
   `docker compose exec service uprising-service --config /config/service.toml --make-admin <friend code>`

Git ignores the config, certificates and secrets. They are mounted, never built in. After a change to a config:
`docker compose restart service` or `relay`.

Below, `SERVICE` stands for `docker compose exec service uprising-service --config /config/service.toml`.

## Certificates

Both programs look at their files again within a minute and use a new certificate for new connections. **Nobody in a room is
disconnected, and nothing has to restart.** A certificate and key that don't belong together, as in the middle of a
copy, are left alone with a warning, and the old one stays. As a deploy hook of certbot, for each of the two folders:

```sh
install -o 10001 -g 10001 -m 600 "$RENEWED_LINEAGE/privkey.pem" files/service/privkey.pem.new
install -o 10001 -g 10001 -m 600 "$RENEWED_LINEAGE/fullchain.pem" files/service/fullchain.pem.new
mv files/service/privkey.pem.new files/service/privkey.pem
mv files/service/fullchain.pem.new files/service/fullchain.pem
```

certbot's `live/` holds links that lead nowhere inside a container, so copy the files as above.

## Upgrades and going back

1. `SERVICE --backup /data/backups/before-<version>.sqlite`
2. Set `UPRISING_VERSION` in `.env` to a new name, then `docker compose build`. The old images stay under their old name.
3. `docker compose up -d --wait`

Restarting the **service** disconnects nobody: rooms play on, and only joining and inviting wait.
Restarting the **relay** ends every connection. Seats are held for 60 seconds, so clients that reconnect get theirs back.
Do that when few are playing. The two can be upgraded one after the other, the service first.

A service that finds an older database copies it to `data/backups/before-upgrade-…` and then upgrades it. One
that finds a **newer** database refuses to start and touches nothing. So to go back past an upgrade of the database, set the old
`UPRISING_VERSION`, and restore the copy as below. What happened since the copy is lost. Without
an upgrade of the database, the old `UPRISING_VERSION` is all it takes.

## Backups

`SERVICE --backup /data/backups/<name>.sqlite` copies the database while everything runs, and checks the copy. It never
overwrites a file. Run it every day from a timer, and take copies off the machine:
`docker compose cp service:/data/backups/<name>.sqlite .` They hold accounts and moderation, so keep them as safe as the
database, and **delete them after a time you promise players**: a deleted account is still in an older backup.

To restore:

```sh
docker compose stop service
docker compose run --rm --no-deps service --restore /data/backups/<name>.sqlite
docker compose up -d --wait service
```

The database that was there is kept in `backups/replaced-…`. Everybody has to sign in again, and open rooms are gone. Accounts deleted,
people blocked and suspensions made **since the backup** are undone: go through the log and repeat what matters.

## The relay's key

Nothing here is signed: sessions, seats and grants are random and stored as hashes, so there is no signing key to
rotate. The one long-lived secret of ours is the key the relay shows to the service.

- To rotate it: `SERVICE --rotate-relay-key`. The old one is good for another hour, and the relay picks up the new one by itself.
- If it leaked: `SERVICE --rotate-relay-key --keep-old-minutes 0`.

Discord's client secret is replaced in Discord's portal and in its file, then `docker compose restart service`.

## When something is down

| What | What players notice | What to do |
|---|---|---|
| Service | Rooms play on. No signing in, joining, inviting or reconnecting | `docker compose logs service`, restart. Rooms are still there |
| Relay | Everybody is disconnected. Clients reconnect within 60 seconds, later the seats are gone | restart it. No room can be opened meanwhile (`relay_offline`) |
| The way between them | Rooms play on, nobody new gets in | the relay's `--health` says `does NOT answer`; check `url`, the certificate, the key |
| Steam or Discord | No signing in with it. Whoever is signed in stays | wait |
| Database damaged or lost | The service doesn't start or says so in `--health` | restore a backup |
| Everything | LAN, direct and fixed-password rooms work as always | they need nothing from here |

## Watching it

`SERVICE --health` and `--metrics`, and for the relay
`docker compose exec relay uprising-relay --config /config/relay.toml --health`. Docker asks for the health itself and shows it
in `docker compose ps`, but does not restart a program for it.

The numbers are in the text format of Prometheus, without names, addresses, codes or IDs. They answer inside the container
only. To collect them, set `[status] listen` to an address of a private network and `not_private = true`. Never publish the port.
Worth an alarm:

- `uprising_service_database_works` or `uprising_relay_service_answers` is 0
- `uprising_service_relay_silence_seconds` over 60, `uprising_service_chores_age_seconds` over 60
- `uprising_service_answers_total{status="5xx"}` grows
- `uprising_service_limited_total{limit="guesses"}` grows quickly: somebody is trying codes
- `uprising_relay_held_off_milliseconds_total` grows: real games need more than `member_bytes_per_second`
- `uprising_service_reports_open` isn't going down

Logs name rooms and their members by number, never tokens or codes. A room's name is in them, and players choose it.

## Limits

How much one address and one person may do is in `[limits]`, with defaults in `service/src/limits.rs` and `config/example.toml`.
An address stands for a whole home, and an IPv6 one for its /64 network. Six players in one home stay well under
all of them. For many more behind one address, a school or an event, raise the `address` half.

- **Docker has to pass on real addresses.** Its usual rules do. With `userland-proxy` doing the work (rootless Docker, or IPv6 to an IPv4
  container) everybody looks like one address and shares its limits. Look at the numbers in `limited_total` after the first evening.
- With a proxy of your own before the service, list its address in `trusted_proxies`. Without that its `X-Forwarded-For` is ignored.
- This doesn't stop a flood that fills the line. That takes the hosting provider.

## Moderation

Moderators work in the game's client or through the operations in [PUBLIC.md](../contract/PUBLIC.md): read reports, close them, suspend and lift, answer
appeals. Administrators also appoint moderators, and the first one comes from `--make-admin`. Everything they do is in the
audit log, which can't be edited. Suspending ends the account's sessions and seats. How long things are kept is in
`[retention]`; the times there are proposals until the owner has confirmed them.

## A relay by itself

For rooms with a fixed password, without service, accounts or internet:

```sh
cp files/relay-only/relay.example.toml files/relay-only/relay.toml   # and change the passwords
docker compose -f compose.relay.yml up -d --wait
```

These rooms are **plain text**. Compose opens them to this computer only. `ROOM_A_PUBLISH=192.168.1.10:24901` opens one to a LAN. Don't open
them to the internet, use a VPN.

## Checking a machine first

`./verify.sh` builds the images, starts them with throwaway secrets, checks them from outside, tests
restarts, backup and key rotation, and removes only what it made. It leaves Docker's build cache and the two base images.
Behind an HTTPS proxy:

```sh
HTTPS_PROXY=http://proxy.example:3128 BUILD_CA_FILE=/path/to/proxy-root.pem ./verify.sh
```

Docker's daemon pulls the base images itself and needs the proxy and root in its own settings.
