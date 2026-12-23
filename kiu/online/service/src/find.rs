//! Finding a room: the directory, quick join and groups.

use std::cmp::Reverse;
use std::sync::atomic::Ordering;

use uprising_contract::*;

use crate::moderation::player;
use crate::rooms::{
    blocked_by, check_compatibility, check_name, check_request_id, invalid, nickname_key, Entry,
    Newcomer, Table, Typed,
};
use crate::secret;
use crate::service::{left, told, Fail, Service};
use crate::store::{Rows, Store};

/// Rooms closer together than this are equally near.
const SAME_LATENCY_MS: u32 = 25;
const MOST_LISTINGS: usize = 100;

/// Every room of the service.
fn tables<'a, S: Store>(
    service: &'a Service<S>,
    rows: &'a dyn Rows,
    now: i64,
) -> Result<Vec<Table<'a>>, Fail> {
    let mut tables = Vec::new();
    for id in rows.room_ids()? {
        tables.extend(service.table(rows, &id, now)?);
    }
    Ok(tables)
}

fn somebody_there(table: &Table) -> bool {
    table.seats.iter().any(|seat| seat.connection.is_some())
}

fn why_not(
    table: &Table,
    account_id: &str,
    compatibility: &Compatibility,
    free: u32,
) -> Result<Option<WhyNot>, Fail> {
    let room = &table.room;
    Ok(if room.compatibility.protocol != compatibility.protocol {
        Some(WhyNot::Protocol)
    } else if room.compatibility.profile != compatibility.profile {
        Some(WhyNot::Profile)
    } else if table.seat_of_account(account_id).is_some() {
        None
    } else if table.rows.is_barred(&room.id, account_id)? {
        Some(WhyNot::Removed)
    } else if room.locked {
        Some(WhyNot::Locked)
    } else if free == 0 {
        Some(WhyNot::Full)
    } else {
        None
    })
}

/// Which of the rooms that fit is best. Nothing about a game under way goes in.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    latency: u32,
    humans: Reverse<usize>,
    created_at: i64,
    room_id: String,
}

/// In steps, regions nobody measured come last.
fn nearness(region: &str, latencies: &[Latency]) -> u32 {
    let measured = latencies.iter().filter(|it| it.region == region);
    { measured.map(|it| it.latency_ms / SAME_LATENCY_MS) }
        .min()
        .unwrap_or(u32::MAX)
}

fn rank(table: &Table, latencies: &[Latency]) -> Rank {
    Rank {
        latency: nearness(&table.room.region, latencies),
        humans: Reverse(table.seats.len()),
        created_at: table.room.created_at,
        room_id: table.room.id.clone(),
    }
}

impl<S: Store> Service<S> {
    /// The public rooms, as the first v1 has it.
    pub fn list(&self, token: Option<&str>) -> Result<ListResponse, Fail> {
        self.store.transact(|rows| {
            let now = self.clock.now();
            let account_id = player(rows, token, now)?.account_id;
            let mut rooms = Vec::new();
            for table in tables(self, rows, now)? {
                let public = table.room.visibility == Visibility::Public;
                if public
                    && !table.seats.is_empty()
                    && self.relay_answers(now).is_ok()
                    && table.is_open_to(&account_id)?
                {
                    rooms.push(table.summary());
                }
            }
            Ok(ListResponse { rooms })
        })
    }

    pub fn directory(
        &self,
        token: Option<&str>,
        request: &DirectoryRequest,
    ) -> Result<DirectoryResponse, Fail> {
        check_compatibility(&request.compatibility)?;
        self.store.transact(|rows| {
            let now = self.clock.now();
            let account_id = player(rows, token, now)?.account_id;
            let heard = self.relay_heard.load(Ordering::Relaxed);
            if self.relay_answers(now).is_err() {
                return Ok(DirectoryResponse {
                    listings: Vec::new(),
                });
            }
            let blocked = blocked_by(rows, &account_id)?;
            let mut listings = Vec::new();
            for table in tables(self, rows, now)? {
                let room = &table.room;
                if !somebody_there(&table)
                    || request.mode.is_some_and(|mode| mode != room.mode)
                    || (request.region.as_ref()).is_some_and(|region| *region != room.region)
                    || !table.is_open_to(&account_id)?
                    || self.gives_away_its_host(&table)?
                {
                    continue;
                }
                let kept = table.kept_for()?;
                let kept = kept.iter().filter(|&id| *id != account_id).count();
                let taken = (table.seats.len() + kept) as u32;
                let free = room.capacity.saturating_sub(taken);
                let accounts = table
                    .seats
                    .iter()
                    .filter_map(|seat| seat.account_id.as_ref());
                let blocked_player = { accounts }.any(|account| blocked.contains(account));
                let listing = Listing {
                    room: table.summary(),
                    free,
                    why_not: why_not(&table, &account_id, &request.compatibility, free)?,
                    age_ms: left(now, heard),
                    fresh_for_ms: left(heard + self.setup.timing.relay_silence_ms, now),
                    blocked_player,
                };
                listings.push((room.created_at, listing));
            }
            listings.sort_by_key(|(created_at, listing)| {
                (
                    listing.why_not.is_some(),
                    Reverse(listing.room.humans),
                    *created_at,
                )
            });
            listings.truncate(MOST_LISTINGS);
            let listings = listings.into_iter().map(|(_, listing)| listing);
            Ok(DirectoryResponse {
                listings: listings.collect(),
            })
        })
    }

    /// A friends-only room says that one of the viewer's friends is there, which
    /// a host who appears offline doesn't want said.
    fn gives_away_its_host(&self, table: &Table) -> Result<bool, Fail> {
        if table.room.visibility != Visibility::Friends {
            return Ok(false);
        }
        let host = table.room.host_id.as_deref();
        let seat = table
            .seats
            .iter()
            .find(|seat| Some(seat.player_id.as_str()) == host);
        let account = match seat.and_then(|seat| seat.account_id.as_ref()) {
            Some(account_id) => table.rows.account(account_id)?,
            None => None,
        };
        Ok(account.is_some_and(|account| account.appear_offline))
    }

    fn check_friends(
        &self,
        rows: &dyn Rows,
        account_id: &str,
        friend_ids: &[String],
    ) -> Result<(), Fail> {
        for (at, friend_id) in friend_ids.iter().enumerate() {
            if friend_ids[..at].contains(friend_id) || friend_ids.len() > 5 {
                return invalid("friend_ids", "friend_ids takes up to 5 different friends");
            }
            if !rows.are_friends(account_id, friend_id)? {
                return told(ErrorCode::NotFound, "friend", "there is no such friend");
            }
        }
        Ok(())
    }

    /// A seat, one kept for each friend, or none of it.
    fn enter_as_group(
        &self,
        table: &mut Table,
        account_id: &str,
        who: Newcomer,
        typed: &Typed,
    ) -> Result<Entry<GroupResponse>, Fail> {
        let friend_ids = who.friend_ids;
        let seat = match self.enter(table, who, typed)? {
            Entry::Done(seat) => seat,
            Entry::Compare(hash) => return Ok(Entry::Compare(hash)),
        };
        let mut invitations = Vec::new();
        for friend_id in friend_ids {
            let until = table.now + self.setup.timing.group_hold_ms;
            invitations.push(self.send(table, account_id, friend_id, Some(until))?);
        }
        Ok(Entry::Done(GroupResponse {
            room: table.view(Some(account_id))?,
            seat,
            invitations,
        }))
    }

    pub fn reserve_group(
        &self,
        token: Option<&str>,
        request: &ReserveGroupRequest,
    ) -> Result<GroupResponse, Fail> {
        check_name("nickname", &request.nickname, 32)?;
        check_compatibility(&request.compatibility)?;
        check_request_id(&request.request_id)?;
        self.with_password(request.password.as_deref(), |rows, typed| {
            let now = self.clock.now();
            let account_id = player(rows, token, now)?.account_id;
            if request.friend_ids.is_empty() {
                return invalid("friend_ids", "friend_ids takes up to 5 different friends");
            }
            self.check_friends(rows, &account_id, &request.friend_ids)?;
            let mut table = self.by_id(rows, &request.room_id, Some(&account_id), now)?;
            let who = Newcomer {
                account_id: Some(account_id.clone()),
                nickname: &request.nickname,
                compatibility: &request.compatibility,
                request_hash: secret::hash(&request.request_id),
                invite: None,
                party: None,
                vouched: false,
                friend_ids: &request.friend_ids,
            };
            self.enter_as_group(&mut table, &account_id, who, typed)
        })
    }

    /// Whether quick join may bring the group here.
    fn suits(
        &self,
        table: &Table,
        request: &QuickJoinRequest,
        group: &[&String],
    ) -> Result<bool, Fail> {
        let room = &table.room;
        if room.visibility != Visibility::Public
            || room.mode != request.mode
            || room.compatibility != request.compatibility
            || room.locked
            || room.password_hash.is_some()
            || !somebody_there(table)
        {
            return Ok(false);
        }
        let kept = table.kept_for()?;
        let key = nickname_key(&request.nickname);
        if table.seats.len() + kept.len() + group.len() > room.capacity as usize
            || table.seats.iter().any(|seat| seat.nickname_key == key)
        {
            return Ok(false);
        }
        let seated = table
            .seats
            .iter()
            .filter_map(|seat| seat.account_id.as_ref());
        let there: Vec<&String> = seated.chain(&kept).collect();
        for (at, &account_id) in group.iter().enumerate() {
            if there.contains(&account_id) || table.rows.is_barred(&room.id, account_id)? {
                return Ok(false);
            }
            for other in there.iter().chain(&group[..at]) {
                if table.rows.is_blocked(account_id, other)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    /// The best public room there is. Finding it and taking the seat is one
    /// transaction, so two can't be sent to the same last seat.
    pub fn quick_join(
        &self,
        token: Option<&str>,
        request: &QuickJoinRequest,
    ) -> Result<QuickJoinResponse, Fail> {
        check_name("nickname", &request.nickname, 32)?;
        check_compatibility(&request.compatibility)?;
        check_request_id(&request.request_id)?;
        if request.latencies.len() > 32 {
            return invalid("latencies", "latencies takes up to 32 regions");
        }
        let vanilla = &self.setup.vanilla;
        let request_hash = secret::hash(&request.request_id);
        self.with_password(None, |rows, typed| {
            let now = self.clock.now();
            let account_id = player(rows, token, now)?.account_id;
            if vanilla.is_empty() {
                // not knowing which is no reason to take any
                return told(
                    ErrorCode::Unavailable,
                    "no_vanilla_profiles",
                    "no version of the game is approved for quick join here yet",
                );
            }
            if !vanilla.contains(&request.compatibility) {
                return told(
                    ErrorCode::Denied,
                    "not_vanilla",
                    "quick join takes the original gameplay only",
                );
            }
            self.check_friends(rows, &account_id, &request.friend_ids)?;
            self.relay_answers(now)?;
            let mut group = vec![&account_id];
            group.extend(&request.friend_ids);
            let mut best: Option<(Rank, Table)> = None;
            for table in tables(self, rows, now)? {
                // the answer got lost, not the seat
                let again = table
                    .seat_of_account(&account_id)
                    .is_some_and(|at| table.seats[at].request_hash.as_ref() == Some(&request_hash));
                let rank = rank(&table, &request.latencies);
                if again {
                    best = Some((rank, table));
                    break;
                }
                if best.as_ref().is_none_or(|(so_far, _)| rank < *so_far)
                    && self.suits(&table, request, &group)?
                {
                    best = Some((rank, table));
                }
            }
            let Some((_, mut table)) = best else {
                return Ok(Entry::Done(QuickJoinResponse::Offer(Offer {
                    visibility: Visibility::Public,
                    mode: request.mode,
                    region: self.setup.region.clone(),
                    compatibility: request.compatibility.clone(),
                    capacity: 6,
                })));
            };
            let who = Newcomer {
                account_id: Some(account_id.clone()),
                nickname: &request.nickname,
                compatibility: &request.compatibility,
                request_hash: request_hash.clone(),
                invite: None,
                party: None,
                vouched: false,
                friend_ids: &request.friend_ids,
            };
            Ok(
                match self.enter_as_group(&mut table, &account_id, who, typed)? {
                    Entry::Compare(hash) => Entry::Compare(hash),
                    Entry::Done(joined) => Entry::Done(QuickJoinResponse::Joined(Box::new(joined))),
                },
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_comes_before_full_and_full_before_old() {
        let latencies =
            [("far", 180), ("near", 26), ("nearer", 49)].map(|(region, latency_ms)| Latency {
                region: region.into(),
                latency_ms,
            });
        let rank = |region: &str, humans, created_at| Rank {
            latency: nearness(region, &latencies),
            humans: Reverse(humans),
            created_at,
            room_id: region.into(),
        };
        let mut rooms = [
            rank("unknown", 5, 1),
            rank("far", 5, 1),
            rank("near", 2, 3),
            rank("near", 2, 2),
            // no real difference to near, but fuller
            rank("nearer", 3, 9),
        ];
        rooms.sort();
        let order = rooms.map(|it| (it.room_id, it.created_at));
        let wanted = [
            ("nearer", 9),
            ("near", 2),
            ("near", 3),
            ("far", 1),
            ("unknown", 1),
        ];
        assert_eq!(order, wanted.map(|(region, at)| (region.to_owned(), at)));
    }
}
