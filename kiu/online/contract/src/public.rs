//! What S3 adds to version 1: finding rooms and people, moderation, statistics.
//! See `PUBLIC.md`.

use serde::{Deserialize, Serialize};

use crate::{
    is_false, Compatibility, Endpoint, Mode, ProviderName, Room, RoomSummary, Seat, Visibility,
};

// The service itself

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceResponse {
    /// made when the service first started, tells one from another at the same address
    pub service_id: String,
    pub name: String,
    pub contract: u32,
    /// operations beyond the first v1 that are on here
    pub features: Vec<String>,
    pub sign_in: Vec<ProviderName>,
    pub regions: Vec<Region>,
    pub rules_url: Option<String>,
    /// who gets the reports made here
    pub contact: Option<String>,
}

/// Where rooms can be. The time it takes to connect to the relay is the latency.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Region {
    pub region: String,
    pub relay: Endpoint,
}

/// Services the operator of this one knows of. Says nothing about whether they run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommunitiesResponse {
    pub communities: Vec<Community>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Community {
    pub name: String,
    pub url: String,
}

// Finding a room

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DirectoryRequest {
    pub compatibility: Compatibility,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<Mode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectoryResponse {
    /// at most 100, those that can be joined first
    pub listings: Vec<Listing>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listing {
    pub room: RoomSummary,
    /// seats nobody holds or is kept one
    pub free: u32,
    /// why it can't be joined, none if it can
    pub why_not: Option<WhyNot>,
    /// since the relay last confirmed it
    pub age_ms: u64,
    /// after this it must not be shown as live
    pub fresh_for_ms: u64,
    /// somebody the one who asks has blocked is in there
    #[serde(default, skip_serializing_if = "is_false")]
    pub blocked_player: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WhyNot {
    /// another version of the room protocol
    Protocol,
    /// another game region, timing, or set of mods; compare the profiles
    Profile,
    /// the host removed this account
    Removed,
    Locked,
    Full,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Latency {
    pub region: String,
    pub latency_ms: u32,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuickJoinRequest {
    pub mode: Mode,
    pub compatibility: Compatibility,
    pub nickname: String,
    /// what the client measured, regions it leaves out come last
    pub latencies: Vec<Latency>,
    /// friends to keep a seat for
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub friend_ids: Vec<String>,
    pub request_id: String,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickJoinResponse {
    Joined(Box<GroupResponse>),
    /// no room fits, create one like this
    Offer(Offer),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    pub visibility: Visibility,
    pub mode: Mode,
    pub region: String,
    pub compatibility: Compatibility,
    pub capacity: u32,
}

/// A seat for the one who asks and one kept for each friend, or none at all.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReserveGroupRequest {
    pub room_id: String,
    pub friend_ids: Vec<String>,
    pub nickname: String,
    pub compatibility: Compatibility,
    pub request_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupResponse {
    pub room: Room,
    pub seat: Seat,
    pub invitations: Vec<SentInvitation>,
}

// What only the host may do

/// What is left out stays as it is.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoomSettingsRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    /// empty takes it away
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// in a room that isn't public, whether every member may invite with a party
    /// secret, or only the host
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub members_invite: Option<bool>,
}

/// For joining from Discord.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartyRequest {
    /// the one there is already, to keep it if it still works
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartyResponse {
    /// the same for everybody in the room, and lets nobody in
    pub party_id: String,
    pub humans: u32,
    pub capacity: u32,
    pub joinable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why_not: Option<NotJoinable>,
    /// only for a member who may invite
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotJoinable {
    NotHost,
    Locked,
    AppearOffline,
    Full,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvePartyRequest {
    pub secret: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvePartyResponse {
    pub room: RoomSummary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListInvitesResponse {
    pub invites: Vec<InviteState>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InviteState {
    pub invite_id: String,
    pub uses: u32,
    pub used: u32,
    /// withdrawn, by the host or because somebody it let in was removed
    pub revoked: bool,
    pub expires_in_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FriendRequest {
    pub friend_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SentInvitation {
    pub invitation_id: String,
    pub friend_id: String,
    pub expires_in_ms: u64,
    /// how long a seat is kept, 0 if none is
    pub seat_for_ms: u64,
}

// Rounds

/// To join after being told that somebody blocked is in the room.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JoinRequest {
    /// the revision of the room the player was shown and agreed to
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen_revision: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Round {
    pub round_id: String,
    pub number: u32,
    /// results are still taken
    pub open: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Won,
    Lost,
    Drew,
    /// was gone before the end
    Left,
}

/// What isn't known is left out. It is never sent as 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerResult {
    pub player_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
    /// 1 to 6 among people and CPUs, for who finished a free-for-all
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kills: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deaths: Option<u32>,
    /// the client's name for it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weapon: Option<String>,
}

/// What one client saw of a round. The service can't check that it is true.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportRoundRequest {
    pub round_id: String,
    pub mode: Mode,
    /// `false` if it was broken off
    pub completed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lasted_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpus: Option<u32>,
    /// everybody who was there when it started, in any order
    pub players: Vec<PlayerResult>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportRoundResponse {
    pub state: RoundState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoundState {
    /// for the others' results
    Waiting,
    Counted,
    /// broken off, no agreement, not enough results, or something was odd
    NotCounted,
}

// People

/// How an account shows itself, and what it lets others do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    /// permanent, for others to type
    pub friend_code: String,
    pub name: String,
    pub appear_offline: bool,
    /// others who have this on and are friends on the same provider find each other
    pub discoverable: bool,
    pub role: Role,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Player,
    Moderator,
    /// also gives roles and reads the audit log
    Admin,
}

/// What is left out stays as it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appear_offline: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discoverable: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FriendsResponse {
    pub friends: Vec<Friend>,
    pub incoming: Vec<IncomingRequest>,
    pub outgoing: Vec<OutgoingRequest>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Friend {
    pub friend_id: String,
    pub name: String,
    pub avatar_url: Option<String>,
    pub presence: Presence,
    /// only one the friend's friends can join by its ID
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<RoomSummary>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Presence {
    /// or appearing so
    Offline,
    Online,
    InRoom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncomingRequest {
    pub request_id: String,
    pub name: String,
    pub avatar_url: Option<String>,
}

/// Says no more than the one who sent it knew.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutgoingRequest {
    pub request_id: String,
    pub friend_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequestFriendRequest {
    pub friend_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestFriendResponse {
    /// `true` when the other had asked first
    pub friends: bool,
}

/// Accepts or turns down an incoming request, or takes back an outgoing one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerFriendRequest {
    pub request_id: String,
    pub accept: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiscoverFriendsRequest {
    pub provider: ProviderName,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoverFriendsResponse {
    pub people: Vec<Discovered>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Discovered {
    pub friend_code: String,
    pub name: String,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvitationsResponse {
    pub invitations: Vec<Invitation>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invitation {
    pub invitation_id: String,
    pub friend_id: String,
    pub name: String,
    pub room: RoomSummary,
    pub expires_in_ms: u64,
    pub seat_for_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclineInvitationRequest {
    pub invitation_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockRequest {
    FriendId(String),
    /// somebody met in a room, up to a day ago
    PlayerId(String),
    /// somebody who sent a friend request
    RequestId(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blocked {
    pub block_id: String,
    /// what they were called when they were blocked
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlocksResponse {
    pub blocks: Vec<Blocked>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnblockRequest {
    pub block_id: String,
}

// Reports and moderation

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportKind {
    Cheating,
    Harassment,
    Name,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportRequest {
    /// somebody met in a room, up to a day ago
    pub player_id: String,
    pub kind: ReportKind,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportResponse {
    pub report_id: String,
    /// the service that got it, no other does
    pub service: String,
}

/// Whether the account may play here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandingResponse {
    pub suspension: Option<Suspension>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suspension {
    pub suspension_id: String,
    pub reason: String,
    /// none is until it is lifted
    pub expires_in_ms: Option<u64>,
    pub appeal: Option<AppealState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppealState {
    Waiting,
    TurnedDown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppealRequest {
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModReportsResponse {
    pub reports: Vec<ModReport>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModReport {
    pub report_id: String,
    pub kind: ReportKind,
    pub note: String,
    /// none once that account was deleted
    pub account_id: Option<String>,
    pub nickname: String,
    pub reporter_id: Option<String>,
    pub room_id: String,
    pub age_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CloseReportRequest {
    pub report_id: String,
    /// for the audit log
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuspendRequest {
    pub account_id: String,
    /// the player reads it
    pub reason: String,
    /// left out is until it is lifted
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lasts_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuspendResponse {
    pub suspension_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LiftRequest {
    pub suspension_id: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModAppealsResponse {
    pub appeals: Vec<ModAppeal>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModAppeal {
    pub suspension_id: String,
    pub account_id: String,
    pub reason: String,
    pub text: String,
    pub age_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecideAppealRequest {
    pub suspension_id: String,
    /// lifts the suspension
    pub accept: bool,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModFlagsResponse {
    pub flags: Vec<ModFlag>,
}

/// Something odd about a round. A reason to look, not proof of anything.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModFlag {
    pub round_id: String,
    /// whose result it was
    pub account_id: Option<String>,
    pub flag: String,
    pub age_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetRoleRequest {
    pub account_id: String,
    pub role: Role,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditResponse {
    /// newest first, at most 200
    pub entries: Vec<AuditEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEntry {
    /// milliseconds since 1970, a log needs the real time
    pub at_ms: u64,
    /// an account, or `operator` for the one at the computer
    pub actor: String,
    pub action: String,
    pub target: String,
    pub note: String,
}

// Statistics

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatisticsConsentRequest {
    /// `false` deletes what there is
    pub consent: bool,
}

/// Only its own account ever gets this.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatisticsResponse {
    pub consent: bool,
    pub modes: Vec<ModeStatistics>,
    /// rounds without a known weapon are in none of these
    pub weapons: Vec<WeaponStatistics>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeStatistics {
    pub mode: Mode,
    /// played to the end and agreed on
    pub rounds: u64,
    pub won: u64,
    pub lost: u64,
    pub drew: u64,
    pub left: u64,
    /// how many of the rounds have a known outcome, the four above add up to it
    pub outcome_rounds: u64,
    pub place: Figure,
    pub kills: Figure,
    pub deaths: Figure,
    pub playtime_ms: Figure,
}

/// A sum over the rounds that had the number. The average is `total / rounds`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Figure {
    /// none if no round had it, that isn't 0
    pub total: Option<u64>,
    pub rounds: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeaponStatistics {
    pub weapon: String,
    pub rounds: u64,
}

/// Deletes the account and everything only it is for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeleteAccountRequest {
    /// `delete my account`, so it is no accident
    pub confirm: String,
}
