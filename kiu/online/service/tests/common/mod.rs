//! A service with a clock the test moves.
#![allow(dead_code)] // no program uses all of it

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use uprising_contract::*;
use uprising_relay::authority::{AdmitRequest, Admitted, SyncRequest};
use uprising_service::providers::{Attempt, Proof, Provider, Providers, Query, Rejected};
use uprising_service::rules::{GameRules, NoRules};
use uprising_service::sqlite::Sqlite;
use uprising_service::{Clock, Fail, Retention, Service, Setup, Timing};

pub const SECOND: i64 = 1000;
pub const MINUTE: i64 = 60 * SECOND;
pub const HOUR: i64 = 60 * MINUTE;

pub struct Hand(AtomicI64);

impl Clock for Hand {
    fn now(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}

impl Hand {
    pub fn pass(&self, time: i64) {
        self.0.fetch_add(time, Ordering::SeqCst);
    }
}

/// Vouches for whoever the query names.
struct Trusting;

impl Provider for Trusting {
    fn authorize_url(&self, attempt: &Attempt) -> String {
        format!("test:{}", attempt.state)
    }

    fn verify(&self, _: &Attempt, query: &Query, _: i64) -> Result<Proof, Rejected> {
        let field = |name| {
            let found = query.iter().find(|(key, _)| key == name);
            found.map(|(_, value)| value.clone())
        };
        Ok(Proof {
            subject: field("subject").ok_or(Rejected::Cancelled)?,
            display_name: None,
            avatar_url: None,
            nonce: field("nonce"),
        })
    }
}

pub struct World {
    pub service: Arc<Service<Sqlite>>,
    pub clock: Arc<Hand>,
    /// the relay's connections, for `pass`
    pub online: Mutex<Vec<String>>,
}

/// Somebody signed in.
#[derive(Clone)]
pub struct Person {
    pub session: String,
    pub id: String,
    pub code: String,
    pub name: String,
}

impl Person {
    pub fn token(&self) -> Option<&str> {
        Some(&self.session)
    }
}

pub fn token(seat: &Seat) -> Option<&str> {
    Some(&seat.seat_token)
}

pub fn compatibility() -> Compatibility {
    Compatibility {
        protocol: 1,
        profile: "synthetic-usa-60".into(),
    }
}

/// Which error it was, as `code/reason`.
pub fn why<T>(result: Result<T, Fail>) -> String {
    match result {
        Ok(_) => "nothing wrong".into(),
        Err(Fail::Told(error)) => {
            let code = serde_json::to_value(error.code).unwrap();
            format!("{}/{}", code.as_str().unwrap(), error.reason)
        }
        Err(Fail::Broken(why)) => panic!("broken: {why}"),
    }
}

impl World {
    pub fn new() -> World {
        World::on(Sqlite::in_memory().unwrap())
    }

    pub fn on(store: Sqlite) -> World {
        let clock = Arc::new(Hand(AtomicI64::new(1_800_000_000_000)));
        World::at(store, clock)
    }

    pub fn at(store: Sqlite, clock: Arc<Hand>) -> World {
        World::with(store, clock, Box::new(NoRules), |_| {})
    }

    pub fn with(
        store: Sqlite,
        clock: Arc<Hand>,
        rules: Box<dyn GameRules>,
        change: impl FnOnce(&mut Setup),
    ) -> World {
        let mut providers = Providers::new();
        for name in [ProviderName::Steam, ProviderName::Discord] {
            providers.insert(name, Box::new(Trusting));
        }
        let relay = Endpoint {
            transport: Transport::Tcp,
            host: "127.0.0.1".into(),
            port: 24903,
            server_name: None,
        };
        let mut setup = Setup {
            name: "Synthetic community".into(),
            timing: Timing::default(),
            retention: Retention::default(),
            limits: Default::default(),
            public_url: "http://127.0.0.1:24910".into(),
            region: "us-east".into(),
            relay,
            vanilla: vec![compatibility()],
            communities: Vec::new(),
            rules_url: None,
            contact: None,
        };
        change(&mut setup);
        let service = Service::new(store, clock.clone(), providers, setup).with_rules(rules);
        let service = Arc::new(service);
        let world = World {
            service,
            clock,
            online: Mutex::default(),
        };
        world.sync(&[]);
        world
    }

    /// The relay's list, and what it has to close.
    pub fn sync(&self, connections: &[&str]) -> Vec<String> {
        let connections = connections.iter().map(|name| name.to_string()).collect();
        self.service
            .sync(&SyncRequest { connections })
            .unwrap()
            .close
    }

    pub fn start(&self, provider: ProviderName, session: Option<&str>) -> (String, String) {
        let intent = match session {
            Some(_) => Intent::Link,
            None => Intent::SignIn,
        };
        let request = StartSignInRequest {
            provider,
            intent,
            return_port: 50000,
        };
        let started = self.service.start_sign_in(session, &request).unwrap();
        let state = started.authorize_url.strip_prefix("test:").unwrap();
        (state.to_owned(), started.flow_secret)
    }

    /// Goes thru the provider as `subject`. The code for the client.
    pub fn prove(&self, provider: ProviderName, state: &str, subject: &str) -> String {
        let query = [("state", state), ("subject", subject)].map(|(k, v)| (k.into(), v.into()));
        let returned = self.service.callback(provider, &query).unwrap();
        let text = format!("{returned:?}");
        text.split('"')
            .nth(1)
            .unwrap_or_else(|| panic!("no code in {text}"))
            .to_owned()
    }

    pub fn sign_in(&self, provider: ProviderName, subject: &str) -> FinishSignInResponse {
        let (state, flow_secret) = self.start(provider, None);
        let code = self.prove(provider, &state, subject);
        let request = FinishSignInRequest { flow_secret, code };
        self.service.finish_sign_in(None, &request).unwrap()
    }

    pub fn link(
        &self,
        provider: ProviderName,
        subject: &str,
        session: &str,
    ) -> Result<FinishSignInResponse, Fail> {
        let (state, flow_secret) = self.start(provider, Some(session));
        let code = self.prove(provider, &state, subject);
        let request = FinishSignInRequest { flow_secret, code };
        self.service.finish_sign_in(Some(session), &request)
    }

    /// A room with its host's seat, not yet connected.
    pub fn create(&self, visibility: Visibility, capacity: u32) -> CreateResponse {
        let session = self.sign_in(ProviderName::Steam, "host").session_token;
        let request = CreateRequest {
            name: "Synthetic Skyworld".into(),
            visibility,
            mode: Mode::LightVsDark,
            region: "us-east".into(),
            compatibility: compatibility(),
            capacity,
            nickname: "Host".into(),
        };
        self.service.create(Some(&session), &request).unwrap()
    }

    pub fn invite(&self, host: &Seat, uses: u32) -> CreateInviteResponse {
        let request = CreateInviteRequest {
            uses,
            lasts_ms: HOUR as u64,
        };
        let token = Some(host.seat_token.as_str());
        self.service.create_invite(token, &request).unwrap()
    }

    pub fn reserve(&self, code: &str, nickname: &str) -> Result<ReserveResponse, Fail> {
        self.reserve_as(None, Target::InviteCode(code.into()), nickname)
    }

    pub fn reserve_as(
        &self,
        session: Option<&str>,
        target: Target,
        nickname: &str,
    ) -> Result<ReserveResponse, Fail> {
        let request = ReserveRequest {
            target,
            nickname: nickname.into(),
            compatibility: compatibility(),
            request_id: format!("synthetic-request-{nickname:-<20}"),
            password: None,
        };
        self.service.reserve(session, &request)
    }

    pub fn grant(&self, seat: &Seat) -> Result<String, Fail> {
        let admission = self
            .service
            .admission(Some(&seat.seat_token), &JoinRequest::default())?;
        Ok(admission.grant.grant)
    }

    pub fn admit(&self, connection: &str, grant: &str) -> Option<Admitted> {
        let (connection, grant) = (connection.into(), grant.into());
        self.service
            .admit(&AdmitRequest { connection, grant })
            .unwrap()
    }

    /// Joins and connects as `connection`.
    pub fn connect(&self, seat: &Seat, connection: &str) -> Admitted {
        let admitted = self.admit(connection, &self.grant(seat).unwrap()).unwrap();
        self.online.lock().unwrap().push(connection.into());
        admitted
    }

    /// Time passes with the relay still there, in steps it isn't missed in.
    pub fn pass(&self, mut time: i64) {
        while time > 0 {
            let step = time.min(4 * SECOND);
            self.clock.pass(step);
            time -= step;
            let mut online = self.online.lock().unwrap();
            let names: Vec<&str> = online.iter().map(String::as_str).collect();
            let close = self.sync(&names);
            online.retain(|name| !close.contains(name));
            self.service.tick().unwrap();
        }
    }

    pub fn person(&self, name: &str) -> Person {
        let signed_in = self.sign_in(ProviderName::Steam, name);
        Person {
            session: signed_in.session_token,
            id: signed_in.account.account_id,
            code: signed_in.account.profile.unwrap().friend_code,
            name: name.into(),
        }
    }

    pub fn befriend(&self, one: &Person, other: &Person) {
        for (from, to) in [(one, other), (other, one)] {
            let friend_code = to.code.clone();
            let request = RequestFriendRequest { friend_code };
            self.service.request_friend(from.token(), &request).unwrap();
        }
    }

    /// Blocks somebody who is in a room with them.
    pub fn block_player(&self, who: &Person, player_id: &str) -> Blocked {
        let request = BlockRequest::PlayerId(player_id.into());
        self.service.block(who.token(), &request).unwrap()
    }

    /// Blocks by a friendship made for it, which that ends again.
    pub fn block(&self, who: &Person, other: &Person) -> Blocked {
        self.befriend(who, other);
        let request = BlockRequest::FriendId(other.id.clone());
        self.service.block(who.token(), &request).unwrap()
    }

    pub fn try_open(
        &self,
        host: &Person,
        visibility: Visibility,
        mode: Mode,
        capacity: u32,
    ) -> Result<CreateResponse, Fail> {
        let request = CreateRequest {
            name: format!("Room of {}", host.name),
            visibility,
            mode,
            region: "us-east".into(),
            compatibility: compatibility(),
            capacity,
            nickname: host.name.clone(),
        };
        self.service.create(host.token(), &request)
    }

    /// A room with its host connected. The room's ID and the host's seat.
    pub fn open(&self, host: &Person, visibility: Visibility, capacity: u32) -> (String, Seat) {
        let room = self
            .try_open(host, visibility, Mode::LightVsDark, capacity)
            .unwrap();
        self.connect(&room.seat, &format!("c-{}", room.seat.player_id));
        (room.room.summary.room_id, room.seat)
    }

    pub fn enter(&self, who: &Person, room_id: &str) -> Result<ReserveResponse, Fail> {
        self.reserve_as(who.token(), Target::RoomId(room_id.into()), &who.name)
    }

    /// Enters and connects.
    pub fn sit(&self, who: &Person, room_id: &str) -> Seat {
        let seat = self.enter(who, room_id).unwrap().seat;
        self.connect(&seat, &format!("c-{}", seat.player_id));
        seat
    }

    pub fn directory(&self, who: &Person) -> Vec<Listing> {
        let request = DirectoryRequest {
            compatibility: compatibility(),
            mode: None,
            region: None,
        };
        let found = self.service.directory(who.token(), &request);
        found.unwrap().listings
    }

    pub fn quick_join(&self, who: &Person, friends: &[&Person]) -> Result<QuickJoinResponse, Fail> {
        let request = QuickJoinRequest {
            mode: Mode::LightVsDark,
            compatibility: compatibility(),
            nickname: who.name.clone(),
            latencies: Vec::new(),
            friend_ids: friends.iter().map(|it| it.id.clone()).collect(),
            request_id: format!("synthetic-quick-join-{:-<20}", who.name),
        };
        self.service.quick_join(who.token(), &request)
    }

    pub fn room(&self, seat: &Seat) -> Room {
        self.service.seat_room(Some(&seat.seat_token)).unwrap().room
    }

    /// Runs `work` on `count` threads that start together.
    pub fn race<T: Send>(count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
        let start = std::sync::Barrier::new(count);
        std::thread::scope(|scope| {
            let threads: Vec<_> = (0..count)
                .map(|at| {
                    let (start, work) = (&start, &work);
                    scope.spawn(move || {
                        start.wait();
                        work(at)
                    })
                })
                .collect();
            threads
                .into_iter()
                .map(|thread| thread.join().unwrap())
                .collect()
        })
    }
}
