//! Everything a private session needs, on this computer and with made-up
//! accounts: the room service, its relay, and stand-ins for Steam and Discord.

pub mod client;
pub mod load;
pub mod outage;
pub mod public;
pub mod tunnel;
pub mod walkthrough;

use std::path::Path;

use uprising_service::program;

/// All of it, stopped when dropped: first the relay, so the service hears of it.
pub struct Running {
    pub relay: uprising_relay::Running,
    pub service: program::Running,
    pub providers: uprising_test_providers::Running,
}

fn read<T>(path: &Path, parse: fn(&str) -> Result<T, String>) -> Result<T, String> {
    std::fs::read_to_string(path)
        .map_err(|error| error.to_string())
        .and_then(|text| parse(&text))
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// Starts it from `service-local.toml` and `relay-service.toml` in `folder`,
/// with the test sign-ins on the port the first of them says.
pub fn open(folder: &Path, providers_port: u16) -> Result<Running, String> {
    let (service, relay) = (
        folder.join("service-local.toml"),
        folder.join("relay-service.toml"),
    );
    let (service_config, relay_config) = (
        read(&service, uprising_service::config::parse)?,
        read(&relay, uprising_relay::config::parse)?,
    );
    let providers = uprising_test_providers::open(providers_port)
        .map_err(|error| format!("could not listen on {providers_port}, {error}"))?;
    // the relay needs the key the service makes
    let service = program::open(&service, service_config)?;
    let relay = uprising_relay::open(&relay, relay_config)?;
    Ok(Running {
        relay,
        service,
        providers,
    })
}
