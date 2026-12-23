//! Standalone relay for UprisingHack rooms. Speaks version 1 of the room
//! protocol in `crates/zakuro-core/src/room.rs`, one listener per room.

pub mod config;
mod mailbox;
pub mod protocol;
pub mod room;
