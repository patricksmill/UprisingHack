# Screen status

One row per Screen (names from `GLOSSARY.md`), one column per milestone.
A row with no ✅ hasn't been touched. Agents: pick a cell, do the work, and
update the row in the same commit.

## Columns

| Column | Ticked when |
| --- | --- |
| **Layerized** | The Screen is drawn on the top screen through the Screen Transform, and its parts are separate editor layers. |
| **Controller** | Keys and gamepad move the Outline across every Control and A activates the outlined one, on the top screen. |
| **Mouse** | Hover outlines the Control under the pointer and a click activates it (or makes the native touch, for touch-only parts). Wheel scrolls Lists. |
| **Rearranged** | The default layout has been redone for a single wide screen rather than copying the 3DS's two screens, and reviewed at 5:3, 16:9 and 21:9. |

Marks: ✅ done · ◐ partial (see Notes) · ☐ not done · ? not verified.

First pass: 25 November 2026, from PLAN.md, FINDINGS, git history and the
layer counts in `kiu/menu-layout.toml`; not from a play-through. Treat `?`
as "look first". Nothing has been checked with a real mouse on Windows yet.

**Editor preview** means normal play uses both native screens, with the smaller
touch screen beside the large top screen at the lower right. Launch with
`--menu-editor` and Dual Screen Mode off to work on the Screen Transform.

## In-Game Menus

| Screen | Layerized | Controller | Mouse | Rearranged | Notes |
| --- | --- | --- | --- | --- | --- |
| Pause | ✅ | ✅ | ✅ | ? | Solo Options lists Volume, Accessibility, Commentary, Controls and HUD in that order. Controls includes Motion Control, Flick to Dash and Reticle/Camera. Its Reticle/Camera page returns to Controls, and Back and B return from each category to its Row in Options. HUD shows six Rows at a time with a fixed Back Control and scrollbar. Pause Layers are available in the Layout Editor. Battle HUD Rows apply to both screen modes. Hearts also follows the game's HUD visibility. Upper subtitles draw once with Score Display on or off. |
| Retreat Dialog | ✅ | ✅ | ✅ | ? | Its own `DialogRules`, two Layers with rules (ADR 0019 step 5); moved No click checked on `trace/s5.state`. |
| Midstage Loading | ✅ | — | — | ✅ | No Controls. Four Layers with rules (ADR 0019 step 5), apart by default; Midstage Progress 4 px off the left edge below 418 wide. |
| Control Configuration | ☐ | ? | ◐ | ☐ | No `ScreenId`; Step 1 has input hooks only. |

## Scripted Menus

| Screen | Layerized | Controller | Mouse | Rearranged | Notes |
| --- | --- | --- | --- | --- | --- |
| File Select | ✅ | ✅ | ✅ | ✅ | Board and backdrop are separate layers. Delete Data Dialog (`MenCmnWindowBt0000`) and controller chord overlay (`MenSelfileBt0100`) render cleanly on top; keyboard `Delete` on an outlined populated book opens `"Delete this file?"` directly. |
| Chapter Select | ✅ | ✅ | ✅ | ✅ | The keyboard or controller binding shown in the Gear Hint strip opens Armory — Gear. Rows in one row; wheel glides it; keys pull it back to the Outline. The band and words are Layer rules and the rest a List Driver (ADR 0019 step 5): the rainbow band spans the window; the Chapter Label, its laurels when cleared, and the Title share one centred line in the band at up to 0.8 size. The Picture and Stats are centred as a group between the band and the List, level with each other; the records at 0.85 of the picture's scale, every glyph of a cleared chapter's third record on the centred card's flat grey. Checked headless at 5:3 and 21:9. The placed Title and Label omit the offset bold pass. With the generated shared font, the GPU draws its glyph outlines at four times the texture resolution. |
| Main Menu | ✅ | ✅ | ✅ | ? | Page title and Silhouette follow the Cursor across the main Controls. StreetPass, Together and AR destinations are out of scope. |
| Options | ✅ | ✅ | ✅ | ? | |
| Other | ✅ | ✅ | ✅ | ? | Labels are baked textures. |
| Controls | ✅ | ✅ | ✅ | ? | More Controls includes Show FPS, and Darkshade's Rows after Autofire with his art: Motion Control (the gyro), then Autosave, Health, Score, Battery and View Display (the battle HUD, also in the PC settings), then the port's Portraits, Special Orb, Powers and Hearts (the bottom screen's battle UI, Hearts the intensity and hearts box beside the chapter title on either screen, also in the PC settings; labeled in the game's own lettering from a USA or European English dump, and left out with any other). Each added Row has its own hint, added at launch to the stock messages of all six languages: Darkshade's descriptions for his, the port's own lines for the rest (a modded message archive keeps the source Row's hint). More Controls shows four Rows at a time when it overflows. Room for them comes from Darkshade's menu memory repair, ported, and past it the menus' parent account's spare capacity. The Outline follows pad and keyboard navigation. The wheel and scrollbar move the List, with Try It! below it. |
| Reticle/Camera | ☐ | ✅ | ✅ | ☐ | No layers. |
| Subtitles | ☐ | ✅ | ✅ | ☐ | No layers; label is a model texture. |
| Volume | ✅ | ✅ | ✅ | ? | |
| Profile | ◐ | ✅ | ✅ | ☐ | One layer only. |
| Profile Yes/No | ◐ | ✅ | ✅ | ✅ | Top split into layers; Yes and No side by side under the file card, Left/Right between them. Checked at 5:3, 16:9 and 21:9 from a new file's confirmation. |
| Birthday Entry | ◐ | ? | ✅ | ✅ | Screen 33. Its month and day columns, Cancel and Confirm are cut from the bottom (its atlas bakes in a tan panel, left out) and sit right of the file card; a click is a touch. |
| SpotPass Dialog | ◐ | ✅ | ✅ | ☐ | One layer. |
| Solo Hub | ✅ | ✅ | ✅ | ✅ | Drag physics in the displayed canvas. |
| Arms Altar | ✅ | ✅ | ✅ | ? | |
| Armory — Gear | ✅ | ✅ | ✅ | ? | Editor preview, including entry from Chapter Select. |
| Armory — Redeem Hearts | ? | ✅ | ✅ | ? | Editor preview. No toml rows of its own; may share Gear's. |
| Armory — Convert to Hearts | ? | ✅ | ✅ | ? | Editor preview. Same as Redeem Hearts. |
| Armory — Fuse Weapons | ✅ | ✅ | ✅ | ✅ | Editor preview. Layers in code; both screens split. |
| Armory — Powers | ✅ | ✅ | ✅ | ? | Editor preview. Layers in code (`POWERS_TOP`); entry froze once (fixed 16 Nov), recheck. #55: paper fills the window, Board in the left half from the top-left corner, Back bottom-left, the power's top screen in the right half's middle. Layers with rules (ADR 0019 step 5): Board Fit both in the left half's Room, card Grow in the right half's; captures identical at 400, 427, 560 and 853. The card runs past the window's top and bottom from 828 wide, as before. |
| Armory — Weapons | ✅ | ✅ | ✅ | ? | Editor preview. Category filter is a Dialog. #55: paper fills the window, Board in the left half, Back bottom-left, hint to its right; stats card, name and description board top right, weapon bottom right. A one-Row List shows the paper below its Row. Layers with rules (ADR 0019 step 5), the weapon and hint an Armory Driver; captures identical at 400, 427, 560 and 853. |
| Armory — Categories | ✅ | ✅ | ✅ | ? | Editor preview. #55: paper fills the window, tiles in the left half, Back bottom-left, hint along the bottom edge to its right; emblem and label top right, weapon bottom right. Only unlocked tiles were clicked (the save has All and Blade). Layers with rules (ADR 0019 step 5), the weapon and hint an Armory Driver; captures identical at 400, 427, 560 and 853. |
| Practice Range | ✅ | ✅ | ✅ | ? | |
| Idol Toss (Solo) | ◐ | ? | ◐ | ✅ | Parts are touch-only (click = touch). Mist and black ground off; `placed_scripted_text_omits_the_same_colour_offset_copy` fails. |
| Idol Toss (Vault) | ◐ | ? | ◐ | ✅ | Same as Solo. |
| Treasure Hunt | ✅ | ? | ◐ | ? | Editor preview. Tiles are touch-only. |
| Vault | ✅ | ✅ | ✅ | ? | |
| Idols | ✅ | ◐ | ✅ | ✅ | Idol View orbits on a stick; the viewer has no Outline of its own. |
| Power Portrait | ◐ | ☐ | ◐ | ☐ | Top split recorded; no Outline, a click is a touch. |
| Chapter Results | ✅ | ✅ | ✅ | ✅ | Bottom node layers drawn whole. |
| Music Gallery | ◐ | ✅ | ✅ | ✅ | Screen 29. Layout authored at 16:9. |
| Offering | ◐ | ✅ | ✅ | ✅ | Screen 30. The wheel rolls the outlined reel; a click on a reel outlines it. |
| Records | ◐ | ✅ | ✅ | ✅ | Screen 31. A click picks a Row; the wheel scrolls the List. |
| I'm Finished! | ✅ | ✅ | ✅ | ✅ | Screen 32. Hover moves the Cursor through its keys; a click is A. A pointer resting on a choice wins over keys, as on every Scripted Menu. |
| Fiend's Cauldron | ✅ | ✅ | ✅ | ✅ | Ten Layers with rules laid out for 427 (ADR 0019 step 5), the panel and dial a Driver on the bar; edited in the one Menu editor window. One wide screen (#54): bar on top, centred picture and pot, wide Move Out, blue/red backdrop. Dial drag to 9.0 not rechecked: the harness save has no hearts. The top's hearts box (the hearts there are) in the bottom-right corner, with the saved editor positions and sizes for the picture, pot, dial, and top bars, Move Out's fade over the whole screen. |

## Frontend Menus

| Screen | Layerized | Controller | Mouse | Rearranged | Notes |
| --- | --- | --- | --- | --- | --- |
| Frontend Menu | — | — | — | — | The keyboard and controller Movement sections have a Flick to Dash checkbox. |
| Settings Window | — | — | — | — | The Game tab has an Automatically recompile on startup checkbox. Controls lists Dodge under Movement for keyboard and controller. |

## Not registered yet

| Screen | Layerized | Controller | Mouse | Rearranged | Notes |
| --- | --- | --- | --- | --- | --- |
| AR (Vault, Main Menu) | ☐ | ☐ | ☐ | ☐ | Needs AR cards; probably `wontfix`. |

## Across all Screens

- Overrides aren't rules that hold at every width yet (PLAN, "Screen Transform pipeline").
- Loading a save state made at another width compounds the widening.
