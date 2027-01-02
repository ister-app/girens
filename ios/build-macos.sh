#!/bin/sh
# Builds the application for the Mac, on Linux or on a Mac: `Girens.app`
# in `ios/macos/`. Run `build-core.sh --macos` before it, and on a Mac
# `build-server.sh` to have the Ister server in it.
#
#     ios/build-macos.sh [--debug]
#
# It needs the Swift toolchain with the SDK of Apple that `xtool sdk
# install` took out of Xcode (see README.md). The program is signed by the
# linker only, which is enough to run it on the Mac it is copied to.
set -eu

cd "$(dirname "$0")"
profile=release
[ "${1:-}" = "--debug" ] && profile=debug

# On a Mac the SDK is that of Xcode, and Swift finds it by itself.
sdk="--swift-sdk arm64-apple-macosx"
[ "$(uname)" = Darwin ] && sdk="--arch arm64"
# shellcheck disable=SC2086  # $sdk is two words on purpose
GIRENS_MACOS=1 swift build $sdk --build-system native \
    --scratch-path .build-macos-app -c "$profile" --product Girens
built=".build-macos-app/arm64-apple-macosx/$profile"

app=macos/Girens.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$built/Girens" "$app/Contents/MacOS/Girens"
cp Info-macos.plist "$app/Contents/Info.plist"
# The texts; `Platform.swift` looks for them here.
cp -R "$built/Girens_Girens.bundle" "$app/Contents/Resources/"
# The Ister server the app can start on this Mac, when `build-server.sh`
# built one; without it the app does not offer to.
if [ -f .server/.built ]; then
    cp -R .server "$app/Contents/Helpers"
    rm "$app/Contents/Helpers/.built"
fi
python3 make-icns.py "$app/Contents/Resources/Girens.icns"
printf 'APPL????' > "$app/Contents/PkgInfo"
echo "The application for the Mac is in ios/$app ($profile)"
