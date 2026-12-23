//! Friends, presence and blocking. An answer never tells that somebody has
//! blocked the one who asks: it is the one they'd get if there were nothing.

use uprising_contract::*;

use crate::moderation::{player, suspended};
use crate::providers::NoFriends;
use crate::rooms::{check_name, invalid, Table};
use crate::secret;
use crate::service::{told, Fail, Service};
use crate::store::{self, Rows, Store};

const MOST_REQUESTS: usize = 50;

fn no_friend<T>() -> Result<T, Fail> {
    told(ErrorCode::NotFound, "friend", "there is no such friend")
}

impl<S: Store> Service<S> {
    /// An account with its friend code, and what it is called.
    pub(crate) fn person(
        &self,
        rows: &dyn Rows,
        account_id: &str,
    ) -> Result<(store::Account, String, String), Fail> {
        let Some(mut account) = rows.account(account_id)? else {
            return Err(Fail::Broken("an account is missing".into()));
        };
        let code = match &account.friend_code {
            Some(code) => code.clone(),
            None => {
                let code = secret::invite_code()?;
                account.friend_code = Some(code.clone());
                rows.change_account(&account)?;
                code
            }
        };
        let name = match &account.name {
            Some(name) => name.clone(),
            None => {
                let names = rows.identities(account_id)?;
                let names = names.into_iter().filter_map(|it| it.display_name);
                { names }
                    .find(|name| check_name("name", name, 32).is_ok())
                    .unwrap_or_else(|| format!("Player {}", &code[..4]))
            }
        };
        Ok((account, name, code))
    }

    pub(crate) fn profile(&self, rows: &dyn Rows, account_id: &str) -> Result<Profile, Fail> {
        let (account, name, friend_code) = self.person(rows, account_id)?;
        Ok(Profile {
            friend_code,
            name,
            appear_offline: account.appear_offline,
            discoverable: account.discoverable,
            role: account.role,
        })
    }

    fn avatar(&self, rows: &dyn Rows, account_id: &str) -> Result<Option<String>, Fail> {
        let identities = rows.identities(account_id)?;
        Ok(identities.into_iter().find_map(|it| it.avatar_url))
    }

    pub fn settings(
        &self,
        token: Option<&str>,
        request: &SettingsRequest,
    ) -> Result<AccountResponse, Fail> {
        self.store.transact(|rows| {
            let account_id = player(rows, token, self.clock.now())?.account_id;
            let (mut account, ..) = self.person(rows, &account_id)?;
            if let Some(name) = &request.name {
                check_name("name", name, 32)?;
                account.name = Some(name.clone());
            }
            if let Some(appear_offline) = request.appear_offline {
                account.appear_offline = appear_offline;
            }
            if let Some(discoverable) = request.discoverable {
                account.discoverable = discoverable;
            }
            rows.change_account(&account)?;
            Ok(AccountResponse {
                account: self.account_answer(rows, &account_id)?,
            })
        })
    }

    pub fn presence(&self, token: Option<&str>) -> Result<Done, Fail> {
        self.store.transact(|rows| {
            let now = self.clock.now();
            let account_id = player(rows, token, now)?.account_id;
            let (mut account, ..) = self.person(rows, &account_id)?;
            account.seen_at = Some(now);
            rows.change_account(&account)?;
            Ok(Done {})
        })
    }

    fn seen(
        &self,
        rows: &dyn Rows,
        viewer: &str,
        friend: &store::Account,
        now: i64,
    ) -> Result<(Presence, Option<RoomSummary>), Fail> {
        if friend.appear_offline {
            return Ok((Presence::Offline, None));
        }
        let mut state = match friend.seen_at {
            Some(seen) if now < seen + self.setup.timing.online_ms => Presence::Online,
            _ => Presence::Offline,
        };
        for seat in rows.seats_of(&friend.id)? {
            let Some(table) = self.table(rows, &seat.room_id, now)? else {
                continue;
            };
            let there = table
                .seat_of_account(&friend.id)
                .is_some_and(|at| table.seats[at].connection.is_some());
            if !there {
                continue;
            }
            state = Presence::InRoom;
            let barred = rows.is_barred(&table.room.id, viewer)?;
            if !barred && table.is_open_to(viewer)? {
                return Ok((state, Some(table.summary())));
            }
        }
        Ok((state, None))
    }

    pub fn friends(&self, token: Option<&str>) -> Result<FriendsResponse, Fail> {
        self.store.transact(|rows| {
            let now = self.clock.now();
            let own = player(rows, token, now)?.account_id;
            let mut friends = Vec::new();
            for friend_id in rows.friends(&own)? {
                let (account, name, _) = self.person(rows, &friend_id)?;
                let (presence, room) = self.seen(rows, &own, &account, now)?;
                friends.push(Friend {
                    avatar_url: self.avatar(rows, &friend_id)?,
                    friend_id,
                    name,
                    presence,
                    room,
                });
            }
            let (mut incoming, mut outgoing) = (Vec::new(), Vec::new());
            for request in rows.friend_requests(&own)? {
                if request.from_id == own {
                    outgoing.push(OutgoingRequest {
                        request_id: request.id,
                        friend_code: self.person(rows, &request.to_id)?.2,
                    });
                } else if !rows.is_blocked(&own, &request.from_id)? {
                    incoming.push(IncomingRequest {
                        request_id: request.id,
                        name: self.person(rows, &request.from_id)?.1,
                        avatar_url: self.avatar(rows, &request.from_id)?,
                    });
                }
            }
            Ok(FriendsResponse {
                friends,
                incoming,
                outgoing,
            })
        })
    }

    pub fn request_friend(
        &self,
        token: Option<&str>,
        request: &RequestFriendRequest,
    ) -> Result<RequestFriendResponse, Fail> {
        self.store.transact(|rows| {
            let now = self.clock.now();
            let own = player(rows, token, now)?.account_id;
            let other = match secret::friend_code(&request.friend_code) {
                Some(code) => rows.account_by_code(&code)?,
                None => None,
            };
            let Some(other) = other.map(|other| other.id) else {
                return told(
                    ErrorCode::NotFound,
                    "friend_code",
                    "there is no such friend code",
                );
            };
            if other == own {
                return invalid("friend_code", "that is your own code");
            }
            if rows.are_friends(&own, &other)? {
                return told(
                    ErrorCode::Conflict,
                    "already_friends",
                    "you are friends already",
                );
            }
            if rows.blocks(&own)?.iter().any(|block| block.who_id == other) {
                return told(
                    ErrorCode::Conflict,
                    "blocked_by_you",
                    "you have blocked them",
                );
            }
            let requests = rows.friend_requests(&own)?;
            if requests.iter().any(|it| it.from_id == other) {
                // both want it
                self.befriend(rows, &own, &other)?;
                return Ok(RequestFriendResponse { friends: true });
            }
            // from here on it is the same for one who has blocked this account
            if !requests.iter().any(|it| it.to_id == other) {
                if requests.iter().filter(|it| it.from_id == own).count() >= MOST_REQUESTS {
                    return told(
                        ErrorCode::Conflict,
                        "too_many_requests",
                        "take back a request nobody answered first",
                    );
                }
                rows.put_friend_request(&store::FriendRequest {
                    id: secret::id("q_")?,
                    from_id: own,
                    to_id: other,
                    created_at: now,
                })?;
            }
            Ok(RequestFriendResponse { friends: false })
        })
    }

    fn befriend(&self, rows: &dyn Rows, one: &str, other: &str) -> Result<(), Fail> {
        rows.drop_friend_requests(one, other)?;
        rows.put_friends(one, other)
    }

    pub fn answer_friend(
        &self,
        token: Option<&str>,
        request: &AnswerFriendRequest,
    ) -> Result<Done, Fail> {
        self.store.transact(|rows| {
            let own = player(rows, token, self.clock.now())?.account_id;
            let found = rows.friend_requests(&own)?;
            let found = found.into_iter().find(|it| it.id == request.request_id);
            // one's own can only be taken back
            let found = found.filter(|it| it.to_id == own || !request.accept);
            let hidden = match &found {
                Some(it) => it.to_id == own && rows.is_blocked(&it.from_id, &own)?,
                None => true,
            };
            let Some(it) = found.filter(|_| !hidden) else {
                return told(ErrorCode::NotFound, "request", "there is no such request");
            };
            if request.accept {
                self.befriend(rows, &it.from_id, &it.to_id)?;
            } else {
                rows.drop_friend_requests(&it.from_id, &it.to_id)?;
            }
            Ok(Done {})
        })
    }

    pub fn remove_friend(
        &self,
        token: Option<&str>,
        request: &FriendRequest,
    ) -> Result<Done, Fail> {
        self.store.transact(|rows| {
            let own = player(rows, token, self.clock.now())?.account_id;
            if !rows.are_friends(&own, &request.friend_id)? {
                return no_friend();
            }
            rows.drop_friends(&own, &request.friend_id)?;
            rows.drop_invitations_between(&own, &request.friend_id)?;
            Ok(Done {})
        })
    }

    /// Friends on a provider who play here too. Both have to have agreed to be
    /// found, and nothing the provider says is kept.
    pub fn discover_friends(
        &self,
        token: Option<&str>,
        request: &DiscoverFriendsRequest,
    ) -> Result<DiscoverFriendsResponse, Fail> {
        let unavailable = |reason, message| told(ErrorCode::Unavailable, reason, message);
        let not_supported = || {
            unavailable(
                "not_supported",
                "friends of that provider are not available here",
            )
        };
        // not offered, whatever the player has set
        let provider = self.providers.get(&request.provider);
        let provider = provider.filter(|provider| provider.has_friends());
        let subject = self.store.transact(|rows| {
            let own = player(rows, token, self.clock.now())?.account_id;
            if provider.is_none() {
                return Ok(None);
            }
            if !self.person(rows, &own)?.0.discoverable {
                return told(
                    ErrorCode::Denied,
                    "not_discoverable",
                    "turn on being found first",
                );
            }
            let linked = rows.identities(&own)?;
            let linked = linked
                .into_iter()
                .find(|it| it.provider == request.provider);
            Ok(linked.map(|it| it.subject))
        })?;
        let Some(provider) = provider else {
            return not_supported();
        };
        let Some(subject) = subject else {
            return told(ErrorCode::Conflict, "not_linked", "link that sign-in first");
        };
        self.count_friends_list()?;
        // asks the provider, so not within a transaction
        let subjects = match provider.friends(&subject) {
            Ok(subjects) => subjects,
            Err(NoFriends::NotSupported) => return not_supported(),
            Err(NoFriends::Private) => {
                return told(
                    ErrorCode::Denied,
                    "provider_private",
                    "the friends list is private there",
                )
            }
            Err(NoFriends::Unreachable(why)) => {
                log::warn!("no friends list: {why}");
                return unavailable("provider", "the provider is not answering");
            }
        };
        self.store.transact(|rows| {
            let now = self.clock.now();
            let own = player(rows, token, now)?.account_id;
            let mut people = Vec::new();
            if !self.person(rows, &own)?.0.discoverable {
                return Ok(DiscoverFriendsResponse { people });
            }
            for subject in &subjects {
                let Some(other) = rows.identity(request.provider, subject)? else {
                    continue;
                };
                let other = other.account_id;
                let (account, name, friend_code) = self.person(rows, &other)?;
                if account.discoverable
                    && other != own
                    && !rows.are_friends(&own, &other)?
                    && !rows.is_blocked(&own, &other)?
                    && suspended(rows, &other, now)?.is_none()
                {
                    people.push(Discovered {
                        friend_code,
                        name,
                        avatar_url: self.avatar(rows, &other)?,
                    });
                }
            }
            Ok(DiscoverFriendsResponse { people })
        })
    }

    pub fn blocks(&self, token: Option<&str>) -> Result<BlocksResponse, Fail> {
        self.store.transact(|rows| {
            let own = player(rows, token, self.clock.now())?.account_id;
            let blocks = rows.blocks(&own)?.into_iter().map(|block| Blocked {
                block_id: block.id,
                name: block.name,
            });
            Ok(BlocksResponse {
                blocks: blocks.collect(),
            })
        })
    }

    pub fn block(&self, token: Option<&str>, request: &BlockRequest) -> Result<Blocked, Fail> {
        self.store.transact(|rows| {
            let now = self.clock.now();
            let own = player(rows, token, now)?.account_id;
            let (other, name) = match request {
                BlockRequest::FriendId(id) => {
                    if !rows.are_friends(&own, id)? {
                        return no_friend();
                    }
                    (id.clone(), self.person(rows, id)?.1)
                }
                BlockRequest::RequestId(id) => {
                    let requests = rows.friend_requests(&own)?;
                    let from = requests
                        .into_iter()
                        .find(|it| it.id == *id && it.to_id == own);
                    let Some(from) = from else {
                        return told(ErrorCode::NotFound, "request", "there is no such request");
                    };
                    let name = self.person(rows, &from.from_id)?.1;
                    (from.from_id, name)
                }
                BlockRequest::PlayerId(id) => {
                    let met = self.met(rows, &own, id, "guests have no account to block", now)?;
                    (met.account_id, met.nickname)
                }
            };
            let blocks = rows.blocks(&own)?;
            if let Some(block) = blocks.into_iter().find(|block| block.who_id == other) {
                return Ok(Blocked {
                    block_id: block.id,
                    name: block.name,
                });
            }
            let block = store::Block {
                id: secret::id("b_")?,
                by_id: own.clone(),
                who_id: other.clone(),
                name: name.clone(),
                created_at: now,
            };
            rows.put_block(&block)?;
            rows.drop_friends(&own, &other)?;
            rows.drop_friend_requests(&own, &other)?;
            rows.drop_invitations_between(&own, &other)?;
            Ok(Blocked {
                block_id: block.id,
                name,
            })
        })
    }

    pub fn unblock(&self, token: Option<&str>, request: &UnblockRequest) -> Result<Done, Fail> {
        self.store.transact(|rows| {
            let own = player(rows, token, self.clock.now())?.account_id;
            let blocks = rows.blocks(&own)?;
            if !blocks.iter().any(|block| block.id == request.block_id) {
                return told(ErrorCode::NotFound, "block", "there is no such block");
            }
            rows.drop_block(&request.block_id)?;
            Ok(Done {})
        })
    }

    /// Somebody this account was in a room with, at the same time.
    pub(crate) fn met(
        &self,
        rows: &dyn Rows,
        own: &str,
        player_id: &str,
        guests: &str,
        now: i64,
    ) -> Result<store::PastPlayer, Fail> {
        let nobody = || told(ErrorCode::NotFound, "player", "there is no such player");
        let seat = rows.seat(player_id)?;
        let guest = seat.as_ref().is_some_and(|seat| seat.account_id.is_none());
        let other = match seat {
            Some(seat) => Some(store::PastPlayer {
                player_id: seat.player_id,
                room_id: seat.room_id,
                account_id: seat.account_id.unwrap_or_default(),
                nickname: seat.nickname,
                from_at: seat.reserved_at,
                until_at: i64::MAX,
            }),
            None => rows.past_player(player_id)?,
        };
        let Some(other) = other else {
            return nobody();
        };
        let mut spans: Vec<(i64, i64)> = rows
            .past_players(&other.room_id, own)?
            .into_iter()
            .map(|it| (it.from_at, it.until_at))
            .collect();
        if let Some(table) = self.table(rows, &other.room_id, now)? {
            let seat = table.seat_of_account(own).map(|at| &table.seats[at]);
            spans.extend(seat.map(|seat| (seat.reserved_at, i64::MAX)));
        }
        let together = |&(from, until): &(i64, i64)| from < other.until_at && other.from_at < until;
        if !spans.iter().any(together) {
            return nobody();
        }
        if guest {
            return told(ErrorCode::Conflict, "guest", guests);
        }
        if other.account_id == own {
            return invalid("player_id", "that is you");
        }
        Ok(other)
    }

    /// Takes the account out of every room.
    pub(crate) fn leave_everything(
        &self,
        rows: &dyn Rows,
        account_id: &str,
        reason: &str,
        now: i64,
    ) -> Result<(), Fail> {
        for seat in rows.seats_of(account_id)? {
            let table: Option<Table> = self.table(rows, &seat.room_id, now)?;
            if let Some(mut table) = table {
                if let Some(at) = table.seat_of_account(account_id) {
                    table.end_seat(at, reason)?;
                    table.finish()?;
                }
            }
        }
        Ok(())
    }
}
