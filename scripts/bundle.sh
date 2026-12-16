#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

python3 -I "$ROOT/scripts/version.py" >/dev/null
APP_DISPLAY_NAME="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleName' "$ROOT/scripts/Info.plist")"
EXECUTABLE="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$ROOT/scripts/Info.plist")"
SPARKLE_SDK="$(bash "$ROOT/scripts/fetch-sparkle.sh")"

echo "==> Building release binary..."
cargo build --release

mkdir -p "$ROOT/dist"
STAGING="$(mktemp -d "$ROOT/dist/.bundle.XXXXXX")"
DESTINATION="$ROOT/dist/${APP_DISPLAY_NAME}.app"
PREVIOUS="$STAGING/previous.app"
cleanup() {
  if [[ -d "$PREVIOUS" && ! -e "$DESTINATION" ]]; then
    mv "$PREVIOUS" "$DESTINATION"
  fi
  rm -rf "$STAGING"
}
trap cleanup EXIT

APP="$STAGING/${APP_DISPLAY_NAME}.app"
CONTENTS="$APP/Contents"
mkdir -p "$CONTENTS/MacOS" "$CONTENTS/Frameworks" "$CONTENTS/Resources"

echo "==> Packaging ${APP_DISPLAY_NAME}.app with Sparkle 2.10.0..."
cp "$ROOT/target/release/batchdiff" "$CONTENTS/MacOS/$EXECUTABLE"
chmod 755 "$CONTENTS/MacOS/$EXECUTABLE"
cp "$ROOT/scripts/batchdiff" "$CONTENTS/Resources/batchdiff"
chmod 755 "$CONTENTS/Resources/batchdiff"
cp "$ROOT/scripts/Info.plist" "$CONTENTS/Info.plist"

if [[ -f "$ROOT/assets/AppIcon.icns" ]]; then
  cp "$ROOT/assets/AppIcon.icns" "$CONTENTS/Resources/AppIcon.icns"
fi
if [[ -f "$ROOT/assets/Assets.car" ]]; then
  cp "$ROOT/assets/Assets.car" "$CONTENTS/Resources/Assets.car"
fi

# Embed Sparkle.framework (keeping symlinks intact)
/usr/bin/ditto "$SPARKLE_SDK/Sparkle.framework" "$CONTENTS/Frameworks/Sparkle.framework"
cp "$SPARKLE_SDK/LICENSE" "$CONTENTS/Resources/SPARKLE-LICENSE.txt"

# Supply Downloader.xpc sandbox entitlements & deep codesign (same as MonoTerm)
DOWNLOADER_ENTITLEMENTS="$STAGING/downloader-entitlements.plist"
python3 -I - "$DOWNLOADER_ENTITLEMENTS" <<'PY'
import plistlib
import sys
with open(sys.argv[1], "wb") as dst:
    plistlib.dump({"com.apple.security.app-sandbox": True, "com.apple.security.network.client": True}, dst)
PY

SIGNING_ARGS=(--force --sign "${CODE_SIGN_IDENTITY:--}")
if [[ "${CODE_SIGN_IDENTITY:--}" != - ]]; then
  SIGNING_ARGS+=(--options runtime --timestamp)
fi
sign_code() {
  case "$1" in
    */Downloader.xpc|*/Downloader.xpc/Contents/MacOS/Downloader)
      codesign "${SIGNING_ARGS[@]}" --entitlements "$DOWNLOADER_ENTITLEMENTS" "$1"
      ;;
    *)
      if codesign --display "$1" >/dev/null 2>&1; then
        codesign "${SIGNING_ARGS[@]}" --preserve-metadata=entitlements "$1"
      else
        codesign "${SIGNING_ARGS[@]}" "$1"
      fi
      ;;
  esac
}

while IFS= read -r -d '' FILE; do
  case "$(/usr/bin/file -b "$FILE")" in
    *Mach-O*)
      ARCHES="$(xcrun lipo -archs "$FILE")"
      if [[ "$ARCHES" != arm64 && " $ARCHES " == *" arm64 "* ]]; then
        xcrun lipo "$FILE" -thin arm64 -output "$FILE.thin"
        chmod "$(stat -f '%Lp' "$FILE")" "$FILE.thin"
        mv -f "$FILE.thin" "$FILE"
      fi
      sign_code "$FILE"
      ;;
  esac
done < <(find "$APP" -type f -print0)

while IFS= read -r -d '' BUNDLE; do
  sign_code "$BUNDLE"
done < <(find "$APP" -depth -type d \( -name '*.app' -o -name '*.xpc' -o -name '*.framework' \) -print0)

codesign --verify --deep --strict "$APP"

if [[ -e "$DESTINATION" ]]; then
  mv "$DESTINATION" "$PREVIOUS"
fi
mv "$APP" "$DESTINATION"
touch "$DESTINATION"
LSREGISTER=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
if [[ -x "$LSREGISTER" ]]; then
  "$LSREGISTER" -f "$DESTINATION" || true
fi
echo "==> Done: $DESTINATION"
