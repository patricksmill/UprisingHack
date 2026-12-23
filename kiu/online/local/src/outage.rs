//! What players notice when the service or the relay goes away and comes back.
//! Somebody else has to stop and start it, once these say `ready`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use room_conformance::room::{Connection, Link, BROADCAST};
use uprising_contract::{ProviderName, Seat, Visibility};

use crate::client::Client;
use crate::walkthrough::{enter, eventually};

/// for whoever stops and starts it
const PATIENCE: Duration = Duration::from_secs(90);

fn wait(what: &str, mut done: impl FnMut() -> bool) -> Duration {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < PATIENCE, "never happened: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
    start.elapsed()
}

fn two_players(client: &Client) -> [(Seat, Connection); 2] {
    let session = client.sign_in(ProviderName::Steam, "0").session_token;
    let host = client.create(&session, Visibility::Invite).seat;
    let guest = client.invite(&host, 1).code;
    let guest = client.redeem(&guest, "Guest").unwrap().seat;
    [host, guest].map(|seat| {
        let connection = enter(client, "join", &seat);
        (seat, connection)
    })
}

/// Sends sixty packets a second until told to stop. Says how many arrived and the
/// longest time without one.
fn play(from: &Link, to: &Link, stop: &AtomicBool) -> (u32, Duration) {
    let (mut sent, mut got) = (0_u32, 0_u32);
    let (mut last, mut longest) = (Instant::now(), Duration::ZERO);
    while !stop.load(Ordering::Relaxed) || got < sent {
        if !stop.load(Ordering::Relaxed) {
            from.send(BROADCAST, sent.to_le_bytes().to_vec());
            sent += 1;
        }
        for (_, body) in to.receive() {
            assert_eq!(body, got.to_le_bytes(), "each once and in order");
            got += 1;
            longest = longest.max(last.elapsed());
            last = Instant::now();
        }
        assert!(last.elapsed() < Duration::from_secs(5), "packets stopped");
        std::thread::sleep(Duration::from_millis(16));
    }
    (got, longest)
}

/// The service stops and starts again: nobody in a room may notice.
pub fn of_service(client: &Client, mut say: impl FnMut(&str)) {
    let [(host, first), (_, second)] = two_players(client);
    let (from, to) = (first.link(), second.link());
    let stop = AtomicBool::new(false);
    let (gone, (got, longest)) = std::thread::scope(|scope| {
        let playing = scope.spawn(|| play(&from, &to, &stop));
        // or the other never ends when something here panics
        let _stop = Stop(&stop);
        say("ready");
        wait("the service stops", || !client.answers());
        say("the service is gone");
        let gone = wait("the service starts", || client.answers());
        eventually("the room is whole", || {
            let room = client.try_room(&host);
            room.is_some_and(|room| room.members.iter().filter(|it| it.connected).count() == 2)
        });
        // one invitation and one seat, asked for again as slowly as a client would: the
        // relay hears of the service only once a second, and the limits are real
        let code = client.invite(&host, 1).code;
        let mut seat = None;
        wait("somebody new can come", || {
            if seat.is_none() {
                seat = client.redeem(&code, "Late").ok().map(|answer| answer.seat);
            }
            let came = seat
                .as_ref()
                .is_some_and(|seat| client.grant("join", seat).is_ok());
            if !came {
                std::thread::sleep(Duration::from_millis(500));
            }
            came
        });
        stop.store(true, Ordering::Relaxed);
        (gone, playing.join().unwrap())
    });
    assert!(first.open() && second.open(), "somebody was dropped");
    say(&format!(
        "the service was gone for {gone:.1?}; {got} packets were sent and arrived all the while, the \
         longest time without one was {longest:.0?}; the room is whole and takes new players"
    ));
}

struct Stop<'a>(&'a AtomicBool);

impl Drop for Stop<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// The relay stops and starts again: everybody is cut off, and gets their seat back.
pub fn of_relay(client: &Client, mut say: impl FnMut(&str)) {
    let players = two_players(client);
    say("ready");
    wait("the relay stops", || {
        players.iter().all(|(_, connection)| !connection.open())
    });
    say("the relay is gone");
    let start = Instant::now();
    let back = players.map(|(seat, _)| {
        let mut back = None;
        wait("the seat is taken again", || {
            let admission = client.grant("reconnect", &seat).ok();
            back = admission.and_then(|admission| client.connect(&admission).ok());
            back.is_some()
        });
        (seat, back.unwrap())
    });
    let took = start.elapsed();
    let room = client.room(&back[0].0).unwrap().room;
    let members: Vec<_> = room.members.iter().map(|it| &it.player_id).collect();
    let seats: Vec<_> = back.iter().map(|(seat, _)| &seat.player_id).collect();
    assert_eq!(members, seats, "the same seats");
    let (from, to) = (back[0].1.link(), back[1].1.link());
    from.send(BROADCAST, b"synthetic".to_vec());
    eventually("a packet", || !to.receive().is_empty());
    say(&format!(
        "both had their seats back {took:.1?} after it was gone"
    ));
}
