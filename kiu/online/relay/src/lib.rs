//! Standalone relay for UprisingHack rooms. Speaks version 1 of the room
//! protocol in `crates/zakuro-core/src/room.rs`, one listener per
//! fixed room, or one for all the rooms of a room service.

pub mod authority;
pub mod config;
pub mod limits;
pub mod logging;
mod mailbox;
pub mod protocol;
pub mod room;
pub mod status;
pub mod tls;

use std::path::Path;
use std::sync::Arc;

use authority::Service;
use config::Config;
use room::{Room, Watch};
use status::{Metrics, Report, Status};

/// Everything open. Closes when dropped.
pub struct Running {
    pub rooms: Vec<Room>,
    pub status: Option<Status>,
}

struct Doing(Vec<Watch>);

impl Report for Doing {
    fn health(&self) -> (bool, String) {
        let listening = self.0.iter().all(Watch::listening);
        let service = match self.0.iter().find_map(Watch::service_answers) {
            None => "",
            Some(true) => ", the room service answers",
            // those inside play on and fixed rooms work, so it isn't broken
            Some(false) => ", the room service does NOT answer",
        };
        let text = if listening { "ok" } else { "a listener ended" };
        (listening, format!("{text}{service}"))
    }

    fn metrics(&self) -> Metrics {
        let mut metrics = Metrics::default();
        room::write_metrics(&self.0, &mut metrics);
        metrics
    }
}

/// Opens everything `config`, read from `path`, asks for, and prints where.
pub fn open(path: &Path, config: Config) -> Result<Running, String> {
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
        let roots = match &service.ca_file {
            Some(file) => Some(
                std::fs::read_to_string(beside(file))
                    .map_err(|error| format!("could not read {}, {error}", file.display()))?,
            ),
            None => None,
        };
        let authority = Arc::new(Service::with_key_file(
            &service.url,
            &key_file,
            roots.as_deref(),
        )?);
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
        let room = Room::serve(service.address, authority, service.limits, tls)
            .map_err(|error| format!("could not listen on {}, {error}", service.address))?;
        println!(
            "rooms of {} on {}, {protection}",
            service.url,
            room.address()
        );
        open.push(room);
    }
    let status = match config.status {
        Some(config) => {
            let doing = Doing(open.iter().map(Room::watch).collect());
            let status = Status::open(config.listen, doing)
                .map_err(|error| format!("could not listen on {}, {error}", config.listen))?;
            println!("status on {}", status.address);
            Some(status)
        }
        None => None,
    };
    Ok(Running {
        rooms: open,
        status,
    })
}
