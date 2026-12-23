//! Rooms, seats, invitations and hosts.
//!
//! Time does things to a room: seats run out, a host has been away too long.
//! [`settle`] does whatever is due, and every operation on a room starts with it,
//! so nothing depends on a timer being punctual. A timer calls it too, for rooms
//! nobody asks about.

use std::collections::HashSet;
use std::sync::atomic::Ordering;

use unicode_normalization::UnicodeNormalization;
use uprising_contract::*;

use crate::moderation::player;
use crate::secret;
use crate::service::{left, session, told, Fail, Service, Timing};
use crate::store::{self, Invite, Room as RoomRow, Rows, Seat as SeatRow, Store};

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
    pub changed: bool,
}

/// The room as it is now, `None` if it is gone.
fn settle<'a>(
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
    table.find_host()?;
    if table.save()? {
        return Ok(Some(table));
    }
    Ok(None)
}

impl Table<'_> {
    /// Gives the room to somebody else if its host is gone or away for too long.
    /// With nobody connected to take it, a host who is only away keeps it.
    fn find_host(&mut self) -> Result<(), Fail> {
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
                return Ok(());
            }
        }
        // the longest-seated, places are unique so there are no ties
        let next = self.seats.iter().find(|seat| seat.connection.is_some());
        if let Some(next) = next {
            let next = next.player_id.clone();
            self.give_host(next)?;
        } else if let Some(host) = &self.room.host_id {
            if !self.seats.iter().any(|seat| seat.player_id == *host) {
                self.room.host_id = None;
                self.changed = true;
            }
        }
        Ok(())
    }

    fn give_host(&mut self, player_id: String) -> Result<(), Fail> {
        self.room.host_id = Some(player_id);
        self.room.host_epoch += 1;
        self.changed = true;
        self.end_lost_parties()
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
        self.find_host()?;
        self.save()?;
        Ok(())
    }

    /// Takes a seat away. `reason` is what its token gets told from now on.
    pub fn end_seat(&mut self, at: usize, reason: &str) -> Result<(), Fail> {
        let seat = self.seats.remove(at);
        self.rows.drop_seat(&seat.player_id)?;
        self.rows
            .put_ended_seat(&seat.token_hash, reason, self.now + REMEMBER_ENDED_MS)?;
        if let Some(account_id) = seat.account_id.filter(|_| seat.was_connected) {
            self.rows.put_past_player(&store::PastPlayer {
                player_id: seat.player_id,
                room_id: seat.room_id,
                account_id,
                nickname: seat.nickname,
                from_at: seat.reserved_at,
                until_at: self.now,
            })?;
        }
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
            locked: room.locked,
            password: room.password_hash.is_some(),
        }
    }

    pub fn seat_of_account(&self, account_id: &str) -> Option<usize> {
        let account = Some(account_id);
        let is_it = |seat: &SeatRow| seat.account_id.as_deref() == account;
        self.seats.iter().position(is_it)
    }

    /// none for a guest, or without a host
    fn host_account(&self) -> Option<&str> {
        let at = self.seat_of(self.room.host_id.as_deref()?)?;
        self.seats[at].account_id.as_deref()
    }

    /// Whether the room doesn't exist as far as this account is told.
    pub fn is_hidden(&self, account_id: &str) -> Result<bool, Fail> {
        match self.host_account() {
            Some(host) => self.rows.is_blocked(host, account_id),
            None => Ok(false),
        }
    }

    /// Whether this account gets to the room without being invited.
    pub fn is_open_to(&self, account_id: &str) -> Result<bool, Fail> {
        Ok(!self.is_hidden(account_id)?
            && match self.room.visibility {
                Visibility::Public => true,
                Visibility::Invite => false,
                Visibility::Friends => match self.host_account() {
                    Some(host) => self.rows.are_friends(host, account_id)?,
                    None => false,
                },
            })
    }

    /// Friends a seat is kept for, who don't have one yet.
    pub fn kept_for(&self) -> Result<HashSet<String>, Fail> {
        let invitations = self.rows.invitations_into(&self.room.id)?;
        let kept = invitations
            .into_iter()
            .filter(|it| it.seat_until.is_some_and(|until| until > self.now))
            .map(|it| it.to_id)
            .filter(|account| self.seat_of_account(account).is_none());
        Ok(kept.collect())
    }

    /// The room as one of its members sees it.
    pub fn view(&self, viewer: Option<&str>) -> Result<Room, Fail> {
        let blocked = match viewer {
            Some(viewer) => blocked_by(self.rows, viewer)?,
            None => HashSet::new(),
        };
        let members = self.seats.iter().map(|seat| Member {
            player_id: seat.player_id.clone(),
            nickname: seat.nickname.clone(),
            guest: seat.account_id.is_none(),
            connected: seat.connection.is_some(),
            blocked: (seat.account_id.as_ref()).is_some_and(|account| blocked.contains(account)),
        });
        // a room is no worse off for not knowing
        let round = self.rows.round(&self.room.id).unwrap_or_else(|fail| {
            log::error!("no round for a room, {fail:?}");
            None
        });
        Ok(Room {
            summary: self.summary(),
            members: members.collect(),
            members_invite: self.room.members_invite,
            round: round.map(|round| Round {
                open: round.counted.is_none(),
                round_id: round.id,
                number: round.number,
            }),
        })
    }

    pub fn view_from(&self, at: usize) -> Result<Room, Fail> {
        self.view(self.seats[at].account_id.as_deref())
    }

    /// Only the host's seat may go on.
    pub fn only_host(&self, at: usize) -> Result<(), Fail> {
        if self.room.host_id.as_ref() == Some(&self.seats[at].player_id) {
            return Ok(());
        }
        told(ErrorCode::Denied, "not_host", "only the host can do that")
    }
}

/// Whom an account has blocked.
pub(crate) fn blocked_by(rows: &dyn Rows, account_id: &str) -> Result<HashSet<String>, Fail> {
    let blocks = rows.blocks(account_id)?;
    Ok(blocks.into_iter().map(|block| block.who_id).collect())
}

pub(crate) fn invalid<T>(what: &str, message: &str) -> Result<T, Fail> {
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

pub(crate) fn check_name(what: &str, name: &str, most: usize) -> Result<(), Fail> {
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
pub(crate) fn nickname_key(nickname: &str) -> String {
    let folded: String = nickname.nfkc().flat_map(char::to_lowercase).collect();
    folded.nfkc().collect()
}

pub(crate) fn check_compatibility(compatibility: &Compatibility) -> Result<(), Fail> {
    let profile = compatibility.profile.chars().count();
    if compatibility.protocol == 0 || !(1..=128).contains(&profile) {
        return invalid("compatibility", "the compatibility isn't valid");
    }
    Ok(())
}

pub(crate) fn check_request_id(request_id: &str) -> Result<(), Fail> {
    if (22..=64).contains(&request_id.len()) {
        return Ok(());
    }
    invalid("request_id", "request_id takes 22 to 64 characters")
}

/// What somebody typed for a room's password, and the hash it is known to fit.
#[derive(Default)]
pub(crate) struct Typed<'a> {
    password: Option<&'a str>,
    fits: Option<String>,
}

/// Either done, or first the typed password has to be compared with this hash.
pub(crate) enum Entry<T> {
    Done(T),
    Compare(String),
}

/// Somebody asking for a seat.
pub(crate) struct Newcomer<'a> {
    pub account_id: Option<String>,
    pub nickname: &'a str,
    pub compatibility: &'a Compatibility,
    pub request_hash: String,
    /// the code they came with
    pub invite: Option<Invite>,
    /// hash of the party secret they came with, and whether that is over
    pub party: Option<(String, bool)>,
    /// the host asked them in
    pub vouched: bool,
    /// how many more seats have to be free, and for whom
    pub friend_ids: &'a [String],
}

/// What a new seat starts as.
struct NewSeat {
    nickname: String,
    account_id: Option<String>,
    invite_id: Option<String>,
    party_from: Option<String>,
    request_hash: Option<String>,
}

impl<S: Store> Service<S> {
    /// The room with everything done that was due, `None` if it is gone.
    pub(crate) fn table<'a>(
        &'a self,
        rows: &'a dyn Rows,
        room_id: &str,
        now: i64,
    ) -> Result<Option<Table<'a>>, Fail> {
        settle(rows, &self.setup.timing, room_id, now)
    }

    /// Runs `work`, again after comparing a password if it needs that. Comparing
    /// is slow, so it can't happen within a transaction.
    pub(crate) fn with_password<T>(
        &self,
        password: Option<&str>,
        work: impl Fn(&dyn Rows, &Typed) -> Result<Entry<T>, Fail>,
    ) -> Result<T, Fail> {
        let mut typed = Typed {
            password,
            fits: None,
        };
        // once more for each time the host changes it meanwhile
        for _ in 0..3 {
            match self.store.transact(|rows| work(rows, &typed))? {
                Entry::Done(done) => return Ok(done),
                Entry::Compare(hash) => {
                    if !secret::password_fits(password.unwrap_or_default(), &hash)? {
                        break;
                    }
                    typed.fits = Some(hash);
                }
            }
        }
        told(
            ErrorCode::Denied,
            "password_wrong",
            "that is not the room's password",
        )
    }

    /// The one way to a seat, whatever led here. Whether the room may be known
    /// to them at all is for the caller to have checked.
    pub(crate) fn enter(
        &self,
        table: &mut Table,
        who: Newcomer,
        typed: &Typed,
    ) -> Result<Entry<Seat>, Fail> {
        let rows = table.rows;
        if table.room.visibility != Visibility::Invite && who.account_id.is_none() {
            return told(
                ErrorCode::Denied,
                "account_required",
                "this room needs a signed-in account",
            );
        }
        let here = |id: &String| table.seat_of_account(id).is_some();
        let coming = who.friend_ids.iter().filter(|id| !here(id)).count();
        let kept = table.kept_for()?;
        let kept_for_others = kept
            .iter()
            .filter(|&id| Some(id) != who.account_id.as_ref() && !who.friend_ids.contains(id))
            .count();
        let taken = table.seats.len() + kept_for_others + coming;
        let most = table.room.capacity as usize;
        let full = || told(ErrorCode::Full, "room", "the room is full");

        let same = table.seats.iter().position(|seat| {
            seat.account_id == who.account_id
                && (who.account_id.is_some()
                    || seat.request_hash.as_ref() == Some(&who.request_hash))
        });
        if let Some(at) = same {
            // the answer got lost, or the account comes from elsewhere: the
            // same seat, and the old token ends
            if coming > 0 && taken > most {
                return full();
            }
            let token = secret::token(SEAT_PREFIX)?;
            let seat = &mut table.seats[at];
            seat.token_hash = secret::hash(&token);
            seat.request_hash = Some(who.request_hash);
            rows.put_seat(seat)?;
            return Ok(Entry::Done(self.seat_answer(seat, token, table.now)));
        }

        if let Some(account_id) = &who.account_id {
            if rows.is_barred(&table.room.id, account_id)? {
                return told(ErrorCode::Denied, "removed", "the host removed you");
            }
        }
        if let Some(invite) = &who.invite {
            usable(invite, table.now)?;
        }
        if table.room.locked {
            return told(ErrorCode::Denied, "locked", "the room is locked");
        }
        if matches!(who.party, Some((_, true))) {
            return party_over();
        }
        if table.room.compatibility != *who.compatibility {
            return Err(Fail::Told(ErrorBody {
                code: ErrorCode::Incompatible,
                reason: "profile".into(),
                message: "the room plays with another setup".into(),
                expected: Some(table.room.compatibility.clone()),
                retry_after_ms: None,
            }));
        }
        if let Some(hash) = table.room.password_hash.as_ref().filter(|_| !who.vouched) {
            if typed.password.is_none() {
                return told(
                    ErrorCode::Denied,
                    "password_required",
                    "the room has a password",
                );
            }
            if typed.fits.as_ref() != Some(hash) {
                return Ok(Entry::Compare(hash.clone()));
            }
        }
        if taken >= most {
            return full();
        }
        let key = nickname_key(who.nickname);
        if table.seats.iter().any(|seat| seat.nickname_key == key) {
            return told(
                ErrorCode::Conflict,
                "nickname_taken",
                "someone in the room has that nickname",
            );
        }
        let invite_id = who.invite.as_ref().map(|invite| invite.id.clone());
        if let Some(mut invite) = who.invite {
            invite.uses += 1;
            rows.put_invite(&invite)?;
        }
        let seat = self.take_seat(
            table,
            NewSeat {
                nickname: who.nickname.into(),
                account_id: who.account_id,
                invite_id,
                party_from: who.party.map(|party| party.0),
                request_hash: Some(who.request_hash),
            },
        )?;
        table.finish()?;
        Ok(Entry::Done(seat))
    }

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
                    .setup
                    .timing
                    .reservation_ms
                    .min(self.setup.timing.longest_reservation_ms),
            ),
            connection: None,
            connected_at: None,
            away_since: None,
            was_connected: false,
            turn: 0,
            grant_hash: None,
            grant_expires_at: None,
            party_hash: None,
            party_over: false,
            party_from: new.party_from,
        };
        table.rows.put_seat(&seat)?;
        table.seats.push(seat);
        Ok(self.seat_answer(&table.seats[table.seats.len() - 1], token, now))
    }

    fn seat_answer(&self, seat: &SeatRow, seat_token: String, now: i64) -> Seat {
        let until = seat.hold_until.unwrap_or(now + self.setup.timing.hold_ms);
        Seat {
            player_id: seat.player_id.clone(),
            seat_token,
            nickname: seat.nickname.clone(),
            expires_in_ms: left(until, now),
        }
    }

    /// Runs `work` on the room a seat token belongs to, with the seat's index.
    pub(crate) fn with_seat<T>(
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
                if let Some(mut table) = self.table(rows, &seat.room_id, now)? {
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
                Some("suspended") => told(
                    ErrorCode::Denied,
                    "suspended",
                    "this account is suspended here",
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
            let session = player(rows, token, now)?;
            check_name("name", &request.name, 64)?;
            check_name("nickname", &request.nickname, 32)?;
            check_compatibility(&request.compatibility)?;
            if !(2..=6).contains(&request.capacity) {
                return invalid("capacity", "a room takes 2 to 6 people");
            }
            if request.region != self.setup.region {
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
                locked: false,
                password_hash: None,
                party_id: secret::id("g_")?,
                members_invite: false,
            };
            rows.put_room(&room)?;
            let mut table = Table {
                rows,
                timing: &self.setup.timing,
                now,
                room,
                seats: Vec::new(),
                changed: false,
            };
            let seat = self.take_seat(
                &mut table,
                NewSeat {
                    nickname: request.nickname.clone(),
                    account_id: Some(session.account_id.clone()),
                    invite_id: None,
                    party_from: None,
                    request_hash: None,
                },
            )?;
            table.room.host_id = Some(seat.player_id.clone());
            rows.put_room(&table.room)?;
            Ok(CreateResponse {
                room: table.view(Some(&session.account_id))?,
                seat,
            })
        })
    }

    /// The room of an invitation, whether or not the invitation still works.
    fn invited<'a>(
        &'a self,
        rows: &'a dyn Rows,
        code: &str,
        account_id: Option<&str>,
        now: i64,
    ) -> Result<(Table<'a>, Invite), Fail> {
        let hash = secret::invite_hash(code);
        if let Some(invite) = rows.invite_by_code(&hash)? {
            if let Some(table) = self.table(rows, &invite.room_id, now)? {
                // again, settling may have given a use back
                let invite = rows.invite_by_code(&hash)?;
                let hidden = match account_id {
                    Some(account_id) => table.is_hidden(account_id)?,
                    None => false,
                };
                if let Some(invite) = invite.filter(|_| !hidden) {
                    return Ok((table, invite));
                }
            }
        }
        told(ErrorCode::NotFound, "invite", "there is no such invitation")
    }

    pub fn resolve_invite(
        &self,
        token: Option<&str>,
        request: &ResolveInviteRequest,
    ) -> Result<ResolveInviteResponse, Fail> {
        self.store.transact(|rows| {
            let now = self.clock.now();
            // needs no account, but one that is there is minded
            let account = session(rows, token, now).ok().map(|it| it.account_id);
            let (table, invite) = self.invited(rows, &request.code, account.as_deref(), now)?;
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
        check_name("nickname", &request.nickname, 32)?;
        check_compatibility(&request.compatibility)?;
        check_request_id(&request.request_id)?;
        match &request.target {
            Target::InviteCode(code) => self.count_code(&secret::invite_hash(code))?,
            Target::PartySecret(secret) => self.count_code(&secret::hash(secret))?,
            Target::RoomId(_) | Target::InvitationId(_) => {}
        }
        self.with_password(request.password.as_deref(), |rows, typed| {
            let now = self.clock.now();
            // a session that isn't valid is an error, not a guest
            let account_id = match token {
                Some(_) => Some(player(rows, token, now)?.account_id),
                None => None,
            };
            let mut invite = None;
            let mut party = None;
            let mut vouched = false;
            let mut table = match &request.target {
                Target::InviteCode(code) => {
                    let (table, found) = self.invited(rows, code, account_id.as_deref(), now)?;
                    invite = Some(found);
                    table
                }
                Target::InvitationId(id) => {
                    let account_id = match &account_id {
                        Some(account_id) => account_id,
                        None => return no_invitation(),
                    };
                    let (table, invitation) = self.invitation(rows, id, account_id, now)?;
                    vouched = invitation.vouched;
                    table
                }
                Target::PartySecret(secret) => {
                    let hash = secret::hash(secret);
                    let (table, over) = self.by_party(rows, &hash, account_id.as_deref(), now)?;
                    party = Some((hash, over));
                    table
                }
                Target::RoomId(id) => self.by_id(rows, id, account_id.as_deref(), now)?,
            };
            let who = Newcomer {
                account_id: account_id.clone(),
                nickname: &request.nickname,
                compatibility: &request.compatibility,
                request_hash: secret::hash(&request.request_id),
                invite,
                party,
                vouched,
                friend_ids: &[],
            };
            Ok(match self.enter(&mut table, who, typed)? {
                Entry::Compare(hash) => Entry::Compare(hash),
                Entry::Done(seat) => Entry::Done(ReserveResponse {
                    room: table.view(account_id.as_deref())?,
                    seat,
                }),
            })
        })
    }

    /// A room somebody names. One that isn't for them doesn't say it exists.
    pub(crate) fn by_id<'a>(
        &'a self,
        rows: &'a dyn Rows,
        room_id: &str,
        account_id: Option<&str>,
        now: i64,
    ) -> Result<Table<'a>, Fail> {
        if let Some(table) = self.table(rows, room_id, now)? {
            let public = table.room.visibility == Visibility::Public;
            let known = match account_id {
                // it is only told to sign in
                None => public,
                Some(account_id) => {
                    let member = table.room.visibility != Visibility::Invite
                        && table.seat_of_account(account_id).is_some();
                    member || table.is_open_to(account_id)?
                }
            };
            if known {
                return Ok(table);
            }
        }
        told(ErrorCode::NotFound, "room", "there is no such room")
    }

    /// Join and reconnect: a new grant for the seat, the last one ends.
    pub fn admission(
        &self,
        token: Option<&str>,
        request: &JoinRequest,
    ) -> Result<AdmissionResponse, Fail> {
        self.with_seat(token, |table, at| {
            let now = table.now;
            let room = table.view_from(at)?;
            if !table.seats[at].was_connected
                && room.members.iter().any(|member| member.blocked)
                && request.seen_revision != Some(room.summary.revision)
            {
                return told(
                    ErrorCode::Conflict,
                    "blocked_player",
                    "somebody you blocked is in the room, look at it again before joining",
                );
            }
            self.relay_answers(now)?;
            let grant = secret::token(GRANT_PREFIX)?;
            let mut expires = now + self.setup.timing.grant_ms;
            let seat = &mut table.seats[at];
            if !seat.was_connected {
                let last = seat.reserved_at + self.setup.timing.longest_reservation_ms;
                seat.hold_until = Some((now + self.setup.timing.reservation_ms).min(last));
            }
            if let Some(until) = seat.hold_until {
                expires = expires.min(until);
            }
            seat.grant_hash = Some(secret::hash(&grant));
            seat.grant_expires_at = Some(expires);
            table.rows.put_seat(seat)?;
            let grant = Grant {
                relay: self.setup.relay.clone(),
                grant,
                nickname: seat.nickname.clone(),
                expires_in_ms: left(expires, now),
            };
            Ok(AdmissionResponse { room, grant })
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
        self.with_seat(token, |table, at| {
            Ok(RoomResponse {
                room: table.view_from(at)?,
            })
        })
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
            if table.room.visibility == Visibility::Friends {
                return told(
                    ErrorCode::Conflict,
                    "friends_room",
                    "friends come without a code",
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
            let own = table.seats[at].account_id.clone();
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
            table.end_parties()?;
            table.finish()?;
            Ok(RoomResponse {
                room: table.view(own.as_deref())?,
            })
        })
    }

    pub fn transfer_host(
        &self,
        token: Option<&str>,
        request: &PlayerRequest,
    ) -> Result<RoomResponse, Fail> {
        self.with_seat(token, |table, at| {
            table.only_host(at)?;
            let own = table.seats[at].account_id.clone();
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
                table.give_host(request.player_id.clone())?;
                table.finish()?;
            }
            Ok(RoomResponse {
                room: table.view(own.as_deref())?,
            })
        })
    }

    pub fn remove_member(
        &self,
        token: Option<&str>,
        request: &PlayerRequest,
    ) -> Result<RoomResponse, Fail> {
        self.with_seat(token, |table, at| {
            table.only_host(at)?;
            let own = table.seats[at].account_id.clone();
            let other = match table.seat_of(&request.player_id) {
                None => return no_member(),
                Some(other) if other == at => return invalid("player_id", "leave instead"),
                Some(other) => other,
            };
            let (account, invite) = {
                let seat = &table.seats[other];
                (seat.account_id.clone(), seat.invite_id.clone())
            };
            // like the code they came with
            if let Some(party) = table.seats[other].party_from.clone() {
                table.end_party(&party)?;
            }
            table.end_seat(other, "removed")?;
            // a guest is nobody in particular, all there is to stop is the code,
            // and an account could sign out and be a guest
            if let Some(mut invite) = invite
                .map(|id| table.rows.invite(&id))
                .transpose()?
                .flatten()
            {
                invite.revoked = true;
                table.rows.put_invite(&invite)?;
            }
            if let Some(account) = account {
                table.rows.bar(&table.room.id, &account)?;
                for invitation in table.rows.invitations_to(&account)? {
                    if invitation.room_id == table.room.id {
                        table.rows.drop_invitation(&invitation.id)?;
                    }
                }
            }
            table.finish()?;
            Ok(RoomResponse {
                room: table.view(own.as_deref())?,
            })
        })
    }

    /// What is due in every room, and forgetting what is over.
    pub fn tick(&self) -> Result<(), Fail> {
        let rooms = self.store.transact(|rows| {
            rows.purge(self.clock.now(), &self.setup.retention)?;
            rows.room_ids()
        })?;
        for id in rooms {
            self.store
                .transact(|rows| self.table(rows, &id, self.clock.now()).map(drop))?;
            // apart, so a round can't keep a room from what is due
            if let Err(Fail::Broken(why)) = self.end_rounds(&id) {
                log::error!("a round could not be ended, {why}");
            }
        }
        self.ticked.store(self.clock.now(), Ordering::Relaxed);
        Ok(())
    }
}

pub(crate) fn no_invitation<T>() -> Result<T, Fail> {
    told(
        ErrorCode::NotFound,
        "invitation",
        "there is no such invitation",
    )
}

/// Never said more precisely: it isn't for whoever has it to know why.
pub(crate) fn party_over<T>() -> Result<T, Fail> {
    told(ErrorCode::Expired, "party", "that invitation is over")
}

pub(crate) fn no_member<T>() -> Result<T, Fail> {
    told(ErrorCode::NotFound, "player", "there is no such member")
}

/// Whether an invitation still lets somebody new in.
pub(crate) fn usable(invite: &Invite, now: i64) -> Result<(), Fail> {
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
