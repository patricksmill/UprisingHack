//! Rounds, their results and the statistics made from them.
//!
//! The service sees who is in a room and for how long, not what they play. It
//! takes the word of most of the players for the rest, so a result is what they
//! agree on, not what is proven. Nothing about playing waits for any of it.

use std::collections::BTreeSet;

use uprising_contract::*;

use crate::rooms::{invalid, Table};
use crate::rules::RoundFacts;
use crate::secret;
use crate::service::{session, told, Fail, Service};
use crate::store::{self, RoundFlag, RoundPlayer, Rows, Store};

/// A start again within this is the same one, its answer got lost.
const SAME_START_MS: i64 = 5000;
/// How much longer than the service noticed a round may have lasted.
const LATE_START_MS: i64 = 5000;

fn check(result: &ReportRoundRequest) -> Result<(), Fail> {
    let weapon = |name: &String| {
        (1..=32).contains(&name.len())
            && name
                .bytes()
                .all(|it| it.is_ascii_lowercase() || it.is_ascii_digit() || it == b'_')
    };
    for player in &result.players {
        if player.kills.max(player.deaths).is_some_and(|it| it > 9999) {
            return invalid("players", "kills and deaths go to 9999");
        }
        if !player.weapon.as_ref().is_none_or(weapon) {
            return invalid("weapon", "weapon takes a-z, 0-9 and _");
        }
        let finished = result.mode == Mode::FreeForAll
            && result.completed
            && player.outcome != Some(Outcome::Left);
        if player.place.is_some() && !finished {
            return invalid("place", "place is for who finished a free-for-all");
        }
        if player.place.is_some_and(|place| !(1..=6).contains(&place)) {
            return invalid("place", "place takes 1 to 6");
        }
    }
    let people = result.players.len() as u32;
    if result
        .cpus
        .is_some_and(|cpus| cpus > 5 || cpus + people > 6)
    {
        return invalid("cpus", "there are 6 places in a round");
    }
    Ok(())
}

/// The value given more often than half of `out_of`.
fn most<T: PartialEq + Clone>(values: &[T], out_of: usize) -> Option<T> {
    let same = |value: &T| values.iter().filter(|other| *other == value).count();
    values
        .iter()
        .find(|value| same(value) * 2 > out_of)
        .cloned()
}

/// What the results have in common.
#[derive(Default)]
struct Verdict {
    /// none if the round doesn't count
    facts: Option<RoundFacts>,
    /// which of the results are not part of it
    apart: Vec<usize>,
    /// they contradict each other
    split: bool,
}

/// `started` is how many people started the round, `tolerance` in milliseconds.
fn weigh(results: &[ReportRoundRequest], started: usize, tolerance: u64, profile: &str) -> Verdict {
    let mut verdict = Verdict::default();
    let completed: Vec<bool> = results.iter().map(|it| it.completed).collect();
    let mut lengths: Vec<u64> = results.iter().filter_map(|it| it.lasted_ms).collect();
    lengths.sort_unstable();
    let middle = lengths.get(lengths.len().saturating_sub(1) / 2).copied();
    let Some(completed) = most(&completed, started) else {
        verdict.split = completed.contains(&true) && completed.contains(&false);
        return verdict;
    };
    let near = |lasted: u64| middle.is_none_or(|middle| lasted.abs_diff(middle) <= tolerance);
    let mut together = Vec::new();
    for (at, result) in results.iter().enumerate() {
        if result.completed == completed && result.lasted_ms.is_none_or(near) {
            together.push(result);
        } else {
            verdict.apart.push(at);
        }
    }
    if together.len() * 2 <= started {
        verdict.split = true;
        return verdict;
    }
    let mut players = Vec::new();
    for player in &together[0].players {
        let id = &player.player_id;
        let of: Vec<&PlayerResult> = together
            .iter()
            .filter_map(|result| result.players.iter().find(|it| it.player_id == *id))
            .collect();
        let outcomes: Vec<Outcome> = of.iter().filter_map(|it| it.outcome).collect();
        let places: Vec<u32> = of.iter().filter_map(|it| it.place).collect();
        let kills: Vec<u32> = of.iter().filter_map(|it| it.kills).collect();
        let deaths: Vec<u32> = of.iter().filter_map(|it| it.deaths).collect();
        let weapons: Vec<String> = of.iter().filter_map(|it| it.weapon.clone()).collect();
        let result = PlayerResult {
            player_id: id.clone(),
            outcome: most(&outcomes, started),
            place: most(&places, started),
            kills: most(&kills, kills.len()),
            deaths: most(&deaths, deaths.len()),
            weapon: most(&weapons, weapons.len()),
        };
        // fewer than needed is unknown, two that differ are a contradiction
        verdict.split |= result.outcome.is_none() && outcomes.iter().any(|it| *it != outcomes[0]);
        verdict.split |= result.place.is_none() && places.iter().any(|it| *it != places[0]);
        players.push(result);
    }
    let differs = |result: &ReportRoundRequest| {
        players.iter().any(|agreed| {
            let own = result
                .players
                .iter()
                .find(|it| it.player_id == agreed.player_id);
            own.is_some_and(|own| {
                (own.outcome.is_some() && agreed.outcome.is_some() && own.outcome != agreed.outcome)
                    || (own.place.is_some() && agreed.place.is_some() && own.place != agreed.place)
            })
        })
    };
    for (at, result) in results.iter().enumerate() {
        if !verdict.apart.contains(&at) && differs(result) {
            verdict.apart.push(at);
        }
    }
    if verdict.split || !completed {
        return verdict;
    }
    let cpus: Vec<u32> = together.iter().filter_map(|it| it.cpus).collect();
    verdict.facts = Some(RoundFacts {
        mode: together[0].mode,
        profile: profile.into(),
        lasted_ms: middle,
        cpus: most(&cpus, cpus.len()),
        players,
    });
    verdict
}

impl<S: Store> Service<S> {
    pub fn start_round(&self, token: Option<&str>) -> Result<RoomResponse, Fail> {
        self.with_seat(token, |table, at| {
            table.only_host(at)?;
            if table.seats[at].connection.is_none() {
                return told(
                    ErrorCode::Conflict,
                    "not_connected",
                    "the host is not connected",
                );
            }
            let timing = &self.setup.timing;
            let last = table.rows.round(&table.room.id)?;
            let same = last.as_ref().is_some_and(|last| {
                last.counted.is_none()
                    && last.results_until == last.started_at + timing.longest_round_ms
                    && table.now < last.started_at + SAME_START_MS
            });
            if !same {
                // the last results may still be on their way, but nobody waits
                for mut open in table.rows.open_rounds(&table.room.id)? {
                    open.results_until =
                        { open.results_until }.min(table.now + timing.round_results_ms);
                    table.rows.put_round(&open)?;
                }
                let round = store::Round {
                    id: secret::id("m_")?,
                    room_id: table.room.id.clone(),
                    number: last.map_or(1, |last| last.number + 1),
                    started_at: table.now,
                    results_until: table.now + timing.longest_round_ms,
                    counted: None,
                };
                table.rows.put_round(&round)?;
                for seat in table.seats.iter().filter(|seat| seat.connection.is_some()) {
                    table.rows.put_round_player(&RoundPlayer {
                        round_id: round.id.clone(),
                        player_id: seat.player_id.clone(),
                        account_id: seat.account_id.clone(),
                        result_hash: None,
                        result: None,
                    })?;
                }
                table.finish()?;
            }
            Ok(RoomResponse {
                room: table.view_from(at)?,
            })
        })
    }

    pub fn report_round(
        &self,
        token: Option<&str>,
        request: &ReportRoundRequest,
    ) -> Result<ReportRoundResponse, Fail> {
        let mut result = request.clone();
        result.players.sort_by(|a, b| a.player_id.cmp(&b.player_id));
        let text = serde_json::to_string(&result)
            .map_err(|error| Fail::broken("writing a result", error))?;
        let hash = secret::hash(&text);
        self.with_seat(token, |table, at| {
            let rows = table.rows;
            let round = rows.round_by_id(&request.round_id)?;
            let Some(mut round) = round.filter(|round| round.room_id == table.room.id) else {
                return told(ErrorCode::NotFound, "round", "there is no such round");
            };
            let players = rows.round_players(&round.id)?;
            let own = players
                .iter()
                .find(|it| it.player_id == table.seats[at].player_id);
            let Some(own) = own else {
                return told(
                    ErrorCode::Denied,
                    "not_in_round",
                    "the round started without you",
                );
            };
            if own.result_hash.as_ref() == Some(&hash) {
                return Ok(ReportRoundResponse {
                    state: state(&round),
                });
            }
            if own.result_hash.is_some() {
                return told(
                    ErrorCode::Conflict,
                    "already_reported",
                    "this seat reported another result",
                );
            }
            if round.counted.is_some() || round.results_until <= table.now {
                return told(ErrorCode::Expired, "round", "results are no longer taken");
            }
            check(&result)?;
            let there: BTreeSet<&str> = players.iter().map(|it| it.player_id.as_str()).collect();
            let named: BTreeSet<&str> = { result.players.iter() }
                .map(|it| it.player_id.as_str())
                .collect();
            if there != named || named.len() != result.players.len() {
                return invalid("players", "these are not the players of the round");
            }
            if result.mode != table.room.mode {
                return invalid("mode", "the room plays another mode");
            }
            let longest = (table.now - round.started_at + LATE_START_MS) as u64;
            if result.lasted_ms.is_some_and(|lasted| lasted > longest) {
                return invalid("lasted_ms", "the round started later than that");
            }
            rows.put_round_player(&RoundPlayer {
                result_hash: Some(hash.clone()),
                result: Some(text.clone()),
                ..own.clone()
            })?;
            let until = table.now + self.setup.timing.round_results_ms;
            round.results_until = round.results_until.min(until);
            rows.put_round(&round)?;
            self.end_due(table)?;
            let round = rows.round_by_id(&round.id)?;
            Ok(ReportRoundResponse {
                state: round.as_ref().map_or(RoundState::Waiting, state),
            })
        })
    }

    /// Ends the rounds of a room that are due.
    pub(crate) fn end_rounds(&self, room_id: &str) -> Result<(), Fail> {
        self.store.transact(|rows| {
            if rows.open_rounds(room_id)?.is_empty() {
                return Ok(());
            }
            match self.table(rows, room_id, self.clock.now())? {
                Some(mut table) => self.end_due(&mut table),
                None => Ok(()),
            }
        })
    }

    /// A round is over once everybody still there has said how it went, or the
    /// time for that is up.
    fn end_due(&self, table: &mut Table) -> Result<(), Fail> {
        for round in table.rows.open_rounds(&table.room.id)? {
            let players = table.rows.round_players(&round.id)?;
            let missing = players.iter().filter(|it| it.result.is_none()).any(|it| {
                table
                    .seat_of(&it.player_id)
                    .is_some_and(|at| table.seats[at].connection.is_some())
            });
            let any = players.iter().any(|it| it.result.is_some());
            if round.results_until <= table.now || (any && !missing) {
                self.end_round(table, round, &players)?;
                table.changed = true;
            }
        }
        table.save()?;
        Ok(())
    }

    fn end_round(
        &self,
        table: &Table,
        mut round: store::Round,
        players: &[RoundPlayer],
    ) -> Result<(), Fail> {
        let rows = table.rows;
        let (mut from, mut results) = (Vec::new(), Vec::new());
        for player in players {
            if let Some(result) = &player.result {
                match serde_json::from_str::<ReportRoundRequest>(result) {
                    Ok(result) => {
                        from.push(player);
                        results.push(result);
                    }
                    Err(error) => log::error!("a stored result isn't valid, {error}"),
                }
            }
            // it has served its purpose
            rows.put_round_player(&RoundPlayer {
                result: None,
                ..player.clone()
            })?;
        }
        let flag = |account_id: Option<String>, flag: &str| {
            rows.put_flag(&RoundFlag {
                round_id: round.id.clone(),
                account_id,
                flag: flag.into(),
                at: table.now,
            })
        };
        let tolerance = self.setup.timing.round_tolerance_ms as u64;
        let profile = &table.room.compatibility.profile;
        let verdict = weigh(&results, players.len(), tolerance, profile);
        if verdict.split {
            flag(None, "no_agreement")?;
        } else {
            for at in verdict.apart {
                flag(from[at].account_id.clone(), "differs_from_most")?;
            }
        }
        let mut counted = false;
        if let Some(facts) = &verdict.facts {
            let oddities = self.rules.oddities(facts);
            for oddity in &oddities {
                flag(None, oddity)?;
            }
            counted = oddities.is_empty();
            if counted {
                count(rows, players, facts, table.now)?;
            }
        }
        round.counted = Some(counted);
        rows.put_round(&round)
    }

    pub fn statistics(&self, token: Option<&str>) -> Result<StatisticsResponse, Fail> {
        self.store.transact(|rows| {
            let own = session(rows, token, self.clock.now())?.account_id;
            let (modes, weapons) = rows.statistics(&own)?;
            Ok(StatisticsResponse {
                consent: rows.account(&own)?.is_some_and(|it| it.statistics),
                modes,
                weapons,
            })
        })
    }

    pub fn statistics_consent(
        &self,
        token: Option<&str>,
        request: &StatisticsConsentRequest,
    ) -> Result<StatisticsResponse, Fail> {
        self.store.transact(|rows| {
            let own = session(rows, token, self.clock.now())?.account_id;
            if let Some(mut account) = rows.account(&own)? {
                account.statistics = request.consent;
                rows.change_account(&account)?;
            }
            if !request.consent {
                rows.drop_statistics(&own)?;
            }
            Ok(())
        })?;
        self.statistics(token)
    }
}

/// Adds a round to the sums of everybody in it who agreed to that.
fn count(
    rows: &dyn Rows,
    players: &[RoundPlayer],
    facts: &RoundFacts,
    now: i64,
) -> Result<(), Fail> {
    let figure = |value: Option<u64>| Figure {
        total: value,
        rounds: u64::from(value.is_some()),
    };
    for player in players {
        let Some(account_id) = &player.account_id else {
            continue;
        };
        let agreed = rows.account(account_id)?.is_some_and(|it| it.statistics);
        let result = { facts.players.iter() }.find(|it| it.player_id == player.player_id);
        let Some(result) = result.filter(|_| agreed) else {
            continue;
        };
        let was = |outcome| u64::from(result.outcome == Some(outcome));
        // somebody who left didn't play for as long as the round lasted
        let playtime = { facts.lasted_ms }.filter(|_| result.outcome != Some(Outcome::Left));
        let more = ModeStatistics {
            mode: facts.mode,
            rounds: 1,
            won: was(Outcome::Won),
            lost: was(Outcome::Lost),
            drew: was(Outcome::Drew),
            left: was(Outcome::Left),
            outcome_rounds: u64::from(result.outcome.is_some()),
            place: figure(result.place.map(u64::from)),
            kills: figure(result.kills.map(u64::from)),
            deaths: figure(result.deaths.map(u64::from)),
            playtime_ms: figure(playtime),
        };
        rows.add_statistics(account_id, &more, now)?;
        if let Some(weapon) = &result.weapon {
            rows.add_weapon(account_id, weapon, now)?;
        }
    }
    Ok(())
}

fn state(round: &store::Round) -> RoundState {
    match round.counted {
        None => RoundState::Waiting,
        Some(true) => RoundState::Counted,
        Some(false) => RoundState::NotCounted,
    }
}
