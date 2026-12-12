#!/bin/bash
# Build and verify a native, ad hoc signed developer bundle.
set -euo pipefail
[[ "$(uname -s)" == Darwin ]] || { echo "Run this on macOS" >&2; exit 1; }
ARCH=$(uname -m)
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
mvk=$(brew --prefix molten-vk)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cargo build --release --locked -p zakuro
cargo test --release --locked -p zakuro --lib compiler::macos_compiler_loads_native_dylib \
    -- --ignored --exact | tee "$work/compiler.log"
grep -q '1 passed' "$work/compiler.log"
exe_path="$root/target/release/UprisingHack"
cd "$work"

app=UprisingHack.app
contents="$app/Contents"
mkdir -p "$contents"/{MacOS,Frameworks,Resources}
cp "$exe_path" "$contents/MacOS/"
lib="$contents/Frameworks/libMoltenVK.dylib"
cp -L "$mvk/lib/libMoltenVK.dylib" "$lib"
chmod u+w "$lib"
cp "$root/LICENSE" "$contents/Resources/"
cp "$mvk/LICENSE" "$contents/Resources/MoltenVK-LICENSE"
plist="$contents/Info.plist"
plutil -create xml1 "$plist"
plutil -insert CFBundleExecutable -string UprisingHack "$plist"
plutil -insert CFBundleName -string UprisingHack "$plist"
plutil -insert CFBundleIdentifier -string com.github.patricksmill.UprisingHack "$plist"
plutil -insert CFBundlePackageType -string APPL "$plist"
plutil -insert CFBundleVersion -string "${GITHUB_RUN_NUMBER:-1}" "$plist"
plutil -insert NSHighResolutionCapable -bool YES "$plist"
plutil -insert NSCameraUsageDescription -string "Use the Mac camera for in-game camera features." "$plist"
plutil -lint "$plist"
codesign --force --sign - "$lib"
codesign --force --sign - "$app"
ditto -c -k --keepParent "$app" "UprisingHack-macos-$ARCH.zip"

ditto -x -k "UprisingHack-macos-$ARCH.zip" smoke
cd smoke
app=UprisingHack.app
codesign --verify --deep --strict "$app"
exe="$app/Contents/MacOS/UprisingHack"
lib="$app/Contents/Frameworks/libMoltenVK.dylib"
lipo "$exe" -verify_arch "$ARCH"
lipo "$lib" -verify_arch "$ARCH"
codesign --verify --strict "$lib"
python3 -c 'import ctypes, sys; ctypes.CDLL(sys.argv[1]).vkGetInstanceProcAddr' "$lib"
RECOMPLAUNCHER_DATA="$work/UserData" RUST_LOG=info "$exe" --test-pattern --headless 1 --mute

archive="UprisingHack-macos-$ARCH.zip"
mv "$work/$archive" "$root/target/release/$archive"
echo "Verified $root/target/release/$archive"
