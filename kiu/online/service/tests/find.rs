//! The directory, quick join, groups, and what a host decides about who gets in.

mod common;

use common::*;
use uprising_contract::*;
use uprising_service::rules::NoRules;
use uprising_service::sqlite::Sqlite;
use uprising_service::Fail;

fn settings(world: &World, host: &Seat, locked: Option<bool>, password: Option<&str>) -> Room {
    let request = RoomSettingsRequest {
        members_invite: None,
        locked,
        password: password.map(Into::into),
    };
    let answer = world.service.room_settings(token(host), &request);
    answer.unwrap().room
}

fn joined(answer: Result<QuickJoinResponse, Fail>) -> GroupResponse {
    match answer.unwrap() {
        QuickJoinResponse::Joined(joined) => *joined,
        QuickJoinResponse::Offer(_) => panic!("only an offer"),
    }
}

fn is_offer(answer: Result<QuickJoinResponse, Fail>) -> bool {
    matches!(answer.unwrap(), QuickJoinResponse::Offer(_))
}

fn group(world: &World, who: &Person, room: &str, with: &[&Person]) -> Result<GroupResponse, Fail> {
    let request = ReserveGroupRequest {
        room_id: room.into(),
        friend_ids: with.iter().map(|it| it.id.clone()).collect(),
        nickname: who.name.clone(),
        compatibility: compatibility(),
        request_id: format!("synthetic-group-{:-<20}", who.name),
        password: None,
    };
    world.service.reserve_group(who.token(), &request)
}

fn invitations(world: &World, who: &Person) -> Vec<Invitation> {
    world.service.invitations(who.token()).unwrap().invitations
}

fn accept(world: &World, who: &Person, invitation_id: &str) -> Result<ReserveResponse, Fail> {
    let target = Target::InvitationId(invitation_id.into());
    world.reserve_as(who.token(), target, &who.name)
}

fn invite_friend(world: &World, seat: &Seat, friend: &Person) -> Result<SentInvitation, Fail> {
    let friend_id = friend.id.clone();
    let request = FriendRequest { friend_id };
    world.service.invite_friend(token(seat), &request)
}

#[test]
fn the_directory_is_for_accounts_and_says_how_fresh_it_is() {
    let world = World::new();
    let [host, other] = ["Pit", "Viridi"].map(|name| world.person(name));
    let request = DirectoryRequest {
        compatibility: compatibility(),
        mode: None,
        region: None,
    };
    let guest = world.service.directory(None, &request);
    assert_eq!(why(guest), "unauthenticated/session_invalid");

    let waiting = world
        .try_open(&host, Visibility::Public, Mode::LightVsDark, 4)
        .unwrap();
    assert!(world.directory(&other).is_empty(), "nobody is there yet");
    world.connect(&waiting.seat, "host");
    world.open(&host, Visibility::Invite, 4);
    world.clock.pass(400);
    let [listing] = &world.directory(&other)[..] else {
        panic!("one public room")
    };
    assert_eq!((listing.free, listing.why_not), (3, None));
    assert_eq!((listing.age_ms, listing.fresh_for_ms), (400, 14_600));

    let find = |mode, region: Option<&str>| {
        let request = DirectoryRequest {
            mode,
            region: region.map(Into::into),
            ..request.clone()
        };
        let found = world.service.directory(other.token(), &request);
        found.unwrap().listings.len()
    };
    assert_eq!(find(Some(Mode::LightVsDark), Some("us-east")), 1);
    assert_eq!(find(Some(Mode::FreeForAll), None), 0);
    assert_eq!(find(None, Some("eu-west")), 0);

    world.clock.pass(14_599);
    assert_eq!(world.directory(&other)[0].fresh_for_ms, 1);
    world.clock.pass(1);
    assert!(world.directory(&other).is_empty(), "the relay is silent");
    let list = world.service.list(other.token()).unwrap();
    assert!(list.rooms.is_empty());
    let quick = world.quick_join(&other, &[]);
    assert_eq!(why(quick), "unavailable/relay_offline");
}

#[test]
fn a_listing_says_why_it_cannot_be_joined() {
    let world = World::new();
    let [host, guest, late] = ["Pit", "Viridi", "Magnus"].map(|name| world.person(name));
    let (room, seat) = world.open(&host, Visibility::Public, 2);
    let why_not = |who: &Person, protocol, profile: &str| {
        let request = DirectoryRequest {
            compatibility: Compatibility {
                protocol,
                profile: profile.into(),
            },
            mode: None,
            region: None,
        };
        let found = world.service.directory(who.token(), &request).unwrap();
        found.listings[0].why_not
    };
    let usa = "synthetic-usa-60";
    assert_eq!(why_not(&late, 1, usa), None);
    assert_eq!(why_not(&late, 2, usa), Some(WhyNot::Protocol));
    assert_eq!(why_not(&late, 1, "synthetic-eur-60"), Some(WhyNot::Profile));
    let taken = world.sit(&guest, &room);
    assert_eq!(why_not(&late, 1, usa), Some(WhyNot::Full));
    assert_eq!(why_not(&guest, 1, usa), None, "it has a seat there");
    let player_id = taken.player_id;
    let request = PlayerRequest { player_id };
    world.service.remove_member(token(&seat), &request).unwrap();
    assert_eq!(why_not(&guest, 1, usa), Some(WhyNot::Removed));
    settings(&world, &seat, Some(true), None);
    assert_eq!(why_not(&late, 1, usa), Some(WhyNot::Locked));
    // and each is what happens when trying
    assert_eq!(why(world.enter(&late, &room)), "denied/locked");
    assert_eq!(why(world.enter(&guest, &room)), "denied/removed");
}

#[test]
fn quick_join_takes_the_nearest_then_the_fullest_and_offers_a_new_one() {
    let world = World::new();
    let people = ["A", "B", "C", "D", "E"].map(|name| world.person(name));
    assert!(is_offer(world.quick_join(&people[4], &[])));
    let QuickJoinResponse::Offer(offer) = world.quick_join(&people[4], &[]).unwrap() else {
        panic!("no offer")
    };
    assert_eq!((offer.capacity, offer.region.as_str()), (6, "us-east"));

    let (_, first) = world.open(&people[0], Visibility::Public, 3);
    world.clock.pass(10);
    let (fuller, _) = world.open(&people[1], Visibility::Public, 3);
    world.sit(&people[2], &fuller);
    let found = joined(world.quick_join(&people[3], &[]));
    assert_eq!(found.room.summary.room_id, fuller);
    // the answer got lost, and now the room is full
    let again = joined(world.quick_join(&people[3], &[]));
    assert_eq!(again.seat.player_id, found.seat.player_id);
    // the first has seats left, but not for just anybody
    settings(&world, &first, Some(true), None);
    assert!(is_offer(world.quick_join(&people[4], &[])));
    settings(&world, &first, Some(false), Some("synthetic"));
    assert!(is_offer(world.quick_join(&people[4], &[])));
    settings(&world, &first, None, Some(""));
    joined(world.quick_join(&people[4], &[]));
}

#[test]
fn quick_join_takes_only_what_was_certified() {
    let quick = |vanilla: Vec<Compatibility>, protocol, profile: &str| {
        let clock = World::new().clock;
        let store = Sqlite::in_memory().unwrap();
        let world = World::with(store, clock, Box::new(NoRules), |setup| {
            setup.vanilla = vanilla;
        });
        let request = QuickJoinRequest {
            mode: Mode::FreeForAll,
            compatibility: Compatibility {
                protocol,
                profile: profile.into(),
            },
            nickname: "Pit".into(),
            latencies: Vec::new(),
            friend_ids: Vec::new(),
            request_id: "synthetic-request-000001".into(),
        };
        let pit = world.person("Pit");
        why(world.service.quick_join(pit.token(), &request))
    };
    let usa = "synthetic-usa-60";
    assert_eq!(quick(vec![], 1, usa), "unavailable/no_vanilla_profiles");
    assert_eq!(quick(vec![compatibility()], 1, usa), "nothing wrong");
    // each has to be on the list as a pair
    assert_eq!(quick(vec![compatibility()], 2, usa), "denied/not_vanilla");
    assert_eq!(quick(vec![compatibility()], 1, "x"), "denied/not_vanilla");
}

#[test]
fn quick_joins_at_once_never_overfill() {
    let world = World::new();
    let host = world.person("Host");
    let (room, seat) = world.open(&host, Visibility::Public, 6);
    let people: Vec<Person> = (0..12).map(|at| world.person(&format!("P{at}"))).collect();
    let answers = World::race(12, |at| world.quick_join(&people[at], &[]).unwrap());
    let joined = answers
        .iter()
        .filter(|answer| matches!(answer, QuickJoinResponse::Joined(_)));
    assert_eq!(joined.count(), 5);
    let summary = world.room(&seat).summary;
    assert_eq!((summary.room_id, summary.humans), (room, 6));
}

#[test]
fn groups_at_once_get_all_seats_or_none() {
    let world = World::new();
    let host = world.person("Host");
    let (room, seat) = world.open(&host, Visibility::Public, 6);
    let groups: Vec<[Person; 3]> = (0..4)
        .map(|at| {
            let group = ["a", "b", "c"].map(|name| world.person(&format!("{name}{at}")));
            world.befriend(&group[0], &group[1]);
            world.befriend(&group[0], &group[2]);
            group
        })
        .collect();
    let answers = World::race(4, |at| {
        let [leader, one, two] = &groups[at];
        why(group(&world, leader, &room, &[one, two]))
    });
    let in_it = answers.iter().filter(|it| *it == "nothing wrong").count();
    let full = answers.iter().filter(|it| *it == "full/room").count();
    assert_eq!((in_it, full), (1, 3), "{answers:?}");
    let listing = &world.directory(&host)[0];
    assert_eq!((listing.room.humans, listing.free), (2, 2));
    // the friends take their own seats, a stranger only what is left
    let at = answers.iter().position(|it| it == "nothing wrong").unwrap();
    let strangers = ["X", "Y", "Z"].map(|name| world.person(name));
    world.enter(&strangers[0], &room).unwrap();
    world.enter(&strangers[1], &room).unwrap();
    assert_eq!(why(world.enter(&strangers[2], &room)), "full/room");
    for friend in &groups[at][1..] {
        let [invitation] = &invitations(&world, friend)[..] else {
            panic!("one invitation")
        };
        assert_eq!(
            invitation.name,
            format!("Player {}", &groups[at][0].code[..4])
        );
        accept(&world, friend, &invitation.invitation_id).unwrap();
    }
    assert_eq!(world.room(&seat).summary.humans, 6);
}

#[test]
fn a_kept_seat_is_free_after_a_minute_or_a_no() {
    let world = World::new();
    let [host, leader, friend, other] =
        ["Host", "Leader", "Friend", "Other"].map(|name| world.person(name));
    world.befriend(&leader, &friend);
    let (room, _) = world.open(&host, Visibility::Public, 3);
    let sent = group(&world, &leader, &room, &[&friend]).unwrap();
    world.connect(&sent.seat, "leader");
    assert_eq!(sent.invitations[0].seat_for_ms, 60_000);
    assert_eq!(why(world.enter(&other, &room)), "full/room");
    let decline = DeclineInvitationRequest {
        invitation_id: sent.invitations[0].invitation_id.clone(),
    };
    // it is not for others to decline
    let not_theirs = world.service.decline_invitation(other.token(), &decline);
    assert_eq!(why(not_theirs), "not_found/invitation");
    let declined = world.service.decline_invitation(friend.token(), &decline);
    declined.unwrap();
    let seat = world.enter(&other, &room).unwrap().seat;
    world.service.leave(token(&seat)).unwrap();

    group(&world, &leader, &room, &[&friend]).unwrap();
    world.pass(30 * SECOND);
    // asking again doesn't keep it for longer
    let again = group(&world, &leader, &room, &[&friend]).unwrap();
    assert_eq!(again.invitations[0].seat_for_ms, 30_000);
    world.pass(30 * SECOND - 1);
    assert_eq!(why(world.enter(&other, &room)), "full/room");
    world.pass(1);
    world.enter(&other, &room).unwrap();
    // the invitation is still good, only the seat went
    let [invitation] = &invitations(&world, &friend)[..] else {
        panic!("one invitation")
    };
    assert_eq!(invitation.seat_for_ms, 0);
    let late = accept(&world, &friend, &invitation.invitation_id);
    assert_eq!(why(late), "full/room");
}

#[test]
fn a_group_brings_nobody_in_who_could_not_come_alone() {
    let world = World::new();
    let [host, leader, removed] = ["Host", "Leader", "Removed"].map(|name| world.person(name));
    world.befriend(&leader, &removed);
    let (room, seat) = world.open(&host, Visibility::Public, 6);
    let player_id = world.sit(&removed, &room).player_id;
    let request = PlayerRequest { player_id };
    world.service.remove_member(token(&seat), &request).unwrap();
    // the leader doesn't get to know
    let sent = group(&world, &leader, &room, &[&removed]).unwrap();
    let invitation = &sent.invitations[0].invitation_id;
    assert_eq!(why(accept(&world, &removed, invitation)), "denied/removed");
    let stranger = world.person("Stranger");
    let not_friends = group(&world, &leader, &room, &[&stranger]);
    assert_eq!(why(not_friends), "not_found/friend");
    assert_eq!(
        why(accept(&world, &stranger, invitation)),
        "not_found/invitation"
    );
    let guest = world.reserve_as(None, Target::InvitationId(invitation.clone()), "Guest");
    assert_eq!(why(guest), "not_found/invitation");
}

#[test]
fn only_friends_of_the_host_get_into_a_friends_room() {
    let world = World::new();
    let [host, friend, heir, stranger] =
        ["Host", "Friend", "Heir", "Stranger"].map(|name| world.person(name));
    world.befriend(&host, &friend);
    world.befriend(&host, &heir);
    let (room, seat) = world.open(&host, Visibility::Friends, 4);
    assert_eq!(world.directory(&friend).len(), 1);
    assert!(world.directory(&stranger).is_empty());
    assert!(world.service.list(friend.token()).unwrap().rooms.is_empty());
    assert_eq!(why(world.enter(&stranger, &room)), "not_found/room");
    let guest = world.reserve_as(None, Target::RoomId(room.clone()), "Guest");
    assert_eq!(why(guest), "not_found/room");
    let codes = CreateInviteRequest {
        uses: 1,
        lasts_ms: HOUR as u64,
    };
    let code = world.service.create_invite(token(&seat), &codes);
    assert_eq!(why(code), "conflict/friends_room");

    // it says a friend is there, unless that friend doesn't want it said
    let hide = SettingsRequest {
        name: None,
        appear_offline: Some(true),
        discoverable: None,
    };
    world.service.settings(host.token(), &hide).unwrap();
    assert!(world.directory(&friend).is_empty());

    // whose friends get in follows the host
    let heir_seat = world.sit(&heir, &room);
    world.service.leave(token(&seat)).unwrap();
    assert_eq!(
        world.room(&heir_seat).summary.host_id,
        Some(heir_seat.player_id)
    );
    assert_eq!(why(world.enter(&friend, &room)), "not_found/room");
}

#[test]
fn a_host_invites_friends_by_name() {
    let world = World::new();
    let [host, friend, other] = ["Host", "Friend", "Other"].map(|name| world.person(name));
    world.befriend(&host, &friend);
    let (_, seat) = world.open(&host, Visibility::Invite, 4);
    settings(&world, &seat, None, Some("synthetic"));
    let sent = invite_friend(&world, &seat, &friend).unwrap();
    assert_eq!((sent.expires_in_ms, sent.seat_for_ms), (600_000, 0));
    assert_eq!(
        why(invite_friend(&world, &seat, &other)),
        "not_found/friend"
    );
    // the host's word stands for the password
    let inside = accept(&world, &friend, &sent.invitation_id).unwrap();
    assert_eq!(
        why(invite_friend(&world, &inside.seat, &host)),
        "denied/not_host"
    );
    world.connect(&inside.seat, "friend");
    // thrown out, and the old invitation is no way back
    let player_id = inside.seat.player_id;
    let request = PlayerRequest { player_id };
    world.service.remove_member(token(&seat), &request).unwrap();
    let back = accept(&world, &friend, &sent.invitation_id);
    assert_eq!(why(back), "not_found/invitation");
    // until the host asks again
    let sent = invite_friend(&world, &seat, &friend).unwrap();
    world.clock.pass(10 * MINUTE - 1);
    world.sync(&[&format!("c-{}", seat.player_id)]);
    accept(&world, &friend, &sent.invitation_id).unwrap();
    world.clock.pass(1);
    let late = accept(&world, &friend, &sent.invitation_id);
    assert_eq!(why(late), "not_found/invitation");
}

#[test]
fn a_removed_guest_does_not_come_back_on_the_same_code() {
    let world = World::new();
    let host = world.person("Host");
    let (_, seat) = world.open(&host, Visibility::Invite, 6);
    let code = world.invite(&seat, 5).code;
    let kept = world.reserve(&code, "Kept").unwrap().seat;
    world.connect(&kept, "kept");
    let guest = world.reserve(&code, "Guest").unwrap().seat;
    world.connect(&guest, "guest");
    let remove = |seat_of: &Seat| {
        let player_id = seat_of.player_id.clone();
        let request = PlayerRequest { player_id };
        world.service.remove_member(token(&seat), &request).unwrap();
    };
    remove(&guest);
    for nickname in ["Guest", "Somebody else"] {
        let back = world.reserve(&code, nickname);
        assert_eq!(why(back), "denied/invite_revoked");
    }
    let invites = world.service.list_invites(token(&seat)).unwrap().invites;
    assert!(invites[0].revoked);
    assert!(world
        .room(&kept)
        .members
        .iter()
        .any(|it| it.nickname == "Kept"));
    // what can't be prevented: a guest is nobody, so another code is another guest
    let another = world.invite(&seat, 5).code;
    world.reserve(&another, "Guest").unwrap();

    // an account is somebody, whatever it comes with
    let viridi = world.person("Viridi");
    let with = |code: &str| {
        let target = Target::InviteCode(code.into());
        world.reserve_as(viridi.token(), target, "Viridi")
    };
    remove(&with(&another).unwrap().seat);
    let third = world.invite(&seat, 5).code;
    assert_eq!(why(with(&third)), "denied/removed");
}

#[test]
fn locking_keeps_out_everybody_new() {
    let world = World::new();
    let [host, member, friend] = ["Host", "Member", "Friend"].map(|name| world.person(name));
    world.befriend(&host, &friend);
    let (room, seat) = world.open(&host, Visibility::Public, 4);
    let inside = world.sit(&member, &room);
    world.befriend(&member, &friend);
    group(&world, &member, &room, &[&friend]).unwrap();
    assert!(settings(&world, &seat, Some(true), None).summary.locked);
    let sent = invite_friend(&world, &seat, &friend).unwrap();
    assert_eq!(sent.seat_for_ms, 0, "kept seats are given up");
    let locked = accept(&world, &friend, &sent.invitation_id);
    assert_eq!(why(locked), "denied/locked");
    // a member who dropped comes back
    let there = format!("c-{}", inside.player_id);
    world.online.lock().unwrap().retain(|name| *name != there);
    world.pass(6 * SECOND);
    let taken = world.enter(&member, &room).unwrap().seat;
    world.connect(&taken, "again");
    let request = RoomSettingsRequest {
        members_invite: None,
        locked: Some(false),
        password: None,
    };
    let not_host = world.service.room_settings(token(&taken), &request);
    assert_eq!(why(not_host), "denied/not_host");
    settings(&world, &seat, Some(false), None);
    accept(&world, &friend, &sent.invitation_id).unwrap();
}

#[test]
fn a_password_is_asked_for_and_kept_as_a_hash() {
    let world = World::new();
    let [host, member] = ["Host", "Member"].map(|name| world.person(name));
    let (room, seat) = world.open(&host, Visibility::Public, 4);
    assert!(
        settings(&world, &seat, None, Some("Synthetic 1"))
            .summary
            .password
    );
    let try_with = |password: Option<&str>| {
        let request = ReserveRequest {
            target: Target::RoomId(room.clone()),
            nickname: "Member".into(),
            compatibility: compatibility(),
            request_id: "synthetic-request-000001".into(),
            password: password.map(Into::into),
        };
        world.service.reserve(member.token(), &request)
    };
    assert_eq!(why(try_with(None)), "denied/password_required");
    assert_eq!(why(try_with(Some("synthetic 1"))), "denied/password_wrong");
    let inside = try_with(Some("Synthetic 1")).unwrap().seat;
    world.connect(&inside, "member");
    // a new one is for new people
    settings(&world, &seat, None, Some("Synthetic 2"));
    world.grant(&inside).unwrap();
    world.service.leave(token(&inside)).unwrap();
    assert_eq!(why(try_with(Some("Synthetic 1"))), "denied/password_wrong");
    settings(&world, &seat, None, Some(""));
    try_with(None).unwrap();
}

#[test]
fn a_new_code_ends_the_old_one() {
    let world = World::new();
    let host = world.person("Host");
    let (_, seat) = world.open(&host, Visibility::Invite, 4);
    let first = world.invite(&seat, 2);
    world.reserve(&first.code, "One").unwrap();
    let request = RevokeInviteRequest {
        invite_id: first.invite_id.clone(),
    };
    let second = world.service.rotate_invite(token(&seat), &request).unwrap();
    assert_eq!(second.invite_id, first.invite_id);
    assert_eq!(why(world.reserve(&first.code, "Two")), "not_found/invite");
    let two = world.reserve(&second.code, "Two").unwrap().seat;
    assert_eq!(
        why(world.reserve(&second.code, "Three")),
        "denied/invite_used"
    );
    let not_host = world.service.rotate_invite(token(&two), &request);
    assert_eq!(why(not_host), "denied/not_host");
}

#[test]
fn a_guest_gets_into_nothing_but_an_invite_room() {
    let world = World::new();
    let [host, friend] = ["Host", "Friend"].map(|name| world.person(name));
    world.befriend(&host, &friend);
    let (room, seat) = world.open(&host, Visibility::Public, 4);
    let sent = invite_friend(&world, &seat, &friend).unwrap();
    let by_id = world.reserve_as(None, Target::RoomId(room.clone()), "Guest");
    assert_eq!(why(by_id), "denied/account_required");
    let invitation = Target::InvitationId(sent.invitation_id);
    let invited = world.reserve_as(None, invitation, "Guest");
    assert_eq!(why(invited), "not_found/invitation");
    let quick = QuickJoinRequest {
        mode: Mode::LightVsDark,
        compatibility: compatibility(),
        nickname: "Guest".into(),
        latencies: Vec::new(),
        friend_ids: Vec::new(),
        request_id: "synthetic-request-000001".into(),
    };
    let no_account = "unauthenticated/session_invalid";
    assert_eq!(why(world.service.quick_join(None, &quick)), no_account);
    let request = ReserveGroupRequest {
        room_id: room,
        friend_ids: vec![friend.id.clone()],
        nickname: "Guest".into(),
        compatibility: compatibility(),
        request_id: "synthetic-request-000001".into(),
        password: None,
    };
    assert_eq!(why(world.service.reserve_group(None, &request)), no_account);
    // a guest's seat elsewhere is good for nothing here, at the relay either
    let (_, private) = world.open(&host, Visibility::Invite, 4);
    let guest = world.reserve(&world.invite(&private, 1).code, "Guest");
    let grant = world.grant(&guest.unwrap().seat).unwrap();
    let admitted = world.admit("guest", &grant).unwrap();
    assert_eq!(admitted.room_id, world.room(&private).summary.room_id);
    for made_up in ["", "kiug_", "kiug_made-up"] {
        assert!(world.admit("made-up", made_up).is_none());
    }
}
