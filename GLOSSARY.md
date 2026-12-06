# Kid Icarus: Uprising PC Port

Terminology for the PC recompilation, graphics enhancement, and single-screen mouse/keyboard interface. Use these terms in issues, plans, tests, and change requests; the words under _Avoid_ are not used. Code anchors live in `kiu/analysis/FINDINGS.md`, and change requests follow `docs/agents/change-requests.md`.

## Language

### Menus

Do not write `menu` alone: every reference names one of the three families below.

**In-Game Menu**:
The pause screen, its Options pages, and the dialogs opened over a battle. Drawn by the game's battle UI.
_Avoid_: Pause menu, in-battle menu

**Scripted Menu**:
An out-of-battle game screen laid out by the game's scripted layout system: file select, chapter select, the hubs, Armory, Vault, Fiend's Cauldron.
_Avoid_: Front-end menu, out-of-battle menu, static screen, 2D scene

**Frontend Menu**:
Zakuro's own host-drawn interface for emulator configuration, diagnostics and recovery, containing no game UI.
_Avoid_: Emulator menu, settings overlay, debug menu

**Settings Window**:
The Frontend Menu window that shows and changes the emulator's settings and the PC Preferences together, a tab each down its side: Game, Display, Keyboard and mouse, Controller, Sound and interface. It replaced the UprisingHack Window ([ADR 0014](docs/adr/0014-one-tabbed-settings-window.md)).
_Avoid_: UprisingHack Window, UprisingHack menu, PC settings menu, preferences overlay

**Setup Screen**:
The Frontend Menu card UprisingHack opens on when it can't boot the game yet: it takes the player's dump, recompiles it and starts the game. Back to setup returns to it.
_Avoid_: Library, launcher, first-run screen

**Move Data Window**:
The Frontend Menu window a portable copy shows over the Setup Screen on its first start, when UserData has no `settings.toml` and the system's folders hold the player's data. It offers to copy that data into UserData, or to start fresh ([ADR 0015](docs/adr/0015-portable-mode-and-moving-data.md)).
_Avoid_: Migration prompt, import dialog

**Screen**:
One named menu surface the game enters; listed under Screens.
_Avoid_: Page (except where the game's own page is meant), view, scene

**Dialog**:
A Screen shown over another Screen, sharing its input.
_Avoid_: Popup, modal, prompt

**Hint strip**:
The one- or two-line control hint the game draws along a Screen edge.
_Avoid_: Help text, footer, caption

**Screen Transform**:
The one process that moves a game-owned Screen's drawing and input onto the top screen: detect, capture, seat, replay, map input.
_Avoid_: Menu relocation, top-screen replay, UI hack

**Dual Screen Mode**:
The Settings Window choice that turns every Screen Transform and bottom-screen mirror off, so the game's two screens show as the console has them, the top screen keeping its widescreen view ([ADR 0017](docs/adr/0017-dual-screen-mode.md)).
_Avoid_: Original layout, classic mode, two-screen mode

**Placement**:
A source rectangle on the game's screen and where it shows on the top screen, shared by drawing and hit-testing.
_Avoid_: Offset, box, viewport

### UI structure

**Board**:
The fixed layout container of a Screen, holding Controls at anchored positions. A Control inside a Board anchors to the Board, not the window, so moving or resizing the Board takes its Controls with it. One level only: a Board holds no Board.
_Avoid_: Panel, layout, canvas, scene

**Control**:
One hittable thing on a Screen: a button, row, slider, or tile.
_Avoid_: Element, widget, part, button (for anything that is not a button)

**List**:
A scrolling sequence of Rows inside a Screen.
_Avoid_: Table, grid, menu list

**Row**:
A Control that is one entry in a List.
_Avoid_: Item, line, entry

**Hover**:
The pointer lighting the Control under it through a held Synthetic Touch.
_Avoid_: Mouseover, focus, highlight

**Outline**:
The Control the game currently has selected on a Screen, lit by keys, gamepad, or Hover.
_Avoid_: Selection, highlight

**Cursor**:
The game's own selection marker moved by keys or gamepad.
_Avoid_: Pointer, mouse cursor

**Pointer**:
The host's mouse position in window space.
_Avoid_: Cursor (when the mouse is meant)

### Layout

**Layer**:
One editable piece of a Screen in the layout editor: a Control, a Board, a background, a Hint strip, a decoration, or the game's own top-screen drawing.
_Avoid_: Part (outside code), element, item, sprite

**Role**:
What a Layer is for, set in the layout editor: Background, Board, Control, Information, Hint or Decoration. The Role gives a new Layer its Anchor and Scale Mode, decides which Scale Modes the editor offers, and can be locked as a whole so a drag can't pick its Layers. Only Control Layers take clicks; a Background is always at the back.
_Avoid_: Type, kind, category

**Anchor**:
The point of the window (or of its Board, for a Control in one, or of its Room) that a Layer is placed from: left, centre, right, a share or span by top, middle, bottom, a share or span, plus an offset in pixels. A share is a fraction of the space left beside the Layer (0 the left or top edge, ½ the middle, 1 the right or bottom edge), shown as "Share 37%"; converted layouts use it so nothing moves, until each Screen is tidied with Preview Width. On a span axis the Layer's box runs the window's (or Room's) length, its edges following the window's as it widens, at their share of it, or, in a Room with pixel edges, at fixed pixel margins; any Role may span. Every Layer declares one; the port never guesses it from where the Layer sits.
_Avoid_: Pin, origin, alignment

**Scale Mode**:
How a Layer's size follows the window (or its Room): Fixed (its own size), Fit (shrinks evenly when there is no room across, keeping its shape), Fit both (shrinks evenly by the less of how far the room shrank across and down, never past its own size), Grow (grows and shrinks evenly with the room across, without limit, keeping its shape). Backgrounds alone also take Stretch (fill the window, out of shape), Cover (grow evenly to fill it, cropping the overflow) and Tile (repeat at its own size from its Anchor, optionally mirrored).
_Avoid_: Resize mode, fill (for anything but a Background)

**Room**:
The part of the window (or of its Board) a Layer is placed in instead of all of it: each edge a share of the window plus pixels, such as the left half 6 pixels in from its edges. The Layer's Anchor, offset and Span are the Room's, and Fit, Fit both and Grow follow how the Room compares to its size at the design.
_Avoid_: Region, area, column, frame

**Driver**:
Port code attached to a Layer that moves what is inside it where rules can't: Chapter Select's scrolling Row strip, the Fiend's Cauldron's panel and dial riding the bar's value, the Armory's weapon in the room under its Details card and hint beside Back. The Layer's rules place it; the Driver works within that box ([ADR 0019](docs/adr/0019-declared-layer-rules-for-every-width.md)).
_Avoid_: Script, controller, custom layout

**Safe Margin**:
A Screen's inset from the window's edges, which snapping to an edge lands on.
_Avoid_: Padding, safe area, gutter

**Preview Width**:
The top-screen shape the layout editor renders a Screen at (4:3, 5:3, 16:9, 21:9, 32:9 or the window's own), letterboxed in the window, so a layout can be edited at any width.
_Avoid_: Viewport, preview mode, aspect preview

### Input

**PC Preferences**:
Control, audio, display and presentation choices for the PC version that apply across save books, independently of game progress.
_Avoid_: Emulator settings (for player-facing choices), PC save data

**Action Binding**:
A keyboard, mouse or controller assignment to a named player action, such as Attack or Use Power, rather than to a virtual 3DS button.
_Avoid_: 3DS mapping (for action-based assignments)

**Dynamic Input Texture**:
A game texture whose button pictures are drawn again with the player's own Action Binding inputs, after Dolphin's feature of the same name; configs give each button's regions of the texture.
_Avoid_: Button skin, input texture pack, prompt texture

**Stick Aim**:
A controller's aiming stick moving the reticle in an air battle and turning the camera as Ground Look does on the ground, the port's own rather than a patch's.
_Avoid_: C-stick aim, right-stick patch

**Gyro Aim**:
Optional controller-motion aiming that supplements Stick Aim during gameplay. The controller's reading at rest is taken out, again whenever it is held still.
_Avoid_: Motion controls (when referring specifically to aiming)

**Air Aim**:
Absolute mouse coordinate mapping used during aerial flight sections.
_Avoid_: Flight mouse, absolute look, air cursor

**Ground Look**:
Delta mouse look with camera box containment collapsed for third-person ground combat.
_Avoid_: Ground aiming, relative mouse, ground turn

**Walk**:
A held keyboard Action Binding that leans the Circle Pad only part way while the movement keys are down, so Pit walks in a battle instead of dashing and sprinting. Controllers have none; the stick leans as far as it is pushed. With Walk by default on, the keys walk by themselves and holding the same binding runs; its Row reads Run (hold).
_Avoid_: Sneak, slow mode, sprint toggle

**Wheel Notch**:
One step of the mouse wheel up or down, which an Action Binding takes as one tap of its action. Notches bind only in battle; in a Screen the wheel scrolls Lists.
_Avoid_: Scroll tick, wheel press

**Tap Action**:
An action that does all its work when its input goes down, so a Wheel Notch can trigger it; held actions such as Move, Aim, Walk and Attack are not Tap Actions.
_Avoid_: One-shot, trigger action

**Synthetic Touch**:
Stylus touch state synthesized from the host pointer and mouse buttons (touching, began, x, y).
_Avoid_: Virtual touch, mouse emulation, fake stylus

**Pointer Reset**:
Forced broadcast of an out-of-bounds release event to clear guest touch state on window focus loss or scene change.
_Avoid_: Touch cancel, cursor release, input flush

### Idol View

**Idol View**:
The 3D figure of the idol shown on the Idols Screen, and the area of the top screen where it is drawn.
_Avoid_: Model viewer, figure pane, 3D preview

**Orbit**:
Turning the Idol View's camera around the idol.
_Avoid_: Rotate, spin, turn

**Pan**:
Sliding the idol across the Idol View without turning or zooming it; the game's own name is Move.
_Avoid_: Move (outside quoting the game), drag, shift

**Zoom**:
Bringing the Idol View's camera closer to or further from the idol.
_Avoid_: Scale, magnify

**Reset View**:
Returning the Idol View to the angle, position and zoom it shows an idol with first.
_Avoid_: Recenter, home

### Rendering

**Top Screen Pass**:
The render pipeline pass that emits graphics to the primary 3D display buffer.
_Avoid_: Main screen, primary viewport, Upper LCD

**Sprite Batch**:
The shared vertex quad buffer submitted to the GPU command list.
_Avoid_: UI buffer, 2D mesh, quad array

**Lens Aspect**:
The perspective camera's aspect-ratio parameter.
_Avoid_: Camera ratio, projection aspect, frustum ratio

**Aspect Ratio Factor (k)**:
The current viewport aspect ratio divided by the original 5:3 3DS aspect.
_Avoid_: Aspect multiplier, widescreen scale, zoom factor

**Quad Squeeze**:
Horizontal scale by 1/k applied to 2D sprite quads during the sprite batch flush.
_Avoid_: UI shrink, sprite unstretch, aspect correction

**High Refresh Mode**:
The game showing a new picture on every host refresh above 60 Hz while gameplay keeps its 60 FPS speed.
_Avoid_: High FPS, uncapped, 120 FPS patch

**Stereo 3D**:
The setting that shows the top screen in 3D, each Eye its own picture, through a Stereo Output. It is the only time the game draws the top screen twice per frame.
_Avoid_: 3D mode, 3D slider (for the setting), stereoscopy

**Eye**:
One of the top screen's two pictures: the left, shown on a flat screen and the only one drawn in Single View, and the right, drawn only while Stereo 3D is on.
_Avoid_: View, camera (for the picture)

**Right Eye Pass**:
A top-screen pass the game draws a second time into the right Eye, with the right camera. Single View skips each one with a hook.
_Avoid_: Stereo pass, second draw

**Single View**:
Drawing only the left Eye, with Stereo 3D off or its Depth at 0.
_Avoid_: Mono mode, 2D mode, One view

**Depth**:
How far apart the game draws the Eyes, 0 to 100, the console's 3D slider.
_Avoid_: Separation, strength, convergence

**Stereo Output**:
How the presenter shows the two Eyes: anaglyph, side by side, top and bottom (each full or half), or interlaced.
_Avoid_: 3D format, SBS mode (for the setting)

**VR Screen**:
The top screen shown in a headset through OpenXR as a floating stereo panel, the game's own camera unchanged.
_Avoid_: VR mode, head tracking

### Build

**C Override**:
Hand-written native C hook compiled into the recompilation runtime instead of into the game.
_Avoid_: Patch, hack, DLL injection

**Mod**:
Files the player puts in the game's Mods folder that replace or patch the game's own files or code. A Mod is defined by how it is installed, not by who made it: the port's own 60 FPS patch is a Mod. Unlike a C Override, a Mod is not part of the port.
_Avoid_: Patch (for an installed Mod), hack, plugin

**Load Order**:
The ranking of a game's enabled Mods; where two Mods change the same thing, the higher one wins.
_Avoid_: Priority, mod stack

**Portable Mode**:
How UprisingHack runs when a `portable.txt` sits beside its executable: settings, saves, save states, Mods, cheats and the downloaded C compiler go in UserData instead of the system's folders. The Windows zip ships the marker.
_Avoid_: Portable install, local mode

**UserData**:
The folder beside the executable that holds everything in Portable Mode.
_Avoid_: Data folder (which also means the system's folder), portable folder

**Mod List**:
The Setup Screen's list of the game's Mods, where each is enabled or disabled and given its place in the Load Order.
_Avoid_: Mod manager, mod menu

## Screens

Canonical names for the Screens a change request can name. Use the game's visible label; the family determines which subsystem owns the Screen.

| Screen | Family | Notes |
| --- | --- | --- |
| Pause | In-Game Menu | Main pause page: Resume, Retreat, Options, Remove Display |
| Retreat Dialog | In-Game Menu | Confirmation over Pause |
| Midstage Loading | In-Game Menu | The loading between an air and a land battle: Tip bar, Tip, Loading orb, Midstage Progress; no Controls |
| Control Configuration | In-Game Menu | Options page for binding controls |
| File Select | Scripted Menu | Three save books |
| Chapter Select | Scripted Menu | Chapter thumbnails and Back |
| Main Menu | Scripted Menu | Solo, StreetPass, Vault, Together, Options, AR, guide, Back |
| Options | Scripted Menu | Reached from Pause and Main Menu |
| Other | Scripted Menu | Options' Other page |
| Controls | Scripted Menu | Control Configuration, Reticle/Camera, More Controls, Back |
| Reticle/Camera | Scripted Menu | Air Battle, Land Battle, Back |
| Subtitles | Scripted Menu | Subtitle settings |
| Volume | Scripted Menu | Music, SFX, Voice, Music Gallery, Back |
| Profile | Scripted Menu | Player and Back |
| Profile Yes/No | Scripted Menu | Confirmation over Profile |
| Birthday Entry | Scripted Menu | A new file's birthday picker, after its name |
| SpotPass Dialog | Scripted Menu | Yes/No choice over Other |
| Solo Hub | Scripted Menu | Move Out, Arms Altar, Practice Range, Idol Toss, Gear, Treasure Hunt, Back |
| Arms Altar | Scripted Menu | Redeem Hearts, Fuse Weapons, Convert to Hearts, Gear, Back |
| Practice Range | Scripted Menu | Air Battle, Land Battle, Gear, Back |
| Armory — Gear | Scripted Menu | Equipment list |
| Armory — Redeem Hearts | Scripted Menu | Redeem list |
| Armory — Convert to Hearts | Scripted Menu | Convert list |
| Armory — Fuse Weapons | Scripted Menu | Fusion board |
| Armory — Powers | Scripted Menu | Power list |
| Armory — Weapons | Scripted Menu | Weapon rows |
| Armory — Categories | Scripted Menu | Category rows |
| Idol Toss | Scripted Menu | Two instances: from Solo Hub and from Vault |
| Treasure Hunt | Scripted Menu | Tile board |
| Vault | Scripted Menu | Idols, Music Gallery, Power Portrait, Offering, Idol Toss, Records, AR, Back |
| Idols | Scripted Menu | Idol List and one idol's description inside Vault; Rows, Back, AR |
| Power Portrait | Scripted Menu | The portrait of Palutena's Powers inside Vault: Message, Completion badge, Back |
| Music Gallery | Scripted Menu | Track List inside Vault (MENUID 38) |
| Records | Scripted Menu | Play statistics inside Vault: a List in sections, Back (MENUID 36) |
| Offering | Scripted Menu | Hearts offered to Palutena inside Vault: reels, OFFER, Back (MENUID 48) |
| Chapter Results | Scripted Menu | The results after a chapter, then each reward with Take (MENUID 34) |
| I'm Finished! | Scripted Menu | Shown when Pit falls: score card, hearts lost, intensity, Continue, Return to Menu, Change Gear (MENUID 51) |
| Fiend's Cauldron | Scripted Menu | Bet bar, pot, Move Out, Back |
