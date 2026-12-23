#!/usr/bin/env python3
"""Writes what Xcode needs to build Girens for the App Store, into `ios/store`.

    ios/make-store-project.py
    (cd ios/store && xcodegen generate)

The applications are built from `Package.swift` with xtool and
`build-macos.sh`; that is enough to run them, not to hand them to Apple,
who want an application as Xcode makes it: its icon in an asset catalog,
and signed for the store. So for the store an Xcode project is put around
the same package: `store/project.yml`, which XcodeGen turns into
`Girens.xcodeproj`. Run `build-core.sh` (and `build-core.sh --macos`)
before building it. Needs a Mac; the pipeline does this
(`.github/workflows/deliver.yml`).
"""
import importlib.util
import json
import plistlib
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
STORE = HERE / "store"
# Apple's team of Gerben Droogers, which the applications are signed for.
TEAM = "68TXJMQZH4"


def mac_icon() -> Image.Image:
    spec = importlib.util.spec_from_file_location("make_icns", HERE / "make-icns.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.mac_icon()


def icons() -> None:
    """The icon of both, as the asset catalogs Xcode compiles."""
    phone = STORE / "ios/Assets.xcassets/AppIcon.appiconset"
    phone.mkdir(parents=True, exist_ok=True)
    # Apple refuses an icon that is see-through anywhere.
    Image.open(HERE / "Icon.png").convert("RGB").resize((1024, 1024), Image.LANCZOS).save(phone / "icon.png")
    (phone / "Contents.json").write_text(json.dumps({
        "images": [{"filename": "icon.png", "idiom": "universal", "platform": "ios", "size": "1024x1024"}],
        "info": {"author": "xcode", "version": 1},
    }, indent=2))

    mac = STORE / "macos/Assets.xcassets/AppIcon.appiconset"
    mac.mkdir(parents=True, exist_ok=True)
    drawn = mac_icon()
    images = []
    for points in (16, 32, 128, 256, 512):
        for scale in (1, 2):
            name = f"icon_{points}x{points}@{scale}x.png"
            drawn.resize((points * scale, points * scale), Image.LANCZOS).save(mac / name)
            images.append({"filename": name, "idiom": "mac", "scale": f"{scale}x", "size": f"{points}x{points}"})
    (mac / "Contents.json").write_text(json.dumps(
        {"images": images, "info": {"author": "xcode", "version": 1}}, indent=2))
    for catalog in (phone.parent, mac.parent):
        (catalog / "Contents.json").write_text(json.dumps({"info": {"author": "xcode", "version": 1}}, indent=2))


def property_lists() -> None:
    """Info.plist of both, with what xtool and `build-macos.sh` add by themselves."""
    with open(HERE / "Info.plist", "rb") as file:
        phone = plistlib.load(file)
    phone.update({
        "CFBundleDevelopmentRegion": "en",
        "CFBundleDisplayName": "Girens",
        "CFBundleExecutable": "$(EXECUTABLE_NAME)",
        "CFBundleIdentifier": "$(PRODUCT_BUNDLE_IDENTIFIER)",
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleName": "Girens",
        "CFBundlePackageType": "APPL",
        "CFBundleIconName": "AppIcon",
        "LSRequiresIPhoneOS": True,
        # No picture while the app starts, as SwiftUI draws at once.
        "UILaunchScreen": {},
    })
    phone.setdefault("CFBundleVersion", "1")
    (STORE / "ios").mkdir(parents=True, exist_ok=True)
    with open(STORE / "ios/Info.plist", "wb") as file:
        plistlib.dump(phone, file)

    with open(HERE / "Info-macos.plist", "rb") as file:
        mac = plistlib.load(file)
    mac.pop("CFBundleIconFile", None)
    mac.update({
        "CFBundleExecutable": "$(EXECUTABLE_NAME)",
        "CFBundleIdentifier": "$(PRODUCT_BUNDLE_IDENTIFIER)",
        "CFBundleIconName": "AppIcon",
    })
    (STORE / "macos").mkdir(parents=True, exist_ok=True)
    with open(STORE / "macos/Info.plist", "wb") as file:
        plistlib.dump(mac, file)


PROJECT = f"""\
# Written by make-store-project.py: change it there.
name: Girens
options:
  createIntermediateGroups: true
  deploymentTarget:
    iOS: "17.0"
    macOS: "15.0"
packages:
  Girens:
    path: ..
settings:
  base:
    DEVELOPMENT_TEAM: {TEAM}
    PRODUCT_BUNDLE_IDENTIFIER: nl.g4d.Girens
    PRODUCT_NAME: Girens
    ASSETCATALOG_COMPILER_APPICON_NAME: AppIcon
    GENERATE_INFOPLIST_FILE: NO
    ENABLE_USER_SCRIPT_SANDBOXING: NO
    # The core is built for Apple's own processor only.
    ARCHS: arm64
    ONLY_ACTIVE_ARCH: NO
targets:
  Girens-iOS:
    type: application
    platform: iOS
    # The application itself is the package; Xcode wants a file of its own.
    sources:
      - path: empty.c
      - path: ios/Assets.xcassets
    dependencies:
      - package: Girens
        product: Girens
    settings:
      base:
        INFOPLIST_FILE: ios/Info.plist
        CODE_SIGN_ENTITLEMENTS: ../Girens.entitlements
        TARGETED_DEVICE_FAMILY: "1,2"
        LD_RUNPATH_SEARCH_PATHS: "$(inherited) @executable_path/Frameworks"
    scheme: {{}}
  Girens-macOS:
    type: application
    platform: macOS
    sources:
      - path: empty.c
      - path: macos/Assets.xcassets
    dependencies:
      - package: Girens
        product: Girens
    settings:
      base:
        INFOPLIST_FILE: macos/Info.plist
        CODE_SIGN_ENTITLEMENTS: ../Girens-macos-store.entitlements
        LD_RUNPATH_SEARCH_PATHS: "$(inherited) @executable_path/../Frameworks"
    scheme: {{}}
"""


def main() -> None:
    STORE.mkdir(exist_ok=True)
    (STORE / "empty.c").write_text("// The application is the package `Girens`; this file is for Xcode.\n")
    icons()
    property_lists()
    (STORE / "project.yml").write_text(PROJECT)
    print(f"What Xcode needs is in {STORE}; run `xcodegen generate` there")


if __name__ == "__main__":
    main()
