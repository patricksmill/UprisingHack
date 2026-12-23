//! The room service: accounts, rooms, invitations, seats and the grants the
//! relay admits people by. See `contract/` for what clients say to it.

mod accounts;
pub mod backup;
pub mod config;
mod find;
mod front;
pub mod http;
mod invitations;
pub mod limits;
mod moderation;
mod party;
mod people;
pub mod program;
pub mod providers;
mod relay;
pub mod relay_key;
mod rooms;
mod rounds;
pub mod rules;
mod secret;
mod service;
pub mod sqlite;
pub mod store;

pub use accounts::Returned;
pub use moderation::make_admin;
pub use service::{Clock, Fail, Retention, Service, Setup, System, Timing};
