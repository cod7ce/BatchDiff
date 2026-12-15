#!/usr/bin/env bash
set +x
set +a
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ "$#" -lt 1 || "$#" -gt 2 || ( "$#" == 2 && "$2" != --skip-build ) ]]; then
  printf '%s\n' 'Usage: bash scripts/package-release.sh BASE_URL [--skip-build]' >&2
  printf '%s\n' 'Example: bash scripts/package-release.sh https://github.com/cod7ce/BatchDiff/releases/download/v0.1.0' >&2
  exit 1
fi
cd "$ROOT"
BASE_URL="$1"
{ unset PRIVATE_KEY; PRIVATE_KEY="${SPARKLE_PRIVATE_KEY:-}"; unset SPARKLE_PRIVATE_KEY; }
WORK=""
cleanup() {
  unset PRIVATE_KEY
  if [[ -n "$WORK" ]]; then rm -rf "$WORK"; fi
}
trap cleanup EXIT

VERSION="$(python3 -I "$ROOT/scripts/version.py" --release)"
RELEASE_ROOT="$ROOT/dist/releases"
OUTPUT="$RELEASE_ROOT/$VERSION"
if [[ -e "$OUTPUT" ]]; then
  printf '%s\n' "Release output already exists: $OUTPUT" >&2
  exit 1
fi

mkdir -p "$ROOT/target/release-module-cache"
SIGN_TOOL=(xcrun swift -module-cache-path "$ROOT/target/release-module-cache" "$ROOT/scripts/update-key.swift")
PUBLIC_KEY="$(/usr/libexec/PlistBuddy -c 'Print :SUPublicEDKey' "$ROOT/scripts/Info.plist")"
if [[ -n "$PRIVATE_KEY" ]]; then
  SIGNING_PUBLIC_KEY="$(printf '%s\n' "$PRIVATE_KEY" | "${SIGN_TOOL[@]}" public --private-key-stdin)"
else
  SIGNING_PUBLIC_KEY="$("${SIGN_TOOL[@]}" public --existing)"
fi
if [[ "$SIGNING_PUBLIC_KEY" != "$PUBLIC_KEY" ]]; then
  printf '%s\n' 'The signing key does not match SUPublicEDKey in scripts/Info.plist.' >&2
  exit 1
fi

if [[ "${2:-}" != --skip-build ]]; then
  bash "$ROOT/scripts/bundle.sh"
fi

APP_NAME="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleName' "$ROOT/scripts/Info.plist")"
APP="$ROOT/dist/$APP_NAME.app"
python3 -I "$ROOT/scripts/version.py" --release --bundle "$APP" >/dev/null
codesign --verify --deep --strict "$APP"

mkdir -p "$RELEASE_ROOT"
WORK="$(mktemp -d "$RELEASE_ROOT/.package.XXXXXX")"
ARCHIVE_NAME="BatchDiff-ONES-$VERSION-arm64.zip"
ARCHIVE="$WORK/$ARCHIVE_NAME"
/usr/bin/ditto -c -k --sequesterRsrc --keepParent "$APP" "$ARCHIVE"

if [[ -n "$PRIVATE_KEY" ]]; then
  SIGNATURE="$(printf '%s\n' "$PRIVATE_KEY" | "${SIGN_TOOL[@]}" sign "$ARCHIVE" --private-key-stdin)"
else
  SIGNATURE="$("${SIGN_TOOL[@]}" sign "$ARCHIVE")"
fi
unset PRIVATE_KEY
"${SIGN_TOOL[@]}" verify "$ARCHIVE" "$SIGNATURE" "$PUBLIC_KEY"

python3 -I - "$APP/Contents/Info.plist" "$BASE_URL" "$ARCHIVE" "$SIGNATURE" "$WORK/appcast.xml" "$WORK/SHA256SUMS" <<'PY'
import datetime
import email.utils
import hashlib
from pathlib import Path
import plistlib
import sys
from urllib.parse import quote
import xml.etree.ElementTree as ET

plist_path, base_url, archive_path, signature, appcast_path, checksums_path = sys.argv[1:]
with open(plist_path, "rb") as source:
    info = plistlib.load(source)
archive = Path(archive_path)
sparkle = "http://www.andymatuschak.org/xml-namespaces/sparkle"
ET.register_namespace("sparkle", sparkle)
rss = ET.Element("rss", {"version": "2.0"})
channel = ET.SubElement(rss, "channel")
ET.SubElement(channel, "title").text = f"{info['CFBundleDisplayName']} Updates"
ET.SubElement(channel, "link").text = info["SUFeedURL"]
ET.SubElement(channel, "description").text = f"{info['CFBundleDisplayName']} for Apple Silicon Macs"
ET.SubElement(channel, "language").text = "en"
item = ET.SubElement(channel, "item")
ET.SubElement(item, "title").text = f"{info['CFBundleDisplayName']} {info['CFBundleShortVersionString']}"
ET.SubElement(item, "pubDate").text = email.utils.format_datetime(datetime.datetime.now(datetime.timezone.utc))
ET.SubElement(item, f"{{{sparkle}}}version").text = info["CFBundleVersion"]
ET.SubElement(item, f"{{{sparkle}}}shortVersionString").text = info["CFBundleShortVersionString"]
ET.SubElement(item, f"{{{sparkle}}}minimumSystemVersion").text = info["LSMinimumSystemVersion"]
ET.SubElement(item, f"{{{sparkle}}}hardwareRequirements").text = "arm64"
ET.SubElement(item, "enclosure", {
    "url": base_url.rstrip("/") + "/" + quote(archive.name),
    "length": str(archive.stat().st_size),
    "type": "application/octet-stream",
    f"{{{sparkle}}}edSignature": signature,
    f"{{{sparkle}}}os": "macos",
})
ET.indent(rss, space="  ")
ET.ElementTree(rss).write(appcast_path, encoding="utf-8", xml_declaration=True)
digest = hashlib.sha256()
with archive.open("rb") as source:
    for block in iter(lambda: source.read(1024 * 1024), b""):
        digest.update(block)
Path(checksums_path).write_text(f"{digest.hexdigest()}  {archive.name}\n", encoding="utf-8")
PY

mv "$WORK" "$OUTPUT"
WORK=""
printf '%s\n' "Created release artifacts in $OUTPUT" "Archive: $ARCHIVE_NAME" "Appcast: appcast.xml" "Checksums: SHA256SUMS"
