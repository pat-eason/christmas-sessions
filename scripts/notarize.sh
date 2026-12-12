#!/bin/bash
# Signs dist/Christmas Sessions.app with a Developer ID certificate and, when the
# notary variables are set, has Apple notarize it and staples the ticket so macOS
# opens it without a warning. Run scripts/bundle.sh first.
#
# Uses the same variable names as Tauri (and the farthing repo), so one set of
# secret values works for both.
#
# Signing (required):
#   APPLE_CERTIFICATE           base64 of the "Developer ID Application" .p12 export
#   APPLE_CERTIFICATE_PASSWORD  password of that .p12
#   APPLE_SIGNING_IDENTITY      e.g. "Developer ID Application: Name (TEAMID)"
# Notarization (all three, or it is skipped):
#   APPLE_ID                    Apple ID email of the developer account
#   APPLE_PASSWORD              app-specific password for that Apple ID
#   APPLE_TEAM_ID               10-character team ID
#
# Prints "notarized=true" or "notarized=false" as its last line.
set -euo pipefail
cd "$(dirname "$0")/.."

app="dist/Christmas Sessions.app"
: "${APPLE_CERTIFICATE:?} ${APPLE_CERTIFICATE_PASSWORD:?} ${APPLE_SIGNING_IDENTITY:?}"

work=$(mktemp -d)
keychain="$work/signing.keychain-db"
keychain_password=$(uuidgen)
cleanup() {
  security delete-keychain "$keychain" 2>/dev/null || true
  rm -rf "$work"
}
trap cleanup EXIT

# A throwaway keychain holding only the signing certificate.
echo "$APPLE_CERTIFICATE" | base64 --decode > "$work/cert.p12"
security create-keychain -p "$keychain_password" "$keychain"
security set-keychain-settings -lut 3600 "$keychain"
security unlock-keychain -p "$keychain_password" "$keychain"
security import "$work/cert.p12" -k "$keychain" -P "$APPLE_CERTIFICATE_PASSWORD" -T /usr/bin/codesign
# A .p12 exported from Keychain Access holds only the leaf certificate; codesign
# also needs Apple's Developer ID intermediate to build the chain.
curl -fsSL https://www.apple.com/certificateauthority/DeveloperIDG2CA.cer -o "$work/DeveloperIDG2CA.cer"
security import "$work/DeveloperIDG2CA.cer" -k "$keychain" >/dev/null || true
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$keychain_password" "$keychain" >/dev/null
# codesign only searches keychains on the user's search list.
existing=$(security list-keychains -d user | tr -d '"')
# shellcheck disable=SC2086
security list-keychains -d user -s "$keychain" $existing

# Hardened runtime is required for notarization. The app needs no entitlements:
# it uses no JIT, microphone or Apple Events.
codesign --force --options runtime --timestamp --sign "$APPLE_SIGNING_IDENTITY" --keychain "$keychain" "$app"
codesign --verify --strict --verbose=2 "$app"

if [ -z "${APPLE_ID:-}" ] || [ -z "${APPLE_PASSWORD:-}" ] || [ -z "${APPLE_TEAM_ID:-}" ]; then
  echo "APPLE_ID / APPLE_PASSWORD / APPLE_TEAM_ID not set: signed but not notarized" >&2
  echo "notarized=false"
  exit 0
fi

auth=(--apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID")
ditto -c -k --keepParent "$app" "$work/upload.zip"
result=$(xcrun notarytool submit "$work/upload.zip" "${auth[@]}" --wait --timeout 30m --output-format json) || true
echo "$result"
# plutil prints its errors to stdout, so only keep its output when it succeeds.
field() { echo "$result" | plutil -extract "$1" raw - 2>/dev/null || echo ""; }
status=$(field status)
if [ "$status" != "Accepted" ]; then
  id=$(field id)
  if [ -n "$id" ]; then xcrun notarytool log "$id" "${auth[@]}" || true; fi
  echo "Notarization failed: ${status:-no status}" >&2
  exit 1
fi
xcrun stapler staple "$app"
spctl --assess --type execute --verbose "$app"
echo "notarized=true"
