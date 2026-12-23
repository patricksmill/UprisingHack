//! The rules of rooms, seats, invitations, grants and hosts, against a clock
//! that only moves when told to.

mod common;

use common::*;
use uprising_contract::*;
use uprising_service::sqlite::Sqlite;

const JUST_BEFORE: i64 = -1;

#[test]
fn a_guest_goes_from_code_to_connection() {
    let world = World::new();
    let host = world.create(Visibility::Invite, 6);
    assert_eq!(
        host.room.summary.host_id.as_ref(),
        Some(&host.seat.player_id)
    );
    let invite = world.invite(&host.seat, 1);
    let shown = world
        .service
        .resolve_invite(
            None,
            &ResolveInviteRequest {
                code: invite.code.to_lowercase().replace('-', " "),
            },
        )
        .unwrap();
    assert_eq!(shown.room.room_id, host.room.summary.room_id);

    let guest = world.reserve(&invite.code, "Guest").unwrap();
    assert!(guest.room.members[1].guest && !guest.room.members[1].connected);
    let admitted = world.connect(&guest.seat, "c1");
    assert_eq!(admitted.nickname, "Guest");
    assert_eq!(admitted.player_id, guest.seat.player_id);
    let room = world.room(&guest.seat);
    assert!(room.members[1].connected);
    assert_eq!(room.summary.humans, 2);
    assert_eq!(
        why(world.reserve(&invite.code, "Second")),
        "denied/invite_used"
    );
}

#[test]
fn a_guest_never_gets_into_a_public_room() {
    let world = World::new();
    let host = world.create(Visibility::Public, 6);
    let room = Target::RoomId(host.room.summary.room_id.clone());
    let guest = world.reserve_as(None, room.clone(), "Guest");
    assert_eq!(why(guest), "denied/account_required");
    let account = world.sign_in(ProviderName::Discord, "friend").session_token;
    world
        .reserve_as(Some(&account), room.clone(), "Friend")
        .unwrap();
    // a session that ended isn't a guest either
    let gone = world.reserve_as(Some("kius_nonsense"), room, "Guest");
    assert_eq!(why(gone), "unauthenticated/session_invalid");
    let none = CreateInviteRequest {
        uses: 1,
        lasts_ms: 60_000,
    };
    let refused = world
        .service
        .create_invite(Some(&host.seat.seat_token), &none);
    assert_eq!(why(refused), "conflict/public_room");
    // and nothing made up is a grant
    for grant in [
        "",
        "kiug_",
        &host.seat.seat_token,
        &account,
        &host.room.summary.room_id,
    ] {
        assert!(world.admit("c", grant).is_none());
    }
}

#[test]
fn a_private_room_does_not_say_it_exists() {
    let world = World::new();
    let host = world.create(Visibility::Invite, 6);
    let account = world.sign_in(ProviderName::Discord, "other").session_token;
    let id = Target::RoomId(host.room.summary.room_id);
    let refused = world.reserve_as(Some(&account), id, "Other");
    assert_eq!(why(refused), "not_found/room");
    assert!(world.service.list(Some(&account)).unwrap().rooms.is_empty());
}

#[test]
fn a_grant_works_once_and_only_the_newest() {
    let world = World::new();
    let host = world.create(Visibility::Invite, 6);
    let old = world.grant(&host.seat).unwrap();
    let new = world.grant(&host.seat).unwrap();
    assert!(world.admit("c0", &old).is_none(), "replaced");
    assert!(world.admit("c1", &new).is_some());
    assert!(world.admit("c2", &new).is_none(), "used");
}

#[test]
fn a_grant_ends_exactly_on_time() {
    for (late, good) in [(JUST_BEFORE, true), (0, false)] {
        let world = World::new();
        let host = world.create(Visibility::Invite, 6);
        world.connect(&host.seat, "c1");
        // connected, so nothing but the grant's own time ends it
        let grant = world.grant(&host.seat).unwrap();
        world.clock.pass(30 * SECOND + late);
        assert_eq!(world.admit("c2", &grant).is_some(), good, "{late}");
    }
}

#[test]
fn an_invitation_ends_exactly_on_time() {
    for (late, answer) in [(JUST_BEFORE, "nothing wrong"), (0, "expired/invite")] {
        let world = World::new();
        let host = world.create(Visibility::Invite, 6);
        world.connect(&host.seat, "c1");
        let invite = world.invite(&host.seat, 1);
        world.clock.pass(HOUR + late);
        assert_eq!(why(world.reserve(&invite.code, "Guest")), answer);
    }
}

#[test]
fn a_reservation_ends_exactly_on_time_and_gives_the_invitation_back() {
    let world = World::new();
    let host = world.create(Visibility::Invite, 2);
    world.connect(&host.seat, "c1");
    let invite = world.invite(&host.seat, 1);
    let guest = world.reserve(&invite.code, "Guest").unwrap();
    world.clock.pass(30 * SECOND + JUST_BEFORE);
    assert_eq!(world.room(&host.seat).summary.humans, 2);
    world.clock.pass(-JUST_BEFORE);
    assert_eq!(world.room(&host.seat).summary.humans, 1);
    assert_eq!(why(world.grant(&guest.seat)), "expired/seat");
    // both the seat and the single use are free again
    world.reserve(&invite.code, "Other").unwrap();
}

#[test]
fn joining_extends_a_reservation_to_two_minutes_and_no_further() {
    let world = World::new();
    let host = world.create(Visibility::Invite, 6);
    let mut grant = String::new();
    for _ in 0..5 {
        grant = world.grant(&host.seat).unwrap();
        world.clock.pass(20 * SECOND);
        world.sync(&[]);
    }
    let last = world
        .service
        .admission(Some(&host.seat.seat_token), &JoinRequest::default())
        .unwrap();
    assert_eq!(
        last.grant.expires_in_ms, 20_000,
        "cut to what is left of 2 min"
    );
    assert!(world.admit("c", &grant).is_none());
    world.clock.pass(20 * SECOND + JUST_BEFORE);
    world.sync(&[]);
    world.grant(&host.seat).unwrap();
    world.clock.pass(-JUST_BEFORE);
    assert_eq!(why(world.grant(&host.seat)), "expired/seat");
}

#[test]
fn a_dropped_seat_is_held_for_a_minute_and_taken_back() {
    let world = World::new();
    let host = world.create(Visibility::Invite, 2);
    world.connect(&host.seat, "h");
    let invite = world.invite(&host.seat, 1);
    let guest = world.reserve(&invite.code, "Guest").unwrap();
    let first = world.connect(&guest.seat, "c1");
    world.service.connection_left("c1").unwrap();

    world.clock.pass(MINUTE + JUST_BEFORE);
    world.sync(&["h"]);
    let room = world.room(&host.seat);
    assert_eq!(room.summary.humans, 2, "still theirs");
    assert!(!room.members[1].connected);
    // the invitation is used up and the room full, neither matters
    let second = world.connect(&guest.seat, "c2");
    assert_eq!(second.player_id, first.player_id);
    assert!(second.turn > first.turn);
    assert_eq!(world.room(&host.seat).summary.humans, 2);

    world.service.connection_left("c2").unwrap();
    world.clock.pass(MINUTE);
    assert_eq!(why(world.grant(&guest.seat)), "expired/seat");
    assert_eq!(world.room(&host.seat).summary.humans, 1);
    // this one did connect, so the invitation stays used
    assert_eq!(
        why(world.reserve(&invite.code, "Other")),
        "denied/invite_used"
    );
}

#[test]
fn a_grant_for_a_held_seat_does_not_outlive_it() {
    let world = World::new();
    let host = world.create(Visibility::Invite, 6);
    world.connect(&host.seat, "c1");
    world.service.connection_left("c1").unwrap();
    world.clock.pass(50 * SECOND);
    world.sync(&[]);
    let admission = world
        .service
        .admission(Some(&host.seat.seat_token), &JoinRequest::default())
        .unwrap();
    assert_eq!(admission.grant.expires_in_ms, 10_000);
    world.clock.pass(10 * SECOND);
    assert!(world.admit("c2", &admission.grant.grant).is_none());
}

#[test]
fn a_reconnect_replaces_a_connection_that_is_still_there() {
    let world = World::new();
    let host = world.create(Visibility::Invite, 6);
    world.connect(&host.seat, "old");
    world.connect(&host.seat, "new");
    assert_eq!(world.sync(&["old", "new"]), ["old"]);
    // the old one ending late changes nothing
    world.service.connection_left("old").unwrap();
    let room = world.room(&host.seat);
    assert_eq!(room.summary.humans, 1);
    assert!(room.members[0].connected);
}

#[test]
fn asking_twice_gives_one_seat() {
    let world = World::new();
    let host = world.create(Visibility::Invite, 6);
    let invite = world.invite(&host.seat, 1);
    let first = world.reserve(&invite.code, "Guest").unwrap();
    let again = world.reserve(&invite.code, "Guest").unwrap();
    assert_eq!(first.seat.player_id, again.seat.player_id);
    assert_eq!(again.room.summary.humans, 2);
    // the token of the answer that got lost is no good any more
    assert_eq!(
        why(world.grant(&first.seat)),
        "unauthenticated/seat_invalid"
    );
    world.connect(&again.seat, "c");

    // an account has one seat in a room, wherever it asks from
    let public = World::new();
    let host = public.create(Visibility::Public, 6);
    let room = Target::RoomId(host.room.summary.room_id);
    let account = public
        .sign_in(ProviderName::Discord, "friend")
        .session_token;
    let one = public
        .reserve_as(Some(&account), room.clone(), "Friend")
        .unwrap();
    let two = public
        .reserve_as(Some(&account), room, "Elsewhere")
        .unwrap();
    assert_eq!(one.seat.player_id, two.seat.player_id);
}

#[test]
fn nicknames_are_one_of_a_kind() {
    let world = World::new();
    let host = world.create(Visibility::Invite, 6);
    let invite = world.invite(&host.seat, 5);
    for same in ["Host", "HOST", "Ｈｏｓｔ"] {
        assert_eq!(
            why(world.reserve(&invite.code, same)),
            "conflict/nickname_taken",
            "{same}"
        );
    }
    world.reserve(&invite.code, "Hos").unwrap();
    for bad in ["", " Host", "Ho\u{200B}st", &"x".repeat(33)] {
        assert_eq!(
            why(world.reserve(&invite.code, bad)),
            "invalid_request/nickname"
        );
    }
    // held while its owner is away, and theirs when they come back
    let guest = world.reserve(&invite.code, "Guest").unwrap();
    world.connect(&guest.seat, "c1");
    world.service.connection_left("c1").unwrap();
    assert_eq!(
        why(world.reserve(&invite.code, "guest")),
        "conflict/nickname_taken"
    );
    assert_eq!(world.connect(&guest.seat, "c2").nickname, "Guest");
}

#[test]
fn another_setup_is_refused_and_named() {
    let world = World::new();
    let host = world.create(Visibility::Invite, 6);
    let request = ReserveRequest {
        target: Target::InviteCode(world.invite(&host.seat, 1).code),
        nickname: "Guest".into(),
        compatibility: Compatibility {
            protocol: 1,
            profile: "synthetic-eur-60".into(),
        },
        request_id: "synthetic-request-000001".into(),
        password: None,
    };
    let Err(uprising_service::Fail::Told(error)) = world.service.reserve(None, &request) else {
        panic!("should be refused")
    };
    assert_eq!(error.code, ErrorCode::Incompatible);
    assert_eq!(error.expected, Some(compatibility()));
}

#[test]
fn revoking_an_invitation_ends_what_was_not_used() {
    let world = World::new();
    let host = world.create(Visibility::Invite, 6);
    let invite = world.invite(&host.seat, 3);
    let inside = world.reserve(&invite.code, "Inside").unwrap();
    world.connect(&inside.seat, "c1");
    let waiting = world.reserve(&invite.code, "Waiting").unwrap();
    let grant = world.grant(&waiting.seat).unwrap();
    let request = RevokeInviteRequest {
        invite_id: invite.invite_id,
    };
    let refused = world
        .service
        .revoke_invite(Some(&inside.seat.seat_token), &request);
    assert_eq!(why(refused), "denied/not_host");
    let host_token = Some(host.seat.seat_token.as_str());
    world.service.revoke_invite(host_token, &request).unwrap();

    assert_eq!(
        why(world.reserve(&invite.code, "Late")),
        "denied/invite_revoked"
    );
    assert!(
        world.admit("c2", &grant).is_none(),
        "a grant from it is no good"
    );
    assert_eq!(why(world.grant(&waiting.seat)), "denied/invite_revoked");
    assert!(
        world.room(&inside.seat).members[1].connected,
        "who is in stays"
    );
}

#[test]
fn a_removed_member_is_out() {
    let world = World::new();
    let host = world.create(Visibility::Invite, 6);
    let invite = world.invite(&host.seat, 1);
    let guest = world.reserve(&invite.code, "Guest").unwrap();
    world.connect(&host.seat, "h");
    world.connect(&guest.seat, "g");
    let grant = world.grant(&guest.seat).unwrap();
    let request = PlayerRequest {
        player_id: guest.seat.player_id.clone(),
    };
    let refused = world
        .service
        .remove_member(Some(&guest.seat.seat_token), &request);
    assert_eq!(why(refused), "denied/not_host");
    world
        .service
        .remove_member(Some(&host.seat.seat_token), &request)
        .unwrap();
    assert_eq!(world.sync(&["h", "g"]), ["g"], "the relay hangs up");
    assert!(world.admit("g2", &grant).is_none());
    assert_eq!(why(world.grant(&guest.seat)), "denied/removed");
}

/// Host, then two guests, all connected as `h`, `a` and `b`.
fn three(world: &World) -> [Seat; 3] {
    let host = world.create(Visibility::Invite, 6);
    let invite = world.invite(&host.seat, 2);
    let a = world.reserve(&invite.code, "A").unwrap();
    let b = world.reserve(&invite.code, "B").unwrap();
    // b connects first, but a has sat longer
    for (seat, connection) in [(&host.seat, "h"), (&b.seat, "b"), (&a.seat, "a")] {
        world.connect(seat, connection);
    }
    [host.seat, a.seat, b.seat]
}

fn host_of(world: &World, seat: &Seat) -> (Option<String>, u64) {
    let room = world.room(seat).summary;
    (room.host_id, room.host_epoch)
}

#[test]
fn a_host_who_leaves_is_replaced_at_once_and_the_room_lives_on() {
    let world = World::new();
    let [host, a, b] = three(&world);
    world.service.leave(Some(&host.seat_token)).unwrap();
    assert_eq!(host_of(&world, &b), (Some(a.player_id.clone()), 2));
    assert_eq!(world.sync(&["h", "a", "b"]), ["h"]);
    world.clock.pass(10 * MINUTE);
    world.sync(&["a", "b"]);
    assert_eq!(host_of(&world, &b), (Some(a.player_id.clone()), 2));
    // a guest who became host can invite
    world.invite(&a, 1);
}

#[test]
fn a_lost_host_is_replaced_after_exactly_ten_seconds() {
    let world = World::new();
    let [host, a, b] = three(&world);
    world.service.connection_left("h").unwrap();
    world.clock.pass(10 * SECOND + JUST_BEFORE);
    assert_eq!(host_of(&world, &b), (Some(host.player_id.clone()), 1));
    world.clock.pass(-JUST_BEFORE);
    assert_eq!(host_of(&world, &b), (Some(a.player_id.clone()), 2));
    // coming back doesn't bring the room back
    world.connect(&host, "h2");
    world.clock.pass(MINUTE);
    assert_eq!(host_of(&world, &b), (Some(a.player_id), 2));
}

#[test]
fn a_host_back_in_time_stays_host() {
    let world = World::new();
    let [host, _, b] = three(&world);
    world.service.connection_left("h").unwrap();
    world.clock.pass(10 * SECOND + JUST_BEFORE);
    world.connect(&host, "h2");
    world.clock.pass(MINUTE);
    assert_eq!(host_of(&world, &b), (Some(host.player_id), 1));
}

#[test]
fn with_nobody_to_take_it_a_room_waits_for_a_host() {
    let world = World::new();
    let host = world.create(Visibility::Invite, 6);
    let invite = world.invite(&host.seat, 1);
    world.connect(&host.seat, "h");
    let guest = world.reserve(&invite.code, "Guest").unwrap();
    world.service.leave(Some(&host.seat.seat_token)).unwrap();
    assert_eq!(host_of(&world, &guest.seat), (None, 1));
    world.connect(&guest.seat, "g");
    assert_eq!(
        host_of(&world, &guest.seat),
        (Some(guest.seat.player_id.clone()), 2)
    );
}

#[test]
fn a_room_can_be_handed_over() {
    let world = World::new();
    let [host, a, b] = three(&world);
    let to = |seat: &Seat| PlayerRequest {
        player_id: seat.player_id.clone(),
    };
    let token = Some(host.seat_token.as_str());
    world.service.connection_left("a").unwrap();
    assert_eq!(
        why(world.service.transfer_host(token, &to(&a))),
        "conflict/not_connected"
    );
    world.service.transfer_host(token, &to(&b)).unwrap();
    assert_eq!(host_of(&world, &a), (Some(b.player_id.clone()), 2));
    assert_eq!(
        why(world.service.transfer_host(token, &to(&host))),
        "denied/not_host"
    );
}

#[test]
fn an_empty_room_closes_after_exactly_five_minutes() {
    let world = World::new();
    let host = world.create(Visibility::Invite, 6);
    let codes = [world.invite(&host.seat, 1), {
        let request = CreateInviteRequest {
            uses: 1,
            lasts_ms: 3_600_000,
        };
        world
            .service
            .create_invite(Some(&host.seat.seat_token), &request)
            .unwrap()
    }];
    world.service.leave(Some(&host.seat.seat_token)).unwrap();
    world.clock.pass(5 * MINUTE + JUST_BEFORE);
    let ask = |code: &str| {
        world
            .service
            .resolve_invite(None, &ResolveInviteRequest { code: code.into() })
    };
    ask(&codes[1].code).unwrap();
    world.clock.pass(-JUST_BEFORE);
    world.service.tick().unwrap();
    assert_eq!(why(ask(&codes[1].code)), "not_found/invite");
}

#[test]
fn a_silent_relay_stops_new_grants() {
    let world = World::new();
    let host = world.create(Visibility::Invite, 6);
    world.clock.pass(15 * SECOND + JUST_BEFORE);
    world.grant(&host.seat).unwrap();
    world.clock.pass(-JUST_BEFORE);
    assert_eq!(why(world.grant(&host.seat)), "unavailable/relay_offline");
    world.sync(&[]);
    world.grant(&host.seat).unwrap();
}

#[test]
fn a_connection_the_relay_lost_is_noticed() {
    let world = World::new();
    let [_, a, _] = three(&world);
    // its list may have left before the grant was accepted
    world.sync(&["h", "b"]);
    assert!(world.room(&a).members[1].connected);
    world.clock.pass(5 * SECOND);
    world.sync(&["h", "b"]);
    assert!(!world.room(&a).members[1].connected);
}

#[test]
fn rooms_and_seats_survive_a_restart() {
    let path = std::env::temp_dir().join(format!("uprising-restart-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let world = World::on(Sqlite::open(&path).unwrap());
    let [host, a, _] = three(&world);
    let before = world.room(&host);
    let World { service, clock, .. } = world;
    drop(service);
    let world = World::at(Sqlite::open(&path).unwrap(), clock);
    assert_eq!(world.room(&host), before);
    assert!(world.sync(&["h", "a", "b"]).is_empty());
    world.connect(&a, "a2");
    drop(world);
    std::fs::remove_file(&path).unwrap();
}

// Races: the same thing asked for by many at once, again and again.

const ROUNDS: usize = 20;
const AT_ONCE: usize = 8;

#[test]
fn the_last_seat_goes_to_one() {
    for _ in 0..ROUNDS {
        let world = World::new();
        let host = world.create(Visibility::Invite, 2);
        let invite = world.invite(&host.seat, 16);
        let answers = World::race(AT_ONCE, |at| {
            world.reserve(&invite.code, &format!("Guest {at}"))
        });
        let seated = answers.iter().filter(|answer| answer.is_ok()).count();
        assert_eq!(seated, 1);
        for refused in answers.into_iter().filter(Result::is_err) {
            assert_eq!(why(refused), "full/room");
        }
        assert_eq!(world.room(&host.seat).summary.humans, 2);
    }
}

#[test]
fn a_single_use_code_is_redeemed_once() {
    for _ in 0..ROUNDS {
        let world = World::new();
        let host = world.create(Visibility::Invite, 6);
        let invite = world.invite(&host.seat, 1);
        let answers = World::race(AT_ONCE, |at| {
            world.reserve(&invite.code, &format!("Guest {at}"))
        });
        assert_eq!(answers.iter().filter(|answer| answer.is_ok()).count(), 1);
        for refused in answers.into_iter().filter(Result::is_err) {
            assert_eq!(why(refused), "denied/invite_used");
        }
    }
}

#[test]
fn a_grant_admits_one_connection() {
    for _ in 0..ROUNDS {
        let world = World::new();
        let host = world.create(Visibility::Invite, 6);
        let grant = world.grant(&host.seat).unwrap();
        let admitted = World::race(AT_ONCE, |at| world.admit(&format!("c{at}"), &grant));
        assert_eq!(admitted.iter().flatten().count(), 1);
    }
}

#[test]
fn a_lost_host_is_replaced_once_however_many_notice() {
    for _ in 0..ROUNDS {
        let world = World::new();
        let [host, a, b] = three(&world);
        world.service.connection_left("h").unwrap();
        world.clock.pass(10 * SECOND);
        World::race(AT_ONCE, |at| match at % 4 {
            0 => drop(world.service.tick()),
            1 => drop(world.sync(&["a", "b"])),
            2 => drop(world.room(&b)),
            _ => drop(world.service.leave(Some(&host.seat_token))),
        });
        assert_eq!(host_of(&world, &b), (Some(a.player_id), 2));
    }
}
