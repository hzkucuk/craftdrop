#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:-0.1.1}"
ARCH="${2:-arm64}"
BIN_PATH="${3:-target/release/craftdrop}"
OUT_DMG="${4:-CraftDrop-${VERSION}-macos-${ARCH}.dmg}"

if [[ ! -f "$BIN_PATH" ]]; then
  echo "Error: binary not found at $BIN_PATH" >&2
  exit 1
fi

STAGING="$(mktemp -d)"
trap 'rm -rf "$STAGING"' EXIT

APP_DIR="$STAGING/CraftDrop.app"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

cp "$BIN_PATH" "$APP_DIR/Contents/MacOS/craftdrop"
chmod +x "$APP_DIR/Contents/MacOS/craftdrop"

cat > "$APP_DIR/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleDevelopmentRegion</key>
	<string>en</string>
	<key>CFBundleDisplayName</key>
	<string>CraftDrop</string>
	<key>CFBundleExecutable</key>
	<string>craftdrop</string>
	<key>CFBundleIdentifier</key>
	<string>dev.hzkucuk.craftdrop</string>
	<key>CFBundleInfoDictionaryVersion</key>
	<string>6.0</string>
	<key>CFBundleName</key>
	<string>CraftDrop</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>${VERSION}</string>
	<key>CFBundleVersion</key>
	<string>${VERSION}</string>
	<key>LSMinimumSystemVersion</key>
	<string>12.0</string>
	<key>NSHighResolutionCapable</key>
	<true/>
	<key>CFBundleDocumentTypes</key>
	<array>
		<dict>
			<key>CFBundleTypeName</key>
			<string>Any File</string>
			<key>CFBundleTypeRole</key>
			<string>Viewer</string>
			<key>LSItemContentTypes</key>
			<array>
				<string>public.data</string>
			</array>
		</dict>
	</array>
</dict>
</plist>
EOF

# Standard Applications symlink for drag-and-drop DMG install
ln -s /Applications "$STAGING/Applications"

# Optional Developer ID code signing (Hardened Runtime + Secure Timestamp)
if [[ -n "${CODESIGN_IDENTITY:-}" ]]; then
  echo "Signing CraftDrop.app with: $CODESIGN_IDENTITY"
  codesign --force --options runtime --timestamp --sign "$CODESIGN_IDENTITY" "$APP_DIR/Contents/MacOS/craftdrop"
  codesign --force --options runtime --timestamp --sign "$CODESIGN_IDENTITY" "$APP_DIR"
  codesign --verify --deep --strict --verbose=2 "$APP_DIR"
fi

rm -f "$OUT_DMG"
hdiutil create \
  -volname "CraftDrop ${VERSION}" \
  -srcfolder "$STAGING" \
  -ov \
  -format UDZO \
  "$OUT_DMG"

if [[ -n "${CODESIGN_IDENTITY:-}" ]]; then
  echo "Signing DMG with: $CODESIGN_IDENTITY"
  codesign --force --timestamp --sign "$CODESIGN_IDENTITY" "$OUT_DMG"
  codesign --verify --verbose=2 "$OUT_DMG"
fi

# Optional notarization: either a stored keychain profile (local builds) or
# Apple ID + app-specific password + Team ID passed via environment (CI).
NOTARY_ARGS=()
if [[ -n "${NOTARY_PROFILE:-}" ]]; then
  echo "Submitting DMG for Apple notarization (profile: $NOTARY_PROFILE)..."
  NOTARY_ARGS=(--keychain-profile "$NOTARY_PROFILE")
elif [[ -n "${APPLE_ID:-}" && -n "${APPLE_APP_PASSWORD:-}" && -n "${APPLE_TEAM_ID:-}" ]]; then
  echo "Submitting DMG for Apple notarization (Apple ID, team $APPLE_TEAM_ID)..."
  NOTARY_ARGS=(--apple-id "$APPLE_ID" --password "$APPLE_APP_PASSWORD" --team-id "$APPLE_TEAM_ID")
fi

if [[ ${#NOTARY_ARGS[@]} -gt 0 ]]; then
  SUBMIT_OUT="$(xcrun notarytool submit "$OUT_DMG" "${NOTARY_ARGS[@]}" --wait 2>&1)" || {
    echo "$SUBMIT_OUT" >&2
    echo "Error: notarization submit failed" >&2
    exit 1
  }
  echo "$SUBMIT_OUT"
  if ! grep -q "status: Accepted" <<<"$SUBMIT_OUT"; then
    SUBMISSION_ID="$(sed -nE 's/^[[:space:]]*id: ([0-9a-f-]+).*/\1/p' <<<"$SUBMIT_OUT" | head -1)"
    if [[ -n "$SUBMISSION_ID" ]]; then
      xcrun notarytool log "$SUBMISSION_ID" "${NOTARY_ARGS[@]}" >&2 || true
    fi
    echo "Error: notarization was not accepted" >&2
    exit 1
  fi
  xcrun stapler staple "$OUT_DMG"
  xcrun stapler validate "$OUT_DMG"
fi

echo "Created DMG: $OUT_DMG"
