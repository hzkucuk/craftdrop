#!/usr/bin/env bash
# Builds, signs (Developer ID from the login keychain), notarizes and uploads the
# macOS DMG to the GitHub release of the given version.
#
# Usage: ./packaging/macos/release_macos.sh 0.2.2
#
# Notarization uses the App Store Connect API key in
# ~/.appstoreconnect/private_keys/AuthKey_<KEYID>.p8. On the first run the
# script asks for the Issuer ID (App Store Connect → Users and Access →
# Integrations → App Store Connect API, shown above the key list) and stores
# a notarytool keychain profile named "craftdrop-notary"; later runs reuse it.

set -euo pipefail

REPO="hzkucuk/craftdrop"
TEAM_ID="MRFDL75UWH"
PROFILE="${NOTARY_PROFILE:-craftdrop-notary}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"

VERSION="${1:-}"
if [[ -z "$VERSION" ]]; then
  echo "Usage: $0 <version>   (e.g. $0 0.2.2)" >&2
  exit 1
fi
VERSION="${VERSION#v}"
TAG="v$VERSION"

CARGO_VERSION="$(sed -nE 's/^version = "([^"]+)".*/\1/p' Cargo.toml | head -1)"
if [[ "$CARGO_VERSION" != "$VERSION" ]]; then
  echo "Error: Cargo.toml version is $CARGO_VERSION, not $VERSION." >&2
  exit 1
fi
if ! git rev-parse -q --verify "refs/tags/$TAG" >/dev/null; then
  echo "Error: tag $TAG does not exist. Tag and push the release first." >&2
  exit 1
fi
if ! git diff --quiet "$TAG" -- src Cargo.toml; then
  echo "Error: the source in the working tree differs from $TAG; the DMG must match the tag." >&2
  git diff --stat "$TAG" -- src Cargo.toml >&2
  exit 1
fi

# 1. Signing identity from the login keychain.
IDENTITY="$(security find-identity -v -p codesigning \
  | grep "Developer ID Application" | grep "($TEAM_ID)" | head -1 \
  | sed -E 's/.*"(.*)"/\1/')"
if [[ -z "$IDENTITY" ]]; then
  echo "Error: no 'Developer ID Application ($TEAM_ID)' identity in the keychain." >&2
  exit 1
fi
echo "Signing identity: $IDENTITY"

# 2. Notary profile (created once from the App Store Connect API key).
if ! xcrun notarytool history --keychain-profile "$PROFILE" >/dev/null 2>&1; then
  shopt -s nullglob
  KEYS=("$HOME"/.appstoreconnect/private_keys/AuthKey_*.p8)
  shopt -u nullglob
  if [[ ${#KEYS[@]} -ne 1 ]]; then
    echo "Error: expected exactly one AuthKey_*.p8 in ~/.appstoreconnect/private_keys (found ${#KEYS[@]})." >&2
    exit 1
  fi
  KEY_FILE="${KEYS[0]}"
  KEY_ID="$(basename "$KEY_FILE" .p8)"
  KEY_ID="${KEY_ID#AuthKey_}"
  echo "Notary profile '$PROFILE' not found; creating it from API key $KEY_ID."
  ISSUER_ID="${ASC_ISSUER_ID:-}"
  if [[ -z "$ISSUER_ID" ]]; then
    read -r -p "App Store Connect Issuer ID: " ISSUER_ID
  fi
  xcrun notarytool store-credentials "$PROFILE" \
    --key "$KEY_FILE" --key-id "$KEY_ID" --issuer "$ISSUER_ID"
fi

# 3. Build, sign, notarize, staple.
DMG="dist/CraftDrop-$VERSION-macos-arm64.dmg"
mkdir -p dist
cargo build --release
CODESIGN_IDENTITY="$IDENTITY" NOTARY_PROFILE="$PROFILE" \
  ./packaging/macos/build_dmg.sh "$VERSION" arm64 target/release/craftdrop "$DMG"

# 4. Verify what the in-app updater will check.
MNT="$(mktemp -d)/dmg"
hdiutil attach -nobrowse -readonly -mountpoint "$MNT" "$DMG" >/dev/null
trap 'hdiutil detach "$MNT" -quiet >/dev/null 2>&1 || true' EXIT
codesign --verify --deep --strict "$MNT/CraftDrop.app"
# Capture first: `cmd | grep -q` can fail under pipefail when grep exits early.
SIGN_INFO="$(codesign -dv --verbose=2 "$MNT/CraftDrop.app" 2>&1)"
if [[ "$SIGN_INFO" != *"TeamIdentifier=$TEAM_ID"* ]]; then
  echo "Error: the app in the DMG is not signed by team $TEAM_ID." >&2
  exit 1
fi
APP_VERSION="$("$MNT/CraftDrop.app/Contents/MacOS/craftdrop" --version)"
if [[ "$APP_VERSION" != *" $VERSION" ]]; then
  echo "Error: the app in the DMG reports '$APP_VERSION', expected $VERSION." >&2
  exit 1
fi
hdiutil detach "$MNT" -quiet
trap - EXIT
spctl -a -t open --context context:primary-signature -v "$DMG"

# 5. Upload to the GitHub release. The Release workflow creates it (with the
#    generated notes) when it uploads the Windows installer; wait for that so
#    the notes are not written twice.
for _ in $(seq 1 90); do
  gh release view "$TAG" -R "$REPO" >/dev/null 2>&1 && break
  echo "Waiting for the Release workflow to create $TAG..."
  sleep 10
done
if ! gh release view "$TAG" -R "$REPO" >/dev/null 2>&1; then
  echo "Error: release $TAG does not exist after 15 minutes; check the Release workflow." >&2
  exit 1
fi
gh release upload "$TAG" "$DMG" -R "$REPO" --clobber
echo "Uploaded $DMG to $TAG."
