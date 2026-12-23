//! A listener, the members behind it, and what they send each other. It serves
//! one room with a fixed password, or every room of a room service, where the
//! password is a grant that says which room and who.
//!
//! Each connection has a thread that reads. A seated member also has one that
//! writes what is in its [`Mailbox`]. The room's lock is only ever held to queue
//! frames, never across a socket write, so one member can't stall the others.

use std::cell::Cell;
use std::collections::HashMap;
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{Builder, JoinHandle};
use std::time::{Duration, Instant};

use crate::authority::{Admitted, Authority, Refusal};
use crate::limits::{neighbourhood, Buckets, Flow, Rate};
use crate::mailbox::Mailbox;
use crate::status::Metrics;
use crate::tls::Tls;
use rustls::ServerConfig;

use crate::protocol::{
    frame, read, FromRoom, Mac, Member, ToRoom, BROADCAST, FULL, NICKNAME_TAKEN, VERSION,
    WRONG_PASSWORD, WRONG_VERSION,
};

/// With the two limits below, a full member list always fits in one message.
/// Past that size every client would hang up on it.
pub const MOST_MEMBERS: usize = 64;
pub const LONGEST_NICKNAME: usize = 256;
const LONGEST_GAME: usize = 512;
pub const LONGEST_NAME: usize = 256;

/// how long a refused client gets to hang up first
const FAREWELL: Duration = Duration::from_secs(1);
/// how often the listener looks for connections, and for the room closing
const POLL: Duration = Duration::from_millis(20);
/// how often a waiting read looks whether its socket was closed from here
const LOOK: Duration = Duration::from_millis(250);
/// how often a room service hears who is connected
const SYNC: Duration = Duration::from_secs(1);
pub(crate) const GRANT_PREFIX: &str = "kiug_";
const BAD_GRANT: &str = "this invitation to connect is not valid, join again";
const NO_GRANTS: &str = "this room takes a password, not an invitation to connect";
const NO_SERVICE: &str = "the room service is not answering, try again";
/// what a wrong password or grant costs on top, in connections
const WRONG_COST: u32 = 5;
/// what a message costs on top of its bytes, so tiny ones aren't free
const MESSAGE_COST: u64 = 64;
/// addresses to keep count of at once
const MOST_ADDRESSES: usize = 100_000;
/// the last of the 24-bit member numbers in a MAC
const LAST_NUMBER: u32 = 0xFF_FFFF;

/// What a room is. Has no `Debug`, it holds the password.
#[derive(Clone)]
pub struct Settings {
    pub name: String,
    /// empty lets anyone in
    pub password: String,
    /// at least 2 whatever it says, like the game's own rooms, and at most [`MOST_MEMBERS`]
    pub capacity: usize,
    pub limits: Limits,
}

#[derive(Debug, Clone)]
pub struct Limits {
    /// from connecting to a complete Hello
    pub hello_timeout: Duration,
    /// how long one write to a member may take
    pub write_timeout: Duration,
    /// bytes that may wait for one member before it is dropped
    pub queue_bytes: usize,
    /// connections that haven't joined yet, more are closed right away
    pub most_pending: usize,
    pub most_pending_per_address: usize,
    /// open connections, joined or not
    pub most_connections: usize,
    /// enough for everybody behind one home's address, or a school's
    pub most_per_address: usize,
    /// new connections of one address
    pub connects: Rate,
    /// what one member may send. More is slowed down, not dropped. A console can't
    /// send more than 90 kB a second at 60 of its largest packets
    pub member_bytes_per_second: u64,
    /// what all members of a room together may be sent
    pub room_bytes_per_second: u64,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            hello_timeout: Duration::from_secs(5),
            write_timeout: Duration::from_secs(5),
            queue_bytes: 4 * 1024 * 1024,
            most_pending: 128,
            most_pending_per_address: 32,
            most_connections: 1024,
            most_per_address: 64,
            connects: Rate::new(60, 500),
            member_bytes_per_second: 512 * 1024,
            room_bytes_per_second: 8 * 1024 * 1024,
        }
    }
}

/// What happened since the start, in numbers.
#[derive(Default)]
struct Counts {
    accepted: AtomicU64,
    joined: AtomicU64,
    /// closed without a word, by [`TURNED_AWAY`]
    turned_away: [AtomicU64; 4],
    refused: AtomicU64,
    /// of those the wrong password or grant
    wrong: AtomicU64,
    fell_behind: AtomicU64,
    bytes_in: AtomicU64,
    bytes_out: AtomicU64,
    messages_in: AtomicU64,
    messages_out: AtomicU64,
    /// milliseconds senders were held off
    held_off: AtomicU64,
}

/// Why a connection was closed before it said anything.
const TURNED_AWAY: [&str; 4] = ["full", "address", "waiting", "rate"];

fn add(count: &AtomicU64, more: u64) {
    count.fetch_add(more, Ordering::Relaxed);
}

struct Seat {
    member: Member,
    mailbox: Arc<Mailbox>,
    socket: Arc<Socket>,
    /// whose it is, in a room of a service
    ticket: Option<Ticket>,
}

struct Ticket {
    connection: String,
    player_id: String,
    turn: u64,
}

struct Seats {
    /// the room's name, for the log
    room: String,
    taken: Vec<Seat>,
    /// number of the next member, never handed out twice
    next: u32,
    flow: Flow,
    /// frames and their bytes queued so far
    queued: (u64, u64),
    fell_behind: u64,
}

type Table = Arc<Mutex<Seats>>;

/// Who gets in, and where they sit.
enum Door {
    Fixed {
        password: String,
        capacity: usize,
        table: Table,
    },
    Service {
        authority: Arc<dyn Authority>,
        /// by room, only those with someone in them; locked before any table
        tables: Mutex<HashMap<String, Table>>,
    },
}

struct Shared {
    /// for the log
    name: String,
    limits: Limits,
    door: Door,
    tls: Option<Arc<ServerConfig>>,
    /// every open connection, joined or not, to close them with the room
    connections: Mutex<HashMap<u64, Arc<Socket>>>,
    pending: AtomicUsize,
    stop: AtomicBool,
    started: Instant,
    counts: Counts,
    addresses: Mutex<Addresses>,
    /// whether the listener's thread runs
    listening: AtomicBool,
    answering: AtomicBool,
}

struct Addresses {
    connects: Buckets<IpAddr>,
    /// open connections, and those of them that haven't joined
    open: HashMap<IpAddr, (usize, usize)>,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// the member's number, all a log says about them
fn number(mac: Mac) -> u32 {
    u32::from_be_bytes([0, mac[3], mac[4], mac[5]])
}

impl Seats {
    fn new(room: String, limits: &Limits, now: i64) -> Seats {
        Seats {
            room,
            taken: Vec::new(),
            next: 1,
            flow: Flow::new(limits.room_bytes_per_second, now),
            queued: (0, 0),
            fell_behind: 0,
        }
    }

    /// Welcomes a member and tells everyone.
    fn seat(
        &mut self,
        nickname: String,
        socket: &Arc<Socket>,
        ticket: Option<Ticket>,
        limits: &Limits,
    ) -> std::result::Result<(Mac, Arc<Mailbox>), &'static str> {
        if self.next > LAST_NUMBER {
            return Err("the room has run out of addresses");
        }
        let [_, high, middle, low] = self.next.to_be_bytes();
        // locally administered, Z and K, then the member's number
        let mac = [0x02, 0x5A, 0x4B, high, middle, low];
        let welcome = frame(&FromRoom::Welcome {
            mac,
            name: self.room.clone(),
        })
        .map_err(|_| "the room could not answer")?;
        let mailbox = Arc::new(Mailbox::new(limits.queue_bytes));
        if !mailbox.push(&welcome.into()) {
            return Err("the room could not answer");
        }
        self.next += 1;
        self.taken.push(Seat {
            member: Member {
                nickname,
                mac,
                game: String::new(),
            },
            mailbox: mailbox.clone(),
            socket: socket.clone(),
            ticket,
        });
        // still under the lock: a newcomer's packet can't get ahead of the list
        // it is in, the game would take its sender for gone
        self.announce();
        Ok((mac, mailbox))
    }

    /// Frees the seat `which` picks, if there is one.
    fn free(&mut self, which: impl Fn(&Seat) -> bool) {
        if let Some(at) = self.taken.iter().position(which) {
            self.taken.remove(at).close();
            self.announce();
        }
    }

    /// Queues a frame for the members `wanted` picks. Whoever has no space for
    /// it loses their seat. `true` when someone did.
    fn send(&mut self, frame: &Arc<[u8]>, wanted: impl Fn(&Member) -> bool) -> bool {
        let before = self.taken.len();
        let queued = &mut self.queued;
        self.taken.retain(|seat| {
            if !wanted(&seat.member) {
                return true;
            }
            if seat.mailbox.push(frame) {
                *queued = (queued.0 + 1, queued.1 + frame.len() as u64);
                return true;
            }
            log::warn!(
                "{}: member {} fell too far behind, dropped",
                self.room,
                number(seat.member.mac)
            );
            seat.close();
            false
        });
        let dropped = before - self.taken.len();
        self.fell_behind += dropped as u64;
        dropped > 0
    }

    /// Tells everyone who's in the room, again if that costs someone their seat.
    fn announce(&mut self) {
        loop {
            let members = self.taken.iter().map(|seat| seat.member.clone()).collect();
            let members = match frame(&FromRoom::Members(members)) {
                Ok(members) => members.into(),
                Err(error) => {
                    log::error!("could not write the member list, {error}");
                    return;
                }
            };
            if !self.send(&members, |_| true) {
                return;
            }
        }
    }
}

impl Seat {
    fn close(&self) {
        self.mailbox.close();
        self.socket.close();
    }
}

/// An open listener and its room, or rooms. Closes when dropped.
pub struct Room {
    address: SocketAddr,
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

impl Room {
    /// Opens a room on `address`, port 0 for any free one.
    pub fn open(address: SocketAddr, settings: Settings) -> Result<Room> {
        if settings.name.len() > LONGEST_NAME {
            return Err(Error::other("the room's name is too long"));
        }
        let door = Door::Fixed {
            password: settings.password,
            capacity: settings.capacity.clamp(2, MOST_MEMBERS),
            table: Arc::new(Mutex::new(Seats::new(
                settings.name.clone(),
                &settings.limits,
                0,
            ))),
        };
        Room::start(address, settings.name, settings.limits, door, None)
    }

    /// Opens the way into every room `authority` knows, by grant only. Without
    /// TLS that works on a loopback address and nowhere else.
    pub fn serve(
        address: SocketAddr,
        authority: Arc<dyn Authority>,
        limits: Limits,
        tls: Option<Arc<ServerConfig>>,
    ) -> Result<Room> {
        if tls.is_none() && !address.ip().is_loopback() {
            return Err(Error::other("grants need TLS beyond this computer"));
        }
        let door = Door::Service {
            authority: authority.clone(),
            tables: Mutex::default(),
        };
        let mut room = Room::start(address, "service".into(), limits, door, tls)?;
        let shared = room.shared.clone();
        room.threads.push(
            Builder::new()
                .name("room sync".into())
                .spawn(move || sync(&shared, &*authority))?,
        );
        Ok(room)
    }

    fn start(
        address: SocketAddr,
        name: String,
        limits: Limits,
        door: Door,
        tls: Option<Arc<ServerConfig>>,
    ) -> Result<Room> {
        let listener = TcpListener::bind(address)?;
        let address = listener.local_addr()?;
        listener.set_nonblocking(true)?;
        let shared = Arc::new(Shared {
            name,
            door,
            tls,
            connections: Mutex::default(),
            pending: AtomicUsize::new(0),
            stop: AtomicBool::new(false),
            started: Instant::now(),
            counts: Counts::default(),
            addresses: Mutex::new(Addresses {
                connects: Buckets::new(limits.connects, MOST_ADDRESSES),
                open: HashMap::new(),
            }),
            listening: AtomicBool::new(true),
            answering: AtomicBool::new(false),
            limits,
        });
        let listening = shared.clone();
        let listener = Builder::new().name("room".into()).spawn(move || {
            listen(&listener, &listening);
            listening.listening.store(false, Ordering::Relaxed);
        })?;
        Ok(Room {
            address,
            shared,
            threads: vec![listener],
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// For looking at from elsewhere.
    pub fn watch(&self) -> Watch {
        Watch(self.shared.clone())
    }

    /// Everyone behind this listener.
    pub fn members(&self) -> Vec<Member> {
        let mut members = Vec::new();
        for table in self.shared.tables() {
            members.extend(lock(&table).taken.iter().map(|seat| seat.member.clone()));
        }
        members
    }
}

/// How a listener is doing.
pub struct Watch(Arc<Shared>);

impl Watch {
    pub fn listening(&self) -> bool {
        self.0.listening.load(Ordering::Relaxed)
    }

    /// Whether the room service answered last time, none without one.
    pub fn service_answers(&self) -> Option<bool> {
        match self.0.door {
            Door::Service { .. } => Some(self.0.answering.load(Ordering::Relaxed)),
            Door::Fixed { .. } => None,
        }
    }
}

/// The numbers of all listeners together. No names, addresses or passwords.
pub fn write_metrics(listeners: &[Watch], metrics: &mut Metrics) {
    let sum = |of: &dyn Fn(&Shared) -> u64| -> f64 {
        listeners.iter().map(|watch| of(&watch.0)).sum::<u64>() as f64
    };
    let count = |of: fn(&Counts) -> &AtomicU64| {
        sum(&|shared: &Shared| of(&shared.counts).load(Ordering::Relaxed))
    };
    let tables = |of: fn(&Seats) -> u64| {
        sum(&|shared: &Shared| shared.tables().iter().map(|table| of(&lock(table))).sum())
    };
    let gauges = [
        (
            "rooms",
            "Rooms with somebody in them.",
            tables(|seats| u64::from(!seats.taken.is_empty())),
        ),
        (
            "members",
            "Members connected.",
            tables(|seats| seats.taken.len() as u64),
        ),
        (
            "connections",
            "Connections open, joined or not.",
            sum(&|shared| lock(&shared.connections).len() as u64),
        ),
        (
            "waiting",
            "Of those the ones that haven't joined.",
            sum(&|shared| shared.pending.load(Ordering::Relaxed) as u64),
        ),
    ];
    for (name, help, value) in gauges {
        metrics.one(&format!("uprising_relay_{name}"), "gauge", help, value);
    }
    let answers: Vec<bool> = listeners
        .iter()
        .filter_map(Watch::service_answers)
        .collect();
    if !answers.is_empty() {
        let value = f64::from(u8::from(answers.iter().all(|answers| *answers)));
        let help = "1 while the room service answers.";
        metrics.one("uprising_relay_service_answers", "gauge", help, value);
    }
    let counters = [
        ("accepted", "Connections taken.", count(|it| &it.accepted)),
        ("joined", "Members seated.", count(|it| &it.joined)),
        (
            "refused",
            "Clients told why they can't join.",
            count(|it| &it.refused),
        ),
        (
            "wrong_password",
            "Of those for the password or grant.",
            count(|it| &it.wrong),
        ),
        (
            "fell_behind",
            "Members dropped for not reading.",
            count(|it| &it.fell_behind),
        ),
        (
            "received_messages",
            "Messages from members.",
            count(|it| &it.messages_in),
        ),
        (
            "received_bytes",
            "Bytes from clients, without TLS and TCP.",
            count(|it| &it.bytes_in),
        ),
        (
            "sent_messages",
            "Messages queued for members.",
            count(|it| &it.messages_out),
        ),
        (
            "sent_bytes",
            "Bytes queued for members, without TLS and TCP.",
            count(|it| &it.bytes_out),
        ),
        (
            "held_off_milliseconds",
            "Time senders over the limit were held off.",
            count(|it| &it.held_off),
        ),
    ];
    for (name, help, value) in counters {
        metrics.one(
            &format!("uprising_relay_{name}_total"),
            "counter",
            help,
            value,
        );
    }
    let turned_away = TURNED_AWAY.iter().enumerate().map(|(at, why)| {
        let value = sum(&|shared| shared.counts.turned_away[at].load(Ordering::Relaxed));
        ((*why).to_owned(), value)
    });
    metrics.family(
        "uprising_relay_turned_away_total",
        "counter",
        "Connections closed right away, by the limit.",
        "limit",
        turned_away,
    );
}

impl Drop for Room {
    /// Hangs up on everyone and waits for the room's threads.
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// Tells the service who is connected, and hangs up on those it has no seat for.
/// Everyone stays while it doesn't answer.
fn sync(shared: &Shared, authority: &dyn Authority) {
    // so that the first answer is worth a line if there is none
    let mut answering = true;
    let mut next = Instant::now();
    while !shared.stop.load(Ordering::Relaxed) {
        if Instant::now() < next {
            std::thread::sleep(POLL);
            continue;
        }
        next = Instant::now() + SYNC;
        let tables = shared.tables();
        let connections = tables
            .iter()
            .flat_map(|table| {
                let seats = lock(table);
                let tickets = seats.taken.iter().filter_map(|seat| seat.ticket.as_ref());
                tickets
                    .map(|ticket| ticket.connection.clone())
                    .collect::<Vec<_>>()
            })
            .collect();
        let answer = authority.sync(connections);
        shared.answering.store(answer.is_ok(), Ordering::Relaxed);
        if answer.is_ok() != answering {
            answering = answer.is_ok();
            if answering {
                log::info!("the room service answers again");
            } else {
                log::warn!("the room service is not answering, nobody new gets in");
            }
        }
        for gone in answer.unwrap_or_default() {
            for table in &tables {
                lock(table).free(|seat| {
                    seat.ticket
                        .as_ref()
                        .is_some_and(|ticket| ticket.connection == gone)
                });
            }
        }
    }
}

fn listen(listener: &TcpListener, shared: &Arc<Shared>) {
    let name = &shared.name;
    let mut threads: Vec<JoinHandle<()>> = Vec::new();
    let mut id = 0;
    while !shared.stop.load(Ordering::Relaxed) {
        let (stream, address) = match listener.accept() {
            Ok((stream, from)) => (stream, neighbourhood(from.ip())),
            Err(error) => {
                // one that hung up first, or no handles left: neither ends the room
                if error.kind() != ErrorKind::WouldBlock {
                    log::warn!("{name}: could not take a connection, {error}");
                }
                std::thread::sleep(POLL);
                continue;
            }
        };
        threads.retain(|thread| !thread.is_finished());
        let place = match Place::take(shared, address) {
            Ok(place) => place,
            Err(why) => {
                add(&shared.counts.turned_away[why], 1);
                // it can be thousands
                log::debug!("{name}: closed a connection, limit: {}", TURNED_AWAY[why]);
                continue;
            }
        };
        add(&shared.counts.accepted, 1);
        id += 1;
        let tls = match shared.tls.clone().map(Tls::new).transpose() {
            Ok(tls) => tls,
            Err(error) => {
                log::warn!("{name}: could not start TLS, {error}");
                continue;
            }
        };
        let socket = Arc::new(Socket {
            stream,
            tls,
            closed: AtomicBool::new(false),
        });
        lock(&shared.connections).insert(id, socket.clone());
        let connection = Connection {
            id,
            shared: shared.clone(),
            socket,
            place,
        };
        match Builder::new()
            .name("room member".into())
            .spawn(move || connection.run())
        {
            Ok(thread) => threads.push(thread),
            Err(error) => log::warn!("{name}: could not start a connection's thread, {error}"),
        }
    }
    for socket in lock(&shared.connections).values() {
        socket.close();
    }
    for thread in threads {
        let _ = thread.join();
    }
}

/// A connection's place in the counts, for as long as it lives.
struct Place {
    shared: Arc<Shared>,
    address: IpAddr,
    joined: Cell<bool>,
}

impl Place {
    /// Or which of [`TURNED_AWAY`] is reached.
    fn take(shared: &Arc<Shared>, address: IpAddr) -> std::result::Result<Place, usize> {
        let limits = &shared.limits;
        let mut addresses = lock(&shared.addresses);
        let (open, pending) = addresses.open.get(&address).copied().unwrap_or_default();
        if lock(&shared.connections).len() >= limits.most_connections {
            return Err(0);
        }
        if open >= limits.most_per_address {
            return Err(1);
        }
        if shared.pending.load(Ordering::Relaxed) >= limits.most_pending
            || pending >= limits.most_pending_per_address
        {
            return Err(2);
        }
        if addresses.connects.take(&address, 1, shared.now()).is_err() {
            return Err(3);
        }
        addresses.open.insert(address, (open + 1, pending + 1));
        shared.pending.fetch_add(1, Ordering::Relaxed);
        Ok(Place {
            shared: shared.clone(),
            address,
            joined: Cell::new(false),
        })
    }

    fn count(&self, change: impl FnOnce(&mut (usize, usize))) {
        let mut addresses = lock(&self.shared.addresses);
        if let Some(count) = addresses.open.get_mut(&self.address) {
            change(count);
            if count.0 == 0 {
                addresses.open.remove(&self.address);
            }
        }
    }

    /// It doesn't count as waiting any more.
    fn joined(&self) {
        if !self.joined.replace(true) {
            self.shared.pending.fetch_sub(1, Ordering::Relaxed);
            self.count(|(_, pending)| *pending -= 1);
        }
    }

    /// Makes guessing take long.
    fn wrong(&self) {
        let now = self.shared.now();
        let mut addresses = lock(&self.shared.addresses);
        addresses.connects.charge(&self.address, WRONG_COST, now);
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.joined();
        self.count(|(open, _)| *open -= 1);
    }
}

struct Socket {
    stream: TcpStream,
    tls: Option<Tls>,
    closed: AtomicBool,
}

impl Socket {
    fn write_all(&self, bytes: &[u8]) -> Result<()> {
        let mut stream = &self.stream;
        match &self.tls {
            Some(tls) => tls.write_all(bytes, &mut stream),
            None => stream.write_all(bytes),
        }
    }

    /// Ends this side's half, what was written still arrives.
    fn finish(&self) -> Result<()> {
        if let Some(tls) = &self.tls {
            tls.finish(&mut &self.stream)?;
        }
        self.stream.shutdown(Shutdown::Write)
    }

    /// Hangs up. On Windows a read that is already waiting doesn't notice the
    /// shutdown, so [`Incoming`] looks at the flag.
    fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

/// Reads until the socket is closed or a point in time, however slowly the bytes come in.
struct Incoming<'a> {
    socket: &'a Socket,
    end: Option<Instant>,
    /// bytes since somebody last looked
    count: Cell<u64>,
}

impl Read for Incoming<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
        let count = match &self.socket.tls {
            Some(tls) => tls.read(buffer, &mut &self.socket.stream, |raw| self.receive(raw)),
            None => self.receive(buffer),
        }?;
        self.count.set(self.count.get() + count as u64);
        Ok(count)
    }
}

impl Incoming<'_> {
    /// Reads nothing for a while, so that the sender has to wait too. `false`
    /// when the socket was closed meanwhile.
    fn hold_off(&self, time: Duration) -> bool {
        let end = Instant::now() + time;
        while !self.socket.closed.load(Ordering::Relaxed) {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return true;
            }
            std::thread::sleep(left.min(LOOK));
        }
        false
    }

    fn receive(&self, buffer: &mut [u8]) -> Result<usize> {
        loop {
            let left = self.end.map_or(LOOK, |end| {
                end.saturating_duration_since(Instant::now()).min(LOOK)
            });
            if left.is_zero() {
                return Err(ErrorKind::TimedOut.into());
            }
            if self.socket.closed.load(Ordering::Relaxed) {
                return Err(ErrorKind::ConnectionAborted.into());
            }
            self.socket.stream.set_read_timeout(Some(left))?;
            match (&self.socket.stream).read(buffer) {
                // Windows says one, everything else the other
                Err(error)
                    if matches!(error.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {}
                result => return result,
            }
        }
    }
}

/// One client, from connecting to hanging up.
struct Connection {
    id: u64,
    shared: Arc<Shared>,
    socket: Arc<Socket>,
    place: Place,
}

impl Drop for Connection {
    fn drop(&mut self) {
        lock(&self.shared.connections).remove(&self.id);
        self.socket.close();
    }
}

impl Connection {
    fn run(&self) {
        let Shared {
            name,
            limits,
            counts,
            ..
        } = &*self.shared;
        let stream = &self.socket.stream;
        // on Windows it inherits the listener's nonblocking
        if stream.set_nonblocking(false).is_err() {
            return;
        }
        let _ = stream.set_nodelay(true);
        let _ = stream.set_write_timeout(Some(limits.write_timeout));
        let mut incoming = Incoming {
            socket: &self.socket,
            end: Some(Instant::now() + limits.hello_timeout),
            count: Cell::new(0),
        };
        let Ok(ToRoom::Hello {
            version,
            nickname,
            password,
        }) = read(&mut incoming)
        else {
            log::debug!("{name}: a connection ended without a Hello");
            return;
        };
        incoming.end = None;
        let stay = match self.admit(version, nickname, &password) {
            Ok(stay) => stay,
            Err(reason) => {
                log::info!("{name}: turned a client away, {reason}");
                add(&counts.refused, 1);
                if [WRONG_PASSWORD, BAD_GRANT].contains(&reason) {
                    add(&counts.wrong, 1);
                    self.place.wrong();
                }
                self.refuse(reason);
                return;
            }
        };
        self.place.joined();
        add(&counts.joined, 1);
        let mac = stay.mac;
        let name = lock(&stay.table).room.clone();
        log::info!("{name}: member {} joined", number(mac));

        let writer = {
            let (table, socket) = (stay.table.clone(), self.socket.clone());
            Builder::new()
                .name("room sending".into())
                .spawn(move || send(&table, mac, &stay.mailbox, &socket))
        };
        if writer.is_ok() {
            let mut flow = Flow::new(limits.member_bytes_per_second, self.shared.now());
            while let Ok(message) = read(&mut incoming) {
                let bytes = incoming.count.take();
                add(&counts.messages_in, 1);
                add(&counts.bytes_in, bytes);
                let now = self.shared.now();
                let Some(wait) = take(&stay.table, mac, message, counts, now) else {
                    break;
                };
                // after passing it on: who stays within the limits loses no time
                let wait = wait.max(flow.spend(bytes + MESSAGE_COST, now));
                if wait > 0 {
                    add(&counts.held_off, wait);
                    if !incoming.hold_off(Duration::from_millis(wait)) {
                        break;
                    }
                }
            }
        }
        leave(&stay.table, mac);
        self.shared.tidy();
        if let (Some(connection), Door::Service { authority, .. }) =
            (stay.connection, &self.shared.door)
        {
            authority.left(&connection);
        }
        if let Ok(writer) = writer {
            let _ = writer.join();
        }
        log::info!("{name}: member {} left", number(mac));
    }

    /// Gives the client a seat, or says why not.
    fn admit(
        &self,
        version: u32,
        nickname: String,
        password: &str,
    ) -> std::result::Result<Stay, &'static str> {
        if version != VERSION {
            return Err(WRONG_VERSION);
        }
        match &self.shared.door {
            Door::Fixed {
                password: wanted,
                capacity,
                table,
            } => {
                // even an open room doesn't take one, it was meant for a service
                if password.starts_with(GRANT_PREFIX) {
                    return Err(NO_GRANTS);
                }
                // these checks and their order are the game's
                if !wanted.is_empty() && password != wanted {
                    return Err(WRONG_PASSWORD);
                }
                let mut seats = lock(table);
                if seats.taken.len() >= *capacity {
                    return Err(FULL);
                }
                if seats
                    .taken
                    .iter()
                    .any(|seat| seat.member.nickname == nickname)
                {
                    return Err(NICKNAME_TAKEN);
                }
                if nickname.len() > LONGEST_NICKNAME {
                    return Err("the nickname is too long");
                }
                let (mac, mailbox) =
                    seats.seat(nickname, &self.socket, None, &self.shared.limits)?;
                Ok(Stay {
                    table: table.clone(),
                    mac,
                    mailbox,
                    connection: None,
                })
            }
            Door::Service { authority, tables } => {
                // anything else, an account's token above all, isn't passed on
                if !password.starts_with(GRANT_PREFIX) {
                    return Err(BAD_GRANT);
                }
                let connection = name_connection().ok_or(NO_SERVICE)?;
                let admitted =
                    authority
                        .admit(&connection, password)
                        .map_err(|refusal| match refusal {
                            Refusal::Invalid => BAD_GRANT,
                            Refusal::Unavailable => NO_SERVICE,
                        })?;
                let stay = self.sit(tables, &connection, admitted);
                if stay.is_err() {
                    authority.left(&connection);
                }
                stay
            }
        }
    }

    /// Seats who the service admitted. It has checked capacity and nickname, and
    /// a member it took the seat from may still be here for a moment.
    fn sit(
        &self,
        tables: &Mutex<HashMap<String, Table>>,
        connection: &str,
        admitted: Admitted,
    ) -> std::result::Result<Stay, &'static str> {
        let mut tables = lock(tables);
        let table = tables
            .entry(admitted.room_id)
            .or_insert_with(|| {
                let (limits, now) = (&self.shared.limits, self.shared.now());
                Arc::new(Mutex::new(Seats::new(admitted.room_name, limits, now)))
            })
            .clone();
        let mut seats = lock(&table);
        let same = |seat: &Seat| {
            seat.ticket
                .as_ref()
                .filter(|ticket| ticket.player_id == admitted.player_id)
                .map(|ticket| ticket.turn)
        };
        // two connections of one player can get here in either order
        if seats
            .taken
            .iter()
            .filter_map(same)
            .any(|turn| turn > admitted.turn)
        {
            return Err(BAD_GRANT);
        }
        seats.free(|seat| same(seat).is_some());
        // the service gave the nickname away, so whoever still has it is on the
        // way out; the list names each person once
        seats.free(|seat| seat.member.nickname == admitted.nickname);
        let ticket = Ticket {
            connection: connection.to_owned(),
            player_id: admitted.player_id.clone(),
            turn: admitted.turn,
        };
        let (mac, mailbox) = seats.seat(
            admitted.nickname,
            &self.socket,
            Some(ticket),
            &self.shared.limits,
        )?;
        drop(seats);
        Ok(Stay {
            table,
            mac,
            mailbox,
            connection: Some(connection.to_owned()),
        })
    }

    fn refuse(&self, reason: &str) {
        let Ok(refusal) = frame(&FromRoom::Refused(reason.to_owned())) else {
            return;
        };
        if self.socket.write_all(&refusal).is_err() || self.socket.finish().is_err() {
            return;
        }
        // closing with input unread resets the connection, which can cost the
        // client the reason
        let mut rest = Incoming {
            socket: &self.socket,
            end: Some(Instant::now() + FAREWELL),
            count: Cell::new(0),
        };
        let mut ignored = [0; 1024];
        while matches!(rest.read(&mut ignored), Ok(count) if count > 0) {}
    }
}

/// A member's place, for as long as they are connected.
struct Stay {
    table: Table,
    mac: Mac,
    mailbox: Arc<Mailbox>,
    /// what a room service knows the connection by
    connection: Option<String>,
}

impl Shared {
    /// milliseconds since it opened, no clock change moves it
    fn now(&self) -> i64 {
        self.started.elapsed().as_millis() as i64
    }

    fn tables(&self) -> Vec<Table> {
        match &self.door {
            Door::Fixed { table, .. } => vec![table.clone()],
            Door::Service { tables, .. } => lock(tables).values().cloned().collect(),
        }
    }

    /// Forgets rooms of a service with nobody left in them.
    fn tidy(&self) {
        if let Door::Service { tables, .. } = &self.door {
            lock(tables).retain(|_, table| !lock(table).taken.is_empty());
        }
    }
}

/// A name nobody can guess, `None` when the system has no randomness.
fn name_connection() -> Option<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).ok()?;
    Some(format!("{:032x}", u128::from_be_bytes(bytes)))
}

/// Does what a member asked, and says how many milliseconds the room needs until
/// the next. `None` ends their stay.
fn take(table: &Table, mac: Mac, message: ToRoom, counts: &Counts, now: i64) -> Option<u64> {
    let mut seats = lock(table);
    let (messages, bytes) = seats.queued;
    let fell_behind = seats.fell_behind;
    let sender = { seats.taken.iter_mut() }.find(|seat| seat.member.mac == mac)?;
    match message {
        ToRoom::Packet { to, body } => {
            let packet = frame(&FromRoom::Packet { from: mac, body }).ok()?;
            if seats.send(&packet.into(), |member| {
                member.mac != mac && (to == BROADCAST || to == member.mac)
            }) {
                seats.announce();
            }
        }
        ToRoom::Playing(game) => {
            if game.len() > LONGEST_GAME {
                return None;
            }
            sender.member.game = game;
            seats.announce();
        }
        ToRoom::Hello { .. } => {}
    }
    let sent = seats.queued.1 - bytes;
    add(&counts.messages_out, seats.queued.0 - messages);
    add(&counts.bytes_out, sent);
    add(&counts.fell_behind, seats.fell_behind - fell_behind);
    Some(seats.flow.spend(sent, now))
}

fn leave(table: &Table, mac: Mac) {
    lock(table).free(|seat| seat.member.mac == mac);
}

/// Writes a member's mail until its mailbox closes or the member stops taking it.
fn send(table: &Table, mac: Mac, mailbox: &Mailbox, socket: &Socket) {
    let mut batch = Vec::new();
    while mailbox.take(&mut batch) {
        if socket.write_all(&batch).is_err() {
            break;
        }
    }
    leave(table, mac);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::LARGEST;

    #[test]
    fn the_largest_member_list_fits_a_message() {
        let member = Member {
            nickname: "n".repeat(LONGEST_NICKNAME),
            mac: BROADCAST,
            game: "g".repeat(LONGEST_GAME),
        };
        let members = frame(&FromRoom::Members(vec![member; MOST_MEMBERS])).unwrap();
        assert!(members.len() - 4 <= LARGEST);
    }
}
