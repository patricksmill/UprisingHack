//! Version 1 of the room protocol, as `crates/zakuro-core/src/room.rs` has it.
//!
//! A frame is a little-endian `u32` length, then that many bytes of postcard.
//! The order of the variants and fields is the wire format. `fixtures/` holds
//! the exact bytes.

use std::io::{Error, Read, Result};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

pub type Mac = [u8; 6];
/// every other member of the room
pub const BROADCAST: Mac = [0xFF; 6];
pub const VERSION: u32 = 1;
/// biggest message body
pub const LARGEST: usize = 64 * 1024;

pub const WRONG_VERSION: &str = "the room is for another version of UprisingHack";
pub const WRONG_PASSWORD: &str = "the password is wrong";
pub const FULL: &str = "the room is full";
pub const NICKNAME_TAKEN: &str = "someone in the room has that nickname";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub nickname: String,
    pub mac: Mac,
    pub game: String,
}

/// Has no `Debug`, so a password or packet can't reach a log by accident.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToRoom {
    Hello {
        version: u32,
        nickname: String,
        password: String,
    },
    /// the game the member plays now, empty for none
    Playing(String),
    Packet {
        to: Mac,
        body: Vec<u8>,
    },
}

/// Has no `Debug` either, see [`ToRoom`].
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FromRoom {
    Welcome { mac: Mac, name: String },
    Refused(String),
    Members(Vec<Member>),
    Packet { from: Mac, body: Vec<u8> },
}

/// The whole frame for a message, length included.
pub fn frame<T: Serialize>(message: &T) -> Result<Vec<u8>> {
    let mut framed = postcard::to_extend(message, vec![0; 4]).map_err(Error::other)?;
    let length = framed.len() - 4;
    if length > LARGEST {
        return Err(Error::other("a message too large for a room"));
    }
    framed[..4].copy_from_slice(&(length as u32).to_le_bytes());
    Ok(framed)
}

/// Reads one frame. A length over [`LARGEST`] fails before anything is allocated for it.
pub fn read<T: DeserializeOwned>(stream: &mut impl Read) -> Result<T> {
    let mut length = [0; 4];
    stream.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as usize;
    if length > LARGEST {
        return Err(Error::other("a message too large for a room"));
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body)?;
    postcard::from_bytes(&body).map_err(Error::other)
}
