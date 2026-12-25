#!/usr/bin/env python3
"""Writes what Xcode needs to build Girens for the App Store, into `ios/store`.

    ios/make-store-project.py [--watch]
    (cd ios/store && xcodegen generate)

The applications are built from `Package.swift` with xtool and
`build-macos.sh`; that is enough to run them, not to hand them to Apple,
who want an application as Xcode makes it: its icon in an asset catalog,
and signed for the store. So for the store an Xcode project is put around
the same package: `store/project.yml`, which XcodeGen turns into
`Girens.xcodeproj`. Run `build-core.sh` (and `build-core.sh --macos`)
before building it. Needs a Mac; the pipeline does this
(`.github/workflows/deliver.yml`).

The app for an Apple Watch (`ios/Watch`) is built by Xcode only: it is a
target of this project, with the tests of its pages (`ios/WatchTests`).
With `--watch` it goes into the app for the iPhone, which is how a watch
gets it.
"""
import importlib.util
import json
import plistlib
import sys
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
STORE = HERE / "store"
# Apple's team of Gerben Droogers, which the applications are signed for.
TEAM = "68TXJMQZH4"
PHONE_ID = "nl.g4d.Girens"
# What Apple asks of the app on a watch: the name of the one on the iPhone, and more.
WATCH_ID = PHONE_ID + ".watchkitapp"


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
    # A watch cuts its icon round out of the same square.
    watch = STORE / "watch/Assets.xcassets/AppIcon.appiconset"
    watch.mkdir(parents=True, exist_ok=True)
    Image.open(HERE / "Icon.png").convert("RGB").resize((1024, 1024), Image.LANCZOS).save(watch / "icon.png")
    (watch / "Contents.json").write_text(json.dumps({
        "images": [{"filename": "icon.png", "idiom": "universal", "platform": "watchos", "size": "1024x1024"}],
        "info": {"author": "xcode", "version": 1},
    }, indent=2))
    for catalog in (phone.parent, mac.parent, watch.parent):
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

    # The app on the watch carries the version and the build of the one on
    # the iPhone: Apple takes the two only when they are the same.
    watch = {
        "CFBundleDevelopmentRegion": "en",
        "CFBundleDisplayName": "Girens",
        "CFBundleExecutable": "$(EXECUTABLE_NAME)",
        "CFBundleIdentifier": "$(PRODUCT_BUNDLE_IDENTIFIER)",
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleName": "Girens",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": phone["CFBundleShortVersionString"],
        "CFBundleVersion": phone["CFBundleVersion"],
        "CFBundleLocalizations": phone["CFBundleLocalizations"],
        "CFBundleIconName": "AppIcon",
        # An app of its own, not one with an extension as before watchOS 7.
        "WKApplication": True,
        "WKCompanionAppBundleIdentifier": PHONE_ID,
        # What the watch carries goes on playing with the wrist down.
        "UIBackgroundModes": ["audio"],
        # A newer watch reaches the server itself, which may be one at
        # home that has no certificate: as the app on the iPhone.
        "NSAppTransportSecurity": phone.get("NSAppTransportSecurity", {}),
        "ITSAppUsesNonExemptEncryption": False,
    }
    (STORE / "watch").mkdir(parents=True, exist_ok=True)
    with open(STORE / "watch/Info.plist", "wb") as file:
        plistlib.dump(watch, file)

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
    watchOS: "10.0"
packages:
  Girens:
    path: ..
  WatchLink:
    path: ../WatchLink
settings:
  base:
    DEVELOPMENT_TEAM: {TEAM}
    PRODUCT_BUNDLE_IDENTIFIER: {PHONE_ID}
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
{{embedded}}    settings:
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
  # The app on an Apple Watch: pages of its own on what `WatchLink` tells.
  Girens-watchOS:
    type: application
    platform: watchOS
    sources:
      - path: ../Watch
        excludes:
          - texts
      - path: watch/Assets.xcassets
{{core_sources}}    dependencies:
      - package: WatchLink
    settings:
      base:
{{core_settings}}        PRODUCT_BUNDLE_IDENTIFIER: {WATCH_ID}
        PRODUCT_NAME: GirensWatch
        INFOPLIST_FILE: watch/Info.plist
        SDKROOT: watchos
        TARGETED_DEVICE_FAMILY: "4"
        # Every watch: the base names the one processor the core is built for.
        ARCHS: "$(ARCHS_STANDARD)"
        SWIFT_VERSION: "5.0"
        # It is installed as a part of the app for the iPhone.
        SKIP_INSTALL: YES
    scheme:
      testTargets:
        - Girens-watchOS-Tests
  Girens-watchOS-Tests:
    type: bundle.ui-testing
    platform: watchOS
    sources:
      - path: ../WatchTests
    dependencies:
      - target: Girens-watchOS
    settings:
      base:
        PRODUCT_BUNDLE_IDENTIFIER: {WATCH_ID}.tests
        PRODUCT_NAME: GirensWatchTests
        GENERATE_INFOPLIST_FILE: YES
        SDKROOT: watchos
        TARGETED_DEVICE_FAMILY: "4"
        ARCHS: "$(ARCHS_STANDARD)"
        SWIFT_VERSION: "5.0"
        TEST_TARGET_NAME: Girens-watchOS
"""

# The core of Girens in the app for the watch, for the watches it is built
# for (`build-core.sh --watch`): the newer ones, which are `arm64`. They
# reach a server by themselves. An older watch, and a simulator, get the
# app without it and ask the iPhone everything.
CORE_SOURCES = """\
      - path: ../Sources/Girens/Generated/girens_bridge.swift
      - path: ../Sources/Girens/SystemHttp.swift
      - path: ../Sources/Girens/WatchBrowse.swift
"""
CORE_SETTINGS = """\
        SWIFT_OBJC_BRIDGING_HEADER: ../Sources/girens_bridgeFFI/include/girens_bridgeFFI.h
        EXCLUDED_SOURCE_FILE_NAMES: "girens_bridge.swift SystemHttp.swift WatchBrowse.swift"
        "EXCLUDED_SOURCE_FILE_NAMES[sdk=watchos*][arch=arm64]": ""
        "SWIFT_ACTIVE_COMPILATION_CONDITIONS[sdk=watchos*][arch=arm64]": "$(inherited) CORE"
        "OTHER_LDFLAGS[sdk=watchos*][arch=arm64]": "$(inherited) -lgirens_bridge -liconv -framework Security -framework CoreFoundation"
        LIBRARY_SEARCH_PATHS: "$(inherited) $(SRCROOT)/../.core/lib-watch"
"""

# How the app for the iPhone carries the one for the watch.
EMBEDDED = """\
      - target: Girens-watchOS
        embed: true
        codeSign: false
        copy:
          destination: productsDirectory
          subpath: $(CONTENTS_FOLDER_PATH)/Watch
"""


def main() -> None:
    STORE.mkdir(exist_ok=True)
    (STORE / "empty.c").write_text("// The application is the package `Girens`; this file is for Xcode.\n")
    icons()
    property_lists()
    watch = "--watch" in sys.argv[1:]
    core = watch and (HERE / ".core/lib-watch/libgirens_bridge.a").exists()
    (STORE / "project.yml").write_text(
        PROJECT.replace("{embedded}", EMBEDDED if watch else "")
        .replace("{core_sources}", CORE_SOURCES if core else "")
        .replace("{core_settings}", CORE_SETTINGS if core else "")
    )
    if watch:
        print("The app for the watch has the core" if core else "The app for the watch has no core: it was not built")
    print(f"What Xcode needs is in {STORE}; run `xcodegen generate` there")


if __name__ == "__main__":
    main()
