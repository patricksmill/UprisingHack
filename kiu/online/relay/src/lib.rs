//! Standalone relay for UprisingHack rooms. Speaks version 1 of the room
//! protocol in `crates/zakuro-core/src/room.rs`, one listener per
//! fixed room, or one for all the rooms of a room service.

pub mod authority;
pub mod config;
pub mod logging;
mod mailbox;
pub mod protocol;
pub mod room;
pub mod tls;

use std::path::Path;
use std::sync::Arc;

use authority::Service;
use config::Config;
use room::{Limits, Room};

/// Opens everything `config`, read from `path`, asks for, and prints where.
pub fn open(path: &Path, config: Config) -> Result<Vec<Room>, String> {
    let mut open = Vec::new();
    for (address, settings) in config.rooms {
        let name = settings.name.clone();
        let room = Room::open(address, settings)
            .map_err(|error| format!("could not open {name} on {address}, {error}"))?;
        println!("{name} on {}", room.address());
        open.push(room);
    }
    if let Some(service) = config.service {
        let beside = |file: &Path| path.with_file_name("").join(file);
        let key_file = beside(&service.key_file);
        let key = std::fs::read_to_string(&key_file).map_err(|error| {
            format!(
                "could not read {}, {error}. The room service makes it when it first starts",
                key_file.display()
            )
        })?;
        let roots = match &service.ca_file {
            Some(file) => Some(
                std::fs::read_to_string(beside(file))
                    .map_err(|error| format!("could not read {}, {error}", file.display()))?,
            ),
            None => None,
        };
        let authority = Arc::new(Service::new(&service.url, &key, roots.as_deref())?);
        let tls = match &service.tls {
            Some(files) => Some(tls::server_config(
                &beside(&files.certificate_file),
                &beside(&files.key_file),
                tls::ROOM_ALPN,
            )?),
            None => None,
        };
        let protection = if tls.is_some() {
            "TLS 1.3"
        } else {
            "plain TCP"
        };
        let room = Room::serve(service.address, authority, Limits::default(), tls)
            .map_err(|error| format!("could not listen on {}, {error}", service.address))?;
        println!(
            "rooms of {} on {}, {protection}",
            service.url,
            room.address()
        );
        open.push(room);
    }
    Ok(open)
}
