# A Debug Window Behind Developer Tools

Patrick asked for an in-game debug tool: the usual cheats, items, and a level loader that skips to Land Battles or parts of a chapter. We decided on an egui **Debug** window over the game, opened with F7 once **Developer tools** is on (Settings, Sound & interface). Release builds have it, off by default.

- **A Zakuro window, not native rows.** The cheats aren't part of the game, so they don't go in its Options. Generated native Rows (`generated_rows.rs`) cost RomFS model work and hooks for each Row, which a tool that changes often can't pay.
- **Data only, no hooks.** The window reads and writes the game's own fields through `region::game` (`crates/zakuro-core/src/aim_mouse/debug_tool.rs`), once a frame beside the cheat engine. No new hook address means no new rows in the region maps. The statics it uses are mapped for EUR and JPN by the existing data ranges. The struct offsets are the USA build's and are still to be checked on the others.
- **Native Warp, no save-state bookmarks.** Patrick chose this on 11 December 2026. A warp writes a stage descriptor into the current stage and asks the game's own stage-end request to move zero parts on (`kiu/analysis/DEBUG_TOOL.md`). The game then loads it through its own Midstage Loading. The parts come from the game's table, so every chapter's Air, Land, boss and later areas are listed. Warp works once a chapter's battle is running. Before that, the Fiend's Cauldron can be told to start any chapter.
- **Invincibility zeroes the player's damage multiplier.** It's kept at zero every frame, as the player is rebuilt with each stage, and the multiplier goes back when it's turned off. Full health refills it each frame, and hits still land.
- **Saving stays on.** The game saves what the window changes (hearts, chapters played). A "don't save while cheating" guard can come later if it's wanted.

## Status

Accepted, 11 December 2026. Phase 1 of the plan (warp, invincibility, full health, hearts). Giving weapons and powers is next, once the weapon record's star values and modifiers are found.
