#!/bin/bash
# Builds dist/Christmas Sessions.app
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release
app="dist/Christmas Sessions.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/christmas-sessions "$app/Contents/MacOS/"

set_dir=$(mktemp -d)/icon.iconset
mkdir -p "$set_dir"
for s in 16 32 128 256 512; do
  sips -z $s $s assets/icon.png --out "$set_dir/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) assets/icon.png --out "$set_dir/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$set_dir" -o "$app/Contents/Resources/icon.icns"
rm -rf "$(dirname "$set_dir")"

author="Pat Eason"
email="patrick@pateason.io"
year=$(date +%Y)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Christmas Sessions</string>
  <key>CFBundleDisplayName</key><string>Christmas Sessions</string>
  <key>CFBundleIdentifier</key><string>io.pateason.christmas-sessions</string>
  <key>CFBundleExecutable</key><string>christmas-sessions</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.entertainment</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSHumanReadableCopyright</key><string>© $year $author ($email)</string>
  <key>CFBundleGetInfoString</key><string>Christmas Sessions $version, © $year $author ($email)</string>
</dict></plist>
PLIST
codesign --force --sign - "$app"
echo "Built $app"
