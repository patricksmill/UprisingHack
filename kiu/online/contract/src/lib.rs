//! Version 1 of the service contract, as Rust types. `v1/schema.json` is the
//! contract itself, a test keeps the two and the fixtures in agreement.
//!
//! Types that carry a secret have no `Debug`, so one can't reach a log by accident.

use serde::{Deserialize, Serialize};

mod public;
pub use public::*;

fn is_false(value: &bool) -> bool {
    !value
}

pub const CONTRACT_VERSION: u32 = 1;

/// The ALPN protocol of the room protocol inside TLS.
pub const ROOM_ALPN: &str = "uprising-room/1";

/// What each secret starts with, so one in the wrong place is recognised.
pub const SESSION_PREFIX: &str = "kius_";
pub const SEAT_PREFIX: &str = "kiut_";
pub const GRANT_PREFIX: &str = "kiug_";
/// Version 1 of a party secret, then the service's ID, a dot and the secret part.
pub const PARTY_PREFIX: &str = "kiup1.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    /// listed, for signed-in accounts only
    Public,
    /// for confirmed friends of the host
    Friends,
    /// for whoever has an invitation, guests included
    Invite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    LightVsDark,
    FreeForAll,
}

/// Rooms and clients meet only when these are equal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Compatibility {
    /// version of the room protocol
    pub protocol: u32,
    /// made by the client, compared and never read by the service
    pub profile: String,
}

/// What anyone allowed to know of a room may know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomSummary {
    pub room_id: String,
    pub name: String,
    pub visibility: Visibility,
    pub mode: Mode,
    /// where the relay is, not the game's region
    pub region: String,
    pub compatibility: Compatibility,
    /// seats people hold: connected, joining or away for a moment
    pub humans: u32,
    /// seats for people, CPUs are the client's business
    pub capacity: u32,
    /// owner of the room, none while nobody is connected to take it
    pub host_id: Option<String>,
    /// goes up by one with each change of host
    pub host_epoch: u64,
    /// goes up with every change to the room
    pub revision: u64,
    /// nobody new gets in
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    /// a new seat takes the room's password
    #[serde(default, skip_serializing_if = "is_false")]
    pub password: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub player_id: String,
    pub nickname: String,
    pub guest: bool,
    /// `false` while joining or away
    pub connected: bool,
    /// the one who asks has blocked them, nobody else is told
    #[serde(default, skip_serializing_if = "is_false")]
    pub blocked: bool,
}

/// A room as its own members see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Room {
    #[serde(flatten)]
    pub summary: RoomSummary,
    pub members: Vec<Member>,
    /// every member may invite with a party secret
    #[serde(default, skip_serializing_if = "is_false")]
    pub members_invite: bool,
    /// what is being played, or was last
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round: Option<Round>,
}

/// A place in a room. The token is all it takes to use it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seat {
    pub player_id: String,
    pub seat_token: String,
    pub nickname: String,
    /// how long the seat waits for the first connection
    pub expires_in_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    /// the room protocol inside TLS 1.3
    Tls,
    /// unprotected, only ever on the same computer
    Tcp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Endpoint {
    pub transport: Transport,
    pub host: String,
    pub port: u16,
    /// with `tls`: the name the certificate has to be for
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_name: Option<String>,
}

/// Lets one connection into one room, once. It goes in the password field of Hello.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    pub relay: Endpoint,
    pub grant: String,
    /// what to say in Hello, the relay shows this one whatever Hello says
    pub nickname: String,
    pub expires_in_ms: u64,
}

// Room operations

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateRequest {
    pub name: String,
    pub visibility: Visibility,
    pub mode: Mode,
    pub region: String,
    pub compatibility: Compatibility,
    pub capacity: u32,
    pub nickname: String,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateResponse {
    pub room: Room,
    pub seat: Seat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListResponse {
    pub rooms: Vec<RoomSummary>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolveInviteRequest {
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolveInviteResponse {
    pub room: RoomSummary,
    pub expires_in_ms: u64,
}

/// Which room to take a seat in.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    RoomId(String),
    InviteCode(String),
    /// an invitation somebody sent to this account
    InvitationId(String),
    /// what Discord handed the client
    PartySecret(String),
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReserveRequest {
    pub target: Target,
    pub nickname: String,
    pub compatibility: Compatibility,
    /// Random and secret. Asking again with the same one gives the same seat
    /// and a new token, so a lost answer doesn't cost a second seat.
    pub request_id: String,
    /// for a room that has one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReserveResponse {
    pub room: Room,
    pub seat: Seat,
}

/// The answer to both join and reconnect.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdmissionResponse {
    pub room: Room,
    pub grant: Grant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomResponse {
    pub room: Room,
}

/// The answer when there is nothing to say.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Done {}

// What only the host may do

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInviteRequest {
    pub uses: u32,
    pub lasts_ms: u64,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateInviteResponse {
    pub invite_id: String,
    /// shown once, the service keeps only its hash
    pub code: String,
    pub uses: u32,
    pub expires_in_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevokeInviteRequest {
    pub invite_id: String,
}

/// For handing over the room and for removing a member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerRequest {
    pub player_id: String,
}

// Accounts

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderName {
    Steam,
    Discord,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    SignIn,
    /// adds the provider to the session's account
    Link,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartSignInRequest {
    pub provider: ProviderName,
    pub intent: Intent,
    /// where the client listens on 127.0.0.1 for the browser to come back
    pub return_port: u16,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartSignInResponse {
    /// for the player's browser
    pub authorize_url: String,
    /// stays in the client
    pub flow_secret: String,
    pub expires_in_ms: u64,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinishSignInRequest {
    pub flow_secret: String,
    /// what the browser brought to `return_port`
    pub code: String,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinishSignInResponse {
    pub session_token: String,
    pub expires_in_ms: u64,
    pub account: Account,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub account_id: String,
    pub identities: Vec<LinkedIdentity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<Profile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedIdentity {
    pub provider: ProviderName,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountResponse {
    pub account: Account,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnlinkRequest {
    pub provider: ProviderName,
}

// Errors

/// What a client acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidRequest,
    /// no token, or one that isn't valid any more
    Unauthenticated,
    Denied,
    NotFound,
    Conflict,
    Incompatible,
    Full,
    Expired,
    RateLimited,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorBody {
    pub code: ErrorCode,
    /// the precise case, in snake_case; expect new ones
    pub reason: String,
    /// English, for a log or as a last resort
    pub message: String,
    /// with `incompatible`: what the room takes
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<Compatibility>,
    /// with `unavailable` and `rate_limited`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_after_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorResponse {
    pub error: ErrorBody,
}

impl ErrorCode {
    pub fn status(self) -> u16 {
        match self {
            ErrorCode::InvalidRequest => 400,
            ErrorCode::Unauthenticated => 401,
            ErrorCode::Denied => 403,
            ErrorCode::NotFound => 404,
            ErrorCode::Conflict | ErrorCode::Incompatible | ErrorCode::Full => 409,
            ErrorCode::Expired => 410,
            ErrorCode::RateLimited => 429,
            ErrorCode::Unavailable => 503,
        }
    }
}
