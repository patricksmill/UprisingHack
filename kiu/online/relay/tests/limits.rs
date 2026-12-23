//! Where the relay is stricter than the game's server on purpose.

mod common;

use std::io::Write;
use std::time::{Duration, Instant};

use common::{eventually, sees, Raw, SOON};
use room_conformance::room::{Connection, Server, BROADCAST};
use uprising_relay::protocol::{frame, ToRoom, VERSION};
use uprising_relay::room::{Limits, Room, Settings, LONGEST_NICKNAME};

fn open(capacity: usize, limits: Limits) -> (Room, String) {
    let settings = Settings {
        name: "limits".into(),
        password: String::new(),
        capacity,
        limits,
    };
    let room = Room::open("127.0.0.1:0".parse().unwrap(), settings).unwrap();
    let address = room.address().to_string();
    (room, address)
}

#[test]
fn a_member_that_stops_reading_is_dropped_and_stalls_nobody() {
    let limits = Limits {
        queue_bytes: 1024 * 1024,
        // long, so it is the full queue that ends it and not a slow write
        write_timeout: Duration::from_secs(60),
        ..Limits::default()
    };
    let (room, address) = open(3, limits);
    let sender = Connection::join(&address, "sender", "").unwrap();
    let healthy = Connection::join(&address, "healthy", "").unwrap();
    let mut stalled = Raw::join(&address, "stalled", "");
    sees(&healthy, &["sender", "healthy", "stalled"]);

    let (sending, receiving) = (sender.link(), healthy.link());
    let mut slowest = Duration::ZERO;
    let mut sent = 0;
    // one at a time: each has to reach the healthy member whatever the stalled one does
    while room.members().len() == 3 {
        assert!(sent < 2000, "the stalled member was never dropped");
        let started = Instant::now();
        sending.send(BROADCAST, vec![sent as u8; 60_000]);
        eventually("the packet reaches the healthy member", || {
            receiving.receive().len() == 1
        });
        slowest = slowest.max(started.elapsed());
        sent += 1;
    }
    println!("dropped after {sent} packets of 60 kB, slowest delivery {slowest:?}");
    assert!(slowest < Duration::from_secs(1), "{slowest:?}");
    sees(&healthy, &["sender", "healthy"]);
    stalled.closed_within(SOON);

    // its seat is free
    Connection::join(&address, "stalled", "").unwrap();
    // and closing doesn't wait out the write that was stuck
    let started = Instant::now();
    drop(room);
    assert!(started.elapsed() < SOON, "{:?}", started.elapsed());
}

/// Why the relay has queues: the game's server writes with its room locked.
/// Run with `--ignored`, it describes that server and guards nothing of ours.
#[test]
#[ignore = "shows how the game's own server behaves"]
fn the_games_server_stalls_with_its_slowest_member() {
    let server = Server::start(0, "stalls", "", 3).unwrap();
    let address = format!("127.0.0.1:{}", server.port());
    let sender = Connection::join(&address, "sender", "").unwrap();
    let healthy = Connection::join(&address, "healthy", "").unwrap();
    let stalled = Raw::join(&address, "stalled", "");
    let (sending, receiving) = (sender.link(), healthy.link());
    let froze = (0..2000).find(|_| {
        sending.send(BROADCAST, vec![0; 60_000]);
        let end = Instant::now() + Duration::from_secs(2);
        while receiving.receive().is_empty() {
            if Instant::now() > end {
                return true;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        false
    });
    println!("froze at packet {froze:?}");
    // or the server's drop waits for the lock forever
    drop(stalled);
    assert!(froze.is_some());
}

#[test]
fn connections_that_never_say_hello_are_capped() {
    let limits = Limits {
        most_pending: 3,
        hello_timeout: Duration::from_secs(1),
        ..Limits::default()
    };
    let (_room, address) = open(2, limits);
    let mut silent: Vec<_> = (0..3).map(|_| Raw::connect(&address)).collect();
    let mut extra = Raw::connect(&address);
    let started = Instant::now();
    extra.closed_within(SOON);
    assert!(
        started.elapsed() < Duration::from_millis(900),
        "not by the timeout"
    );
    for connection in &mut silent {
        connection.closed_within(SOON);
    }
    // seated members don't count
    let members = ["a", "b"].map(|name| Connection::join(&address, name, "").unwrap());
    sees(&members[0], &["a", "b"]);
}

#[test]
fn a_hello_that_trickles_in_runs_out_of_time() {
    let limits = Limits {
        hello_timeout: Duration::from_millis(500),
        ..Limits::default()
    };
    let (room, address) = open(2, limits);
    let hello = frame(&ToRoom::Hello {
        version: VERSION,
        nickname: "slow".into(),
        password: String::new(),
    })
    .unwrap();
    let mut raw = Raw::connect(&address);
    // never quiet for long, but 1.4 s in all
    for byte in &hello {
        if raw.0.write_all(&[*byte]).is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    raw.closed_within(SOON);
    assert!(room.members().is_empty());
}

#[test]
fn overlong_names_cannot_break_the_member_list() {
    let (_room, address) = open(3, Limits::default());
    let inside = Connection::join(&address, "inside", "").unwrap();
    let long = "n".repeat(LONGEST_NICKNAME + 1);
    let refused = Connection::join(&address, &long, "").err().unwrap();
    assert!(refused.ends_with("the nickname is too long"), "{refused}");
    Connection::join(&address, &long[1..], "").unwrap();

    let player = Connection::join(&address, "player", "").unwrap();
    player.playing(&"g".repeat(60_000));
    eventually("the player is let go", || !player.open());
    sees(&inside, &["inside"]);
    assert!(inside.open());
}

#[test]
fn closing_waits_for_every_thread_and_frees_the_port() {
    let (room, address) = open(2, Limits::default());
    let member = Connection::join(&address, "member", "").unwrap();
    let mut silent = Raw::connect(&address);
    std::thread::sleep(Duration::from_millis(100));
    let started = Instant::now();
    drop(room);
    // well under the five seconds the silent one had left
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
    silent.closed_within(SOON);
    eventually("the member notices", || !member.open());
    let settings = Settings {
        name: "again".into(),
        password: String::new(),
        capacity: 2,
        limits: Limits::default(),
    };
    Room::open(address.parse().unwrap(), settings).unwrap();
}
