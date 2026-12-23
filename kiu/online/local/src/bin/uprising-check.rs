//! Checks a running service and relay from outside, with made-up players.

use std::path::Path;
use std::process::ExitCode;

use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
use room_conformance::room::{Connection, Server};
use uprising_contract::{ProviderName, Visibility};
use uprising_local::client::Client;
use uprising_local::load::{self, Traffic, LARGEST};
use uprising_local::walkthrough::enter;
use uprising_local::{outage, public, tunnel, walkthrough};

const USAGE: &str = "usage: uprising-check [options] <what>

  walkthrough         private and public sessions from sign-in to leaving
  players             rooms of six thru the service, all playing at once
  outage-service      plays while somebody stops and starts the service
  outage-relay        the same for the relay
  fixed <address> <password> [...]
                      six players in each of these rooms, without any service
  lan                 six players in a room of the game's own, without relay or service
  certificates <folder> <name> [...]
                      makes a root.pem, and a certificate.pem and key.pem for the names

  --url <url>         the service, http://127.0.0.1:24910 unless given
  --root <file>       the only root to trust, for HTTPS and the relay's TLS
  --sign-in-at <host:port>
                      where the test sign-ins are, if not on this computer
  --rooms <count>     2 unless given
  --seconds <count>   10 unless given
  --rate <count>      packets a second of each player, 60 unless given
  --bytes <count>     in a packet, 1478 unless given: the most a console sends
  --exact             measure latencies exactly, with a core for each player

It is for tests: everything it signs in with is made up.";

type Done = Result<(), String>;

fn certificates(folder: &Path, names: &[String]) -> Done {
    let make = || -> Result<[(&str, String); 3], rcgen::Error> {
        let mut root = CertificateParams::new([])?;
        root.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let root_key = KeyPair::generate()?;
        let root_file = root.self_signed(&root_key)?.pem();
        let key = KeyPair::generate()?;
        let certificate =
            CertificateParams::new(names)?.signed_by(&key, &Issuer::new(root, root_key))?;
        Ok([
            ("root.pem", root_file),
            ("certificate.pem", certificate.pem()),
            ("key.pem", key.serialize_pem()),
        ])
    };
    for (name, text) in make().map_err(|error| error.to_string())? {
        std::fs::write(folder.join(name), text).map_err(|error| format!("{name}: {error}"))?;
    }
    Ok(())
}

/// Rooms of six thru the service: a host with an account and five guests with a code.
fn rooms(client: &Client, count: usize) -> Vec<Vec<Connection>> {
    let accounts = ["0", "1", "2"];
    (0..count)
        .map(|room| {
            let account = accounts[room % accounts.len()];
            let session = client.sign_in(ProviderName::Steam, account).session_token;
            let host = client.create(&session, Visibility::Invite).seat;
            let code = client.invite(&host, 5).code;
            let guests = (0..5).map(|guest| {
                let seat = client.redeem(&code, &format!("Guest {guest}"));
                enter(client, "join", &seat.unwrap().seat)
            });
            let mut players = vec![enter(client, "join", &host)];
            players.extend(guests);
            players
        })
        .collect()
}

fn six(address: &str, password: &str) -> Result<Vec<Connection>, String> {
    (0..6)
        .map(|at| Connection::join(address, &format!("Player {at}"), password))
        .collect()
}

fn play(rooms: &[Vec<Connection>], traffic: Traffic) -> Done {
    let outcome = load::run(rooms, traffic);
    println!(
        "{} rooms, {} s of {} packets a second of {} bytes: {}",
        rooms.len(),
        traffic.seconds,
        traffic.rate,
        traffic.bytes,
        outcome.line()
    );
    outcome
        .is_good()
        .then_some(())
        .ok_or_else(|| "packets were lost, mixed up or in the wrong room".into())
}

fn run() -> Done {
    let mut url = "http://127.0.0.1:24910".to_owned();
    let mut root = None;
    let mut count = 2;
    let mut traffic = Traffic {
        seconds: 10,
        rate: 60,
        bytes: LARGEST,
        exact: false,
    };
    let mut rest = Vec::new();
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        if !argument.starts_with("--") {
            rest.push(argument);
            continue;
        }
        if argument == "--exact" {
            traffic.exact = true;
            continue;
        }
        if argument == "--help" {
            println!("{USAGE}");
            return Ok(());
        }
        let value = arguments.next().ok_or("an option needs a value")?;
        let number = || {
            let number = value.parse::<u32>().ok().filter(|number| *number > 0);
            number.ok_or(format!("{argument} takes a number"))
        };
        match argument.as_str() {
            "--url" => url = value,
            "--root" => {
                let read = std::fs::read_to_string(&value);
                root = Some(read.map_err(|error| format!("{value}: {error}"))?);
            }
            "--sign-in-at" => tunnel::forward(24911, value).map_err(|error| error.to_string())?,
            "--rooms" => count = number()? as usize,
            "--seconds" => traffic.seconds = number()?.into(),
            "--rate" => traffic.rate = number()?,
            "--bytes" => traffic.bytes = number()? as usize,
            _ => return Err(format!("unknown option {argument}\n\n{USAGE}")),
        }
    }
    let client = || match &root {
        Some(root) => Client::trusting(&url, root),
        None => Client::new(&url),
    };
    let say = |line: &str| println!("{line}");
    let what = rest.first().map(String::as_str);
    match (what, &rest.get(1..).unwrap_or_default()) {
        (Some("walkthrough"), []) => {
            walkthrough::run(&client(), say);
            public::run(&client(), say);
        }
        (Some("players"), []) => {
            // held until all of it is over
            let rooms = rooms(&client(), count);
            play(&rooms, traffic)?;
        }
        (Some("outage-service"), []) => outage::of_service(&client(), say),
        (Some("outage-relay"), []) => outage::of_relay(&client(), say),
        (Some("fixed"), given) if !given.is_empty() && given.len() % 2 == 0 => {
            let rooms = given
                .chunks(2)
                .map(|room| six(&room[0], &room[1]))
                .collect::<Result<Vec<_>, _>>()?;
            for room in given.chunks(2) {
                let refused = Connection::join(&room[0], "Stranger", "not-the-password").err();
                refused.ok_or("a wrong password got in")?;
            }
            play(&rooms, traffic)?;
        }
        (Some("lan"), []) => {
            let server = Server::start(0, "LAN", "synthetic", 6);
            let server = server.map_err(|error| error.to_string())?;
            let room = six(&format!("127.0.0.1:{}", server.port()), "synthetic")?;
            play(&[room], traffic)?;
        }
        (Some("certificates"), [folder, names @ ..]) if !names.is_empty() => {
            certificates(Path::new(folder), names)?;
        }
        _ => return Err(USAGE.into()),
    }
    println!("ok");
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("uprising-check: {error}");
            ExitCode::FAILURE
        }
    }
}
