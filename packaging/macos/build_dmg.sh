#!/usr/bin/env bash
# Build the macOS .app bundle and a .dmg. Must run on macOS: cross-linking
# Cocoa/Metal frameworks from Linux is not supported by upstream Rust.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
DIST="$ROOT/dist"
APP="$DIST/BC-1 Emulator.app"
DMG="$DIST/bc1-emulator-${VERSION}-macos-$(uname -m).dmg"

echo "==> build release"
cargo build --release

echo "==> bundle $APP"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
install -m755 target/release/bc1-emulator "$APP/Contents/MacOS/bc1-emulator"
install -m644 assets/icon.icns "$APP/Contents/Resources/AppIcon.icns"
sed "s/@VERSION@/$VERSION/g" packaging/macos/Info.plist \
    > "$APP/Contents/Info.plist"

# Ad-hoc signature: enough for local use, replace with a Developer ID for
# notarized distribution.
codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || true

echo "==> dmg"
mkdir -p "$DIST"
STAGE="$DIST/dmg-stage"
rm -rf "$STAGE"
mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
rm -f "$DMG"
hdiutil create -volname "BC-1 Emulator" -srcfolder "$STAGE" -ov -format UDZO "$DMG"
rm -rf "$STAGE"
echo "==> done: $DMG"
