-- Friends, moderation, rounds and statistics. Accounts and rooms from before
-- keep everything they had.

ALTER TABLE accounts ADD COLUMN friend_code TEXT;  -- given out when first asked for
ALTER TABLE accounts ADD COLUMN name TEXT;
ALTER TABLE accounts ADD COLUMN seen_at INTEGER;
ALTER TABLE accounts ADD COLUMN appear_offline INTEGER NOT NULL DEFAULT 0;
ALTER TABLE accounts ADD COLUMN discoverable INTEGER NOT NULL DEFAULT 0;
ALTER TABLE accounts ADD COLUMN role TEXT NOT NULL DEFAULT 'player';
ALTER TABLE accounts ADD COLUMN statistics INTEGER NOT NULL DEFAULT 0;  -- consent
CREATE UNIQUE INDEX accounts_friend_code ON accounts (friend_code);

ALTER TABLE rooms ADD COLUMN locked INTEGER NOT NULL DEFAULT 0;
ALTER TABLE rooms ADD COLUMN password_hash TEXT;  -- Argon2id, with its salt
CREATE INDEX seats_account ON seats (account_id);

CREATE TABLE facts (
    name TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;

CREATE TABLE room_bars (
    room_id TEXT NOT NULL REFERENCES rooms (id) ON DELETE CASCADE,
    account_id TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    PRIMARY KEY (room_id, account_id)
) STRICT;

-- Who was in a room, for a day, to block or report somebody who has left.
CREATE TABLE past_players (
    player_id TEXT PRIMARY KEY,
    room_id TEXT NOT NULL,
    account_id TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    nickname TEXT NOT NULL,
    from_at INTEGER NOT NULL,
    until_at INTEGER NOT NULL
) STRICT;
CREATE INDEX past_players_room ON past_players (room_id, account_id);

-- Both ways, so one row for each side.
CREATE TABLE friendships (
    account_id TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    friend_id TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    PRIMARY KEY (account_id, friend_id)
) STRICT;

CREATE TABLE friend_requests (
    id TEXT PRIMARY KEY,
    from_id TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    to_id TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    UNIQUE (from_id, to_id)
) STRICT;
CREATE INDEX friend_requests_to ON friend_requests (to_id);

CREATE TABLE blocks (
    id TEXT PRIMARY KEY,
    by_id TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    who_id TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    UNIQUE (by_id, who_id)
) STRICT;
CREATE INDEX blocks_who ON blocks (who_id);

CREATE TABLE invitations (
    id TEXT PRIMARY KEY,
    room_id TEXT NOT NULL REFERENCES rooms (id) ON DELETE CASCADE,
    from_id TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    to_id TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    -- gets in without the room's password
    vouched INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    -- until when a seat is kept, if one is
    seat_until INTEGER,
    UNIQUE (room_id, to_id)
) STRICT;
CREATE INDEX invitations_to ON invitations (to_id);

CREATE TABLE reports (
    id TEXT PRIMARY KEY,
    reporter_id TEXT REFERENCES accounts (id) ON DELETE SET NULL,
    account_id TEXT REFERENCES accounts (id) ON DELETE SET NULL,
    room_id TEXT NOT NULL,
    nickname TEXT NOT NULL,
    kind TEXT NOT NULL,
    note TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    closed_at INTEGER
) STRICT;

CREATE TABLE suspensions (
    id TEXT PRIMARY KEY,
    account_id TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    reason TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    -- none is until it is lifted
    expires_at INTEGER,
    lifted INTEGER NOT NULL,
    appeal TEXT,
    appeal_at INTEGER,
    appeal_turned_down INTEGER NOT NULL
) STRICT;
CREATE INDEX suspensions_account ON suspensions (account_id);

-- What is left of a suspended account that was deleted, until the suspension
-- ends, so that deleting it is no way around one.
CREATE TABLE suspended_identities (
    identity_hash TEXT PRIMARY KEY,
    reason TEXT NOT NULL,
    expires_at INTEGER
) STRICT;

-- Accounts are named, not referenced: an entry outlives whoever it is about.
CREATE TABLE audit (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    at INTEGER NOT NULL,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    target TEXT NOT NULL,
    note TEXT NOT NULL
) STRICT;
CREATE TRIGGER audit_is_never_edited BEFORE UPDATE ON audit
BEGIN
    SELECT RAISE(ABORT, 'the audit log is never edited');
END;

CREATE TABLE rounds (
    id TEXT PRIMARY KEY,
    room_id TEXT NOT NULL REFERENCES rooms (id) ON DELETE CASCADE,
    number INTEGER NOT NULL,
    started_at INTEGER NOT NULL,
    -- results are taken until then
    results_until INTEGER NOT NULL,
    -- none while results are taken
    counted INTEGER,
    UNIQUE (room_id, number)
) STRICT;

-- The results themselves are only here until the round is over.
CREATE TABLE round_players (
    round_id TEXT NOT NULL REFERENCES rounds (id) ON DELETE CASCADE,
    player_id TEXT NOT NULL,
    account_id TEXT REFERENCES accounts (id) ON DELETE SET NULL,
    result_hash TEXT,
    result TEXT,
    PRIMARY KEY (round_id, player_id)
) STRICT;

CREATE TABLE round_flags (
    round_id TEXT NOT NULL,
    account_id TEXT REFERENCES accounts (id) ON DELETE SET NULL,
    flag TEXT NOT NULL,
    at INTEGER NOT NULL
) STRICT;

CREATE TABLE mode_statistics (
    account_id TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    mode TEXT NOT NULL,
    rounds INTEGER NOT NULL,
    won INTEGER NOT NULL,
    lost INTEGER NOT NULL,
    drew INTEGER NOT NULL,
    "left" INTEGER NOT NULL,
    outcome_rounds INTEGER NOT NULL,
    -- sums, none if nobody knew, and how many rounds are in them
    place INTEGER,
    place_rounds INTEGER NOT NULL,
    kills INTEGER,
    kills_rounds INTEGER NOT NULL,
    deaths INTEGER,
    deaths_rounds INTEGER NOT NULL,
    playtime_ms INTEGER,
    playtime_ms_rounds INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, mode)
) STRICT;

CREATE TABLE weapon_statistics (
    account_id TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    weapon TEXT NOT NULL,
    rounds INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, weapon)
) STRICT;
