//! Signing in with Steam and Discord. What real use needs is in `PROVIDERS.md`.

use std::collections::HashMap;
use std::time::Duration;

use base64::prelude::{Engine, BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use uprising_contract::ProviderName;

/// One try at signing in, from sending the browser off to its return.
pub struct Attempt {
    /// where the provider sends the browser, without the state
    pub callback: String,
    pub state: String,
    /// for PKCE, where the provider has it
    pub verifier: String,
}

/// The query the browser came back with.
pub type Query = [(String, String)];

/// Somebody the provider vouches for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proof {
    /// never changes and is never given to another
    pub subject: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    /// accepted once, if the provider's answers can be replayed
    pub nonce: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Rejected {
    /// the player said no
    Cancelled,
    /// not what an honest provider sends; the reason is for the log
    Invalid(&'static str),
    Unreachable(String),
}

/// Why there is no friends list.
#[derive(Debug, PartialEq, Eq)]
pub enum NoFriends {
    NotSupported,
    /// the player keeps it to themselves
    Private,
    Unreachable(String),
}

pub trait Provider: Send + Sync {
    /// Where to send the browser.
    fn authorize_url(&self, attempt: &Attempt) -> String;
    /// Checks what came back, with the provider itself. `now` in milliseconds.
    fn verify(&self, attempt: &Attempt, query: &Query, now: i64) -> Result<Proof, Rejected>;
    /// Whether [`Provider::friends`] can be asked.
    fn has_friends(&self) -> bool {
        false
    }
    /// The subjects of somebody's friends there. Only when they ask for it.
    fn friends(&self, _subject: &str) -> Result<Vec<String>, NoFriends> {
        Err(NoFriends::NotSupported)
    }
}

pub type Providers = HashMap<ProviderName, Box<dyn Provider>>;

fn with_query(url: &str, query: &[(&str, &str)]) -> String {
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(query)
        .finish();
    let joint = if url.contains('?') { '&' } else { '?' };
    format!("{url}{joint}{query}")
}

/// The one value of a parameter. Given twice, it is as good as missing: two
/// readers could disagree on which one counts.
fn only<'a>(query: &'a Query, name: &str) -> Option<&'a str> {
    let mut values = query.iter().filter(|(key, _)| key == name);
    let value = values.next()?;
    values.next().is_none().then_some(&value.1)
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .into()
}

/// The body of a 200, up to 64 KiB.
fn body(answer: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<String, Rejected> {
    let mut answer = answer.map_err(|error| Rejected::Unreachable(error.to_string()))?;
    match answer.status().as_u16() {
        200 => answer
            .body_mut()
            .with_config()
            .limit(64 * 1024)
            .read_to_string()
            .map_err(|error| Rejected::Unreachable(error.to_string())),
        400..=403 => Err(Rejected::Invalid("the provider refused it")),
        status => Err(Rejected::Unreachable(format!("status {status}"))),
    }
}

/// Steam, an OpenID 2.0 provider.
#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SteamSettings {
    pub endpoint: String,
    /// what comes before the Steam ID in an identity
    pub identity: String,
    /// the Web API, for friends lists
    pub api_url: String,
}

impl Default for SteamSettings {
    fn default() -> SteamSettings {
        SteamSettings {
            endpoint: "https://steamcommunity.com/openid/login".into(),
            identity: "https://steamcommunity.com/openid/id/".into(),
            api_url: "https://api.steampowered.com".into(),
        }
    }
}

pub struct Steam {
    settings: SteamSettings,
    /// the site players are asked to sign in to
    realm: String,
    /// a Web API key, there are no friends lists without one
    api_key: Option<String>,
    agent: ureq::Agent,
}

#[derive(Deserialize)]
struct SteamFriends {
    friendslist: SteamFriendList,
}

#[derive(Deserialize)]
struct SteamFriendList {
    friends: Vec<SteamFriend>,
}

#[derive(Deserialize)]
struct SteamFriend {
    steamid: String,
}

const OPENID: &str = "http://specs.openid.net/auth/2.0";
const SELECT: &str = "http://specs.openid.net/auth/2.0/identifier_select";
/// how far Steam's clock and ours may be apart, both ways
const NONCE_MS: i64 = 5 * 60 * 1000;

impl Steam {
    pub fn new(settings: SteamSettings, realm: &str, api_key: Option<String>) -> Steam {
        Steam {
            settings,
            realm: realm.into(),
            api_key,
            agent: agent(),
        }
    }

    fn return_to(attempt: &Attempt) -> String {
        with_query(&attempt.callback, &[("state", &attempt.state)])
    }
}

impl Provider for Steam {
    fn authorize_url(&self, attempt: &Attempt) -> String {
        with_query(
            &self.settings.endpoint,
            &[
                ("openid.ns", OPENID),
                ("openid.mode", "checkid_setup"),
                ("openid.return_to", &Steam::return_to(attempt)),
                ("openid.realm", &self.realm),
                ("openid.identity", SELECT),
                ("openid.claimed_id", SELECT),
            ],
        )
    }

    fn verify(&self, attempt: &Attempt, query: &Query, now: i64) -> Result<Proof, Rejected> {
        let field = |name: &str| only(query, &format!("openid.{name}"));
        match field("mode") {
            Some("id_res") => {}
            Some("cancel") => return Err(Rejected::Cancelled),
            _ => return Err(Rejected::Invalid("no assertion")),
        }
        if field("ns") != Some(OPENID) {
            return Err(Rejected::Invalid("another version of OpenID"));
        }
        if field("op_endpoint") != Some(&self.settings.endpoint) {
            return Err(Rejected::Invalid("from another provider"));
        }
        if field("return_to") != Some(&Steam::return_to(attempt)) {
            return Err(Rejected::Invalid("made for another address"));
        }
        // what isn't signed could have been added by anyone
        let signed: Vec<_> = field("signed").unwrap_or_default().split(',').collect();
        let needed = [
            "op_endpoint",
            "claimed_id",
            "identity",
            "return_to",
            "response_nonce",
            "assoc_handle",
        ];
        if !needed.iter().all(|name| signed.contains(name)) {
            return Err(Rejected::Invalid("something isn't signed"));
        }
        let identity = field("claimed_id").ok_or(Rejected::Invalid("no identity"))?;
        if field("identity") != Some(identity) {
            return Err(Rejected::Invalid("two identities"));
        }
        let subject = identity
            .strip_prefix(&self.settings.identity)
            .filter(|id| id.len() == 17 && id.bytes().all(|digit| digit.is_ascii_digit()))
            .ok_or(Rejected::Invalid("no Steam ID"))?;
        let nonce = field("response_nonce").unwrap_or_default();
        let made = nonce_time(nonce).ok_or(Rejected::Invalid("no time in the nonce"))?;
        if nonce.len() > 255 || (now - made).abs() > NONCE_MS {
            return Err(Rejected::Invalid("too old"));
        }

        // only Steam can tell whether the signature is its own
        let mut form: Vec<(&str, &str)> = Vec::new();
        for (name, value) in query.iter().filter(|(name, _)| name.starts_with("openid.")) {
            if only(query, name).is_none() {
                return Err(Rejected::Invalid("something is there twice"));
            }
            let mode = name == "openid.mode";
            form.push((name, if mode { "check_authentication" } else { value }));
        }
        let answer = body(self.agent.post(&self.settings.endpoint).send_form(form))?;
        if !answer.lines().any(|line| line == "is_valid:true") {
            return Err(Rejected::Invalid("Steam doesn't stand by it"));
        }
        Ok(Proof {
            subject: subject.into(),
            // these need a Web API key, see PROVIDERS.md
            display_name: None,
            avatar_url: None,
            nonce: Some(nonce.into()),
        })
    }

    fn has_friends(&self) -> bool {
        self.api_key.is_some()
    }

    fn friends(&self, subject: &str) -> Result<Vec<String>, NoFriends> {
        let Some(key) = &self.api_key else {
            return Err(NoFriends::NotSupported);
        };
        let url = with_query(
            &format!("{}/ISteamUser/GetFriendList/v1/", self.settings.api_url),
            &[
                ("key", key),
                ("steamid", subject),
                ("relationship", "friend"),
            ],
        );
        // the key is in the address, so an error isn't passed on as it is
        let failed = || NoFriends::Unreachable("Steam did not answer".into());
        let mut answer = self.agent.get(&url).call().map_err(|_| failed())?;
        match answer.status().as_u16() {
            200 => {}
            401 => return Err(NoFriends::Private),
            status => return Err(NoFriends::Unreachable(format!("status {status}"))),
        }
        let text = answer
            .body_mut()
            .with_config()
            .limit(1024 * 1024)
            .read_to_string()
            .map_err(|_| failed())?;
        let list: SteamFriends = serde_json::from_str(&text)
            .map_err(|_| NoFriends::Unreachable("something else than friends".into()))?;
        let friends = list.friendslist.friends.into_iter();
        Ok(friends.map(|friend| friend.steamid).collect())
    }
}

/// The time an OpenID nonce starts with, `2026-12-22T21:30:00Z`.
fn nonce_time(nonce: &str) -> Option<i64> {
    let text = nonce.get(..20)?;
    let shape = b"0000-00-00T00:00:00Z";
    let fits = text.bytes().zip(shape).all(|(got, want)| match want {
        b'0' => got.is_ascii_digit(),
        _ => got == *want,
    });
    if !fits {
        return None;
    }
    let number = |from: usize, to: usize| text[from..to].parse::<i64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // days since 1970, with years starting in March so a leap day comes last
    let (year, month) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let leaps = year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400);
    let days = year * 365 + leaps + (month * 153 + 2) / 5 + day - 1 - 719_468;
    let seconds = number(11, 13)? * 3600 + number(14, 16)? * 60 + number(17, 19)?;
    Some((days * 86_400 + seconds) * 1000)
}

/// Discord, OAuth 2 with PKCE.
#[derive(Clone, Deserialize)]
#[serde(default)]
pub struct DiscordSettings {
    pub client_id: String,
    pub authorize_url: String,
    pub token_url: String,
    pub revoke_url: String,
    pub user_url: String,
    /// what `iss` has to be in an answer
    pub issuer: String,
    pub images_url: String,
}

impl Default for DiscordSettings {
    fn default() -> DiscordSettings {
        DiscordSettings {
            client_id: String::new(),
            authorize_url: "https://discord.com/oauth2/authorize".into(),
            token_url: "https://discord.com/api/oauth2/token".into(),
            revoke_url: "https://discord.com/api/oauth2/token/revoke".into(),
            user_url: "https://discord.com/api/v10/users/@me".into(),
            issuer: "https://discord.com".into(),
            images_url: "https://cdn.discordapp.com".into(),
        }
    }
}

pub struct Discord {
    settings: DiscordSettings,
    /// `Basic ...`
    credentials: String,
    agent: ureq::Agent,
}

#[derive(Deserialize)]
struct DiscordToken {
    access_token: String,
    token_type: String,
    scope: String,
}

#[derive(Deserialize)]
struct DiscordUser {
    id: String,
    username: String,
    global_name: Option<String>,
    avatar: Option<String>,
}

impl Discord {
    pub fn new(settings: DiscordSettings, client_secret: &str) -> Discord {
        let credentials = format!("{}:{}", settings.client_id, client_secret);
        Discord {
            credentials: format!("Basic {}", BASE64_STANDARD.encode(credentials)),
            settings,
            agent: agent(),
        }
    }

    fn user(&self, token: &DiscordToken) -> Result<Proof, Rejected> {
        let answer = self
            .agent
            .get(&self.settings.user_url)
            .header("Authorization", format!("Bearer {}", token.access_token))
            .call();
        let user: DiscordUser = serde_json::from_str(&body(answer)?)
            .map_err(|_| Rejected::Invalid("Discord's user made no sense"))?;
        if user.id.is_empty() || !user.id.bytes().all(|digit| digit.is_ascii_digit()) {
            return Err(Rejected::Invalid("no Discord ID"));
        }
        let plain = |hash: &String| {
            hash.bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        };
        let avatar_url = user.avatar.filter(plain).map(|hash| {
            format!(
                "{}/avatars/{}/{hash}.png",
                self.settings.images_url, user.id
            )
        });
        Ok(Proof {
            subject: user.id,
            display_name: user.global_name.or(Some(user.username)),
            avatar_url,
            // a code works once, Discord sees to that
            nonce: None,
        })
    }
}

impl Provider for Discord {
    fn authorize_url(&self, attempt: &Attempt) -> String {
        let challenge = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(&attempt.verifier));
        with_query(
            &self.settings.authorize_url,
            &[
                ("response_type", "code"),
                ("client_id", &self.settings.client_id),
                ("scope", "identify"),
                ("state", &attempt.state),
                ("redirect_uri", &attempt.callback),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
            ],
        )
    }

    fn verify(&self, attempt: &Attempt, query: &Query, _: i64) -> Result<Proof, Rejected> {
        if only(query, "iss") != Some(&self.settings.issuer) {
            return Err(Rejected::Invalid("from another provider"));
        }
        if only(query, "state") != Some(&attempt.state) {
            return Err(Rejected::Invalid("another state"));
        }
        if only(query, "error") == Some("access_denied") {
            return Err(Rejected::Cancelled);
        }
        let code = only(query, "code").ok_or(Rejected::Invalid("no code"))?;
        let answer = self
            .agent
            .post(&self.settings.token_url)
            .header("Authorization", &self.credentials)
            .send_form([
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", &attempt.callback),
                ("code_verifier", &attempt.verifier),
            ]);
        let token: DiscordToken = serde_json::from_str(&body(answer)?)
            .map_err(|_| Rejected::Invalid("Discord's token made no sense"))?;
        let proof = if !token.token_type.eq_ignore_ascii_case("bearer")
            || !token.scope.split(' ').any(|scope| scope == "identify")
        {
            Err(Rejected::Invalid("not the access that was asked for"))
        } else {
            self.user(&token)
        };
        // nothing else needs it, so it isn't kept, here or there
        let revoked = self
            .agent
            .post(&self.settings.revoke_url)
            .header("Authorization", &self.credentials)
            .send_form([
                ("token", token.access_token.as_str()),
                ("token_type_hint", "access_token"),
            ]);
        if body(revoked).is_err() {
            log::warn!("could not hand back a Discord token, it runs out by itself");
        }
        proof
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_time_of_a_nonce() {
        assert_eq!(nonce_time("1970-01-01T00:00:00Zx"), Some(0));
        assert_eq!(nonce_time("2000-02-29T12:34:56Z"), Some(951_827_696_000));
        assert_eq!(
            nonce_time("2026-12-22T21:30:00Zabc"),
            Some(1_797_975_000_000)
        );
        for wrong in [
            "",
            "2026-12-22 21:30:00Z",
            "2026-13-22T21:30:00Z",
            "20é6-12-22T21:30:0Z",
        ] {
            assert_eq!(nonce_time(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_parameter_given_twice_does_not_count() {
        let query = [("a", "1"), ("b", "2"), ("a", "3")].map(|(k, v)| (k.into(), v.into()));
        assert_eq!(only(&query, "a"), None);
        assert_eq!(only(&query, "b"), Some("2"));
    }
}
