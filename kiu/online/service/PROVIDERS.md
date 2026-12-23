# What Steam and Discord sign-in need

**No real provider was contacted.** No application was registered, no key exists, and
nobody signed in to Steam or Discord. Everything was tested against the stand-ins in
`test-providers/`, written from the public documentation below, read on 2026-12-22.
Before real use, someone has to do the setup here and try each provider once for real.

## What the project's owner has to do

| | Steam | Discord |
|---|---|---|
| Register | Nothing for sign-in itself | An application in the [developer portal](https://discord.com/developers/applications) |
| Secret | None for sign-in. For finding friends a Web API key, in a file beside the service, never in the repository | Client secret, in a file beside the service, never in the repository |
| Address to register | None. Steam shows players the site they sign in to, taken from `public_url` | `<public_url>/v1/auth/discord/callback`, exactly, in the application's OAuth2 redirects |
| Permission asked of the player | None, it only tells the SteamID | Scope `identify`: ID, name and avatar. No email, friends or servers |
| Address of the service | A real domain with HTTPS | The same |

Then in the service's config, instead of the test addresses of `config/service-local.toml`:

```toml
public_url = "https://rooms.example"

[steam]            # empty: the real addresses are the defaults
# api_key_file = "steam-key.txt"   # finding friends is off without it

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

Read again on 2026-12-22 for S3. Only Steam's is built, and it only ran against the stand-in.

**Steam**: [`ISteamUser/GetFriendList`](https://partner.steamgames.com/doc/webapi/ISteamUser) at
[`api.steampowered.com`](https://partner.steamgames.com/doc/webapi_overview), with a Web API key. It answers 401 when
the player's friends list isn't public. The [terms](https://steamcommunity.com/dev/apiterms) allow it with conditions:

- Data about a player only when that player asks: the service asks once, for the one who pressed the button. Nothing is fetched on a timer.
- Tell players what is stored, and have a privacy policy: no friends list is stored, but the policy has to be written before real use.
- Keep the key secret. It is read from a file, sent to Steam only, and never logged.
- At most 100,000 calls a day. There is no limit in the service yet, that is S4.

Two people only find each other if **both** turned on being found (it is off at first), and neither has blocked the other. Nobody else on the list is
named, or told that they were looked for.

**Discord**: not built, because the documentation doesn't allow it for an application like this one. Friends lists need
`relationships.read`, which is [part of the Social SDK and takes an approval](https://docs.discord.com/developers/topics/oauth2.md), or
[the SDK's own scopes](https://docs.discord.com/developers/discord-social-sdk/core-concepts/oauth2-scopes.md) inside the game client
([a unified friends list](https://docs.discord.com/developers/discord-social-sdk/development-guides/creating-a-unified-friends-list.md)).
Asking for it is answered `not_supported`. Signing in with Discord stays as it is, and friend codes work between everybody, whatever they signed in with.

Invitations and presence are the service's own. Showing them inside Steam or Discord isn't built.

## What is stored

Provider, its ID for the player, the name and avatar address it gave (Discord only), and when
it was linked. Unlinking deletes that, and so does deleting the account. A suspended account that is deleted leaves a hash of
its provider IDs until the suspension ends. A public service also needs a privacy notice.
