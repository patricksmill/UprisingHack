//! A database as S2 left it, opened by this version.

mod common;

use common::*;
use rusqlite::Connection;
use uprising_contract::*;
use uprising_service::sqlite::Sqlite;

/// Every row of the tables S2 had, for the columns S2 had.
fn everything(file: &std::path::Path) -> Vec<(String, Vec<String>)> {
    let old = Connection::open_in_memory().unwrap();
    old.execute_batch(include_str!("../migrations/0001_first.sql"))
        .unwrap();
    let names = |connection: &Connection, sql: &str| -> Vec<String> {
        let mut statement = connection.prepare(sql).unwrap();
        let rows = statement.query_map([], |row| row.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    };
    let tables = names(
        &old,
        "SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name",
    );
    let now = Connection::open(file).unwrap();
    tables
        .into_iter()
        .map(|table| {
            let columns = names(
                &old,
                &format!("SELECT name FROM pragma_table_info('{table}')"),
            );
            let row = columns.join(", ");
            let rows = names(
                &now,
                &format!("SELECT json_array({row}) FROM {table} ORDER BY 1"),
            );
            (table, rows)
        })
        .collect()
}

#[test]
fn an_s2_database_loses_nothing() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("upgrade");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("service.sqlite");
    // written by S2's own schema, with a value of every kind
    let session = "kius_synthetic-session";
    let seat = "kiut_synthetic-seat";
    let hash = |secret: &str| {
        use base64::prelude::{Engine, BASE64_URL_SAFE_NO_PAD};
        use sha2::{Digest, Sha256};
        BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(secret))
    };
    let now: i64 = 1_800_000_000_000;
    let later = now + HOUR;
    let old = Connection::open(&file).unwrap();
    old.execute_batch(include_str!("../migrations/0001_first.sql"))
        .unwrap();
    old.execute_batch(&format!(
        "PRAGMA user_version = 1;
         INSERT INTO accounts VALUES ('a_one', {now}), ('a_two', {now});
         INSERT INTO identities VALUES
             ('steam', '70000000000000001', 'a_one', NULL, NULL, {now}),
             ('discord', '2', 'a_one', 'Synthetic Pit', 'https://pictures.example/2', {now}),
             ('steam', '70000000000000002', 'a_two', NULL, NULL, {now});
         INSERT INTO sessions VALUES ('{session}', 'a_one', {now}, {later});
         INSERT INTO flows VALUES ('f', 's', 'steam', 'a_one', 'v', 50000, {later}, 0,
             NULL, NULL, NULL, NULL);
         INSERT INTO provider_nonces VALUES ('steam', 'n', {later});
         INSERT INTO rooms VALUES ('r_one', 'Synthetic Skyworld', 'invite', 'free_for_all',
             'us-east', 1, 'synthetic-usa-60', 4, 'p_one', 2, 7, NULL, {now});
         INSERT INTO invites VALUES ('i_one', 'r_one', '{code}', 3, 1, {later}, 0);
         INSERT INTO seats VALUES
             ('p_one', 'r_one', 1, '{seat}', NULL, 'a_one', NULL, 'Pit', 'pit', {now}, NULL,
              'c-one', {now}, NULL, 1, 1, NULL, NULL),
             ('p_two', 'r_one', 2, 'h', 'q', NULL, 'i_one', 'Guest', 'guest', {now}, {later},
              NULL, NULL, {now}, 1, 1, 'g', {later});
         INSERT INTO ended_seats VALUES ('e', 'removed', {later});",
        session = hash(session),
        seat = hash(seat),
        code = hash("SYNTHET1C0DE"),
    ))
    .unwrap();
    drop(old);
    let before = everything(&file);
    assert_eq!(before.len(), 9);
    assert!(
        before.iter().all(|(_, rows)| !rows.is_empty()),
        "{before:?}"
    );
    drop(Sqlite::open(&file).unwrap());
    assert_eq!(everything(&file), before);
    // opening it again changes nothing either
    drop(Sqlite::open(&file).unwrap());
    assert_eq!(everything(&file), before);

    // and all of it still works
    let world = World::on(Sqlite::open(&file).unwrap());
    world.sync(&["c-one"]);
    let account = world.service.account(Some(session)).unwrap().account;
    assert_eq!(account.identities.len(), 2);
    let profile = account.profile.unwrap();
    assert_eq!(profile.name, "Synthetic Pit", "from what Discord said");
    assert_eq!(profile.friend_code.len(), 14);
    assert!(!profile.discoverable && profile.role == Role::Player);
    let statistics = world.service.statistics(Some(session)).unwrap();
    assert!(!statistics.consent);
    let room = world.service.seat_room(Some(seat)).unwrap().room;
    assert_eq!((room.summary.humans, room.summary.host_epoch), (2, 2));
    assert!(!room.summary.locked && !room.summary.password);
    world.reserve("synt-het1-c0de", "Late").unwrap();
    let again = world.sign_in(ProviderName::Steam, "70000000000000002");
    assert_eq!(again.account.account_id, "a_two");
}

/// Rooms that were open get a party of their own, so nobody has to open a new one.
#[test]
fn rooms_from_before_can_be_shown_in_discord() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("upgrade-party");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("service.sqlite");
    let old = Connection::open(&file).unwrap();
    old.execute_batch(include_str!("../migrations/0001_first.sql"))
        .unwrap();
    old.execute_batch(include_str!("../migrations/0002_public.sql"))
        .unwrap();
    old.pragma_update(None, "user_version", 2).unwrap();
    for id in ["r_one", "r_two"] {
        old.execute(
            "INSERT INTO rooms (id, name, visibility, mode, region, protocol, profile, capacity,
                                host_epoch, revision, created_at)
             VALUES (?, 'One', 'invite', 'light_vs_dark', 'us-east', 1, 'p', 6, 1, 1, 1)",
            [id],
        )
        .unwrap();
    }
    drop(old);
    drop(Sqlite::open(&file).unwrap());
    let now = Connection::open(&file).unwrap();
    let sql = "SELECT count(DISTINCT party_id) FROM rooms WHERE length(party_id) = 34
               AND members_invite = 0";
    let count: u32 = now.query_row(sql, [], |row| row.get(0)).unwrap();
    assert_eq!(count, 2);
}

#[test]
fn a_database_from_the_future_is_left_alone() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("future");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("service.sqlite");
    drop(Sqlite::open(&file).unwrap());
    let direct = Connection::open(&file).unwrap();
    direct.pragma_update(None, "user_version", 99).unwrap();
    assert!(Sqlite::open(&file).err().unwrap().contains("newer"));
}

/// Rounds could be broken altogether and people would still play.
#[test]
fn rooms_work_without_anything_about_rounds() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("no-rounds");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("service.sqlite");
    let world = World::on(Sqlite::open(&file).unwrap());
    let direct = Connection::open(&file).unwrap();
    direct
        .execute_batch(
            "DROP TABLE round_players; DROP TABLE rounds; DROP TABLE round_flags;
             DROP TABLE mode_statistics; DROP TABLE weapon_statistics;",
        )
        .unwrap();
    let [host, other] = ["Host", "Other"].map(|name| world.person(name));
    let (room, first) = world.open(&host, Visibility::Public, 4);
    assert!(world.service.start_round(token(&first)).is_err());
    let second = world.sit(&other, &room);
    world.connect(&second, "reconnected");
    let player_id = second.player_id.clone();
    let request = PlayerRequest { player_id };
    world
        .service
        .transfer_host(token(&first), &request)
        .unwrap();
    world.service.leave(token(&second)).unwrap();
    let summary = world.room(&first).summary;
    assert_eq!(summary.host_id, Some(first.player_id.clone()));
    let guest = world.person("Quick");
    assert!(matches!(
        world.quick_join(&guest, &[]).unwrap(),
        QuickJoinResponse::Joined(_)
    ));
}

/// Nothing gives a guest such a seat. Were there one all the same, it would get
/// no further than the relay.
#[test]
fn a_guest_with_a_seat_in_a_public_room_is_refused_at_the_relay() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("smuggled");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("service.sqlite");
    let world = World::on(Sqlite::open(&file).unwrap());
    let [host, other] = ["Host", "Other"].map(|name| world.person(name));
    let (room, _) = world.open(&host, Visibility::Public, 4);
    let seat = world.enter(&other, &room).unwrap().seat;
    let grant = world.grant(&seat).unwrap();
    let direct = Connection::open(&file).unwrap();
    let changed = direct
        .execute(
            "UPDATE seats SET account_id = NULL WHERE player_id = ?",
            [&seat.player_id],
        )
        .unwrap();
    assert_eq!(changed, 1);
    assert!(world.admit("smuggled", &grant).is_none());
}
