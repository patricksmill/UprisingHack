//! Rooms, seats, invitations and hosts.
//!
//! Time does things to a room: seats run out, a host has been away too long.
//! [`settle`] does whatever is due, and every operation on a room starts with it,
//! so nothing depends on a timer being punctual. A timer calls it too, for rooms
//! nobody asks about.

use unicode_normalization::UnicodeNormalization;
use uprising_contract::*;

use crate::secret;
use crate::service::{left, session, told, Fail, Service, Timing};
use crate::store::{Invite, Room as RoomRow, Rows, Seat as SeatRow, Store};

/// how long a seat token that ended still gets told why
const REMEMBER_ENDED_MS: i64 = 10 * 60 * 1000;

/// A room and its seats, as they are being changed.
pub(crate) struct Table<'a> {
    pub rows: &'a dyn Rows,
    pub timing: &'a Timing,
    pub now: i64,
    pub room: RoomRow,
    /// in the order they were taken
    pub seats: Vec<SeatRow>,
    changed: bool,
}

/// The room as it is now, `None` if it is gone.
pub(crate) fn settle<'a>(
    rows: &'a dyn Rows,
    timing: &'a Timing,
    room_id: &str,
    now: i64,
) -> Result<Option<Table<'a>>, Fail> {
    let Some(room) = rows.room(room_id)? else {
        return Ok(None);
    };
    let mut table = Table {
        rows,
        timing,
        now,
        seats: rows.seats(room_id)?,
        room,
        changed: false,
    };
    while let Some(late) = table
        .seats
        .iter()
        .position(|seat| seat.hold_until.is_some_and(|until| until <= now))
    {
        table.end_seat(late, "expired")?;
    }
    table.find_host();
    if table.save()? {
        return Ok(Some(table));
    }
    Ok(None)
}

impl Table<'_> {
    /// Gives the room to somebody else if its host is gone or away for too long.
    /// With nobody connected to take it, a host who is only away keeps it.
    fn find_host(&mut self) {
        if let Some(host) = &self.room.host_id {
            let lost = self
                .seats
                .iter()
                .find(|seat| seat.player_id == *host)
                .is_none_or(|seat| {
                    seat.away_since
                        .is_some_and(|since| since + self.timing.host_grace_ms <= self.now)
                });
            if !lost {
                return;
            }
        }
        // the longest-seated, places are unique so there are no ties
        let next = self.seats.iter().find(|seat| seat.connection.is_some());
        if let Some(next) = next {
            let next = next.player_id.clone();
            self.give_host(next);
        } else if let Some(host) = &self.room.host_id {
            if !self.seats.iter().any(|seat| seat.player_id == *host) {
                self.room.host_id = None;
                self.changed = true;
            }
        }
    }

    fn give_host(&mut self, player_id: String) {
        self.room.host_id = Some(player_id);
        self.room.host_epoch += 1;
        self.changed = true;
    }

    /// Writes the room. `false` when it has been empty for too long and is gone.
    pub fn save(&mut self) -> Result<bool, Fail> {
        let before = self.room.empty_since;
        self.room.empty_since = match self.seats.is_empty() {
            true => Some(before.unwrap_or(self.now)),
            false => None,
        };
        if let Some(since) = self.room.empty_since {
            if since + self.timing.empty_room_ms <= self.now {
                self.rows.drop_room(&self.room.id)?;
                return Ok(false);
            }
        }
        if self.changed {
            self.room.revision += 1;
            self.changed = false;
        } else if before == self.room.empty_since {
            return Ok(true);
        }
        self.rows.put_room(&self.room)?;
        Ok(true)
    }

    /// After a change to the seats: who is host now, then everything written.
    pub fn finish(&mut self) -> Result<(), Fail> {
        self.changed = true;
        self.find_host();
        self.save()?;
        Ok(())
    }

    /// Takes a seat away. `reason` is what its token gets told from now on.
    pub fn end_seat(&mut self, at: usize, reason: &str) -> Result<(), Fail> {
        let seat = self.seats.remove(at);
        self.rows.drop_seat(&seat.player_id)?;
        self.rows
            .put_ended_seat(&seat.token_hash, reason, self.now + REMEMBER_ENDED_MS)?;
        // an invitation is used by connecting, not by trying to
        if let Some(invite) = seat.invite_id.filter(|_| !seat.was_connected) {
            if let Some(mut invite) = self.rows.invite(&invite)? {
                invite.uses = invite.uses.saturating_sub(1);
                self.rows.put_invite(&invite)?;
            }
        }
        self.changed = true;
        Ok(())
    }

    pub fn seat_of(&self, player_id: &str) -> Option<usize> {
        self.seats
            .iter()
            .position(|seat| seat.player_id == player_id)
    }

    pub fn summary(&self) -> RoomSummary {
        let room = &self.room;
        RoomSummary {
            room_id: room.id.clone(),
            name: room.name.clone(),
            visibility: room.visibility,
            mode: room.mode,
            region: room.region.clone(),
            compatibility: room.compatibility.clone(),
            humans: self.seats.len() as u32,
            capacity: room.capacity,
            host_id: room.host_id.clone(),
            host_epoch: room.host_epoch,
            revision: room.revision,
            locked: false,
            password: false,
        }
    }

    pub fn view(&self) -> Room {
        let members = self.seats.iter().map(|seat| Member {
            player_id: seat.player_id.clone(),
            nickname: seat.nickname.clone(),
            guest: seat.account_id.is_none(),
            connected: seat.connection.is_some(),
            blocked: false,
        });
        Room {
            summary: self.summary(),
            members: members.collect(),
            round: None,
        }
    }

    /// Only the host's seat may go on.
    fn only_host(&self, at: usize) -> Result<(), Fail> {
        if self.room.host_id.as_ref() == Some(&self.seats[at].player_id) {
            return Ok(());
        }
        told(ErrorCode::Denied, "not_host", "only the host can do that")
    }
}

fn invalid<T>(what: &str, message: &str) -> Result<T, Fail> {
    told(ErrorCode::InvalidRequest, what, message)
}

/// Zero-width, direction-changing and other characters nobody sees.
fn invisible(letter: char) -> bool {
    letter.is_control()
        || matches!(letter,
            '\u{AD}' | '\u{34F}' | '\u{61C}' | '\u{115F}'..='\u{1160}' | '\u{17B4}'..='\u{17B5}'
            | '\u{180B}'..='\u{180F}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}' | '\u{3164}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}'
            | '\u{FFA0}' | '\u{FFF0}'..='\u{FFFB}' | '\u{E0000}'..='\u{E0FFF}')
}

fn check_name(what: &str, name: &str, most: usize) -> Result<(), Fail> {
    if name.is_empty()
        || name.trim() != name
        || name.chars().count() > most
        || name.chars().any(invisible)
    {
        return invalid(
            what,
            &format!("{what} takes 1 to {most} visible characters"),
        );
    }
    Ok(())
}

/// Nicknames with the same key are the same nickname.
fn nickname_key(nickname: &str) -> String {
    let folded: String = nickname.nfkc().flat_map(char::to_lowercase).collect();
    folded.nfkc().collect()
}

fn check_compatibility(compatibility: &Compatibility) -> Result<(), Fail> {
    let profile = compatibility.profile.chars().count();
    if compatibility.protocol == 0 || !(1..=128).contains(&profile) {
        return invalid("compatibility", "the compatibility isn't valid");
    }
    Ok(())
}

/// What a new seat starts as.
struct NewSeat {
    nickname: String,
    account_id: Option<String>,
    invite_id: Option<String>,
    request_hash: Option<String>,
}

impl<S: Store> Service<S> {
    /// Takes a seat and gives its token.
    fn take_seat(&self, table: &mut Table, new: NewSeat) -> Result<Seat, Fail> {
        let token = secret::token(SEAT_PREFIX)?;
        let now = table.now;
        let seat = SeatRow {
            player_id: secret::id("p_")?,
            room_id: table.room.id.clone(),
            place: table.seats.last().map_or(1, |seat| seat.place + 1),
            token_hash: secret::hash(&token),
            request_hash: new.request_hash,
            account_id: new.account_id,
            invite_id: new.invite_id,
            nickname_key: nickname_key(&new.nickname),
            nickname: new.nickname,
            reserved_at: now,
            hold_until: Some(
                now + self
                    .timing
                    .reservation_ms
                    .min(self.timing.longest_reservation_ms),
            ),
            connection: None,
            connected_at: None,
            away_since: None,
            was_connected: false,
            turn: 0,
            grant_hash: None,
            grant_expires_at: None,
        };
        table.rows.put_seat(&seat)?;
        table.seats.push(seat);
        Ok(self.seat_answer(&table.seats[table.seats.len() - 1], token, now))
    }

    fn seat_answer(&self, seat: &SeatRow, seat_token: String, now: i64) -> Seat {
        let until = seat.hold_until.unwrap_or(now + self.timing.hold_ms);
        Seat {
            player_id: seat.player_id.clone(),
            seat_token,
            nickname: seat.nickname.clone(),
            expires_in_ms: left(until, now),
        }
    }

    /// Runs `work` on the room a seat token belongs to, with the seat's index.
    fn with_seat<T>(
        &self,
        token: Option<&str>,
        work: impl Fn(&mut Table, usize) -> Result<T, Fail>,
    ) -> Result<T, Fail> {
        let hash = token
            .filter(|token| token.starts_with(SEAT_PREFIX))
            .map(secret::hash)
            .unwrap_or_default();
        self.store.transact(|rows| {
            let now = self.clock.now();
            if let Some(seat) = rows.seat_by_token(&hash)? {
                if let Some(mut table) = settle(rows, &self.timing, &seat.room_id, now)? {
                    if let Some(at) = table.seat_of(&seat.player_id) {
                        return work(&mut table, at);
                    }
                }
            }
            match rows.ended_seat(&hash)?.as_deref() {
                Some("expired") => {
                    told(ErrorCode::Expired, "seat", "the seat was not used in time")
                }
                Some("removed") => told(ErrorCode::Denied, "removed", "the host removed you"),
                Some("invite_revoked") => told(
                    ErrorCode::Denied,
                    "invite_revoked",
                    "the invitation was withdrawn",
                ),
                _ => told(
                    ErrorCode::Unauthenticated,
                    "seat_invalid",
                    "this is no seat",
                ),
            }
        })
    }

    pub fn create(
        &self,
        token: Option<&str>,
        request: &CreateRequest,
    ) -> Result<CreateResponse, Fail> {
        self.store.transact(|rows| {
            let now = self.clock.now();
            let session = session(rows, token, now)?;
            check_name("name", &request.name, 64)?;
            check_name("nickname", &request.nickname, 32)?;
            check_compatibility(&request.compatibility)?;
            if !(2..=6).contains(&request.capacity) {
                return invalid("capacity", "a room takes 2 to 6 people");
            }
            if request.visibility == Visibility::Friends {
                return told(
                    ErrorCode::Unavailable,
                    "not_supported",
                    "friends-only rooms are not available yet",
                );
            }
            if request.region != self.region {
                return told(
                    ErrorCode::Unavailable,
                    "region",
                    "there is no relay in that region",
                );
            }
            self.relay_answers(now)?;
            let room = RoomRow {
                id: secret::id("r_")?,
                name: request.name.clone(),
                visibility: request.visibility,
                mode: request.mode,
                region: request.region.clone(),
                compatibility: request.compatibility.clone(),
                capacity: request.capacity,
                host_id: None,
                host_epoch: 1,
                revision: 1,
                empty_since: None,
                created_at: now,
            };
            rows.put_room(&room)?;
            let mut table = Table {
                rows,
                timing: &self.timing,
                now,
                room,
                seats: Vec::new(),
                changed: false,
            };
            let seat = self.take_seat(
                &mut table,
                NewSeat {
                    nickname: request.nickname.clone(),
                    account_id: Some(session.account_id),
                    invite_id: None,
                    request_hash: None,
                },
            )?;
            table.room.host_id = Some(seat.player_id.clone());
            rows.put_room(&table.room)?;
            Ok(CreateResponse {
                room: table.view(),
                seat,
            })
        })
    }

    pub fn list(&self, token: Option<&str>) -> Result<ListResponse, Fail> {
        self.store.transact(|rows| {
            let now = self.clock.now();
            session(rows, token, now)?;
            let mut rooms = Vec::new();
            for id in rows.room_ids()? {
                if let Some(table) = settle(rows, &self.timing, &id, now)? {
                    let public = table.room.visibility == Visibility::Public;
                    if public && !table.seats.is_empty() {
                        rooms.push(table.summary());
                    }
                }
            }
            Ok(ListResponse { rooms })
        })
    }

    /// The room of an invitation, whether or not the invitation still works.
    fn invited<'a>(
        &'a self,
        rows: &'a dyn Rows,
        code: &str,
        now: i64,
    ) -> Result<(Table<'a>, Invite), Fail> {
        let hash = secret::invite_hash(code);
        if let Some(invite) = rows.invite_by_code(&hash)? {
            if let Some(table) = settle(rows, &self.timing, &invite.room_id, now)? {
                // again, settling may have given a use back
                if let Some(invite) = rows.invite_by_code(&hash)? {
                    return Ok((table, invite));
                }
            }
        }
        told(ErrorCode::NotFound, "invite", "there is no such invitation")
    }

    pub fn resolve_invite(
        &self,
        request: &ResolveInviteRequest,
    ) -> Result<ResolveInviteResponse, Fail> {
        self.store.transact(|rows| {
            let now = self.clock.now();
            let (table, invite) = self.invited(rows, &request.code, now)?;
            usable(&invite, now)?;
            Ok(ResolveInviteResponse {
                room: table.summary(),
                expires_in_ms: left(invite.expires_at, now),
            })
        })
    }

    pub fn reserve(
        &self,
        token: Option<&str>,
        request: &ReserveRequest,
    ) -> Result<ReserveResponse, Fail> {
        self.store.transact(|rows| {
            let now = self.clock.now();
            check_name("nickname", &request.nickname, 32)?;
            check_compatibility(&request.compatibility)?;
            if !(22..=64).contains(&request.request_id.len()) {
                return invalid("request_id", "request_id takes 22 to 64 characters");
            }
            // a session that isn't valid is an error, not a guest
            let account = match token {
                Some(_) => Some(session(rows, token, now)?.account_id),
                None => None,
            };
            let (mut table, invite) = match &request.target {
                Target::InviteCode(code) => {
                    let (table, invite) = self.invited(rows, code, now)?;
                    (table, Some(invite))
                }
                Target::InvitationId(_) => {
                    return told(
                        ErrorCode::NotFound,
                        "invitation",
                        "there is no such invitation",
                    );
                }
                Target::RoomId(id) => {
                    let table = settle(rows, &self.timing, id, now)?
                        .filter(|table| table.room.visibility == Visibility::Public);
                    let Some(table) = table else {
                        // a private room doesn't say that it exists
                        return told(ErrorCode::NotFound, "room", "there is no such room");
                    };
                    (table, None)
                }
            };
            if table.room.visibility == Visibility::Public && account.is_none() {
                return told(
                    ErrorCode::Denied,
                    "account_required",
                    "public rooms need a signed-in account",
                );
            }

            let request_hash = secret::hash(&request.request_id);
            let same = table.seats.iter().position(|seat| {
                seat.account_id == account
                    && (account.is_some() || seat.request_hash.as_ref() == Some(&request_hash))
            });
            if let Some(at) = same {
                // the answer got lost, or the account comes from elsewhere: the
                // same seat, and the old token ends
                let token = secret::token(SEAT_PREFIX)?;
                let seat = &mut table.seats[at];
                seat.token_hash = secret::hash(&token);
                seat.request_hash = Some(request_hash);
                rows.put_seat(seat)?;
                return Ok(ReserveResponse {
                    seat: self.seat_answer(seat, token, now),
                    room: table.view(),
                });
            }

            if let Some(invite) = &invite {
                usable(invite, now)?;
            }
            if table.room.compatibility != request.compatibility {
                return Err(Fail::Told(ErrorBody {
                    code: ErrorCode::Incompatible,
                    reason: "profile".into(),
                    message: "the room plays with another setup".into(),
                    expected: Some(table.room.compatibility.clone()),
                    retry_after_ms: None,
                }));
            }
            if table.seats.len() >= table.room.capacity as usize {
                return told(ErrorCode::Full, "room", "the room is full");
            }
            let key = nickname_key(&request.nickname);
            if table.seats.iter().any(|seat| seat.nickname_key == key) {
                return told(
                    ErrorCode::Conflict,
                    "nickname_taken",
                    "someone in the room has that nickname",
                );
            }
            let invite_id = invite.as_ref().map(|invite| invite.id.clone());
            if let Some(mut invite) = invite {
                invite.uses += 1;
                rows.put_invite(&invite)?;
            }
            let seat = self.take_seat(
                &mut table,
                NewSeat {
                    nickname: request.nickname.clone(),
                    account_id: account,
                    invite_id,
                    request_hash: Some(request_hash),
                },
            )?;
            table.finish()?;
            Ok(ReserveResponse {
                room: table.view(),
                seat,
            })
        })
    }

    /// Join and reconnect: a new grant for the seat, the last one ends.
    pub fn admission(&self, token: Option<&str>) -> Result<AdmissionResponse, Fail> {
        self.with_seat(token, |table, at| {
            let now = table.now;
            self.relay_answers(now)?;
            let grant = secret::token(GRANT_PREFIX)?;
            let mut expires = now + self.timing.grant_ms;
            let seat = &mut table.seats[at];
            if !seat.was_connected {
                let last = seat.reserved_at + self.timing.longest_reservation_ms;
                seat.hold_until = Some((now + self.timing.reservation_ms).min(last));
            }
            if let Some(until) = seat.hold_until {
                expires = expires.min(until);
            }
            seat.grant_hash = Some(secret::hash(&grant));
            seat.grant_expires_at = Some(expires);
            table.rows.put_seat(seat)?;
            let grant = Grant {
                relay: self.relay.clone(),
                grant,
                nickname: seat.nickname.clone(),
                expires_in_ms: left(expires, now),
            };
            Ok(AdmissionResponse {
                room: table.view(),
                grant,
            })
        })
    }

    pub fn leave(&self, token: Option<&str>) -> Result<Done, Fail> {
        self.with_seat(token, |table, at| {
            table.end_seat(at, "left")?;
            table.finish()?;
            Ok(Done {})
        })
    }

    pub fn seat_room(&self, token: Option<&str>) -> Result<RoomResponse, Fail> {
        self.with_seat(token, |table, _| Ok(RoomResponse { room: table.view() }))
    }

    pub fn create_invite(
        &self,
        token: Option<&str>,
        request: &CreateInviteRequest,
    ) -> Result<CreateInviteResponse, Fail> {
        self.with_seat(token, |table, at| {
            table.only_host(at)?;
            if table.room.visibility == Visibility::Public {
                return told(
                    ErrorCode::Conflict,
                    "public_room",
                    "public rooms take no invitations",
                );
            }
            if !(1..=16).contains(&request.uses) {
                return invalid("uses", "an invitation takes 1 to 16 uses");
            }
            if !(60_000..=86_400_000).contains(&request.lasts_ms) {
                return invalid("lasts_ms", "an invitation lasts a minute to a day");
            }
            let code = secret::invite_code()?;
            let invite = Invite {
                id: secret::id("i_")?,
                room_id: table.room.id.clone(),
                code_hash: secret::invite_hash(&code),
                most_uses: request.uses,
                uses: 0,
                expires_at: table.now + request.lasts_ms as i64,
                revoked: false,
            };
            table.rows.put_invite(&invite)?;
            Ok(CreateInviteResponse {
                invite_id: invite.id,
                code,
                uses: request.uses,
                expires_in_ms: request.lasts_ms,
            })
        })
    }

    /// Ends an invitation, and the seats it got people who never connected.
    /// Those who did stay, removing them is a decision of its own.
    pub fn revoke_invite(
        &self,
        token: Option<&str>,
        request: &RevokeInviteRequest,
    ) -> Result<RoomResponse, Fail> {
        self.with_seat(token, |table, at| {
            table.only_host(at)?;
            let invite = table.rows.invite(&request.invite_id)?;
            let Some(mut invite) = invite.filter(|invite| invite.room_id == table.room.id) else {
                return told(ErrorCode::NotFound, "invite", "there is no such invitation");
            };
            invite.revoked = true;
            table.rows.put_invite(&invite)?;
            while let Some(unused) = table
                .seats
                .iter()
                .position(|seat| seat.invite_id.as_ref() == Some(&invite.id) && !seat.was_connected)
            {
                table.end_seat(unused, "invite_revoked")?;
            }
            table.finish()?;
            Ok(RoomResponse { room: table.view() })
        })
    }

    pub fn transfer_host(
        &self,
        token: Option<&str>,
        request: &PlayerRequest,
    ) -> Result<RoomResponse, Fail> {
        self.with_seat(token, |table, at| {
            table.only_host(at)?;
            let Some(to) = table.seat_of(&request.player_id) else {
                return no_member();
            };
            if table.seats[to].connection.is_none() {
                return told(
                    ErrorCode::Conflict,
                    "not_connected",
                    "that member is not connected",
                );
            }
            if to != at {
                table.give_host(request.player_id.clone());
                table.finish()?;
            }
            Ok(RoomResponse { room: table.view() })
        })
    }

    pub fn remove_member(
        &self,
        token: Option<&str>,
        request: &PlayerRequest,
    ) -> Result<RoomResponse, Fail> {
        self.with_seat(token, |table, at| {
            table.only_host(at)?;
            match table.seat_of(&request.player_id) {
                None => return no_member(),
                Some(own) if own == at => return invalid("player_id", "leave instead"),
                Some(other) => table.end_seat(other, "removed")?,
            }
            table.finish()?;
            Ok(RoomResponse { room: table.view() })
        })
    }

    /// What is due in every room, and forgetting what is over.
    pub fn tick(&self) -> Result<(), Fail> {
        let rooms = self.store.transact(|rows| {
            rows.purge(self.clock.now())?;
            rows.room_ids()
        })?;
        for id in rooms {
            self.store
                .transact(|rows| settle(rows, &self.timing, &id, self.clock.now()).map(drop))?;
        }
        Ok(())
    }
}

fn no_member<T>() -> Result<T, Fail> {
    told(ErrorCode::NotFound, "player", "there is no such member")
}

/// Whether an invitation still lets somebody new in.
fn usable(invite: &Invite, now: i64) -> Result<(), Fail> {
    if invite.revoked {
        return told(
            ErrorCode::Denied,
            "invite_revoked",
            "the invitation was withdrawn",
        );
    }
    if invite.expires_at <= now {
        return told(ErrorCode::Expired, "invite", "the invitation has expired");
    }
    if invite.uses >= invite.most_uses {
        return told(
            ErrorCode::Denied,
            "invite_used",
            "the invitation has been used",
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nicknames_compare_without_case_or_form() {
        for same in ["pit", "PIT", "Ｐｉｔ", "𝐏𝐢𝐭"] {
            assert_eq!(nickname_key(same), nickname_key("Pit"), "{same}");
        }
        // one letter, or a letter and an accent
        assert_eq!(nickname_key("Jos\u{e9}"), nickname_key("jose\u{301}"));
        assert_ne!(nickname_key("Pit"), nickname_key("Pit2"));
        // Cyrillic, documented as not caught
        assert_ne!(nickname_key("Pit"), nickname_key("Р\u{456}t"));
    }

    #[test]
    fn nicknames_hide_nothing() {
        for good in ["P", "ピット", "Lady Palutena", &"x".repeat(32)] {
            assert!(check_name("nickname", good, 32).is_ok(), "{good}");
        }
        for bad in [
            "",
            " ",
            "Pit ",
            "P\u{200B}it",
            "\u{202E}tiP",
            "P\nit",
            &"x".repeat(33),
        ] {
            assert!(check_name("nickname", bad, 32).is_err(), "{bad:?}");
        }
    }
}
