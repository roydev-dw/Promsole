#!/bin/sh
# Builds "Promsole.app" (a normal macOS app) in dist/.
# Usage: ./bundle.sh              -> builds target/release/promsole with cargo
#        BIN=path/to/binary ./bundle.sh -> uses an existing binary (e.g. universal)
set -e
cd "$(dirname "$0")"

VERSION=$(awk '
  /^\[package\]/ { in_package = 1; next }
  /^\[/          { in_package = 0 }
  in_package && /^version[[:space:]]*=/ { split($0, parts, "\""); print parts[2]; exit }
' Cargo.toml)
if [ -z "$VERSION" ]; then
  echo "No se pudo leer la versión de Cargo.toml" >&2
  exit 1
fi

if [ -z "${BIN:-}" ]; then
  cargo build --release
  BIN="target/release/promsole"
fi
if [ ! -f "$BIN" ]; then
  echo "No se encontró el binario: $BIN" >&2
  exit 1
fi

APP="dist/Promsole.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/promsole"
cp assets/Promsole.icns "$APP/Contents/Resources/Promsole.icns"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Promsole</string>
  <key>CFBundleDisplayName</key><string>Promsole</string>
  <key>CFBundleIdentifier</key><string>app.promsole.Promsole</string>
  <key>CFBundleExecutable</key><string>promsole</string>
  <key>CFBundleIconFile</key><string>Promsole</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
codesign --force --sign - "$APP" >/dev/null 2>&1 || true
echo "Built $APP"
