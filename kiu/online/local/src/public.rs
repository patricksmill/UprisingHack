//! Public rooms and friends against a running service, with the test
//! providers' accounts 0 to 2 and the game's own connection at the relay.

use serde_json::json;
use uprising_contract::*;

use crate::client::Client;
use crate::walkthrough::{connected, enter, eventually, refused};

/// Signs in as a test account that starts from nothing.
fn fresh(client: &Client, provider: ProviderName, account: &str) -> FinishSignInResponse {
    let there = client.sign_in(provider, account);
    let request = DeleteAccountRequest {
        confirm: "delete my account".into(),
    };
    let token = Some(there.session_token.as_str());
    let _: Done = client.post("/v1/account/delete", token, &request).unwrap();
    client.sign_in(provider, account)
}

pub fn run(client: &Client, mut say: impl FnMut(&str)) {
    let about: ServiceResponse = client.get("/v1/service", None).unwrap();
    assert_eq!(about.regions[0].region, "us-east");
    let _: CommunitiesResponse = client.get("/v1/communities", None).unwrap();
    let nothing = json!({});
    let [pit, palutena, viridi] =
        ["0", "1", "2"].map(|account| fresh(client, ProviderName::Steam, account));
    let id = |who: &FinishSignInResponse| who.account.account_id.clone();
    let (palutena_id, viridi_id) = (id(&palutena), id(&viridi));
    let [pit, palutena, viridi] = [pit, palutena, viridi].map(|who| who.session_token);
    say("three accounts signed in, each new to the service");

    // hidden for a moment, and shown again
    for appear_offline in [true, false] {
        let request = json!({ "appear_offline": appear_offline });
        let _: AccountResponse = client
            .post("/v1/account/settings", Some(&pit), &request)
            .unwrap();
    }

    // friends are found by their code, a provider's friends list is not offered
    let steam = json!({ "provider": "steam" });
    let not_offered = client.post::<serde_json::Value>("/v1/friends/discover", Some(&pit), &steam);
    assert_eq!(not_offered.unwrap_err().reason, "not_supported");
    let account: AccountResponse = client.get("/v1/account", Some(&palutena)).unwrap();
    let request = RequestFriendRequest {
        friend_code: account.account.profile.unwrap().friend_code,
    };
    let _: RequestFriendResponse = client
        .post("/v1/friends/request", Some(&pit), &request)
        .unwrap();
    let list =
        |session: &str| -> FriendsResponse { client.get("/v1/friends", Some(session)).unwrap() };
    let answer = AnswerFriendRequest {
        request_id: list(&palutena).incoming[0].request_id.clone(),
        accept: true,
    };
    let _: Done = client
        .post("/v1/friends/answer", Some(&palutena), &answer)
        .unwrap();
    let _: Done = client
        .post("/v1/presence", Some(&palutena), &nothing)
        .unwrap();
    assert_eq!(list(&pit).friends[0].presence, Presence::Online);
    say("two found each other through the test Steam, both having agreed to it, and are friends");

    let QuickJoinResponse::Offer(offer) = client.quick_join(&viridi, "Viridi", &[]) else {
        panic!("there is no room yet")
    };
    assert_eq!(offer.capacity, 6);
    let host = client.open(&viridi, "Viridi", Visibility::Public).seat;
    let host_link = enter(client, "join", &host);
    let token = Some(host.seat_token.as_str());
    let room_id = client.room(&host).unwrap().room.summary.room_id;
    let listing = &client.directory(&pit)[0];
    assert_eq!((listing.free, listing.why_not), (5, None));
    assert!(listing.fresh_for_ms > 0);
    say("quick join found nothing and offered a new room, which is in the directory now");

    let group = client.must_quick_join(&pit, "Pit", std::slice::from_ref(&palutena_id));
    let pit_link = enter(client, "join", &group.seat);
    let waiting: InvitationsResponse = client.get("/v1/invitations", Some(&palutena)).unwrap();
    let invitation = &waiting.invitations[0];
    assert!(invitation.seat_for_ms > 50_000);
    let reserve = |session: &str, nickname: &str, target: Target, password: Option<&str>| {
        let request = ReserveRequest {
            target,
            nickname: nickname.into(),
            compatibility: crate::client::compatibility(),
            request_id: format!("synthetic-request-{nickname:-<20}"),
            password: password.map(Into::into),
        };
        client.post::<ReserveResponse>("/v1/reservations", Some(session), &request)
    };
    let target = Target::InvitationId(invitation.invitation_id.clone());
    let seat = reserve(&palutena, "Palutena", target, None).unwrap().seat;
    let palutena_link = enter(client, "join", &seat);
    eventually("three are there", || connected(client, &host) == 3);
    say("quick join took one there and kept a seat for the friend, who took it");

    let refuse_guest = client.reserve(Target::RoomId(room_id.clone()), "Guest");
    refused(refuse_guest, ErrorCode::Denied, "account_required");
    let statistics = json!({ "consent": true });
    let _: StatisticsResponse = client
        .post("/v1/account/statistics", Some(&pit), &statistics)
        .unwrap();
    let started: RoomResponse = client
        .post("/v1/seat/rounds/start", token, &nothing)
        .unwrap();
    let round = started.room.round.unwrap();
    let result = |player: &str, place: Option<u32>| PlayerResult {
        player_id: player.into(),
        outcome: Some(Outcome::Lost),
        place,
        kills: None,
        deaths: None,
        weapon: None,
    };
    let report = ReportRoundRequest {
        round_id: round.round_id,
        mode: Mode::FreeForAll,
        completed: true,
        lasted_ms: None,
        cpus: Some(3),
        players: vec![
            result(&host.player_id, Some(6)),
            result(&group.seat.player_id, Some(2)),
            result(&seat.player_id, None),
        ],
    };
    let states = [&host, &group.seat, &seat].map(|seat| {
        let token = Some(seat.seat_token.as_str());
        let answer: ReportRoundResponse = client
            .post("/v1/seat/rounds/result", token, &report)
            .unwrap();
        answer.state
    });
    assert_eq!(states[2], RoundState::Counted);
    let kept: StatisticsResponse = client.get("/v1/account/statistics", Some(&pit)).unwrap();
    assert_eq!(kept.modes[0].place.total, Some(2));
    assert_eq!(kept.modes[0].kills.total, None, "nobody said");
    let others: StatisticsResponse = client.get("/v1/account/statistics", Some(&viridi)).unwrap();
    assert!(others.modes.is_empty(), "never agreed to any");
    say("a round was reported, counted for the one who agreed to statistics, and unknown stayed unknown");

    let blocked = json!({ "player_id": host.player_id });
    let block: Blocked = client.post("/v1/blocks", Some(&pit), &blocked).unwrap();
    let warned = client.room(&group.seat).unwrap().room;
    assert!(warned.members[0].blocked);
    let theirs = client.room(&host).unwrap().room;
    assert!(theirs.members.iter().all(|member| !member.blocked));
    client.leave(&group.seat).unwrap();
    eventually("the relay hangs up", || !pit_link.open());
    assert!(client.directory(&pit).is_empty());
    let again = reserve(&pit, "Pit", Target::RoomId(room_id.clone()), None);
    refused(again, ErrorCode::NotFound, "room");
    let _: BlocksResponse = client.get("/v1/blocks", Some(&pit)).unwrap();
    let block_id = block.block_id;
    let _: Done = client
        .post(
            "/v1/blocks/remove",
            Some(&pit),
            &UnblockRequest { block_id },
        )
        .unwrap();
    say("one blocked the host, was warned about them alone, left, and no longer sees the room");

    let settings = json!({ "password": "synthetic room password" });
    let _: RoomResponse = client.post("/v1/seat/settings", token, &settings).unwrap();
    let by_id = |password| reserve(&pit, "Pit", Target::RoomId(room_id.clone()), password);
    refused(by_id(None), ErrorCode::Denied, "password_required");
    refused(by_id(Some("wrong")), ErrorCode::Denied, "password_wrong");
    let inside = by_id(Some("synthetic room password")).unwrap().seat;
    let link = client
        .connect(&client.grant("join", &inside).unwrap())
        .unwrap();
    let settings = json!({ "locked": true, "password": "" });
    let _: RoomResponse = client.post("/v1/seat/settings", token, &settings).unwrap();
    client.leave(&inside).unwrap();
    eventually("the relay hangs up", || !link.open());
    refused(by_id(None), ErrorCode::Denied, "locked");
    say("a password let in who knew it, and a lock nobody");

    for seat in [&seat, &host] {
        client.leave(seat).unwrap();
    }
    eventually("the relay hangs up", || {
        !host_link.open() && !palutena_link.open()
    });

    let private = client.open(&pit, "Pit", Visibility::Invite);
    let token = Some(private.seat.seat_token.as_str());
    let code = client.invite(&private.seat, 3);
    let rotate = json!({ "invite_id": code.invite_id });
    let new: CreateInviteResponse = client
        .post("/v1/seat/invites/rotate", token, &rotate)
        .unwrap();
    refused(
        client.redeem(&code.code, "Guest"),
        ErrorCode::NotFound,
        "invite",
    );
    let guest = client.redeem(&new.code, "Guest").unwrap().seat;
    let remove = json!({ "player_id": guest.player_id });
    let _: RoomResponse = client.post("/v1/seat/remove", token, &remove).unwrap();
    refused(
        client.redeem(&new.code, "Guest"),
        ErrorCode::Denied,
        "invite_revoked",
    );
    let invites: ListInvitesResponse = client.get("/v1/seat/invites", token).unwrap();
    assert!(invites.invites[0].revoked);
    say("a new code ended the old one, and a removed guest did not get back on theirs");

    let friend = json!({ "friend_id": palutena_id });
    let sent: SentInvitation = client
        .post("/v1/seat/invite-friend", token, &friend)
        .unwrap();
    let decline = json!({ "invitation_id": sent.invitation_id });
    let _: Done = client
        .post("/v1/invitations/decline", Some(&palutena), &decline)
        .unwrap();
    client.leave(&private.seat).unwrap();
    let host = client.open(&viridi, "Viridi", Visibility::Public).seat;
    let _host_link = enter(client, "join", &host);
    let room_id = client.room(&host).unwrap().room.summary.room_id;
    let group = ReserveGroupRequest {
        room_id,
        friend_ids: vec![palutena_id.clone()],
        nickname: "Pit".into(),
        compatibility: crate::client::compatibility(),
        request_id: "synthetic-request-000001".into(),
        password: None,
    };
    let group: GroupResponse = client
        .post("/v1/reservations/group", Some(&pit), &group)
        .unwrap();
    assert_eq!(group.invitations.len(), 1);
    client.leave(&group.seat).unwrap();
    client.leave(&host).unwrap();
    let _: Done = client
        .post("/v1/friends/remove", Some(&pit), &friend)
        .unwrap();
    assert!(list(&palutena).friends.is_empty());
    assert_ne!(palutena_id, viridi_id);
    say("invitations were declined, a group reserved, and the friendship ended");
}
