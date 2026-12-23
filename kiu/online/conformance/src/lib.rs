//! The game's `room.rs`, compiled as it is in `crates/zakuro-core`, never a copy.
//!
//! `room::Connection` is the client the game ships and `room::Server` the
//! behaviour the relay has to match. If the game's file starts to need more of
//! the emulator this crate stops building, which is the point: the relay then
//! needs another look too.

// rustfmt follows `#[path]`, and this file isn't ours to format
#[rustfmt::skip]
#[path = "../../../../crates/zakuro-core/src/room.rs"]
pub mod room;
