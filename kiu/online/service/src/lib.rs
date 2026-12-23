//! The room service: accounts, rooms, invitations, seats and the grants the
//! relay admits people by. See `contract/` for what clients say to it.

mod accounts;
pub mod config;
pub mod http;
pub mod program;
pub mod providers;
mod relay;
mod rooms;
mod secret;
mod service;
pub mod sqlite;
pub mod store;

pub use accounts::Returned;
pub use service::{Clock, Fail, Service, System, Timing};
