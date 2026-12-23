//! Reports, suspensions, appeals, roles and the audit log.

mod common;

use common::*;
use uprising_contract::*;
use uprising_service::sqlite::Sqlite;
use uprising_service::{make_admin, Fail};

fn role(world: &World, admin: &Person, who: &Person, role: Role) -> Result<Done, Fail> {
    let account_id = who.id.clone();
    let request = SetRoleRequest { account_id, role };
    world.service.set_role(admin.token(), &request)
}

fn suspend(
    world: &World,
    moderator: &Person,
    who: &Person,
    lasts_ms: Option<u64>,
) -> Result<SuspendResponse, Fail> {
    let request = SuspendRequest {
        account_id: who.id.clone(),
        reason: "Synthetic reason".into(),
        lasts_ms,
    };
    world.service.suspend(moderator.token(), &request)
}

/// An admin, made the way the first one is, and a moderator.
fn staffed(folder: &str) -> (World, Person, Person) {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(folder);
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    let file = path.join("service.sqlite");
    let world = World::on(Sqlite::open(&file).unwrap());
    let [admin, moderator] = ["Admin", "Moderator"].map(|name| world.person(name));
    // from another process, while the service runs
    let beside = Sqlite::open(&file).unwrap();
    make_admin(&beside, &*world.clock, &admin.code).unwrap();
    let nobody = make_admin(&beside, &*world.clock, "0000-0000-0000");
    assert_eq!(why(nobody), "not_found/account");
    role(&world, &admin, &moderator, Role::Moderator).unwrap();
    (world, admin, moderator)
}

#[test]
fn only_moderators_moderate_and_only_admins_appoint() {
    let (world, admin, moderator) = staffed("roles");
    let player = world.person("Player");
    let service = &world.service;
    let no = "denied/not_moderator";
    assert_eq!(why(service.mod_reports(player.token())), no);
    assert_eq!(why(service.mod_appeals(player.token())), no);
    assert_eq!(why(service.mod_flags(player.token())), no);
    assert_eq!(why(suspend(&world, &player, &moderator, None)), no);
    let close = CloseReportRequest {
        report_id: "o_made-up".into(),
        note: String::new(),
    };
    assert_eq!(why(service.close_report(player.token(), &close)), no);
    let lift = LiftRequest {
        suspension_id: "u_made-up".into(),
        note: String::new(),
    };
    assert_eq!(why(service.lift(player.token(), &lift)), no);
    let decide = DecideAppealRequest {
        suspension_id: "u_made-up".into(),
        accept: true,
        note: String::new(),
    };
    assert_eq!(why(service.decide_appeal(player.token(), &decide)), no);
    assert_eq!(
        why(service.mod_reports(None)),
        "unauthenticated/session_invalid"
    );
    for who in [&player, &moderator] {
        assert_eq!(why(service.audit(who.token())), "denied/not_admin");
        let promote = role(&world, who, who, Role::Admin);
        assert_eq!(why(promote), "denied/not_admin");
    }
    // a moderator is only suspended by an admin, and nobody suspends themself
    let second = world.person("Second");
    role(&world, &admin, &second, Role::Moderator).unwrap();
    for who in [&admin, &second] {
        let above = suspend(&world, &moderator, who, None);
        assert_eq!(why(above), "denied/not_admin");
    }
    let own = suspend(&world, &admin, &admin, None);
    assert_eq!(why(own), "invalid_request/account_id");
    suspend(&world, &admin, &second, None).unwrap();
    let still = service.mod_reports(second.token());
    assert_eq!(why(still), "denied/suspended");
    role(&world, &admin, &moderator, Role::Player).unwrap();
    assert_eq!(why(service.mod_reports(moderator.token())), no);
}

#[test]
fn a_report_reaches_the_moderators_once() {
    let (world, _, moderator) = staffed("reports");
    let [host, rude] = ["Host", "Rude"].map(|name| world.person(name));
    let (room, _) = world.open(&host, Visibility::Public, 4);
    let seat = world.sit(&rude, &room);
    let own = world.sit(&moderator, &room);
    let report = |who: &Person, player_id: &str| {
        let request = ReportRequest {
            player_id: player_id.into(),
            kind: ReportKind::Harassment,
            note: "Synthetic note".into(),
        };
        world.service.report(who.token(), &request)
    };
    let first = report(&host, &seat.player_id).unwrap();
    assert_eq!(first.service, "http://127.0.0.1:24910");
    assert_eq!(report(&host, &seat.player_id).unwrap(), first);
    let stranger = world.person("Stranger");
    assert_eq!(why(report(&stranger, &seat.player_id)), "not_found/player");
    let long = ReportRequest {
        player_id: seat.player_id.clone(),
        kind: ReportKind::Other,
        note: "x".repeat(501),
    };
    let too_long = world.service.report(host.token(), &long);
    assert_eq!(why(too_long), "invalid_request/note");
    // one about the moderator is for somebody else
    let about = report(&host, &own.player_id).unwrap().report_id;
    let reports = world
        .service
        .mod_reports(moderator.token())
        .unwrap()
        .reports;
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].account_id.as_ref(), Some(&rude.id));
    assert_eq!(reports[0].nickname, "Rude");
    let close = |report_id: &str| {
        let request = CloseReportRequest {
            report_id: report_id.into(),
            note: "Synthetic decision".into(),
        };
        world.service.close_report(moderator.token(), &request)
    };
    assert_eq!(why(close(&about)), "not_found/report");
    close(&first.report_id).unwrap();
    assert_eq!(why(close(&first.report_id)), "not_found/report");
}

#[test]
fn a_suspension_ends_seats_and_ends_on_time() {
    let (world, _, moderator) = staffed("suspended");
    let [host, rude, friend] = ["Host", "Rude", "Friend"].map(|name| world.person(name));
    world.befriend(&rude, &friend);
    let (room, _) = world.open(&host, Visibility::Public, 4);
    let seat = world.sit(&rude, &room);
    let unused = world.grant(&seat).unwrap();
    suspend(&world, &moderator, &rude, Some(MINUTE as u64)).unwrap();
    let twice = suspend(&world, &moderator, &rude, None);
    assert_eq!(why(twice), "conflict/already_suspended");
    let no = "denied/suspended";
    assert_eq!(why(world.service.seat_room(token(&seat))), no);
    assert!(world.admit("late", &unused).is_none(), "nor at the relay");
    let closed = world.sync(&[&format!("c-{}", seat.player_id)]);
    assert_eq!(closed.len(), 1);
    assert_eq!(why(world.enter(&rude, &room)), no);
    assert_eq!(why(world.quick_join(&rude, &[])), no);
    let create = world.try_open(&rude, Visibility::Public, Mode::FreeForAll, 4);
    assert_eq!(why(create), no);
    assert_eq!(why(world.service.friends(rude.token())), no);
    assert_eq!(why(world.service.presence(rude.token())), no);
    // what is theirs stays theirs
    world.service.account(rude.token()).unwrap();
    world.service.statistics(rude.token()).unwrap();
    let standing = world.service.standing(rude.token()).unwrap();
    let suspension = standing.suspension.unwrap();
    assert_eq!(suspension.expires_in_ms, Some(MINUTE as u64));
    assert_eq!(suspension.reason, "Synthetic reason");

    world.pass(MINUTE - 1);
    assert_eq!(why(world.enter(&rude, &room)), no);
    world.pass(1);
    let standing = world.service.standing(rude.token()).unwrap();
    assert_eq!(standing.suspension, None);
    world.enter(&rude, &room).unwrap();
}

#[test]
fn one_appeal_and_everything_in_the_log() {
    let (world, admin, moderator) = staffed("appeals");
    let [one, two] = ["One", "Two"].map(|name| world.person(name));
    let appeal = |who: &Person| {
        let text = "Synthetic appeal".into();
        world.service.appeal(who.token(), &AppealRequest { text })
    };
    assert_eq!(why(appeal(&one)), "conflict/not_suspended");
    let decide = |suspension_id: &str, accept| {
        let request = DecideAppealRequest {
            suspension_id: suspension_id.into(),
            accept,
            note: "Synthetic decision".into(),
        };
        world.service.decide_appeal(moderator.token(), &request)
    };
    let [first, second] = [&one, &two].map(|who| {
        let id = suspend(&world, &moderator, who, None)
            .unwrap()
            .suspension_id;
        assert_eq!(why(decide(&id, true)), "not_found/appeal");
        appeal(who).unwrap();
        assert_eq!(why(appeal(who)), "conflict/already_appealed");
        id
    });
    let waiting = world.service.mod_appeals(moderator.token()).unwrap();
    assert_eq!(waiting.appeals.len(), 2);
    decide(&first, true).unwrap();
    decide(&second, false).unwrap();
    assert_eq!(why(decide(&second, true)), "not_found/appeal");
    world.service.friends(one.token()).unwrap();
    let standing = world.service.standing(two.token()).unwrap();
    let state = standing.suspension.unwrap().appeal;
    assert_eq!(state, Some(AppealState::TurnedDown));
    assert_eq!(why(appeal(&two)), "conflict/already_appealed");
    let lift = LiftRequest {
        suspension_id: second,
        note: "Synthetic second thought".into(),
    };
    world.service.lift(moderator.token(), &lift).unwrap();
    world.service.friends(two.token()).unwrap();

    let entries = world.service.audit(admin.token()).unwrap().entries;
    let said: Vec<_> = entries
        .iter()
        .rev()
        .map(|it| (it.actor.as_str(), it.action.as_str(), it.target.as_str()))
        .collect();
    let by = moderator.id.as_str();
    let (one, two) = (one.id.as_str(), two.id.as_str());
    let wanted = [
        ("operator", "set_role", admin.id.as_str()),
        (admin.id.as_str(), "set_role", by),
        (by, "suspend", one),
        (by, "suspend", two),
        (by, "accept_appeal", one),
        (by, "turn_down_appeal", two),
        (by, "lift", two),
    ];
    assert_eq!(said, wanted);
    let file = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("appeals/service.sqlite");
    let direct = rusqlite::Connection::open(file).unwrap();
    assert!(direct.execute("UPDATE audit SET note = ''", []).is_err());
}

#[test]
fn a_suspension_is_not_shaken_off() {
    let (world, _, moderator) = staffed("evasion");
    let rude = world.person("Rude");
    let linked = world.link(ProviderName::Discord, "Rude", &rude.session);
    let session = linked.unwrap().session_token;
    let rude = Person { session, ..rude };
    suspend(&world, &moderator, &rude, Some(HOUR as u64)).unwrap();
    // letting go of a sign-in would give it a new account
    let provider = ProviderName::Discord;
    let unlink = world
        .service
        .unlink(rude.token(), &UnlinkRequest { provider });
    assert_eq!(why(unlink), "denied/suspended");
    // the account can be deleted, the suspension stays with both sign-ins
    let confirm = "delete my account".into();
    let request = DeleteAccountRequest { confirm };
    world
        .service
        .delete_account(rude.token(), &request)
        .unwrap();
    let other = world.person("Other");
    let onto = world.link(ProviderName::Discord, "Rude", &other.session);
    assert_eq!(why(onto), "denied/suspended");
    let again = world.person("Rude");
    assert_ne!(again.id, rude.id);
    assert_eq!(
        why(world.service.friends(again.token())),
        "denied/suspended"
    );
    world.pass(HOUR);
    world.service.friends(again.token()).unwrap();
}
