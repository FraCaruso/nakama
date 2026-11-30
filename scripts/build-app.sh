#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0
# Copyright (c) 2026 Francesco Caruso — https://github.com/FraCaruso/nakama
#
# Costruisce Nakama.app (universale Apple Silicon + Intel) e il DMG.
# Uso:  ./scripts/build-app.sh [versione] [numero-build]
#   es. ./scripts/build-app.sh 0.1.0 42   →  dist/Nakama.app, dist/Nakama-0.1.0.dmg
# Richiede macOS con Xcode (o Command Line Tools) e Rust (rustup).

set -euo pipefail

VERSION="${1:-0.0.0-dev}"
BUILD="${2:-${GITHUB_RUN_NUMBER:-1}}"
SHORT="${VERSION%%-*}"            # CFBundleShortVersionString accetta solo X.Y.Z
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DIST="$ROOT/dist"
APP="$DIST/Nakama.app"

if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "Versione non valida: $VERSION" >&2
  exit 1
fi
if [[ ! "$BUILD" =~ ^[0-9]+$ ]]; then
  echo "Numero di build non valido: $BUILD" >&2
  exit 1
fi

echo "==> nakama $VERSION (build $BUILD)"
rm -rf "$DIST"
mkdir -p "$DIST"

echo "==> Motore Rust (universale)"
export NAKAMA_VERSION="$VERSION"
if command -v rustup >/dev/null; then
  rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
fi
for target in aarch64-apple-darwin x86_64-apple-darwin; do
  cargo build --locked --release --manifest-path "$ROOT/core/Cargo.toml" --target "$target"
done
lipo -create -output "$DIST/nakama-engine" \
  "$ROOT/core/target/aarch64-apple-darwin/release/nakama" \
  "$ROOT/core/target/x86_64-apple-darwin/release/nakama"

echo "==> App SwiftUI (universale)"
swift build -c release --package-path "$ROOT/app" --arch arm64 --arch x86_64
BIN_DIR="$(swift build -c release --package-path "$ROOT/app" --arch arm64 --arch x86_64 --show-bin-path)"

echo "==> Pacchetto .app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN_DIR/Nakama" "$APP/Contents/MacOS/Nakama"
cp "$DIST/nakama-engine" "$APP/Contents/Resources/nakama-engine"
cp "$ROOT/LICENSE.md" "$ROOT/NOTICE" "$ROOT/COMMERCIAL.md" "$APP/Contents/Resources/"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>nakama</string>
  <key>CFBundleDisplayName</key><string>nakama</string>
  <key>CFBundleIdentifier</key><string>io.github.fracaruso.nakama</string>
  <key>CFBundleExecutable</key><string>Nakama</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$SHORT</string>
  <key>CFBundleVersion</key><string>$BUILD</string>
  <key>NakamaFullVersion</key><string>$VERSION</string>
  <key>NakamaOrigin</key><string>nakama-origin:FraCaruso/nakama:b87f53873e1d</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSUIElement</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
  <key>NSHumanReadableCopyright</key><string>© 2026 Francesco Caruso — PolyForm Noncommercial 1.0.0</string>
  <key>NSAppleEventsUsageDescription</key><string>nakama usa un comando di sistema per attivare il proxy automatico sulle tue connessioni.</string>
</dict>
</plist>
PLIST

echo "==> Firma ad-hoc"
codesign --force --sign - "$APP/Contents/Resources/nakama-engine"
codesign --force --sign - "$APP"
codesign --verify --strict --verbose=2 "$APP"

echo "==> DMG"
STAGE="$DIST/dmg"
mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
cp "$ROOT/LICENSE.md" "$ROOT/NOTICE" "$STAGE/"
hdiutil create -volname "nakama $VERSION" -srcfolder "$STAGE" -ov -format UDZO "$DIST/Nakama-$VERSION.dmg" >/dev/null
rm -rf "$STAGE"
shasum -a 256 "$DIST/Nakama-$VERSION.dmg" | tee "$DIST/Nakama-$VERSION.dmg.sha256"
echo "==> Fatto: $DIST/Nakama-$VERSION.dmg"
