# Changelog

What changes for players in each release. Every pull request that changes something a player can notice adds a line under **Unreleased**, in the section that fits:

- **Added**: a new feature, option, control or supported dump.
- **Changed**: something that works differently now, or a removed option.
- **Fixed**: a bug fix.

Write the line for a player, not a developer, and end it with the pull request number, like `(#123)`. Pull requests that change nothing a player can see (CI, docs, refactors, research) don't need a line. When a release is cut, **Unreleased** becomes its version: see [docs/RELEASING.md](docs/RELEASING.md). The text under a version, from its heading to the next one, becomes that GitHub release's notes, so a short paragraph of highlights above **Added** goes at the top of the release page.

## [Unreleased]

### Changed

- **Fiend's Cauldron** brings back the animated rings, and shows the whole board at its own proportions, in the same place at every intensity, with its ghosts and chests inside the border and the corners in front. The cauldron, bar, dial and Back arrow are smaller and keep to the edges, with the hearts at top left and Move Out at bottom right, so nothing hides Pit and the ghosts. The dial now points at the exact number on the bar. The blue and red backdrop shows with the native renderer too. Releasing the dial outside a control no longer redirects the next click.
- **The Setup Screen, Settings and the pause menu now look like the game's own menus.** Setup and Settings take after the game's Options, and the menu over a game takes after the battle's Pause Screen. The art and lettering come from your own dump, and from a texture pack such as HD Glyphs when one is on. Help for what you point at shows along the foot of the screen. Until a dump is chosen they keep the plain blue look, and a Japanese dump uses a plain font.
- **Debug → Warp** selects your current chapter when you open Debug or enter another chapter. You can still choose a different destination.
- **Graphics** is now a top-level tab in Settings and the pause menu. Choose the graphics API, texture packs, native renderer and effects there. **Display** holds resolution, frame rate and screen layout.
- The native renderer's status and timings moved from **Graphics** to the **Debug** window (F7 with **Developer tools** on). Graphics still says why when the native renderer can't run.
- **Chapter Results** and **I'm Finished!** are rearranged for wide screens. The results card is at the top in the middle with the buttons along the bottom, and I'm Finished! has your stats beside the Fiend's Cauldron with the button below.
- The menu over a game no longer has a Back arrow in the lower left, as **Resume** does the same. Its hints take the whole width of the screen. The line under **Paused** with the game's name and how it runs is gone too.
- **One settings menu instead of four.** **Options** on the Main Menu and **Options** in a battle's pause now open UprisingHack's own settings, so everything is in one place and looks the same in both. The game's own settings are there too: Guide Arrow, Aim Assist, Shot Homing and Autofire under **Game**, and the Music, Voice and Sound effects volumes, Subtitles and Dialogue under **Sound and interface**. They are still kept in your save. **Profile and SpotPass** under **Game** opens the game's own pages for those. The Main Menu's music plays on behind them, and a volume is heard as you change it.
- The **Defeated!** card no longer covers the Battle Results on the top screen after a boss. The bottom screen still shows it.
- **Together** now places Far Away and Nearby side by side along the bottom, with Battle Stats in the upper right.
- The native renderer preview can now keep battle functions running in recompiled code after the USA game library is rebuilt.
- With the battle UI on the top screen, the Powers, Special Attack orb and held item now fade together with the health bar, and the hearts box with the score, as when Pit flies behind them. The Powers, orb and held item also fade out while paused and stay hidden in cutscenes. The speakers' portraits on the top screen dim too, each while Pit or the reticle is behind it. (#157)
- With the battle UI on the top screen, the pictures shown during dialogue, the "You got treasure!" box and the subtitles now dim too, each while Pit or the reticle is behind it. (#162)
- The battle UI on the top screen fades only when Pit or the reticle is right behind it. The areas now follow the UI's size and the window's shape, and the reticle counts by its ring rather than a much larger box. (#165)
- When a recompile finishes while you play, a small note at the top says so for a moment, instead of a popup you have to close. (#155)
- The Layout editor outlines what each layer shows instead of its whole box, and you pick, drag, resize, align and snap layers by that. Only the selected layer and the one under the pointer are bright and named. (#149)

### Added

- The settings have **one cursor**: what the mouse points at or what the controller is on, whichever moved last, and the controller goes on from where the mouse was. The open page's tab is dark, so it no longer looks pointed at too, and the battle's Pause no longer shows through its Options.
- A controller's **right stick** scrolls the settings, and the lists and windows opened from them. The further it leans, the faster it goes.
- **Menu sounds**: UprisingHack's menus play the game's own sounds for moving around, confirming, going back and changing a setting, from your dump. They follow the game's Sound effects volume.
- **UprisingHack Menu** under Controller → Screens: choose the controller button that opens and closes the menu over a game. It replaces Select + Start, which still works while no button is set. Home always opens the menu too.
- **Vehicle Ability** and **Exit Vehicle** can share a button or key with Dodge, Use Power, Previous Power or Next Power, such as A for both Dodge and Vehicle Ability. In a vehicle the button does the vehicle's action, and on foot the other one.
- **Graphics quality** offers Low, Steam Deck, Medium and High with the native renderer. Open **Advanced graphics** to fine-tune individual settings.
- **Setup asks which languages to play with**: after you choose your dump, turn on German, Italian or Japanese, choose the dump each comes from, and pick the languages to read and hear. They are copied while the game recompiles.
- **Resolution** goes up to 9x, which fills a 4K window.
- **Mouse acceleration** lets fast swipes turn farther in Air and Land Battles. Enable it under Keyboard and Mouse → Aim or RecompLauncher → Controls. It defaults to off.
- **Modern aiming** (under Settings, in the Aim section of each device): in Land Battles, hides the reticle until **Take Aim (hold)** (default LT on controller) is held, pulls the neutral camera further out, smoothly zooms in while aiming, keeps **Attack** (default RT) ready to fire or melee, and adds optional RDR2-style **Controller aim assist** (snap-on when pressing Take Aim plus gentle tracking and stick friction while aiming with a controller).
- **RecompLauncher** now offers Walk Speed, Flick to Dash, Idol View orbit sensitivity and horizontal and vertical inversion for mouse, stick and gyro.
- **Mod settings** let you configure supported Mods from Setup or while paused. Mods can offer toggles, sliders, choices and optional texture packs.
- **Item and enemy markers** can be shown at normal size, halved or hidden under Display.
- **Native renderer** in Graphics, off by default: shows the port's own unfinished renderer in battles of the USA version, and the usual picture wherever it can't draw one. Its **Antialiasing** setting smooths the outlines of models, leaves and feathers (4x by default). Its **Shadows** setting adds sun shadows that follow each scene's own light, in place of the game's round ones (Off, or 1024 to 8192, 2048 by default). The HUD and its text stay sharp at high resolutions.
- **HDR** under the native renderer in Graphics, off by default: on a display with HDR turned on, the sun, sky, shots and explosions shine brighter than white, while menus, the HUD and subtitles keep their usual look. Sliders set the display's peak, the brightness of white and of the HUD, and a boost for highlights. Needs Vulkan.
- **Upscaling (FSR 3.1)** under the native renderer in Graphics, off by default: draws battles at a smaller size and builds the full picture out of several of them, so high resolutions take less of the graphics card's time and distant detail sparkles less. Quality, Balanced and Performance draw ever smaller. Antialiasing is skipped in battles meanwhile, as it adds nothing visible. The HUD, text and menus stay as sharp as before.
- **Native only** under the native renderer in Graphics, on by default: the emulator stops drawing once both screens are native. A picture that can't be drawn leaves the last one up for up to half a second, and the log says why.
- The native renderer draws File Select and Profile, and no longer hands a picture to the emulator when a stage's models have just loaded.
- The native renderer's ray-traced shadows take much less of the graphics card's time at 2x resolution and above, most of all with large enemies on screen.
- The native renderer's **Motion blur** also works while the bottom screen is shown.
- **Native only** no longer freezes or switches back to the emulator in File Select, the main menu, the Idols menu, the AR viewer, Music Gallery and Practice Range.
- **Idols menu enhancements**: the native renderer's ray-traced shadows, ray-traced reflections, shadow maps, ambient occlusion, and post-processing effects now apply to 3D Idols while keeping the info card, buttons, and text sharp; the Idol and floor shadow viewport now spans the full screen so large or zoomed-in Idols are never cropped while keeping their placement unchanged.
- **Manage saves** on the Setup Screen: preview, import (folder, individual files, or ZIP archive), export, and restore save backups automatically created before replacement, with writes blocked while a game is running.
- **Import** on the Mod List (picker or drag-and-drop for folders and ZIP archives): previews detected Mod roots, duplicate names, conflicts, and restart requirements, and reloads textures-only Mods immediately when the game is running.
- **Add languages from another dump** (Settings Window → Game): the USA game and the Undub can play in German and Italian from your own European dump, and in Japanese from your own Japanese one, subtitles included, keeping their saves.
- **Japanese voices** (Settings Window → Game → Voice language): the USA game can play with the Japanese voices from your own Japanese dump and text in any language, with the subtitles in time with the voices. **Add languages from another dump** copies them; add the dump again if you added Japanese before.
- **Voice language** on the Settings Window (Game), beside **Subtitles and menus**: install and select an optional local voice pack overlay for USA and European games without replacing saves or text language, while preserving the Undub boot path.
- **Check for updates** in Settings → Sound and interface: see whether a newer Stable or Nightly release is out, with its release notes and download link. You install it yourself. Copies installed by RecompLauncher are updated by the launcher.
- **Together** single-screen layout: Far Away, Nearby, Gear, Show/Hide Stats, and Back now draw and respond on the top screen alongside the Together artwork and stats card at 5:3, 16:9, and 21:9.
- **Multiplayer stability**: opening the Settings Window or Frontend Menu no longer pauses connected local-wireless sessions, abrupt peer disconnects are pruned cleanly, and pause, fast-forward, and save states are disabled while connected.
- In the Layout editor, the top picture of every button on Options, Other, Controls, Reticle/Camera, Volume, Profile, Arms Altar, Armory — Gear, Practice Range and the Vault is its own layer, to move, resize or hide apart from the others. So are the page title and its gears on the Options pages, the titles on Arms Altar and Practice Range, and the book on Profile. Saved layouts look as they did. (#158)
- In the Layout editor, the top screen's art comes apart into its pieces on Together (background art, fighters, title, and every bar, icon, label and number of the Stats card), Main Menu, Redeem Hearts, Convert to Hearts, Fuse Weapons, Powers, Weapons, Categories, Treasure Hunt, Idol Toss, Music Gallery, Offering, Records, I'm Finished!, Profile Yes/No and Birthday Entry. Move, resize or hide each on its own. Saved layouts look as they did. (#159)
- In the Layout editor, Together's layers are sorted into folders: Buttons, Battle Stats, Tallies, one per button picture, Page title and Background. Open one with its arrow, or click its name to pick everything in it. (#161)
- In the Layout editor, the layers of every other menu are sorted into folders too: Buttons, List, Dialog, one per card, one per button picture, Page title and Background. Pause, Retreat Dialog, Midstage Loading and the Fiend's Cauldron can now hold folders. A menu whose folders you changed and saved keeps yours. (#163)
- Drag a corner in the Layout editor with Shift to change proportions, Ctrl to resize from the center, or both together.
- The Layout editor can show and adjust text clipping separately from a Layer's size and restore the original text proportions.
- **Card read speed** under Game → Emulation: Fast and Instant shorten loading. It defaults to Console, the original timing.

### Fixed

- **Remove Display** on the battle's Pause Screen sits right in the bottom right corner.
- The orange warnings of attacks from out of view stay on the edge of the screen in 4:3. On wide screens they no longer slide sideways when several show at once.
- The Powers on the top screen no longer disappear when Pit's health bar shatters in a Crisis, and they sit a little lower, so a Power's name no longer covers the health bar while you cycle through them.
- The picture no longer freezes for half a second when Magnus finishes his combo with the **Native renderer** and **Native only** on.
- The tapestry over the doorway stays visible at higher resolutions, including with ambient occlusion enabled.
- Ray-traced shadows in the native renderer no longer have thin lines across them.
- Fixed Pit’s mouth splitting and his face flashing white during dialogue in High Refresh Mode on the USA build.
- The bars in the battle Pause menu have their full light-to-dark shading again; they were drawn too pale.
- Medusa's head shows behind the title again when **Solo** is selected on the Main Menu.
- On Linux, controllers connected or reconnected after launch are now detected without restarting the game.
- With **Walk by default** on, holding **Run (hold)** while moving in a Land Battle now dashes into a sprint whether pressed before or after the movement keys (even with **Flick to Dash** off), and letting go returns Pit to walking; Air Battles keep full movement speed instead of walking, and pressing **Run (hold)** in either key order dashes.
- **Controls** shows a scrollbar beside long lists and draws two-line hints once. Control Configuration opens the PC bindings for the last input device used. Closing the window returns to Controls.
- In Japanese, menus no longer show a strip of cut-off furigana above the hint at the bottom of the screen.
- The game no longer runs too fast above 240 updates a second, as it did with Every refresh on displays faster than 240 Hz and with Uncapped in light scenes: half again as fast on a 360 Hz display. It now updates 240 times a second at most.
- Flicking the stick to dash works as easily above 100 Hz as at 60: the flick had to be more than twice as quick at 144 Hz.
- Battles and loading need less of the processor: about a fifth to a third less in most battles, and less than half for loading a chapter. The game recompiles once for it.
- The native renderer no longer freezes the game for up to half a second at the start of a battle after an update of the port or the graphics driver. It prepares its shaders when the game starts, and the usual picture shows until they are ready.
- With V-Sync, aiming and controls show on screen about two display refreshes sooner: 33 ms at 60 Hz and 14 ms at 144 Hz, where the graphics driver can tell when a picture was shown.
- The first battle after the computer starts no longer stutters while the game's recompiled code is read from the disk.
- Chapters load with shorter stutters when the game file isn't in the computer's memory yet, and new scenes start with shorter ones.
- Battle subtitles and other text the game prepares in advance stay sharp at high resolutions in the native renderer.
- Text from a save state made on another computer now uses this computer's font, so it is as sharp as the rest.
- Text in a font dumped from a 3DS has sharp edges at high resolutions in the native renderer.
- Button symbols in text are sharp at high resolutions and no longer lose their right edge.
- A texture pack's font now also shows in text that was on screen before the pack finished loading, in the native renderer.
- Portraits, icons and counters have smoother, cleaner edges at high resolutions in the native renderer.
- Texture packs and controller button prompts now show in the native renderer.
- The native renderer now uses the models’ smooth shading for ambient occlusion, shadows and ray-traced reflections, reducing triangular patches on curved surfaces.
- The native renderer's shadows and ambient occlusion now fall on see-through floors and water, not on what is below them: the checkered floor in Chapter 18 no longer shows strange boxes, and the dog has a shadow on it.
- Ray-traced shadows in the native renderer now appear under the girl in Chapter 18 and across her clothing as she moves.
- Shadows and ray-traced reflections in the native renderer no longer change direction when you turn the camera.
- With the native renderer on, an old picture no longer flashes up for a moment when it has to skip one, such as while a model loads or the scene changes, or when you load a state.
- Water and windows reflect their surroundings, as cube maps are now read in every direction: the river in Chapter 1's flight is blue, and windows in its town no longer show a pale reflection from the wrong angle.
- Subtitles and other text in the stand-in system font no longer lose the bottoms of letters like g, p and y, or the tops of accented capitals. (#164)
- On Together, the names and numbers of the Stats card stay on it when you moved, resized or hid the card in the Layout editor, instead of staying at the original place, also while the card slides in and out. (#161)
- On Together, V (or the controller button for Change View) now shows and hides your stats, as the button's prompt says. Only a click worked. (#161)
- Together's Show/Hide Stats button shows its label again, instead of only the key. (#161)
- Options, Other and Volume show the top picture of every button again. Volume, Other and Back on Options, Subtitles, SpotPass and Back on Other, and Music Gallery and Back on Volume showed none. (#158)
- The keyboard opens again at "Enter your name." when you make a new file, instead of leaving an empty bottom screen. Only nightly builds since 9 December had this bug. (#160)
- Armory — Gear shows the grid of set Powers and the Powers title again when Powers is selected. (#151)
- The Weapons card on Armory — Gear shows its whole round end and border on the top screen, instead of being sliced where the bottom screen ended. (#149)
- Together now follows mouse hover on Far Away, Nearby, Gear and Back. Moving across one button no longer selects its neighbors.
- The Armory's weapon list shows eight full rows, one more than the 3DS, instead of cutting the sixth short. Its pages, scrolling, keys and mouse all count eight, and each weapon's value shows at the right of its row. The Armory's Powers list shows full names and levels, which were cut off the same way. (#152)
- When the display or the graphics driver holds pictures back, such as a laptop on battery limited to 30 a second, the game shows fewer of them and keeps its speed instead of slowing down.
- On Windows laptops with two AMD GPUs, UprisingHack sees both and can pick the faster one.
- On Windows, the compiler for recompiling downloads and unpacks even without curl or tar, as under Wine.
- A decrypted dump whose header still says it is encrypted now opens. It plays with the interpreter for now, as it can't be recompiled yet.

## [0.6.0] - 2026-12-21

Chapter Select once again shows the chapter artwork beside your records, above the scrolling list. You can adjust more controls and HUD settings without leaving a chapter. Fresh recompiles also finish faster, and long sessions use GPU memory more efficiently.

### Added

- The 4:3 top screen shows more of the scene above and below the original picture. (#148)
- **Solo Pause → Options** now splits Controls into Behavior and Camera. Adjust Motion Control, Flick to Dash, Walk by Default and camera inversion, or use HUD and System to change icons, Show FPS, Dual Screen, Integer Scale and Mute. (#146)
- **Options → Controls** adds HUD and System beside More Controls, plus mouse, stick and gyro inversion. The new buttons and rows require a USA or European game in English. Other languages keep one More Controls list. (#147)
- **Ask to recompile at launch** lets you choose whether to see the prompt at startup. (#148)
- Enable **Developer tools** in Settings → Sound & interface and press F7 to open the Debug window. Warp to Air, Land or a boss, restore health, toggle invincibility, set hearts or choose a chapter for the Fiend's Cauldron. (#142)
- **Menu → More → Memory diagnostics** shows game and GPU memory use. Copied bug reports now include both figures. (#140)

### Changed

- A fresh recompile took under four minutes on our Windows test PC, down from about six. (#143)
- Game memory increases from 64 to 112 MiB. Older save states still load. Vulkan now reuses memory blocks, grows upload buffers as needed and releases idle render surfaces. (#140, #144)
- Clicking Controls opens the first page. Up and Down now reach Back and skip hidden settings. (#147)

### Fixed

- Menu hover and clicks keep working in 16:9 fullscreen and at other window sizes affected by rounding.
- Chapter Select shows the full difficulty name for chapters cleared at 9.0 intensity.
- Restored the Chapter Select artwork and records layout and hid the extra band and board.
- Hades appears after Continue in Chapter 25 at high refresh rates. (#148)
- A stationary mouse no longer steals the highlight from keyboard or controller navigation in Options. Dual Screen Mode shows the new Controls lists on the lower screen. (#147)
- Hidden Options has its own mouse target in Options → Other. (#148)
- Fixed garbled labels when first opening HUD settings during Solo play, along with memory mapping errors and leaks that could cause crashes. (#140)

### Android development preview

Experimental ARM64 support is in development. The Windows and Linux downloads for this release do not include an Android APK. (#148)

## [0.5.0] - 2026-12-09

Dodge, Stereo 3D, new rows in the game's own menus built with Darkshade's art, Pause Options split into categories, Azahar's compressed dumps, a RecompLauncher Language setting, a rebuilt Chapter Select top screen, and fixes for the Japanese game, Chapter 9, Chapter 18 and profile creation.

### Added

- **Dodge** in Land and Air Battles: tap Left Ctrl or the controller's south button, and rebind it under Controls → Movement. (#123)
- **Stereo 3D** can be turned on again. With it off, the game draws only one eye, which saves work every frame. Menus stay flat, and battle overlays show in both eyes. (#115, #134)
- New rows in the game's own menus, built with Darkshade's art and permission: **Motion Control** (gyro), **Show FPS**, and toggles for each part of the battle display (**Health**, **Score**, **Battery**, **View**, **Autosave**, **Portraits**, **Special Orb** and **Powers**; Battery defaults off). (#121)
- Solo Pause → Options opens to categories: Volume, Accessibility, Commentary, Controls and HUD. HUD has a **Hearts** row. (#127, #132)
- **Wi-Fi** icon toggle under Settings → Display → Battle display, plus Darkshade v406's timing updates for High Refresh Mode (weapon, item and enemy timings, audio Doppler, idol viewer). (#131)
- Azahar's compressed dumps (`.zcci`, `.zcxi`, `.zcia`) are accepted. (#101)
- RecompLauncher has a Language setting and asks for a USA, European or Japanese dump. (#99)
- If the data folder has a `logs` folder, the logs are written there. (#135)
- The Layout editor can preview other window widths (5:3, 16:9, 21:9, 32:9), check a menu at every width, and has an inspector, smart guides and align/distribute. (#112)

### Changed

- Subtitles follow the game's own Subtitles option (Options → Other), so the separate PC Subtitles checkbox is gone. (#105)
- Accented and Japanese letters are sharper in the stand-in font. (#103)
- On Windows, the Setup Screen finds a compiler faster and offers LLVM-MinGW when only GCC or an old Zig is installed. (#100, #102)

### Fixed

- **Chapter Select**: a new top-screen layout: "Chapter N" beside the chapter name, the picture beside its records above the chapter row, and no grey card cropping the background. Each part is a layer you can move in the Layout editor. (#137)
- The Japanese game now runs on its recompiled code instead of falling back to the interpreter. (#104)
- The crosshair and mouse aim no longer disappear when a background recompile finishes during a stage. (#110)
- Chapter 18: the camera turns again while playing as the girl, the dog or Magnus. (#124)
- Fixed the white screen after Chapter 9, and widened the credits backdrop to fill wide windows. (#125)
- Creating a profile no longer freezes on "Select a Mii", the new-file notices are skipped, and Delete Save on File Select works with a keyboard. (#128)
- Special Orb and Powers stay hidden when turned off in single-screen mode, and the hearts panel no longer shows during chapter intros. (#127)
- Fixed Together post-match idol-award stability when idol data is not ready yet. (#131)

## [0.4.0] - 2026-12-03

European and Japanese games, much faster recompiles, more settings in RecompLauncher, a cleaner first start and new keyboard keys. See the [release notes](https://github.com/patricksmill/UprisingHack/releases/tag/v0.4.0).

## [0.3.1] - 2026-12-02

Screen layouts, Dual Screen Mode, compiler fixes, and booting while recompiling. See the [release notes](https://github.com/patricksmill/UprisingHack/releases/tag/v0.3.1).

## [0.3.0] - 2026-12-01

High Refresh Mode, Undub support and Portable Mode. See the [release notes](https://github.com/patricksmill/UprisingHack/releases/tag/v0.3.0).

## [0.2.0] - 2026-11-30

See the [release notes](https://github.com/patricksmill/UprisingHack/releases/tag/v0.2.0).

## [0.1.1]

See the [release notes](https://github.com/patricksmill/UprisingHack/releases/tag/v0.1.1).

## [0.1.0]

The first release. See the [release notes](https://github.com/patricksmill/UprisingHack/releases/tag/v0.1.0).

[Unreleased]: https://github.com/patricksmill/UprisingHack/compare/v0.6.0...HEAD
[0.6.0]: https://github.com/patricksmill/UprisingHack/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/patricksmill/UprisingHack/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/patricksmill/UprisingHack/compare/v0.3.1...v0.4.0
[0.3.1]: https://github.com/patricksmill/UprisingHack/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/patricksmill/UprisingHack/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/patricksmill/UprisingHack/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/patricksmill/UprisingHack/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/patricksmill/UprisingHack/releases/tag/v0.1.0
