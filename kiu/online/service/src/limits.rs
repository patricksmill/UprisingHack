//! Who may do how much. An address is a whole home or school, so what it gets is
//! many times what a person gets, and six players behind one never notice.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Mutex, PoisonError};

use serde::Deserialize;
use uprising_contract::{ErrorBody, ErrorCode, SEAT_PREFIX, SESSION_PREFIX};
use uprising_relay::limits::{neighbourhood, Buckets, Rate};

use crate::secret;
use crate::service::{Fail, Service};
use crate::store::Store;

/// keys to keep count of for each limit
const MOST_KEYS: usize = 100_000;

/// What is counted. The name of one is the reason a client gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Act {
    /// every request
    Requests,
    SignIn,
    CreateRoom,
    /// reserving seats, however
    Reserve,
    /// asking for grants
    Join,
    Search,
    /// only wrong codes and passwords
    Guesses,
    Invite,
    FriendRequests,
    DiscoverFriends,
    Reports,
    /// uses of one invitation code, whoever has it
    Code,
}

const ACTS: [(Act, &str); 12] = [
    (Act::Requests, "requests"),
    (Act::SignIn, "sign_in"),
    (Act::CreateRoom, "create_room"),
    (Act::Reserve, "reserve"),
    (Act::Join, "join"),
    (Act::Search, "search"),
    (Act::Guesses, "guesses"),
    (Act::Invite, "invite"),
    (Act::FriendRequests, "friend_requests"),
    (Act::DiscoverFriends, "discover_friends"),
    (Act::Reports, "reports"),
    (Act::Code, "code"),
];

impl Act {
    pub fn name(self) -> &'static str {
        let mut acts = ACTS.iter();
        acts.find(|(act, _)| *act == self).map_or("", |it| it.1)
    }
}

/// For one address, and for one account or seat.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Both {
    pub address: Rate,
    pub person: Rate,
}

const fn both(address: (u32, u32), person: (u32, u32)) -> Both {
    Both {
        address: Rate::new(address.0, address.1),
        person: Rate::new(person.0, person.1),
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    pub requests: Both,
    pub sign_in: Both,
    pub create_room: Both,
    pub reserve: Both,
    pub join: Both,
    pub search: Both,
    pub guesses: Both,
    pub invite: Both,
    pub friend_requests: Both,
    pub discover_friends: Both,
    pub reports: Both,
    /// one invitation code
    pub code: Rate,
    /// asking Steam for friends, of all players together: it allows 100,000 a day
    pub friends_lists: Rate,
    /// open connections
    pub connections: usize,
    pub connections_per_address: usize,
    /// requests being worked on
    pub working_on: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        const SECOND: u32 = 1000;
        const MINUTE: u32 = 60 * SECOND;
        Limits {
            requests: both((400, 20), (100, 100)),
            sign_in: both((40, 10 * SECOND), (10, 30 * SECOND)),
            create_room: both((40, 5 * SECOND), (10, 30 * SECOND)),
            reserve: both((90, SECOND), (20, 5 * SECOND)),
            join: both((90, SECOND), (20, 2 * SECOND)),
            search: both((120, 500), (30, 2 * SECOND)),
            guesses: both((30, 10 * SECOND), (10, 30 * SECOND)),
            invite: both((90, 2 * SECOND), (30, 5 * SECOND)),
            friend_requests: both((60, 30 * SECOND), (20, MINUTE)),
            discover_friends: both((40, 30 * SECOND), (10, 2 * MINUTE)),
            reports: both((40, 30 * SECOND), (10, MINUTE)),
            code: Rate::new(60, SECOND),
            friends_lists: Rate::new(1000, SECOND),
            connections: 2048,
            connections_per_address: 128,
            working_on: 256,
        }
    }
}

impl Limits {
    fn both(&self, act: Act) -> Both {
        match act {
            Act::Requests => self.requests,
            Act::SignIn => self.sign_in,
            Act::CreateRoom => self.create_room,
            Act::Reserve => self.reserve,
            Act::Join => self.join,
            Act::Search => self.search,
            Act::Guesses => self.guesses,
            Act::Invite => self.invite,
            Act::FriendRequests => self.friend_requests,
            Act::DiscoverFriends => self.discover_friends,
            Act::Reports => self.reports,
            Act::Code => Both {
                address: self.code,
                person: self.code,
            },
        }
    }

    pub fn check(&self) -> Result<(), String> {
        let rates = ACTS.iter().flat_map(|(act, _)| {
            let both = self.both(*act);
            [both.address, both.person]
        });
        let counts = [
            self.connections,
            self.connections_per_address,
            self.working_on,
        ];
        if rates
            .chain([self.friends_lists])
            .all(|rate| rate.is_valid())
            && !counts.contains(&0)
        {
            return Ok(());
        }
        Err("limits: nothing takes 0".into())
    }
}

/// Who a count is of.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Key {
    Address(IpAddr),
    /// an account's ID, or the hash of a guest's seat token
    Person(String),
    Code(String),
    Everybody,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Address,
    Person,
    Code,
    Everybody,
}

/// How far everybody is, kept in memory only.
pub(crate) struct Counts {
    limits: Limits,
    buckets: Mutex<HashMap<(Act, Kind), Buckets<Key>>>,
    limited: Mutex<HashMap<Act, u64>>,
}

/// What a request was counted as, to take back what turns out not to count.
#[must_use]
pub struct Counted(Vec<(Act, Key)>);

fn limited(act: Act, wait: u64) -> Fail {
    Fail::Told(ErrorBody {
        code: ErrorCode::RateLimited,
        reason: act.name().into(),
        message: "that was too much at once, try again in a moment".into(),
        expected: None,
        retry_after_ms: Some(wait),
    })
}

impl Counts {
    pub fn new(limits: Limits) -> Counts {
        Counts {
            limits,
            buckets: Mutex::default(),
            limited: Mutex::default(),
        }
    }

    fn with<T>(&self, act: Act, key: &Key, work: impl FnOnce(&mut Buckets<Key>) -> T) -> T {
        let (kind, rate) = match key {
            Key::Address(_) => (Kind::Address, self.limits.both(act).address),
            Key::Person(_) => (Kind::Person, self.limits.both(act).person),
            Key::Code(_) => (Kind::Code, self.limits.code),
            Key::Everybody => (Kind::Everybody, self.limits.friends_lists),
        };
        let mut buckets = self.buckets.lock().unwrap_or_else(PoisonError::into_inner);
        let buckets = buckets
            .entry((act, kind))
            .or_insert_with(|| Buckets::new(rate, MOST_KEYS));
        work(buckets)
    }

    fn take(&self, act: Act, key: &Key, now: i64) -> Result<(), Fail> {
        let taken = self.with(act, key, |buckets| buckets.take(key, 1, now));
        taken.map_err(|wait| {
            let mut limited = self.limited.lock().unwrap_or_else(PoisonError::into_inner);
            *limited.entry(act).or_default() += 1;
            self::limited(act, wait)
        })
    }

    /// All of them or none.
    fn take_all(&self, acts: &[Act], key: &Key, now: i64) -> Result<Vec<(Act, Key)>, Fail> {
        let mut taken = Vec::new();
        for act in acts {
            if let Err(fail) = self.take(*act, key, now) {
                self.give_back(&taken, now);
                return Err(fail);
            }
            taken.push((*act, key.clone()));
        }
        Ok(taken)
    }

    fn give_back(&self, taken: &[(Act, Key)], now: i64) {
        for (act, key) in taken {
            self.with(*act, key, |buckets| buckets.give_back(key, 1, now));
        }
    }

    /// How often each was reached.
    pub fn reached(&self) -> Vec<(String, f64)> {
        let limited = self.limited.lock().unwrap_or_else(PoisonError::into_inner);
        let count = |act| limited.get(act).copied().unwrap_or_default() as f64;
        ACTS.iter()
            .map(|(act, name)| ((*name).to_owned(), count(act)))
            .collect()
    }
}

/// What a request counts as, besides a request.
fn acts(method: &str, path: &str) -> &'static [Act] {
    match (method, path) {
        ("POST", "/v1/auth/start") => &[Act::SignIn],
        ("POST", "/v1/rooms") => &[Act::CreateRoom],
        ("GET", "/v1/rooms") | (_, "/v1/directory") => &[Act::Search],
        (_, "/v1/invites/resolve" | "/v1/parties/resolve") => &[Act::Guesses],
        (_, "/v1/reservations" | "/v1/reservations/group") => &[Act::Reserve, Act::Guesses],
        (_, "/v1/quick-join") => &[Act::Reserve],
        (_, "/v1/seat/join" | "/v1/seat/reconnect") => &[Act::Join],
        ("POST", "/v1/seat/invites") => &[Act::Invite],
        (_, "/v1/seat/party" | "/v1/seat/invites/rotate" | "/v1/seat/invite-friend") => {
            &[Act::Invite]
        }
        (_, "/v1/friends/request") => &[Act::FriendRequests, Act::Guesses],
        (_, "/v1/friends/discover") => &[Act::DiscoverFriends],
        (_, "/v1/reports" | "/v1/account/appeal") => &[Act::Reports],
        _ => &[],
    }
}

/// Whether an answer says that a code or password was wrong.
fn is_wrong_guess(reason: Option<&str>) -> bool {
    matches!(
        reason,
        Some("invite" | "friend_code" | "password_wrong" | "party")
    )
}

impl<S: Store> Service<S> {
    /// Counts a request before anything is done for it.
    pub fn count(
        &self,
        method: &str,
        path: &str,
        address: IpAddr,
        token: Option<&str>,
    ) -> Result<Counted, Fail> {
        let mut all = vec![Act::Requests];
        all.extend(acts(method, path));
        let now = self.clock.now();
        // the address first, it costs no look at the database
        let mut taken = self
            .counts
            .take_all(&all, &Key::Address(neighbourhood(address)), now)?;
        let person = match self.somebody(token) {
            Ok(None) => Ok(Vec::new()),
            Ok(Some(person)) => self.counts.take_all(&all, &Key::Person(person), now),
            Err(fail) => Err(fail),
        };
        match person {
            Ok(more) => taken.extend(more),
            Err(fail) => {
                // the request itself still counts against the address
                self.counts.give_back(&taken[1..], now);
                return Err(fail);
            }
        }
        Ok(Counted(taken))
    }

    /// After the answer: only wrong guesses count as guesses.
    pub fn counted(&self, counted: Counted, reason: Option<&str>) {
        if !is_wrong_guess(reason) {
            let mut taken = counted.0;
            taken.retain(|(act, _)| *act == Act::Guesses);
            self.counts.give_back(&taken, self.clock.now());
        }
    }

    /// Whose token it is, none if nobody's: made-up ones get no count of their own.
    fn somebody(&self, token: Option<&str>) -> Result<Option<String>, Fail> {
        let Some(token) = token else {
            return Ok(None);
        };
        let hash = secret::hash(token);
        if token.starts_with(SESSION_PREFIX) {
            let session = self.store.transact(|rows| rows.session(&hash))?;
            return Ok(session.map(|session| session.account_id));
        }
        if token.starts_with(SEAT_PREFIX) {
            let seat = self.store.transact(|rows| rows.seat_by_token(&hash))?;
            return Ok(seat.map(|_| hash));
        }
        Ok(None)
    }

    pub(crate) fn count_code(&self, code_hash: &str) -> Result<(), Fail> {
        let key = Key::Code(code_hash.into());
        self.counts.take(Act::Code, &key, self.clock.now())
    }

    pub(crate) fn count_friends_list(&self) -> Result<(), Fail> {
        let now = self.clock.now();
        self.counts.take(Act::DiscoverFriends, &Key::Everybody, now)
    }
}
