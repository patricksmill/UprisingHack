//! Rooms full of the game's own client, each sending like a console would.
//!
//! **Assumed, not measured:** nobody has recorded what the game sends. A console sends
//! at most 0x5C6 bytes in a packet (`MAX_SEND` in `services/uds.rs`), and the game runs
//! at 60 frames a second, so 60 of the largest packets a second to everybody is about
//! the most to expect.

use std::time::{Duration, Instant};

use room_conformance::room::{Connection, BROADCAST};

pub const LARGEST: usize = 0x5C6;
const HEADER: usize = 20;

#[derive(Debug, Clone, Copy)]
pub struct Traffic {
    pub seconds: u64,
    /// packets a second of each player, to everybody else in the room
    pub rate: u32,
    pub bytes: usize,
    /// look for packets all the time, for exact latencies; takes a core for each player
    pub exact: bool,
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub players: usize,
    pub sent: u64,
    pub wanted: u64,
    pub received: u64,
    /// from another room
    pub foreign: u64,
    pub out_of_order: u64,
    /// one way, from one client's send to the other's receive, sorted
    pub latencies: Vec<Duration>,
}

impl Outcome {
    pub fn at(&self, share: f64) -> Duration {
        let last = self.latencies.len().saturating_sub(1);
        let at = (last as f64 * share).round() as usize;
        self.latencies.get(at).copied().unwrap_or_default()
    }

    pub fn is_good(&self) -> bool {
        self.wanted > 0
            && self.received == self.wanted
            && self.foreign == 0
            && self.out_of_order == 0
    }

    pub fn line(&self) -> String {
        format!(
            "{} players, {} packets sent, {} of {} received, {} from other rooms, {} out of order; \
             one way p50 {:.2?}, p95 {:.2?}, p99 {:.2?}, most {:.2?}",
            self.players,
            self.sent,
            self.received,
            self.wanted,
            self.foreign,
            self.out_of_order,
            self.at(0.5),
            self.at(0.95),
            self.at(0.99),
            self.at(1.0),
        )
    }
}

fn field(body: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(body[at..at + 4].try_into().unwrap())
}

/// One player: sends on time and takes what comes, until everything has arrived.
fn play(
    connection: &Connection,
    (room, player, others): (u32, u32, u64),
    traffic: Traffic,
    start: Instant,
) -> Outcome {
    let link = connection.link();
    let packets = traffic.seconds * u64::from(traffic.rate);
    let every = Duration::from_secs(1) / traffic.rate;
    // not all in the same instant
    let start_at = start + every / 6 * (player % 6);
    let mut outcome = Outcome {
        players: 1,
        wanted: packets * others,
        ..Outcome::default()
    };
    let mut last = vec![None; 64];
    let mut body = vec![0x5A; traffic.bytes.max(HEADER)];
    let end = start_at + Duration::from_secs(traffic.seconds) + Duration::from_secs(5);
    while Instant::now() < end && (outcome.sent < packets || outcome.received < outcome.wanted) {
        let due = start_at + every * outcome.sent as u32;
        if outcome.sent < packets && Instant::now() >= due {
            body[..4].copy_from_slice(&room.to_le_bytes());
            body[4..8].copy_from_slice(&player.to_le_bytes());
            body[8..12].copy_from_slice(&(outcome.sent as u32).to_le_bytes());
            let now = start.elapsed().as_nanos() as u64;
            body[12..20].copy_from_slice(&now.to_le_bytes());
            link.send(BROADCAST, body.clone());
            outcome.sent += 1;
        }
        for (_, body) in link.receive() {
            let now = start.elapsed();
            if field(&body, 0) != room {
                outcome.foreign += 1;
                continue;
            }
            let (from, number) = (field(&body, 4) as usize, field(&body, 8));
            if last[from].is_some_and(|last| number != last + 1) {
                outcome.out_of_order += 1;
            }
            last[from] = Some(number);
            let sent = u64::from_le_bytes(body[12..20].try_into().unwrap());
            { &mut outcome.latencies }.push(now.saturating_sub(Duration::from_nanos(sent)));
            outcome.received += 1;
        }
        if traffic.exact {
            std::hint::spin_loop();
        } else {
            std::thread::sleep(Duration::from_micros(250));
        }
    }
    outcome
}

/// Lets everybody in every room play at once.
pub fn run(rooms: &[Vec<Connection>], traffic: Traffic) -> Outcome {
    let start = Instant::now() + Duration::from_millis(200);
    let mut total = std::thread::scope(|scope| {
        let players: Vec<_> = rooms
            .iter()
            .enumerate()
            .flat_map(|(room, players)| {
                let others = players.len() as u64 - 1;
                players.iter().enumerate().map(move |(player, connection)| {
                    let who = (room as u32, player as u32, others);
                    scope.spawn(move || play(connection, who, traffic, start))
                })
            })
            .collect();
        let mut total = Outcome::default();
        for player in players {
            let outcome = player.join().unwrap();
            total.players += outcome.players;
            total.sent += outcome.sent;
            total.wanted += outcome.wanted;
            total.received += outcome.received;
            total.foreign += outcome.foreign;
            total.out_of_order += outcome.out_of_order;
            total.latencies.extend(outcome.latencies);
        }
        total
    });
    total.latencies.sort_unstable();
    total
}
