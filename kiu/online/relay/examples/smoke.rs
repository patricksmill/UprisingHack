//! Joins every room of a relay that is already running with the game's own
//! client: `cargo run --example smoke -- config/example.toml`.
//! The rooms have to be empty.

use std::time::{Duration, Instant};

use room_conformance::room::{Connection, Link, BROADCAST};
use uprising_relay::config;

fn receive(link: &Link) -> Vec<Vec<u8>> {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let got = link.receive();
        if !got.is_empty() || Instant::now() > end {
            return got.into_iter().map(|(_, body)| body).collect();
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("usage: smoke <config>");
    let rooms = config::parse(&std::fs::read_to_string(path).unwrap())
        .unwrap()
        .rooms;
    let mut joined = Vec::new();
    for (address, settings) in &rooms {
        let address = address.to_string();
        let refused = Connection::join(&address, "stranger", "not-the-password").err();
        assert!(
            settings.password.is_empty() || refused.is_some(),
            "{address} took a wrong password"
        );
        let pair = ["smoke-1", "smoke-2"].map(|nickname| {
            Connection::join(&address, nickname, &settings.password)
                .unwrap_or_else(|error| panic!("{address}: {error}"))
        });
        assert_eq!(pair[0].room(), settings.name);
        println!(
            "joined {} on {address} twice, wrong password refused",
            settings.name
        );
        let links = pair.each_ref().map(Connection::link);
        joined.push((settings.name.clone(), pair, links));
    }
    for (name, pair, [first, second]) in &joined {
        first.send(BROADCAST, format!("all of {name}").into_bytes());
        second.send(pair[0].mac(), format!("first of {name}").into_bytes());
    }
    for (name, _, [first, second]) in &joined {
        assert_eq!(receive(second), [format!("all of {name}").into_bytes()]);
        assert_eq!(receive(first), [format!("first of {name}").into_bytes()]);
        println!("{name}: broadcast and directed packets arrived, nothing else");
    }
    // whatever leaked late would be here by now
    std::thread::sleep(Duration::from_millis(200));
    for (name, _, links) in &joined {
        assert!(links.iter().all(|link| link.receive().is_empty()), "{name}");
    }
    println!("ok");
}
