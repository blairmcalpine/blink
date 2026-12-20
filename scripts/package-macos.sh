#!/usr/bin/env bash
# Builds a universal (Apple Silicon + Intel) blink.app bundle and .dmg.
# Requires both targets installed:
#   rustup target add aarch64-apple-darwin x86_64-apple-darwin
#
# Optional release signing / notarization environment variables:
#   CODESIGN_IDENTITY   Developer ID Application identity (defaults to "-" ad-hoc)
#   APPLE_NOTARY_KEY    Path to App Store Connect API key (.p8)
#   APPLE_NOTARY_KEY_ID Key ID for APPLE_NOTARY_KEY
#   APPLE_NOTARY_ISSUER Issuer ID for APPLE_NOTARY_KEY
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TARGET_DIR="${CARGO_TARGET_DIR:-$(cargo metadata --format-version 1 --no-deps | grep -oE '"target_directory":"[^"]+"' | head -n 1 | cut -d'"' -f4)}"
OUT_DIR="${1:-$ROOT/dist}"
APP="$OUT_DIR/blink.app"
DMG="$OUT_DIR/blink-universal.dmg"
ZIP="$OUT_DIR/blink-universal.zip"
STAGE="$(mktemp -d)"
ENTITLEMENTS="$(mktemp)"
trap 'rm -rf "$STAGE" "$ENTITLEMENTS"' EXIT
VERSION="$(grep -m1 '^version' "$ROOT/Cargo.toml" | sed -E 's/.*"([^"]+)".*/\1/')"
IDENTITY="${CODESIGN_IDENTITY:-}"
if [ -z "$IDENTITY" ] && command -v security >/dev/null 2>&1; then
  if security find-identity -v -p codesigning 2>/dev/null | grep -q '"blink Dev Signing"'; then
    IDENTITY="blink Dev Signing"
  fi
fi
IDENTITY="${IDENTITY:--}"

echo "Building blink v$VERSION for aarch64-apple-darwin and x86_64-apple-darwin..."
cargo build --release --locked --target aarch64-apple-darwin -p blink-app
cargo build --release --locked --target x86_64-apple-darwin -p blink-app

rm -rf "$APP" "$DMG" "$ZIP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

lipo -create \
  "$TARGET_DIR/aarch64-apple-darwin/release/blink" \
  "$TARGET_DIR/x86_64-apple-darwin/release/blink" \
  -output "$APP/Contents/MacOS/blink"
lipo -info "$APP/Contents/MacOS/blink"

cp "$ROOT/THIRD-PARTY-NOTICES.txt" "$APP/Contents/Resources/"

if [ -f "$ROOT/docs/icon.png" ] && command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
  ICONSET="$STAGE/blink.iconset"
  mkdir -p "$ICONSET"
  for size in 16 32 128 256 512; do
    sips -z "$size" "$size" "$ROOT/docs/icon.png" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -z "$double" "$double" "$ROOT/docs/icon.png" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
  done
  iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/blink.icns"
fi

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key>
  <string>blink</string>
  <key>CFBundleIconFile</key>
  <string>blink</string>
  <key>CFBundleIdentifier</key>
  <string>com.blink.recorder</string>
  <key>CFBundleName</key>
  <string>blink</string>
  <key>CFBundleDisplayName</key>
  <string>blink</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>LSUIElement</key>
  <true/>
  <key>NSScreenCaptureUsageDescription</key>
  <string>blink records your display so you can save recent gameplay clips.</string>
  <key>NSMicrophoneUsageDescription</key>
  <string>blink optionally records your microphone into saved clips.</string>
</dict>
</plist>
PLIST

cat > "$ENTITLEMENTS" <<ENTITLEMENTS
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>com.apple.security.device.audio-input</key>
  <true/>
</dict>
</plist>
ENTITLEMENTS

if [ "$IDENTITY" = "-" ]; then
  echo "Signing $APP ad-hoc (tip: set CODESIGN_IDENTITY or create a 'blink Dev Signing' cert to keep TCC permissions across rebuilds)"
  codesign --force --deep --entitlements "$ENTITLEMENTS" --sign - "$APP"
  # Ad-hoc rebuilds change the cdhash; clearing the stale TCC entry prevents
  # System Settings from showing a broken "already enabled" toggle.
  if command -v tccutil >/dev/null 2>&1; then
    tccutil reset ScreenCapture com.blink.recorder >/dev/null 2>&1 || true
  fi
else
  echo "Signing $APP with identity: $IDENTITY"
  if [ "$IDENTITY" = "blink Dev Signing" ]; then
    codesign --force --deep --entitlements "$ENTITLEMENTS" --sign "$IDENTITY" "$APP"
  else
    codesign --force --deep --options runtime --entitlements "$ENTITLEMENTS" --timestamp --sign "$IDENTITY" "$APP"
  fi
fi

if !command -v ditto >/dev/null 2>&1; then
  echo "ditto is required to build $ZIP" >&2
  exit 1
fi
ditto -c -k --keepParent "$APP" "$ZIP"
echo "Created $ZIP"

if command -v hdiutil >/dev/null 2>&1; then
  cp -R "$APP" "$STAGE/blink.app"
  ln -s /Applications "$STAGE/Applications"
  created=0
  for attempt in 1 2 3; do
    if hdiutil create -volname "blink" -srcfolder "$STAGE" -ov -format UDZO "$DMG"; then
      created=1
      break
    fi
    sleep "$attempt"
  done
  if [ "$created" -ne 1 ]; then
    echo "hdiutil failed after 3 attempts" >&2
    exit 1
  fi
  echo "Created $DMG"

  if [ -n "${APPLE_NOTARY_KEY:-}" ] && [ -n "${APPLE_NOTARY_KEY_ID:-}" ] && [ -n "${APPLE_NOTARY_ISSUER:-}" ]; then
    echo "Submitting $DMG for notarization..."
    xcrun notarytool submit "$DMG" \
      --key "$APPLE_NOTARY_KEY" \
      --key-id "$APPLE_NOTARY_KEY_ID" \
      --issuer "$APPLE_NOTARY_ISSUER" \
      --wait
    xcrun stapler staple "$DMG"
    echo "Notarized and stapled $DMG"
  fi
else
  echo "Created $APP (hdiutil not available to build DMG)"
fi
