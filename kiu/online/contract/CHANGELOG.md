# Contract change log

A field or operation that is added keeps the version. Anything a client written for
the previous state would get wrong takes a new version and a new folder beside `v1/`.
Change the schema, the fixtures and `src/lib.rs` together, and agree on it with
the client's side first.

## v1, proposed 2026-12-22

First proposal, not yet agreed with the client's side.

- Rooms: create, list, resolve invite, reserve, join, reconnect, leave, read.
- Host: create and revoke invitations, hand over the room, remove a member.
- Accounts: start and finish a sign-in, read the account, unlink, sign out.
