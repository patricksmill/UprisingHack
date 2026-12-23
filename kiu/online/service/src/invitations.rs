//! What a host decides about who gets in, and invitations to friends.

use uprising_contract::*;

use crate::moderation::player;
use crate::rooms::{no_invitation, usable, Table};
use crate::secret;
use crate::service::{left, told, Fail, Service};
use crate::store::{self, Rows, Store};

impl<S: Store> Service<S> {
    pub fn room_settings(
        &self,
        token: Option<&str>,
        request: &RoomSettingsRequest,
    ) -> Result<RoomResponse, Fail> {
        // before hashing, which is work
        self.with_seat(token, |table, at| table.only_host(at))?;
        let password_hash = match request.password.as_deref() {
            None => None,
            Some("") => Some(None),
            Some(password) if password.chars().count() <= 64 => {
                Some(Some(secret::password_hash(password)?))
            }
            Some(_) => {
                return told(
                    ErrorCode::InvalidRequest,
                    "password",
                    "password takes up to 64 characters",
                )
            }
        };
        self.with_seat(token, |table, at| {
            table.only_host(at)?;
            if let Some(locked) = request.locked {
                table.room.locked = locked;
                if locked {
                    for mut invitation in table.rows.invitations_into(&table.room.id)? {
                        invitation.seat_until = None;
                        table.rows.put_invitation(&invitation)?;
                    }
                    table.end_parties()?;
                }
            }
            if let Some(password_hash) = &password_hash {
                table.room.password_hash.clone_from(password_hash);
            }
            if let Some(members_invite) = request.members_invite {
                table.room.members_invite = members_invite;
                table.end_lost_parties()?;
            }
            table.finish()?;
            Ok(RoomResponse {
                room: table.view_from(at)?,
            })
        })
    }

    pub fn list_invites(&self, token: Option<&str>) -> Result<ListInvitesResponse, Fail> {
        self.with_seat(token, |table, at| {
            table.only_host(at)?;
            let invites = table.rows.invites(&table.room.id)?;
            let invites = invites.into_iter().map(|invite| InviteState {
                invite_id: invite.id,
                uses: invite.most_uses,
                used: invite.uses,
                revoked: invite.revoked,
                expires_in_ms: left(invite.expires_at, table.now),
            });
            Ok(ListInvitesResponse {
                invites: invites.collect(),
            })
        })
    }

    pub fn rotate_invite(
        &self,
        token: Option<&str>,
        request: &RevokeInviteRequest,
    ) -> Result<CreateInviteResponse, Fail> {
        self.with_seat(token, |table, at| {
            table.only_host(at)?;
            let invite = table.rows.invite(&request.invite_id)?;
            let Some(mut invite) = invite.filter(|invite| invite.room_id == table.room.id) else {
                return told(ErrorCode::NotFound, "invite", "there is no such invitation");
            };
            usable(&invite, table.now)?;
            let code = secret::invite_code()?;
            invite.code_hash = secret::invite_hash(&code);
            table.rows.put_invite(&invite)?;
            // the new revision tells members to ask for new ones
            table.end_parties()?;
            table.finish()?;
            Ok(CreateInviteResponse {
                invite_id: invite.id,
                code,
                uses: invite.most_uses,
                expires_in_ms: left(invite.expires_at, table.now),
            })
        })
    }

    pub fn invite_friend(
        &self,
        token: Option<&str>,
        request: &FriendRequest,
    ) -> Result<SentInvitation, Fail> {
        self.with_seat(token, |table, at| {
            if table.room.visibility != Visibility::Public {
                table.only_host(at)?;
            }
            // friends of the one who asks, a guest has none
            let from = table.seats[at].account_id.clone().unwrap_or_default();
            if !table.rows.are_friends(&from, &request.friend_id)? {
                return told(ErrorCode::NotFound, "friend", "there is no such friend");
            }
            self.send(table, &from, &request.friend_id, None)
        })
    }

    /// Invites a friend. Whether they can't get in, being suspended or blocked,
    /// is not for the one who invites to know.
    pub(crate) fn send(
        &self,
        table: &mut Table,
        from: &str,
        to: &str,
        seat_until: Option<i64>,
    ) -> Result<SentInvitation, Fail> {
        let (rows, now) = (table.rows, table.now);
        let is_host = table
            .seat_of_account(from)
            .is_some_and(|at| table.only_host(at).is_ok());
        if is_host {
            rows.unbar(&table.room.id, to)?;
        }
        let there = rows.invitations_to(to)?;
        let there = there.into_iter().find(|it| {
            it.room_id == table.room.id
                && it.expires_at > now
                && (is_host || it.vouched || it.from_id == from)
        });
        let mut invitation = store::Invitation {
            id: secret::id("n_")?,
            room_id: table.room.id.clone(),
            from_id: from.into(),
            to_id: to.into(),
            vouched: is_host,
            expires_at: now + self.setup.timing.invitation_ms,
            seat_until,
        };
        if let Some(there) = there {
            // asking again doesn't keep a seat for longer
            invitation.seat_until = there.seat_until.or(seat_until);
            invitation.id = there.id;
            if there.vouched && !is_host {
                invitation.vouched = true;
                invitation.from_id = there.from_id;
            }
        }
        rows.put_invitation(&invitation)?;
        Ok(SentInvitation {
            invitation_id: invitation.id,
            friend_id: to.into(),
            expires_in_ms: left(invitation.expires_at, now),
            seat_for_ms: invitation.seat_until.map_or(0, |until| left(until, now)),
        })
    }

    /// An invitation to this account that still leads somewhere.
    pub(crate) fn invitation<'a>(
        &'a self,
        rows: &'a dyn Rows,
        id: &str,
        account_id: &str,
        now: i64,
    ) -> Result<(Table<'a>, store::Invitation), Fail> {
        let found = rows
            .invitation(id)?
            .filter(|it| it.to_id == account_id && it.expires_at > now);
        if let Some(invitation) = found {
            if let Some(table) = self.table(rows, &invitation.room_id, now)? {
                let open = match invitation.vouched {
                    true => !table.is_hidden(account_id)?,
                    false => table.is_open_to(account_id)?,
                };
                if open {
                    return Ok((table, invitation));
                }
            }
        }
        no_invitation()
    }

    pub fn invitations(&self, token: Option<&str>) -> Result<InvitationsResponse, Fail> {
        self.store.transact(|rows| {
            let now = self.clock.now();
            let account_id = player(rows, token, now)?.account_id;
            let mut invitations = Vec::new();
            for row in rows.invitations_to(&account_id)? {
                let Ok((table, row)) = self.invitation(rows, &row.id, &account_id, now) else {
                    continue;
                };
                invitations.push(Invitation {
                    invitation_id: row.id,
                    name: self.person(rows, &row.from_id)?.1,
                    friend_id: row.from_id,
                    room: table.summary(),
                    expires_in_ms: left(row.expires_at, now),
                    seat_for_ms: row.seat_until.map_or(0, |until| left(until, now)),
                });
            }
            Ok(InvitationsResponse { invitations })
        })
    }

    pub fn decline_invitation(
        &self,
        token: Option<&str>,
        request: &DeclineInvitationRequest,
    ) -> Result<Done, Fail> {
        self.store.transact(|rows| {
            let account_id = player(rows, token, self.clock.now())?.account_id;
            let row = rows.invitation(&request.invitation_id)?;
            if row.is_none_or(|row| row.to_id != account_id) {
                return no_invitation();
            }
            rows.drop_invitation(&request.invitation_id)?;
            Ok(Done {})
        })
    }
}
