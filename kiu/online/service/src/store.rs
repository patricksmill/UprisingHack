//! What the service keeps, and the interface to whatever keeps it.
//!
//! The rules live in the service, a store only reads and writes rows. All it has
//! to promise is that [`Store::transact`] is serialisable: concurrent calls end
//! as if one ran after the other. SQLite does that by letting one write at a
//! time. A PostgreSQL store would use `SERIALIZABLE` and run the work again when
//! it is told to, which is why the work is an `Fn`.

use uprising_contract::{
    Compatibility, Mode, ModeStatistics, ProviderName, ReportKind, Role, Visibility,
    WeaponStatistics,
};

use crate::service::{Fail, Retention};

pub type Kept<T> = Result<T, Fail>;

pub trait Store: Send + Sync + 'static {
    /// Runs `work` as one transaction. An error undoes it.
    fn transact<T>(&self, work: impl Fn(&dyn Rows) -> Result<T, Fail>) -> Result<T, Fail>;
}

#[derive(Clone, PartialEq)]
pub struct Account {
    pub id: String,
    /// none until somebody asks for it
    pub friend_code: Option<String>,
    pub name: Option<String>,
    pub seen_at: Option<i64>,
    pub appear_offline: bool,
    pub discoverable: bool,
    pub role: Role,
    /// agreed to statistics
    pub statistics: bool,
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
    pub locked: bool,
    pub password_hash: Option<String>,
    /// for Discord, says nothing about the room
    pub party_id: String,
    /// every member may invite with a party secret
    pub members_invite: bool,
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
    /// of the party secret this member got, none if they never asked
    pub party_hash: Option<String>,
    /// it doesn't work any more
    pub party_over: bool,
    /// of the party secret they came with
    pub party_from: Option<String>,
}

/// Somebody who was in a room and had an account.
#[derive(Clone)]
pub struct PastPlayer {
    pub player_id: String,
    pub room_id: String,
    pub account_id: String,
    pub nickname: String,
    pub from_at: i64,
    pub until_at: i64,
}

#[derive(Clone)]
pub struct FriendRequest {
    pub id: String,
    pub from_id: String,
    pub to_id: String,
    pub created_at: i64,
}

#[derive(Clone)]
pub struct Block {
    pub id: String,
    pub by_id: String,
    pub who_id: String,
    pub name: String,
    pub created_at: i64,
}

#[derive(Clone)]
pub struct Invitation {
    pub id: String,
    pub room_id: String,
    pub from_id: String,
    pub to_id: String,
    pub vouched: bool,
    pub expires_at: i64,
    pub seat_until: Option<i64>,
}

#[derive(Clone)]
pub struct Report {
    pub id: String,
    pub reporter_id: Option<String>,
    pub account_id: Option<String>,
    pub room_id: String,
    pub nickname: String,
    pub kind: ReportKind,
    pub note: String,
    pub created_at: i64,
    pub closed_at: Option<i64>,
}

#[derive(Clone)]
pub struct Suspension {
    pub id: String,
    pub account_id: String,
    pub reason: String,
    pub created_at: i64,
    pub expires_at: Option<i64>,
    pub lifted: bool,
    pub appeal: Option<String>,
    pub appeal_at: Option<i64>,
    pub appeal_turned_down: bool,
}

#[derive(Clone)]
pub struct Audit {
    pub at: i64,
    pub actor: String,
    pub action: String,
    pub target: String,
    pub note: String,
}

#[derive(Clone)]
pub struct Round {
    pub id: String,
    pub room_id: String,
    pub number: u32,
    pub started_at: i64,
    pub results_until: i64,
    /// none while results are taken
    pub counted: Option<bool>,
}

#[derive(Clone)]
pub struct RoundPlayer {
    pub round_id: String,
    pub player_id: String,
    pub account_id: Option<String>,
    pub result_hash: Option<String>,
    pub result: Option<String>,
}

#[derive(Clone)]
pub struct RoundFlag {
    pub round_id: String,
    pub account_id: Option<String>,
    pub flag: String,
    pub at: i64,
}

/// The rows, within a transaction. `put_` writes a new row or the changes to one.
pub trait Rows {
    fn put_account(&self, id: &str, now: i64) -> Kept<()>;
    fn account(&self, id: &str) -> Kept<Option<Account>>;
    fn account_by_code(&self, friend_code: &str) -> Kept<Option<Account>>;
    fn change_account(&self, account: &Account) -> Kept<()>;
    /// with everything that is only for it
    fn drop_account(&self, id: &str) -> Kept<()>;
    /// `value` unless there is one by that name already; the one there is now
    fn fact(&self, name: &str, value: &str) -> Kept<String>;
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
    fn seat(&self, player_id: &str) -> Kept<Option<Seat>>;
    fn seats_of(&self, account_id: &str) -> Kept<Vec<Seat>>;
    fn seat_by_token(&self, token_hash: &str) -> Kept<Option<Seat>>;
    fn seat_by_party(&self, party_hash: &str) -> Kept<Option<Seat>>;
    fn seat_by_grant(&self, grant_hash: &str) -> Kept<Option<Seat>>;
    fn seat_by_connection(&self, connection: &str) -> Kept<Option<Seat>>;
    fn put_seat(&self, seat: &Seat) -> Kept<()>;
    fn drop_seat(&self, player_id: &str) -> Kept<()>;

    fn ended_seat(&self, token_hash: &str) -> Kept<Option<String>>;
    fn put_ended_seat(&self, token_hash: &str, reason: &str, forget_at: i64) -> Kept<()>;

    fn invites(&self, room_id: &str) -> Kept<Vec<Invite>>;
    fn bar(&self, room_id: &str, account_id: &str) -> Kept<()>;
    fn unbar(&self, room_id: &str, account_id: &str) -> Kept<()>;
    fn is_barred(&self, room_id: &str, account_id: &str) -> Kept<bool>;
    fn put_past_player(&self, player: &PastPlayer) -> Kept<()>;
    fn past_player(&self, player_id: &str) -> Kept<Option<PastPlayer>>;
    fn past_players(&self, room_id: &str, account_id: &str) -> Kept<Vec<PastPlayer>>;

    fn friends(&self, account_id: &str) -> Kept<Vec<String>>;
    fn are_friends(&self, one: &str, other: &str) -> Kept<bool>;
    fn put_friends(&self, one: &str, other: &str) -> Kept<()>;
    fn drop_friends(&self, one: &str, other: &str) -> Kept<()>;
    /// from or to the account
    fn friend_requests(&self, account_id: &str) -> Kept<Vec<FriendRequest>>;
    fn put_friend_request(&self, request: &FriendRequest) -> Kept<()>;
    /// in both directions
    fn drop_friend_requests(&self, one: &str, other: &str) -> Kept<()>;
    fn blocks(&self, by_id: &str) -> Kept<Vec<Block>>;
    /// whichever of the two did it
    fn is_blocked(&self, one: &str, other: &str) -> Kept<bool>;
    fn put_block(&self, block: &Block) -> Kept<()>;
    fn drop_block(&self, id: &str) -> Kept<()>;

    fn invitation(&self, id: &str) -> Kept<Option<Invitation>>;
    fn invitations_to(&self, account_id: &str) -> Kept<Vec<Invitation>>;
    fn invitations_into(&self, room_id: &str) -> Kept<Vec<Invitation>>;
    /// takes the place of an earlier one for the same room and account
    fn put_invitation(&self, invitation: &Invitation) -> Kept<()>;
    fn drop_invitation(&self, id: &str) -> Kept<()>;
    /// in both directions
    fn drop_invitations_between(&self, one: &str, other: &str) -> Kept<()>;

    fn report(&self, id: &str) -> Kept<Option<Report>>;
    /// oldest first
    fn open_reports(&self) -> Kept<Vec<Report>>;
    fn put_report(&self, report: &Report) -> Kept<()>;
    fn suspension(&self, id: &str) -> Kept<Option<Suspension>>;
    fn suspensions_of(&self, account_id: &str) -> Kept<Vec<Suspension>>;
    /// with an appeal nobody has decided
    fn appealed(&self) -> Kept<Vec<Suspension>>;
    fn put_suspension(&self, suspension: &Suspension) -> Kept<()>;
    fn suspended_identity(&self, hash: &str) -> Kept<Option<(String, Option<i64>)>>;
    fn put_suspended_identity(&self, hash: &str, reason: &str, expires_at: Option<i64>)
        -> Kept<()>;
    fn drop_suspended_identity(&self, hash: &str) -> Kept<()>;
    /// newest first
    fn audit(&self) -> Kept<Vec<Audit>>;
    fn put_audit(&self, entry: &Audit) -> Kept<()>;

    /// the last one of a room
    fn round(&self, room_id: &str) -> Kept<Option<Round>>;
    /// still open, oldest first
    fn open_rounds(&self, room_id: &str) -> Kept<Vec<Round>>;
    fn round_by_id(&self, id: &str) -> Kept<Option<Round>>;
    fn put_round(&self, round: &Round) -> Kept<()>;
    fn round_players(&self, round_id: &str) -> Kept<Vec<RoundPlayer>>;
    fn put_round_player(&self, player: &RoundPlayer) -> Kept<()>;
    fn flags(&self) -> Kept<Vec<RoundFlag>>;
    fn put_flag(&self, flag: &RoundFlag) -> Kept<()>;
    /// adds to what there is
    fn add_statistics(&self, account_id: &str, more: &ModeStatistics, now: i64) -> Kept<()>;
    fn add_weapon(&self, account_id: &str, weapon: &str, now: i64) -> Kept<()>;
    fn statistics(&self, account_id: &str) -> Kept<(Vec<ModeStatistics>, Vec<WeaponStatistics>)>;
    fn drop_statistics(&self, account_id: &str) -> Kept<()>;

    /// Forgets everything that is past its time.
    fn purge(&self, now: i64, retention: &Retention) -> Kept<()>;
    /// how many there are of what, for the operator
    fn numbers(&self, now: i64) -> Kept<Vec<(&'static str, f64)>>;
}
