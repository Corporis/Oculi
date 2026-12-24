#!/bin/sh
# Assemble build/Oculi.app from a release build: menu bar only (LSUIElement),
# the logo as its icon, signed with a certificate from the keychain when it has
# one ("Oculi Local Signing", else an Apple Development one), else ad hoc.
set -eu
cd "$(dirname "$0")/.."
min_macos=$(sed -n 's/^MACOSX_DEPLOYMENT_TARGET = "\(.*\)"/\1/p' .cargo/config.toml)
cargo build --release -p oculi
app=build/Oculi.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/oculi "$app/Contents/MacOS/oculi"
# The plate under the logo is Nervi's and Cordis's.
xcrun actool app/assets/AppIcon.icon --compile "$app/Contents/Resources" \
  --platform macosx --minimum-deployment-target "$min_macos" --app-icon AppIcon \
  --output-partial-info-plist build/icon.plist >/dev/null
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Oculi</string>
  <key>CFBundleDisplayName</key><string>Oculi</string>
  <key>CFBundleIdentifier</key><string>dev.corporis.oculi</string>
  <key>CFBundleExecutable</key><string>oculi</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundleIconName</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>$min_macos</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSScreenCaptureUsageDescription</key><string>Oculi captures the screen you select.</string>
  <key>NSAppleEventsUsageDescription</key><string>Oculi asks for the address of the page you capture, to keep it with the image.</string>
</dict></plist>
PLIST
# A stable certificate keeps the Screen Recording permission across builds;
# an ad hoc signature changes with every one.
identity=$(security find-identity -p codesigning | awk '/"Oculi Local Signing"/ { print $2; exit }')
if [ -z "$identity" ]; then
  identity=$(security find-identity -v -p codesigning | awk '/"Apple Development: / { print $2; exit }')
fi
codesign --force --deep --sign "${identity:--}" "$app" || {
  echo "cannot sign: run this from Terminal, and choose Always Allow when macOS asks for the key" >&2
  exit 1
}
echo "$app"
