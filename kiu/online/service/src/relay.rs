//! What the relay asks: whether a grant is good, and who should still be there.

use std::collections::HashSet;
use std::sync::atomic::Ordering;

use uprising_contract::{Visibility, GRANT_PREFIX};
use uprising_relay::authority::{AdmitRequest, Admitted, SyncRequest, SyncResponse};

use crate::rooms::Table;
use crate::secret;
use crate::service::{Fail, Service};
use crate::store::Store;

/// A connection may be missing from the relay's list for this long: the list can
/// have been on its way while the grant was accepted.
const SETTLING_IN_MS: i64 = 5000;

/// The connection of the seat at `at` is over, the seat waits for the next.
fn disconnect(table: &mut Table, at: usize) -> Result<(), Fail> {
    let now = table.now;
    let seat = &mut table.seats[at];
    seat.connection = None;
    seat.connected_at = None;
    seat.away_since = Some(now);
    seat.hold_until = Some(now + table.timing.hold_ms);
    table.rows.put_seat(seat)?;
    table.finish()
}

impl<S: Store> Service<S> {
    /// Uses up a grant. `None` if it isn't good, without saying why.
    pub fn admit(&self, request: &AdmitRequest) -> Result<Option<Admitted>, Fail> {
        if !request.grant.starts_with(GRANT_PREFIX) {
            return Ok(None);
        }
        let hash = secret::hash(&request.grant);
        self.store.transact(|rows| {
            let now = self.clock.now();
            let Some(seat) = rows.seat_by_grant(&hash)? else {
                return Ok(None);
            };
            if seat.grant_expires_at.is_none_or(|expires| expires <= now) {
                return Ok(None);
            }
            let Some(mut table) = self.table(rows, &seat.room_id, now)? else {
                return Ok(None);
            };
            let Some(at) = table.seat_of(&seat.player_id) else {
                return Ok(None);
            };
            // no such seat is ever given, and none would get further than here
            if seat.account_id.is_none() && table.room.visibility != Visibility::Invite {
                log::error!("a guest had a seat in a room for accounts");
                return Ok(None);
            }
            let seat = &mut table.seats[at];
            seat.grant_hash = None;
            seat.grant_expires_at = None;
            // an older connection it still had is over, the next sync ends it
            seat.connection = Some(request.connection.clone());
            seat.connected_at = Some(now);
            seat.hold_until = None;
            seat.away_since = None;
            seat.was_connected = true;
            seat.turn += 1;
            rows.put_seat(seat)?;
            let admitted = Admitted {
                room_id: seat.room_id.clone(),
                room_name: table.room.name.clone(),
                player_id: seat.player_id.clone(),
                nickname: seat.nickname.clone(),
                turn: seat.turn,
            };
            table.finish()?;
            Ok(Some(admitted))
        })
    }

    /// A connection ended. Nothing happens if its seat already has another.
    pub fn connection_left(&self, connection: &str) -> Result<(), Fail> {
        self.store.transact(|rows| {
            let Some(seat) = rows.seat_by_connection(connection)? else {
                return Ok(());
            };
            let now = self.clock.now();
            if let Some(mut table) = self.table(rows, &seat.room_id, now)? {
                if let Some(at) = table.seat_of(&seat.player_id) {
                    disconnect(&mut table, at)?;
                }
            }
            Ok(())
        })
    }

    /// Everyone the relay has. Seats it lost sight of start waiting, and it hears
    /// which connections have no seat any more.
    pub fn sync(&self, request: &SyncRequest) -> Result<SyncResponse, Fail> {
        let there: HashSet<&str> = request.connections.iter().map(String::as_str).collect();
        let close = self.store.transact(|rows| {
            let now = self.clock.now();
            let mut close = there.clone();
            for seat in rows.connected_seats()? {
                let connection = seat.connection.as_deref().unwrap_or_default();
                if there.contains(connection) {
                    close.remove(connection);
                } else if seat
                    .connected_at
                    .is_none_or(|since| since + SETTLING_IN_MS <= now)
                {
                    if let Some(mut table) = self.table(rows, &seat.room_id, now)? {
                        if let Some(at) = table.seat_of(&seat.player_id) {
                            disconnect(&mut table, at)?;
                        }
                    }
                }
            }
            Ok(close.into_iter().map(str::to_owned).collect())
        })?;
        self.relay_heard.store(self.clock.now(), Ordering::Relaxed);
        Ok(SyncResponse { close })
    }
}
