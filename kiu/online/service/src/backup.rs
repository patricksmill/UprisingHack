//! Copies of the database: made while the service runs, checked, and put back
//! while it doesn't.

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};

use crate::sqlite::{version, NEWEST};

pub const DATABASE: &str = "service.sqlite";
const LOCK: &str = "service.lock";
/// in the data folder, for the copies the service makes itself
const FOLDER: &str = "backups";

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Held while a service uses the data folder, so that there is only one and
/// nothing is restored under it.
pub struct InUse(#[allow(dead_code)] File);

impl InUse {
    pub fn take(data: &Path) -> Result<InUse, String> {
        let path = data.join(LOCK);
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(|error| format!("could not open {}, {error}", path.display()))?;
        file.try_lock()
            .map_err(|_| format!("a service is running with {}", data.display()))?;
        Ok(InUse(file))
    }
}

/// Whether a file is a whole database of this service, and its version.
pub fn check(path: &Path) -> Result<usize, String> {
    let wrong = |why: String| format!("{} is no good backup: {why}", path.display());
    let read = || -> rusqlite::Result<(String, usize, usize)> {
        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let whole = connection.query_row("PRAGMA integrity_check(1)", [], |row| row.get(0))?;
        let ours = "SELECT count(*) FROM sqlite_schema WHERE name IN ('accounts', 'seats')";
        let ours = connection.query_row(ours, [], |row| row.get(0))?;
        Ok((whole, ours, version(&connection)?))
    };
    let (whole, ours, version) = read().map_err(|error| wrong(text(error)))?;
    if whole != "ok" {
        return Err(wrong(whole));
    }
    if ours != 2 || version == 0 {
        return Err(wrong("it belongs to something else".into()));
    }
    if version > NEWEST {
        return Err(wrong("it is from a newer version of the service".into()));
    }
    Ok(version)
}

/// Writes a consistent copy of `database` to a new file. Others can go on using it.
pub fn backup(database: &Path, to: &Path) -> Result<(), String> {
    if to.exists() {
        return Err(format!("{} is there already", to.display()));
    }
    if !database.exists() {
        return Err(format!("there is no {}", database.display()));
    }
    // Only our own folder is made. A missing one elsewhere may be a disk that isn't mounted.
    let folder = database.with_file_name(FOLDER);
    if to.parent() == Some(folder.as_path()) {
        std::fs::create_dir_all(&folder)
            .map_err(|error| format!("could not make {}, {error}", folder.display()))?;
    }
    let partial = to.with_extension("partial");
    let could_not = |error| format!("could not write {}, {error}", partial.display());
    // there first and empty, so nobody else can read it at any time
    if partial.exists() {
        std::fs::remove_file(&partial).map_err(could_not)?;
    }
    crate::relay_key::write_new(&partial, "").map_err(could_not)?;
    let copied = Connection::open(database).and_then(|connection| {
        connection.busy_timeout(Duration::from_secs(10))?;
        connection.execute("VACUUM INTO ?", [partial.to_string_lossy()])
    });
    copied.map_err(|error| format!("could not copy the database, {error}"))?;
    check(&partial)?;
    let written = OpenOptions::new().write(true).open(&partial);
    written
        .and_then(|file| file.sync_all())
        .map_err(could_not)?;
    std::fs::rename(&partial, to).map_err(could_not)
}

/// A new name in the folder for the service's own copies.
fn own(data: &Path, what: &str) -> Result<PathBuf, String> {
    let folder = data.join(FOLDER);
    std::fs::create_dir_all(&folder)
        .map_err(|error| format!("could not make {}, {error}", folder.display()))?;
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_secs());
    let names = (0..).map(|again| match again {
        0 => folder.join(format!("{what}-{time}.sqlite")),
        _ => folder.join(format!("{what}-{time}-{again}.sqlite")),
    });
    let mut free = names.filter(|path| !path.exists());
    free.next().ok_or_else(|| "no name left".into())
}

/// Copies a database that is about to be upgraded.
pub(crate) fn before_upgrade(database: &Path, from: usize) -> Result<PathBuf, String> {
    let data = database.with_file_name("");
    let to = own(&data, &format!("before-upgrade-from-{from}"))?;
    backup(database, &to)?;
    Ok(to)
}

/// Puts a backup in the place of the database, with no service running. Whoever was
/// signed in or in a room then isn't any more: the backup can't know what ended
/// since. Says where the replaced database went, if there was one.
pub fn restore(data: &Path, from: &Path) -> Result<Option<PathBuf>, String> {
    let _alone = InUse::take(data)?;
    check(from)?;
    let (database, partial) = (data.join(DATABASE), data.join("restoring.sqlite"));
    let could_not = |error| format!("could not write {}, {error}", partial.display());
    if partial.exists() {
        std::fs::remove_file(&partial).map_err(could_not)?;
    }
    crate::relay_key::write_new(&partial, "").map_err(could_not)?;
    std::fs::copy(from, &partial).map_err(could_not)?;
    let forget = || -> rusqlite::Result<()> {
        let connection = Connection::open(&partial)?;
        connection.execute_batch(
            "PRAGMA foreign_keys = ON;
             BEGIN IMMEDIATE;
             DELETE FROM rooms;
             DELETE FROM sessions;
             DELETE FROM flows;
             COMMIT;",
        )
    };
    forget().map_err(|error| format!("could not prepare the backup, {error}"))?;
    let replaced = if database.exists() {
        // what is still in its log goes into the file, if that can be read at all
        let settled = Connection::open(&database).and_then(|connection| {
            connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
        });
        if let Err(error) = settled {
            log::warn!("the replaced database is damaged, {error}");
        }
        let to = own(data, "replaced")?;
        let set_aside = |from: &Path, to: &Path| {
            std::fs::rename(from, to)
                .map_err(|error| format!("could not set {} aside, {error}", from.display()))
        };
        set_aside(&database, &to)?;
        for end in ["-wal", "-shm"] {
            let beside = |path: &Path| PathBuf::from(format!("{}{end}", path.display()));
            if beside(&database).exists() {
                set_aside(&beside(&database), &beside(&to))?;
            }
        }
        Some(to)
    } else {
        None
    };
    std::fs::rename(&partial, &database).map_err(could_not)?;
    Ok(replaced)
}
