//! Joining from Discord: what a member shows there, and the way in for whoever
//! gets it. The service itself never talks to Discord about it.

use uprising_contract::*;

use crate::moderation::player;
use crate::rooms::{party_over, Table};
use crate::secret;
use crate::service::{told, Fail, Service};
use crate::store::{Rows, Store};

impl Table<'_> {
    /// Whether this member may bring in people with a party secret.
    fn may_invite(&self, at: usize) -> bool {
        self.room.visibility == Visibility::Public
            || self.room.members_invite
            || self.only_host(at).is_ok()
    }

    /// Ends the party secrets there are, for good. Members get new ones.
    pub(crate) fn end_parties(&mut self) -> Result<(), Fail> {
        self.end_parties_where(|_, _| true)
    }

    /// Ends those of members who may not invite any more.
    pub(crate) fn end_lost_parties(&mut self) -> Result<(), Fail> {
        self.end_parties_where(|table, at| !table.may_invite(at))
    }

    /// Ends the one with this hash.
    pub(crate) fn end_party(&mut self, hash: &str) -> Result<(), Fail> {
        self.end_parties_where(|table, at| table.seats[at].party_hash.as_deref() == Some(hash))
    }

    fn end_parties_where(&mut self, which: impl Fn(&Table, usize) -> bool) -> Result<(), Fail> {
        for at in 0..self.seats.len() {
            let works = self.seats[at].party_hash.is_some() && !self.seats[at].party_over;
            if works && which(self, at) {
                self.seats[at].party_over = true;
                self.rows.put_seat(&self.seats[at])?;
            }
        }
        Ok(())
    }

    fn appears_offline(&self, at: usize) -> Result<bool, Fail> {
        let Some(account_id) = &self.seats[at].account_id else {
            return Ok(false);
        };
        let account = self.rows.account(account_id)?;
        Ok(account.is_some_and(|account| account.appear_offline))
    }
}

impl<S: Store> Service<S> {
    /// What a member's client shows in Discord.
    pub fn party(
        &self,
        token: Option<&str>,
        request: &PartyRequest,
    ) -> Result<PartyResponse, Fail> {
        let service_id = self.id()?;
        self.with_seat(token, |table, at| {
            if table.seats[at].connection.is_none() {
                return told(
                    ErrorCode::Conflict,
                    "not_connected",
                    "connect to the room first",
                );
            }
            let taken = table.seats.len() + table.kept_for()?.len();
            let mut party = PartyResponse {
                party_id: table.room.party_id.clone(),
                humans: table.seats.len() as u32,
                capacity: table.room.capacity,
                joinable: false,
                why_not: None,
                secret: None,
            };
            party.why_not = if !table.may_invite(at) {
                Some(NotJoinable::NotHost)
            } else if table.room.locked {
                Some(NotJoinable::Locked)
            } else if table.appears_offline(at)? {
                Some(NotJoinable::AppearOffline)
            } else {
                None
            };
            if party.why_not.is_some() {
                return Ok(party);
            }
            let seat = &mut table.seats[at];
            let there = request.secret.as_ref().filter(|there| {
                !seat.party_over && seat.party_hash == Some(secret::hash(there.as_str()))
            });
            let secret = match there {
                Some(there) => there.clone(),
                None => {
                    let new = secret::token(&format!("{PARTY_PREFIX}{service_id}."))?;
                    seat.party_hash = Some(secret::hash(&new));
                    seat.party_over = false;
                    table.rows.put_seat(seat)?;
                    new
                }
            };
            party.secret = Some(secret);
            if taken >= table.room.capacity as usize {
                party.why_not = Some(NotJoinable::Full);
            }
            party.joinable = party.why_not.is_none();
            Ok(party)
        })
    }

    /// The room a party secret leads to, if it may be known to who has it, and
    /// whether the secret is over.
    pub(crate) fn by_party<'a>(
        &'a self,
        rows: &'a dyn Rows,
        hash: &str,
        account_id: Option<&str>,
        now: i64,
    ) -> Result<(Table<'a>, bool), Fail> {
        let Some(owner) = rows.seat_by_party(hash)? else {
            return party_over();
        };
        let Some(table) = self.table(rows, &owner.room_id, now)? else {
            return party_over();
        };
        // again, settling may have ended the seat or the secret
        let owner = table.seat_of(&owner.player_id);
        let Some(at) = owner.filter(|at| table.seats[*at].party_hash.as_deref() == Some(hash))
        else {
            return party_over();
        };
        let visibility = table.room.visibility;
        match account_id {
            None if visibility != Visibility::Invite => {
                return told(
                    ErrorCode::Denied,
                    "account_required",
                    "this room needs a signed-in account",
                )
            }
            None => {}
            Some(account_id) => {
                if table.is_hidden(account_id)? {
                    return party_over();
                }
                if visibility == Visibility::Friends
                    && table.seat_of_account(account_id).is_none()
                    && !table.is_open_to(account_id)?
                {
                    return told(
                        ErrorCode::Denied,
                        "not_friends",
                        "this room is for friends of its host",
                    );
                }
            }
        }
        let over =
            table.seats[at].party_over || !table.may_invite(at) || table.appears_offline(at)?;
        Ok((table, over))
    }

    pub fn resolve_party(
        &self,
        token: Option<&str>,
        request: &ResolvePartyRequest,
    ) -> Result<ResolvePartyResponse, Fail> {
        let hash = secret::hash(&request.secret);
        self.store.transact(|rows| {
            let now = self.clock.now();
            let account_id = match token {
                Some(_) => Some(player(rows, token, now)?.account_id),
                None => None,
            };
            let (table, over) = self.by_party(rows, &hash, account_id.as_deref(), now)?;
            if let Some(account_id) = &account_id {
                if rows.is_barred(&table.room.id, account_id)? {
                    return told(ErrorCode::Denied, "removed", "the host removed you");
                }
            }
            if table.room.locked {
                return told(ErrorCode::Denied, "locked", "the room is locked");
            }
            if over {
                return party_over();
            }
            Ok(ResolvePartyResponse {
                room: table.summary(),
            })
        })
    }
}
