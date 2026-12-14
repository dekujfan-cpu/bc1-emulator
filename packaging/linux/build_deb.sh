#!/usr/bin/env bash
# Build the Debian/Ubuntu package. Run from anywhere.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
ARCH="$(dpkg --print-architecture)"
PKG="bc1-emulator_${VERSION}_${ARCH}"
STAGE="$ROOT/target/deb/$PKG"
DIST="$ROOT/dist"

echo "==> build release ($VERSION, $ARCH)"
cargo build --release

echo "==> stage $STAGE"
rm -rf "$STAGE"
install -Dm755 target/release/bc1-emulator "$STAGE/usr/bin/bc1-emulator"
install -Dm644 packaging/linux/bc1-emulator.desktop \
    "$STAGE/usr/share/applications/bc1-emulator.desktop"
for size in 16 24 32 48 64 128 256 512; do
    install -Dm644 "packaging/icons/hicolor/${size}x${size}/apps/bc1-emulator.png" \
        "$STAGE/usr/share/icons/hicolor/${size}x${size}/apps/bc1-emulator.png"
done
install -Dm644 README.md "$STAGE/usr/share/doc/bc1-emulator/README.md"
install -Dm644 assets/icon.png "$STAGE/usr/share/doc/bc1-emulator/icon.png"

SIZE_KB="$(du -sk "$STAGE" | cut -f1)"
mkdir -p "$STAGE/DEBIAN"
sed -e "s/@VERSION@/$VERSION/g" -e "s/@ARCH@/$ARCH/g" -e "s/@SIZE@/$SIZE_KB/g" \
    packaging/linux/control.in > "$STAGE/DEBIAN/control"

cat > "$STAGE/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t /usr/share/icons/hicolor >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications >/dev/null 2>&1 || true
fi
exit 0
EOF
cat > "$STAGE/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t /usr/share/icons/hicolor >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications >/dev/null 2>&1 || true
fi
exit 0
EOF
chmod 755 "$STAGE/DEBIAN/postinst" "$STAGE/DEBIAN/postrm"

mkdir -p "$DIST"
echo "==> dpkg-deb"
dpkg-deb --build --root-owner-group "$STAGE" "$DIST/$PKG.deb"
echo "==> done: $DIST/$PKG.deb"
