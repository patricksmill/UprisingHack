//! Round results and the statistics made from them. Unknown is never 0, and
//! nothing about playing waits for any of it.

mod common;

use std::sync::{Arc, Mutex};

use common::*;
use uprising_contract::*;
use uprising_service::rules::{GameRules, NoRules, RoundFacts};
use uprising_service::sqlite::Sqlite;
use uprising_service::Fail;

struct Game {
    world: World,
    people: Vec<Person>,
    seats: Vec<Seat>,
    room: String,
    mode: Mode,
}

fn game_with(count: usize, mode: Mode, rules: Box<dyn GameRules>) -> Game {
    let clock = World::new().clock;
    let store = Sqlite::in_memory().unwrap();
    let world = World::with(store, clock, rules, |_| {});
    let people: Vec<Person> = (0..count)
        .map(|at| world.person(&format!("P{at}")))
        .collect();
    let opened = world.try_open(&people[0], Visibility::Public, mode, 6);
    let opened = opened.unwrap();
    world.connect(&opened.seat, "c-host");
    let room = opened.room.summary.room_id;
    let mut seats = vec![opened.seat];
    seats.extend(people[1..].iter().map(|it| world.sit(it, &room)));
    for person in &people {
        consent(&world, person, true);
    }
    Game {
        world,
        people,
        seats,
        room,
        mode,
    }
}

fn game(count: usize, mode: Mode) -> Game {
    game_with(count, mode, Box::new(NoRules))
}

fn consent(world: &World, who: &Person, consent: bool) -> StatisticsResponse {
    let request = StatisticsConsentRequest { consent };
    let answer = world.service.statistics_consent(who.token(), &request);
    answer.unwrap()
}

impl Game {
    fn start(&self) -> Round {
        let answer = self.world.service.start_round(token(&self.seats[0]));
        answer.unwrap().room.round.unwrap()
    }

    /// A completed round of which nothing else is known.
    fn result(&self, round: &Round) -> ReportRoundRequest {
        let players = self.seats.iter().map(|seat| PlayerResult {
            player_id: seat.player_id.clone(),
            outcome: None,
            place: None,
            kills: None,
            deaths: None,
            weapon: None,
        });
        ReportRoundRequest {
            round_id: round.round_id.clone(),
            mode: self.mode,
            completed: true,
            lasted_ms: None,
            cpus: None,
            players: players.collect(),
        }
    }

    fn outcomes(&self, round: &Round, outcomes: &[Outcome]) -> ReportRoundRequest {
        let mut result = self.result(round);
        for (player, outcome) in result.players.iter_mut().zip(outcomes) {
            player.outcome = Some(*outcome);
        }
        result
    }

    fn report(&self, at: usize, result: &ReportRoundRequest) -> Result<RoundState, Fail> {
        let answer = self
            .world
            .service
            .report_round(token(&self.seats[at]), result);
        answer.map(|answer| answer.state)
    }

    fn everybody(&self, result: &ReportRoundRequest) -> RoundState {
        let states = (0..self.seats.len()).map(|at| self.report(at, result).unwrap());
        states.last().unwrap()
    }

    fn statistics(&self, at: usize) -> StatisticsResponse {
        let answer = self.world.service.statistics(self.people[at].token());
        answer.unwrap()
    }

    fn mode_statistics(&self, at: usize) -> ModeStatistics {
        self.statistics(at).modes[0].clone()
    }

    fn state_after(&self, results: &[&ReportRoundRequest]) -> RoundState {
        for (at, result) in results.iter().enumerate() {
            self.report(at, result).unwrap();
        }
        self.world.pass(30 * SECOND);
        self.report(0, results[0]).unwrap()
    }
}

fn figure(total: impl Into<Option<u64>>, rounds: u64) -> Figure {
    let total = total.into();
    Figure { total, rounds }
}

use Outcome::{Left, Lost, Won};

#[test]
fn unknown_is_never_zero() {
    let game = game(2, Mode::LightVsDark);
    let first = game.start();
    game.world.pass(MINUTE);
    assert_eq!(game.everybody(&game.result(&first)), RoundState::Counted);
    let statistics = game.mode_statistics(0);
    assert_eq!((statistics.rounds, statistics.outcome_rounds), (1, 0));
    for nobody_knew in [
        statistics.kills,
        statistics.deaths,
        statistics.place,
        statistics.playtime_ms,
    ] {
        assert_eq!(nobody_knew, figure(None, 0));
    }
    assert!(game.statistics(0).weapons.is_empty());

    // one that is known to be 0, and one figure without the others
    let second = game.start();
    game.world.pass(MINUTE);
    let mut result = game.outcomes(&second, &[Won, Lost]);
    result.players[0].kills = Some(0);
    result.players[0].weapon = Some("synthetic_blade".into());
    result.lasted_ms = Some(50_000);
    assert_eq!(game.everybody(&result), RoundState::Counted);
    let third = game.start();
    game.world.pass(MINUTE);
    let mut result = game.outcomes(&third, &[Lost, Won]);
    result.players[0].kills = Some(3);
    assert_eq!(game.everybody(&result), RoundState::Counted);

    let statistics = game.mode_statistics(0);
    assert_eq!((statistics.rounds, statistics.outcome_rounds), (3, 2));
    assert_eq!((statistics.won, statistics.lost), (1, 1));
    assert_eq!(statistics.kills, figure(3, 2), "an average of 1.5, not 1");
    assert_eq!(statistics.deaths, figure(None, 0));
    assert_eq!(statistics.playtime_ms, figure(50_000, 1));
    assert_eq!(game.mode_statistics(1).kills, figure(None, 0));
    let weapons = game.statistics(0).weapons;
    assert_eq!((weapons.len(), weapons[0].rounds), (1, 1));
}

#[test]
fn places_are_for_finishers_of_a_free_for_all() {
    let game = game(2, Mode::FreeForAll);
    let round = game.start();
    let mut result = game.outcomes(&round, &[Lost, Lost]);
    result.cpus = Some(4);
    // CPUs came first, third and fourth
    result.players[0].place = Some(2);
    result.players[1].place = Some(5);
    let refused = |change: &dyn Fn(&mut ReportRoundRequest)| {
        let mut wrong = result.clone();
        change(&mut wrong);
        why(game.report(0, &wrong))
    };
    let no = "invalid_request/place";
    assert_eq!(refused(&|it| it.players[0].place = Some(0)), no);
    assert_eq!(refused(&|it| it.players[0].place = Some(7)), no);
    assert_eq!(refused(&|it| it.players[0].outcome = Some(Left)), no);
    assert_eq!(refused(&|it| it.completed = false), no);
    assert_eq!(game.everybody(&result), RoundState::Counted);
    assert_eq!(game.mode_statistics(1).place, figure(5, 1));
    assert_eq!(game.mode_statistics(1).won, 0, "a CPU won");
    // shared places are fine
    let round = game.start();
    let mut result = game.result(&round);
    result.players[0].place = Some(1);
    result.players[1].place = Some(1);
    assert_eq!(game.everybody(&result), RoundState::Counted);

    let teams = self::game(2, Mode::LightVsDark);
    let round = teams.start();
    let mut result = teams.result(&round);
    result.players[0].place = Some(1);
    assert_eq!(why(teams.report(0, &result)), no);
}

#[test]
fn small_differences_in_length_are_fine_and_large_ones_are_not() {
    let game = game(2, Mode::LightVsDark);
    let play = |lengths: [u64; 2]| {
        let round = game.start();
        game.world.pass(5 * MINUTE);
        let results = lengths.map(|length| {
            let mut result = game.outcomes(&round, &[Won, Lost]);
            result.lasted_ms = Some(length);
            result
        });
        game.state_after(&[&results[0], &results[1]])
    };
    assert_eq!(play([180_000, 185_000]), RoundState::Counted);
    assert_eq!(play([180_000, 185_001]), RoundState::NotCounted);
    let playtime = game.mode_statistics(0).playtime_ms;
    assert_eq!(playtime, figure(180_000, 1));

    // with a majority the odd one out doesn't matter, but is noted
    let three = self::game(3, Mode::LightVsDark);
    let round = three.start();
    three.world.pass(5 * MINUTE);
    let mut result = three.outcomes(&round, &[Won, Lost, Lost]);
    result.lasted_ms = Some(180_000);
    let mut off = result.clone();
    off.lasted_ms = Some(20_000);
    let state = three.state_after(&[&result, &result, &off]);
    assert_eq!(state, RoundState::Counted);
    assert_eq!(three.mode_statistics(2).playtime_ms, figure(180_000, 1));
}

#[test]
fn most_have_to_agree() {
    let game = game(3, Mode::LightVsDark);
    let play = |results: &[[Outcome; 3]]| {
        let round = game.start();
        let results: Vec<_> = results
            .iter()
            .map(|outcomes| game.outcomes(&round, outcomes))
            .collect();
        game.state_after(&results.iter().collect::<Vec<_>>())
    };
    let (truth, lie) = ([Won, Lost, Lost], [Lost, Lost, Won]);
    assert_eq!(play(&[truth, truth, lie]), RoundState::Counted);
    assert_eq!(game.mode_statistics(2).won, 0, "a lie of one is no win");
    assert_eq!(play(&[truth, truth]), RoundState::Counted);
    assert_eq!(play(&[truth]), RoundState::NotCounted, "one of three");
    assert_eq!(play(&[truth, lie]), RoundState::NotCounted);
    assert_eq!(game.mode_statistics(0).rounds, 2);

    // what only one of them knows stays unknown
    let round = game.start();
    let known = game.outcomes(&round, &truth);
    let unknown = game.result(&round);
    let state = game.state_after(&[&known, &unknown, &unknown]);
    assert_eq!(state, RoundState::Counted);
    let statistics = game.mode_statistics(0);
    assert_eq!((statistics.rounds, statistics.outcome_rounds), (3, 2));
}

#[test]
fn a_round_that_was_broken_off_adds_nothing() {
    let game = game(2, Mode::LightVsDark);
    let round = game.start();
    game.world.pass(MINUTE);
    let mut result = game.outcomes(&round, &[Won, Left]);
    result.completed = false;
    result.lasted_ms = Some(30_000);
    result.players[0].kills = Some(4);
    assert_eq!(game.everybody(&result), RoundState::NotCounted);
    assert!(game.statistics(0).modes.is_empty());
    // nor does one nobody said anything about
    game.start();
    game.world.pass(HOUR + SECOND);
    assert!(!game.world.room(&game.seats[0]).round.unwrap().open);
    assert!(game.statistics(0).modes.is_empty());
}

#[test]
fn playing_never_waits_for_results() {
    let game = game(3, Mode::LightVsDark);
    let world = &game.world;
    let first = game.start();
    world.pass(MINUTE);
    // the next one right away, with nobody having said anything
    let second = game.start();
    assert_eq!((first.number, second.number), (1, 2));
    // the host's answer got lost
    assert_eq!(game.start(), second);
    // results of the first still get in, for as long as they ever do
    let late = game.outcomes(&first, &[Won, Lost, Lost]);
    assert_eq!(game.report(0, &late).unwrap(), RoundState::Waiting);
    assert_eq!(game.report(1, &late).unwrap(), RoundState::Waiting);
    // rooms go on: reconnecting, coming, leaving, another host
    world.grant(&game.seats[1]).unwrap();
    let newcomer = world.person("Newcomer");
    let seat = world.sit(&newcomer, &game.room);
    world.pass(29 * SECOND);
    assert_eq!(game.report(0, &late).unwrap(), RoundState::Waiting);
    world.pass(SECOND);
    assert_eq!(game.report(0, &late).unwrap(), RoundState::Counted);
    assert_eq!(why(game.report(2, &late)), "expired/round");
    assert!(world.room(&seat).round.unwrap().open, "the second goes on");
    // who came later isn't in it, and doesn't have to be waited for
    let result = game.outcomes(&second, &[Won, Lost, Lost]);
    let not_in = world.service.report_round(token(&seat), &result);
    assert_eq!(why(not_in), "denied/not_in_round");
    world.service.leave(token(&game.seats[0])).unwrap();
    assert_eq!(game.report(1, &result).unwrap(), RoundState::Waiting);
    assert_eq!(game.report(2, &result).unwrap(), RoundState::Counted);
    let next = world.service.start_round(token(&game.seats[1])).unwrap();
    assert_eq!(next.room.round.unwrap().number, 3);
}

#[test]
fn only_what_the_service_saw_is_taken() {
    let game = game(2, Mode::LightVsDark);
    let not_host = game.world.service.start_round(token(&game.seats[1]));
    assert_eq!(why(not_host), "denied/not_host");
    let round = game.start();
    game.world.pass(MINUTE);
    let good = game.outcomes(&round, &[Won, Lost]);
    let refused = |change: &dyn Fn(&mut ReportRoundRequest)| {
        let mut wrong = good.clone();
        change(&mut wrong);
        why(game.report(0, &wrong))
    };
    let players = "invalid_request/players";
    assert_eq!(refused(&|it| drop(it.players.pop())), players);
    let twice = |it: &mut ReportRoundRequest| it.players[1] = it.players[0].clone();
    assert_eq!(refused(&twice), players);
    let made_up = |it: &mut ReportRoundRequest| it.players[1].player_id = "p_made-up".into();
    assert_eq!(refused(&made_up), players);
    let mode = |it: &mut ReportRoundRequest| it.mode = Mode::FreeForAll;
    assert_eq!(refused(&mode), "invalid_request/mode");
    let long = |it: &mut ReportRoundRequest| it.lasted_ms = Some(65_001);
    assert_eq!(refused(&long), "invalid_request/lasted_ms");
    assert_eq!(refused(&|it| it.cpus = Some(5)), "invalid_request/cpus");
    let weapon = |it: &mut ReportRoundRequest| it.players[0].weapon = Some("A b".into());
    assert_eq!(refused(&weapon), "invalid_request/weapon");
    let other = |it: &mut ReportRoundRequest| it.round_id = "m_made-up".into();
    assert_eq!(refused(&other), "not_found/round");
    assert_eq!(why(game.report(0, &good)), "nothing wrong");
    // once, in any order of players
    let mut same = good.clone();
    same.players.reverse();
    assert_eq!(game.report(0, &same).unwrap(), RoundState::Waiting);
    assert_eq!(
        refused(&|it| it.cpus = Some(1)),
        "conflict/already_reported"
    );
}

#[test]
fn one_result_counts_once_however_often_it_is_sent_at_once() {
    let game = game(2, Mode::LightVsDark);
    let round = game.start();
    let result = game.outcomes(&round, &[Won, Lost]);
    World::race(8, |at| game.report(at % 2, &result).unwrap());
    assert_eq!(game.mode_statistics(0).rounds, 1);
    assert_eq!(game.mode_statistics(1).lost, 1);
}

#[test]
fn statistics_are_kept_only_with_consent_and_only_for_accounts() {
    let game = game(2, Mode::LightVsDark);
    let world = &game.world;
    let stranger = world.person("Stranger");
    let none = world.service.statistics(stranger.token()).unwrap();
    assert!(!none.consent, "off until somebody turns it on");
    assert_eq!(
        why(world.service.statistics(None)),
        "unauthenticated/session_invalid"
    );
    consent(world, &game.people[1], false);
    let play = || {
        let round = game.start();
        let result = game.outcomes(&round, &[Won, Lost]);
        assert_eq!(game.everybody(&result), RoundState::Counted);
        world.pass(10 * SECOND);
    };
    play();
    assert_eq!(game.mode_statistics(0).rounds, 1);
    assert!(game.statistics(1).modes.is_empty());
    // turned on later, what was before stays unknown
    let on = consent(world, &game.people[1], true);
    assert!(on.modes.is_empty());
    play();
    assert_eq!(game.mode_statistics(1).rounds, 1);
    // withdrawn is gone, and doesn't come back
    let off = consent(world, &game.people[0], false);
    assert!(!off.consent && off.modes.is_empty() && off.weapons.is_empty());
    assert!(consent(world, &game.people[0], true).modes.is_empty());

    // and forgotten a year after the last round
    world.clock.pass(364 * 24 * HOUR);
    world.service.tick().unwrap();
    let p1 = world.person("P1");
    let left = world.service.statistics(p1.token()).unwrap();
    assert_eq!(left.modes.len(), 1);
    world.clock.pass(24 * HOUR);
    world.service.tick().unwrap();
    let left = world.service.statistics(p1.token()).unwrap();
    assert!(left.modes.is_empty() && left.consent);
}

#[test]
fn game_rules_can_doubt_a_round_and_nobody_is_punished() {
    struct Doubtful(Arc<Mutex<Vec<String>>>);
    impl GameRules for Doubtful {
        fn oddities(&self, round: &RoundFacts) -> Vec<String> {
            self.0.lock().unwrap().push(round.profile.clone());
            let too_many = |player: &PlayerResult| player.kills.is_some_and(|kills| kills > 100);
            match round.players.iter().any(too_many) {
                true => vec!["synthetic_too_many_kills".into()],
                false => Vec::new(),
            }
        }
    }
    let asked = Arc::new(Mutex::new(Vec::new()));
    let rules = Box::new(Doubtful(asked.clone()));
    let game = game_with(2, Mode::LightVsDark, rules);
    let round = game.start();
    let mut result = game.outcomes(&round, &[Won, Lost]);
    result.players[0].kills = Some(101);
    assert_eq!(game.everybody(&result), RoundState::NotCounted);
    assert_eq!(*asked.lock().unwrap(), ["synthetic-usa-60"]);
    assert!(game.statistics(0).modes.is_empty());
    // they play on
    let round = game.start();
    let result = game.outcomes(&round, &[Won, Lost]);
    assert_eq!(game.everybody(&result), RoundState::Counted);
    let standing = game.world.service.standing(game.people[0].token());
    assert_eq!(standing.unwrap().suspension, None);
}
