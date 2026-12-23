# Rules about the game

The service checks who was in a round and when. Whether a result is possible in the game is
Codex's to say, and there are no such rules yet: `NoRules` finds everything possible.

To add some, write a type with the trait `GameRules` in `service/src/rules.rs` and give it to the
service with `with_rules` (`service/src/program.rs`). It gets the facts most players agreed on:

- Rounds broken off never get here, and it can't see who said what.
- **Anything can be unknown** (`null` or left out). Unknown is not 0 and not odd.
- `profile` is the room's setup as the client made it, so rules can differ by region and timing.
- It returns a short name for each thing that can't be. With any, the round doesn't count and a
  moderator sees the names. Nobody is punished for it.

Each file in `vectors/` is a round with the names expected for it. The test
`the_rules_say_what_the_vectors_say` goes through all of them; the two there are made up. Real ones have
to come from measured rounds, on both a USA and a EUR setup.

A rule can't prove that something happened, only that it couldn't have. Clients that agree
on something possible but untrue get through.
