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
| **Stereo** | With Stereo 3D on, the Screen shows in depth with the same parts in both eyes, checked by left and right eye captures. ☐ on a placed Screen means flat: the left eye's picture shown to both, steady every frame ([ADR 0020](adr/0020-stereo-3d-draws-the-right-eye-only-when-on.md)). |

Marks: ✅ done · ◐ partial (see Notes) · ☐ not done · ? not verified.

First pass: 25 November 2026, from PLAN.md, FINDINGS, git history and the
layer counts in `kiu/menu-layout.toml`; not from a play-through. Treat `?`
as "look first". Nothing has been checked with a real mouse on Windows yet.

**Editor preview** means normal play uses both native screens, with the smaller
touch screen beside the large top screen at the lower right. Launch with
`--menu-editor` and Dual Screen Mode off to work on the Screen Transform.

## In-Game Menus

| Screen | Layerized | Controller | Mouse | Rearranged | Stereo | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| Pause | ✅ | ✅ | ✅ | ? | ☐ | Solo Options lists Volume, Accessibility, Commentary, Controls, HUD and System in that order. Controls opens Behavior, Aim, Camera and Bindings with the native slide in both directions. Rows of settings with more than two values step with Left, Right and A, with an arrow for each way left to go. Bindings lists the battle actions with their controller button; picking a Row waits for the next button. Reticle/Camera returns to Camera, and Back and B return from each category to its Row in Options. HUD shows six Rows at a time with a fixed Back Control and scrollbar. Pause Layers are available in the Layout Editor. Battle HUD Rows apply to both screen modes. Hearts also follows the game's HUD visibility. Upper subtitles draw once with Score Display on or off. |
| Retreat Dialog | ✅ | ✅ | ✅ | ? | ☐ | Its own `DialogRules`, two Layers with rules (ADR 0019 step 5); moved No click checked on `trace/s5.state`. |
| Midstage Loading | ✅ | — | — | ✅ | ☐ | No Controls. Four Layers with rules (ADR 0019 step 5), apart by default; Midstage Progress 4 px off the left edge below 418 wide. |
| Control Configuration | ☐ | ? | ◐ | ☐ | ☐ | No `ScreenId`; Step 1 has input hooks only. |

## Scripted Menus

| Screen | Layerized | Controller | Mouse | Rearranged | Stereo | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| File Select | ✅ | ✅ | ✅ | ✅ | ☐ | Board, backdrop and Player information Board words (play time, player name, completion, current chapter) are separate layers. Delete Data Dialog (`MenCmnWindowBt0000`) and controller chord overlay (`MenSelfileBt0100`) render cleanly on top; keyboard `Delete` on an outlined populated book opens `"Delete this file?"` directly. |
| Chapter Select | ✅ | ✅ | ✅ | ✅ | ☐ | The picture sits beside the records above the horizontal List. The Layout editor can pad the Stats text clip independently of its Placement. The band and board are hidden. The Gear Hint strip opens Armory — Gear. The List scrolls by wheel and follows the controller Outline. |
| Main Menu | ✅ | ✅ | ✅ | ? | ☐ | Page title and Silhouette follow the Cursor across the main Controls. StreetPass and AR destinations are out of scope. |
| Options | ✅ | ✅ | ✅ | ? | ☐ | |
| Other | ✅ | ✅ | ✅ | ? | ☐ | Labels are baked textures. Hidden Options has its own Control and hit target when the game shows it. |
| Controls | ✅ | ✅ | ✅ | ? | ☐ | In both single-screen and Dual Screen modes the first page has HUD and System buttons below More Controls, copied from Reticle/Camera, which open the More Controls page on Rows of their own. More Controls: the native four, Motion Control, Flick to Dash, Walk by Default and the mouse, stick and gyro inversions. HUD: Health, Score, Battery and View Display, Portraits, Special Orb, Powers, Hearts, Wi-Fi Icon, Autosave Display and Show FPS. System: Dual Screen, Integer Scale and Mute. Eleven Rows copied from Autofire are shared by the three, with Darkshade's art for his (Motion Control, Autosave, Health, Score, Battery and View Display) and the game's own lettering, from a USA or European English dump, for the rest; with any other dump there are no buttons, and More Controls lists what has art. Each setting and button has its own hint, added at launch to the stock messages of all six languages (a modded message archive keeps the source Row's hint). The page shows four Rows at a time when they overflow, Try It! below them. A submenu opens on its first Row and Back returns to its button. Up and Down follow the visible Controls in order, including Back. Hidden Rows are skipped. The Outline follows pad and keyboard navigation even when the mouse is parked over a different Row. The wheel and scrollbar move the List. |
| Reticle/Camera | ✅ | ✅ | ✅ | ☐ | ☐ | One top picture Layer per Control. |
| Subtitles | ☐ | ✅ | ✅ | ☐ | ☐ | No layers; label is a model texture. |
| Volume | ✅ | ✅ | ✅ | ? | ☐ | |
| Profile | ✅ | ✅ | ✅ | ☐ | ☐ | One top picture Layer per Control. |
| Profile Yes/No | ◐ | ✅ | ✅ | ✅ | ☐ | Top split into its pieces, words included; Yes and No side by side under the file card, Left/Right between them. Checked at 5:3, 16:9 and 21:9 from a new file's confirmation. |
| Birthday Entry | ◐ | ? | ✅ | ✅ | ☐ | Screen 33. Top split as Profile Yes/No's. Its month and day columns, Cancel and Confirm are cut from the bottom (its atlas bakes in a tan panel, left out) and sit right of the file card; a click is a touch. |
| SpotPass Dialog | ✅ | ✅ | ✅ | ☐ | ☐ | Backdrop ornaments, title, gears and SpotPass picture pieces split into individual layers. |
| Solo Hub | ✅ | ✅ | ✅ | ✅ | ☐ | Drag physics in the displayed canvas. |
| Arms Altar | ✅ | ✅ | ✅ | ? | ☐ | |
| Armory — Gear | ✅ | ✅ | ✅ | ? | ☐ | Editor preview, including entry from Chapter Select. |
| Armory — Redeem Hearts | ✅ | ✅ | ✅ | ? | ☐ | Editor preview. No toml rows of its own; may share Gear's. Top card, words and return picture split into pieces. |
| Armory — Convert to Hearts | ✅ | ✅ | ✅ | ? | ☐ | Editor preview. Layers with rules in the committed layout (ADR 0019 step 5): Board Fit both in the left half's Room, Back bottom-left, card Fit both in the right half's Room, paper spanning the window; list overlays marked Decoration. |
| Armory — Fuse Weapons | ✅ | ✅ | ✅ | ✅ | ☐ | Editor preview. Layers with rules in the committed layout (ADR 0019 step 5): both screens split, Board Fit both in the left half's Room, top card and aligned Result bar + hint Fit both in the right half's Room, paper spanning the window; Cursors marked Decoration. |
| Armory — Powers | ✅ | ✅ | ✅ | ? | ☐ | Editor preview. Layers in code (`POWERS_TOP`); entry froze once (fixed 16 Nov), recheck. #55: paper fills the window, Board in the left half from the top-left corner, Back bottom-left, the power's top screen in the right half's middle. Layers with rules (ADR 0019 step 5): Board Fit both in the left half's Room, card Grow in the right half's; captures identical at 400, 427, 560 and 853. The card runs past the window's top and bottom from 828 wide, as before. |
| Armory — Weapons | ✅ | ✅ | ✅ | ? | ☐ | Editor preview. Category filter is a Dialog. #55: paper fills the window, Board in the left half, Back bottom-left, hint to its right; stats card, name and description board top right, weapon bottom right. A one-Row List shows the paper below its Row. Layers with rules (ADR 0019 step 5), the weapon and hint an Armory Driver; captures identical at 400, 427, 560 and 853. |
| Armory — Categories | ✅ | ✅ | ✅ | ? | ☐ | Editor preview. #55: paper fills the window, tiles in the left half, Back bottom-left, hint along the bottom edge to its right; emblem and label top right, weapon bottom right. Only unlocked tiles were clicked (the save has All and Blade). Layers with rules (ADR 0019 step 5), the weapon and hint an Armory Driver; captures identical at 400, 427, 560 and 853. |
| Practice Range | ✅ | ✅ | ✅ | ? | ☐ | |
| Idol Toss (Solo) | ◐ | ? | ◐ | ✅ | ☐ | Parts are touch-only (click = touch). Mist and black ground off; `placed_scripted_text_omits_the_same_colour_offset_copy` fails. Top backdrop and return picture split into pieces. |
| Idol Toss (Vault) | ◐ | ? | ◐ | ✅ | ☐ | Same as Solo. |
| Treasure Hunt | ✅ | ? | ◐ | ? | ☐ | Editor preview. Tiles are touch-only. Title frame and words split; Palutena, sky and frame are one mesh. |
| Vault | ✅ | ✅ | ✅ | ? | ☐ | |
| Idols | ✅ | ◐ | ✅ | ✅ | ☐ | Idol View orbits on a stick; the viewer has no Outline of its own. |
| Power Portrait | ✅ | ☐ | ◐ | ☐ | ☐ | Frame (`NN_U1101`) cut into four border strips and Green board; Checkerboard and 60 Portrait pieces (one layer) separate; no Outline, a click is a touch. |
| Chapter Results | ✅ | ✅ | ✅ | ✅ | ☐ | Bottom node layers drawn whole; top split into paper, side ornaments, weapon picture, online results models, name bar + words, seal and reward icon. |
| Music Gallery | ◐ | ✅ | ✅ | ✅ | ☐ | Screen 29. Layout authored at 16:9. Top art split into pieces. |
| Offering | ◐ | ✅ | ✅ | ✅ | ☐ | Screen 30. The wheel rolls the outlined reel; a click on a reel outlines it. Sky split into pieces. |
| Records | ◐ | ✅ | ✅ | ✅ | ☐ | Screen 31. A click picks a Row; the wheel scrolls the List. Top art split into pieces. |
| I'm Finished! | ✅ | ✅ | ✅ | ✅ | ☐ | Screen 32. Hover moves the Cursor through its keys; a click is A. A pointer resting on a choice wins over keys, as on every Scripted Menu. |
| Together | ✅ | ✅ | ✅ | ✅ | ☐ | Screen 34 (`MENUID 15`). Mouse hover moves the Outline on the navigation Controls. Hover and clicks share one native target per Control, including the edges. Show/Hide Stats uses native touch, or the Change View binding (V, controller North) as 3DS X, and draws its label on the button. Far Away, Nearby, Gear, Show/Hide Stats, and Back arranged on the right/bottom with Paper background, Pit globe silhouette, Page title, and Stats card on the left/top; checked at 5:3, 16:9, and 21:9. Top art, Stats card and words split into their pieces; the words follow their bars in a layout saved without them. |
| Fiend's Cauldron | ✅ | ✅ | ✅ | ✅ | ☐ | Twelve Layers with rules laid out for 427 (ADR 0019 step 5), with Top picture split into Picture paper, Picture shading and Top picture (mural), the panel and dial a Driver on the bar; edited in the one Menu editor window. One wide screen (#54): bar on top, centred picture and pot, wide Move Out, blue/red backdrop. Dial drag to 9.0 not rechecked: the harness save has no hearts. The top's hearts box (the hearts there are) in the bottom-right corner, with the saved editor positions and sizes for the picture, pot, dial, and top bars, Move Out's fade over the whole screen. The same 4:3 Placements drive the panel, dial and pointer. |

## Battle Overlays

The port's own drawing over a battle, not Screens: each is ticked once left and
right eye captures with Stereo 3D on show it in both eyes. The 2D ones are at
the same place in each (the screen's depth); the reticle is the game's own,
at its target's depth.

| Overlay | Stereo | Notes |
| --- | --- | --- |
| Hearts box and chapter hearts (mirrored) | ✅ | Land battle (RecompLauncher 4), air (UprisingHack 1): no disparity. |
| Item box and power icon (mirrored) | ✅ | Land battle. |
| Boss panel and card (mirrored) | ? | Same replay as the hearts box; no state with a boss panel captured. |
| Pickups ("You got treasure!") | ? | Same replay; not captured. |
| Portraits | ✅ | Dialogue (RecompLauncher 2), free flight (UprisingHack 8), UprisingHack 5. |
| Quit (controls video) | ✅ | RecompLauncher 2. |
| Narration and Upper subtitles (top copy) | ✅ | UprisingHack 5 with Upper on: no disparity. |
| Reticle | ✅ | The game's own, sized by the port: 16 px disparity at depth 0.5 in air, the same as the scene around it. |

## Frontend Menus

| Screen | Layerized | Controller | Mouse | Rearranged | Stereo | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| Frontend Menu | — | — | — | — | — | The keyboard and controller Movement sections have a Flick to Dash checkbox. |
| Settings Window | — | — | — | — | — | The Game tab has an Automatically recompile on startup checkbox. Controls lists Dodge under Movement for keyboard and controller. |

## Not registered yet

| Screen | Layerized | Controller | Mouse | Rearranged | Stereo | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| AR (Vault, Main Menu) | ☐ | ☐ | ☐ | ☐ | ☐ | Needs AR cards; probably `wontfix`. |

## Across all Screens

- Overrides aren't rules that hold at every width yet (PLAN, "Screen Transform pipeline").
- Loading a save state made at another width compounds the widening.
