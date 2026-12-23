//! What every part of the service shares: the clock, the durations, errors and
//! who is asking.

use std::fmt::Display;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use uprising_contract::{Endpoint, ErrorBody, ErrorCode, SESSION_PREFIX};

use crate::providers::Providers;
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
        ];
        // a year, so adding them to the time can't overflow
        if all.iter().all(|time| (1..=31_536_000_000).contains(time)) {
            return Ok(());
        }
        Err("timing: every duration takes 1 ms to a year".into())
    }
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
    pub(crate) timing: Timing,
    pub(crate) providers: Providers,
    /// where browsers reach the service, no slash at the end
    pub(crate) public_url: String,
    pub(crate) region: String,
    pub(crate) relay: Endpoint,
    /// when the relay last said something
    pub(crate) relay_heard: AtomicI64,
}

impl<S: Store> Service<S> {
    pub fn new(
        store: S,
        clock: Arc<dyn Clock>,
        timing: Timing,
        providers: Providers,
        public_url: &str,
        region: &str,
        relay: Endpoint,
    ) -> Service<S> {
        Service {
            store,
            clock,
            timing,
            providers,
            public_url: public_url.trim_end_matches('/').into(),
            region: region.into(),
            relay,
            relay_heard: AtomicI64::new(i64::MIN),
        }
    }

    pub(crate) fn relay_answers(&self, now: i64) -> Result<(), Fail> {
        let heard = self.relay_heard.load(Ordering::Relaxed);
        if now < heard.saturating_add(self.timing.relay_silence_ms) {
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
