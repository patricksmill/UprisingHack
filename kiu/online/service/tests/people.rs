//! Friends, presence, blocking and deleting an account.

mod common;

use common::*;
use serde_json::to_value;
use uprising_contract::*;
use uprising_service::Fail;

fn friends(world: &World, who: &Person) -> FriendsResponse {
    world.service.friends(who.token()).unwrap()
}

fn request(world: &World, from: &Person, code: &str) -> Result<RequestFriendResponse, Fail> {
    let friend_code = code.into();
    let request = RequestFriendRequest { friend_code };
    world.service.request_friend(from.token(), &request)
}

fn answer(world: &World, who: &Person, request_id: &str, accept: bool) -> Result<Done, Fail> {
    let request_id = request_id.into();
    let request = AnswerFriendRequest { request_id, accept };
    world.service.answer_friend(who.token(), &request)
}

fn set(world: &World, who: &Person, hidden: bool, discoverable: bool) {
    let request = SettingsRequest {
        name: None,
        appear_offline: Some(hidden),
        discoverable: Some(discoverable),
    };
    world.service.settings(who.token(), &request).unwrap();
}

fn presence_of(world: &World, viewer: &Person) -> (Presence, bool) {
    let friend = &friends(world, viewer).friends[0];
    (friend.presence, friend.room.is_some())
}

/// The whole answer or error, as a client would get it.
fn told<T: serde::Serialize>(result: Result<T, Fail>) -> serde_json::Value {
    match result {
        Ok(answer) => to_value(answer).unwrap(),
        Err(Fail::Told(error)) => to_value(error).unwrap(),
        Err(Fail::Broken(why)) => panic!("{why}"),
    }
}

#[test]
fn a_friendship_takes_both() {
    let world = World::new();
    let [pit, viridi] = ["Pit", "Viridi"].map(|name| world.person(name));
    assert_eq!(world.person("Pit").code, pit.code, "it is permanent");
    assert_eq!(why(request(&world, &pit, "none")), "not_found/friend_code");
    assert_eq!(
        why(request(&world, &pit, &pit.code)),
        "invalid_request/friend_code"
    );
    let typed = viridi.code.to_lowercase().replace('-', " ");
    assert!(!request(&world, &pit, &typed).unwrap().friends);
    request(&world, &pit, &viridi.code).unwrap();
    assert!(friends(&world, &pit).friends.is_empty());
    let outgoing = &friends(&world, &pit).outgoing;
    assert_eq!(outgoing.len(), 1);
    assert_eq!(outgoing[0].friend_code, viridi.code);
    let id = friends(&world, &viridi).incoming[0].request_id.clone();
    // one can't accept for the other
    assert_eq!(why(answer(&world, &pit, &id, true)), "not_found/request");
    answer(&world, &viridi, &id, true).unwrap();
    assert_eq!(friends(&world, &pit).friends[0].friend_id, viridi.id);
    assert_eq!(friends(&world, &viridi).friends[0].friend_id, pit.id);
    assert_eq!(
        why(request(&world, &pit, &viridi.code)),
        "conflict/already_friends"
    );
    let friend_id = pit.id.clone();
    let remove = FriendRequest { friend_id };
    world
        .service
        .remove_friend(viridi.token(), &remove)
        .unwrap();
    assert!(friends(&world, &pit).friends.is_empty());

    // turned down, taken back, and forgotten
    request(&world, &pit, &viridi.code).unwrap();
    let id = friends(&world, &viridi).incoming[0].request_id.clone();
    answer(&world, &viridi, &id, false).unwrap();
    assert!(friends(&world, &pit).outgoing.is_empty());
    request(&world, &pit, &viridi.code).unwrap();
    let id = friends(&world, &pit).outgoing[0].request_id.clone();
    answer(&world, &pit, &id, false).unwrap();
    assert!(friends(&world, &viridi).incoming.is_empty());
    request(&world, &pit, &viridi.code).unwrap();
    let pit = {
        world.clock.pass(30 * 24 * HOUR);
        world.service.tick().unwrap();
        world.person("Pit")
    };
    assert!(friends(&world, &pit).outgoing.is_empty());
}

#[test]
fn asking_each_other_at_once_makes_one_friendship() {
    let world = World::new();
    let pair = ["Pit", "Viridi"].map(|name| world.person(name));
    let answers = World::race(2, |at| {
        request(&world, &pair[at], &pair[1 - at].code)
            .unwrap()
            .friends
    });
    assert_eq!(answers.iter().filter(|it| **it).count(), 1);
    for who in &pair {
        let list = friends(&world, who);
        assert_eq!(list.friends.len(), 1);
        assert!(list.incoming.is_empty() && list.outgoing.is_empty());
    }
}

#[test]
fn friends_see_whether_somebody_is_there() {
    let world = World::new();
    let [pit, viridi, stranger] = ["Pit", "Viridi", "Stranger"].map(|name| world.person(name));
    world.befriend(&pit, &viridi);
    assert_eq!(presence_of(&world, &viridi), (Presence::Offline, false));
    world.service.presence(pit.token()).unwrap();
    assert_eq!(presence_of(&world, &viridi), (Presence::Online, false));
    world.clock.pass(90 * SECOND - 1);
    assert_eq!(presence_of(&world, &viridi).0, Presence::Online);
    world.clock.pass(1);
    assert_eq!(presence_of(&world, &viridi).0, Presence::Offline);

    world.sync(&[]);
    let (_, private) = world.open(&pit, Visibility::Invite, 4);
    assert_eq!(
        presence_of(&world, &viridi),
        (Presence::InRoom, false),
        "a private room isn't named"
    );
    world.service.leave(token(&private)).unwrap();
    let (_, public) = world.open(&pit, Visibility::Public, 4);
    assert_eq!(presence_of(&world, &viridi), (Presence::InRoom, true));
    assert!(friends(&world, &stranger).friends.is_empty());

    // appearing offline is no different from being it
    world.service.presence(pit.token()).unwrap();
    set(&world, &pit, true, false);
    let hidden = told(world.service.friends(viridi.token()));
    set(&world, &pit, false, false);
    world.service.leave(token(&public)).unwrap();
    world.clock.pass(90 * SECOND);
    assert_eq!(hidden, told(world.service.friends(viridi.token())));
}

/// Everything the blocked one can ask gets the answer of a room, a code or a
/// person that isn't there, or that says nothing.
#[test]
fn the_blocked_one_is_not_told() {
    let world = World::new();
    let [host, blocked, other] = ["Host", "Blocked", "Other"].map(|name| world.person(name));
    let (room, _) = world.open(&host, Visibility::Public, 4);
    let (private, private_seat) = world.open(&host, Visibility::Invite, 4);
    let code = world.invite(&private_seat, 4).code;
    // one they were friends with, who then just isn't any more
    world.block(&host, &blocked);
    assert!(friends(&world, &blocked).friends.is_empty());

    assert!(world.directory(&blocked).is_empty());
    assert!(world
        .service
        .list(blocked.token())
        .unwrap()
        .rooms
        .is_empty());
    assert_eq!(world.directory(&other).len(), 1);
    let nowhere = told(world.enter(&blocked, "r_made-up"));
    assert_eq!(told(world.enter(&blocked, &room)), nowhere);
    assert_eq!(told(world.enter(&blocked, &private)), nowhere);
    let by_code = |code: &str| {
        let target = Target::InviteCode(code.into());
        told(world.reserve_as(blocked.token(), target, "Blocked"))
    };
    assert_eq!(by_code(&code), by_code("0000-0000-0000"));
    let resolve = |code: &str| {
        let code = code.into();
        let request = ResolveInviteRequest { code };
        told(world.service.resolve_invite(blocked.token(), &request))
    };
    assert_eq!(resolve(&code), resolve("0000-0000-0000"));
    let quick = told(world.quick_join(&blocked, &[]));
    assert!(quick.get("offer").is_some());

    // a friend request looks sent, to the end
    let ordinary = told(request(&world, &blocked, &other.code));
    assert_eq!(told(request(&world, &blocked, &host.code)), ordinary);
    assert_eq!(friends(&world, &blocked).outgoing.len(), 2);
    assert!(friends(&world, &host).incoming.is_empty());
    let id = friends(&world, &blocked).outgoing[1].request_id.clone();
    assert_eq!(why(answer(&world, &host, &id, true)), "not_found/request");
    // the one who blocked knows, of course
    assert_eq!(
        why(request(&world, &host, &blocked.code)),
        "conflict/blocked_by_you"
    );
    // and gets into the rooms of the other as little
    let (theirs, _) = world.open(&blocked, Visibility::Public, 4);
    assert_eq!(why(world.enter(&host, &theirs)), "not_found/room");

    let block_id = world.service.blocks(host.token()).unwrap().blocks[0]
        .block_id
        .clone();
    let request = UnblockRequest { block_id };
    assert_eq!(
        why(world.service.unblock(blocked.token(), &request)),
        "not_found/block"
    );
    world.service.unblock(host.token(), &request).unwrap();
    world.enter(&blocked, &room).unwrap();
}

#[test]
fn an_invitation_past_a_block_leads_nowhere() {
    let world = World::new();
    let [host, member, blocked] = ["Host", "Member", "Blocked"].map(|name| world.person(name));
    let (room, _) = world.open(&host, Visibility::Public, 4);
    let seat = world.sit(&member, &room);
    world.block(&host, &blocked);
    world.befriend(&member, &blocked);
    let friend_id = blocked.id.clone();
    let request = FriendRequest { friend_id };
    // the member doesn't get to know, and neither does the blocked one
    let sent = world.service.invite_friend(token(&seat), &request).unwrap();
    let list = world.service.invitations(blocked.token()).unwrap();
    assert!(list.invitations.is_empty());
    let target = Target::InvitationId(sent.invitation_id);
    let answer = world.reserve_as(blocked.token(), target, "Blocked");
    assert_eq!(why(answer), "not_found/invitation");
}

/// Joins somebody else's room by every path, and looks at who is warned.
#[test]
fn in_another_room_only_the_one_who_blocked_is_warned() {
    let world = World::new();
    let [host, blocker, blocked] = ["Host", "Blocker", "Blocked"].map(|name| world.person(name));
    world.befriend(&host, &blocker);
    world.block(&blocker, &blocked);
    let warned = |room: &Room| room.members.iter().filter(|it| it.blocked).count();
    let refuses = |seat: &Seat| {
        let refused = world.grant(seat);
        assert_eq!(
            why(refused),
            "conflict/blocked_player",
            "no grant before a yes"
        );
    };
    let join = |seat: &Seat, seen_revision| {
        let request = JoinRequest { seen_revision };
        world.service.admission(token(seat), &request)
    };
    let leave = |seat: &Seat| {
        world.service.leave(token(seat)).unwrap();
    };

    let (room, host_seat) = world.open(&host, Visibility::Public, 6);
    let blocked_seat = world.sit(&blocked, &room);
    assert!(world.directory(&blocker)[0].blocked_player);
    assert!(!world.directory(&blocked)[0].blocked_player);
    assert!(is_offer(&world, &blocker), "never by quick join");

    // by its ID, by a friend's invitation, in a group, and by code
    let by_id = world.enter(&blocker, &room).unwrap();
    let friend_id = blocker.id.clone();
    let request = FriendRequest { friend_id };
    assert_eq!(warned(&by_id.room), 1);
    refuses(&by_id.seat);
    leave(&by_id.seat);
    let sent = world.service.invite_friend(token(&host_seat), &request);
    let target = Target::InvitationId(sent.unwrap().invitation_id);
    let invited = world
        .reserve_as(blocker.token(), target, "Blocker")
        .unwrap();
    assert_eq!(warned(&invited.room), 1);
    refuses(&invited.seat);
    leave(&invited.seat);
    let request = ReserveGroupRequest {
        room_id: room.clone(),
        friend_ids: vec![host.id.clone()],
        nickname: "Blocker".into(),
        compatibility: compatibility(),
        request_id: "synthetic-request-000001".into(),
        password: None,
    };
    let group = world.service.reserve_group(blocker.token(), &request);
    let group = group.unwrap();
    assert_eq!(warned(&group.room), 1);
    refuses(&group.seat);
    leave(&group.seat);
    let (_, private) = world.open(&host, Visibility::Invite, 6);
    let code = world.invite(&private, 6).code;
    let by_code = |who: &Person| {
        let target = Target::InviteCode(code.clone());
        world.reserve_as(who.token(), target, &who.name).unwrap()
    };
    by_code(&blocked);
    let coded = by_code(&blocker);
    assert_eq!(warned(&coded.room), 1);
    refuses(&coded.seat);

    // the yes is for the room as it was shown
    let again = world.enter(&blocker, &room).unwrap();
    let seen = again.room.summary.revision;
    let newcomer = world.person("Newcomer");
    world.enter(&newcomer, &room).unwrap();
    let old = join(&again.seat, Some(seen));
    assert_eq!(why(old), "conflict/blocked_player");
    let seen = world.room(&again.seat).summary.revision;
    let admission = join(&again.seat, Some(seen)).unwrap();
    world.admit("blocker", &admission.grant.grant).unwrap();
    // once in, reconnecting isn't held up
    world.grant(&again.seat).unwrap();
    // the other two see nothing of it
    assert_eq!(warned(&world.room(&blocked_seat)), 0);
    assert_eq!(warned(&world.room(&host_seat)), 0);
    let text = to_value(world.room(&blocked_seat)).unwrap().to_string();
    assert!(!text.contains("blocked"), "{text}");
}

fn is_offer(world: &World, who: &Person) -> bool {
    matches!(
        world.quick_join(who, &[]).unwrap(),
        QuickJoinResponse::Offer(_)
    )
}

#[test]
fn a_blocked_player_who_comes_later_is_noticed_by_polling() {
    let world = World::new();
    let [host, blocker, blocked] = ["Host", "Blocker", "Blocked"].map(|name| world.person(name));
    world.block(&blocker, &blocked);
    let (room, _) = world.open(&host, Visibility::Public, 6);
    let seat = world.sit(&blocker, &room);
    assert!(world.room(&seat).members.iter().all(|it| !it.blocked));
    let theirs = world.sit(&blocked, &room);
    let seen = world.room(&seat).members;
    let who: Vec<_> = seen.iter().filter(|it| it.blocked).collect();
    assert_eq!(who[0].player_id, theirs.player_id);
    assert!(world.room(&theirs).members.iter().all(|it| !it.blocked));
    // nobody is thrown out
    assert_eq!(world.room(&seat).summary.humans, 3);
}

#[test]
fn quick_join_pairs_nobody_in_a_group_with_somebody_blocked() {
    for direction in [false, true] {
        let world = World::new();
        let [host, leader, friend, second] =
            ["Host", "Leader", "Friend", "Second"].map(|name| world.person(name));
        world.befriend(&leader, &friend);
        world.befriend(&leader, &second);
        let offer = |with: &[&Person]| {
            let answer = world.quick_join(&leader, with).unwrap();
            matches!(answer, QuickJoinResponse::Offer(_))
        };
        let (room, _) = world.open(&host, Visibility::Public, 6);
        let member = world.person("Member");
        world.sit(&member, &room);
        // a member and a friend who is only coming along, either way round
        let pair = match direction {
            true => (&member, &friend),
            false => (&friend, &member),
        };
        let block = world.block(pair.0, pair.1);
        assert!(offer(&[&friend]));
        let block_id = block.block_id;
        world
            .service
            .unblock(pair.0.token(), &UnblockRequest { block_id })
            .unwrap();
        // two of the friends
        world.block(&friend, &second);
        assert!(offer(&[&friend, &second]));
        assert!(!offer(&[&friend]));
    }
}

#[test]
fn blocking_somebody_met_works_for_a_day() {
    let world = World::new();
    let [host, one, two, stranger] =
        ["Host", "One", "Two", "Stranger"].map(|name| world.person(name));
    let (room, _) = world.open(&host, Visibility::Public, 6);
    let first = world.sit(&one, &room);
    let player = |id: &str| BlockRequest::PlayerId(id.into());
    let block = |who: &Person, id: &str| world.service.block(who.token(), &player(id));
    assert_eq!(why(block(&stranger, &first.player_id)), "not_found/player");
    assert_eq!(
        why(block(&one, &first.player_id)),
        "invalid_request/player_id"
    );
    world.clock.pass(1);
    world.service.leave(token(&first)).unwrap();
    // never there at the same time
    world.clock.pass(1);
    let second = world.sit(&two, &room);
    assert_eq!(why(block(&two, &first.player_id)), "not_found/player");
    assert_eq!(block(&host, &first.player_id).unwrap().name, "One");
    world.service.leave(token(&second)).unwrap();
    world.pass(20 * SECOND);
    block(&host, &second.player_id).unwrap();
    assert_eq!(world.service.blocks(host.token()).unwrap().blocks.len(), 2);

    let (_, private) = world.open(&host, Visibility::Invite, 6);
    let guest = world.reserve(&world.invite(&private, 1).code, "Guest");
    let guest = guest.unwrap().seat.player_id;
    assert_eq!(why(block(&host, &guest)), "conflict/guest");
    let third = world.sit(&stranger, &room);
    world.clock.pass(1);
    world.service.leave(token(&third)).unwrap();
    world.clock.pass(24 * HOUR);
    world.service.tick().unwrap();
    assert_eq!(why(block(&host, &third.player_id)), "not_found/player");
}

#[test]
fn a_deleted_account_is_gone_everywhere() {
    let world = World::new();
    let [pit, viridi] = ["Pit", "Viridi"].map(|name| world.person(name));
    world.befriend(&pit, &viridi);
    let (room, host) = world.open(&pit, Visibility::Public, 4);
    let guest = world.sit(&viridi, &room);
    let request = |confirm: &str| {
        let confirm = confirm.into();
        world
            .service
            .delete_account(pit.token(), &DeleteAccountRequest { confirm })
    };
    assert_eq!(why(request("yes")), "invalid_request/confirm");
    world.pass(10 * MINUTE);
    assert_eq!(why(request("delete my account")), "denied/sign_in_again");
    let pit = world.person("Pit");
    let confirm = "delete my account".into();
    let request = DeleteAccountRequest { confirm };
    world.service.delete_account(pit.token(), &request).unwrap();
    let after = world.service.account(pit.token());
    assert_eq!(why(after), "unauthenticated/session_invalid");
    assert_eq!(
        why(world.service.seat_room(token(&host))),
        "unauthenticated/seat_invalid"
    );
    assert!(friends(&world, &viridi).friends.is_empty());
    // the room lives on with another host
    let room = world.room(&guest);
    assert_eq!(room.summary.host_id, Some(guest.player_id));
    // signing in again starts from nothing
    let new = world.person("Pit");
    assert!(new.id != pit.id && new.code != pit.code);
}
