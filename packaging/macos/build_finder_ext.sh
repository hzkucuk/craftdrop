#!/usr/bin/env bash
# Builds CraftDrop's Finder extension into <CraftDrop.app>/Contents/PlugIns.
# Usage: build_finder_ext.sh <CraftDrop.app> <version>
# Signing is left to the caller (it must happen before the app is signed).
set -euo pipefail
APP="$1"
VERSION="$2"
HERE="$(cd "$(dirname "$0")" && pwd)"
EXT="$APP/Contents/PlugIns/CraftDropFinder.appex"
rm -rf "$EXT"
mkdir -p "$EXT/Contents/MacOS"

xcrun --sdk macosx swiftc \
  -O -module-name CraftDropFinder -parse-as-library -application-extension \
  -target arm64-apple-macos12.0 \
  -framework Cocoa -framework FinderSync \
  -Xlinker -e -Xlinker _NSExtensionMain \
  "$HERE/finder/FinderSync.swift" \
  -o "$EXT/Contents/MacOS/CraftDropFinder"

cat > "$EXT/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleDevelopmentRegion</key>
	<string>tr</string>
	<key>CFBundleDisplayName</key>
	<string>CraftDrop</string>
	<key>CFBundleExecutable</key>
	<string>CraftDropFinder</string>
	<key>CFBundleIdentifier</key>
	<string>dev.hzkucuk.craftdrop.finder</string>
	<key>CFBundleInfoDictionaryVersion</key>
	<string>6.0</string>
	<key>CFBundleName</key>
	<string>CraftDropFinder</string>
	<key>CFBundlePackageType</key>
	<string>XPC!</string>
	<key>CFBundleShortVersionString</key>
	<string>${VERSION}</string>
	<key>CFBundleVersion</key>
	<string>${VERSION}</string>
	<key>LSMinimumSystemVersion</key>
	<string>12.0</string>
	<key>NSExtension</key>
	<dict>
		<key>NSExtensionAttributes</key>
		<dict/>
		<key>NSExtensionPointIdentifier</key>
		<string>com.apple.FinderSync</string>
		<key>NSExtensionPrincipalClass</key>
		<string>FinderSync</string>
	</dict>
</dict>
</plist>
PLIST
echo "Finder extension built: $EXT"
