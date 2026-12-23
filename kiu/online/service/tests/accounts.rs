//! Accounts and linking, with a provider that believes everything. What the
//! real ones check is in `sign_in.rs`.

mod common;

use common::*;
use uprising_contract::ProviderName::{Discord, Steam};
use uprising_contract::*;
use uprising_service::Returned;

fn finish(flow_secret: &str, code: &str) -> FinishSignInRequest {
    FinishSignInRequest {
        flow_secret: flow_secret.into(),
        code: code.into(),
    }
}

#[test]
fn both_providers_lead_to_one_account() {
    let world = World::new();
    let first = world.sign_in(Steam, "s1");
    let linked = world.link(Discord, "d1", &first.session_token).unwrap();
    assert_eq!(linked.account.account_id, first.account.account_id);
    assert_eq!(linked.account.identities.len(), 2);
    // linking gave a new session, the old one is over
    let old = world.service.account(Some(&first.session_token));
    assert_eq!(why(old), "unauthenticated/session_invalid");
    let again = world.sign_in(Discord, "d1");
    assert_eq!(again.account.account_id, first.account.account_id);
}

#[test]
fn a_taken_identity_is_not_moved() {
    let world = World::new();
    let steam = world.sign_in(Steam, "s1");
    let discord = world.sign_in(Discord, "d1");
    let taken = world.link(Discord, "d1", &steam.session_token);
    assert_eq!(why(taken), "conflict/identity_taken");
    // both are as they were
    for (session, account) in [
        (&steam.session_token, &steam.account),
        (&discord.session_token, &discord.account),
    ] {
        assert_eq!(
            world.service.account(Some(session)).unwrap().account,
            *account
        );
    }
    world.link(Discord, "d2", &steam.session_token).unwrap();
    let steam = world.sign_in(Steam, "s1");
    let second = world.link(Discord, "d3", &steam.session_token);
    assert_eq!(why(second), "conflict/provider_linked");
}

#[test]
fn unlinking_and_relinking_keep_the_account() {
    let world = World::new();
    let unlink = |session: &str, provider| {
        world
            .service
            .unlink(Some(session), &UnlinkRequest { provider })
    };
    let first = world.sign_in(Steam, "s1");
    let account = first.account.account_id;
    assert_eq!(
        why(unlink(&first.session_token, Steam)),
        "conflict/last_identity"
    );
    let session = world
        .link(Discord, "d1", &first.session_token)
        .unwrap()
        .session_token;
    // somebody else got in with the Steam account
    let stolen = world.sign_in(Steam, "s1").session_token;
    unlink(&session, Steam).unwrap();
    assert_eq!(
        why(world.service.account(Some(&stolen))),
        "unauthenticated/session_invalid"
    );
    let other = world.sign_in(Steam, "s1");
    assert_ne!(
        other.account.account_id, account,
        "it has nothing to do with it now"
    );
    let relinked = world.link(Steam, "s2", &session).unwrap();
    assert_eq!(relinked.account.account_id, account);
    assert_eq!(world.sign_in(Discord, "d1").account.account_id, account);
}

#[test]
fn changing_an_account_needs_a_recent_sign_in() {
    let world = World::new();
    let session = world.sign_in(Steam, "s1").session_token;
    world.clock.pass(10 * MINUTE);
    let start = StartSignInRequest {
        provider: Discord,
        intent: Intent::Link,
        return_port: 50000,
    };
    assert_eq!(
        why(world.service.start_sign_in(Some(&session), &start)),
        "denied/sign_in_again"
    );
    let unlink = world
        .service
        .unlink(Some(&session), &UnlinkRequest { provider: Steam });
    assert_eq!(why(unlink), "denied/sign_in_again");
    assert_eq!(
        why(world.service.start_sign_in(None, &start)),
        "unauthenticated/session_invalid"
    );
    world.service.account(Some(&session)).unwrap();
}

#[test]
fn a_link_belongs_to_the_session_that_started_it() {
    let world = World::new();
    let victim = world.sign_in(Steam, "victim").session_token;
    let attacker = world.sign_in(Steam, "attacker").session_token;
    let (state, secret) = world.start(Discord, Some(&attacker));
    let code = world.prove(Discord, &state, "d1");
    let request = finish(&secret, &code);
    assert_eq!(
        why(world.service.finish_sign_in(Some(&victim), &request)),
        "denied/sign_in_invalid"
    );
    assert_eq!(
        why(world.service.finish_sign_in(None, &request)),
        "unauthenticated/session_invalid"
    );
}

/// Somebody starts a sign-in and gets another person to go thru with it. The
/// code goes to that person's computer, so the one who started it has nothing.
#[test]
fn a_sign_in_needs_both_the_secret_and_the_code() {
    let world = World::new();
    let (state, secret) = world.start(Steam, None);
    let (other_state, other_secret) = world.start(Steam, None);
    let early = world.service.finish_sign_in(None, &finish(&secret, ""));
    assert_eq!(why(early), "denied/sign_in_invalid");
    let code = world.prove(Steam, &state, "victim");
    let other_code = world.prove(Steam, &other_state, "attacker");
    for (secret, code) in [
        (&secret, &secret),
        (&secret, &other_code),
        (&other_secret, &code),
        (&code, &code),
    ] {
        let refused = world.service.finish_sign_in(None, &finish(secret, code));
        assert_eq!(why(refused), "denied/sign_in_invalid");
    }
    world
        .service
        .finish_sign_in(None, &finish(&secret, &code))
        .unwrap();
    let twice = world.service.finish_sign_in(None, &finish(&secret, &code));
    assert_eq!(why(twice), "denied/sign_in_invalid");
}

#[test]
fn a_callback_counts_once_and_only_for_its_own_sign_in() {
    let world = World::new();
    let (state, _) = world.start(Steam, None);
    let query = |state: &str, nonce: &str| {
        [("state", state), ("subject", "s1"), ("nonce", nonce)]
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
    };
    let call =
        |provider, query: &[(String, String)]| world.service.callback(provider, query).unwrap();
    assert_eq!(call(Steam, &query("forged", "n1")), Returned::Nowhere);
    assert_eq!(
        call(Discord, &query(&state, "n1")),
        Returned::Nowhere,
        "another provider"
    );
    let mut twice = query(&state, "n1").to_vec();
    twice.push(("state".into(), "other".into()));
    assert_eq!(call(Steam, &twice), Returned::Nowhere);
    assert!(matches!(
        call(Steam, &query(&state, "n1")),
        Returned::ToClient {
            port: 50000,
            code: Ok(_)
        }
    ));
    assert_eq!(
        call(Steam, &query(&state, "n2")),
        Returned::Nowhere,
        "replayed"
    );
    // the provider's answer used again, in a sign-in of its own
    let (state, _) = world.start(Steam, None);
    let replayed = call(Steam, &query(&state, "n1"));
    assert_eq!(
        replayed,
        Returned::ToClient {
            port: 50000,
            code: Err("invalid")
        }
    );
}

#[test]
fn a_sign_in_ends_exactly_on_time() {
    for (late, answer) in [(-1, "nothing wrong"), (0, "expired/sign_in")] {
        let world = World::new();
        let (state, secret) = world.start(Steam, None);
        let code = world.prove(Steam, &state, "s1");
        world.clock.pass(10 * MINUTE + late);
        world.service.tick().unwrap();
        assert_eq!(
            why(world.service.finish_sign_in(None, &finish(&secret, &code))),
            answer
        );
    }
    let world = World::new();
    let session = world.sign_in(Steam, "s1").session_token;
    world.clock.pass(30 * 24 * 60 * MINUTE - 1);
    world.service.account(Some(&session)).unwrap();
    world.clock.pass(1);
    assert_eq!(
        why(world.service.account(Some(&session))),
        "unauthenticated/session_invalid"
    );
}

#[test]
fn a_sign_in_is_finished_once_however_often_it_is_tried_at_once() {
    for _ in 0..20 {
        let world = World::new();
        let (state, secret) = world.start(Steam, None);
        let code = world.prove(Steam, &state, "s1");
        let request = finish(&secret, &code);
        let done = World::race(8, |_| world.service.finish_sign_in(None, &request).is_ok());
        assert_eq!(done.into_iter().filter(|done| *done).count(), 1);
    }
}

#[test]
fn signing_out_ends_the_session() {
    let world = World::new();
    let session = world.sign_in(Steam, "s1").session_token;
    world.service.sign_out(Some(&session)).unwrap();
    assert_eq!(
        why(world.service.account(Some(&session))),
        "unauthenticated/session_invalid"
    );
}
