# Changelog

What changes for players in each release. Every pull request that changes something a player can notice adds a line under **Unreleased**, in the section that fits:

- **Added**: a new feature, option, control or supported dump.
- **Changed**: something that works differently now, or a removed option.
- **Fixed**: a bug fix.

Write the line for a player, not a developer, and end it with the pull request number, like `(#123)`. Pull requests that change nothing a player can see (CI, docs, refactors, research) don't need a line. When a release is cut, **Unreleased** becomes its version: see [docs/RELEASING.md](docs/RELEASING.md). The text under a version, from its heading to the next one, becomes that GitHub release's notes, so a short paragraph of highlights above **Added** goes at the top of the release page.

## [Unreleased]

### Added

- **Debug window** for testing, on F7 once **Developer tools** is on in Settings → Sound & interface: warp to any part of any chapter (Air, Land, boss), invincibility, full health and setting hearts. It also lets the Fiend's Cauldron start any chapter. (#142)
- **Memory diagnostics** overlay under Menu → More showing live game memory and GPU memory usage; bug reports copied with **Copy info for a report** now include memory and VRAM summaries. (#140)

### Changed

- **Faster recompiles**: Kid Icarus: Uprising now optimizes its hot functions at `-O1` and compiles the rest at `-O0` with parallel codegen, cutting a fresh recompile from about 6 minutes to under 4 on Windows (even in low-power mode).
- **Expanded game memory headroom**: Kid Icarus: Uprising now boots with 112 MiB of application memory (+48 MiB over retail), giving Options screens, chapter transitions, and high-resolution GPU command lists plenty of room without hitting out-of-memory limits. (#140)
- **Pooled Vulkan GPU memory**: the Vulkan renderer now pools GPU memory blocks and evicts idle render surfaces automatically, preventing VRAM growth during long play sessions and allowing many more HD texture-pack replacements. (#140)
- Save states now record the expanded memory layout while continuing to load older save states cleanly. (#140)

### Fixed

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
