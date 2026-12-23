-- Times are milliseconds since 1970. A column ending in _hash is the SHA-256 of
-- a secret, the secret itself isn't kept.

CREATE TABLE accounts (
    id TEXT PRIMARY KEY,
    created_at INTEGER NOT NULL
) STRICT;

CREATE TABLE identities (
    provider TEXT NOT NULL,
    subject TEXT NOT NULL,
    account_id TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    display_name TEXT,
    avatar_url TEXT,
    linked_at INTEGER NOT NULL,
    PRIMARY KEY (provider, subject),
    UNIQUE (account_id, provider)
) STRICT;

CREATE TABLE sessions (
    token_hash TEXT PRIMARY KEY,
    account_id TEXT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    signed_in_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
) STRICT;
CREATE INDEX sessions_account ON sessions (account_id);

-- A sign-in under way. The verifier has to be sent to the provider, so it is
-- kept as it is, for the ten minutes the row lives.
CREATE TABLE flows (
    secret_hash TEXT PRIMARY KEY,
    state_hash TEXT NOT NULL UNIQUE,
    provider TEXT NOT NULL,
    link_account_id TEXT REFERENCES accounts (id) ON DELETE CASCADE,
    verifier TEXT NOT NULL,
    return_port INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    called_back INTEGER NOT NULL,
    code_hash TEXT,
    subject TEXT,
    display_name TEXT,
    avatar_url TEXT
) STRICT;

CREATE TABLE provider_nonces (
    provider TEXT NOT NULL,
    nonce TEXT NOT NULL,
    expires_at INTEGER NOT NULL,
    PRIMARY KEY (provider, nonce)
) STRICT;

CREATE TABLE rooms (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    visibility TEXT NOT NULL,
    mode TEXT NOT NULL,
    region TEXT NOT NULL,
    protocol INTEGER NOT NULL,
    profile TEXT NOT NULL,
    capacity INTEGER NOT NULL,
    host_id TEXT,
    host_epoch INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    empty_since INTEGER,
    created_at INTEGER NOT NULL
) STRICT;

CREATE TABLE invites (
    id TEXT PRIMARY KEY,
    room_id TEXT NOT NULL REFERENCES rooms (id) ON DELETE CASCADE,
    code_hash TEXT NOT NULL UNIQUE,
    most_uses INTEGER NOT NULL,
    uses INTEGER NOT NULL CHECK (uses BETWEEN 0 AND most_uses),
    expires_at INTEGER NOT NULL,
    revoked INTEGER NOT NULL
) STRICT;

CREATE TABLE seats (
    player_id TEXT PRIMARY KEY,
    room_id TEXT NOT NULL REFERENCES rooms (id) ON DELETE CASCADE,
    place INTEGER NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    request_hash TEXT,
    account_id TEXT REFERENCES accounts (id) ON DELETE CASCADE,
    invite_id TEXT REFERENCES invites (id) ON DELETE SET NULL,
    nickname TEXT NOT NULL,
    -- how nicknames compare, see the contract
    nickname_key TEXT NOT NULL,
    reserved_at INTEGER NOT NULL,
    -- until when the seat waits for a connection, none while it has one
    hold_until INTEGER,
    connection TEXT UNIQUE,
    connected_at INTEGER,
    away_since INTEGER,
    was_connected INTEGER NOT NULL,
    turn INTEGER NOT NULL,
    grant_hash TEXT UNIQUE,
    grant_expires_at INTEGER,
    UNIQUE (room_id, nickname_key),
    UNIQUE (room_id, account_id),
    CHECK ((connection IS NULL) <> (hold_until IS NULL))
) STRICT;
CREATE INDEX seats_room ON seats (room_id, place);

-- Why a seat token no longer works, for a while after.
CREATE TABLE ended_seats (
    token_hash TEXT PRIMARY KEY,
    reason TEXT NOT NULL,
    forget_at INTEGER NOT NULL
) STRICT;
