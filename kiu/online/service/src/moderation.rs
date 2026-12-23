//! Reports, suspensions, appeals, roles and the audit log. All of it is about
//! this service only.

use uprising_contract::*;

use crate::rooms::invalid;
use crate::secret;
use crate::service::{left, session, told, Clock, Fail, Service};
use crate::store::{self, Audit, Rows, Session, Store};

/// How the log names whoever runs the service.
const OPERATOR: &str = "operator";
const MOST_REPORTS: usize = 50;

/// The suspension an account is under.
pub(crate) fn suspended(
    rows: &dyn Rows,
    account_id: &str,
    now: i64,
) -> Result<Option<store::Suspension>, Fail> {
    let all = rows.suspensions_of(account_id)?;
    Ok(all.into_iter().find(|it| in_force(it, now)))
}

fn in_force(suspension: &store::Suspension, now: i64) -> bool {
    !suspension.lifted && suspension.expires_at.is_none_or(|expires| expires > now)
}

pub(crate) fn not_suspended(rows: &dyn Rows, account_id: &str, now: i64) -> Result<(), Fail> {
    match suspended(rows, account_id, now)? {
        None => Ok(()),
        Some(suspension) => suspended_until(suspension.expires_at, now),
    }
}

pub(crate) fn suspended_until<T>(expires_at: Option<i64>, now: i64) -> Result<T, Fail> {
    Err(Fail::Told(ErrorBody {
        code: ErrorCode::Denied,
        reason: "suspended".into(),
        message: "this account is suspended here".into(),
        expected: None,
        retry_after_ms: expires_at.map(|expires| left(expires, now)),
    }))
}

/// The session of an account that may play here.
pub(crate) fn player(rows: &dyn Rows, token: Option<&str>, now: i64) -> Result<Session, Fail> {
    let session = session(rows, token, now)?;
    not_suspended(rows, &session.account_id, now)?;
    Ok(session)
}

fn not_admin<T>() -> Result<T, Fail> {
    told(ErrorCode::Denied, "not_admin", "only an admin can do that")
}

/// The account and role of a moderator.
fn moderator(rows: &dyn Rows, token: Option<&str>, now: i64) -> Result<(String, Role), Fail> {
    let account_id = player(rows, token, now)?.account_id;
    match rows.account(&account_id)?.map(|account| account.role) {
        Some(role @ (Role::Moderator | Role::Admin)) => Ok((account_id, role)),
        _ => told(
            ErrorCode::Denied,
            "not_moderator",
            "only a moderator can do that",
        ),
    }
}

fn admin(rows: &dyn Rows, token: Option<&str>, now: i64) -> Result<String, Fail> {
    match moderator(rows, token, now) {
        Ok((account_id, Role::Admin)) => Ok(account_id),
        Err(Fail::Told(error)) if error.reason != "not_moderator" => Err(Fail::Told(error)),
        Err(Fail::Broken(why)) => Err(Fail::Broken(why)),
        _ => not_admin(),
    }
}

fn check_text(what: &str, text: &str, least: usize, most: usize) -> Result<(), Fail> {
    if (least..=most).contains(&text.chars().count()) {
        return Ok(());
    }
    invalid(what, &format!("{what} takes {least} to {most} characters"))
}

fn note(
    rows: &dyn Rows,
    now: i64,
    actor: &str,
    action: &str,
    target: &str,
    note: &str,
) -> Result<(), Fail> {
    rows.put_audit(&Audit {
        at: now,
        actor: actor.into(),
        action: action.into(),
        target: target.into(),
        note: note.into(),
    })
}

impl<S: Store> Service<S> {
    pub fn report(
        &self,
        token: Option<&str>,
        request: &ReportRequest,
    ) -> Result<ReportResponse, Fail> {
        check_text("note", &request.note, 0, 500)?;
        self.store.transact(|rows| {
            let now = self.clock.now();
            let own = player(rows, token, now)?.account_id;
            let guests = "guests have no account to report";
            let met = self.met(rows, &own, &request.player_id, guests, now)?;
            let answer = |report_id: String| {
                Ok(ReportResponse {
                    report_id,
                    service: self.setup.public_url.clone(),
                })
            };
            let mut open = rows.open_reports()?;
            open.retain(|it| it.reporter_id.as_ref() == Some(&own));
            let same = open.iter().find(|it| {
                it.account_id.as_ref() == Some(&met.account_id)
                    && it.room_id == met.room_id
                    && it.kind == request.kind
            });
            if let Some(same) = same {
                return answer(same.id.clone());
            }
            if open.len() >= MOST_REPORTS {
                return told(
                    ErrorCode::Conflict,
                    "too_many_reports",
                    "the moderators have enough reports from you to look at",
                );
            }
            let report = store::Report {
                id: secret::id("o_")?,
                reporter_id: Some(own),
                account_id: Some(met.account_id),
                room_id: met.room_id,
                nickname: met.nickname,
                kind: request.kind,
                note: request.note.clone(),
                created_at: now,
                closed_at: None,
            };
            rows.put_report(&report)?;
            answer(report.id)
        })
    }

    pub fn standing(&self, token: Option<&str>) -> Result<StandingResponse, Fail> {
        self.store.transact(|rows| {
            let now = self.clock.now();
            let own = session(rows, token, now)?.account_id;
            let suspension = suspended(rows, &own, now)?.map(|it| Suspension {
                suspension_id: it.id,
                reason: it.reason,
                expires_in_ms: it.expires_at.map(|expires| left(expires, now)),
                appeal: match (it.appeal, it.appeal_turned_down) {
                    (None, _) => None,
                    (Some(_), false) => Some(AppealState::Waiting),
                    (Some(_), true) => Some(AppealState::TurnedDown),
                },
            });
            Ok(StandingResponse { suspension })
        })
    }

    pub fn appeal(&self, token: Option<&str>, request: &AppealRequest) -> Result<Done, Fail> {
        check_text("text", &request.text, 1, 2000)?;
        self.store.transact(|rows| {
            let now = self.clock.now();
            let own = session(rows, token, now)?.account_id;
            let Some(mut suspension) = suspended(rows, &own, now)? else {
                return told(
                    ErrorCode::Conflict,
                    "not_suspended",
                    "the account is not suspended",
                );
            };
            if suspension.appeal.is_some() {
                return told(
                    ErrorCode::Conflict,
                    "already_appealed",
                    "there was an appeal already",
                );
            }
            suspension.appeal = Some(request.text.clone());
            suspension.appeal_at = Some(now);
            rows.put_suspension(&suspension)?;
            Ok(Done {})
        })
    }

    /// The open reports. One about the moderator who asks is for others.
    pub fn mod_reports(&self, token: Option<&str>) -> Result<ModReportsResponse, Fail> {
        self.store.transact(|rows| {
            let now = self.clock.now();
            let (own, _) = moderator(rows, token, now)?;
            let reports = rows.open_reports()?;
            let reports = reports
                .into_iter()
                .filter(|it| it.account_id.as_ref() != Some(&own))
                .map(|it| ModReport {
                    report_id: it.id,
                    kind: it.kind,
                    note: it.note,
                    account_id: it.account_id,
                    nickname: it.nickname,
                    reporter_id: it.reporter_id,
                    room_id: it.room_id,
                    age_ms: left(now, it.created_at),
                });
            Ok(ModReportsResponse {
                reports: reports.collect(),
            })
        })
    }

    pub fn close_report(
        &self,
        token: Option<&str>,
        request: &CloseReportRequest,
    ) -> Result<Done, Fail> {
        check_text("note", &request.note, 0, 500)?;
        self.store.transact(|rows| {
            let now = self.clock.now();
            let (own, _) = moderator(rows, token, now)?;
            let report = rows.report(&request.report_id)?;
            let report =
                report.filter(|it| it.closed_at.is_none() && it.account_id.as_ref() != Some(&own));
            let Some(mut report) = report else {
                return told(
                    ErrorCode::NotFound,
                    "report",
                    "there is no such open report",
                );
            };
            report.closed_at = Some(now);
            rows.put_report(&report)?;
            note(rows, now, &own, "close_report", &report.id, &request.note)?;
            Ok(Done {})
        })
    }

    pub fn suspend(
        &self,
        token: Option<&str>,
        request: &SuspendRequest,
    ) -> Result<SuspendResponse, Fail> {
        check_text("reason", &request.reason, 1, 500)?;
        let lasts = request.lasts_ms;
        if lasts.is_some_and(|lasts| !(60_000..=31_536_000_000).contains(&lasts)) {
            return invalid("lasts_ms", "a suspension lasts a minute to a year, or on");
        }
        self.store.transact(|rows| {
            let now = self.clock.now();
            let (own, role) = moderator(rows, token, now)?;
            if own == request.account_id {
                return invalid("account_id", "that is you");
            }
            let Some(account) = rows.account(&request.account_id)? else {
                return no_account();
            };
            if account.role != Role::Player && role != Role::Admin {
                return not_admin();
            }
            if suspended(rows, &account.id, now)?.is_some() {
                return told(
                    ErrorCode::Conflict,
                    "already_suspended",
                    "the account is suspended already",
                );
            }
            let expires_at = lasts.map(|lasts| now + lasts as i64);
            let suspension_id =
                self.put_suspension(rows, &account.id, &request.reason, expires_at)?;
            self.leave_everything(rows, &account.id, "suspended", now)?;
            note(rows, now, &own, "suspend", &account.id, &request.reason)?;
            Ok(SuspendResponse { suspension_id })
        })
    }

    pub(crate) fn put_suspension(
        &self,
        rows: &dyn Rows,
        account_id: &str,
        reason: &str,
        expires_at: Option<i64>,
    ) -> Result<String, Fail> {
        let id = secret::id("u_")?;
        rows.put_suspension(&store::Suspension {
            id: id.clone(),
            account_id: account_id.into(),
            reason: reason.into(),
            created_at: self.clock.now(),
            expires_at,
            lifted: false,
            appeal: None,
            appeal_at: None,
            appeal_turned_down: false,
        })?;
        Ok(id)
    }

    pub fn lift(&self, token: Option<&str>, request: &LiftRequest) -> Result<Done, Fail> {
        check_text("note", &request.note, 0, 500)?;
        self.store.transact(|rows| {
            let now = self.clock.now();
            let (own, _) = moderator(rows, token, now)?;
            let found = rows.suspension(&request.suspension_id)?;
            let Some(mut suspension) = found.filter(|it| in_force(it, now)) else {
                return told(
                    ErrorCode::NotFound,
                    "suspension",
                    "there is no such suspension",
                );
            };
            suspension.lifted = true;
            rows.put_suspension(&suspension)?;
            let target = &suspension.account_id;
            note(rows, now, &own, "lift", target, &request.note)?;
            Ok(Done {})
        })
    }

    pub fn mod_appeals(&self, token: Option<&str>) -> Result<ModAppealsResponse, Fail> {
        self.store.transact(|rows| {
            let now = self.clock.now();
            moderator(rows, token, now)?;
            let appeals = rows.appealed()?;
            let appeals = appeals
                .into_iter()
                .filter(|it| in_force(it, now))
                .map(|it| ModAppeal {
                    suspension_id: it.id,
                    account_id: it.account_id,
                    reason: it.reason,
                    text: it.appeal.unwrap_or_default(),
                    age_ms: left(now, it.appeal_at.unwrap_or(now)),
                });
            Ok(ModAppealsResponse {
                appeals: appeals.collect(),
            })
        })
    }

    pub fn decide_appeal(
        &self,
        token: Option<&str>,
        request: &DecideAppealRequest,
    ) -> Result<Done, Fail> {
        check_text("note", &request.note, 0, 500)?;
        self.store.transact(|rows| {
            let now = self.clock.now();
            let (own, _) = moderator(rows, token, now)?;
            let found = rows.suspension(&request.suspension_id)?;
            let waiting = |it: &store::Suspension| {
                in_force(it, now) && it.appeal.is_some() && !it.appeal_turned_down
            };
            let Some(mut suspension) = found.filter(waiting) else {
                return told(ErrorCode::NotFound, "appeal", "there is no such appeal");
            };
            let action = if request.accept {
                suspension.lifted = true;
                "accept_appeal"
            } else {
                suspension.appeal_turned_down = true;
                "turn_down_appeal"
            };
            rows.put_suspension(&suspension)?;
            let target = &suspension.account_id;
            note(rows, now, &own, action, target, &request.note)?;
            Ok(Done {})
        })
    }

    pub fn mod_flags(&self, token: Option<&str>) -> Result<ModFlagsResponse, Fail> {
        self.store.transact(|rows| {
            let now = self.clock.now();
            moderator(rows, token, now)?;
            let flags = rows.flags()?.into_iter().map(|it| ModFlag {
                round_id: it.round_id,
                account_id: it.account_id,
                flag: it.flag,
                age_ms: left(now, it.at),
            });
            Ok(ModFlagsResponse {
                flags: flags.collect(),
            })
        })
    }

    pub fn set_role(&self, token: Option<&str>, request: &SetRoleRequest) -> Result<Done, Fail> {
        self.store.transact(|rows| {
            let now = self.clock.now();
            let own = admin(rows, token, now)?;
            if own == request.account_id {
                return invalid("account_id", "another admin has to change your role");
            }
            let Some(mut account) = rows.account(&request.account_id)? else {
                return no_account();
            };
            account.role = request.role;
            rows.change_account(&account)?;
            note(
                rows,
                now,
                &own,
                "set_role",
                &account.id,
                role_text(request.role),
            )?;
            Ok(Done {})
        })
    }

    pub fn audit(&self, token: Option<&str>) -> Result<AuditResponse, Fail> {
        self.store.transact(|rows| {
            admin(rows, token, self.clock.now())?;
            let entries = rows.audit()?.into_iter().map(|it| AuditEntry {
                at_ms: it.at.max(0) as u64,
                actor: it.actor,
                action: it.action,
                target: it.target,
                note: it.note,
            });
            Ok(AuditResponse {
                entries: entries.collect(),
            })
        })
    }
}

/// For whoever has the service's computer: the first admin is made there.
pub fn make_admin(store: &impl Store, clock: &dyn Clock, friend_code: &str) -> Result<(), Fail> {
    store.transact(|rows| {
        let account = match secret::friend_code(friend_code) {
            Some(code) => rows.account_by_code(&code)?,
            None => None,
        };
        let Some(mut account) = account else {
            return no_account();
        };
        account.role = Role::Admin;
        rows.change_account(&account)?;
        let now = clock.now();
        note(rows, now, OPERATOR, "set_role", &account.id, "admin")
    })
}

fn no_account<T>() -> Result<T, Fail> {
    told(ErrorCode::NotFound, "account", "there is no such account")
}

fn role_text(role: Role) -> &'static str {
    match role {
        Role::Player => "player",
        Role::Moderator => "moderator",
        Role::Admin => "admin",
    }
}
