//! What an operator does and what goes wrong, with everything running: limits,
//! health and numbers, a new key for the relay, backups, and no service at all.

mod common;

use std::time::Duration;

use common::World;
use room_conformance::room::{Connection, Server, BROADCAST};
use serde_json::Value;
use uprising_contract::*;
use uprising_local::load::{self, Traffic, LARGEST};
use uprising_local::walkthrough::{enter, eventually};
use uprising_relay::status::{ask, StatusConfig};
use uprising_service::{config, program};

/// `/health` or `/metrics` of the service and of the relay.
fn asked(world: &World, path: &str) -> [(bool, String); 2] {
    let running = world.running.as_ref().unwrap();
    [&running.service.status, &running.relay.status].map(|status| {
        let config = StatusConfig {
            listen: status.as_ref().unwrap().address,
            not_private: false,
        };
        ask(&config, path).unwrap()
    })
}

fn number(text: &str, name: &str) -> f64 {
    let line = text
        .lines()
        .find(|line| line.starts_with(&format!("{name} ")));
    let line = line.unwrap_or_else(|| panic!("no {name} in\n{text}"));
    line.rsplit(' ').next().unwrap().parse().unwrap()
}

fn service_config(world: &World) -> (std::path::PathBuf, config::Config) {
    let path = world.folder.join("service-local.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    let config = config::parse(&text).unwrap();
    (path, config)
}

#[test]
fn guessing_over_http_is_told_when_to_come_back() {
    let world = World::new("operations-limits");
    let agent = uprising_local::client::agent(Default::default());
    let guess = |forwarded: &str| {
        let request = agent.post(format!("{}/v1/invites/resolve", world.url));
        let mut answer = request
            .header("X-Forwarded-For", forwarded)
            .send_json(serde_json::json!({ "code": "AAAA-AAAA-AAAA" }))
            .unwrap();
        let wait = answer.headers().get("retry-after").cloned();
        let body: Value = answer.body_mut().read_json().unwrap();
        (answer.status().as_u16(), wait, body)
    };
    let mut guesses = 0;
    let (wait, body) = loop {
        // the header is no way out, nobody said to believe it
        match guess(&format!("198.51.100.{guesses}")) {
            (404, None, _) => guesses += 1,
            (429, Some(wait), body) => break (wait, body),
            other => panic!("{other:?}"),
        }
    };
    assert!((30..=31).contains(&guesses), "{guesses}");
    assert_eq!(body["error"]["code"], "rate_limited");
    assert_eq!(body["error"]["reason"], "guesses");
    let left = body["error"]["retry_after_ms"].as_u64().unwrap();
    assert!((1..=10_000).contains(&left));
    let wait: u64 = wait.to_str().unwrap().parse().unwrap();
    assert_eq!(wait, left.div_ceil(1000));
    // others and other things go on
    world.client.sign_in(ProviderName::Steam, "0");
    let [(_, service), _] = asked(&world, "/metrics");
    let limited = "uprising_service_limited_total{limit=\"guesses\"}";
    assert_eq!(number(&service, limited), 1.0);
}

#[test]
fn a_trusted_proxy_speaks_for_many() {
    let world = World::with("operations-proxy", |name, text| match name {
        "service-local.toml" => {
            format!("trusted_proxies = [\"127.0.0.1\"]\n{text}")
        }
        _ => text,
    });
    let agent = uprising_local::client::agent(Default::default());
    let guess = |from: &str| {
        let request = agent.post(format!("{}/v1/invites/resolve", world.url));
        let body = serde_json::json!({ "code": "AAAA-AAAA-AAAA" });
        let answer = request.header("X-Forwarded-For", from).send_json(body);
        answer.unwrap().status().as_u16()
    };
    let limited = (0..40).filter(|_| guess("192.0.2.1") == 429).count();
    assert!((8..=10).contains(&limited), "{limited}");
    assert_eq!(guess("192.0.2.2"), 404);
    // what it wrote itself, before the proxy added the truth
    assert_eq!(guess("192.0.2.77, 192.0.2.1"), 429);
}

#[test]
fn health_and_numbers_name_nobody() {
    let mut world = World::new("operations-numbers");
    let client = &world.client;
    let signed_in = client.sign_in(ProviderName::Discord, "0");
    let host = client.create(&signed_in.session_token, Visibility::Invite);
    let code = client.invite(&host.seat, 1).code;
    let guest = client.redeem(&code, "Guest").unwrap().seat;
    let links = [&host.seat, &guest].map(|seat| enter(client, "join", seat));
    let (from, to) = (links[0].link(), links[1].link());
    from.send(BROADCAST, vec![0; 1000]);
    eventually("the packet", || !to.receive().is_empty());
    for (works, text) in asked(&world, "/health") {
        assert!(
            works && text.starts_with("ok") && text.contains(" answers"),
            "{text}"
        );
    }
    let [(_, service), (_, relay)] = asked(&world, "/metrics");
    assert_eq!(number(&service, "uprising_service_seats_connected"), 2.0);
    assert_eq!(number(&service, "uprising_service_rooms_invite"), 1.0);
    assert_eq!(number(&service, "uprising_service_database_works"), 1.0);
    assert_eq!(number(&relay, "uprising_relay_members"), 2.0);
    assert_eq!(number(&relay, "uprising_relay_service_answers"), 1.0);
    assert!(number(&relay, "uprising_relay_sent_bytes_total") > 1000.0);
    let account = &signed_in.account;
    for secret in [
        "Guest",
        "Host",
        "127.0.0.1",
        "Synthetic",
        &code,
        &account.account_id,
        &account.profile.as_ref().unwrap().friend_code,
        &host.room.summary.room_id,
        &guest.player_id,
        "kiu",
    ] {
        assert!(
            !service.contains(secret) && !relay.contains(secret),
            "{secret}"
        );
    }
    // and nothing of it on the public address
    for path in ["/health", "/metrics"] {
        let error = client.get::<Value>(path, None).unwrap_err();
        assert_eq!(error.code, ErrorCode::NotFound);
    }
    // the relay goes on without the service, and says so
    let running = world.running.take().unwrap();
    let (service, relay) = (running.service, running.relay);
    drop(service);
    let config = StatusConfig {
        listen: relay.status.as_ref().unwrap().address,
        not_private: false,
    };
    eventually("the relay notices", || {
        let (works, text) = ask(&config, "/health").unwrap();
        works && text.contains("does NOT answer")
    });
    assert!(links.iter().all(Connection::open));
}

#[test]
fn a_new_relay_key_costs_nobody_anything() {
    let world = World::new("operations-key");
    let client = &world.client;
    let session = client.sign_in(ProviderName::Steam, "0").session_token;
    let host = client.create(&session, Visibility::Invite).seat;
    let link = enter(client, "join", &host);
    let key_file = world.data().join("relay.key");
    let key = || std::fs::read_to_string(&key_file).unwrap();
    let answer = |key: &str| {
        let agent = uprising_local::client::agent(Default::default());
        let request = agent.post(format!("{}/relay/v1/left", world.url));
        let request = request.header("Authorization", format!("Bearer {key}"));
        let answer = request.send_json(serde_json::json!({ "connection": "none" }));
        answer.unwrap().status().as_u16()
    };
    let (path, config) = service_config(&world);
    for keep_minutes in [60, 0] {
        let old = key();
        program::rotate_relay_key(&path, &config, keep_minutes).unwrap();
        assert_ne!(old, key());
        // the service looks at most once a second
        std::thread::sleep(Duration::from_millis(1100));
        assert_eq!(answer(&key()), 200);
        let of_old = if keep_minutes > 0 { 200 } else { 401 };
        assert_eq!(answer(&old), of_old);
        // the relay has the new one by itself
        let code = client.invite(&host, 1).code;
        let guest = client.redeem(&code, &format!("Guest {keep_minutes}"));
        let guest = enter(client, "join", &guest.unwrap().seat);
        assert!(link.open() && guest.open());
    }
}

#[test]
fn a_backup_of_a_running_service_brings_it_back() {
    let mut world = World::new("operations-backup");
    let pit = world.client.sign_in(ProviderName::Steam, "0").account;
    let (path, config) = service_config(&world);
    let copy = world.folder.join("copy.sqlite");
    program::backup(&path, &config, &copy).unwrap();
    let running = program::restore(&path, &config, &copy).unwrap_err();
    assert!(running.contains("is running"), "{running}");
    drop(world.running.take());
    // the disk is lost
    std::fs::remove_file(world.data().join("service.sqlite")).unwrap();
    assert_eq!(program::restore(&path, &config, &copy).unwrap(), None);
    let _service = world.restart();
    let admin = pit.profile.unwrap().friend_code;
    program::make_admin(&path, &config, &admin).unwrap();
}

/// Without the official service: rooms with a fixed password on a relay, and the
/// game's own rooms on a LAN or by address. Nothing of ours is asked for them.
#[test]
fn private_rooms_and_lan_need_no_service() {
    let traffic = Traffic {
        seconds: 2,
        rate: 60,
        bytes: LARGEST,
        exact: false,
    };
    // a relay whose service is down for good, with a fixed room beside it
    let [gone] = common::free_ports();
    let folder = common::configure("operations-offline", [gone, 1, 0], |_, text| text);
    let key = folder.join("../data");
    std::fs::create_dir_all(&key).unwrap();
    std::fs::write(key.join("relay.key"), "kiuk_synthetic-key-that-nobody-made").unwrap();
    let text = std::fs::read_to_string(folder.join("relay-service.toml")).unwrap()
        + "\n[[room]]\nname = \"Private\"\nport = 0\npassword = \"synthetic\"\n";
    let config = uprising_relay::config::parse(&text).unwrap();
    let relay = uprising_relay::open(&folder.join("relay-service.toml"), config).unwrap();
    let private = relay.rooms[0].address().to_string();
    let of_service = relay.rooms[1].address().to_string();
    let refused = Connection::join(&of_service, "Guest", "kiug_synthetic").err();
    assert!(refused.unwrap().contains("not answering"));

    let server = Server::start(0, "LAN", "synthetic", 6).unwrap();
    let rooms = [private, format!("127.0.0.1:{}", server.port())].map(|address| {
        let players = (0..6)
            .map(|at| Connection::join(&address, &format!("Player {at}"), "synthetic").unwrap());
        players.collect::<Vec<_>>()
    });
    let outcome = load::run(&rooms, traffic);
    assert!(outcome.is_good(), "{}", outcome.line());
    assert_eq!(outcome.wanted, 2 * 6 * 5 * 120);
}
