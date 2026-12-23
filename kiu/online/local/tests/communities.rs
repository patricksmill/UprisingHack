//! Two services side by side, each with its own data, accounts and relay, and
//! what finding friends does with a real answer.

mod common;

use common::World;
use serde_json::{json, Value};
use uprising_contract::ProviderName::{Discord, Steam};
use uprising_contract::*;
use uprising_local::client::Client;
use uprising_local::walkthrough::{self, enter};

#[test]
fn two_communities_share_nothing_and_one_goes_on_without_the_other() {
    let mut one = World::new("community-one");
    let two = World::new("community-two");
    let about = |client: &Client| -> ServiceResponse { client.get("/v1/service", None).unwrap() };
    let (first, second) = (about(&one.client), about(&two.client));
    assert_ne!(first.service_id, second.service_id);
    assert_ne!(first.regions[0].relay, second.regions[0].relay);

    // the same person at the provider, a different account at each
    let here = one.client.sign_in(Steam, "0");
    let there = two.client.sign_in(Steam, "0");
    assert_ne!(here.account.account_id, there.account.account_id);
    let codes = [&here, &there].map(|it| it.account.profile.clone().unwrap().friend_code);
    assert_ne!(codes[0], codes[1]);
    let (here, there) = (here.session_token, there.session_token);
    let foreign = two.client.get::<Value>("/v1/account", Some(&here));
    assert_eq!(foreign.unwrap_err().reason, "session_invalid");
    let request = json!({ "friend_code": codes[0] });
    let foreign = two
        .client
        .post::<Value>("/v1/friends/request", Some(&there), &request);
    assert_eq!(foreign.unwrap_err().reason, "friend_code");

    // rooms, codes and grants
    let host = one.client.create(&here, Visibility::Public).seat;
    let _link = enter(&one.client, "join", &host);
    assert_eq!(one.client.directory(&here).len(), 1);
    assert!(two.client.directory(&there).is_empty());
    let private = one.client.create(&here, Visibility::Invite).seat;
    let code = one.client.invite(&private, 1).code;
    let elsewhere = two.client.redeem(&code, "Guest");
    assert_eq!(elsewhere.err().unwrap().reason, "invite");
    let elsewhere = two.client.room(&host);
    assert_eq!(elsewhere.err().unwrap().reason, "seat_invalid");
    let grant = one.client.grant("join", &private).unwrap().grant;
    let relay = &second.regions[0].relay;
    let other_relay = format!("{}:{}", relay.host, relay.port);
    let refused = room_conformance::room::Connection::join(&other_relay, "Host", &grant.grant);
    assert!(refused.is_err());

    // moderators of one are nobody at the other, and a suspension stays here
    let config = one.folder.join("service-local.toml");
    let text = std::fs::read_to_string(&config).unwrap();
    let read = uprising_service::config::parse(&text).unwrap();
    uprising_service::program::make_admin(&config, &read, &codes[0]).unwrap();
    let reports = |client: &Client, session: &str| {
        client.get::<ModReportsResponse>("/v1/moderation/reports", Some(session))
    };
    reports(&one.client, &here).unwrap();
    let nobody = reports(&two.client, &there);
    assert_eq!(nobody.unwrap_err().reason, "not_moderator");
    let rude = one.client.sign_in(Discord, "1");
    let suspend = json!({ "account_id": rude.account.account_id, "reason": "Synthetic" });
    let _: SuspendResponse = one
        .client
        .post("/v1/moderation/suspend", Some(&here), &suspend)
        .unwrap();
    let friends = |client: &Client, session: &str| {
        client.get::<FriendsResponse>("/v1/friends", Some(session))
    };
    let refused = friends(&one.client, &rude.session_token);
    assert_eq!(refused.unwrap_err().reason, "suspended");
    let elsewhere = two.client.sign_in(Discord, "1");
    friends(&two.client, &elsewhere.session_token).unwrap();

    // the first goes down with everything it has
    drop(one.running.take());
    let gone = std::net::TcpStream::connect(one.url.trim_start_matches("http://"));
    assert!(gone.is_err(), "nothing answers there");
    walkthrough::run(&two.client, |_| {});
    uprising_local::public::run(&two.client, |_| {});
}

#[test]
fn a_list_of_communities_is_only_a_list() {
    let ports = common::free_ports();
    let folder = common::configure("communities", ports, |name, text| {
        if name != "service-local.toml" {
            return text;
        }
        let list = "[[communities]]\nname = \"Synthetic one\"\nurl = \"https://nowhere.invalid\"\n";
        text.replace("[steam]\n", &format!("{list}\n[steam]\n"))
    });
    // one that isn't there doesn't keep the service from starting
    let running = uprising_local::open(&folder, ports[1]).unwrap();
    let client = Client::new(&format!("http://127.0.0.1:{}", ports[0]));
    let list: CommunitiesResponse = client.get("/v1/communities", None).unwrap();
    assert_eq!(list.communities[0].url, "https://nowhere.invalid");
    drop(running);
}

#[test]
fn finding_friends_takes_both_of_them() {
    // switched on for this test only, no service offers it
    let key = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("synthetic-steam-key.txt");
    std::fs::write(&key, uprising_test_providers::STEAM_API_KEY).unwrap();
    let world = World::with("discover", |name, text| match name {
        "service-local.toml" => {
            text.replace("[steam]\n", &format!("[steam]\napi_key_file = {key:?}\n"))
        }
        _ => text,
    });
    let client = &world.client;
    let sessions = ["0", "1", "2"].map(|account| client.sign_in(Steam, account).session_token);
    let private = client.sign_in(Steam, "3").session_token;
    let found = |session: &str, provider: &str| {
        let request = json!({ "provider": provider });
        client
            .post::<DiscoverFriendsResponse>("/v1/friends/discover", Some(session), &request)
            .map(|answer| answer.people.len())
            .map_err(|error| error.reason)
    };
    let agree = |session: &str, discoverable: bool| {
        let request = json!({ "discoverable": discoverable });
        let _: AccountResponse = client
            .post("/v1/account/settings", Some(session), &request)
            .unwrap();
    };
    assert_eq!(found(&sessions[0], "steam"), Err("not_discoverable".into()));
    agree(&sessions[0], true);
    assert_eq!(found(&sessions[0], "steam"), Ok(0), "nobody else agreed");
    agree(&sessions[1], true);
    assert_eq!(found(&sessions[0], "steam"), Ok(1));
    agree(&sessions[2], true);
    assert_eq!(found(&sessions[0], "steam"), Ok(2));
    assert_eq!(
        found(&sessions[2], "steam"),
        Ok(1),
        "not friends of each other"
    );
    agree(&sessions[1], false);
    assert_eq!(found(&sessions[0], "steam"), Ok(1));
    // a private list, and a provider without any
    agree(&private, true);
    assert_eq!(found(&private, "steam"), Err("provider_private".into()));
    agree(&private, false);
    assert_eq!(found(&sessions[0], "discord"), Err("not_supported".into()));

    // whoever is blocked is not found, by either
    let code = |session: &str| {
        let account: AccountResponse = client.get("/v1/account", Some(session)).unwrap();
        account.account.profile.unwrap().friend_code
    };
    let ask = |from: &str, to: &str| {
        let request = json!({ "friend_code": code(to) });
        let _: RequestFriendResponse = client
            .post("/v1/friends/request", Some(from), &request)
            .unwrap();
    };
    ask(&sessions[2], &sessions[0]);
    let list: FriendsResponse = client.get("/v1/friends", Some(&sessions[0])).unwrap();
    let block = json!({ "request_id": list.incoming[0].request_id });
    let _: Blocked = client
        .post("/v1/blocks", Some(&sessions[0]), &block)
        .unwrap();
    assert_eq!(found(&sessions[0], "steam"), Ok(0));
    assert_eq!(found(&sessions[2], "steam"), Ok(0));
}

#[test]
fn finding_steam_friends_is_not_offered() {
    let world = World::new("not-offered");
    let client = &world.client;
    let about: ServiceResponse = client.get("/v1/service", None).unwrap();
    assert!(!about.features.iter().any(|name| name == "DiscoverFriends"));
    let session = client.sign_in(Steam, "0").session_token;
    let found = || {
        let request = json!({ "provider": "steam" });
        client
            .post::<DiscoverFriendsResponse>("/v1/friends/discover", Some(&session), &request)
            .map_err(|error| (error.code, error.reason))
            .err()
            .unwrap()
    };
    let not_supported = (ErrorCode::Unavailable, "not_supported".to_owned());
    assert_eq!(found(), not_supported);
    // whoever agreed to be found gets the same
    let request = json!({ "discoverable": true });
    let _: AccountResponse = client
        .post("/v1/account/settings", Some(&session), &request)
        .unwrap();
    assert_eq!(found(), not_supported);
    let providers = &world.running.as_ref().unwrap().providers;
    assert_eq!(providers.friends_asked(), 0, "Steam was asked");
}
