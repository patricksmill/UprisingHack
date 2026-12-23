//! A client of the service for tests: the contract over HTTP, and a browser
//! that signs in at the test providers.

use std::cell::RefCell;

use room_conformance::room::Connection;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use uprising_contract::QuickJoinResponse::Joined;
use uprising_contract::*;

/// One call as it went over the wire.
pub struct Exchange {
    pub method: &'static str,
    pub path: String,
    pub token: Option<String>,
    pub request: Value,
    pub status: u16,
    pub response: Value,
}

pub struct Client {
    url: String,
    agent: ureq::Agent,
    /// the root to trust at a relay with TLS
    root: Option<String>,
    pub log: RefCell<Vec<Exchange>>,
    /// addresses the browser was sent to
    pub visited: RefCell<Vec<String>>,
}

pub type Answer<T> = Result<T, ErrorBody>;

/// For a provider's page or a callback: where it sends the browser.
pub type Hop = Result<String, u16>;

pub fn agent(tls: ureq::tls::TlsConfig) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .proxy(None)
        .tls_config(tls)
        .build()
        .into()
}

/// The value of a parameter in a URL.
pub fn parameter(url: &str, name: &str) -> Option<String> {
    let query = url.split_once('?')?.1;
    let mut pairs = form_urlencoded::parse(query.as_bytes());
    let found = pairs.find(|(key, _)| key == name);
    found.map(|(_, value)| value.into_owned())
}

pub fn compatibility() -> Compatibility {
    Compatibility {
        protocol: 1,
        profile: "synthetic-usa-60".into(),
    }
}

impl Client {
    pub fn new(url: &str) -> Client {
        Client::with(url, agent(ureq::tls::TlsConfig::default()))
    }

    pub fn with(url: &str, agent: ureq::Agent) -> Client {
        Client {
            url: url.into(),
            agent,
            root: None,
            log: RefCell::default(),
            visited: RefCell::default(),
        }
    }

    /// With this root, in PEM, as the only one to trust.
    pub fn trusting(url: &str, root: &str) -> Client {
        let certificate = ureq::tls::Certificate::from_pem(root.as_bytes()).unwrap();
        let roots = ureq::tls::RootCerts::new_with_certs(&[certificate]);
        let tls = ureq::tls::TlsConfig::builder().root_certs(roots).build();
        Client {
            root: Some(root.into()),
            ..Client::with(url, agent(tls))
        }
    }

    /// Connects the way the client is to: the grant as the password.
    pub fn connect(&self, admission: &AdmissionResponse) -> Result<Connection, String> {
        let grant = &admission.grant;
        self.connect_as(&grant.relay, &grant.nickname, &grant.grant)
    }

    pub fn connect_as(
        &self,
        relay: &Endpoint,
        nickname: &str,
        password: &str,
    ) -> Result<Connection, String> {
        let address = match (relay.transport, &self.root) {
            (Transport::Tcp, _) => format!("{}:{}", relay.host, relay.port),
            (Transport::Tls, Some(root)) => crate::tunnel::to_relay(relay, root).to_string(),
            (Transport::Tls, None) => return Err("no root to trust the relay by".into()),
        };
        Connection::join(&address, nickname, password)
    }

    /// Whether there is a service at all.
    pub fn answers(&self) -> bool {
        let answer = self.agent.get(format!("{}/v1/service", self.url)).call();
        answer.is_ok_and(|answer| answer.status().is_success())
    }

    /// The room of a seat, none while the service doesn't answer.
    pub fn try_room(&self, seat: &Seat) -> Option<Room> {
        let request = self.agent.get(format!("{}/v1/seat/room", self.url));
        let token = format!("Bearer {}", seat.seat_token);
        let mut answer = request.header("Authorization", token).call().ok()?;
        let room: RoomResponse = answer.body_mut().read_json().ok()?;
        Some(room.room)
    }

    fn done<T: DeserializeOwned>(
        &self,
        (method, path, token): (&'static str, &str, Option<&str>),
        request: Value,
        answer: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Answer<T> {
        let mut answer = answer.unwrap_or_else(|error| panic!("{method} {path}: {error}"));
        let status = answer.status().as_u16();
        let response: Value = answer.body_mut().read_json().unwrap();
        self.log.borrow_mut().push(Exchange {
            method,
            path: path.into(),
            token: token.map(Into::into),
            request,
            status,
            response: response.clone(),
        });
        if status == 200 {
            return Ok(serde_json::from_value(response).unwrap());
        }
        let error: ErrorResponse = serde_json::from_value(response).unwrap();
        assert_eq!(status, error.error.code.status());
        Err(error.error)
    }

    pub fn post<T: DeserializeOwned>(
        &self,
        path: &str,
        token: Option<&str>,
        body: &impl Serialize,
    ) -> Answer<T> {
        let body = serde_json::to_value(body).unwrap();
        let mut request = self.agent.post(format!("{}{path}", self.url));
        if let Some(token) = token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        let answer = request.send_json(&body);
        self.done(("POST", path, token), body, answer)
    }

    pub fn get<T: DeserializeOwned>(&self, path: &str, token: Option<&str>) -> Answer<T> {
        let mut request = self.agent.get(format!("{}{path}", self.url));
        if let Some(token) = token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        self.done(("GET", path, token), Value::Null, request.call())
    }

    pub fn start(
        &self,
        provider: ProviderName,
        session: Option<&str>,
    ) -> Answer<StartSignInResponse> {
        let request = StartSignInRequest {
            provider,
            intent: match session {
                Some(_) => Intent::Link,
                None => Intent::SignIn,
            },
            return_port: 50000,
        };
        self.post("/v1/auth/start", session, &request)
    }

    /// Opens a URL as the browser and says where that leads.
    pub fn browse(&self, url: &str) -> Hop {
        self.visited.borrow_mut().push(url.into());
        let answer = self.agent.get(url).call().unwrap();
        let to = answer.headers().get("location");
        to.map(|to| to.to_str().unwrap().to_owned())
            .ok_or(answer.status().as_u16())
    }

    /// Signs in as a test account, or links it to the session's. `tamper` gets
    /// to change the provider's answer.
    pub fn sign_in_with(
        &self,
        provider: ProviderName,
        account: &str,
        session: Option<&str>,
        tamper: impl FnOnce(String) -> String,
    ) -> Result<FinishSignInResponse, String> {
        let why = |error: ErrorBody| error.reason;
        let started = self.start(provider, session).map_err(why)?;
        let page = format!("{}&account={account}", started.authorize_url);
        let callback = tamper(self.browse(&page).unwrap());
        let back = self
            .browse(&callback)
            .map_err(|status| format!("status {status}"))?;
        assert!(
            back.starts_with("http://127.0.0.1:50000/signed-in?"),
            "{back}"
        );
        self.visited.borrow_mut().push(back.clone());
        if let Some(error) = parameter(&back, "error") {
            return Err(error);
        }
        let request = FinishSignInRequest {
            flow_secret: started.flow_secret,
            code: parameter(&back, "code").unwrap(),
        };
        self.post("/v1/auth/finish", session, &request).map_err(why)
    }

    pub fn sign_in(&self, provider: ProviderName, account: &str) -> FinishSignInResponse {
        self.sign_in_with(provider, account, None, |callback| callback)
            .unwrap()
    }

    pub fn try_create(&self, session: &str, visibility: Visibility) -> Answer<CreateResponse> {
        let request = CreateRequest {
            name: "Synthetic Skyworld".into(),
            visibility,
            mode: Mode::LightVsDark,
            region: "us-east".into(),
            compatibility: compatibility(),
            capacity: 6,
            nickname: "Host".into(),
        };
        self.post("/v1/rooms", Some(session), &request)
    }

    /// Waits a little for a relay that only just started to show up.
    pub fn create(&self, session: &str, visibility: Visibility) -> CreateResponse {
        for _ in 0..50 {
            match self.try_create(session, visibility) {
                Err(error) if error.reason == "relay_offline" => {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                answer => return answer.unwrap_or_else(|error| panic!("{}", error.reason)),
            }
        }
        panic!("the relay never showed up")
    }

    pub fn invite(&self, host: &Seat, uses: u32) -> CreateInviteResponse {
        let request = CreateInviteRequest {
            uses,
            lasts_ms: 600_000,
        };
        self.post("/v1/seat/invites", Some(&host.seat_token), &request)
            .unwrap()
    }

    pub fn reserve(&self, target: Target, nickname: &str) -> Answer<ReserveResponse> {
        let request = ReserveRequest {
            target,
            nickname: nickname.into(),
            compatibility: compatibility(),
            request_id: format!("synthetic-request-{nickname:-<20}"),
            password: None,
        };
        self.post("/v1/reservations", None, &request)
    }

    /// Creates a room with the host's nickname and mode of choice.
    pub fn open(&self, session: &str, nickname: &str, visibility: Visibility) -> CreateResponse {
        let request = CreateRequest {
            name: format!("Room of {nickname}"),
            visibility,
            mode: Mode::FreeForAll,
            region: "us-east".into(),
            compatibility: compatibility(),
            capacity: 6,
            nickname: nickname.into(),
        };
        self.post("/v1/rooms", Some(session), &request).unwrap()
    }

    pub fn directory(&self, session: &str) -> Vec<Listing> {
        let request = DirectoryRequest {
            compatibility: compatibility(),
            mode: None,
            region: None,
        };
        let answer: Answer<DirectoryResponse> = self.post("/v1/directory", Some(session), &request);
        answer.unwrap().listings
    }

    pub fn quick_join(
        &self,
        session: &str,
        nickname: &str,
        friend_ids: &[String],
    ) -> QuickJoinResponse {
        let request = QuickJoinRequest {
            mode: Mode::FreeForAll,
            compatibility: compatibility(),
            nickname: nickname.into(),
            latencies: vec![Latency {
                region: "us-east".into(),
                latency_ms: 1,
            }],
            friend_ids: friend_ids.to_vec(),
            request_id: format!("synthetic-quick-join-{nickname:-<20}"),
        };
        self.post("/v1/quick-join", Some(session), &request)
            .unwrap()
    }

    pub fn must_quick_join(
        &self,
        session: &str,
        nickname: &str,
        friend_ids: &[String],
    ) -> GroupResponse {
        match self.quick_join(session, nickname, friend_ids) {
            Joined(joined) => *joined,
            QuickJoinResponse::Offer(_) => panic!("only an offer"),
        }
    }

    pub fn redeem(&self, code: &str, nickname: &str) -> Answer<ReserveResponse> {
        self.reserve(Target::InviteCode(code.into()), nickname)
    }

    /// What a connected member's client shows in Discord.
    pub fn party(&self, seat: &Seat, secret: Option<&str>) -> PartyResponse {
        let request = PartyRequest {
            secret: secret.map(Into::into),
        };
        self.post("/v1/seat/party", Some(&seat.seat_token), &request)
            .unwrap()
    }

    /// A grant, from `join` or `reconnect`.
    pub fn grant(&self, operation: &str, seat: &Seat) -> Answer<AdmissionResponse> {
        let path = format!("/v1/seat/{operation}");
        self.post(&path, Some(&seat.seat_token), &json!({}))
    }

    pub fn room(&self, seat: &Seat) -> Answer<RoomResponse> {
        self.get("/v1/seat/room", Some(&seat.seat_token))
    }

    pub fn leave(&self, seat: &Seat) -> Answer<Done> {
        self.post("/v1/seat/leave", Some(&seat.seat_token), &json!({}))
    }
}
