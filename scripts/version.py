#!/usr/bin/env python3
"""Validate BatchDiff · ONES app and Sparkle update metadata and print Cargo version."""

import argparse
import base64
import binascii
from pathlib import Path
import plistlib
import re
import tomllib

ROOT = Path(__file__).resolve().parent.parent
FEED_URL = "https://github.com/cod7ce/BatchDiff/releases/latest/download/appcast.xml"
BUNDLE_ID = "local.batchdiff.app"
APP_NAME = "BatchDiff · ONES"


def fail(message):
    raise SystemExit(message)


def read_plist(path):
    try:
        with path.open("rb") as source:
            info = plistlib.load(source)
    except (OSError, ValueError, plistlib.InvalidFileException) as error:
        fail(f"Cannot read {path}: {error}")
    if not isinstance(info, dict):
        fail(f"{path}: expected a plist dictionary.")
    return info


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--release", action="store_true", help="require a configured update public key")
    parser.add_argument("--bundle", type=Path, help="also validate an existing .app")
    args = parser.parse_args()

    with (ROOT / "Cargo.toml").open("rb") as source:
        manifest = tomllib.load(source)
    version = manifest.get("package", {}).get("version", "")
    if not isinstance(version, str) or not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        fail("Cargo.toml must declare a semver package version.")

    source_path = ROOT / "scripts/Info.plist"
    source_info = read_plist(source_path)
    plists = [(source_path, source_info)]
    if args.bundle:
        plists.append((args.bundle / "Contents/Info.plist", read_plist(args.bundle / "Contents/Info.plist")))

    expected = {
        "CFBundleShortVersionString": version,
        "CFBundleVersion": version,
        "CFBundleIdentifier": BUNDLE_ID,
        "CFBundleExecutable": APP_NAME,
        "CFBundleName": APP_NAME,
        "CFBundleDisplayName": APP_NAME,
        "SUFeedURL": FEED_URL,
        "LSMinimumSystemVersion": "14.0",
        "SUEnableAutomaticChecks": False,
        "SUAutomaticallyUpdate": False,
        "SUSendProfileInfo": False,
        "SUEnableInstallerLauncherService": True,
    }
    for path, info in plists:
        for key, value in expected.items():
            if info.get(key) != value or type(info.get(key)) is not type(value):
                fail(f"{path}: {key} must equal {value!r}.")
        if args.release:
            encoded = info.get("SUPublicEDKey", "")
            try:
                key = base64.b64decode(encoded, validate=True)
            except (ValueError, TypeError, binascii.Error):
                key = b""
            if len(key) != 32 or not any(key) or base64.b64encode(key).decode("ascii") != encoded:
                fail(f"{path}: SUPublicEDKey must contain a base64-encoded 32-byte Ed25519 public key.")
    print(version)


if __name__ == "__main__":
    main()
