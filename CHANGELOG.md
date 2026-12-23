# Changelog

What changes for players in each release. Every pull request that changes something a player can notice adds a line under **Unreleased**, in the section that fits:

- **Added**: a new feature, option, control or supported dump.
- **Changed**: something that works differently now, or a removed option.
- **Fixed**: a bug fix.

Write the line for a player, not a developer, and end it with the pull request number, like `(#123)`. Pull requests that change nothing a player can see (CI, docs, refactors, research) don't need a line. When a release is cut, **Unreleased** becomes its version: see [docs/RELEASING.md](docs/RELEASING.md). The text under a version, from its heading to the next one, becomes that GitHub release's notes, so a short paragraph of highlights above **Added** goes at the top of the release page.

## [Unreleased]

### Added

- **Manage saves** on the Setup Screen: preview, import (folder, individual files, or ZIP archive), export, and restore save backups automatically created before replacement, with writes blocked while a game is running.
- **Import** on the Mod List (picker or drag-and-drop for folders and ZIP archives): previews detected Mod roots, duplicate names, conflicts, and restart requirements, and reloads textures-only Mods immediately when the game is running.
- **Voice language** on the Settings Window (Sound & interface): install and select an optional local voice pack overlay for USA and European games without replacing saves or text language, while preserving the Undub boot path.
- **Check for updates** on the Settings Window (Sound & interface): discover Stable or Nightly releases with release notes, SHA-256 and signature-gated installation, rollback, and automatic launcher-managed detection.
- **Together** single-screen layout: Far Away, Nearby, Gear, Show/Hide Stats, and Back now draw and respond on the top screen alongside the Together artwork and stats card at 5:3, 16:9, and 21:9.
- **Multiplayer stability**: opening the Settings Window or Frontend Menu no longer pauses connected local-wireless sessions, abrupt peer disconnects are pruned cleanly, and pause, fast-forward, and save states are disabled while connected.
- More settings in Solo **Pause → Options**, changed with Left and Right (hold to keep going), A or a click (the left arrow steps back, the value or right arrow forward): a new **Controls → Aim** page has the mouse, stick and gyro sensitivities and the dead zone; **Behavior** has Walk Speed; **Camera** has Field of View and Camera Distance; **HUD** has HUD Scale and Portrait Scale; **System** has Screen Layout, Filter and Frame Rate. Each works at once and is saved. (#156)
- **Bindings** in Solo **Pause → Options → Controls**: see the controller button for each battle action and change it in the game. Pick a row, then press the new button; an action that already had it takes the old one. The buttons that work the menus don't change. (#154)
- In the Layout editor, the top picture of every button on Options, Other, Controls, Reticle/Camera, Volume, Profile, Arms Altar, Armory — Gear, Practice Range and the Vault is its own layer, to move, resize or hide apart from the others. So are the page title and its gears on the Options pages, the titles on Arms Altar and Practice Range, and the book on Profile. Saved layouts look as they did. (#158)
- In the Layout editor, the top screen's art comes apart into its pieces on Together (background art, fighters, title, and every bar, icon, label and number of the Stats card), Main Menu, Redeem Hearts, Convert to Hearts, Fuse Weapons, Powers, Weapons, Categories, Treasure Hunt, Idol Toss, Music Gallery, Offering, Records, I'm Finished!, Profile Yes/No and Birthday Entry. Move, resize or hide each on its own. Saved layouts look as they did. (#159)
- In the Layout editor, Together's layers are sorted into folders: Buttons, Battle Stats, Tallies, one per button picture, Page title and Background. Open one with its arrow, or click its name to pick everything in it. (#161)
- In the Layout editor, the layers of every other menu are sorted into folders too: Buttons, List, Dialog, one per card, one per button picture, Page title and Background. Pause, Retreat Dialog, Midstage Loading and the Fiend's Cauldron can now hold folders. A menu whose folders you changed and saved keeps yours. (#163)
- In the Layout editor, the Options pages' top-screen art (backdrop lines, wash, big gear, thorns and leaves, and the button pictures on Options, Other, Controls, Reticle/Camera, Volume, Profile and SpotPass Dialog) comes apart into its individual pieces, each in its own folder. Saved layouts look as they did.
- In the Layout editor, the top-screen art of Solo Hub, Arms Altar, Practice Range, the Vault and Armory — Gear comes apart into its individual pieces (hall ceiling, torches, glows and light shafts; ink frame vines and leaves; button picture pieces; Vault backdrop ornaments and title; Gear ornaments and Powers grid backing/board). Saved layouts look as they did.
- In the Layout editor, File Select's Player information Board words (play time, player name, completion and current chapter) and Power Portrait's frame (four border sides and the green board inside) come apart into their individual pieces. Saved layouts look as they did.
- In the Layout editor, the Fiend's Cauldron's top picture comes apart into its parchment paper, ornate border/shading and intensity mural (ghosts and chests), each movable, resizable and hideable on its own. Saved layouts look as they did.
- In the Layout editor, Chapter Results' top screen comes apart into its paper background, side ornaments, weapon picture, online results board models and reward name bar words (kind, name and value, following the name bar). Saved layouts look as they did.
- Drag a corner in the Layout editor with Shift to change proportions, Ctrl to resize from the center, or both together.

- The Layout editor can show and adjust text clipping separately from a Layer's size and restore the original text proportions.
- The 4:3 top screen extends the view above and below the original picture. Chapter Select again shows artwork beside the records above the scrolling list.

- The experimental Android ARM64 app can import and check decrypted USA, European, Japanese and homuhomu Undub game files. Gameplay is still in development.
- Private Android builds can run recompiled code for the exact dump used to build them.
- Android previews play stereo game audio and remember the Game sound setting.
- Android adds gamepad support, touch controls, optional phone gyro aiming and saved button and stick settings.
- Android follows phone rotation during play and shows both panels side by side in landscape when both are enabled.
- Android skips hidden panel transfers, avoids repeated Vulkan surface rebuilds after rotation and adds a performance overlay and 1× to 3× rendering options.
- Vulkan 3D now supports GPUs without hardware depth clamping. Android shows why it switched to software 3D.
- A separate Android ARM64 test build can load Mesa Turnip for Adreno devices without changing the system driver.
- Android adds widescreen choices, the PC single-screen menu layout, variable frame rates up to 120 FPS and a vertical gyro inversion switch that defaults on.
- Android automatically sends the top screen to a connected presentation display. On one display, choose the single-screen layout or stack both screens.
- Android draws the game's system text in the bundled M PLUS 1p font, closer to the console's, with the phone's own font for rarer kanji.
- Android can display both screens directly through Vulkan. Vulkan 1.3 devices without push descriptors can also use the 3D renderer. Sound and controls are still pending.

- **Debug window** for testing, on F7 once **Developer tools** is on in Settings → Sound & interface: warp to any part of any chapter (Air, Land, boss), invincibility, full health and setting hearts. It also lets the Fiend's Cauldron start any chapter. (#142)
- More settings in Solo **Pause → Options**: Controls splits into **Behavior** (Motion Control, Flick to Dash, Walk by Default) and **Camera** (Reticle/Camera and mouse, stick and gyro inversion); HUD has Wi-Fi Icon, Autosave Icon and Show FPS; a new **System** page has Dual Screen, Integer Scale and Mute. Behavior and Camera slide in and out like Controls. (#146)
- **Memory diagnostics** overlay under Menu → More showing live game memory and GPU memory usage; bug reports copied with **Copy info for a report** now include memory and VRAM summaries. (#140)

- In **Options → Controls**, Up and Down now include Back and skip hidden settings.
- **HUD and System in Options → Controls**: two new buttons beside More Controls, each opening its own list. HUD has the battle displays, Wi-Fi Icon, Autosave Display and Show FPS; System has Dual Screen, Integer Scale and Mute. More Controls now also has Flick to Dash, Walk by Default and inversion for the mouse, stick and gyro. The buttons and the new rows need a USA or European game in English; other languages keep one More Controls list.

### Changed

- With the battle UI on the top screen, the Powers, Special Attack orb and held item now fade together with the health bar, and the hearts box with the score, as when Pit flies behind them. The Powers, orb and held item also fade out while paused and stay hidden in cutscenes. The speakers' portraits on the top screen dim too, each while Pit or his target is behind it. (#157)
- When a recompile finishes while you play, a small note at the top says so for a moment, instead of a popup you have to close. (#155)
- The Layout editor outlines what each layer shows instead of its whole box, and you pick, drag, resize, align and snap layers by that. Only the selected layer and the one under the pointer are bright and named. (#149)
- Clicking **Controls** in Options with the mouse opens its first page, as a controller does, instead of going straight to More Controls.
- **Faster recompiles**: Kid Icarus: Uprising now optimizes its hot functions at `-O1` and compiles the rest at `-O0` with parallel codegen, cutting a fresh recompile from about 6 minutes to under 4 on Windows (even in low-power mode).
- **Expanded game memory headroom**: Kid Icarus: Uprising now boots with 112 MiB of application memory (+48 MiB over retail), giving Options screens, chapter transitions, and high-resolution GPU command lists plenty of room without hitting out-of-memory limits. (#140)
- **Pooled Vulkan GPU memory**: the Vulkan renderer now pools GPU memory blocks and evicts idle render surfaces automatically, preventing VRAM growth during long play sessions and allowing many more HD texture-pack replacements. (#140)
- Save states now record the expanded memory layout while continuing to load older save states cleanly. (#140)

### Fixed

- On Together, the names and numbers of the Stats card stay on it when you moved, resized or hid the card in the Layout editor, instead of staying at the original place. (#161)
- On Together, V (or the controller button for Change View) now shows and hides your stats, as the button's prompt says. Only a click worked. (#161)
- Together's Show/Hide Stats button shows its label again, instead of only the key. (#161)
- Options, Other and Volume show the top picture of every button again. Volume, Other and Back on Options, Subtitles, SpotPass and Back on Other, and Music Gallery and Back on Volume showed none. (#158)
- The keyboard opens again at "Enter your name." when you make a new file, instead of leaving an empty bottom screen. Only nightly builds since 9 December had this bug. (#160)
- Armory — Gear shows the grid of set Powers and the Powers title again when Powers is selected. (#151)
- The Weapons card on Armory — Gear shows its whole round end and border on the top screen, instead of being sliced where the bottom screen ended. (#149)
- Together now follows mouse hover on Far Away, Nearby, Gear and Back. Moving across one button no longer selects its neighbors.

- Chapter Select shows the full difficulty name for a chapter cleared at 9.0 intensity.
- The Armory's weapon list shows eight full rows, one more than the 3DS, instead of cutting the sixth short. Its pages, scrolling, keys and mouse all count eight, and each weapon's value shows at the right of its row. The Armory's Powers list shows full names and levels, which were cut off the same way. (#152)

- Menu hover and clicks now work at 16:9 fullscreen and other window sizes affected by rounding.
- Hidden Options now has its own button placement and mouse target in Options > Other.

- Hades now appears after Continue in Chapter 25 at high refresh rates.
- A stationary mouse no longer pulls the highlight away from keyboard or controller navigation in Options.

- Dual Screen Mode now shows the new **Options → Controls** buttons and scrolling settings lists on the lower screen.

- Fixed garbled row labels in Solo Pause → Options / HUD on the first visit when opening a sub-page overwrote custom title boxes in the native font atlas. (#140)
- Fixed emulator memory-mapping edge cases and shared-memory leaks that could cause crashes or gradual memory exhaustion over long sessions. (#140)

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

[Unreleased]: https://github.com/patricksmill/UprisingHack/compare/v0.5.0...HEAD
[0.5.0]: https://github.com/patricksmill/UprisingHack/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/patricksmill/UprisingHack/compare/v0.3.1...v0.4.0
[0.3.1]: https://github.com/patricksmill/UprisingHack/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/patricksmill/UprisingHack/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/patricksmill/UprisingHack/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/patricksmill/UprisingHack/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/patricksmill/UprisingHack/releases/tag/v0.1.0
