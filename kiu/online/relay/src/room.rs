//! One room: a listener, its members, and what they send each other.
//!
//! Each connection has a thread that reads. A seated member also has one that
//! writes what is in its [`Mailbox`]. The room's lock is only ever held to queue
//! frames, never across a socket write, so one member can't stall the others.

use std::collections::HashMap;
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{Builder, JoinHandle};
use std::time::{Duration, Instant};

use crate::mailbox::Mailbox;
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
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            hello_timeout: Duration::from_secs(5),
            write_timeout: Duration::from_secs(5),
            queue_bytes: 4 * 1024 * 1024,
            most_pending: 32,
        }
    }
}

struct Seat {
    member: Member,
    mailbox: Arc<Mailbox>,
    socket: Arc<Socket>,
}

struct Seats {
    /// the room's name, for the log
    room: String,
    taken: Vec<Seat>,
    /// number of the next member, never handed out twice
    next: u32,
}

struct Shared {
    settings: Settings,
    seats: Mutex<Seats>,
    /// every open connection, joined or not, to close them with the room
    connections: Mutex<HashMap<u64, Arc<Socket>>>,
    pending: AtomicUsize,
    stop: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// the member's number, all a log says about them
fn number(mac: Mac) -> u32 {
    u32::from_be_bytes([0, mac[3], mac[4], mac[5]])
}

impl Seats {
    /// Queues a frame for the members `wanted` picks. Whoever has no space for
    /// it loses their seat. `true` when someone did.
    fn send(&mut self, frame: &Arc<[u8]>, wanted: impl Fn(&Member) -> bool) -> bool {
        let before = self.taken.len();
        self.taken.retain(|seat| {
            if !wanted(&seat.member) || seat.mailbox.push(frame) {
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
        self.taken.len() != before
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

/// An open room. Closes when dropped.
pub struct Room {
    address: SocketAddr,
    shared: Arc<Shared>,
    listener: Option<JoinHandle<()>>,
}

impl Room {
    /// Opens a room on `address`, port 0 for any free one.
    pub fn open(address: SocketAddr, mut settings: Settings) -> Result<Room> {
        settings.capacity = settings.capacity.clamp(2, MOST_MEMBERS);
        if settings.name.len() > LONGEST_NAME {
            return Err(Error::other("the room's name is too long"));
        }
        let listener = TcpListener::bind(address)?;
        let address = listener.local_addr()?;
        listener.set_nonblocking(true)?;
        let seats = Seats {
            room: settings.name.clone(),
            taken: Vec::new(),
            next: 1,
        };
        let shared = Arc::new(Shared {
            settings,
            seats: Mutex::new(seats),
            connections: Mutex::default(),
            pending: AtomicUsize::new(0),
            stop: AtomicBool::new(false),
        });
        let listening = shared.clone();
        let listener = Builder::new()
            .name("room".into())
            .spawn(move || listen(&listener, &listening))?;
        Ok(Room {
            address,
            shared,
            listener: Some(listener),
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    pub fn members(&self) -> Vec<Member> {
        let seats = lock(&self.shared.seats);
        seats.taken.iter().map(|seat| seat.member.clone()).collect()
    }
}

impl Drop for Room {
    /// Hangs up on everyone and waits for the room's threads.
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(listener) = self.listener.take() {
            let _ = listener.join();
        }
    }
}

fn listen(listener: &TcpListener, shared: &Arc<Shared>) {
    let name = &shared.settings.name;
    let mut threads: Vec<JoinHandle<()>> = Vec::new();
    let mut id = 0;
    while !shared.stop.load(Ordering::Relaxed) {
        let stream = match listener.accept() {
            Ok((stream, _)) => stream,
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
        if shared.pending.load(Ordering::Relaxed) >= shared.settings.limits.most_pending {
            log::warn!("{name}: too many connections that haven't joined, closed one");
            continue;
        }
        id += 1;
        let socket = Arc::new(Socket {
            stream,
            closed: AtomicBool::new(false),
        });
        lock(&shared.connections).insert(id, socket.clone());
        let connection = Connection {
            id,
            shared: shared.clone(),
            socket,
        };
        let pending = Pending::new(shared.clone());
        match Builder::new()
            .name("room member".into())
            .spawn(move || connection.run(pending))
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

/// Counts a connection as not joined for as long as it lives.
struct Pending(Arc<Shared>);

impl Pending {
    fn new(shared: Arc<Shared>) -> Pending {
        shared.pending.fetch_add(1, Ordering::Relaxed);
        Pending(shared)
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.0.pending.fetch_sub(1, Ordering::Relaxed);
    }
}

struct Socket {
    stream: TcpStream,
    closed: AtomicBool,
}

impl Socket {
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
}

impl Read for Incoming<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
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
}

impl Drop for Connection {
    fn drop(&mut self) {
        lock(&self.shared.connections).remove(&self.id);
        self.socket.close();
    }
}

impl Connection {
    fn run(&self, pending: Pending) {
        let Settings { name, limits, .. } = &self.shared.settings;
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
        let (mac, mailbox) = match self.admit(version, nickname, &password) {
            Ok(seat) => seat,
            Err(reason) => {
                log::info!("{name}: turned a client away, {reason}");
                self.refuse(reason);
                return;
            }
        };
        drop(pending);
        log::info!("{name}: member {} joined", number(mac));

        let writer = {
            let (shared, socket) = (self.shared.clone(), self.socket.clone());
            Builder::new()
                .name("room sending".into())
                .spawn(move || send(&shared, mac, &mailbox, &socket.stream))
        };
        if writer.is_ok() {
            while let Ok(message) = read(&mut incoming) {
                if !self.take(mac, message) {
                    break;
                }
            }
        }
        self.shared.leave(mac);
        if let Ok(writer) = writer {
            let _ = writer.join();
        }
        log::info!("{name}: member {} left", number(mac));
    }

    /// Gives the client a seat, or says why not. The checks and their order are the game's.
    fn admit(
        &self,
        version: u32,
        nickname: String,
        password: &str,
    ) -> std::result::Result<(Mac, Arc<Mailbox>), &'static str> {
        let settings = &self.shared.settings;
        let mut seats = lock(&self.shared.seats);
        if version != VERSION {
            return Err(WRONG_VERSION);
        }
        if !settings.password.is_empty() && password != settings.password {
            return Err(WRONG_PASSWORD);
        }
        if seats.taken.len() >= settings.capacity {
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
        if seats.next > LAST_NUMBER {
            return Err("the room has run out of addresses");
        }
        let [_, high, middle, low] = seats.next.to_be_bytes();
        // locally administered, Z and K, then the member's number
        let mac = [0x02, 0x5A, 0x4B, high, middle, low];
        let welcome = frame(&FromRoom::Welcome {
            mac,
            name: settings.name.clone(),
        })
        .map_err(|_| "the room could not answer")?;
        let mailbox = Arc::new(Mailbox::new(settings.limits.queue_bytes));
        if !mailbox.push(&welcome.into()) {
            return Err("the room could not answer");
        }
        seats.next += 1;
        seats.taken.push(Seat {
            member: Member {
                nickname,
                mac,
                game: String::new(),
            },
            mailbox: mailbox.clone(),
            socket: self.socket.clone(),
        });
        // still under the lock: a newcomer's packet can't get ahead of the list
        // it is in, the game would take its sender for gone
        seats.announce();
        Ok((mac, mailbox))
    }

    fn refuse(&self, reason: &str) {
        let mut stream = &self.socket.stream;
        let Ok(refusal) = frame(&FromRoom::Refused(reason.to_owned())) else {
            return;
        };
        if stream.write_all(&refusal).is_err() || stream.shutdown(Shutdown::Write).is_err() {
            return;
        }
        // closing with input unread resets the connection, which can cost the
        // client the reason
        let mut rest = Incoming {
            socket: &self.socket,
            end: Some(Instant::now() + FAREWELL),
        };
        let mut ignored = [0; 1024];
        while matches!(rest.read(&mut ignored), Ok(count) if count > 0) {}
    }

    /// Does what a member asked. `false` ends their stay.
    fn take(&self, mac: Mac, message: ToRoom) -> bool {
        let mut seats = lock(&self.shared.seats);
        let Some(sender) = seats.taken.iter_mut().find(|seat| seat.member.mac == mac) else {
            return false;
        };
        match message {
            ToRoom::Packet { to, body } => {
                let Ok(packet) = frame(&FromRoom::Packet { from: mac, body }) else {
                    return false;
                };
                if seats.send(&packet.into(), |member| {
                    member.mac != mac && (to == BROADCAST || to == member.mac)
                }) {
                    seats.announce();
                }
            }
            ToRoom::Playing(game) => {
                if game.len() > LONGEST_GAME {
                    return false;
                }
                sender.member.game = game;
                seats.announce();
            }
            ToRoom::Hello { .. } => {}
        }
        true
    }
}

impl Shared {
    /// Frees the member's seat, if it still has one.
    fn leave(&self, mac: Mac) {
        let mut seats = lock(&self.seats);
        if let Some(at) = seats.taken.iter().position(|seat| seat.member.mac == mac) {
            seats.taken.remove(at).close();
            seats.announce();
        }
    }
}

/// Writes a member's mail until its mailbox closes or the member stops taking it.
fn send(shared: &Shared, mac: Mac, mailbox: &Mailbox, mut stream: &TcpStream) {
    let mut batch = Vec::new();
    while mailbox.take(&mut batch) {
        if stream.write_all(&batch).is_err() {
            break;
        }
    }
    shared.leave(mac);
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
