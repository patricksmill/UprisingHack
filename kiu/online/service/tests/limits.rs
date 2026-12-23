//! Rate limits, with a clock the test moves.

mod common;

use std::net::IpAddr;

use common::*;
use uprising_contract::*;
use uprising_service::Fail;

fn address(text: &str) -> IpAddr {
    text.parse().unwrap()
}

/// One request that goes well, as far as limits are concerned.
fn ask(
    world: &World,
    from: &str,
    token: Option<&str>,
    method: &str,
    path: &str,
) -> Result<(), Fail> {
    answered(world, from, token, method, path, None)
}

fn answered(
    world: &World,
    from: &str,
    token: Option<&str>,
    method: &str,
    path: &str,
    reason: Option<&str>,
) -> Result<(), Fail> {
    let counted = world.service.count(method, path, address(from), token)?;
    world.service.counted(counted, reason);
    Ok(())
}

/// How many go thru before one doesn't, and how long that one has to wait.
fn until_limited(mut ask: impl FnMut() -> Result<(), Fail>) -> (usize, i64, String) {
    for count in 0..10_000 {
        match ask() {
            Ok(()) => {}
            Err(Fail::Told(error)) => {
                assert_eq!(error.code, ErrorCode::RateLimited);
                let wait = error.retry_after_ms.unwrap();
                assert!(wait > 0);
                return (count, wait as i64, error.reason);
            }
            Err(Fail::Broken(why)) => panic!("{why}"),
        }
    }
    panic!("never limited")
}

const HOME: &str = "192.0.2.1";

/// Six consoles in one home, for an hour of doing everything the contract says a
/// client does: more than they would.
#[test]
fn six_players_in_one_home_never_notice() {
    let world = World::new();
    let people: Vec<_> = (0..6).map(|at| world.person(&format!("P{at}"))).collect();
    for person in &people {
        for path in ["/v1/auth/start", "/v1/auth/finish"] {
            ask(&world, HOME, None, "POST", path).unwrap();
        }
        ask(&world, HOME, person.token(), "GET", "/v1/account").unwrap();
    }
    let (room, host) = world.open(&people[0], Visibility::Public, 6);
    let mut seats = vec![host];
    seats.extend(people[1..].iter().map(|it| world.sit(it, &room)));
    for second in 0..3600 {
        for (person, seat) in people.iter().zip(&seats) {
            let ask = |token, method: &str, path: &str| {
                ask(&world, HOME, token, method, path)
                    .unwrap_or_else(|fail| panic!("{path} in second {second}: {fail:?}"));
            };
            if second % 2 == 0 {
                ask(token(seat), "GET", "/v1/seat/room");
            }
            if second % 20 == 0 {
                ask(token(seat), "POST", "/v1/seat/party");
            }
            if second % 10 == 0 {
                ask(person.token(), "GET", "/v1/friends");
                ask(person.token(), "GET", "/v1/invitations");
                ask(person.token(), "POST", "/v1/directory");
            }
            if second % 30 == 0 {
                ask(person.token(), "POST", "/v1/presence");
                ask(token(seat), "POST", "/v1/seat/reconnect");
            }
            if second % 300 == 0 {
                // a new lobby for everybody, and a code typed wrong each time
                ask(person.token(), "POST", "/v1/rooms");
                ask(person.token(), "POST", "/v1/reservations");
                ask(token(seat), "POST", "/v1/seat/invites");
                let path = "/v1/invites/resolve";
                let wrong = Some("invite");
                answered(&world, HOME, person.token(), "POST", path, wrong).unwrap();
            }
        }
        world.clock.pass(SECOND);
    }
}

#[test]
fn guessing_codes_ends_soon_and_using_them_does_not() {
    let world = World::new();
    let path = "/v1/invites/resolve";
    let wrong = || answered(&world, HOME, None, "POST", path, Some("invite"));
    let right = || ask(&world, HOME, None, "POST", path);
    for _ in 0..200 {
        right().unwrap();
    }
    let (count, wait, reason) = until_limited(wrong);
    assert_eq!((count, wait, reason.as_str()), (30, 10 * SECOND, "guesses"));
    // even a right one now: else it would tell
    assert_eq!(why(right()), "rate_limited/guesses");
    // everything else goes on, and so does everybody elsewhere
    ask(&world, HOME, None, "POST", "/v1/auth/start").unwrap();
    answered(&world, "192.0.2.2", None, "POST", path, Some("invite")).unwrap();
    world.clock.pass(wait - 1);
    assert_eq!(why(right()), "rate_limited/guesses");
    world.clock.pass(1);
    right().unwrap();
    // a day of it finds one of 2^60 codes about never
    let mut tried = 0;
    for _ in 0..24 * 60 {
        world.clock.pass(MINUTE);
        tried += until_limited(wrong).0;
    }
    // and the one that was left at the start
    assert_eq!(tried, 24 * 60 * 6 + 1);
}

#[test]
fn an_account_is_limited_wherever_it_asks_from() {
    let world = World::new();
    let [one, two] = ["One", "Two"].map(|name| world.person(name));
    let again = world.person("One");
    assert_ne!(again.session, one.session, "another session of the same");
    for (method, path, reason, most) in [
        ("POST", "/v1/rooms", "create_room", 10),
        ("POST", "/v1/friends/request", "friend_requests", 20),
        ("POST", "/v1/friends/discover", "discover_friends", 10),
        ("POST", "/v1/reports", "reports", 10),
        ("POST", "/v1/quick-join", "reserve", 20),
        ("POST", "/v1/directory", "search", 30),
        ("POST", "/v1/seat/invites", "invite", 30),
        ("GET", "/v1/friends", "requests", 100),
    ] {
        world.clock.pass(HOUR);
        let mut number = 0;
        let (count, _, limit) = until_limited(|| {
            number += 1;
            let who = if number % 2 == 0 { &one } else { &again };
            let from = format!("198.51.100.{number}");
            ask(&world, &from, who.token(), method, path)
        });
        assert_eq!((count, limit.as_str()), (most, reason), "{path}");
        ask(&world, HOME, two.token(), method, path).unwrap();
    }
}

#[test]
fn an_address_is_limited_whoever_asks() {
    let world = World::new();
    for (method, path, reason, most) in [
        ("POST", "/v1/auth/start", "sign_in", 40),
        ("POST", "/v1/rooms", "create_room", 40),
        ("POST", "/v1/reservations", "reserve", 90),
        ("GET", "/v1/service", "requests", 400),
    ] {
        world.clock.pass(HOUR);
        let mut number = 0;
        // a whole IPv6 network is one address, and made-up tokens change nothing
        let (count, _, limit) = until_limited(|| {
            number += 1;
            let from = format!("2001:db8:1:2::{number:x}");
            let token = format!("kius_made-up-{number}");
            ask(&world, &from, Some(&token), method, path)
        });
        assert_eq!((count, limit.as_str()), (most, reason), "{path}");
        ask(&world, "2001:db8:1:3::1", None, method, path).unwrap();
    }
}

#[test]
fn one_code_takes_only_so_much_from_everybody_together() {
    let world = World::new();
    let host = world.person("Host");
    let (_, seat) = world.open(&host, Visibility::Invite, 4);
    let [code, other] = [1, 1].map(|uses| world.invite(&seat, uses).code);
    world.reserve(&code, "Guest").unwrap();
    let mut number = 0;
    let (count, wait, reason) = until_limited(|| {
        number += 1;
        match world.reserve(&code, &format!("Guest {number}")) {
            Err(Fail::Told(error)) if error.reason == "invite_used" => Ok(()),
            answer => answer.map(drop),
        }
    });
    assert_eq!((count, wait, reason.as_str()), (59, SECOND, "code"));
    world.reserve(&other, "Another").unwrap();
}

#[test]
fn a_refused_request_does_not_use_up_other_limits() {
    let world = World::new();
    let person = world.person("One");
    let create = || ask(&world, HOME, person.token(), "POST", "/v1/rooms");
    assert_eq!(until_limited(create).0, 10);
    for _ in 0..60 {
        assert!(create().is_err());
    }
    // of the address's 40 only the 10 that went thru are gone
    let other = || ask(&world, HOME, None, "POST", "/v1/rooms");
    assert_eq!(until_limited(other).0, 30);
}
