//! What every part of the service shares: the clock, the durations, errors and
//! who is asking.

use std::fmt::Display;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use uprising_contract::{
    CommunitiesResponse, Community, Compatibility, Endpoint, ErrorBody, ErrorCode, ProviderName,
    Region, ServiceResponse, SESSION_PREFIX,
};

use crate::limits::{Counts, Limits};
use crate::providers::Providers;
use crate::rules::{GameRules, NoRules};
use crate::secret;
use crate::store::{Rows, Session, Store};

pub trait Clock: Send + Sync {
    /// milliseconds since 1970
    fn now(&self) -> i64;
}

/// The computer's clock.
pub struct System;

impl Clock for System {
    fn now(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |now| now.as_millis() as i64)
    }
}

/// How long things last, in milliseconds. Something is over from the moment its
/// time is reached.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Timing {
    /// a reserved seat waits for its first connection, each join starts it again
    pub reservation_ms: i64,
    /// but never longer than this from when it was reserved
    pub longest_reservation_ms: i64,
    pub grant_ms: i64,
    /// a seat is held after its connection dropped
    pub hold_ms: i64,
    /// the host may be away
    pub host_grace_ms: i64,
    /// a room without any seat taken stays
    pub empty_room_ms: i64,
    /// from starting a sign-in to finishing it
    pub sign_in_ms: i64,
    pub session_ms: i64,
    /// how old a sign-in may be to link or unlink
    pub recent_sign_in_ms: i64,
    /// without a word from the relay before it counts as gone
    pub relay_silence_ms: i64,
    /// somebody counts as online after saying so
    pub online_ms: i64,
    /// an invitation to a friend
    pub invitation_ms: i64,
    /// a seat is kept for a friend of a group
    pub group_hold_ms: i64,
    /// for the other results, from the first one or the start of the next round
    pub round_results_ms: i64,
    /// a round without any result ends
    pub longest_round_ms: i64,
    /// how far apart clients may be about how long a round was
    pub round_tolerance_ms: i64,
}

impl Default for Timing {
    fn default() -> Timing {
        const SECOND: i64 = 1000;
        const MINUTE: i64 = 60 * SECOND;
        Timing {
            reservation_ms: 30 * SECOND,
            longest_reservation_ms: 2 * MINUTE,
            grant_ms: 30 * SECOND,
            hold_ms: 60 * SECOND,
            host_grace_ms: 10 * SECOND,
            empty_room_ms: 5 * MINUTE,
            sign_in_ms: 10 * MINUTE,
            session_ms: 30 * 24 * 60 * MINUTE,
            recent_sign_in_ms: 10 * MINUTE,
            relay_silence_ms: 15 * SECOND,
            online_ms: 90 * SECOND,
            invitation_ms: 10 * MINUTE,
            group_hold_ms: 60 * SECOND,
            round_results_ms: 30 * SECOND,
            longest_round_ms: 60 * MINUTE,
            round_tolerance_ms: 5 * SECOND,
        }
    }
}

impl Timing {
    pub fn check(&self) -> Result<(), String> {
        let all = [
            self.reservation_ms,
            self.longest_reservation_ms,
            self.grant_ms,
            self.hold_ms,
            self.host_grace_ms,
            self.empty_room_ms,
            self.sign_in_ms,
            self.session_ms,
            self.recent_sign_in_ms,
            self.relay_silence_ms,
            self.online_ms,
            self.invitation_ms,
            self.group_hold_ms,
            self.round_results_ms,
            self.longest_round_ms,
            self.round_tolerance_ms,
        ];
        // a year, so adding them to the time can't overflow
        if all.iter().all(|time| (1..=31_536_000_000).contains(time)) {
            return Ok(());
        }
        Err("timing: every duration takes 1 ms to a year".into())
    }
}

/// How many days things are kept that nobody needs for playing.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Retention {
    /// who was in a room, to block or report them after it
    pub past_players_days: u32,
    /// a friend request nobody answered
    pub friend_requests_days: u32,
    /// from closing it
    pub closed_reports_days: u32,
    /// what was odd about a round
    pub flags_days: u32,
    /// from its end
    pub suspensions_days: u32,
    pub audit_days: u32,
    /// from the last round that added to them
    pub statistics_days: u32,
}

impl Default for Retention {
    fn default() -> Retention {
        Retention {
            past_players_days: 1,
            friend_requests_days: 30,
            closed_reports_days: 90,
            flags_days: 30,
            suspensions_days: 365,
            audit_days: 365,
            statistics_days: 365,
        }
    }
}

impl Retention {
    pub fn check(&self) -> Result<(), String> {
        let all = [
            self.past_players_days,
            self.friend_requests_days,
            self.closed_reports_days,
            self.flags_days,
            self.suspensions_days,
            self.audit_days,
            self.statistics_days,
        ];
        if all.iter().all(|days| (1..=3650).contains(days)) {
            return Ok(());
        }
        Err("retention: everything takes 1 to 3650 days".into())
    }
}

/// What the operator decides about a service.
pub struct Setup {
    pub name: String,
    pub timing: Timing,
    pub retention: Retention,
    pub limits: Limits,
    /// where browsers reach the service
    pub public_url: String,
    pub region: String,
    pub relay: Endpoint,
    /// what quick join takes, nothing if empty
    pub vanilla: Vec<Compatibility>,
    /// other services worth knowing
    pub communities: Vec<Community>,
    pub rules_url: Option<String>,
    pub contact: Option<String>,
}

/// Why something was not done.
#[derive(Debug)]
pub enum Fail {
    /// for the client to know
    Told(ErrorBody),
    /// for the log, never with a secret in it
    Broken(String),
}

impl Fail {
    pub fn broken(what: &str, error: impl Display) -> Fail {
        Fail::Broken(format!("{what}: {error}"))
    }
}

/// An error for the client.
pub fn told<T>(code: ErrorCode, reason: &str, message: &str) -> Result<T, Fail> {
    Err(Fail::Told(ErrorBody {
        code,
        reason: reason.into(),
        message: message.into(),
        expected: None,
        retry_after_ms: None,
    }))
}

pub struct Service<S> {
    pub(crate) store: S,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) providers: Providers,
    pub(crate) setup: Setup,
    pub(crate) rules: Box<dyn GameRules>,
    /// when the relay last said something
    pub(crate) relay_heard: AtomicI64,
    pub(crate) counts: Counts,
    /// when what is due was last done
    pub(crate) ticked: AtomicI64,
}

/// Everything beyond the first contract v1 that clients can ask for.
const FEATURES: &[&str] = &[
    "Directory",
    "QuickJoin",
    "ReserveGroup",
    "RoomSettings",
    "ListInvites",
    "RotateInvite",
    "Party",
    "ResolveParty",
    "InviteFriend",
    "StartRound",
    "ReportRound",
    "Friends",
    "RequestFriend",
    "AnswerFriend",
    "RemoveFriend",
    "Presence",
    "Invitations",
    "DeclineInvitation",
    "Blocks",
    "Block",
    "Unblock",
    "Settings",
    "DeleteAccount",
    "Standing",
    "Appeal",
    "Statistics",
    "StatisticsConsent",
    "Report",
];

impl<S: Store> Service<S> {
    pub fn new(
        store: S,
        clock: Arc<dyn Clock>,
        providers: Providers,
        mut setup: Setup,
    ) -> Service<S> {
        let end = setup.public_url.trim_end_matches('/').len();
        setup.public_url.truncate(end);
        Service {
            counts: Counts::new(setup.limits.clone()),
            ticked: AtomicI64::new(clock.now()),
            store,
            clock,
            providers,
            setup,
            rules: Box::new(NoRules),
            relay_heard: AtomicI64::new(i64::MIN),
        }
    }

    /// Looks at finished rounds with these.
    pub fn with_rules(mut self, rules: Box<dyn GameRules>) -> Service<S> {
        self.rules = rules;
        self
    }

    pub(crate) fn now(&self) -> i64 {
        self.clock.now()
    }

    /// Made the first time.
    pub(crate) fn id(&self) -> Result<String, Fail> {
        let new = secret::id("s_")?;
        self.store.transact(|rows| rows.fact("service_id", &new))
    }

    pub fn about(&self) -> Result<ServiceResponse, Fail> {
        let service_id = self.id()?;
        let mut features: Vec<String> = FEATURES.iter().map(|name| name.to_string()).collect();
        if self
            .providers
            .values()
            .any(|provider| provider.has_friends())
        {
            features.push("DiscoverFriends".into());
        }
        let known = [ProviderName::Steam, ProviderName::Discord];
        let sign_in = known
            .into_iter()
            .filter(|name| self.providers.contains_key(name));
        Ok(ServiceResponse {
            service_id,
            name: self.setup.name.clone(),
            contract: 1,
            features,
            sign_in: sign_in.collect(),
            regions: vec![Region {
                region: self.setup.region.clone(),
                relay: self.setup.relay.clone(),
            }],
            rules_url: self.setup.rules_url.clone(),
            contact: self.setup.contact.clone(),
        })
    }

    pub fn communities(&self) -> CommunitiesResponse {
        CommunitiesResponse {
            communities: self.setup.communities.clone(),
        }
    }

    pub(crate) fn relay_answers(&self, now: i64) -> Result<(), Fail> {
        let heard = self.relay_heard.load(Ordering::Relaxed);
        if now < heard.saturating_add(self.setup.timing.relay_silence_ms) {
            return Ok(());
        }
        Err(Fail::Told(ErrorBody {
            code: ErrorCode::Unavailable,
            reason: "relay_offline".into(),
            message: "the relay is not answering".into(),
            expected: None,
            retry_after_ms: Some(5000),
        }))
    }
}

/// The session behind a token.
pub(crate) fn session(rows: &dyn Rows, token: Option<&str>, now: i64) -> Result<Session, Fail> {
    let session = match token.filter(|token| token.starts_with(SESSION_PREFIX)) {
        Some(token) => rows.session(&secret::hash(token))?,
        None => None,
    };
    match session.filter(|session| now < session.expires_at) {
        Some(session) => Ok(session),
        None => told(
            ErrorCode::Unauthenticated,
            "session_invalid",
            "sign in first",
        ),
    }
}

/// From now until then, for an answer.
pub(crate) fn left(until: i64, now: i64) -> u64 {
    until.saturating_sub(now).max(0) as u64
}
