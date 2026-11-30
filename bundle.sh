#!/bin/sh
# Builds "Promsole.app" (a normal macOS app) in dist/.
set -e
cd "$(dirname "$0")"
cargo build --release
APP="dist/Promsole.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/promsole "$APP/Contents/MacOS/promsole"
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
  <key>CFBundleShortVersionString</key><string>1.0</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
codesign --force --sign - "$APP" >/dev/null 2>&1 || true
echo "Built $APP"
