//! Joining from Discord: who gets a party secret, whom it lets in, and when it ends.

mod common;

use std::sync::Arc;

use common::*;
use uprising_contract::*;
use uprising_service::sqlite::Sqlite;
use uprising_service::Fail;

const OVER: &str = "expired/party";

fn ask(world: &World, seat: &Seat, secret: Option<&str>) -> Result<PartyResponse, Fail> {
    let secret = secret.map(Into::into);
    world.service.party(token(seat), &PartyRequest { secret })
}

fn party(world: &World, seat: &Seat) -> PartyResponse {
    ask(world, seat, None).unwrap()
}

fn secret(world: &World, seat: &Seat) -> String {
    party(world, seat).secret.unwrap()
}

/// Takes a seat, as a guest or somebody.
fn come(
    world: &World,
    who: Option<&Person>,
    secret: &str,
    name: &str,
) -> Result<ReserveResponse, Fail> {
    let target = Target::PartySecret(secret.into());
    world.reserve_as(who.and_then(Person::token), target, name)
}

fn look(world: &World, who: Option<&Person>, secret: &str) -> Result<ResolvePartyResponse, Fail> {
    let request = ResolvePartyRequest {
        secret: secret.into(),
    };
    let token = who.and_then(Person::token);
    world.service.resolve_party(token, &request)
}

/// Both ways to use one say the same.
fn refused(world: &World, who: Option<&Person>, secret: &str) -> String {
    let answer = why(look(world, who, secret));
    let name = who.map_or("Stranger", |who| who.name.as_str());
    assert_eq!(why(come(world, who, secret, name)), answer);
    answer
}

fn set(world: &World, host: &Seat, change: impl FnOnce(&mut RoomSettingsRequest)) -> Room {
    let mut request = RoomSettingsRequest {
        locked: None,
        password: None,
        members_invite: None,
    };
    change(&mut request);
    let answer = world.service.room_settings(token(host), &request);
    answer.unwrap().room
}

fn appear_offline(world: &World, who: &Person, appear_offline: bool) {
    let request = SettingsRequest {
        name: None,
        appear_offline: Some(appear_offline),
        discoverable: None,
    };
    world.service.settings(who.token(), &request).unwrap();
}

fn connect(world: &World, seat: &Seat) {
    world.connect(seat, &format!("c-{}", seat.player_id));
}

#[test]
fn a_guest_comes_from_discord_with_an_ordinary_grant() {
    let world = World::new();
    let host = world.person("Host");
    let (room_id, seat) = world.open(&host, Visibility::Invite, 4);
    let shown = party(&world, &seat);
    assert!(shown.joinable && shown.why_not.is_none());
    assert_eq!((shown.humans, shown.capacity), (1, 4));
    let secret = shown.secret.unwrap();
    assert!((2..=128).contains(&secret.len()), "{}", secret.len());
    assert!((2..=128).contains(&shown.party_id.len()));
    // it says which community, and nothing about the room or the player
    let service_id = world.service.about().unwrap().service_id;
    let parts: Vec<_> = secret.split('.').collect();
    assert_eq!(parts[..2], ["kiup1", service_id.as_str()]);
    for known in [&room_id, &seat.player_id, &host.id, &shown.party_id] {
        assert!(!secret.contains(known.as_str()));
        assert_eq!(refused(&world, None, known), OVER);
    }

    assert_eq!(look(&world, None, &secret).unwrap().room.room_id, room_id);
    let guest = come(&world, None, &secret, "Guest").unwrap();
    // a lost answer costs no second seat
    let again = come(&world, None, &secret, "Guest").unwrap();
    assert_eq!(guest.seat.player_id, again.seat.player_id);
    let guest = again.seat;
    assert_eq!(why(ask(&world, &guest, None)), "conflict/not_connected");
    assert!(
        world.admit("c-secret", &secret).is_none(),
        "no grant itself"
    );
    assert_eq!(world.connect(&guest, "c-guest").nickname, "Guest");
    // for more than one person
    let other = come(&world, None, &secret, "Other").unwrap();
    assert_eq!(other.room.summary.humans, 3);
    let theirs = party(&world, &guest);
    assert_eq!(theirs.party_id, party(&world, &seat).party_id);
    assert_eq!(
        (theirs.why_not, theirs.secret),
        (Some(NotJoinable::NotHost), None)
    );
}

#[test]
fn a_client_keeps_its_secret_by_showing_it() {
    let world = World::new();
    let host = world.person("Host");
    let (_, seat) = world.open(&host, Visibility::Invite, 4);
    let first = secret(&world, &seat);
    let same = ask(&world, &seat, Some(&first)).unwrap();
    assert!(same.secret == Some(first.clone()));
    // a client that starts anew has none to show, the last one ends
    let second = secret(&world, &seat);
    assert!(second != first);
    assert_eq!(refused(&world, None, &first), OVER);
    look(&world, None, &second).unwrap();
    // and showing somebody else's gets nobody that one
    let shown = ask(&world, &seat, Some(&first)).unwrap().secret.unwrap();
    assert!(shown != first && shown != second);
}

#[test]
fn it_ends_with_the_seat_and_not_with_the_connection() {
    let world = World::new();
    let [host, member] = ["Host", "Member"].map(|name| world.person(name));
    let (room_id, seat) = world.open(&host, Visibility::Public, 6);
    let sat = world.sit(&member, &room_id);
    let joiner = world.person("Joiner");
    let theirs = secret(&world, &sat);
    // dropped, and somebody still gets in while the seat is held
    world
        .online
        .lock()
        .unwrap()
        .retain(|name| !name.contains(&sat.player_id));
    world.pass(20 * SECOND);
    look(&world, Some(&joiner), &theirs).unwrap();
    world.pass(60 * SECOND);
    assert_eq!(refused(&world, Some(&joiner), &theirs), OVER);

    // leaving, and being removed
    for leaves in [true, false] {
        let sat = world.sit(&member, &room_id);
        let theirs = secret(&world, &sat);
        look(&world, Some(&joiner), &theirs).unwrap();
        if leaves {
            world.service.leave(token(&sat)).unwrap();
        } else {
            let player_id = sat.player_id.clone();
            let request = PlayerRequest { player_id };
            world.service.remove_member(token(&seat), &request).unwrap();
        }
        assert_eq!(refused(&world, Some(&joiner), &theirs), OVER);
    }
    // the room is gone
    let last = secret(&world, &seat);
    world.service.leave(token(&seat)).unwrap();
    assert_eq!(refused(&world, Some(&joiner), &last), OVER);
}

#[test]
fn locking_and_new_codes_end_all_of_them_for_good() {
    let world = World::new();
    let host = world.person("Host");
    let (_, seat) = world.open(&host, Visibility::Invite, 6);
    set(&world, &seat, |it| it.members_invite = Some(true));
    let member = come(&world, None, &secret(&world, &seat), "Member").unwrap();
    connect(&world, &member.seat);
    let both = || [&seat, &member.seat].map(|seat| secret(&world, seat));

    let before = both();
    set(&world, &seat, |it| it.locked = Some(true));
    for secret in &before {
        assert_eq!(refused(&world, None, secret), "denied/locked");
    }
    let shown = party(&world, &seat);
    assert_eq!(
        (shown.joinable, shown.why_not),
        (false, Some(NotJoinable::Locked))
    );
    assert!(shown.secret.is_none());
    set(&world, &seat, |it| it.locked = Some(false));
    for secret in &before {
        assert_eq!(refused(&world, None, secret), OVER);
    }

    let invite_id = world.invite(&seat, 1).invite_id;
    let request = RevokeInviteRequest { invite_id };
    for rotates in [true, false] {
        let before = both();
        let revision = world.room(&seat).summary.revision;
        if rotates {
            world.service.rotate_invite(token(&seat), &request).unwrap();
        } else {
            world.service.revoke_invite(token(&seat), &request).unwrap();
        }
        for secret in &before {
            assert_eq!(refused(&world, None, secret), OVER);
        }
        assert!(
            world.room(&seat).summary.revision > revision,
            "a sign to ask again"
        );
        let after = ask(&world, &seat, Some(&before[0])).unwrap();
        assert!(after.joinable && after.secret != Some(before[0].clone()));
    }
}

#[test]
fn only_those_who_may_invite_have_one() {
    let world = World::new();
    let host = world.person("Host");
    let (_, seat) = world.open(&host, Visibility::Invite, 6);
    let first = secret(&world, &seat);
    let guest = come(&world, None, &first, "Guest").unwrap().seat;
    connect(&world, &guest);
    assert_eq!(party(&world, &guest).why_not, Some(NotJoinable::NotHost));
    let setting = RoomSettingsRequest {
        locked: None,
        password: None,
        members_invite: Some(true),
    };
    let own = world.service.room_settings(token(&guest), &setting);
    assert_eq!(why(own), "denied/not_host");

    assert!(!world.room(&guest).members_invite);
    set(&world, &seat, |it| it.members_invite = Some(true));
    assert!(world.room(&guest).members_invite);
    let theirs = secret(&world, &guest);
    look(&world, None, &theirs).unwrap();
    set(&world, &seat, |it| it.members_invite = Some(false));
    assert_eq!(refused(&world, None, &theirs), OVER);
    look(&world, None, &first).unwrap();
    // and not again by turning it on
    set(&world, &seat, |it| it.members_invite = Some(true));
    assert_eq!(refused(&world, None, &theirs), OVER);
    set(&world, &seat, |it| it.members_invite = Some(false));

    // another host, and back
    let hand = |from: &Seat, to: &Seat| {
        let player_id = to.player_id.clone();
        let request = PlayerRequest { player_id };
        world.service.transfer_host(token(from), &request).unwrap();
    };
    hand(&seat, &guest);
    assert_eq!(refused(&world, None, &first), OVER);
    look(&world, None, &secret(&world, &guest)).unwrap();
    hand(&guest, &seat);
    assert_eq!(refused(&world, None, &first), OVER);
}

#[test]
fn who_appears_offline_invites_nobody() {
    let world = World::new();
    let host = world.person("Host");
    let (_, seat) = world.open(&host, Visibility::Invite, 6);
    let secret = secret(&world, &seat);
    appear_offline(&world, &host, true);
    let shown = ask(&world, &seat, Some(&secret)).unwrap();
    assert_eq!(shown.why_not, Some(NotJoinable::AppearOffline));
    assert!(!shown.joinable && shown.secret.is_none());
    assert_eq!(refused(&world, None, &secret), OVER);
    appear_offline(&world, &host, false);
    let shown = ask(&world, &seat, Some(&secret)).unwrap();
    assert!(shown.joinable && shown.secret == Some(secret));
}

#[test]
fn every_check_of_the_room_stays() {
    let world = World::new();
    let [host, friend, other] = ["Host", "Friend", "Other"].map(|name| world.person(name));
    world.befriend(&host, &friend);

    // guests only into rooms by invitation
    let (public_id, public) = world.open(&host, Visibility::Public, 6);
    let to_public = secret(&world, &public);
    assert_eq!(refused(&world, None, &to_public), "denied/account_required");
    come(&world, Some(&other), &to_public, "Other").unwrap();
    // a setup that doesn't fit
    let request = ReserveRequest {
        target: Target::PartySecret(to_public.clone()),
        nickname: "Friend".into(),
        compatibility: Compatibility {
            protocol: 1,
            profile: "synthetic-eur-60".into(),
        },
        request_id: "synthetic-request-friend".into(),
        password: None,
    };
    let answer = world.service.reserve(friend.token(), &request);
    assert_eq!(why(answer), "incompatible/profile");
    // whoever was removed stays out
    let sat = world.sit(&other, &public_id);
    let player_id = sat.player_id;
    let request = PlayerRequest { player_id };
    world
        .service
        .remove_member(token(&public), &request)
        .unwrap();
    let anew = secret(&world, &public);
    assert_eq!(refused(&world, Some(&other), &anew), "denied/removed");

    // friends of the host, not of whoever invited them
    let (friends_id, friends) = world.open(&host, Visibility::Friends, 6);
    set(&world, &friends, |it| it.members_invite = Some(true));
    let sat = world.sit(&friend, &friends_id);
    world.befriend(&friend, &other);
    let by_friend = secret(&world, &sat);
    assert_eq!(
        refused(&world, Some(&other), &by_friend),
        "denied/not_friends"
    );
    assert_eq!(refused(&world, None, &by_friend), "denied/account_required");
    world.befriend(&host, &other);
    come(&world, Some(&other), &by_friend, "Other").unwrap();

    // a password
    let (_, private) = world.open(&host, Visibility::Invite, 6);
    set(&world, &private, |it| {
        it.password = Some("synthetic".into())
    });
    let private = secret(&world, &private);
    assert!(look(&world, None, &private).unwrap().room.password);
    assert_eq!(
        why(come(&world, None, &private, "Guest")),
        "denied/password_required"
    );
}

#[test]
fn removing_a_guest_ends_the_secret_they_came_with() {
    let world = World::new();
    let host = world.person("Host");
    let (_, seat) = world.open(&host, Visibility::Invite, 6);
    let used = secret(&world, &seat);
    let guest = come(&world, None, &used, "Guest").unwrap().seat;
    let player_id = guest.player_id;
    let request = PlayerRequest { player_id };
    world.service.remove_member(token(&seat), &request).unwrap();
    assert_eq!(refused(&world, None, &used), OVER);
    let after = ask(&world, &seat, Some(&used)).unwrap().secret;
    look(&world, None, &after.unwrap()).unwrap();
}

#[test]
fn blocks_hold_and_warn_before_there_is_a_grant() {
    let world = World::new();
    let [host, member, joiner] = ["Host", "Member", "Joiner"].map(|name| world.person(name));
    let (room_id, seat) = world.open(&host, Visibility::Public, 6);
    let sat = world.sit(&member, &room_id);
    let secret = secret(&world, &sat);
    world.block(&joiner, &member);
    let came = come(&world, Some(&joiner), &secret, "Joiner").unwrap();
    assert!(came
        .room
        .members
        .iter()
        .any(|it| it.blocked && it.nickname == "Member"));
    assert_eq!(why(world.grant(&came.seat)), "conflict/blocked_player");
    let agreed = JoinRequest {
        seen_revision: Some(came.room.summary.revision),
    };
    world.service.admission(token(&came.seat), &agreed).unwrap();
    // whom the host blocked is told nothing
    let hidden = world.person("Hidden");
    world.block(&host, &hidden);
    assert_eq!(refused(&world, Some(&hidden), &secret), OVER);
    drop(seat);
}

#[test]
fn a_race_fills_the_room_and_no_more() {
    let world = World::new();
    let host = world.person("Host");
    let (_, seat) = world.open(&host, Visibility::Invite, 4);
    let secret = secret(&world, &seat);
    let answers = World::race(12, |at| {
        why(come(&world, None, &secret, &format!("Guest {at}")))
    });
    let got = answers.iter().filter(|it| *it == "nothing wrong").count();
    assert_eq!(got, 3, "{answers:?}");
    assert!(answers
        .iter()
        .all(|it| it == "nothing wrong" || it == "full/room"));
    let shown = ask(&world, &seat, Some(&secret)).unwrap();
    assert_eq!(
        (shown.joinable, shown.why_not),
        (false, Some(NotJoinable::Full))
    );
    // it goes on once somebody leaves
    assert!(shown.secret == Some(secret));
}

#[test]
fn a_race_with_a_lock_leaves_nobody_in_between() {
    for _ in 0..10 {
        let world = World::new();
        let host = world.person("Host");
        let (_, seat) = world.open(&host, Visibility::Invite, 6);
        let secret = secret(&world, &seat);
        let answers = World::race(5, |at| {
            if at == 0 {
                set(&world, &seat, |it| it.locked = Some(true));
                return "nothing wrong".into();
            }
            why(come(&world, None, &secret, &format!("Guest {at}")))
        });
        let got = answers.iter().filter(|it| *it == "nothing wrong").count();
        assert_eq!(world.room(&seat).summary.humans as usize, got);
        let known = ["nothing wrong", "denied/locked"];
        assert!(
            answers.iter().all(|it| known.contains(&it.as_str())),
            "{answers:?}"
        );
    }
}

#[test]
fn guessing_one_is_limited_like_a_code() {
    let world = World::new();
    let address = "192.0.2.1".parse().unwrap();
    let guess = || {
        let counted = world
            .service
            .count("POST", "/v1/parties/resolve", address, None)?;
        world.service.counted(counted, Some("party"));
        Ok::<_, Fail>(())
    };
    for _ in 0..30 {
        guess().unwrap();
    }
    assert_eq!(why(guess()), "rate_limited/guesses");
}

#[test]
fn only_hashes_are_kept_and_a_restart_changes_nothing() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("party");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("service.sqlite");
    let world = World::on(Sqlite::open(&file).unwrap());
    let (_, seat) = world.open(&world.person("Host"), Visibility::Invite, 4);
    let secret = secret(&world, &seat);
    let clock = Arc::clone(&world.clock);
    drop(world);
    let random = secret.rsplit('.').next().unwrap();
    for entry in std::fs::read_dir(&folder).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        let there = bytes
            .windows(random.len())
            .any(|it| it == random.as_bytes());
        assert!(!there, "a party secret is in a file");
    }
    let world = World::at(Sqlite::open(&file).unwrap(), clock);
    world.sync(&[&format!("c-{}", seat.player_id)]);
    come(&world, None, &secret, "Guest").unwrap();
}
