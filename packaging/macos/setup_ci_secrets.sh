#!/usr/bin/env bash
# Stores the macOS signing + notarization credentials as GitHub repository
# secrets so the Release workflow can produce a signed, notarized DMG.
# Also saves a local notarytool keychain profile named "craftdrop-notary".
#
# Before running:
#   1. Keychain Access → login → My Certificates → right-click
#      "Developer ID Application: … (MRFDL75UWH)" → Export… → save as .p12
#      with a password (export the certificate together with its private key).
#   2. https://account.apple.com → Sign-In and Security → App-Specific Passwords
#      → create one (e.g. "craftdrop-notary").
#   3. `gh auth status` must show you logged in with access to the repository.
#
# Usage: ./packaging/macos/setup_ci_secrets.sh [path/to/DeveloperID.p12]

set -euo pipefail

REPO="hzkucuk/craftdrop"
TEAM_ID="MRFDL75UWH"
PROFILE="craftdrop-notary"

P12="${1:-}"
if [[ -z "$P12" ]]; then
  read -r -p "Exported .p12 file path: " P12
fi
P12="${P12/#\~/$HOME}"
if [[ ! -f "$P12" ]]; then
  echo "Error: file not found: $P12" >&2
  exit 1
fi

read -r -s -p ".p12 password: " P12_PASSWORD; echo
read -r -p "Apple ID (e-mail): " APPLE_ID
read -r -s -p "App-specific password: " APPLE_APP_PASSWORD; echo

# Check that the .p12 opens and contains the expected Developer ID identity.
TMP_KC="$(mktemp -d)/check.keychain-db"
TMP_KC_PASS="$(uuidgen)"
cleanup() { security delete-keychain "$TMP_KC" >/dev/null 2>&1 || true; }
trap cleanup EXIT
security create-keychain -p "$TMP_KC_PASS" "$TMP_KC"
if ! security import "$P12" -k "$TMP_KC" -P "$P12_PASSWORD" -T /usr/bin/codesign >/dev/null; then
  echo "Error: the .p12 could not be opened (wrong password?)." >&2
  exit 1
fi
if ! security find-identity -v -p codesigning "$TMP_KC" | grep "Developer ID Application" | grep -q "($TEAM_ID)"; then
  echo "Error: the .p12 has no 'Developer ID Application ($TEAM_ID)' identity with a private key." >&2
  exit 1
fi
echo "Certificate OK."

# Check the Apple ID credentials against the notary service.
if ! xcrun notarytool history --apple-id "$APPLE_ID" --password "$APPLE_APP_PASSWORD" --team-id "$TEAM_ID" >/dev/null; then
  echo "Error: Apple notary service rejected the Apple ID / app-specific password." >&2
  exit 1
fi
echo "Apple credentials OK."

base64 -i "$P12" | gh secret set MACOS_CERT_P12 -R "$REPO"
printf '%s' "$P12_PASSWORD" | gh secret set MACOS_CERT_PASSWORD -R "$REPO"
printf '%s' "$APPLE_ID" | gh secret set APPLE_ID -R "$REPO"
printf '%s' "$APPLE_APP_PASSWORD" | gh secret set APPLE_APP_PASSWORD -R "$REPO"
echo "GitHub secrets set for $REPO."

xcrun notarytool store-credentials "$PROFILE" \
  --apple-id "$APPLE_ID" --password "$APPLE_APP_PASSWORD" --team-id "$TEAM_ID" >/dev/null
echo "Local notary profile saved: $PROFILE (use NOTARY_PROFILE=$PROFILE with build_dmg.sh)."

echo
echo "You can now delete the exported .p12: $P12"
