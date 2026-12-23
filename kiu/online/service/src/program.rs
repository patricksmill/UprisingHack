//! The service as a program: its config opened and running.

use std::io::{ErrorKind, Write};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpListener;
use tokio::runtime::Runtime;
use tokio::sync::watch;
use uprising_contract::ProviderName;
use uprising_relay::tls;

use crate::config::Config;
use crate::providers::{Discord, Providers, Steam};
use crate::service::{Fail, Service, Setup, System};
use crate::sqlite::Sqlite;
use crate::{http, secret};

/// A running service. Stops when dropped.
pub struct Running {
    pub address: SocketAddr,
    stop: watch::Sender<bool>,
    runtime: Option<Runtime>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_timeout(Duration::from_secs(3));
        }
    }
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path)
        .map_err(|error| format!("could not read {}, {error}", path.display()))
}

/// The key the relay shows, made the first time.
fn relay_key(path: &Path) -> Result<String, String> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    match options.open(path) {
        Ok(mut file) => {
            let key = secret::token("kiuk_").map_err(|_| "no randomness")?;
            file.write_all(key.as_bytes())
                .map_err(|error| format!("could not write {}, {error}", path.display()))?;
            Ok(key)
        }
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            let key = read(path)?.trim().to_owned();
            if key.len() < 32 {
                return Err(format!("{} holds no key", path.display()));
            }
            Ok(key)
        }
        Err(error) => Err(format!("could not make {}, {error}", path.display())),
    }
}

fn store(data: &Path) -> Result<Sqlite, String> {
    std::fs::create_dir_all(data)
        .map_err(|error| format!("could not make {}, {error}", data.display()))?;
    Sqlite::open(&data.join("service.sqlite"))
        .map_err(|error| format!("could not open the database, {error}"))
}

/// Makes the account with this friend code an admin. The service can be running.
pub fn make_admin(path: &Path, config: &Config, friend_code: &str) -> Result<(), String> {
    let store = store(&path.with_file_name("").join(&config.data))?;
    crate::make_admin(&store, &System, friend_code).map_err(|fail| match fail {
        Fail::Told(error) => error.message,
        Fail::Broken(why) => why,
    })
}

/// Opens what `config`, read from `path`, asks for, and prints where.
pub fn open(path: &Path, config: Config) -> Result<Running, String> {
    let beside = |file: &Path| path.with_file_name("").join(file);
    let data = beside(&config.data);
    let store = store(&data)?;
    let key = relay_key(&data.join("relay.key"))?;

    let public_url = config.public_url.trim_end_matches('/');
    let mut providers = Providers::new();
    if let Some(steam) = config.steam {
        let key = match &steam.api_key_file {
            Some(file) => Some(read(&beside(file))?.trim().to_owned()),
            None => None,
        };
        let steam = Steam::new(steam.settings, &format!("{public_url}/"), key);
        providers.insert(ProviderName::Steam, Box::new(steam));
    }
    if let Some(discord) = config.discord {
        let secret = read(&beside(&discord.client_secret_file))?;
        let discord = Discord::new(discord.settings, secret.trim());
        providers.insert(ProviderName::Discord, Box::new(discord));
    }
    let tls = match &config.tls {
        Some(files) => Some(tls::server_config(
            &beside(&files.certificate_file),
            &beside(&files.key_file),
            "http/1.1",
        )?),
        None => None,
    };
    let service = Arc::new(Service::new(
        store,
        Arc::new(System),
        providers,
        Setup {
            name: config.name,
            timing: config.timing,
            retention: config.retention,
            public_url: public_url.into(),
            relay: config.relay.endpoint(),
            region: config.relay.region,
            vanilla: config.matchmaking.vanilla,
            communities: config.communities,
            rules_url: config.rules_url,
            contact: config.contact,
        },
    ));

    let runtime = Runtime::new().map_err(|error| error.to_string())?;
    let listener = runtime
        .block_on(TcpListener::bind(config.listen))
        .map_err(|error| format!("could not listen on {}, {error}", config.listen))?;
    let address = listener.local_addr().map_err(|error| error.to_string())?;
    println!(
        "service on {address}, {}",
        if tls.is_some() { "HTTPS" } else { "HTTP" }
    );

    let (stop, mut stopped) = watch::channel(false);
    let router = http::router(service.clone(), &key);
    runtime.spawn(async move {
        let stop = async move { drop(stopped.wait_for(|stop| *stop).await) };
        if let Err(error) = http::serve(listener, tls, router, stop).await {
            log::error!("the service stopped answering, {error}");
        }
    });
    runtime.spawn(async move {
        let mut every = tokio::time::interval(Duration::from_secs(1));
        loop {
            every.tick().await;
            let service = service.clone();
            let ticked = tokio::task::spawn_blocking(move || service.tick()).await;
            if let Ok(Err(Fail::Broken(why))) = ticked {
                log::error!("{why}");
            }
        }
    });
    Ok(Running {
        address,
        stop,
        runtime: Some(runtime),
    })
}
