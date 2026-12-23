//! A private session from the first sign-in to the last guest leaving, against
//! a running service, with the game's own `room::Connection` at the relay.

use std::time::{Duration, Instant};

use room_conformance::room::{Connection, BROADCAST};
use uprising_contract::*;

use crate::client::{Answer, Client};

pub fn eventually(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < end, "never happened: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Joins or reconnects, and connects.
pub fn enter(client: &Client, operation: &str, seat: &Seat) -> Connection {
    client
        .connect(&client.grant(operation, seat).unwrap())
        .unwrap()
}

fn sees(connection: &Connection, nicknames: &[&str]) {
    eventually(&format!("a list of {nicknames:?}"), || {
        let members = connection.members();
        members
            .iter()
            .map(|member| member.nickname.as_str())
            .eq(nicknames.iter().copied())
    });
}

pub(crate) fn refused<T>(answer: Answer<T>, code: ErrorCode, reason: &str) {
    let error = answer.err().expect("should be refused");
    assert_eq!((error.code, error.reason.as_str()), (code, reason));
}

pub(crate) fn connected(client: &Client, seat: &Seat) -> usize {
    let room = client.room(seat).unwrap().room;
    room.members
        .iter()
        .filter(|member| member.connected)
        .count()
}

pub fn run(client: &Client, mut say: impl FnMut(&str)) {
    let account = client.sign_in(ProviderName::Steam, "0");
    let session = account.session_token.as_str();
    let host = client.create(session, Visibility::Invite).seat;
    let host_link = enter(client, "join", &host);
    say("an account signed in, made a private room and connected");

    let invite = client.invite(&host, 1);
    let guest = client.redeem(&invite.code, "Guest").unwrap().seat;
    let admission = client.grant("join", &guest).unwrap();
    let first = client.connect(&admission).unwrap();
    sees(&host_link, &["Host", "Guest"]);
    say("a guest without an account redeemed the code and joined");

    refused(
        client.redeem(&invite.code, "Second"),
        ErrorCode::Denied,
        "invite_used",
    );
    assert!(client.connect(&admission).is_err(), "a used grant");
    say("the used code and the used grant were refused");

    let (from, to) = (host_link.link(), first.link());
    from.send(BROADCAST, b"synthetic packet".to_vec());
    let mut got = Vec::new();
    eventually("the packet", || {
        got.extend(to.receive());
        !got.is_empty()
    });
    assert_eq!(got, [(host_link.mac(), b"synthetic packet".to_vec())]);
    say("a packet went from one to the other");

    let old_mac = first.mac();
    drop(first);
    eventually("the drop is noticed", || connected(client, &host) == 1);
    let room = client.room(&host).unwrap().room;
    assert_eq!(room.summary.humans, 2, "the seat is held");
    let second = enter(client, "reconnect", &guest);
    assert_ne!(second.mac(), old_mac);
    sees(&host_link, &["Host", "Guest"]);
    let room = client.room(&host).unwrap().room;
    assert_eq!(room.summary.humans, 2, "and it is the same one");
    say("the guest dropped, the seat was held, and they reconnected to it");

    // what Discord would hand to whoever is accepted, and nothing else
    let shown = client.party(&host, None);
    let secret = shown.secret.filter(|_| shown.joinable).unwrap();
    let service: ServiceResponse = client.get("/v1/service", None).unwrap();
    assert_eq!(secret.split('.').nth(1), Some(service.service_id.as_str()));
    let look = ResolvePartyRequest {
        secret: secret.clone(),
    };
    let found: ResolvePartyResponse = client.post("/v1/parties/resolve", None, &look).unwrap();
    assert_eq!(found.room.humans, 2);
    let from_discord = client
        .reserve(Target::PartySecret(secret.clone()), "Discord")
        .unwrap()
        .seat;
    let third = enter(client, "join", &from_discord);
    sees(&host_link, &["Host", "Guest", "Discord"]);
    let kept = client.party(&host, Some(&secret));
    assert!(kept.secret.as_ref() == Some(&secret) && kept.humans == 3);
    client.leave(&from_discord).unwrap();
    eventually("the relay hangs up on them", || !third.open());
    say("somebody came with a party secret, as from Discord, and left again");

    let invite = client.invite(&host, 5);
    let waiting = client.redeem(&invite.code, "Waiting").unwrap().seat;
    let unused = client.grant("join", &waiting).unwrap();
    let revoke = RevokeInviteRequest {
        invite_id: invite.invite_id,
    };
    let _: RoomResponse = client
        .post("/v1/seat/invites/revoke", Some(&host.seat_token), &revoke)
        .unwrap();
    refused(
        client.redeem(&invite.code, "Late"),
        ErrorCode::Denied,
        "invite_revoked",
    );
    assert!(
        client.connect(&unused).is_err(),
        "a grant from a revoked code"
    );
    let ended = client.reserve(Target::PartySecret(secret), "Late");
    refused(ended, ErrorCode::Expired, "party");
    say("a revoked code was refused, and so was a grant from it");

    let public = client.create(session, Visibility::Public);
    let room_id = public.room.summary.room_id;
    refused(
        client.reserve(Target::RoomId(room_id), "Guest"),
        ErrorCode::Denied,
        "account_required",
    );
    for made_up in ["", "kiug_made-up", session, guest.seat_token.as_str()] {
        assert!(client
            .connect_as(&unused.grant.relay, "Guest", made_up)
            .is_err());
    }
    say("the guest got into no public room, neither by the service nor at the relay");

    client.leave(&host).unwrap();
    eventually("the relay hangs up on the host", || !host_link.open());
    let room = client.room(&guest).unwrap().room;
    assert_eq!(room.summary.host_id.as_ref(), Some(&guest.player_id));
    assert_eq!(room.summary.host_epoch, 2);
    assert!(second.open());
    say("the host left, the guest owns the room now, once");

    client.leave(&guest).unwrap();
    eventually("the relay hangs up on the guest", || !second.open());
    client.leave(&public.seat).unwrap();
    let _: Done = client
        .post("/v1/session/end", Some(session), &serde_json::json!({}))
        .unwrap();
    say("everyone left and the account signed out");
}
