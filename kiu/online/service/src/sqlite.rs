//! The store in one SQLite file.

use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSqlOutput, ValueRef};
use rusqlite::{params, Connection, OptionalExtension, Params, Row, ToSql, TransactionBehavior};
use serde::de::DeserializeOwned;
use serde::Serialize;
use uprising_contract::{Compatibility, Figure, ModeStatistics, ProviderName, WeaponStatistics};

use crate::service::{Fail, Retention};
use crate::store::*;

/// In order. One that has been released is never edited, a change is a new file.
const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_first.sql"),
    include_str!("../migrations/0002_public.sql"),
    include_str!("../migrations/0003_party.sql"),
];

/// the version this program writes
pub(crate) const NEWEST: usize = MIGRATIONS.len();

pub(crate) fn version(connection: &Connection) -> rusqlite::Result<usize> {
    connection.pragma_query_value(None, "user_version", |row| {
        row.get::<_, u32>(0).map(|version| version as usize)
    })
}

pub struct Sqlite(Mutex<Connection>);

impl From<rusqlite::Error> for Fail {
    fn from(error: rusqlite::Error) -> Fail {
        Fail::broken("the database", error)
    }
}

impl Sqlite {
    /// Upgrades one of an older version, after making a copy of it. One of a newer
    /// version is left alone.
    pub fn open(path: &Path) -> Result<Sqlite, String> {
        if path.exists() {
            let there = Connection::open(path)
                .and_then(|connection| {
                    connection.busy_timeout(Duration::from_secs(5))?;
                    version(&connection)
                })
                .map_err(|error| error.to_string())?;
            if there > NEWEST {
                return Err("the database is from a newer version of the service".into());
            }
            if (1..NEWEST).contains(&there) {
                let copy = crate::backup::before_upgrade(path, there)?;
                log::info!(
                    "upgrading the database from version {there} to {NEWEST}, a copy is in {}",
                    copy.display()
                );
            }
        }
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
            let done = version(&transaction)?;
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
        locked: row.get("locked")?,
        password_hash: row.get("password_hash")?,
        party_id: row.get("party_id")?,
        members_invite: row.get("members_invite")?,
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
        party_hash: row.get("party_hash")?,
        party_over: row.get("party_over")?,
        party_from: row.get("party_from")?,
    })
}

fn account(row: &Row) -> rusqlite::Result<Account> {
    Ok(Account {
        id: row.get("id")?,
        friend_code: row.get("friend_code")?,
        name: row.get("name")?,
        seen_at: row.get("seen_at")?,
        appear_offline: row.get("appear_offline")?,
        discoverable: row.get("discoverable")?,
        role: row.get::<_, Text<_>>("role")?.0,
        statistics: row.get("statistics")?,
    })
}

fn past_player(row: &Row) -> rusqlite::Result<PastPlayer> {
    Ok(PastPlayer {
        player_id: row.get("player_id")?,
        room_id: row.get("room_id")?,
        account_id: row.get("account_id")?,
        nickname: row.get("nickname")?,
        from_at: row.get("from_at")?,
        until_at: row.get("until_at")?,
    })
}

fn friend_request(row: &Row) -> rusqlite::Result<FriendRequest> {
    Ok(FriendRequest {
        id: row.get("id")?,
        from_id: row.get("from_id")?,
        to_id: row.get("to_id")?,
        created_at: row.get("created_at")?,
    })
}

fn block(row: &Row) -> rusqlite::Result<Block> {
    Ok(Block {
        id: row.get("id")?,
        by_id: row.get("by_id")?,
        who_id: row.get("who_id")?,
        name: row.get("name")?,
        created_at: row.get("created_at")?,
    })
}

fn invitation(row: &Row) -> rusqlite::Result<Invitation> {
    Ok(Invitation {
        id: row.get("id")?,
        room_id: row.get("room_id")?,
        from_id: row.get("from_id")?,
        to_id: row.get("to_id")?,
        vouched: row.get("vouched")?,
        expires_at: row.get("expires_at")?,
        seat_until: row.get("seat_until")?,
    })
}

fn report(row: &Row) -> rusqlite::Result<Report> {
    Ok(Report {
        id: row.get("id")?,
        reporter_id: row.get("reporter_id")?,
        account_id: row.get("account_id")?,
        room_id: row.get("room_id")?,
        nickname: row.get("nickname")?,
        kind: row.get::<_, Text<_>>("kind")?.0,
        note: row.get("note")?,
        created_at: row.get("created_at")?,
        closed_at: row.get("closed_at")?,
    })
}

fn suspension(row: &Row) -> rusqlite::Result<Suspension> {
    Ok(Suspension {
        id: row.get("id")?,
        account_id: row.get("account_id")?,
        reason: row.get("reason")?,
        created_at: row.get("created_at")?,
        expires_at: row.get("expires_at")?,
        lifted: row.get("lifted")?,
        appeal: row.get("appeal")?,
        appeal_at: row.get("appeal_at")?,
        appeal_turned_down: row.get("appeal_turned_down")?,
    })
}

fn audit(row: &Row) -> rusqlite::Result<Audit> {
    Ok(Audit {
        at: row.get("at")?,
        actor: row.get("actor")?,
        action: row.get("action")?,
        target: row.get("target")?,
        note: row.get("note")?,
    })
}

fn round(row: &Row) -> rusqlite::Result<Round> {
    Ok(Round {
        id: row.get("id")?,
        room_id: row.get("room_id")?,
        number: row.get("number")?,
        started_at: row.get("started_at")?,
        results_until: row.get("results_until")?,
        counted: row.get("counted")?,
    })
}

fn round_player(row: &Row) -> rusqlite::Result<RoundPlayer> {
    Ok(RoundPlayer {
        round_id: row.get("round_id")?,
        player_id: row.get("player_id")?,
        account_id: row.get("account_id")?,
        result_hash: row.get("result_hash")?,
        result: row.get("result")?,
    })
}

fn round_flag(row: &Row) -> rusqlite::Result<RoundFlag> {
    Ok(RoundFlag {
        round_id: row.get("round_id")?,
        account_id: row.get("account_id")?,
        flag: row.get("flag")?,
        at: row.get("at")?,
    })
}

fn mode_statistics(row: &Row) -> rusqlite::Result<ModeStatistics> {
    let figure = |name: &str| -> rusqlite::Result<Figure> {
        Ok(Figure {
            total: row.get(name)?,
            rounds: row.get(format!("{name}_rounds").as_str())?,
        })
    };
    Ok(ModeStatistics {
        mode: row.get::<_, Text<_>>("mode")?.0,
        rounds: row.get("rounds")?,
        won: row.get("won")?,
        lost: row.get("lost")?,
        drew: row.get("drew")?,
        left: row.get("left")?,
        outcome_rounds: row.get("outcome_rounds")?,
        place: figure("place")?,
        kills: figure("kills")?,
        deaths: figure("deaths")?,
        playtime_ms: figure("playtime_ms")?,
    })
}

fn weapon_statistics(row: &Row) -> rusqlite::Result<WeaponStatistics> {
    Ok(WeaponStatistics {
        weapon: row.get("weapon")?,
        rounds: row.get("rounds")?,
    })
}

impl Rows for Open<'_> {
    fn put_account(&self, id: &str, now: i64) -> Kept<()> {
        self.run(
            "INSERT INTO accounts (id, created_at) VALUES (?, ?)",
            params![id, now],
        )?;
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
                                host_id, host_epoch, revision, empty_since, created_at, locked,
                                password_hash, party_id, members_invite)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET
                 host_id = excluded.host_id, host_epoch = excluded.host_epoch,
                 revision = excluded.revision, empty_since = excluded.empty_since,
                 locked = excluded.locked, password_hash = excluded.password_hash,
                 members_invite = excluded.members_invite",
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
                room.created_at,
                room.locked,
                room.password_hash,
                room.party_id,
                room.members_invite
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
             ON CONFLICT (id) DO UPDATE SET uses = excluded.uses,
                 revoked = excluded.revoked, code_hash = excluded.code_hash",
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

    fn seat_by_party(&self, party_hash: &str) -> Kept<Option<Seat>> {
        let sql = "SELECT * FROM seats WHERE party_hash = ?";
        self.one(sql, [party_hash], seat)
    }

    fn put_seat(&self, seat: &Seat) -> Kept<()> {
        self.run(
            "INSERT INTO seats (player_id, room_id, place, token_hash, request_hash, account_id,
                                invite_id, nickname, nickname_key, reserved_at, hold_until, connection,
                                connected_at, away_since, was_connected, turn, grant_hash,
                                grant_expires_at, party_hash, party_over, party_from)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (player_id) DO UPDATE SET
                 token_hash = excluded.token_hash, request_hash = excluded.request_hash,
                 hold_until = excluded.hold_until, connection = excluded.connection,
                 connected_at = excluded.connected_at, away_since = excluded.away_since,
                 was_connected = excluded.was_connected, turn = excluded.turn,
                 grant_hash = excluded.grant_hash, grant_expires_at = excluded.grant_expires_at,
                 party_hash = excluded.party_hash, party_over = excluded.party_over",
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
                seat.grant_expires_at,
                seat.party_hash,
                seat.party_over,
                seat.party_from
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

    fn account(&self, id: &str) -> Kept<Option<Account>> {
        self.one("SELECT * FROM accounts WHERE id = ?", [id], account)
    }

    fn account_by_code(&self, friend_code: &str) -> Kept<Option<Account>> {
        self.one(
            "SELECT * FROM accounts WHERE friend_code = ?",
            [friend_code],
            account,
        )
    }

    fn change_account(&self, account: &Account) -> Kept<()> {
        self.run(
            "UPDATE accounts SET friend_code = ?, name = ?, seen_at = ?, appear_offline = ?,
                 discoverable = ?, role = ?, statistics = ?
             WHERE id = ?",
            params![
                account.friend_code,
                account.name,
                account.seen_at,
                account.appear_offline,
                account.discoverable,
                Text(account.role),
                account.statistics,
                account.id
            ],
        )?;
        Ok(())
    }

    fn drop_account(&self, id: &str) -> Kept<()> {
        self.run("DELETE FROM accounts WHERE id = ?", [id])?;
        Ok(())
    }

    fn fact(&self, name: &str, value: &str) -> Kept<String> {
        self.run("INSERT OR IGNORE INTO facts VALUES (?, ?)", [name, value])?;
        let there = self.one("SELECT value FROM facts WHERE name = ?", [name], |row| {
            row.get(0)
        })?;
        Ok(there.unwrap_or_default())
    }

    fn seat(&self, player_id: &str) -> Kept<Option<Seat>> {
        self.one("SELECT * FROM seats WHERE player_id = ?", [player_id], seat)
    }

    fn seats_of(&self, account_id: &str) -> Kept<Vec<Seat>> {
        self.all(
            "SELECT * FROM seats WHERE account_id = ? ORDER BY reserved_at",
            [account_id],
            seat,
        )
    }

    fn invites(&self, room_id: &str) -> Kept<Vec<Invite>> {
        self.all(
            "SELECT * FROM invites WHERE room_id = ? ORDER BY expires_at, id",
            [room_id],
            invite,
        )
    }

    fn bar(&self, room_id: &str, account_id: &str) -> Kept<()> {
        self.run(
            "INSERT OR IGNORE INTO room_bars VALUES (?, ?)",
            [room_id, account_id],
        )?;
        Ok(())
    }

    fn unbar(&self, room_id: &str, account_id: &str) -> Kept<()> {
        self.run(
            "DELETE FROM room_bars WHERE room_id = ? AND account_id = ?",
            [room_id, account_id],
        )?;
        Ok(())
    }

    fn is_barred(&self, room_id: &str, account_id: &str) -> Kept<bool> {
        let found = self.one(
            "SELECT 1 FROM room_bars WHERE room_id = ? AND account_id = ?",
            [room_id, account_id],
            |_| Ok(()),
        )?;
        Ok(found.is_some())
    }

    fn put_past_player(&self, it: &PastPlayer) -> Kept<()> {
        self.run(
            "INSERT INTO past_players (player_id, room_id, account_id, nickname, from_at, until_at) VALUES (?, ?, ?, ?, ?, ?)",
            params![it.player_id, it.room_id, it.account_id, it.nickname, it.from_at, it.until_at],
        )?;
        Ok(())
    }

    fn past_player(&self, player_id: &str) -> Kept<Option<PastPlayer>> {
        self.one(
            "SELECT * FROM past_players WHERE player_id = ?",
            [player_id],
            past_player,
        )
    }

    fn past_players(&self, room_id: &str, account_id: &str) -> Kept<Vec<PastPlayer>> {
        self.all(
            "SELECT * FROM past_players WHERE room_id = ? AND account_id = ?",
            [room_id, account_id],
            past_player,
        )
    }

    fn friends(&self, account_id: &str) -> Kept<Vec<String>> {
        self.all(
            "SELECT friend_id FROM friendships WHERE account_id = ? ORDER BY friend_id",
            [account_id],
            |row| row.get(0),
        )
    }

    fn are_friends(&self, one: &str, other: &str) -> Kept<bool> {
        let found = self.one(
            "SELECT 1 FROM friendships WHERE account_id = ? AND friend_id = ?",
            [one, other],
            |_| Ok(()),
        )?;
        Ok(found.is_some())
    }

    fn put_friends(&self, one: &str, other: &str) -> Kept<()> {
        self.run(
            "INSERT OR IGNORE INTO friendships VALUES (?, ?), (?, ?)",
            [one, other, other, one],
        )?;
        Ok(())
    }

    fn drop_friends(&self, one: &str, other: &str) -> Kept<()> {
        self.run(
            "DELETE FROM friendships WHERE (account_id, friend_id) IN (VALUES (?, ?), (?, ?))",
            [one, other, other, one],
        )?;
        Ok(())
    }

    fn friend_requests(&self, account_id: &str) -> Kept<Vec<FriendRequest>> {
        self.all(
            "SELECT * FROM friend_requests WHERE ? IN (from_id, to_id) ORDER BY created_at, id",
            [account_id],
            friend_request,
        )
    }

    fn put_friend_request(&self, it: &FriendRequest) -> Kept<()> {
        self.run(
            "INSERT INTO friend_requests (id, from_id, to_id, created_at) VALUES (?, ?, ?, ?)",
            params![it.id, it.from_id, it.to_id, it.created_at],
        )?;
        Ok(())
    }

    fn drop_friend_requests(&self, one: &str, other: &str) -> Kept<()> {
        self.run(
            "DELETE FROM friend_requests WHERE (from_id, to_id) IN (VALUES (?, ?), (?, ?))",
            [one, other, other, one],
        )?;
        Ok(())
    }

    fn blocks(&self, by_id: &str) -> Kept<Vec<Block>> {
        self.all(
            "SELECT * FROM blocks WHERE by_id = ? ORDER BY created_at, id",
            [by_id],
            block,
        )
    }

    fn is_blocked(&self, one: &str, other: &str) -> Kept<bool> {
        let found = self.one(
            "SELECT 1 FROM blocks WHERE (by_id, who_id) IN (VALUES (?, ?), (?, ?))",
            [one, other, other, one],
            |_| Ok(()),
        )?;
        Ok(found.is_some())
    }

    fn put_block(&self, it: &Block) -> Kept<()> {
        self.run(
            "INSERT INTO blocks (id, by_id, who_id, name, created_at) VALUES (?, ?, ?, ?, ?)",
            params![it.id, it.by_id, it.who_id, it.name, it.created_at],
        )?;
        Ok(())
    }

    fn drop_block(&self, id: &str) -> Kept<()> {
        self.run("DELETE FROM blocks WHERE id = ?", [id])?;
        Ok(())
    }

    fn invitation(&self, id: &str) -> Kept<Option<Invitation>> {
        self.one("SELECT * FROM invitations WHERE id = ?", [id], invitation)
    }

    fn invitations_to(&self, account_id: &str) -> Kept<Vec<Invitation>> {
        self.all(
            "SELECT * FROM invitations WHERE to_id = ? ORDER BY expires_at, id",
            [account_id],
            invitation,
        )
    }

    fn invitations_into(&self, room_id: &str) -> Kept<Vec<Invitation>> {
        self.all(
            "SELECT * FROM invitations WHERE room_id = ?",
            [room_id],
            invitation,
        )
    }

    fn put_invitation(&self, it: &Invitation) -> Kept<()> {
        self.run(
            "INSERT INTO invitations (id, room_id, from_id, to_id, vouched, expires_at, seat_until) VALUES (?, ?, ?, ?, ?, ?, ?) ON CONFLICT (room_id, to_id) DO UPDATE SET id = excluded.id, from_id = excluded.from_id, vouched = excluded.vouched, expires_at = excluded.expires_at, seat_until = excluded.seat_until",
            params![it.id, it.room_id, it.from_id, it.to_id, it.vouched, it.expires_at, it.seat_until],
        )?;
        Ok(())
    }

    fn drop_invitation(&self, id: &str) -> Kept<()> {
        self.run("DELETE FROM invitations WHERE id = ?", [id])?;
        Ok(())
    }

    fn drop_invitations_between(&self, one: &str, other: &str) -> Kept<()> {
        self.run(
            "DELETE FROM invitations WHERE (from_id, to_id) IN (VALUES (?, ?), (?, ?))",
            [one, other, other, one],
        )?;
        Ok(())
    }

    fn report(&self, id: &str) -> Kept<Option<Report>> {
        self.one("SELECT * FROM reports WHERE id = ?", [id], report)
    }

    fn open_reports(&self) -> Kept<Vec<Report>> {
        self.all(
            "SELECT * FROM reports WHERE closed_at IS NULL ORDER BY created_at, id",
            [],
            report,
        )
    }

    fn put_report(&self, it: &Report) -> Kept<()> {
        self.run(
            "INSERT INTO reports (id, reporter_id, account_id, room_id, nickname, kind, note, created_at, closed_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT (id) DO UPDATE SET closed_at = excluded.closed_at",
            params![it.id, it.reporter_id, it.account_id, it.room_id, it.nickname, Text(it.kind), it.note, it.created_at, it.closed_at],
        )?;
        Ok(())
    }

    fn suspension(&self, id: &str) -> Kept<Option<Suspension>> {
        self.one("SELECT * FROM suspensions WHERE id = ?", [id], suspension)
    }

    fn suspensions_of(&self, account_id: &str) -> Kept<Vec<Suspension>> {
        self.all(
            "SELECT * FROM suspensions WHERE account_id = ? ORDER BY created_at, id",
            [account_id],
            suspension,
        )
    }

    fn appealed(&self) -> Kept<Vec<Suspension>> {
        self.all("SELECT * FROM suspensions WHERE appeal IS NOT NULL AND NOT appeal_turned_down AND NOT lifted ORDER BY appeal_at, id", [], suspension)
    }

    fn put_suspension(&self, it: &Suspension) -> Kept<()> {
        self.run(
            "INSERT INTO suspensions (id, account_id, reason, created_at, expires_at, lifted, appeal, appeal_at, appeal_turned_down) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT (id) DO UPDATE SET lifted = excluded.lifted, appeal = excluded.appeal, appeal_at = excluded.appeal_at, appeal_turned_down = excluded.appeal_turned_down",
            params![it.id, it.account_id, it.reason, it.created_at, it.expires_at, it.lifted, it.appeal, it.appeal_at, it.appeal_turned_down],
        )?;
        Ok(())
    }

    fn suspended_identity(&self, hash: &str) -> Kept<Option<(String, Option<i64>)>> {
        self.one(
            "SELECT reason, expires_at FROM suspended_identities WHERE identity_hash = ?",
            [hash],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
    }

    fn put_suspended_identity(
        &self,
        hash: &str,
        reason: &str,
        expires_at: Option<i64>,
    ) -> Kept<()> {
        self.run(
            "INSERT OR REPLACE INTO suspended_identities VALUES (?, ?, ?)",
            params![hash, reason, expires_at],
        )?;
        Ok(())
    }

    fn drop_suspended_identity(&self, hash: &str) -> Kept<()> {
        self.run(
            "DELETE FROM suspended_identities WHERE identity_hash = ?",
            [hash],
        )?;
        Ok(())
    }

    fn audit(&self) -> Kept<Vec<Audit>> {
        self.all(
            "SELECT * FROM audit ORDER BY number DESC LIMIT 200",
            [],
            audit,
        )
    }

    fn put_audit(&self, it: &Audit) -> Kept<()> {
        self.run(
            "INSERT INTO audit (at, actor, action, target, note) VALUES (?, ?, ?, ?, ?)",
            params![it.at, it.actor, it.action, it.target, it.note],
        )?;
        Ok(())
    }

    fn round(&self, room_id: &str) -> Kept<Option<Round>> {
        self.one(
            "SELECT * FROM rounds WHERE room_id = ? ORDER BY number DESC LIMIT 1",
            [room_id],
            round,
        )
    }

    fn open_rounds(&self, room_id: &str) -> Kept<Vec<Round>> {
        self.all(
            "SELECT * FROM rounds WHERE room_id = ? AND counted IS NULL ORDER BY number",
            [room_id],
            round,
        )
    }

    fn round_by_id(&self, id: &str) -> Kept<Option<Round>> {
        self.one("SELECT * FROM rounds WHERE id = ?", [id], round)
    }

    fn put_round(&self, it: &Round) -> Kept<()> {
        self.run(
            "INSERT INTO rounds (id, room_id, number, started_at, results_until, counted) VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT (id) DO UPDATE SET results_until = excluded.results_until, counted = excluded.counted",
            params![it.id, it.room_id, it.number, it.started_at, it.results_until, it.counted],
        )?;
        Ok(())
    }

    fn round_players(&self, round_id: &str) -> Kept<Vec<RoundPlayer>> {
        self.all(
            "SELECT * FROM round_players WHERE round_id = ? ORDER BY player_id",
            [round_id],
            round_player,
        )
    }

    fn put_round_player(&self, it: &RoundPlayer) -> Kept<()> {
        self.run(
            "INSERT INTO round_players (round_id, player_id, account_id, result_hash, result) VALUES (?, ?, ?, ?, ?) ON CONFLICT (round_id, player_id) DO UPDATE SET result_hash = excluded.result_hash, result = excluded.result",
            params![it.round_id, it.player_id, it.account_id, it.result_hash, it.result],
        )?;
        Ok(())
    }

    fn flags(&self) -> Kept<Vec<RoundFlag>> {
        self.all(
            "SELECT * FROM round_flags ORDER BY at DESC LIMIT 200",
            [],
            round_flag,
        )
    }

    fn put_flag(&self, it: &RoundFlag) -> Kept<()> {
        self.run(
            "INSERT INTO round_flags (round_id, account_id, flag, at) VALUES (?, ?, ?, ?)",
            params![it.round_id, it.account_id, it.flag, it.at],
        )?;
        Ok(())
    }

    fn add_statistics(&self, account_id: &str, more: &ModeStatistics, now: i64) -> Kept<()> {
        self.run(
            "INSERT INTO mode_statistics
                 (account_id, mode, rounds, won, lost, drew, \"left\", outcome_rounds,
                  place, place_rounds, kills, kills_rounds, deaths, deaths_rounds,
                  playtime_ms, playtime_ms_rounds, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (account_id, mode) DO UPDATE SET
                 rounds = rounds + excluded.rounds, won = won + excluded.won,
                 lost = lost + excluded.lost, drew = drew + excluded.drew,
                 \"left\" = \"left\" + excluded.\"left\",
                 outcome_rounds = outcome_rounds + excluded.outcome_rounds,
                 place = iif(excluded.place IS NULL, place, coalesce(place, 0) + excluded.place),
                 place_rounds = place_rounds + excluded.place_rounds,
                 kills = iif(excluded.kills IS NULL, kills, coalesce(kills, 0) + excluded.kills),
                 kills_rounds = kills_rounds + excluded.kills_rounds,
                 deaths = iif(excluded.deaths IS NULL, deaths, coalesce(deaths, 0) + excluded.deaths),
                 deaths_rounds = deaths_rounds + excluded.deaths_rounds,
                 playtime_ms = iif(excluded.playtime_ms IS NULL, playtime_ms, coalesce(playtime_ms, 0) + excluded.playtime_ms),
                 playtime_ms_rounds = playtime_ms_rounds + excluded.playtime_ms_rounds,
                 updated_at = excluded.updated_at",
            params![
                account_id, Text(more.mode), more.rounds, more.won, more.lost, more.drew, more.left, more.outcome_rounds,
                more.place.total, more.place.rounds, more.kills.total, more.kills.rounds, more.deaths.total, more.deaths.rounds, more.playtime_ms.total, more.playtime_ms.rounds, now
            ],
        )?;
        Ok(())
    }

    fn add_weapon(&self, account_id: &str, weapon: &str, now: i64) -> Kept<()> {
        self.run(
            "INSERT INTO weapon_statistics VALUES (?, ?, 1, ?)
             ON CONFLICT (account_id, weapon) DO UPDATE SET
                 rounds = rounds + 1, updated_at = excluded.updated_at",
            params![account_id, weapon, now],
        )?;
        Ok(())
    }

    fn statistics(&self, account_id: &str) -> Kept<(Vec<ModeStatistics>, Vec<WeaponStatistics>)> {
        Ok((
            self.all(
                "SELECT * FROM mode_statistics WHERE account_id = ? ORDER BY mode DESC",
                [account_id],
                mode_statistics,
            )?,
            self.all(
                "SELECT * FROM weapon_statistics WHERE account_id = ? ORDER BY rounds DESC, weapon",
                [account_id],
                weapon_statistics,
            )?,
        ))
    }

    fn drop_statistics(&self, account_id: &str) -> Kept<()> {
        self.run(
            "DELETE FROM mode_statistics WHERE account_id = ?",
            [account_id],
        )?;
        self.run(
            "DELETE FROM weapon_statistics WHERE account_id = ?",
            [account_id],
        )?;
        Ok(())
    }

    fn numbers(&self, now: i64) -> Kept<Vec<(&'static str, f64)>> {
        const COUNTS: [(&str, &str); 9] = [
            ("accounts", "accounts"),
            ("sessions", "sessions"),
            ("rooms_public", "rooms WHERE visibility = 'public'"),
            ("rooms_friends", "rooms WHERE visibility = 'friends'"),
            ("rooms_invite", "rooms WHERE visibility = 'invite'"),
            ("seats", "seats"),
            ("seats_connected", "seats WHERE connection IS NOT NULL"),
            ("reports_open", "reports WHERE closed_at IS NULL"),
            (
                "suspensions",
                "suspensions WHERE lifted = 0 AND ifnull(expires_at > ?1, 1)",
            ),
        ];
        let mut numbers = Vec::new();
        for (name, of) in COUNTS {
            // each gets the time, whether it asks for it or not
            let sql = format!("SELECT count(*), ?1 FROM {of}");
            let count = self.one(&sql, [now], |row| row.get::<_, u32>(0))?;
            numbers.push((name, f64::from(count.unwrap_or_default())));
        }
        let size = "SELECT page_count * page_size FROM pragma_page_count, pragma_page_size";
        let size = self.one(size, [], |row| row.get::<_, i64>(0))?;
        numbers.push(("database_bytes", size.unwrap_or_default() as f64));
        Ok(numbers)
    }

    fn purge(&self, now: i64, retention: &Retention) -> Kept<()> {
        // later than it ends, so a late one hears that it was late
        let ended = now - 10 * 60 * 1000;
        let day = |days: u32| now - i64::from(days) * 86_400_000;
        for (sql, before) in [
            ("DELETE FROM sessions WHERE expires_at <= ?", now),
            ("DELETE FROM flows WHERE expires_at <= ?", ended),
            ("DELETE FROM provider_nonces WHERE expires_at <= ?", now),
            ("DELETE FROM ended_seats WHERE forget_at <= ?", now),
            ("DELETE FROM invitations WHERE expires_at <= ?", now),
            (
                "DELETE FROM suspended_identities WHERE expires_at <= ?",
                now,
            ),
            (
                "UPDATE accounts SET seen_at = NULL WHERE seen_at <= ?",
                day(1),
            ),
            (
                "DELETE FROM past_players WHERE until_at <= ?",
                day(retention.past_players_days),
            ),
            (
                "DELETE FROM friend_requests WHERE created_at <= ?",
                day(retention.friend_requests_days),
            ),
            (
                "DELETE FROM reports WHERE closed_at <= ?",
                day(retention.closed_reports_days),
            ),
            (
                "DELETE FROM round_flags WHERE at <= ?",
                day(retention.flags_days),
            ),
            (
                "DELETE FROM suspensions WHERE coalesce(expires_at, created_at) <= ?
                     AND (lifted OR expires_at IS NOT NULL)",
                day(retention.suspensions_days),
            ),
            ("DELETE FROM audit WHERE at <= ?", day(retention.audit_days)),
            (
                "DELETE FROM mode_statistics WHERE updated_at <= ?",
                day(retention.statistics_days),
            ),
            (
                "DELETE FROM weapon_statistics WHERE updated_at <= ?",
                day(retention.statistics_days),
            ),
        ] {
            self.run(sql, [before])?;
        }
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
