# What Steam and Discord sign-in need

**No real provider was contacted.** No application was registered, no key exists, and
nobody signed in to Steam or Discord. Everything was tested against the stand-ins in
`test-providers/`, written from the public documentation below, read on 2026-12-22.
Before real use, someone has to do the setup here and try each provider once for real.

## What the project's owner has to do

| | Steam | Discord |
|---|---|---|
| Register | Nothing for sign-in itself | An application in the [developer portal](https://discord.com/developers/applications) |
| Secret | None | Client secret, in a file beside the service, never in the repository |
| Address to register | None. Steam shows players the site they sign in to, taken from `public_url` | `<public_url>/v1/auth/discord/callback`, exactly, in the application's OAuth2 redirects |
| Permission asked of the player | None, it only tells the SteamID | Scope `identify`: ID, name and avatar. No email, friends or servers |
| Address of the service | A real domain with HTTPS | The same |

Then in the service's config, instead of the test addresses of `config/service-local.toml`:

```toml
public_url = "https://rooms.example"

[steam]            # empty: the real addresses are the defaults

[discord]
client_id = "<the application's ID>"
client_secret_file = "discord-secret.txt"
```

A provider without its section is off, so either can come first.

Both work with a desktop client as they are: the browser goes to the service, the service
checks the answer with the provider and sends the browser to the game on `127.0.0.1` with a
one-time code. The game never sees a provider's token.

## Steam

- How: OpenID 2.0, [Steam's documentation](https://partner.steamgames.com/doc/features/auth)
  ("Using OpenID with Steamworks") and [the Web API page](https://steamcommunity.com/dev);
  the protocol is [OpenID Authentication 2.0](https://openid.net/specs/openid-authentication-2_0.html).
- What we get: a SteamID, and that the browser is signed in to it. Nothing else.
- **To confirm with a real sign-in:** the documentation names `https://steamcommunity.com/openid`
  as the provider. The endpoint in the defaults, `https://steamcommunity.com/openid/login`, is
  from common knowledge and not from those pages. They also write the identity with `http` in one
  place and `https` in another; the service accepts `https` only. Both are settings
  (`endpoint`, `identity`), and a wrong one refuses everybody rather than letting anybody in.
- Names and avatars: [`ISteamUser/GetPlayerSummaries`](https://partner.steamgames.com/doc/webapi/ISteamUser)
  with a Web API key. Its [terms](https://steamcommunity.com/dev/apiterms) limit it to 100,000 calls a
  day, want the key kept secret, and want players told what is stored about them. Not built.
- Not used: session tickets (`GetAuthTicketForWebApi`). They need an AppID, and the project has none.

## Discord

- How: OAuth 2 authorization code with PKCE (S256), [Discord's documentation](https://docs.discord.com/developers/topics/oauth2.md);
  then [the user](https://docs.discord.com/developers/resources/user.md), once.
- `iss` is checked on every answer. The access token is handed back to Discord right
  after that one question and never stored; the refresh token isn't used.
- [Limits](https://docs.discord.com/developers/topics/rate-limits.md): 50 requests a second for an
  application, and 10,000 invalid ones in 10 minutes before the address is blocked for a while. One sign-in is 3 requests.

## Finding friends

Not offered, decided on 2026-12-23. No service asks Steam or Discord for a friends list, no Web API key and no
friend permission is needed, and `/v1/friends/discover` answers `not_supported`. Players add each other
by friend code, whatever they signed in with.

The code for Steam's list is still there and tested against the stand-in, switched off. Discord's was never built.
Offering it one day would take a Web API key, a privacy policy, and [Steam's terms](https://steamcommunity.com/dev/apiterms).

## Joining from Discord

The Join and Ask to Join buttons and Discord's game invitations are the game client's part: it tells the Discord app on the player's
computer what `party` answers, and gets a secret back when somebody is accepted. **The service sends Discord nothing for it**
and needs no permission or token. See [PUBLIC.md](../contract/PUBLIC.md#joining-from-discord).

It needs a Discord application, whose ID is public and goes into the client. The application for signing in can be the same one.
Its client secret stays with the service and has nothing to do with this. Whoever joins needs no Discord sign-in here.
Nothing of this was tried with the real Discord.

Invitations and presence are the service's own. Showing them inside Steam isn't built.

## What is stored

Provider, its ID for the player, the name and avatar address it gave (Discord only), and when
it was linked. Unlinking deletes that, and so does deleting the account. A suspended account that is deleted leaves a hash of
its provider IDs until the suspension ends. A public service also needs a privacy notice.
