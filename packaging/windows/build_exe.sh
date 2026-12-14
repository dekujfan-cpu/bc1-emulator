#!/usr/bin/env bash
# Cross-compile the Windows x86_64 executable from Linux (or build natively
# with the GNU toolchain). Requires mingw-w64 (x86_64-w64-mingw32-gcc,
# windres) and the Rust target x86_64-pc-windows-gnu.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
TARGET="${TARGET:-x86_64-pc-windows-gnu}"
DIST="$ROOT/dist"

if ! rustup target list --installed 2>/dev/null | grep -qx "$TARGET"; then
    rustup target add "$TARGET"
fi

# Optional: point at a locally extracted mingw toolchain.
if [[ -n "${MINGW_BIN:-}" ]]; then
    export PATH="$MINGW_BIN:$PATH"
fi

echo "==> build $TARGET"
cargo build --release --target "$TARGET"

mkdir -p "$DIST"
EXE="target/$TARGET/release/bc1-emulator.exe"
cp "$EXE" "$DIST/bc1-emulator.exe"
cp "$EXE" "$DIST/bc1-emulator-${VERSION}-windows-x86_64.exe"

# Convenience zip with docs + icon.
python3 - "$DIST" "$VERSION" <<'PY'
import sys, zipfile
from pathlib import Path
dist = Path(sys.argv[1]); version = sys.argv[2]
zip_path = dist / f"bc1-emulator-{version}-windows-x86_64.zip"
with zipfile.ZipFile(zip_path, "w", zipfile.ZIP_DEFLATED) as z:
    z.write(dist / "bc1-emulator.exe", "bc1-emulator.exe")
    z.write(dist.parent / "packaging/windows/README-WINDOWS.txt", "README-WINDOWS.txt")
    z.write(dist.parent / "assets/icon.ico", "icon.ico")
print(zip_path)
PY

echo "==> done: $DIST/bc1-emulator.exe"
echo "==> done: $DIST/bc1-emulator-${VERSION}-windows-x86_64.zip"
