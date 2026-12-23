//! Private sessions with everything running: over HTTP, with the real relay
//! and the game's own client.

mod common;

use std::collections::BTreeSet;

use common::World;
use serde_json::{json, Value};
use uprising_contract::*;
use uprising_local::client::{parameter, Client};
use uprising_local::walkthrough::{self, connect, enter, eventually};
use uprising_local::Running;

/// Every answer against the schema of its operation.
fn check(client: &Client) -> BTreeSet<String> {
    let contract = concat!(env!("CARGO_MANIFEST_DIR"), "/../contract/v1");
    let load = |path: std::path::PathBuf| -> Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    };
    let schema = load(format!("{contract}/schema.json").into());
    let fixtures: Vec<Value> = std::fs::read_dir(format!("{contract}/fixtures"))
        .unwrap()
        .map(|file| load(file.unwrap().path()))
        .collect();
    let mut seen = BTreeSet::new();
    for exchange in client.log.borrow().iter() {
        let (method, path) = (exchange.method, exchange.path.as_str());
        let operation = fixtures
            .iter()
            .find(|fixture| fixture["method"] == method && fixture["path"] == path)
            .unwrap_or_else(|| panic!("{method} {path} is not in the contract"));
        let operation = operation["operation"].as_str().unwrap();
        let definition = match exchange.status {
            200 => format!("{operation}Response"),
            _ => "Error".into(),
        };
        assert!(!schema["$defs"][&definition].is_null(), "{definition}");
        let wanted = json!({ "$ref": format!("#/$defs/{definition}"), "$defs": schema["$defs"] });
        let validator = jsonschema::validator_for(&wanted).unwrap();
        if let Err(problem) = validator.validate(&exchange.response) {
            panic!("{operation}: {problem}");
        }
        if exchange.status == 200 {
            seen.insert(operation.to_owned());
        }
    }
    seen
}

/// Every secret that went over the wire or into a file.
fn secrets(world: &World) -> BTreeSet<String> {
    fn collect(value: &Value, found: &mut BTreeSet<String>) {
        const SECRET: [&str; 6] = [
            "session_token",
            "seat_token",
            "grant",
            "flow_secret",
            "code",
            "invite_code",
        ];
        match value {
            Value::Object(fields) => {
                for (name, value) in fields {
                    match value {
                        Value::String(text) if SECRET.contains(&name.as_str()) => {
                            found.insert(text.clone());
                        }
                        value => collect(value, found),
                    }
                }
            }
            Value::Array(values) => values.iter().for_each(|value| collect(value, found)),
            _ => {}
        }
    }
    let mut found = BTreeSet::new();
    for exchange in world.client.log.borrow().iter() {
        collect(&exchange.request, &mut found);
        if exchange.status == 200 {
            collect(&exchange.response, &mut found);
        }
        found.extend(exchange.token.clone());
    }
    for url in world.client.visited.borrow().iter() {
        for name in ["state", "code", "openid.sig"] {
            found.extend(parameter(url, name));
        }
    }
    found.insert(std::fs::read_to_string(world.data().join("relay.key")).unwrap());
    found.insert(uprising_test_providers::DISCORD_CLIENT_SECRET.into());
    found
}

#[test]
fn a_session_from_start_to_end_keeps_the_contract_and_its_secrets() {
    let (world, program) = World::program("session");
    walkthrough::run(&world.client, |_| {});

    // the operations the walkthrough has no use for
    let client = &world.client;
    let session = client.sign_in(ProviderName::Discord, "1").session_token;
    let host = client.create(&session, Visibility::Public).seat;
    let _: ListResponse = client.get("/v1/rooms", Some(&session)).unwrap();
    let _: AccountResponse = client.get("/v1/account", Some(&session)).unwrap();
    let linked = client.sign_in_with(ProviderName::Steam, "1", Some(&session), |same| same);
    let session = linked.unwrap().session_token;
    let unlink = UnlinkRequest {
        provider: ProviderName::Steam,
    };
    let _: AccountResponse = client
        .post("/v1/account/unlink", Some(&session), &unlink)
        .unwrap();
    client.leave(&host).unwrap();
    let private = client.create(&session, Visibility::Invite).seat;
    let code = client.invite(&private, 2).code;
    let ask = json!({ "code": code });
    let _: ResolveInviteResponse = client.post("/v1/invites/resolve", None, &ask).unwrap();
    let guests = ["A", "B"].map(|name| client.redeem(&code, name).unwrap().seat);
    let _host = enter(client, "join", &private);
    let _guest = enter(client, "join", &guests[0]);
    let token = Some(private.seat_token.as_str());
    let player = |seat: &Seat| json!({ "player_id": seat.player_id });
    let _: RoomResponse = client
        .post("/v1/seat/remove", token, &player(&guests[1]))
        .unwrap();
    let _: RoomResponse = client
        .post("/v1/seat/host", token, &player(&guests[0]))
        .unwrap();
    let error = client
        .get::<Value>("/v1/seat/room", Some("kiut_made-up"))
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::Unauthenticated);

    let seen = check(client);
    assert_eq!(seen.len(), 17, "every operation was used: {seen:?}");

    let secrets = secrets(&world);
    assert!(secrets.len() > 30);
    let grant = client.grant("reconnect", &private).unwrap().grant;
    drop(std::net::TcpStream::connect((
        grant.relay.host.as_str(),
        grant.relay.port,
    )));
    program.prints("ended without a Hello");
    let log = program.stop();
    assert!(log.contains("DEBUG"), "at its finest");
    // it writes out bytes, where a search for a secret finds nothing
    assert!(!log.contains("ureq"), "not what the HTTP client does");
    let mut stored = Vec::new();
    for file in std::fs::read_dir(world.data()).unwrap() {
        let path = file.unwrap().path();
        if path.file_name().unwrap() != "relay.key" {
            stored.extend(std::fs::read(path).unwrap());
        }
    }
    assert!(stored.len() > 4096);
    let mut leaks = Vec::new();
    for secret in &secrets {
        for line in log.lines().filter(|line| line.contains(secret.as_str())) {
            leaks.push(format!(
                "logged: {}",
                line.replace(secret.as_str(), "SECRET")
            ));
        }
        if stored
            .windows(secret.len())
            .any(|bytes| bytes == secret.as_bytes())
        {
            leaks.push(format!("stored: {}", &secret[..5]));
        }
    }
    assert!(leaks.is_empty(), "{leaks:#?}");
}

#[test]
fn a_session_outlives_the_service_being_away() {
    let mut world = World::new("outage");
    let session = world.client.sign_in(ProviderName::Steam, "0").session_token;
    let host = world.client.create(&session, Visibility::Invite).seat;
    let code = world.client.invite(&host, 5).code;
    let guest = world.client.redeem(&code, "Guest").unwrap().seat;
    let host_link = enter(&world.client, "join", &host);
    let guest_link = enter(&world.client, "join", &guest);
    let unused = world.client.grant("reconnect", &guest).unwrap();

    let Running {
        relay,
        service,
        providers,
    } = world.running.take().unwrap();
    drop(service);
    let refused = connect(&unused).err().unwrap();
    assert!(refused.contains("not answering, try again"), "{refused}");
    let (from, to) = (host_link.link(), guest_link.link());
    from.send(guest_link.mac(), b"still here".to_vec());
    eventually("a packet", || !to.receive().is_empty());

    let service = world.restart();
    // the same seats, the same grant, and nobody was thrown out
    let guest_link = connect(&unused).unwrap();
    let after = world.client.redeem(&code, "Later").unwrap().seat;
    // the relay's word that it is there comes with its next sync
    eventually("a new grant", || world.client.grant("join", &after).is_ok());
    std::thread::sleep(std::time::Duration::from_secs(2));
    assert!(host_link.open() && guest_link.open());
    let room = world.client.room(&host).unwrap().room;
    assert_eq!(room.summary.humans, 3);
    assert_eq!(room.summary.host_id, Some(host.player_id));
    drop((relay, service, providers));
}

#[test]
fn what_is_not_in_the_contract_is_refused() {
    let world = World::new("refused");
    let agent = uprising_local::client::agent(Default::default());
    let status = |request: ureq::RequestBuilder<ureq::typestate::WithBody>, body: &str| {
        let mut answer = request.send(body).unwrap();
        let body: Value = answer.body_mut().read_json().unwrap();
        (
            answer.status().as_u16(),
            body["error"]["reason"].as_str().unwrap().to_owned(),
        )
    };
    let post = |path: &str| agent.post(format!("{}{path}", world.url));
    let extra = r#"{"code":"0000-0000-0000","admin":true}"#;
    let is = |status, reason: &str| (status, reason.to_owned());
    assert_eq!(status(post("/v1/invites/resolve"), extra), is(400, "body"));
    assert_eq!(
        status(post("/v1/invites/resolve"), "not json"),
        is(400, "body")
    );
    assert_eq!(status(post("/v1/nothing"), "{}"), is(404, "path"));
    // what the relay asks is only for the relay
    let body = r#"{"connection":"c","grant":"kiug_x"}"#;
    for key in ["", "Bearer ", "Bearer kiuk_made-up"] {
        let request = post("/relay/v1/admit").header("Authorization", key);
        assert_eq!(status(request, body), is(401, "relay_key"));
    }
    let huge = "x".repeat(100_000);
    let answer = post("/v1/invites/resolve").send(&huge);
    assert!(answer.map_or(true, |answer| answer.status() == 413));
}
