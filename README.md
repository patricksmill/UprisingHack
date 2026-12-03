
<div align="center">

# Kid Icarus: Uprising — PC

A PC port of Kid Icarus: Uprising with mouse aim and a single-screen layout. Work in progress.

<a href="https://recomplauncher.com"><picture><source media="(prefers-color-scheme: dark)" srcset="https://recomplauncher.com/assets/press/launcher/badge-light.svg"><img src="https://recomplauncher.com/assets/press/launcher/badge-dark.svg" alt="Get it on RecompLauncher" height="48"></picture></a>

<img src="docs/images/hero.webp" alt="Air battle with mouse aim, with the HUD and dialogue on one screen" width="900">

</div>

## Download

Get [**v0.3.1**](https://github.com/patricksmill/UprisingHack/releases/tag/v0.3.1), the latest release, for Windows or Linux. For the newest changes, the [nightly release](https://github.com/patricksmill/UprisingHack/releases/tag/nightly) is rebuilt from `main` each day, but it may be broken.

You need your own **decrypted** dump of Kid Icarus: Uprising (USA, 0004000000030100, Europe, 0004000000030200, or Japan, 0004000000030000). No game data is included. The homuhomu Undub (0004000000854200) runs the USA game's code and works too; its Mods go in `mods/0004000000854200/`.

The European and Japanese games have mouse aim, the moved HUD and menus, High Refresh Mode and the screen layouts as the USA game does: the port's hooks reach their code through a table of each one's addresses (`kiu/scripts/region_map.py`). The European game's language follows **Language** in Settings (English, French, German, Italian or Spanish), and its Mods go in `mods/0004000000030200/`.

The Japanese game is always in Japanese, and its Mods go in `mods/0004000000030000/`. Code Mods made for the USA game's addresses fit neither of them.

1. Unzip the archive and run `UprisingHack.exe` (Linux: `./UprisingHack`, which needs `libasound2`).
2. Drop your dump on the window, or press **Choose your dump…**. UprisingHack remembers where it is, so leave it there; its update can sit next to it.
3. UprisingHack recompiles the game and starts it when it's done. On Windows it offers to download LLVM-MinGW Clang for this step. Recompile time depends on your computer.
4. From then on, `UprisingHack.exe` starts the game straight away. After an update that changes the recompiled code, it still starts the game on the code it has and recompiles in the background, switching the game to the new code when that's done. Only if the old code can't run on the new version does it recompile first. Press **Esc** or **F12** (or **Home**, or **Select + Start** together, on a controller) to open the UprisingHack menu over the game, and **Back to setup** on the Paused tab for the setup screen. In a battle, **Enter** opens the game's own pause menu, and **Backspace** goes back in its menus.

With [RecompLauncher](https://recomplauncher.com), Easy Setup asks for your dump and recompiles the game once per release, so Play goes straight into the recompiled game. From a terminal, `UprisingHack --recompile <dump>` does the same without a window.

On Windows the zip is portable: settings, saves, save states, mods, the downloaded C compiler, the recompiled game and the shader cache all go in a `UserData` folder next to `UprisingHack.exe`, so moving the folder moves them. Delete `portable.txt` to use `%APPDATA%\UprisingHack\` instead. If the folder can't be written to, UprisingHack uses `%APPDATA%` on its own. Coming from v0.1.0, which kept everything in `%APPDATA%\UprisingHack\`? On its first start the portable copy offers to move your saves, save states, settings, mods, cheats and recompiled game into `UserData`, and to delete the old folders afterwards if you tick the box. Press **Start fresh** to leave them be, or delete `portable.txt` to keep using `%APPDATA%`. Started from [RecompLauncher](https://recomplauncher.com), all of it goes in the folder the launcher keeps with the game (`RECOMPLAUNCHER_DATA`) instead.

To build from source instead, see [docs/BUILDING.md](docs/BUILDING.md).

Found a bug or want a change? [Open an issue](https://github.com/patricksmill/UprisingHack/issues/new/choose). To help out, see [CONTRIBUTING.md](CONTRIBUTING.md).

## Features

- Mouse aim: an absolute reticle in air battles and mouse-look on the ground.
- Rebindable keyboard, mouse and controller input: the right stick aims, and so can a controller's gyro ([see below](#stick-and-gyro-aim)).
- Menus work with the mouse, using the game's own cursor and confirm logic.
- The battle HUD, dialogue, pause menu and scripted menus are moved from the bottom screen onto the main view.
- Widescreen. 16:9 is recommended for menus; ultrawide works in battle.
- High Refresh Mode: 60 FPS by default, and the display's own rate on 120 Hz, 144 Hz and VRR screens ([see below](#high-refresh-mode)).

<table>
  <tr>
    <td><img src="docs/images/air-battle.webp" alt="Air battle dialogue" width="440"></td>
    <td><img src="docs/images/palace.webp" alt="Palace menu" width="440"></td>
  </tr>
  <tr>
    <td><img src="docs/images/chapter-select.webp" alt="Chapter select" width="440"></td>
    <td><img src="docs/images/menus.png" alt="Single-screen menus" width="440"></td>
  </tr>
  <tr>
    <td><img src="docs/images/weapon-viewer.png" alt="Weapon viewer" width="440"></td>
    <td><img src="docs/images/ground-battle.webp" alt="Ground battle dialogue" width="440"></td>
  </tr>
</table>

### Original layout

To play with both screens, as on the 3DS, turn on **Dual screen mode** under **Settings**, **Display**, **Screens**. The menus, pause menu, Fiend's Cauldron, hearts and narration stay on the bottom screen, where the mouse touches them, and the top screen stays as wide as before. It switches the window to the top screen over the bottom one; **Screens** picks another arrangement, and turning the mode off goes back to the top screen alone.

To leave only some parts below, set any of these environment variables to `0`:

| Variable | Part |
| --- | --- |
| `ZAKURO_MENUS_TOP` | Scripted menus |
| `ZAKURO_NARRATION_TOP` | Dialogue and narration |
| `ZAKURO_PAUSE_TOP` | Pause menu |
| `ZAKURO_CAULDRON_TOP` | Fiend's Cauldron |
| `ZAKURO_MIRROR_BOTTOM` | Bottom-screen mirroring |
| `ZAKURO_MENU_HOVER` | Mouse hover in menus |

### High Refresh Mode

The game runs at 60 FPS, and on a faster display it updates once per refresh, at the right speed: 120 Hz, 144 Hz and VRR all work. The port applies the 60 FPS patch by itself when the game starts, so the 60 FPS Mod isn't needed (an installed one still works). Under **Settings**, **Display**, **Frame rate** picks every refresh, every 2nd or 3rd, a cap from 90 to 240 fps, or Uncapped; **Presentation** picks how frames reach the screen. A game whose code the patch doesn't match, such as another region or a code mod, keeps the console's own timing ([ADR 0016](docs/adr/0016-high-refresh-mode-by-a-variable-step-on-by-default.md)).

### Stick and gyro aim

A controller's right stick aims in battle: in the air it moves the reticle, on the ground it turns the camera. Air and Land Battle each have their own stick sensitivity under the controller's Aim settings, with the dead zone and inversion.

Gyro aim adds a controller's gyroscope (DualShock 4, DualSense, Switch Pro and Joy-Con), off by default. Set it to **Always on** or **Hold to aim** (ZL / L2 by default), and press **Calibrate** with the controller lying still. It also recalibrates by itself whenever the controller is held still for a moment, so the aim doesn't creep. Gyro aim hasn't been checked on every controller yet; if it turns the wrong way, use the invert boxes and [open an issue](https://github.com/patricksmill/UprisingHack/issues/new/choose).

Both are built in, so Darkshade's C-Stick & Gyro Patch isn't needed. If you installed it, see [Coming from the C-Stick & Gyro Patch](#coming-from-the-c-stick--gyro-patch).

### Mods

The port loads Mods made for a 3DS, laid out the way Luma3DS and Citra take them. A game's Mods go in its mods folder, `mods/0004000000030100/` inside UprisingHack's data folder (`UserData` next to `UprisingHack.exe` with the Windows zip, `%APPDATA%\UprisingHack\` on Windows without `portable.txt`, `~/.local/share/UprisingHack/` on Linux, or the launcher's folder from RecompLauncher). Put each Mod in a folder of its own there:

| In a Mod's folder | What it does |
| --- | --- |
| `romfs/` | Files that replace the game's, or add to them |
| `romfs_ext/` | `.ips` or `.bps` patches for the game's files, and `.stub` files that remove the file they're named after |
| `code.bin`, `code.ips`, `code.bps` (or under `exefs/`) | The game's code, or patches to it, with `exheader.bin` when the code grows |
| `textures/` | A texture pack made for Citra or Azahar |
| `dynamic_input_textures/` | Dynamic Input Textures configs and pictures |

The **Mods** button on the setup screen opens the Mod List. Switch each Mod on or off there, and move it up or down. Where two Mods replace the same file or texture, or both bring a `code.bin`, the higher one wins, and the list names the files they both replace. Patches stack: every enabled Mod's patches apply, the lowest Mod's first. Files left loose in the mods folder still load, as the Mod "(loose files)" at the bottom. The Mod List keeps its order in `mods.toml` in the mods folder.

Changes take effect the next time the game starts. A Mod that changes the game's code needs the game recompiled, and the Mod List offers that when the code Mods change. Cheats stay in the `cheats/` folder, in Citra's format.

#### Upgrading from 0.1.1 or earlier

Before, a game took one Mod, its files put straight in `mods/0004000000030100/`. Those installs keep working: the files show up in the Mod List as "(loose files)". To name and order them like other Mods:

1. Open the Mod List with the **Mods** button.
2. Under the list, check the suggested name ("60 FPS" for the 60 FPS patch's `code.ips`, "C-Stick & Gyro Patch" for that patch) and press **Move into its own Mod**.

Or by hand: make a folder in the mods folder, such as `60 FPS`, and move `code.ips`, `code.bin`, `exheader.bin`, `exefs/`, `romfs/`, `romfs_ext/`, `textures/` and `dynamic_input_textures/` into it. Moving a Mod doesn't change the game's code, so there's no need to recompile. If both the 60 FPS patch and the C-Stick & Gyro Patch were in the folder together, move them into two Mods.

#### Coming from the C-Stick & Gyro Patch

Stick and gyro aim are built in, and the patch now gets in the way: it replaces the game's whole `code.bin`, so code patches such as 60 FPS stop working while it's on. To take it out:

1. Open the Mod List with the **Mods** button. If the patch's files are still "(loose files)", move them into their own Mod first (above), and the 60 FPS patch into another.
2. Switch the C-Stick & Gyro Patch off, or delete its folder. Its `romfs/` artwork goes with it: the control pictures it draws were for the patch's presets.
3. Recompile when the Mod List offers it. Turning a code Mod off changes the game's code.
4. Set up aiming under the controller's Aim settings ([Stick and gyro aim](#stick-and-gyro-aim)). The patch's control presets don't apply any more.

Save states made while the patch was on may not load once it's off: load your game from its save book instead.

## How it works

The game's ARM code is recompiled ahead of time into native code by [3dsrecomp](https://github.com/patricksmill/3dsrecomp), and runs on a fork of the [Zakuro](https://github.com/fearkov/zakuro) runtime. A few game functions are replaced or hooked for the PC changes; the rest is the original game logic.

Port-specific code lives in `kiu/` and `crates/zakuro-core/src/aim_mouse/`. See [PLAN.md](PLAN.md) for the roadmap and [GLOSSARY.md](GLOSSARY.md) for terms.

## Credits

- [fearkov](https://github.com/fearkov), for [Zakuro](https://github.com/fearkov/zakuro) and [3dsrecomp](https://github.com/fearkov/3dsrecomp).
- Darkshade, for the C-Stick & Gyro Patch, whose hooks helped map the projection, HUD, reticle and aim code.

## License

[MIT](LICENSE). Built on [Zakuro](https://github.com/fearkov/zakuro) by fearkov, also MIT.

<div align="center">
<sub>Not affiliated with or endorsed by Nintendo, Project Sora or Sora Ltd. Kid Icarus is a trademark of Nintendo.</sub>
</div>
