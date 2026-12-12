# Experimental macOS build

Use a native terminal on an Apple Silicon Mac for the first gameplay test.
The same script supports a native Intel build. Install the Xcode Command Line
Tools, stable Rust, Homebrew, CMake and Python 3. From `kiu/` run

```sh
brew install molten-vk
bash scripts/macos.sh
```

The script writes `../target/release/UprisingHack-macos-arm64.zip` on Apple
Silicon or `../target/release/UprisingHack-macos-x86_64.zip` on Intel.
The experimental GitHub Actions workflow runs the same checks on each architecture.
These are ad hoc signed development builds without Developer ID notarization.

The compiler test uses 3dsrecomp to build a small C library and checks that
macOS can load it and find its exported symbol. The packaging test extracts
the ZIP, verifies signatures and architectures, looks up the Vulkan entry
point in bundled MoltenVK and runs a muted headless test frame with isolated
data. Neither test requires a game dump.

## First gameplay test

1. Extract the ZIP on a Mac without a separate Vulkan SDK. Open the app in
   Finder and select your own decrypted dump. Record the Mac model, macOS
   version, compiler, build time and any error messages.
2. Confirm that compilation produces a title-specific `.dylib` under
   `~/Library/Application Support/3dsrecomp/` with default storage. Relaunch
   and confirm the game loads the cached library.
3. Check visible rendering, audio, mouse capture and release, controller
   input and gyro. Change a setting and save the game, then quit and reopen
   to verify both persist.

Headless startup alone does not verify presentation, game execution or
performance. Repeat the library load test under the intended signing
configuration before distributing a notarized build.
