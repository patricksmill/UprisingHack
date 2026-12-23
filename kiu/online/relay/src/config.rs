//! The relay's config file, see `config/example.toml`.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use serde::Deserialize;

use crate::room::{Limits, Settings, LONGEST_NAME, MOST_MEMBERS};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    allow_plaintext: bool,
    #[serde(default)]
    room: Vec<Entry>,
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

/// The rooms a config file asks for and where each listens.
pub fn parse(text: &str) -> Result<Vec<(SocketAddr, Settings)>, String> {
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
    if file.room.is_empty() {
        return Err("there is no [[room]]".into());
    }
    let mut rooms = Vec::new();
    for (index, entry) in file.room.into_iter().enumerate() {
        let room = index + 1;
        if entry.name.is_empty() || entry.name.len() > LONGEST_NAME {
            return Err(format!("room {room}: name takes 1 to {LONGEST_NAME} bytes"));
        }
        if !(2..=MOST_MEMBERS).contains(&entry.capacity) {
            return Err(format!("room {room}: capacity takes 2 to {MOST_MEMBERS}"));
        }
        if !entry.host.is_loopback() && !file.allow_plaintext {
            return Err(format!(
                "room {room}: {} is not loopback. Rooms send passwords and packets as plain \
                 text. Set allow_plaintext = true only for a network you trust",
                entry.host
            ));
        }
        rooms.push((
            SocketAddr::new(entry.host, entry.port),
            Settings {
                name: entry.name,
                password: entry.password,
                capacity: entry.capacity,
                limits: Limits::default(),
            },
        ));
    }
    Ok(rooms)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(text: &str) -> String {
        parse(text).err().expect("should be refused")
    }

    #[test]
    fn the_example_is_two_private_loopback_rooms() {
        let rooms = parse(include_str!("../../config/example.toml")).unwrap();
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
        assert!(parse(room).unwrap()[0].0.ip().is_loopback());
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
    fn refuses_no_rooms_and_bad_capacity() {
        assert!(error("").contains("no [[room]]"));
        let room = "[[room]]\nname = \"a\"\nport = 1\npassword = \"\"\ncapacity = 1\n";
        assert!(error(room).contains("capacity"));
    }
}
