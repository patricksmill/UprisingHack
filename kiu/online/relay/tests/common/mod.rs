//! Clients and waiting, shared by the test programs.
#![allow(dead_code)] // no program uses all of it

use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::time::{Duration, Instant};

use room_conformance::room::Connection;
use serde_json::Value;
use uprising_relay::protocol::{frame, read, FromRoom, ToRoom, VERSION};

pub const SOON: Duration = Duration::from_secs(5);

pub fn eventually(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + SOON;
    while !done() {
        assert!(Instant::now() < end, "never happened: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Waits until the game's client has been told of exactly these members, in this order.
pub fn sees(client: &Connection, nicknames: &[&str]) {
    eventually(&format!("a list of {nicknames:?}"), || {
        let members = client.members();
        members
            .iter()
            .map(|member| member.nickname.as_str())
            .eq(nicknames.iter().copied())
    });
}

/// A client made of nothing but a socket, for what the game's client never sends.
pub struct Raw(pub TcpStream);

impl Raw {
    pub fn connect(address: &str) -> Raw {
        let stream = TcpStream::connect(address).unwrap();
        stream.set_nodelay(true).unwrap();
        stream.set_read_timeout(Some(SOON)).unwrap();
        Raw(stream)
    }

    pub fn join(address: &str, nickname: &str, password: &str) -> Raw {
        let mut raw = Raw::connect(address);
        raw.hello(VERSION, nickname, password);
        assert!(matches!(raw.receive(), FromRoom::Welcome { .. }));
        raw
    }

    pub fn hello(&mut self, version: u32, nickname: &str, password: &str) {
        self.send(&ToRoom::Hello {
            version,
            nickname: nickname.into(),
            password: password.into(),
        });
    }

    pub fn send(&mut self, message: &ToRoom) {
        self.bytes(&frame(message).unwrap());
    }

    pub fn bytes(&mut self, bytes: &[u8]) {
        self.0.write_all(bytes).unwrap();
    }

    pub fn receive(&mut self) -> FromRoom {
        read(&mut self.0).expect("a message from the room")
    }

    /// The next whole frame as it came, length included.
    pub fn frame(&mut self) -> Vec<u8> {
        let mut framed = vec![0; 4];
        self.0.read_exact(&mut framed).expect("a frame's length");
        let length = u32::from_le_bytes(framed[..4].try_into().unwrap()) as usize;
        framed.resize(4 + length, 0);
        self.0.read_exact(&mut framed[4..]).expect("a frame's body");
        framed
    }

    /// Reads up to the end of the connection, an orderly one or a reset.
    pub fn closed_within(&mut self, patience: Duration) {
        self.0.set_read_timeout(Some(patience)).unwrap();
        let end = Instant::now() + patience;
        let mut ignored = [0; 4096];
        loop {
            match self.0.read(&mut ignored) {
                Ok(0) => return,
                Ok(_) => assert!(Instant::now() < end, "the room kept talking"),
                Err(error)
                    if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    panic!("the room never hung up")
                }
                Err(_) => return,
            }
        }
    }

    pub fn finish_sending(&self) {
        self.0.shutdown(Shutdown::Write).unwrap();
    }
}

/// `fixtures/protocol-v1.json`
pub struct Fixtures(pub Value);

impl Fixtures {
    pub fn load() -> Fixtures {
        Fixtures(serde_json::from_str(include_str!("../../../fixtures/protocol-v1.json")).unwrap())
    }

    /// The frame with that name.
    pub fn frame(&self, name: &str) -> Vec<u8> {
        ["frames", "invalid"]
            .iter()
            .flat_map(|list| self.0[list].as_array().unwrap())
            .find(|fixture| fixture["name"] == name)
            .map(|fixture| hex(&fixture["frame"]))
            .unwrap_or_else(|| panic!("no fixture {name}"))
    }
}

pub fn hex(text: &Value) -> Vec<u8> {
    let text = text.as_str().unwrap();
    assert_eq!(text.len() % 2, 0, "{text}");
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}
