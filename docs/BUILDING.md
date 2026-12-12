# Building from source

This repository is a fork of [Zakuro](https://github.com/fearkov/zakuro),
with the port's own files in `kiu/`. The recompiler is the
[3dsrecomp fork](https://github.com/patricksmill/3dsrecomp) (branch `kiu`).
Cargo fetches it as a git dependency, at the commit `Cargo.lock` pins.

Commands here run from the repository root unless they say otherwise.

## 1. Install the prerequisites

All platforms need [git](https://git-scm.com/), stable Rust (1.95 or newer)
from [rustup](https://rustup.rs/), and a C compiler.

**Windows:** MinGW-w64 gcc (through MSYS2 or WinLibs) and CMake.

**Linux (Debian, Ubuntu, Mint):**

```sh
sudo apt install build-essential cmake pkg-config libasound2-dev libudev-dev
```

On Arch: `base-devel cmake pkgconf alsa-lib systemd-libs`.

**macOS:** `xcode-select --install`. For Vulkan, also
`brew install molten-vk vulkan-loader`. Without them it presents with
OpenGL and draws on the CPU. macOS is untested for this port.

## 2. Clone

```sh
git clone https://github.com/patricksmill/UprisingHack
cd UprisingHack
```

## 3. Build and run

You need your own **decrypted** dump of Kid Icarus: Uprising (USA,
`0004000000030100`), as `.cci` or `.3ds`. Place it at `kiu/dumps/kiu.cci`
(git ignores that folder), then build and run:

```sh
cargo run --release -p zakuro
```

The first build takes several minutes. The executable ends up in
`target/release/` as `UprisingHack.exe` (`UprisingHack` on Linux). To launch the game directly,
pass the dump: `cargo run --release -p zakuro -- kiu/dumps/kiu.cci`.

### Faster rebuilds while iterating

The `iter` profile keeps release optimisation but drops cross-crate LTO and
debuginfo, so after an edit it relinks in seconds instead of minutes:

```sh
cargo build --profile iter -p zakuro
```

The executable ends up in `target/iter/`. It runs a little slower than a
release build, so ship and benchmark frame rates with `--release`.

Cross-building the Windows exe from Linux or WSL
(`--target x86_64-pc-windows-gnu`) links faster with lld. Set it in your
own `~/.cargo/config.toml`, not the repository's, since native Windows
toolchains may lack it:

```toml
[target.x86_64-pc-windows-gnu]
rustflags = ["-C", "link-arg=-fuse-ld=lld"]
```

## 4. Recompile the game

On the setup screen, drop `kiu/dumps/kiu.cci` on the window or press
**Choose your dump…**. UprisingHack remembers it and recompiles it, which
takes a few minutes (under 4 minutes on Windows, even in low-power mode) and needs a C compiler. Zakuro uses gcc or clang
when it finds one, and otherwise offers to download Zig into its own folder.
When 3dsrecomp or the C Overrides change, the next launch recompiles again
by default. You can turn this off in the Settings Window under **Game**.
Until a recompile is done the game can run in the interpreter,
well below full speed.

## 5. Optional: the 60 FPS patch

Since 0.3.0 you don't need this step: High Refresh Mode writes the same
words into the game's code when it starts ([ADR 0016](adr/0016-high-refresh-mode-by-a-variable-step-on-by-default.md)).
An installed 60 FPS Mod still works and is used as it is.

The patch is generated from your own `code.bin`, after the script checks
that the words it changes are the original ones. From `kiu/`:

```sh
python3 scripts/extract_cci.py dumps/kiu.cci build/kiu
python3 scripts/make_60fps_ips.py build/kiu/code.bin build/code.ips
```

Copy `kiu/build/code.ips` into a Mod folder of its own in the game's mods
folder, `mods/0004000000030100/60 FPS/`, inside UprisingHack's data folder
(`%APPDATA%\UprisingHack\` on Windows, `~/.local/share/UprisingHack/` on Linux).
The **Mods** button on the setup screen opens the Mod List, whose
**Open folder** shows it (see [Mods](../README.md#mods)). Then recompile
the game, so the patched code runs at full speed. When the script changes
(it gained a sixth word for Chapter 8's jump pad), generate and copy
`code.ips` again and recompile.

## Updating

```sh
git pull
```

Then rebuild. With **Automatically recompile on startup** enabled, the next
launch recompiles the game if the update needs it.

## Working on the recompiler

Clone the fork into `kiu/tools/3dsrecomp`, which git ignores, and build
against it by overriding the patch:

```sh
git clone -b kiu https://github.com/patricksmill/3dsrecomp kiu/tools/3dsrecomp
cargo build --release -p zakuro \
  --config 'patch."https://github.com/fearkov/3dsrecomp".recomp3ds.path="kiu/tools/3dsrecomp"' \
  --config 'patch."https://github.com/fearkov/3dsrecomp".recomp-abi.path="kiu/tools/3dsrecomp/abi"'
```

While the override is on, Cargo rewrites `Cargo.lock` to the local path:
don't commit it in that state (`git checkout Cargo.lock` restores it).

Scripts in `kiu/scripts/` that compile against `recomp.h` use that clone
when it exists (see `kiu/scripts/recomp_abi.py`).

To ship a recompiler change, push it to the fork's `kiu` branch, then move
the pin here:

```sh
cargo update -p recomp3ds -p recomp-abi
```

and commit `Cargo.lock`.
