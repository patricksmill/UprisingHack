//! A listener for the rooms of a service, with the game's client and a service
//! made of a table.

mod common;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{eventually, sees, Raw};
use room_conformance::room::{Connection, BROADCAST};
use uprising_relay::authority::{Admitted, Authority, Refusal};
use uprising_relay::protocol::{FromRoom, VERSION};
use uprising_relay::room::{Limits, Room, Settings};

#[derive(Default)]
struct Table {
    grants: Mutex<HashMap<String, Admitted>>,
    asked: Mutex<Vec<String>>,
    /// connections as they were named, in order
    admitted: Mutex<Vec<String>>,
    left: Mutex<Vec<String>>,
    reported: Mutex<Vec<String>>,
    close: Mutex<HashSet<String>>,
    turns: AtomicU64,
    down: Mutex<bool>,
}

impl Table {
    fn grant(&self, room: &str, player: &str, nickname: &str) -> String {
        let turn = self.turns.fetch_add(1, Ordering::SeqCst) + 1;
        let grant = format!("kiug_{turn}");
        let admitted = Admitted {
            room_id: room.into(),
            room_name: format!("Room {room}"),
            player_id: player.into(),
            nickname: nickname.into(),
            turn,
        };
        self.grants.lock().unwrap().insert(grant.clone(), admitted);
        grant
    }
}

impl Authority for Table {
    fn admit(&self, connection: &str, grant: &str) -> Result<Admitted, Refusal> {
        self.asked.lock().unwrap().push(grant.into());
        if *self.down.lock().unwrap() {
            return Err(Refusal::Unavailable);
        }
        let admitted = self.grants.lock().unwrap().remove(grant);
        if admitted.is_some() {
            self.admitted.lock().unwrap().push(connection.into());
        }
        admitted.ok_or(Refusal::Invalid)
    }

    fn left(&self, connection: &str) {
        self.left.lock().unwrap().push(connection.into());
    }

    fn sync(&self, connections: Vec<String>) -> Result<Vec<String>, Refusal> {
        if *self.down.lock().unwrap() {
            return Err(Refusal::Unavailable);
        }
        let close = self.close.lock().unwrap();
        let answer = connections.iter().filter(|name| close.contains(*name));
        let answer = answer.cloned().collect();
        *self.reported.lock().unwrap() = connections;
        Ok(answer)
    }
}

fn open() -> (Arc<Table>, Room, String) {
    let table = Arc::new(Table::default());
    let any = "127.0.0.1:0".parse().unwrap();
    let room = Room::serve(any, table.clone(), Limits::default(), None).unwrap();
    let address = room.address().to_string();
    (table, room, address)
}

fn refusal(address: &str, password: &str) -> String {
    Connection::join(address, "Pit", password)
        .err()
        .expect("should be turned away")
}

#[test]
fn only_a_grant_gets_in_and_nothing_else_is_passed_on() {
    let (table, room, address) = open();
    for password in [
        "",
        "synthetic-password",
        "kius_session",
        "kiut_seat",
        "KIUG_1",
    ] {
        assert!(refusal(&address, password).contains("not valid, join again"));
    }
    assert!(table.asked.lock().unwrap().is_empty());
    assert!(refusal(&address, "kiug_made-up").contains("not valid, join again"));

    let grant = table.grant("a", "p1", "Pit");
    let pit = Connection::join(&address, "Somebody else", &grant).unwrap();
    assert_eq!(pit.room(), "Room a");
    sees(&pit, &["Pit"]);
    assert!(refusal(&address, &grant).contains("not valid"), "used");
    assert_eq!(room.members().len(), 1);
}

#[test]
fn another_version_is_refused_before_its_grant_is_used() {
    let (table, _room, address) = open();
    let grant = table.grant("a", "p1", "Pit");
    let mut old = Raw::connect(&address);
    old.hello(VERSION + 1, "Pit", &grant);
    assert!(matches!(old.receive(), FromRoom::Refused(why) if why.contains("version")));
    Connection::join(&address, "Pit", &grant).unwrap();
}

#[test]
fn a_fixed_room_never_takes_a_grant() {
    for password in ["", "synthetic-password"] {
        let settings = Settings {
            name: "LAN".into(),
            password: password.into(),
            capacity: 6,
            limits: Limits::default(),
        };
        let room = Room::open("127.0.0.1:0".parse().unwrap(), settings).unwrap();
        let address = room.address().to_string();
        assert!(refusal(&address, "kiug_1").contains("takes a password"));
        Connection::join(&address, "Pit", password).unwrap();
    }
}

#[test]
fn grants_need_tls_beyond_this_computer() {
    let refused = |address: &str| {
        let authority = Arc::new(Table::default());
        Room::serve(address.parse().unwrap(), authority, Limits::default(), None).err()
    };
    for address in ["0.0.0.0:0", "[::]:0"] {
        assert!(refused(address).unwrap().to_string().contains("need TLS"));
    }
    assert!(refused("127.0.0.1:0").is_none());
}

#[test]
fn rooms_behind_one_listener_know_nothing_of_each_other() {
    let (table, _room, address) = open();
    let join = |room: &str, player: &str, nickname: &str| {
        Connection::join(&address, nickname, &table.grant(room, player, nickname)).unwrap()
    };
    let (a1, a2) = (join("a", "p1", "Pit"), join("a", "p2", "Viridi"));
    let (b1, b2) = (join("b", "p3", "Pit"), join("b", "p4", "Magnus"));
    sees(&a1, &["Pit", "Viridi"]);
    sees(&b1, &["Pit", "Magnus"]);
    let links = [&a1, &a2, &b1, &b2].map(Connection::link);
    links[0].send(BROADCAST, b"for a".to_vec());
    // the second member of either room has the same address
    links[2].send(b2.mac(), b"for b2".to_vec());
    let mut got = [const { Vec::new() }; 4];
    eventually("both packets", || {
        for (link, got) in links.iter().zip(&mut got) {
            got.extend(link.receive().into_iter().map(|(_, body)| body));
        }
        !got[1].is_empty() && !got[3].is_empty()
    });
    std::thread::sleep(Duration::from_millis(100));
    for (link, got) in links.iter().zip(&mut got) {
        got.extend(link.receive().into_iter().map(|(_, body)| body));
    }
    assert_eq!(
        got,
        [
            vec![],
            vec![b"for a".to_vec()],
            vec![],
            vec![b"for b2".to_vec()]
        ]
    );
}

#[test]
fn a_reconnect_takes_the_place_of_the_old_connection() {
    let (table, room, address) = open();
    let first = Connection::join(&address, "Pit", &table.grant("a", "p1", "Pit")).unwrap();
    let other = Connection::join(&address, "Viridi", &table.grant("a", "p2", "Viridi")).unwrap();
    sees(&other, &["Pit", "Viridi"]);
    // the old one never hung up
    let second = Connection::join(&address, "Pit", &table.grant("a", "p1", "Pit")).unwrap();
    eventually("the old connection ends", || !first.open());
    assert_ne!(first.mac(), second.mac());
    sees(&other, &["Viridi", "Pit"]);
    assert_eq!(room.members().len(), 2);
    let old = table.admitted.lock().unwrap()[0].clone();
    eventually("the service hears of it", || {
        table.left.lock().unwrap().contains(&old)
    });
    assert!(second.open());
}

#[test]
fn an_older_grant_does_not_push_out_a_newer_connection() {
    let (table, _room, address) = open();
    // both were admitted, the older just gets to its seat later
    let (old, new) = (table.grant("a", "p1", "Pit"), table.grant("a", "p1", "Pit"));
    let pit = Connection::join(&address, "Pit", &new).unwrap();
    assert!(refusal(&address, &old).contains("not valid"));
    assert!(pit.open());
    assert_eq!(
        table.left.lock().unwrap().len(),
        1,
        "and the service is told"
    );
}

#[test]
fn the_service_can_have_someone_hung_up_on() {
    let (table, _room, address) = open();
    let pit = Connection::join(&address, "Pit", &table.grant("a", "p1", "Pit")).unwrap();
    let viridi = Connection::join(&address, "Viridi", &table.grant("a", "p2", "Viridi")).unwrap();
    eventually("both reported", || {
        table.reported.lock().unwrap().len() == 2
    });
    let removed = table.admitted.lock().unwrap()[1].clone();
    table.close.lock().unwrap().insert(removed);
    eventually("the end of it", || !viridi.open());
    sees(&pit, &["Pit"]);
}

#[test]
fn who_is_in_stays_while_the_service_is_away() {
    let (table, _room, address) = open();
    let pit = Connection::join(&address, "Pit", &table.grant("a", "p1", "Pit")).unwrap();
    let viridi = Connection::join(&address, "Viridi", &table.grant("a", "p2", "Viridi")).unwrap();
    *table.down.lock().unwrap() = true;
    let grant = table.grant("a", "p3", "Magnus");
    assert!(refusal(&address, &grant).contains("not answering, try again"));
    // over a sync or two
    std::thread::sleep(Duration::from_millis(2200));
    let (from, to) = (pit.link(), viridi.link());
    from.send(BROADCAST, b"still here".to_vec());
    eventually("a packet", || !to.receive().is_empty());
    *table.down.lock().unwrap() = false;
    Connection::join(&address, "Magnus", &grant).unwrap();
}
