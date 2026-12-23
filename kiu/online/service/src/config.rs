//! The service's config file, see `config/service-local.toml`.

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;

use serde::Deserialize;
use uprising_contract::{Community, Compatibility, Endpoint, Transport};
use uprising_relay::config::{is_protected_url, TlsFiles};
use uprising_relay::status::StatusConfig;

use crate::limits::Limits;
use crate::providers::{DiscordSettings, SteamSettings};
use crate::service::{Retention, Timing};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// what players see it as
    pub name: String,
    /// where its rules can be read
    pub rules_url: Option<String>,
    /// who moderates it
    pub contact: Option<String>,
    pub listen: SocketAddr,
    /// where players' browsers reach the service
    pub public_url: String,
    /// folder for the database and the relay's key; paths are relative to the file
    pub data: PathBuf,
    /// where the relay's key is, or is to be made; in `data` if not given
    pub relay_key_file: Option<PathBuf>,
    pub tls: Option<TlsFiles>,
    /// health and numbers, for the operator only
    pub status: Option<StatusConfig>,
    /// proxies whose word counts for who they forward, in `X-Forwarded-For`
    #[serde(default)]
    pub trusted_proxies: Vec<IpAddr>,
    #[serde(default)]
    pub limits: Limits,
    pub relay: Relay,
    #[serde(default)]
    pub timing: Timing,
    #[serde(default)]
    pub retention: Retention,
    #[serde(default)]
    pub matchmaking: Matchmaking,
    /// other services players may want to know of
    #[serde(default)]
    pub communities: Vec<Community>,
    /// each provider is off without its section
    pub steam: Option<SteamConfig>,
    pub discord: Option<Discord>,
}

/// The relay as players reach it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Relay {
    pub region: String,
    pub host: String,
    pub port: u16,
    /// the name on its certificate; without one it is plain TCP on this computer
    pub server_name: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Matchmaking {
    /// the setups quick join takes, none if empty; they come with a release of
    /// the game client
    pub vanilla: Vec<Compatibility>,
}

#[derive(Deserialize)]
pub struct SteamConfig {
    /// Leave it out: finding Steam friends is not offered. It is what the tests of
    /// that code switch it on with.
    pub api_key_file: Option<PathBuf>,
    #[serde(flatten)]
    pub settings: SteamSettings,
}

#[derive(Deserialize)]
pub struct Discord {
    pub client_secret_file: PathBuf,
    #[serde(flatten)]
    pub settings: DiscordSettings,
}

impl Relay {
    pub fn endpoint(&self) -> Endpoint {
        Endpoint {
            transport: match self.server_name {
                Some(_) => Transport::Tls,
                None => Transport::Tcp,
            },
            host: self.host.clone(),
            port: self.port,
            server_name: self.server_name.clone(),
        }
    }
}

/// `scheme://host:port`
fn origin(url: &str) -> &str {
    let host = url.find("://").map_or(0, |at| at + 3);
    let end = url[host..].find('/').map_or(url.len(), |at| host + at);
    &url[..end]
}

pub fn parse(text: &str) -> Result<Config, String> {
    let config: Config = toml::from_str(text).map_err(|error| {
        let line = error
            .span()
            .and_then(|span| text.get(..span.start))
            .map_or(1, |before| before.matches('\n').count() + 1);
        format!("line {line} or the table it starts isn't valid, compare it with config/service-local.toml")
    })?;
    if !config.listen.ip().is_loopback() && config.tls.is_none() {
        return Err(format!(
            "listen: {} is not loopback, so it needs [tls]",
            config.listen
        ));
    }
    let public = config.public_url.trim_end_matches('/');
    if origin(public) != public || !is_protected_url(public) {
        return Err("public_url has to be https, or http with a loopback address and port".into());
    }
    let local = ["127.0.0.1", "::1"].contains(&config.relay.host.as_str());
    if config.relay.server_name.is_none() && !local {
        return Err("relay: beyond 127.0.0.1 and ::1 it needs TLS and a server_name".into());
    }
    let discord = config.discord.iter().flat_map(|discord| {
        let discord = &discord.settings;
        [
            &discord.authorize_url,
            &discord.token_url,
            &discord.revoke_url,
            &discord.user_url,
        ]
    });
    let steam = config.steam.iter().flat_map(|steam| {
        let steam = &steam.settings;
        [&steam.endpoint, &steam.api_url]
    });
    for url in discord.chain(steam) {
        if !is_protected_url(origin(url)) {
            return Err("a sign-in provider has to be https, or http on loopback".into());
        }
    }
    if !(1..=64).contains(&config.name.chars().count()) {
        return Err("name takes 1 to 64 characters".into());
    }
    for community in &config.communities {
        if !is_protected_url(community.url.trim_end_matches('/')) {
            return Err("communities: each url has to be https, or http on loopback".into());
        }
    }
    config.timing.check()?;
    config.retention.check()?;
    config.limits.check()?;
    if let Some(status) = &config.status {
        status.check()?;
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL: &str = include_str!("../../config/service-local.toml");

    fn refused(from: &str, to: &str) -> String {
        assert!(LOCAL.contains(from), "{from}");
        parse(&LOCAL.replace(from, to))
            .err()
            .expect("should be refused")
    }

    #[test]
    fn the_local_config_stays_on_this_computer() {
        let config = parse(LOCAL).unwrap();
        assert!(config.listen.ip().is_loopback());
        assert_eq!(config.relay.endpoint().transport, Transport::Tcp);
        assert!(config
            .steam
            .unwrap()
            .settings
            .endpoint
            .starts_with("http://127.0.0.1:"));
    }

    #[test]
    fn the_example_for_a_deployment_is_valid_and_asks_for_no_steam_key() {
        let text = include_str!("../../deploy/files/service/service.example.toml");
        let config = parse(text).unwrap();
        assert!(config.steam.unwrap().api_key_file.is_none());
        assert!(parse(LOCAL).unwrap().steam.unwrap().api_key_file.is_none());
        assert_eq!(config.relay.endpoint().transport, Transport::Tls);
        assert!(config.status.unwrap().listen.ip().is_loopback());
        assert!(config.matchmaking.vanilla.is_empty());
        assert!(!text.to_lowercase().contains("key_file = \"steam"));
    }

    #[test]
    fn nothing_unprotected_leaves_it() {
        let listen = "listen = \"127.0.0.1:24910\"";
        assert!(refused(listen, "listen = \"0.0.0.0:24910\"").contains("needs [tls]"));
        let relay = "host = \"127.0.0.1\"";
        assert!(refused(relay, "host = \"192.168.1.2\"").contains("needs TLS"));
        let public = "public_url = \"http://127.0.0.1:24910\"";
        assert!(refused(public, "public_url = \"http://example.com\"").contains("public_url"));
        let steam = "endpoint = \"http://127.0.0.1:24911";
        assert!(refused(steam, "endpoint = \"http://example.com").contains("provider"));
        // and there is no way to say otherwise
        assert!(refused(listen, &format!("allow_plaintext = true\n{listen}")).contains("line"));
    }

    #[test]
    fn the_default_durations_are_the_agreed_ones() {
        let timing = Timing::default();
        let seconds = [
            (timing.reservation_ms, 30),
            (timing.longest_reservation_ms, 120),
            (timing.grant_ms, 30),
            (timing.hold_ms, 60),
            (timing.host_grace_ms, 10),
            (timing.empty_room_ms, 300),
        ];
        for (duration, seconds) in seconds {
            assert_eq!(duration, seconds * 1000);
        }
    }
}
