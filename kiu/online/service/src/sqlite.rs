//! The store in one SQLite file.

use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSqlOutput, ValueRef};
use rusqlite::{params, Connection, OptionalExtension, Params, Row, ToSql, TransactionBehavior};
use serde::de::DeserializeOwned;
use serde::Serialize;
use uprising_contract::{Compatibility, ProviderName};

use crate::service::Fail;
use crate::store::{Flow, Identity, Invite, Kept, Proved, Room, Rows, Seat, Session, Store};

/// In order. One that has been released is never edited, a change is a new file.
const MIGRATIONS: &[&str] = &[include_str!("../migrations/0001_first.sql")];

pub struct Sqlite(Mutex<Connection>);

impl From<rusqlite::Error> for Fail {
    fn from(error: rusqlite::Error) -> Fail {
        Fail::broken("the database", error)
    }
}

impl Sqlite {
    pub fn open(path: &Path) -> Result<Sqlite, String> {
        Connection::open(path)
            .map_err(|error| error.to_string())
            .and_then(Sqlite::prepare)
    }

    /// One that is gone when dropped.
    pub fn in_memory() -> Result<Sqlite, String> {
        Connection::open_in_memory()
            .map_err(|error| error.to_string())
            .and_then(Sqlite::prepare)
    }

    fn prepare(mut connection: Connection) -> Result<Sqlite, String> {
        let migrate = |connection: &mut Connection| -> rusqlite::Result<usize> {
            connection.busy_timeout(Duration::from_secs(5))?;
            connection.pragma_update(None, "journal_mode", "WAL")?;
            connection.pragma_update(None, "foreign_keys", true)?;
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let done: usize = transaction.pragma_query_value(None, "user_version", |row| {
                row.get::<_, u32>(0).map(|version| version as usize)
            })?;
            for migration in MIGRATIONS.iter().skip(done) {
                transaction.execute_batch(migration)?;
            }
            transaction.pragma_update(None, "user_version", done.max(MIGRATIONS.len()) as u32)?;
            transaction.commit()?;
            Ok(done)
        };
        let done = migrate(&mut connection).map_err(|error| error.to_string())?;
        if done > MIGRATIONS.len() {
            return Err("the database is from a newer version of the service".into());
        }
        Ok(Sqlite(Mutex::new(connection)))
    }
}

impl Store for Sqlite {
    fn transact<T>(&self, work: impl Fn(&dyn Rows) -> Result<T, Fail>) -> Result<T, Fail> {
        let mut connection = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let done = work(&Open(&transaction))?;
        transaction.commit()?;
        Ok(done)
    }
}

/// The names the contract gives enums, as text.
struct Text<T>(T);

impl<T: Serialize> ToSql for Text<T> {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        match serde_json::to_value(&self.0) {
            Ok(serde_json::Value::String(text)) => Ok(text.into()),
            _ => Err(rusqlite::Error::ToSqlConversionFailure("no text".into())),
        }
    }
}

impl<T: DeserializeOwned> FromSql for Text<T> {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        serde_json::from_value(value.as_str()?.into())
            .map(Text)
            .map_err(FromSqlError::other)
    }
}

struct Open<'a>(&'a Connection);

impl Open<'_> {
    fn run(&self, sql: &str, values: impl Params) -> Kept<usize> {
        Ok(self.0.prepare_cached(sql)?.execute(values)?)
    }

    fn one<T>(
        &self,
        sql: &str,
        values: impl Params,
        read: fn(&Row) -> rusqlite::Result<T>,
    ) -> Kept<Option<T>> {
        let mut statement = self.0.prepare_cached(sql)?;
        Ok(statement.query_row(values, read).optional()?)
    }

    fn all<T>(
        &self,
        sql: &str,
        values: impl Params,
        read: fn(&Row) -> rusqlite::Result<T>,
    ) -> Kept<Vec<T>> {
        let mut statement = self.0.prepare_cached(sql)?;
        let rows = statement.query_map(values, read)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

fn identity(row: &Row) -> rusqlite::Result<Identity> {
    Ok(Identity {
        provider: row.get::<_, Text<_>>("provider")?.0,
        subject: row.get("subject")?,
        account_id: row.get("account_id")?,
        display_name: row.get("display_name")?,
        avatar_url: row.get("avatar_url")?,
        linked_at: row.get("linked_at")?,
    })
}

fn session(row: &Row) -> rusqlite::Result<Session> {
    Ok(Session {
        token_hash: row.get("token_hash")?,
        account_id: row.get("account_id")?,
        signed_in_at: row.get("signed_in_at")?,
        expires_at: row.get("expires_at")?,
    })
}

fn flow(row: &Row) -> rusqlite::Result<Flow> {
    let proved = match (row.get("code_hash")?, row.get("subject")?) {
        (Some(code_hash), Some(subject)) => Some(Proved {
            code_hash,
            subject,
            display_name: row.get("display_name")?,
            avatar_url: row.get("avatar_url")?,
        }),
        _ => None,
    };
    Ok(Flow {
        secret_hash: row.get("secret_hash")?,
        state_hash: row.get("state_hash")?,
        provider: row.get::<_, Text<_>>("provider")?.0,
        link_account_id: row.get("link_account_id")?,
        verifier: row.get("verifier")?,
        return_port: row.get("return_port")?,
        expires_at: row.get("expires_at")?,
        called_back: row.get("called_back")?,
        proved,
    })
}

fn room(row: &Row) -> rusqlite::Result<Room> {
    Ok(Room {
        id: row.get("id")?,
        name: row.get("name")?,
        visibility: row.get::<_, Text<_>>("visibility")?.0,
        mode: row.get::<_, Text<_>>("mode")?.0,
        region: row.get("region")?,
        compatibility: Compatibility {
            protocol: row.get("protocol")?,
            profile: row.get("profile")?,
        },
        capacity: row.get("capacity")?,
        host_id: row.get("host_id")?,
        host_epoch: row.get("host_epoch")?,
        revision: row.get("revision")?,
        empty_since: row.get("empty_since")?,
        created_at: row.get("created_at")?,
    })
}

fn invite(row: &Row) -> rusqlite::Result<Invite> {
    Ok(Invite {
        id: row.get("id")?,
        room_id: row.get("room_id")?,
        code_hash: row.get("code_hash")?,
        most_uses: row.get("most_uses")?,
        uses: row.get("uses")?,
        expires_at: row.get("expires_at")?,
        revoked: row.get("revoked")?,
    })
}

fn seat(row: &Row) -> rusqlite::Result<Seat> {
    Ok(Seat {
        player_id: row.get("player_id")?,
        room_id: row.get("room_id")?,
        place: row.get("place")?,
        token_hash: row.get("token_hash")?,
        request_hash: row.get("request_hash")?,
        account_id: row.get("account_id")?,
        invite_id: row.get("invite_id")?,
        nickname: row.get("nickname")?,
        nickname_key: row.get("nickname_key")?,
        reserved_at: row.get("reserved_at")?,
        hold_until: row.get("hold_until")?,
        connection: row.get("connection")?,
        connected_at: row.get("connected_at")?,
        away_since: row.get("away_since")?,
        was_connected: row.get("was_connected")?,
        turn: row.get("turn")?,
        grant_hash: row.get("grant_hash")?,
        grant_expires_at: row.get("grant_expires_at")?,
    })
}

impl Rows for Open<'_> {
    fn put_account(&self, id: &str, now: i64) -> Kept<()> {
        self.run("INSERT INTO accounts VALUES (?, ?)", params![id, now])?;
        Ok(())
    }

    fn identity(&self, provider: ProviderName, subject: &str) -> Kept<Option<Identity>> {
        self.one(
            "SELECT * FROM identities WHERE provider = ? AND subject = ?",
            params![Text(provider), subject],
            identity,
        )
    }

    fn identities(&self, account_id: &str) -> Kept<Vec<Identity>> {
        self.all(
            "SELECT * FROM identities WHERE account_id = ? ORDER BY linked_at, provider",
            [account_id],
            identity,
        )
    }

    fn put_identity(&self, identity: &Identity) -> Kept<()> {
        self.run(
            "INSERT INTO identities
                 (provider, subject, account_id, display_name, avatar_url, linked_at)
             VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (provider, subject) DO UPDATE SET
                 display_name = excluded.display_name, avatar_url = excluded.avatar_url",
            params![
                Text(identity.provider),
                identity.subject,
                identity.account_id,
                identity.display_name,
                identity.avatar_url,
                identity.linked_at
            ],
        )?;
        Ok(())
    }

    fn drop_identity(&self, provider: ProviderName, subject: &str) -> Kept<()> {
        self.run(
            "DELETE FROM identities WHERE provider = ? AND subject = ?",
            params![Text(provider), subject],
        )?;
        Ok(())
    }

    fn session(&self, token_hash: &str) -> Kept<Option<Session>> {
        self.one(
            "SELECT * FROM sessions WHERE token_hash = ?",
            [token_hash],
            session,
        )
    }

    fn put_session(&self, session: &Session) -> Kept<()> {
        self.run(
            "INSERT INTO sessions (token_hash, account_id, signed_in_at, expires_at)
             VALUES (?, ?, ?, ?)",
            params![
                session.token_hash,
                session.account_id,
                session.signed_in_at,
                session.expires_at
            ],
        )?;
        Ok(())
    }

    fn drop_session(&self, token_hash: &str) -> Kept<()> {
        self.run("DELETE FROM sessions WHERE token_hash = ?", [token_hash])?;
        Ok(())
    }

    fn drop_other_sessions(&self, account_id: &str, token_hash: &str) -> Kept<()> {
        self.run(
            "DELETE FROM sessions WHERE account_id = ? AND token_hash <> ?",
            [account_id, token_hash],
        )?;
        Ok(())
    }

    fn flow_by_state(&self, state_hash: &str) -> Kept<Option<Flow>> {
        self.one(
            "SELECT * FROM flows WHERE state_hash = ?",
            [state_hash],
            flow,
        )
    }

    fn flow_by_secret(&self, secret_hash: &str) -> Kept<Option<Flow>> {
        self.one(
            "SELECT * FROM flows WHERE secret_hash = ?",
            [secret_hash],
            flow,
        )
    }

    fn put_flow(&self, flow: &Flow) -> Kept<()> {
        let proved = flow.proved.as_ref();
        self.run(
            "INSERT OR REPLACE INTO flows
                 (secret_hash, state_hash, provider, link_account_id, verifier, return_port,
                  expires_at, called_back, code_hash, subject, display_name, avatar_url)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                flow.secret_hash,
                flow.state_hash,
                Text(flow.provider),
                flow.link_account_id,
                flow.verifier,
                flow.return_port,
                flow.expires_at,
                flow.called_back,
                proved.map(|proved| &proved.code_hash),
                proved.map(|proved| &proved.subject),
                proved.and_then(|proved| proved.display_name.as_ref()),
                proved.and_then(|proved| proved.avatar_url.as_ref()),
            ],
        )?;
        Ok(())
    }

    fn drop_flow(&self, secret_hash: &str) -> Kept<()> {
        self.run("DELETE FROM flows WHERE secret_hash = ?", [secret_hash])?;
        Ok(())
    }

    fn use_nonce(&self, provider: ProviderName, nonce: &str, expires_at: i64) -> Kept<bool> {
        let added = self.run(
            "INSERT OR IGNORE INTO provider_nonces VALUES (?, ?, ?)",
            params![Text(provider), nonce, expires_at],
        )?;
        Ok(added == 1)
    }

    fn room(&self, id: &str) -> Kept<Option<Room>> {
        self.one("SELECT * FROM rooms WHERE id = ?", [id], room)
    }

    fn room_ids(&self) -> Kept<Vec<String>> {
        self.all("SELECT id FROM rooms ORDER BY created_at, id", [], |row| {
            row.get(0)
        })
    }

    fn put_room(&self, room: &Room) -> Kept<()> {
        self.run(
            "INSERT INTO rooms (id, name, visibility, mode, region, protocol, profile, capacity,
                                host_id, host_epoch, revision, empty_since, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET
                 host_id = excluded.host_id, host_epoch = excluded.host_epoch,
                 revision = excluded.revision, empty_since = excluded.empty_since",
            params![
                room.id,
                room.name,
                Text(room.visibility),
                Text(room.mode),
                room.region,
                room.compatibility.protocol,
                room.compatibility.profile,
                room.capacity,
                room.host_id,
                room.host_epoch,
                room.revision,
                room.empty_since,
                room.created_at
            ],
        )?;
        Ok(())
    }

    fn drop_room(&self, id: &str) -> Kept<()> {
        self.run("DELETE FROM rooms WHERE id = ?", [id])?;
        Ok(())
    }

    fn invite(&self, id: &str) -> Kept<Option<Invite>> {
        self.one("SELECT * FROM invites WHERE id = ?", [id], invite)
    }

    fn invite_by_code(&self, code_hash: &str) -> Kept<Option<Invite>> {
        self.one(
            "SELECT * FROM invites WHERE code_hash = ?",
            [code_hash],
            invite,
        )
    }

    fn put_invite(&self, invite: &Invite) -> Kept<()> {
        self.run(
            "INSERT INTO invites (id, room_id, code_hash, most_uses, uses, expires_at, revoked)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET uses = excluded.uses, revoked = excluded.revoked",
            params![
                invite.id,
                invite.room_id,
                invite.code_hash,
                invite.most_uses,
                invite.uses,
                invite.expires_at,
                invite.revoked
            ],
        )?;
        Ok(())
    }

    fn seats(&self, room_id: &str) -> Kept<Vec<Seat>> {
        self.all(
            "SELECT * FROM seats WHERE room_id = ? ORDER BY place",
            [room_id],
            seat,
        )
    }

    fn connected_seats(&self) -> Kept<Vec<Seat>> {
        self.all("SELECT * FROM seats WHERE connection IS NOT NULL", [], seat)
    }

    fn seat_by_token(&self, token_hash: &str) -> Kept<Option<Seat>> {
        self.one(
            "SELECT * FROM seats WHERE token_hash = ?",
            [token_hash],
            seat,
        )
    }

    fn seat_by_grant(&self, grant_hash: &str) -> Kept<Option<Seat>> {
        self.one(
            "SELECT * FROM seats WHERE grant_hash = ?",
            [grant_hash],
            seat,
        )
    }

    fn seat_by_connection(&self, connection: &str) -> Kept<Option<Seat>> {
        self.one(
            "SELECT * FROM seats WHERE connection = ?",
            [connection],
            seat,
        )
    }

    fn put_seat(&self, seat: &Seat) -> Kept<()> {
        self.run(
            "INSERT INTO seats (player_id, room_id, place, token_hash, request_hash, account_id,
                                invite_id, nickname, nickname_key, reserved_at, hold_until, connection,
                                connected_at, away_since, was_connected, turn, grant_hash,
                                grant_expires_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (player_id) DO UPDATE SET
                 token_hash = excluded.token_hash, request_hash = excluded.request_hash,
                 hold_until = excluded.hold_until, connection = excluded.connection,
                 connected_at = excluded.connected_at, away_since = excluded.away_since,
                 was_connected = excluded.was_connected, turn = excluded.turn,
                 grant_hash = excluded.grant_hash, grant_expires_at = excluded.grant_expires_at",
            params![
                seat.player_id,
                seat.room_id,
                seat.place,
                seat.token_hash,
                seat.request_hash,
                seat.account_id,
                seat.invite_id,
                seat.nickname,
                seat.nickname_key,
                seat.reserved_at,
                seat.hold_until,
                seat.connection,
                seat.connected_at,
                seat.away_since,
                seat.was_connected,
                seat.turn,
                seat.grant_hash,
                seat.grant_expires_at
            ],
        )?;
        Ok(())
    }

    fn drop_seat(&self, player_id: &str) -> Kept<()> {
        self.run("DELETE FROM seats WHERE player_id = ?", [player_id])?;
        Ok(())
    }

    fn ended_seat(&self, token_hash: &str) -> Kept<Option<String>> {
        self.one(
            "SELECT reason FROM ended_seats WHERE token_hash = ?",
            [token_hash],
            |row| row.get(0),
        )
    }

    fn put_ended_seat(&self, token_hash: &str, reason: &str, forget_at: i64) -> Kept<()> {
        self.run(
            "INSERT OR REPLACE INTO ended_seats VALUES (?, ?, ?)",
            params![token_hash, reason, forget_at],
        )?;
        Ok(())
    }

    fn purge(&self, now: i64) -> Kept<()> {
        self.run("DELETE FROM sessions WHERE expires_at <= ?", [now])?;
        // later than it ends, so a late one hears that it was late
        let ended = now - 10 * 60 * 1000;
        self.run("DELETE FROM flows WHERE expires_at <= ?", [ended])?;
        self.run("DELETE FROM provider_nonces WHERE expires_at <= ?", [now])?;
        self.run("DELETE FROM ended_seats WHERE forget_at <= ?", [now])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_once_and_refuses_a_newer_file() {
        let path = std::env::temp_dir().join(format!("uprising-{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let store = Sqlite::open(&path).unwrap();
        store
            .transact(|rows| rows.put_account("a_kept", 1))
            .unwrap();
        drop(store);
        let store = Sqlite::open(&path).unwrap();
        // the account is still there, so it can't be added again
        assert!(store
            .transact(|rows| rows.put_account("a_kept", 1))
            .is_err());
        drop(store);
        let connection = Connection::open(&path).unwrap();
        connection
            .pragma_update(None, "user_version", 1000)
            .unwrap();
        drop(connection);
        let refused = Sqlite::open(&path).err().unwrap();
        assert!(refused.contains("newer version"), "{refused}");
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn an_error_undoes_the_transaction() {
        let store = Sqlite::in_memory().unwrap();
        let failed: Result<(), Fail> = store.transact(|rows| {
            rows.put_account("a_one", 1)?;
            Err(Fail::broken("on purpose", "test"))
        });
        assert!(failed.is_err());
        store.transact(|rows| rows.put_account("a_one", 1)).unwrap();
    }
}
