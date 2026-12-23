-- Joining from Discord: an ID for each room to show there, and a secret of each
-- member's own that leads to a seat.

ALTER TABLE rooms ADD COLUMN party_id TEXT NOT NULL DEFAULT '';
UPDATE rooms SET party_id = 'g_' || lower(hex(randomblob(16)));
ALTER TABLE rooms ADD COLUMN members_invite INTEGER NOT NULL DEFAULT 0;

ALTER TABLE seats ADD COLUMN party_hash TEXT;   -- of the secret this member got
ALTER TABLE seats ADD COLUMN party_over INTEGER NOT NULL DEFAULT 0;
ALTER TABLE seats ADD COLUMN party_from TEXT;   -- of the secret they came with
CREATE UNIQUE INDEX seats_party ON seats (party_hash);
