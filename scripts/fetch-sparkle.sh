#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="2.10.0"
SHA256="c2bf58aa8387266ac179357b1415d6f2635f044da8be41042af32425dae6da0c"
URL="https://github.com/sparkle-project/Sparkle/releases/download/$VERSION/Sparkle-$VERSION.tar.xz"
CACHE="$ROOT/target/sparkle"
PATHFILE="$CACHE/sdk-path"
cd "$ROOT"

validate_sdk() {
  python3 -I - "$1" "$VERSION" <<'PY'
from pathlib import Path
import plistlib
import sys

sdk = Path(sys.argv[1])
try:
    with (sdk / "Sparkle.framework/Resources/Info.plist").open("rb") as source:
        info = plistlib.load(source)
    valid = (info.get("CFBundleIdentifier") == "org.sparkle-project.Sparkle"
             and info.get("CFBundleShortVersionString") == sys.argv[2]
             and (sdk / "Sparkle.framework/Sparkle").is_file()
             and (sdk / "LICENSE").is_file())
except (OSError, ValueError, plistlib.InvalidFileException):
    valid = False
if not valid:
    raise SystemExit(f"Expected the Sparkle {sys.argv[2]} framework and LICENSE in {sdk}.")
PY
}

if [[ -n "${SPARKLE_SDK_DIR:-}" ]]; then
  SDK="$(cd "$SPARKLE_SDK_DIR" && pwd -P)"
  validate_sdk "$SDK"
  printf '%s\n' "$SDK"
  exit 0
fi

# Reuse local verified Sparkle 2.10.0 cache if already present in this repo or sibling Personal GPUI repos
for candidate_pathfile in \
  "$PATHFILE" \
  "$ROOT/../MonoTerm/target/sparkle/sdk-path" \
  "$ROOT/../FourQuadrants-GPUI/target/sparkle/sdk-path"; do
  if [[ -f "$candidate_pathfile" ]]; then
    SDK="$(<"$candidate_pathfile")"
    if [[ -f "$SDK/.verified-sha256" && "$(<"$SDK/.verified-sha256")" == "$SHA256" ]] && validate_sdk "$SDK" 2>/dev/null; then
      printf '%s\n' "$SDK"
      exit 0
    fi
  fi
done

mkdir -p "$CACHE"
DOWNLOAD="$(mktemp -d "$CACHE/download.XXXXXX")"
SDK="$(mktemp -d "$CACHE/sdk.XXXXXX")"
COMPLETE=false
cleanup() {
  rm -rf "$DOWNLOAD"
  if [[ "$COMPLETE" != true ]]; then
    rm -rf "$SDK"
  fi
}
trap cleanup EXIT

ARCHIVE="$DOWNLOAD/Sparkle-$VERSION.tar.xz"
curl --fail --location --silent --show-error --retry 3 \
  --proto '=https' --proto-redir '=https' --output "$ARCHIVE" "$URL"
ACTUAL_SHA256="$(shasum -a 256 "$ARCHIVE" | awk '{print $1}')"
if [[ "$ACTUAL_SHA256" != "$SHA256" ]]; then
  printf '%s\n' "Sparkle $VERSION archive SHA256 mismatch." >&2
  exit 1
fi
/usr/bin/tar -xf "$ARCHIVE" -C "$SDK"
validate_sdk "$SDK"
printf '%s\n' "$SHA256" > "$SDK/.verified-sha256"
printf '%s\n' "$SDK" > "$PATHFILE"
COMPLETE=true
printf '%s\n' "$SDK"
