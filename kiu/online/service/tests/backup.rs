//! Copies of the database: made in use, put back, and before an upgrade.

mod common;

use std::path::{Path, PathBuf};

use common::*;
use rusqlite::Connection;
use uprising_contract::*;
use uprising_service::backup::{backup, check, restore, InUse, DATABASE};
use uprising_service::sqlite::Sqlite;

fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("backup-{name}"));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn world(data: &Path) -> World {
    World::on(Sqlite::open(&data.join(DATABASE)).unwrap())
}

#[test]
fn a_backup_made_in_use_is_whole_and_can_be_put_back() {
    let data = folder("whole");
    let copies = folder("whole-copies");
    let before = world(&data);
    let [pit, viridi] = ["Pit", "Viridi"].map(|name| before.person(name));
    before.befriend(&pit, &viridi);
    let (_, seat) = before.open(&pit, Visibility::Public, 4);
    // while others write all the time
    let database = data.join(DATABASE);
    std::thread::scope(|scope| {
        let writing = scope.spawn(|| {
            for at in 0..200 {
                before.person(&format!("Somebody {at}"));
            }
        });
        for at in 0..5 {
            let to = copies.join(format!("{at}.sqlite"));
            backup(&database, &to).unwrap();
            check(&to).unwrap();
        }
        writing.join().unwrap();
    });
    let copy = copies.join("0.sqlite");
    let twice = backup(&database, &copy).unwrap_err();
    assert!(twice.contains("there already"), "{twice}");
    let after_backup = before.person("After the backup");
    drop(before);

    let replaced = restore(&data, &copy).unwrap().unwrap();
    check(&replaced).unwrap();
    let after = world(&data);
    // accounts and friends are back, whoever was signed in or in a room isn't
    let gone = after.service.account(pit.token());
    assert_eq!(why(gone), "unauthenticated/session_invalid");
    let gone = after.service.seat_room(token(&seat));
    assert_eq!(why(gone), "unauthenticated/seat_invalid");
    let again = after.person("Pit");
    assert_eq!((again.id, again.code), (pit.id, pit.code));
    let session = Some(again.session.as_str());
    let friends = after.service.friends(session).unwrap().friends;
    assert_eq!(friends[0].friend_id, viridi.id);
    assert_ne!(after.person("After the backup").id, after_backup.id);
    drop(after);
    // and back to what was replaced
    restore(&data, &replaced).unwrap();
    assert_eq!(world(&data).person("After the backup").id, after_backup.id);
}

#[test]
fn the_first_backup_makes_the_services_own_folder_and_no_other() {
    let data = folder("first");
    let before = world(&data);
    let database = data.join(DATABASE);
    let own = data.join("backups");
    assert!(!own.exists());
    backup(&database, &own.join("first.sqlite")).unwrap();
    check(&own.join("first.sqlite")).unwrap();
    // it may be a disk that isn't there now
    let elsewhere = data.join("elsewhere");
    assert!(backup(&database, &elsewhere.join("first.sqlite")).is_err());
    assert!(!elsewhere.exists());
    drop(before);
}

#[test]
fn nothing_is_restored_under_a_service_or_from_something_else() {
    let data = folder("refused");
    let copy = data.join("copy.sqlite");
    let person = world(&data).person("Pit");
    backup(&data.join(DATABASE), &copy).unwrap();
    let running = InUse::take(&data).unwrap();
    assert!(InUse::take(&data).is_err(), "nor a second service");
    let refused = restore(&data, &copy).unwrap_err();
    assert!(refused.contains("is running"), "{refused}");
    drop(running);

    let bad = |name: &str, bytes: &[u8]| {
        let path = data.join(name);
        std::fs::write(&path, bytes).unwrap();
        restore(&data, &path).unwrap_err()
    };
    assert!(bad("text", b"no database at all, but long enough").contains("no good backup"));
    let whole = std::fs::read(&copy).unwrap();
    assert!(bad("half", &whole[..whole.len() / 2]).contains("no good backup"));
    let other = data.join("other.sqlite");
    let connection = Connection::open(&other).unwrap();
    connection.execute_batch("CREATE TABLE a (b)").unwrap();
    assert!(restore(&data, &other)
        .unwrap_err()
        .contains("something else"));
    let newer = data.join("newer.sqlite");
    std::fs::copy(&copy, &newer).unwrap();
    let connection = Connection::open(&newer).unwrap();
    connection.pragma_update(None, "user_version", 99).unwrap();
    drop(connection);
    assert!(restore(&data, &newer).unwrap_err().contains("newer"));
    assert!(backup(&data.join("none.sqlite"), &data.join("x")).is_err());
    // after all that the database is what it was
    assert_eq!(world(&data).person("Pit").id, person.id);
}

#[test]
fn an_upgrade_leaves_a_copy_to_go_back_to() {
    let data = folder("upgrade");
    let database = data.join(DATABASE);
    let old = Connection::open(&database).unwrap();
    old.execute_batch(include_str!("../migrations/0001_first.sql"))
        .unwrap();
    old.execute_batch("PRAGMA user_version = 1; INSERT INTO accounts VALUES ('a_one', 5)")
        .unwrap();
    drop(old);
    drop(Sqlite::open(&database).unwrap());
    let copies = || {
        let files = std::fs::read_dir(data.join("backups")).unwrap();
        files.map(|file| file.unwrap().path()).collect::<Vec<_>>()
    };
    assert_eq!(copies().len(), 1);
    assert_eq!(check(&copies()[0]).unwrap(), 1, "as it was before");
    let copy = Connection::open(&copies()[0]).unwrap();
    let count = "SELECT count(*) FROM accounts";
    let count: u32 = copy.query_row(count, [], |row| row.get(0)).unwrap();
    assert_eq!(count, 1);
    // the next start has nothing to upgrade
    drop(Sqlite::open(&database).unwrap());
    assert_eq!(copies().len(), 1);
}

#[test]
fn a_newer_database_is_not_even_written_to() {
    let data = folder("newer");
    let database = data.join(DATABASE);
    drop(Sqlite::open(&database).unwrap());
    let direct = Connection::open(&database).unwrap();
    direct
        .pragma_update(None, "journal_mode", "DELETE")
        .unwrap();
    direct.pragma_update(None, "user_version", 99).unwrap();
    drop(direct);
    let before = std::fs::read(&database).unwrap();
    assert!(Sqlite::open(&database).err().unwrap().contains("newer"));
    assert!(std::fs::read(&database).unwrap() == before);
    assert!(!data.join("backups").exists());
}
