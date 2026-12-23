//! The relay's config file, see `config/example.toml`.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;

use serde::Deserialize;

use crate::limits::Rate;
use crate::room::{Limits, Settings, GRANT_PREFIX, LONGEST_NAME, MOST_MEMBERS};
use crate::status::StatusConfig;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    allow_plaintext: bool,
    #[serde(default)]
    room: Vec<Entry>,
    service: Option<ServiceEntry>,
    status: Option<StatusConfig>,
    #[serde(default)]
    limits: LimitsEntry,
}

/// Each listener counts for itself. An address is an IPv4 one or an IPv6 /64.
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct LimitsEntry {
    connections: usize,
    connections_per_address: usize,
    waiting: usize,
    waiting_per_address: usize,
    connects_per_address: Rate,
    member_bytes_per_second: u64,
    room_bytes_per_second: u64,
}

impl Default for LimitsEntry {
    fn default() -> LimitsEntry {
        let limits = Limits::default();
        LimitsEntry {
            connections: limits.most_connections,
            connections_per_address: limits.most_per_address,
            waiting: limits.most_pending,
            waiting_per_address: limits.most_pending_per_address,
            connects_per_address: limits.connects,
            member_bytes_per_second: limits.member_bytes_per_second,
            room_bytes_per_second: limits.room_bytes_per_second,
        }
    }
}

impl LimitsEntry {
    fn limits(&self) -> Result<Limits, String> {
        let counts = [
            self.connections,
            self.connections_per_address,
            self.waiting,
            self.waiting_per_address,
        ];
        // under this a largest message would hold somebody up for seconds
        let bytes = [self.member_bytes_per_second, self.room_bytes_per_second];
        if counts.contains(&0)
            || !self.connects_per_address.is_valid()
            || bytes.iter().any(|bytes| *bytes < 64 * 1024)
        {
            return Err("limits: nothing takes 0, and bytes_per_second at least 65536".into());
        }
        Ok(Limits {
            most_connections: self.connections,
            most_per_address: self.connections_per_address,
            most_pending: self.waiting,
            most_pending_per_address: self.waiting_per_address,
            connects: self.connects_per_address,
            member_bytes_per_second: self.member_bytes_per_second,
            room_bytes_per_second: self.room_bytes_per_second,
            ..Limits::default()
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ServiceEntry {
    #[serde(default = "loopback")]
    host: IpAddr,
    port: u16,
    url: String,
    key_file: PathBuf,
    ca_file: Option<PathBuf>,
    tls: Option<TlsFiles>,
}

/// PEM files, relative to the config file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TlsFiles {
    /// the certificate and any between it and the root
    pub certificate_file: PathBuf,
    pub key_file: PathBuf,
}

/// What to open.
pub struct Config {
    pub rooms: Vec<(SocketAddr, Settings)>,
    pub service: Option<ServiceSettings>,
    pub status: Option<StatusConfig>,
}

/// The room service whose rooms to open, and where to listen for them.
pub struct ServiceSettings {
    pub address: SocketAddr,
    pub url: String,
    /// relative to the config file
    pub key_file: PathBuf,
    /// the only root to trust for an https `url`, the usual ones if none
    pub ca_file: Option<PathBuf>,
    pub tls: Option<TlsFiles>,
    pub limits: Limits,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    name: String,
    #[serde(default = "loopback")]
    host: IpAddr,
    port: u16,
    password: String,
    #[serde(default = "six")]
    capacity: usize,
}

fn loopback() -> IpAddr {
    Ipv4Addr::LOCALHOST.into()
}

fn six() -> usize {
    6
}

fn check_host(what: &str, host: IpAddr, allowed: bool) -> Result<(), String> {
    if host.is_loopback() || allowed {
        return Ok(());
    }
    Err(format!(
        "{what}: {host} is not loopback. Rooms send passwords and packets as plain text. Set \
         allow_plaintext = true only for a network you trust"
    ))
}

/// Whether nobody else can listen in: `https`, or `http` that stays on this computer.
pub fn is_protected_url(url: &str) -> bool {
    if url
        .strip_prefix("https://")
        .is_some_and(|host| !host.is_empty())
    {
        return true;
    }
    let Some(host) = url.strip_prefix("http://") else {
        return false;
    };
    host.trim_end_matches('/')
        .parse::<SocketAddr>()
        .is_ok_and(|address| address.ip().is_loopback())
}

/// What a config file asks for.
pub fn parse(text: &str) -> Result<Config, String> {
    let file: File = toml::from_str(text).map_err(|error| {
        // the error's own text quotes the file, passwords included
        let line = error
            .span()
            .and_then(|span| text.get(..span.start))
            .map_or(1, |before| before.matches('\n').count() + 1);
        format!(
            "line {line} or the table it starts isn't valid, compare it with config/example.toml"
        )
    })?;
    if file.room.is_empty() && file.service.is_none() {
        return Err("there is no [[room]] and no [service]".into());
    }
    let limits = file.limits.limits()?;
    if let Some(status) = &file.status {
        status.check()?;
    }
    let service = match file.service {
        None => None,
        Some(entry) => {
            // allow_plaintext is for fixed rooms, nothing allows it here
            if !entry.host.is_loopback() && entry.tls.is_none() {
                return Err(format!(
                    "service: {} is not loopback, so it needs [service.tls]",
                    entry.host
                ));
            }
            if !is_protected_url(&entry.url) {
                return Err(
                    "service: url has to be https, or http with a loopback address and port".into(),
                );
            }
            Some(ServiceSettings {
                address: SocketAddr::new(entry.host, entry.port),
                url: entry.url,
                key_file: entry.key_file,
                ca_file: entry.ca_file,
                tls: entry.tls,
                limits: limits.clone(),
            })
        }
    };
    let mut rooms = Vec::new();
    for (index, entry) in file.room.into_iter().enumerate() {
        let room = index + 1;
        if entry.name.is_empty() || entry.name.len() > LONGEST_NAME {
            return Err(format!("room {room}: name takes 1 to {LONGEST_NAME} bytes"));
        }
        if !(2..=MOST_MEMBERS).contains(&entry.capacity) {
            return Err(format!("room {room}: capacity takes 2 to {MOST_MEMBERS}"));
        }
        if entry.password.starts_with(GRANT_PREFIX) {
            return Err(format!("room {room}: the password can't look like a grant"));
        }
        check_host(&format!("room {room}"), entry.host, file.allow_plaintext)?;
        rooms.push((
            SocketAddr::new(entry.host, entry.port),
            Settings {
                name: entry.name,
                password: entry.password,
                capacity: entry.capacity,
                limits: limits.clone(),
            },
        ));
    }
    Ok(Config {
        rooms,
        service,
        status: file.status,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(text: &str) -> String {
        parse(text).err().expect("should be refused")
    }

    #[test]
    fn the_examples_for_a_deployment_are_valid() {
        let beside = parse(include_str!("../../deploy/files/relay/relay.example.toml")).unwrap();
        assert!(beside.rooms.is_empty() && beside.service.unwrap().tls.is_some());
        let alone = include_str!("../../deploy/files/relay-only/relay.example.toml");
        let alone = parse(alone).unwrap();
        assert!(alone.rooms.len() == 2 && alone.service.is_none());
    }

    #[test]
    fn the_example_is_two_private_loopback_rooms() {
        let rooms = parse(include_str!("../../config/example.toml"))
            .unwrap()
            .rooms;
        let addresses: Vec<_> = rooms.iter().map(|(at, _)| at.to_string()).collect();
        assert_eq!(addresses, ["127.0.0.1:24901", "127.0.0.1:24902"]);
        assert_ne!(rooms[0].1.password, rooms[1].1.password);
        for (_, room) in &rooms {
            assert!(room.password.starts_with("synthetic-"));
            assert_eq!(room.capacity, 6);
        }
    }

    #[test]
    fn defaults_to_loopback_and_asks_before_leaving_it() {
        let room = "[[room]]\nname = \"a\"\nport = 1\npassword = \"\"\n";
        assert!(parse(room).unwrap().rooms[0].0.ip().is_loopback());
        let open = format!("{room}host = \"0.0.0.0\"\n");
        assert!(error(&open).contains("not loopback"));
        assert!(parse(&format!("allow_plaintext = true\n{open}")).is_ok());
    }

    #[test]
    fn errors_name_the_line_and_never_quote_it() {
        let text = "[[room]]\nname = \"a\"\nport = 1\npassword = 90210\n";
        let error = error(text);
        assert!(error.contains("line 4"), "{error}");
        assert!(!error.contains("90210"), "{error}");
    }

    #[test]
    fn refuses_no_rooms_far_services_and_bad_capacity() {
        assert!(error("").contains("no [[room]]"));
        let service = "[service]\nport = 1\nkey_file = \"key\"\nurl = ";
        assert!(parse(&format!("{service}\"http://127.0.0.1:2\"")).is_ok());
        for url in [
            "http://example.com",
            "https://",
            "http://10.0.0.1:2",
            "http://127.0.0.1",
        ] {
            assert!(error(&format!("{service}\"{url}\"")).contains("url"));
        }
        let far = format!("allow_plaintext = true\n{service}\"https://x\"\nhost = \"0.0.0.0\"\n");
        assert!(error(&far).contains("needs [service.tls]"));
        let files = "[service.tls]\ncertificate_file = \"c\"\nkey_file = \"k\"\n";
        assert!(parse(&format!("{far}{files}")).is_ok());
        let status = "[status]\nlisten = \"0.0.0.0:3\"\n";
        let room = "[[room]]\nname = \"a\"\nport = 1\npassword = \"\"\n";
        assert!(error(&format!("{room}{status}")).contains("status"));
        assert!(parse(&format!("{room}{status}not_private = true\n")).is_ok());
        assert!(error(&format!("{room}[limits]\nconnections = 0\n")).contains("limits"));
        let room = "[[room]]\nname = \"a\"\nport = 1\npassword = \"\"\ncapacity = 1\n";
        assert!(error(room).contains("capacity"));
    }
}
