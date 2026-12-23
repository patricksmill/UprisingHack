//! The service as a program: its config opened and running.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpListener;
use tokio::runtime::Runtime;
use tokio::sync::watch;
use uprising_contract::ProviderName;
use uprising_relay::status::{Metrics, Report, Status};
use uprising_relay::tls;

use crate::backup::{self, InUse, DATABASE};
use crate::config::Config;
use crate::front::Gate;
use crate::http::{self, FrontState};
use crate::providers::{Discord, Providers, Steam};
use crate::relay_key::{self, RelayKeys};
use crate::service::{Clock, Fail, Service, Setup, System};
use crate::sqlite::Sqlite;
use crate::store::Store;

/// A running service. Stops when dropped.
pub struct Running {
    pub address: SocketAddr,
    stop: watch::Sender<bool>,
    runtime: Option<Runtime>,
    pub status: Option<Status>,
    /// last, so nothing else starts on the data before all of this ended
    _in_use: InUse,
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

fn store(data: &Path) -> Result<Sqlite, String> {
    std::fs::create_dir_all(data)
        .map_err(|error| format!("could not make {}, {error}", data.display()))?;
    Sqlite::open(&data.join(DATABASE))
        .map_err(|error| format!("could not open the database, {error}"))
}

fn data(path: &Path, config: &Config) -> PathBuf {
    path.with_file_name("").join(&config.data)
}

fn relay_key_file(path: &Path, config: &Config) -> PathBuf {
    match &config.relay_key_file {
        Some(file) => path.with_file_name("").join(file),
        None => data(path, config).join("relay.key"),
    }
}

/// Copies the database to a new file. The service can be running.
pub fn backup(path: &Path, config: &Config, to: &Path) -> Result<(), String> {
    backup::backup(&data(path, config).join(DATABASE), to)
}

/// Puts a backup in the place of the database. The service can't be running.
/// Says where the replaced one is.
pub fn restore(path: &Path, config: &Config, from: &Path) -> Result<Option<PathBuf>, String> {
    let data = data(path, config);
    std::fs::create_dir_all(&data)
        .map_err(|error| format!("could not make {}, {error}", data.display()))?;
    backup::restore(&data, from)
}

/// Makes a new key for the relay. The service can be running.
pub fn rotate_relay_key(path: &Path, config: &Config, keep_minutes: u32) -> Result<(), String> {
    let keep_ms = i64::from(keep_minutes) * 60_000;
    relay_key::rotate(&relay_key_file(path, config), keep_ms, System.now())
}

/// How a service is doing, without a word on who uses it.
struct Doing {
    service: Arc<Service<Sqlite>>,
    front: Arc<FrontState>,
}

impl Doing {
    /// seconds since something was last done
    fn since(&self, at: i64) -> f64 {
        self.service.now().saturating_sub(at).max(0) as f64 / 1000.0
    }
}

impl Report for Doing {
    fn health(&self) -> (bool, String) {
        if let Err(Fail::Broken(why)) = self.service.store.transact(|rows| rows.room_ids()) {
            log::error!("not healthy, {why}");
            return (false, "the database does not work".into());
        }
        if self.since(self.service.ticked.load(Ordering::Relaxed)) > 60.0 {
            return (false, "what is due is not being done".into());
        }
        let relay = self.service.relay_answers(self.service.now()).is_ok();
        // the service does its part without it, and says so to clients
        let relay = if relay { "answers" } else { "does NOT answer" };
        (true, format!("ok, the relay {relay}"))
    }

    fn metrics(&self) -> Metrics {
        let mut metrics = Metrics::default();
        let numbers = self
            .service
            .store
            .transact(|rows| rows.numbers(self.service.now()));
        let works = f64::from(u8::from(numbers.is_ok()));
        let help = "1 while the database works.";
        metrics.one("uprising_service_database_works", "gauge", help, works);
        for (name, value) in numbers.unwrap_or_default() {
            let help = "How many or how much there is now.";
            metrics.one(&format!("uprising_service_{name}"), "gauge", help, value);
        }
        let heard = self.service.relay_heard.load(Ordering::Relaxed);
        let ticked = self.service.ticked.load(Ordering::Relaxed);
        let gate = &self.front.gate;
        let gauges = [
            (
                "relay_silence_seconds",
                "Since the relay last said something.",
                self.since(heard),
            ),
            (
                "chores_age_seconds",
                "Since what is due was last done.",
                self.since(ticked),
            ),
            (
                "connections",
                "HTTP connections open.",
                gate.open.load(Ordering::Relaxed) as f64,
            ),
        ];
        for (name, help, value) in gauges {
            metrics.one(&format!("uprising_service_{name}"), "gauge", help, value);
        }
        metrics.one(
            "uprising_service_connections_turned_away_total",
            "counter",
            "HTTP connections closed right away for a limit.",
            gate.turned_away.load(Ordering::Relaxed) as f64,
        );
        let classes = ["2xx", "3xx", "4xx", "5xx"]
            .iter()
            .zip(&self.front.answered);
        metrics.family(
            "uprising_service_answers_total",
            "counter",
            "Requests answered, the relay's too.",
            "status",
            classes.map(|(class, count)| ((*class).into(), count.load(Ordering::Relaxed) as f64)),
        );
        metrics.family(
            "uprising_service_limited_total",
            "counter",
            "Requests refused for a rate limit.",
            "limit",
            self.service.counts.reached(),
        );
        metrics
    }
}

/// Makes the account with this friend code an admin. The service can be running.
pub fn make_admin(path: &Path, config: &Config, friend_code: &str) -> Result<(), String> {
    let store = store(&data(path, config))?;
    crate::make_admin(&store, &System, friend_code).map_err(|fail| match fail {
        Fail::Told(error) => error.message,
        Fail::Broken(why) => why,
    })
}

/// Opens what `config`, read from `path`, asks for, and prints where.
pub fn open(path: &Path, config: Config) -> Result<Running, String> {
    let beside = |file: &Path| path.with_file_name("").join(file);
    let data = data(path, &config);
    std::fs::create_dir_all(&data)
        .map_err(|error| format!("could not make {}, {error}", data.display()))?;
    let in_use = InUse::take(&data)?;
    let store = store(&data)?;
    let keys = RelayKeys::open(&relay_key_file(path, &config))?;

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
    let front = Arc::new(FrontState::new(
        Gate::new(
            config.limits.connections,
            config.limits.connections_per_address,
            config.trusted_proxies,
        ),
        config.limits.working_on,
    ));
    let service = Arc::new(Service::new(
        store,
        Arc::new(System),
        providers,
        Setup {
            name: config.name,
            timing: config.timing,
            retention: config.retention,
            limits: config.limits,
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

    let status = match config.status {
        Some(config) => {
            let doing = Doing {
                service: service.clone(),
                front: front.clone(),
            };
            let status = Status::open(config.listen, doing)
                .map_err(|error| format!("could not listen on {}, {error}", config.listen))?;
            println!("status on {}", status.address);
            Some(status)
        }
        None => None,
    };

    let (stop, mut stopped) = watch::channel(false);
    let router = http::router(service.clone(), keys, front.clone());
    runtime.spawn(async move {
        let stop = async move { drop(stopped.wait_for(|stop| *stop).await) };
        if let Err(error) = http::serve(listener, tls, front, router, stop).await {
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
        status,
        _in_use: in_use,
    })
}
