# Debug tool: reverse-engineering notes

Addresses needed for the in-game debug window: warping to chapters and
battle parts, invincibility, hearts and weapons. All addresses are USA
(0004000000030100). They were found on 11 December 2026 with `kiutrace`
(branch `claude/project-thread-a1tony`) against the launcher's save states
and the Ghidra decompile (`kiu/analysis/all.c`, not committed). The
states were copied to a scratch folder first. They are not committed.

## States used

| State | Saved | What it is |
| --- | --- | --- |
| slot 1 | 11 Dec | Chapter 3 Air Battle, paused on More Controls |
| slot 2 | 6 Dec | Chapter 9 Land Battle (stairs before Medusa) |
| slot 3 | 6 Dec | Armory, Weapons list (Bullet Blade) |
| slot 4 | 10 Dec | Practice Range, Phosphora Bow equipped |
| slot 5 | 5 Dec | Chapter 18 dialogue (Magnus) |
| slot 6 | 5 Dec | Chapter 18 Land Battle as Magnus |
| slot 7 | 6 Dec | Chapter 9 Medusa fight (dark flash) |
| slot 8 | 6 Dec | Chapter 9 ending cutscene |
| slot 9 | 6 Dec | Chapter Results ("I'm finished!", intensity 7.3) |
| pre-sync 1 | 7 Dec | Fiend's Cauldron just after Move Out (Chapter 2) |
| pre-sync 2 | 2 Dec | Chapter 1 intro dialogue |
| pre-sync 3 | 1 Dec | Fiend's Cauldron, bar up (Chapter 3, 1.7) |
| pre-sync 4 | 7 Dec | Solo hub |
| pre-sync 6 | 8 Dec | Chapter 2 Air Battle, paused |

Pre-sync 5, 7, 8 and 9 fail to load (saved by UprisingHack 0.2.30/0.2.32).
`kiutrace`'s `shown` printed false for every state, so the table comes
from screenshots.

## Globals

| Name | Where | Notes |
| --- | --- | --- |
| GameData `G` | `*(u32*)0x00D636B4` (0x00EB7858) | created by 0x00422DD0 |
| Stage manager `M` | `*(u32*)0x00D635E0` (0x00E3F728) | created by 0x0054F0B0 |
| Save data `S` | `*(u32*)0x00D636C4` (0x00EE33C0) | created by 0x003B6DF8 |
| Scene manager | `*(u32*)0x00D635F0` (0x00E5F2D8) | created by 0x003B6DA0; +0x2A0 is the menu/scene flow |
| Object handle table | 0x00E11614 | 8-byte entries {ptr, gen} |

Every pointer above had the same value in every state that loaded, but
read them through the pointer.

## A/B. Stage descriptor and native warp

A stage descriptor is 12 bytes: `{s8 chapter, s8 part, u16 pad, s32 area,
s32 sub}`. `chapter` is the chapter number less 1 (Chapter 3 = 2).
`part` is 0 for an Air Battle and 1 for a Land Battle.

- `G+0x1EFC`: the stage being played. Slot 1 holds (2,0,-1,0), Chapter
  3 Air. Slot 2 holds (8,1,-1,0), Chapter 9 Land. Slot 6 holds
  (0x11,1,-1,0), Chapter 18 Land.
- `G+0x3F04`: the next stage, the one that loads on the next transition.
  It is -1/0xFF in the hub.
- `G+0x1F18`: mode flags (read by 0x004A9798). Story chapters have
  0x800. 0x4000 and 0x200 choose other advance functions; see below.

### Stage-part table

0x00D4C400 holds `{ptr, count}` per chapter id, and each entry is a
stage descriptor in play order. Both advance functions use it
(literals 0x00A3A6A4 and 0x00A3ACC8). Ids 0..0x18 are Chapters 1..25.
Ids 0x19 and up are other modes: 0x45 has 13 sub-stages and 0x60 is
written when going to the hub. Neither is mapped yet.

```
ch  1..8   (c,0,-1,0) (c,1,-1,0) (c,1,0,0)
ch  9      (8,0,-1,0) (8,1,4,0) (8,1,0,0) (8,1,1,0) (8,1,2,0) (8,1,-1,0) (8,0,0,0)
ch 10..17  (c,0,-1,0) (c,1,-1,0) (c,1,0,0)
ch 18      (0x11,1,-1,0) (0x11,1,0,0) (0x11,0,-1,0)
ch 19      (0x12,0,-1,0) (0x12,1,-1,0) (0x12,1,-1,1) (0x12,1,0,0)
ch 20      (0x13,0,-1,0) (0x13,1,-1,0) (0x13,1,0,0)
ch 21      (0x14,0,-1,0) (0x14,1,-1,0) (0x14,1,-1,1) (0x14,1,0,0) (0x14,0,-1,1)
ch 22      (0x15,0,-1,0) (0x15,0,-1,1) (0x15,1,0,0)
ch 23      (0x16,0,-1,0) (0x16,1,-1,0) (0x16,1,0,0)
ch 24      (0x17,0,-1,0) (0x17,1,-1,0) (0x17,1,0,0) .. (0x17,1,4,0)
ch 25      (0x18,0,-1,0) (0x18,0,-1,1) .. (0x18,0,-1,4)
```

`(c,1,0,0)` is probably the boss area: `area` -1 is the main Land Battle
and 0.. are later areas. That is a guess and has not been checked. These
table entries are the checkpoints the level loader can offer.

### The stage-end request

The per-frame stage-end dispatcher 0x00A3B2FC reads a request byte at
`M+0xE8` (s8, -1 = none) and a step at `M+0xEC` (s32), and clears the
request. Codes (from the disassembly):

| `M+0xE8` | Does |
| --- | --- |
| 1 | advance part: 0x00A3B020 when `G+0x1F18 & 0x200`, 0x00A3A25C when `& 0x4000`, else 0x00A3A7FC. Each looks up `G+0x1EFC` in the table, moves `M+0xEC` entries on, writes the result to `G+0x3F04` and starts Midstage Loading. Past the last entry it ends the chapter |
| 0, 4 | chapter end paths (0x00A3ACE4, 0x00A3AF54, 0x00A3B794), not tested |
| 5, 6, 7, 2 | 0x001F61F0 then scene flow changes, not tested |
| 8, 9 | 0x00A3A6B8 with +1 / -1, not tested |

### Verified warps (slot 1, Chapter 3 Air Battle; pokes made from Pause)

1. **Air to Land.** I poked `M+0xEC = 1` and `M+0xE8 = 1` (word
   0xFFFFFF01). Within 5 frames the request cleared and `G+0x3F04`
   became (2,1,-1,0). Midstage Progress showed (intensity 2.9, score
   11930, 260 hearts acquired). By frame 520 `G+0x1EFC` was (2,1,-1,0) and
   Pit stood in the Chapter 3 Land Battle with the same intensity and
   score.
2. **Any chapter, next entry.** I poked `G+0x1EFC = (4,0,-1,0)` (word
   0x00000004), then step 1 and request 1. That loaded Chapter 5
   ("Pandora's Labyrinth of Deceit") Land Battle, with the right title
   strip.
3. **Any chapter, exact entry.** I poked `G+0x1EFC = (0x0B,1,-1,0)` (word
   0x0000010B), then step 0 and request 1. That loaded Chapter 12 ("Wrath of
   the Reset Bomb") Land Battle.

So a warp to any table entry is: write the entry into `G+0x1EFC`, write
`M+0xEC = 0` and `M+0xE8 = 1`. To keep the semantics native, write the
entry before the one wanted and step 1. Both worked from the Pause menu
and with no menu open.

More step-0 warps (second run, 11 December; each loaded and checked by screenshot
about 1200 frames later):

| From | Entry | Loaded |
| --- | --- | --- |
| slot 2 (Ch9 Land) | (0x11,0,-1,0) | Chapter 18 "The Ring of Chaos" Air Battle, Viridi dialogue |
| slot 2 (Ch9 Land) | (2,1,0,0) | Chapter 3 boss: "Hewdraw Reborn" card, then the fight |
| slot 2 (Ch9 Land) | (8,1,4,0) | Chapter 9 Medusa palace interior |
| slot 2 (Ch9 Land) | (0x18,0,-1,2) | Chapter 25 Hades fight (the Great Sacred Treasure breaking) |
| slot 1 (Ch3 Air) | (0x14,1,-1,1) | Chapter 21 "The Chaos Vortex", the second Land segment |
| slot 1 (Ch3 Air) | (0x15,0,-1,1) | Chapter 22 "Scorched Feathers", the second Air segment |
| slot 1 (Ch3 Air) | (0x17,1,3,0) | Chapter 24 "Magnus & Gaol" boss card, then the fight |

So area 0 of `(c,1,0,0)` is the boss, warps work from Land Battles
as well as Air, into Air (part 0) as well as Land, and the special
tables (9, 18, 21, 22, 24, 25) behave the same. After a warp from slot 2
the hearts on the counter kept the live count (9958789), which differs
from the two warps out of slot 1. I haven't looked into why.

In both warps the hearts on the counter went back to the saved total. The live
count (below) restarts, so hearts picked up before a warp are lost.

### Starting a chapter from the menus (goal A, partly done)

- Chapter Select A: 0x003675C0. On a chapter it calls 0x0038B214, which
  stores the chapter index at `G+0x2B5A4` (s32) and `G+0x2B54C` (s8),
  the part byte at `G+0x2B54D`, and flags at `G+0x2B5AD`/`+0x2B5AE`. It
  sets `G+0x2008` (u16: 1, 2 for Ch22 or 0x32C for Ch25) and clears
  `G+0x3F20`, then opens the Cauldron.
- Cauldron Move Out (A on `GO`): 0x00305A8C. It calls the menu
  transition 0x00302CB8 (it posts a scene event through 0x0036C438 on
  the scene manager). Then it calls 0x0033AC8C, which copies
  `G+0x2B54C/D` into `G+0x3F04/05` and builds the loot table with
  0x00394540. Then it calls 0x0033AF20, and 0x0033AD34, which commits the bet.
- 0x0033AD34 subtracts the bet from the hearts total with
  0x002B4DCC(S+0x6278, -bet). It stores the bet at `G+0x2B53C` and
  `G+0x3F28`, and intensity (an int ×100 at cauldron+0x34) as floats ×0.01
  at `G+0x2B540`/`G+0x2B544` and as a byte ×10 at `G+0x3F38` (slot 1 has
  0x1D for 2.9).
- Traced at Move Out from pre-sync 3: `G+0x3F04` goes 0xFF, then 2, at
  pc 0x0033ACCC/0x0033AD08 (lr 0x00305BC8). START on the Cauldron is Move
  Out. The chapter started 900 frames later.

**Verified: overriding the chapter at the Cauldron.** In pre-sync 3 (the
Cauldron for Chapter 3, intensity 1.7) I poked `G+0x2B54C` = 0x0B (word
0x0000000B at 0x00EE2DA4) and `G+0x2B5A4` = 11, then pressed START. That
started Chapter 12 "Wrath of the Reset Bomb" (Air Battle, Viridi
dialogue) with intensity 1.7 and the bet taken. So any Cauldron can start
any chapter. From the hub, a tool can open Chapter Select, then the
Cauldron for any open chapter, with Chapter Select's own functions
(0x00343FF8(object, chapter, 1) to pick, 0x003675C0(object) for A), then
override the chapter and press Move Out (0x00305A8C).

Two direct hub starts failed (pre-sync 4, Solo hub). Both times the hub
stayed up for 1000 frames:

1. I poked the chapter fields and intensity, called 0x0033AC8C (this
   set `G+0x3F04` = (3,0)), set the menu flow index from 3 to 5 (the
   flow is `*(u32*)(0x00E5F2D8+0x2A0)`; +0x18 group, +0x1C index: hub 3,
   Cauldron 5, pouring 6, Armory group 5) and called 0x002B5AA4(flow).
   The flow index became 6 but nothing loaded.
2. The same, then a code stub that enters 0x00302CB8 after its menu lookup
   (0x00302CF4) to post the scene event (0x0036C438 on
   `*(u32*)0x00D638BC`, id `n << 16 | 2`). It returned 1, but the scene
   did not change. The event likely needs the menu object's own context
   (0x002BF848 and the lookup in 0x002A6328), which the stub skipped.

Not done: a direct hub start. The scene change is the menu transition (0x00302CB8 to
0x0036C438, a scene event `id << 16 | 2`). Which scene it goes to comes
from the menu's button links (`nextScene_`, `jumpScene_`; scene names
are hashed and mapped to ids by 0x0097CAB4: STAGE_SELECT 0 .. EQUIP02
0x11, STAGE 0x12, SHOOT_STAGE 0x13, ...). In the hub, a warp could
instead fill `G+0x2B54C/D`, the intensity and the bet as above and
drive Chapter Select, then the Cauldron, then Move Out. Once any chapter
is running, the stage-end request reaches every table entry.

Dead ends: `SetGameStage` (0x00803C04) is only an event name logged by
0x00803BA8. The `restartPos_`/`invincible_`/`Change4Restart` names are
parameters of stage-script commands (0x007341DC, 0x00734A30). They are
not the restart mechanism.

## C. Player and health

- Player handle: `*(u32*)(M+0xB278)`. Object: `e = 0x00E11614 + (h &
  0x1FF) * 8`, valid when `*(u32*)(e+4) == h >> 9`. The object is
  `*(u32*)e`. Native resolver: 0x0049C6EC(M+0xB278). Gen 0x7FFFFF marks
  no player. Slot 1 gives 0x141EA450 (Air) and slot 2 gives 0x14218C98
  (Land).
- Health component: `C = *(u32*)(player + 0x208)`. In Air it is
  player+0x12F8, in Land player+0x15E0. The class differs, but the path
  holds for both. `C+0x30` is the owner.
  - `C+0x178` f32 current health, `C+0x17C` f32 max health. Slot 1 holds
    103.8 / 109 and slot 2 holds 100 / 100.
  - `C+0x174` u32 flags. While any of 0x41C0 is set, damage is
    ignored unless forced. Slot 1 holds 0x21 and slot 2 holds 0x1.
  - `C+0x1C4` f32 damage multiplier, `C+0x1C8` f32 heal multiplier
    (both 1.0).
- Damage: 0x005D28F4(C, force, s0 = delta < 0). Health becomes cur + delta
  × `C+0x1C4`, clamped by 0x005C3DDC. It is skipped when `C+0x174 & 0x41C0`
  and force is 0. Heal: 0x005D29F4(C, s0 = delta > 0). Both are reached from
  0x005CBA3C(character, 1, force, s0 = delta), which takes
  `character+0x208`. The other caller of the damage function is 0x007B18B4.
- Verified: in slot 1, unpaused with no input, Pit was hit four times
  between frames 414 and 1064. Each hit was written at pc 0x005D2984 (lr
  0x005D2984): 103.8 to 96.0, 88.2, 81.9, 75.7.
- Invincibility options: hook 0x005D28F4 and return when `C` is the
  player's component; set `C+0x1C4 = 0`; or set a 0x41C0 bit in
  `C+0x174`. Results below.

Results (slot 1, unpaused, run to frame 1034, where the run without a
poke had fallen to 75.7):

- `C+0x1C4 = 0.0` (poke 0x141EB90C): health stayed at 103.797 / 109.
- `C+0x174 |= 0x40` (0x21 to 0x61, poke 0x141EB8BC): health stayed at
  103.797. The flag was still 0x61 at the end.
- Both runs look like the run without a poke on screen (Pit and the
  enemies in the same places). I didn't check whether hit
  reactions still play, or what happens on falls, instant-kill attacks
  and scripted deaths. Of the two, the damage multiplier is the narrower
  change. It has to be written again after a stage load, because the
  player object is rebuilt.

## D. Hearts

- Saved total: `*(u32*)(S + 0x6460)` (0x00EE9820), capped at 9,999,999
  (0x002B4E28). It is the same word the existing Unlimited Hearts cheat
  writes (`00EE9820 000F423F`).
- Native add: 0x002B4DCC(S + 0x6278, delta). It clamps the total to
  0..9,999,999 and adds positive deltas to the lifetime count at
  `S+0x6278+0x101C4`.
- Live count for the current chapter: `*(u32*)(M + 0xA68)`
  (0x00E40190). It was 260 in slot 1, which matches Midstage Progress's "Hearts
  acquired: 260", and 1763 in slot 2. The HUD's number is the total plus this,
  animated.
- Bet: `G+0x2B53C` (also `G+0x3F28` and `G+0x1F20`). Slot 1 has 162 and
  slot 2 has 1890.

## E. Weapons

- Owned weapons: `(*(u32*)(S + 0x163E8)) & 0x3FF` records of 0x20 bytes
  at `S + 0x68E8` (0x00EE9CA8). Slots 3 and 4 have 108.
- Record +4 (u32): bits 10..14 category (0..8), bits 15..18 weapon in
  category (0..11), bits 19, 20 and 21 flags, bits 22..31 unknown (a 10-bit value,
  1000 for the Phosphora Bow). Category order is the game's: Blade,
  Staff, Claws, Bow, Palm, Club, Cannon, Orbitars, Arm. The Phosphora Bow
  is category 3, weapon 11.
- Record +8..+0x1F: arrays of u16 read with `& 0xFF`
  (0x002A1B48 copies them and the +4 bitfield into a weapon description;
  0x002349B8 counts records by category). They hold
  the same values in all 108 records (0C 1C 00 / B5 BB 0A 62 66 B2), so
  the stars and modifiers are not there as I read them. **Open**: where
  the star values and modifiers are kept (perhaps derived from the
  10-bit field, or held in another table).
- Equipped: u16 at `S + 0xF276 + k*0x128`, `0x400 | record index`
  (k = 0..3). The ones I read were 0x404, 0x424, 0x414, 0x403. Slot 4 has the
  Phosphora Bow equipped, and record 4 decodes as category 3, weapon 11.
- Count per kind: 0x001FC6C4(category) sums `S + 0x6474 + id*4` over
  the category's 12 ids. Its values (7..22 each) are not the owned
  records, so it is probably a "seen" or "collected" tally.
- Armory list input 0x0019CDC8 and categories 0x0019BDC4 are in
  FINDINGS.md.

## Tools used

- `kiutrace` commands: `load`, `run`, `peek`, `poke`, `dump`, `watch` +
  `trace` (writes with pc), `calls`, `shot`.
- Small helpers (not committed): an ARM BL/literal cross-reference over a
  code dump, a capstone disassembler for the same dump, the function
  printer over `all.c`, and value searches across two states.
