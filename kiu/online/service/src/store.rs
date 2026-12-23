//! What the service keeps, and the interface to whatever keeps it.
//!
//! The rules live in the service, a store only reads and writes rows. All it has
//! to promise is that [`Store::transact`] is serialisable: concurrent calls end
//! as if one ran after the other. SQLite does that by letting one write at a
//! time. A PostgreSQL store would use `SERIALIZABLE` and run the work again when
//! it is told to, which is why the work is an `Fn`.

use uprising_contract::{Compatibility, Mode, ProviderName, Visibility};

use crate::service::Fail;

pub type Kept<T> = Result<T, Fail>;

pub trait Store: Send + Sync + 'static {
    /// Runs `work` as one transaction. An error undoes it.
    fn transact<T>(&self, work: impl Fn(&dyn Rows) -> Result<T, Fail>) -> Result<T, Fail>;
}

#[derive(Clone, PartialEq)]
pub struct Identity {
    pub provider: ProviderName,
    pub subject: String,
    pub account_id: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub linked_at: i64,
}

#[derive(Clone)]
pub struct Session {
    pub token_hash: String,
    pub account_id: String,
    pub signed_in_at: i64,
    pub expires_at: i64,
}

/// A sign-in under way.
#[derive(Clone)]
pub struct Flow {
    pub secret_hash: String,
    pub state_hash: String,
    pub provider: ProviderName,
    /// the account to add the provider to, none to sign in
    pub link_account_id: Option<String>,
    pub verifier: String,
    pub return_port: u16,
    pub expires_at: i64,
    /// the one callback a flow gets has come
    pub called_back: bool,
    pub proved: Option<Proved>,
}

#[derive(Clone)]
pub struct Proved {
    pub code_hash: String,
    pub subject: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Clone, PartialEq)]
pub struct Room {
    pub id: String,
    pub name: String,
    pub visibility: Visibility,
    pub mode: Mode,
    pub region: String,
    pub compatibility: Compatibility,
    pub capacity: u32,
    pub host_id: Option<String>,
    pub host_epoch: u64,
    pub revision: u64,
    pub empty_since: Option<i64>,
    pub created_at: i64,
}

#[derive(Clone)]
pub struct Invite {
    pub id: String,
    pub room_id: String,
    pub code_hash: String,
    pub most_uses: u32,
    pub uses: u32,
    pub expires_at: i64,
    pub revoked: bool,
}

#[derive(Clone)]
pub struct Seat {
    pub player_id: String,
    pub room_id: String,
    /// the order seats were taken in
    pub place: u64,
    pub token_hash: String,
    pub request_hash: Option<String>,
    /// none for a guest
    pub account_id: Option<String>,
    pub invite_id: Option<String>,
    pub nickname: String,
    /// how it compares with others
    pub nickname_key: String,
    pub reserved_at: i64,
    /// until when it waits for a connection, none while it has one
    pub hold_until: Option<i64>,
    pub connection: Option<String>,
    pub connected_at: Option<i64>,
    /// since when a member who was connected isn't
    pub away_since: Option<i64>,
    pub was_connected: bool,
    pub turn: u64,
    pub grant_hash: Option<String>,
    pub grant_expires_at: Option<i64>,
}

/// The rows, within a transaction. `put_` writes a new row or the changes to one.
pub trait Rows {
    fn put_account(&self, id: &str, now: i64) -> Kept<()>;
    fn identity(&self, provider: ProviderName, subject: &str) -> Kept<Option<Identity>>;
    /// in the order they were linked
    fn identities(&self, account_id: &str) -> Kept<Vec<Identity>>;
    fn put_identity(&self, identity: &Identity) -> Kept<()>;
    fn drop_identity(&self, provider: ProviderName, subject: &str) -> Kept<()>;

    fn session(&self, token_hash: &str) -> Kept<Option<Session>>;
    fn put_session(&self, session: &Session) -> Kept<()>;
    fn drop_session(&self, token_hash: &str) -> Kept<()>;
    fn drop_other_sessions(&self, account_id: &str, token_hash: &str) -> Kept<()>;

    fn flow_by_state(&self, state_hash: &str) -> Kept<Option<Flow>>;
    fn flow_by_secret(&self, secret_hash: &str) -> Kept<Option<Flow>>;
    fn put_flow(&self, flow: &Flow) -> Kept<()>;
    fn drop_flow(&self, secret_hash: &str) -> Kept<()>;
    /// `false` if the provider's nonce was used before
    fn use_nonce(&self, provider: ProviderName, nonce: &str, expires_at: i64) -> Kept<bool>;

    fn room(&self, id: &str) -> Kept<Option<Room>>;
    fn room_ids(&self) -> Kept<Vec<String>>;
    fn put_room(&self, room: &Room) -> Kept<()>;
    /// with its seats and invitations
    fn drop_room(&self, id: &str) -> Kept<()>;

    fn invite(&self, id: &str) -> Kept<Option<Invite>>;
    fn invite_by_code(&self, code_hash: &str) -> Kept<Option<Invite>>;
    fn put_invite(&self, invite: &Invite) -> Kept<()>;

    /// of a room, in the order they were taken
    fn seats(&self, room_id: &str) -> Kept<Vec<Seat>>;
    fn connected_seats(&self) -> Kept<Vec<Seat>>;
    fn seat_by_token(&self, token_hash: &str) -> Kept<Option<Seat>>;
    fn seat_by_grant(&self, grant_hash: &str) -> Kept<Option<Seat>>;
    fn seat_by_connection(&self, connection: &str) -> Kept<Option<Seat>>;
    fn put_seat(&self, seat: &Seat) -> Kept<()>;
    fn drop_seat(&self, player_id: &str) -> Kept<()>;

    fn ended_seat(&self, token_hash: &str) -> Kept<Option<String>>;
    fn put_ended_seat(&self, token_hash: &str, reason: &str, forget_at: i64) -> Kept<()>;

    /// Forgets sessions, sign-ins, nonces and ended seats that are past their time.
    fn purge(&self, now: i64) -> Kept<()>;
}
