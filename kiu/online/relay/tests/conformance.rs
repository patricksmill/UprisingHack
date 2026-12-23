//! One suite, run against the game's own `room::Server` and against the relay.
//! `game::` tests say what the behaviour is, `relay::` tests that ours is the same.

mod common;

use std::any::Any;
use std::time::Duration;

use common::{eventually, sees, Fixtures, Raw, SOON};
use room_conformance::room::{Connection, Link, Server, BROADCAST};
use uprising_relay::protocol::{frame, FromRoom, ToRoom, LARGEST, VERSION};
use uprising_relay::room::{Limits, Room, Settings};

/// An open room, closed when dropped.
struct Host {
    address: String,
    room: Box<dyn Any>,
}

/// Opens a room with a name, password and capacity.
type Open = fn(&str, &str, usize) -> Host;

fn game_server(name: &str, password: &str, capacity: usize) -> Host {
    let server = Server::start(0, name, password, capacity).unwrap();
    Host {
        address: format!("127.0.0.1:{}", server.port()),
        room: Box::new(server),
    }
}

fn relay_room(name: &str, password: &str, capacity: usize) -> Host {
    let settings = Settings {
        name: name.into(),
        password: password.into(),
        capacity,
        limits: Limits::default(),
    };
    let room = Room::open("127.0.0.1:0".parse().unwrap(), settings).unwrap();
    Host {
        address: room.address().to_string(),
        room: Box::new(room),
    }
}

macro_rules! conformance {
    ($($case:ident)*) => {
        mod game { $(#[test] fn $case() { super::$case(super::game_server) })* }
        mod relay { $(#[test] fn $case() { super::$case(super::relay_room) })* }
    };
}

conformance! {
    directed_and_broadcast_delivery
    six_members_in_one_room
    rooms_share_nothing
    refusals_and_their_order
    capacity_is_at_least_two
    an_abrupt_disconnect_is_announced_and_frees_the_seat
    macs_count_up_and_are_not_reused
    playing_announces_the_members_again
    the_member_list_comes_before_a_newcomers_packets
    a_late_hello_is_ignored
    bytes_after_a_message_in_its_frame_are_ignored
    a_burst_arrives_whole_and_in_order
    the_largest_packet_gets_through
    a_bad_frame_ends_only_that_connection
    a_first_message_other_than_hello_ends_the_connection
    a_silent_connection_is_closed_after_five_seconds
    closing_the_room_ends_every_connection
    the_fixtures_are_what_goes_over_the_wire
}

fn join(host: &Host, nickname: &str, password: &str) -> Connection {
    Connection::join(&host.address, nickname, password).unwrap()
}

fn refusal(host: &Host, nickname: &str, password: &str) -> String {
    match Connection::join(&host.address, nickname, password) {
        Ok(_) => panic!("{nickname} got in"),
        Err(reason) => reason,
    }
}

/// Everything that came up to and including the packet `last`. A packet that
/// should not have come shows up in front of it, no guessing how long to wait.
fn until(link: &Link, last: &[u8]) -> Vec<([u8; 6], Vec<u8>)> {
    let mut got = Vec::new();
    eventually("the last packet", || {
        got.extend(link.receive());
        got.iter().any(|(_, body)| body == last)
    });
    got
}

fn directed_and_broadcast_delivery(open: Open) {
    let host = open("delivery", "", 6);
    let [a, b, c] = ["a", "b", "c"].map(|name| join(&host, name, ""));
    let [to_a, to_b, to_c] = [&a, &b, &c].map(Connection::link);

    to_a.send(b.mac(), b"only b".to_vec());
    to_a.send([0x02, 0x5A, 0x4B, 9, 9, 9], b"nobody".to_vec());
    to_a.send(a.mac(), b"myself".to_vec());
    to_a.send(BROADCAST, b"all".to_vec());
    let from_a = |body: &[u8]| (a.mac(), body.to_vec());
    assert_eq!(until(&to_b, b"all"), [from_a(b"only b"), from_a(b"all")]);
    assert_eq!(until(&to_c, b"all"), [from_a(b"all")]);

    // a's own broadcast and packet to itself would be in front of this
    to_b.send(a.mac(), b"back".to_vec());
    assert_eq!(until(&to_a, b"back"), [(b.mac(), b"back".to_vec())]);
}

fn six_members_in_one_room(open: Open) {
    let host = open("six", "synthetic", 6);
    let names = ["1", "2", "3", "4", "5", "6"];
    let members = names.map(|name| join(&host, name, "synthetic"));
    let links = members.each_ref().map(Connection::link);
    for member in &members {
        sees(member, &names);
        assert_eq!(member.room(), "six");
    }
    assert!(refusal(&host, "7", "synthetic").ends_with("the room is full"));

    for (from, link) in links.iter().enumerate() {
        for (to, member) in members.iter().enumerate() {
            if from != to {
                link.send(member.mac(), format!("{from} to {to}").into_bytes());
            }
        }
        link.send(BROADCAST, format!("{from} to all").into_bytes());
    }
    for (to, link) in links.iter().enumerate() {
        let mut got = Vec::new();
        eventually("two packets from each of the others", || {
            got.extend(link.receive());
            got.len() >= 10
        });
        for (from, member) in members.iter().enumerate().filter(|(from, _)| *from != to) {
            let theirs: Vec<_> = got.iter().filter(|(mac, _)| *mac == member.mac()).collect();
            assert_eq!(theirs[0].1, format!("{from} to {to}").into_bytes());
            assert_eq!(theirs[1].1, format!("{from} to all").into_bytes());
        }
        assert_eq!(got.len(), 10);
    }
}

fn rooms_share_nothing(open: Open) {
    let (one, two) = (open("one", "first", 2), open("two", "second", 2));
    assert!(refusal(&one, "x", "second").ends_with("the password is wrong"));
    assert!(refusal(&two, "x", "first").ends_with("the password is wrong"));

    // the same nicknames and the same MACs in both, so only the room tells them apart
    let [a1, b1] = ["a", "b"].map(|name| join(&one, name, "first"));
    let [a2, b2] = ["a", "b"].map(|name| join(&two, name, "second"));
    assert_eq!((a1.mac(), b1.mac()), (a2.mac(), b2.mac()));
    assert_eq!((a1.room(), a2.room()), ("one", "two"));
    let [from_a1, to_b1, from_a2, to_b2] = [&a1, &b1, &a2, &b2].map(Connection::link);

    from_a1.send(BROADCAST, b"one, to all".to_vec());
    from_a1.send(b1.mac(), b"one, to b".to_vec());
    // both have to be thru before room two talks, or a leak could still be on its way
    assert_eq!(until(&to_b1, b"one, to b").len(), 2);
    from_a2.send(b2.mac(), b"two".to_vec());
    assert_eq!(until(&to_b2, b"two"), [(a2.mac(), b"two".to_vec())]);
    assert!(to_b1.receive().is_empty());

    // neither does who plays what, or leaves
    a1.playing("game of one");
    eventually("b in one hears of the game", || {
        b1.members()
            .iter()
            .any(|member| member.game == "game of one")
    });
    drop(a1);
    sees(&b1, &["b"]);
    sees(&b2, &["a", "b"]);
    assert!(b2.members().iter().all(|member| member.game.is_empty()));
}

fn refusals_and_their_order(open: Open) {
    let host = open("refusals", "synthetic", 2);
    let refused = |version, nickname: &str, password: &str| {
        let mut raw = Raw::connect(&host.address);
        raw.hello(version, nickname, password);
        let FromRoom::Refused(reason) = raw.receive() else {
            panic!("{nickname} wasn't refused")
        };
        raw.closed_within(SOON);
        reason
    };
    let first = join(&host, "first", "synthetic");
    assert_eq!(
        refused(VERSION, "first", "synthetic"),
        "someone in the room has that nickname"
    );
    let _second = join(&host, "second", "synthetic");
    // each of these is also wrong in every way that is checked after it
    assert_eq!(
        refused(VERSION + 1, "first", "wrong"),
        "the room is for another version of UprisingHack"
    );
    assert_eq!(refused(VERSION, "first", "wrong"), "the password is wrong");
    assert_eq!(refused(VERSION, "first", "synthetic"), "the room is full");
    // and nobody inside noticed
    sees(&first, &["first", "second"]);
}

fn capacity_is_at_least_two(open: Open) {
    let host = open("small", "", 0);
    let _first = join(&host, "first", "");
    let _second = join(&host, "second", "");
    assert!(refusal(&host, "third", "").ends_with("the room is full"));
}

fn an_abrupt_disconnect_is_announced_and_frees_the_seat(open: Open) {
    let host = open("abrupt", "", 2);
    let stays = join(&host, "stays", "");
    let leaves = join(&host, "leaves", "");
    let link = stays.link();
    sees(&stays, &["stays", "leaves"]);
    assert!(refusal(&host, "next", "").ends_with("the room is full"));
    let gone = leaves.mac();
    drop(leaves);
    sees(&stays, &["stays"]);
    assert_eq!(link.member_macs(), Some(vec![stays.mac()]));

    // seat and nickname are both free again
    let back = join(&host, "leaves", "");
    assert_ne!(back.mac(), gone);
    sees(&stays, &["stays", "leaves"]);
    back.link().send(stays.mac(), b"hello again".to_vec());
    assert_eq!(until(&link, b"hello again").len(), 1);
}

fn macs_count_up_and_are_not_reused(open: Open) {
    let host = open("macs", "", 2);
    let first = join(&host, "first", "");
    assert_eq!(first.mac(), [0x02, 0x5A, 0x4B, 0, 0, 1]);
    for number in 2..6 {
        let member = join(&host, "guest", "");
        assert_eq!(member.mac(), [0x02, 0x5A, 0x4B, 0, 0, number]);
        // a refusal takes no number
        refusal(&host, "third", "");
        drop(member);
        sees(&first, &["first"]);
    }
}

fn playing_announces_the_members_again(open: Open) {
    let host = open("playing", "", 2);
    let mut watcher = Raw::join(&host.address, "watcher", "");
    assert!(matches!(watcher.receive(), FromRoom::Members(members) if members.len() == 1));
    let player = join(&host, "player", "");
    assert!(matches!(watcher.receive(), FromRoom::Members(members) if members.len() == 2));
    for game in ["0004000000030100", ""] {
        player.playing(game);
        let FromRoom::Members(members) = watcher.receive() else {
            panic!("expected the members")
        };
        assert_eq!(members[1].nickname, "player");
        assert_eq!(members[1].game, game);
    }
}

fn the_member_list_comes_before_a_newcomers_packets(open: Open) {
    let host = open("order", "", 2);
    let mut watcher = Raw::join(&host.address, "watcher", "");
    assert!(matches!(watcher.receive(), FromRoom::Members(_)));
    for round in 0..20 {
        // hello and a packet in one write, nothing sooner is possible
        let mut newcomer = Raw::connect(&host.address);
        let mut both = frame(&ToRoom::Hello {
            version: VERSION,
            nickname: format!("newcomer {round}"),
            password: String::new(),
        })
        .unwrap();
        both.extend(
            frame(&ToRoom::Packet {
                to: BROADCAST,
                body: vec![round],
            })
            .unwrap(),
        );
        newcomer.bytes(&both);
        let FromRoom::Welcome { mac, .. } = newcomer.receive() else {
            panic!("a welcome comes first")
        };
        assert!(matches!(newcomer.receive(), FromRoom::Members(members) if members.len() == 2));
        assert!(matches!(watcher.receive(),
            FromRoom::Members(members) if members.iter().any(|member| member.mac == mac)));
        assert!(matches!(watcher.receive(),
            FromRoom::Packet { from, body } if from == mac && body == [round]));
        drop(newcomer);
        assert!(matches!(watcher.receive(), FromRoom::Members(members) if members.len() == 1));
    }
}

fn a_late_hello_is_ignored(open: Open) {
    let host = open("late", "synthetic", 2);
    let listener = join(&host, "listener", "synthetic");
    let link = listener.link();
    let mut raw = Raw::join(&host.address, "raw", "synthetic");
    raw.hello(99, "somebody else", "wrong");
    raw.send(&ToRoom::Packet {
        to: BROADCAST,
        body: b"still here".to_vec(),
    });
    until(&link, b"still here");
    sees(&listener, &["listener", "raw"]);
}

fn bytes_after_a_message_in_its_frame_are_ignored(open: Open) {
    let host = open("trailing", "", 2);
    let listener = join(&host, "listener", "");
    let link = listener.link();
    let mut raw = Raw::join(&host.address, "raw", "");
    let mut padded = frame(&ToRoom::Packet {
        to: BROADCAST,
        body: b"padded".to_vec(),
    })
    .unwrap();
    padded.extend([1, 2, 3]);
    padded[0] += 3;
    raw.bytes(&padded);
    assert_eq!(until(&link, b"padded").len(), 1);
}

fn a_burst_arrives_whole_and_in_order(open: Open) {
    let host = open("burst", "", 2);
    let (from, to) = (join(&host, "from", ""), join(&host, "to", ""));
    let (sending, receiving) = (from.link(), to.link());
    let bodies: Vec<_> = (0..2000u32).map(|n| n.to_le_bytes().to_vec()).collect();
    for body in &bodies {
        sending.send(to.mac(), body.clone());
    }
    let got = until(&receiving, bodies.last().unwrap());
    assert!(got.into_iter().map(|(_, body)| body).eq(bodies));
}

fn the_largest_packet_gets_through(open: Open) {
    let host = open("large", "", 2);
    let (from, to) = (join(&host, "from", ""), join(&host, "to", ""));
    let (sending, receiving) = (from.link(), to.link());
    // the message's number, a MAC and a three byte length, then the body
    let body = vec![7; LARGEST - 10];
    sending.send(to.mac(), body.clone());
    assert_eq!(until(&receiving, &body), [(from.mac(), body)]);
}

fn a_bad_frame_ends_only_that_connection(open: Open) {
    let host = open("bad", "", 6);
    let (a, b) = (join(&host, "a", ""), join(&host, "b", ""));
    let (from_a, to_b) = (a.link(), b.link());
    let fixtures = Fixtures::load();
    for fixture in fixtures.0["invalid"].as_array().unwrap() {
        let bytes = common::hex(&fixture["frame"]);
        for seated in [false, true] {
            let mut raw = if seated {
                Raw::join(&host.address, "bad", "")
            } else {
                Raw::connect(&host.address)
            };
            raw.bytes(&bytes);
            if fixture["name"] == "truncated_frame" {
                raw.finish_sending();
            }
            raw.closed_within(SOON);
        }
        sees(&a, &["a", "b"]);
        from_a.send(b.mac(), b"unbothered".to_vec());
        assert_eq!(until(&to_b, b"unbothered").len(), 1);
    }
}

fn a_first_message_other_than_hello_ends_the_connection(open: Open) {
    let host = open("manners", "synthetic", 2);
    let inside = join(&host, "inside", "synthetic");
    let link = inside.link();
    let mut raw = Raw::connect(&host.address);
    raw.send(&ToRoom::Packet {
        to: BROADCAST,
        body: b"no hello".to_vec(),
    });
    raw.closed_within(SOON);
    sees(&inside, &["inside"]);
    assert!(link.receive().is_empty());
}

fn a_silent_connection_is_closed_after_five_seconds(open: Open) {
    let host = open("silent", "", 2);
    let mut silent = Raw::connect(&host.address);
    let started = std::time::Instant::now();
    // it holds no seat meanwhile
    let _a = join(&host, "a", "");
    let _b = join(&host, "b", "");
    silent.closed_within(Duration::from_secs(8));
    assert!(started.elapsed() > Duration::from_secs(4));
}

fn closing_the_room_ends_every_connection(open: Open) {
    let host = open("closing", "", 2);
    let (a, b) = (join(&host, "a", ""), join(&host, "b", ""));
    assert!(a.open() && b.open());
    drop(host.room);
    eventually("both notice", || !a.open() && !b.open());
}

/// The same conversation byte for byte, both what the room sends and what the
/// game's client does.
fn the_fixtures_are_what_goes_over_the_wire(open: Open) {
    let fixtures = Fixtures::load();
    let host = open("Synthetic Room A", "synthetic-room-a", 2);
    let expect =
        |raw: &mut Raw, name: &str| assert_eq!(raw.frame(), fixtures.frame(name), "{name}");
    let refused = |hello: &str, refusal: &str| {
        let mut raw = Raw::connect(&host.address);
        raw.bytes(&fixtures.frame(hello));
        expect(&mut raw, refusal);
    };

    let mut first = Raw::connect(&host.address);
    first.bytes(&fixtures.frame("hello"));
    expect(&mut first, "welcome");
    expect(&mut first, "members_one");
    refused("hello_wrong_version", "refused_version");
    refused("hello_wrong_password", "refused_password");
    refused("hello", "refused_nickname");

    let mut second = Raw::connect(&host.address);
    second.bytes(&fixtures.frame("hello_second_member"));
    expect(&mut second, "welcome_second_member");
    expect(&mut second, "members_two");
    expect(&mut first, "members_two");
    refused("hello", "refused_full");

    second.bytes(&fixtures.frame("playing"));
    expect(&mut first, "members_playing");
    expect(&mut second, "members_playing");
    second.bytes(&fixtures.frame("playing_nothing"));
    expect(&mut first, "members_two");
    expect(&mut second, "members_two");
    first.bytes(&fixtures.frame("packet_broadcast"));
    expect(&mut second, "packet_from_first");
    second.bytes(&fixtures.frame("packet_to_first"));
    expect(&mut first, "packet_from_second");
}

/// What the game's client sends, caught by a listener that is no room at all.
#[test]
fn the_games_client_sends_the_fixtures() {
    let fixtures = Fixtures::load();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let joining = std::thread::spawn(move || Connection::join(&address, "Pit", "synthetic-room-a"));
    let stream = listener.accept().unwrap().0;
    stream.set_read_timeout(Some(SOON)).unwrap();
    let mut room = Raw(stream);
    assert_eq!(room.frame(), fixtures.frame("hello"));
    room.bytes(&fixtures.frame("welcome"));
    let client = joining.join().unwrap().unwrap();
    assert_eq!(client.room(), "Synthetic Room A");

    client.playing("0004000000030100");
    assert_eq!(room.frame(), fixtures.frame("playing"));
    let link = client.link();
    link.send(BROADCAST, b"hello".to_vec());
    assert_eq!(room.frame(), fixtures.frame("packet_broadcast"));
    link.send(BROADCAST, vec![0xAB; 200]);
    assert_eq!(room.frame(), fixtures.frame("packet_two_byte_length"));

    room.bytes(&fixtures.frame("members_two"));
    sees(&client, &["Pit", "Palutena"]);
    room.bytes(&fixtures.frame("packet_from_second"));
    assert_eq!(until(&link, &[0x00, 0xFF, 0x10]).len(), 1);
}
