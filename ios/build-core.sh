#!/bin/sh
# Builds what the iOS app has in common with the other interfaces of
# Girens: girens-bridge as a static library for the iPhone, and the Swift
# file to call it with. Run it before `xtool dev`.
#
#     ios/build-core.sh [--debug]
#
# It needs cargo with the target `aarch64-apple-ios`, a clang that builds
# for iOS (that of the Swift toolchain will do) in $CC_aarch64_apple_ios
# and the iPhoneOS SDK in $SDKROOT, which `xtool sdk install` took out of
# Xcode.
set -eu

cd "$(dirname "$0")/.."
profile=release
[ "${1:-}" = "--debug" ] && profile=debug
target=aarch64-apple-ios
export SDKROOT="${SDKROOT:-$HOME/.swiftpm/swift-sdks/darwin.artifactbundle/Developer/Platforms/iPhoneOS.platform/Developer/SDKs/iPhoneOS.sdk}"
# The oldest iOS the app runs on; the same as in `Package.swift`.
export IPHONEOS_DEPLOYMENT_TARGET=17.0

# Only the static library: the dynamic one would need a linker for iOS.
if [ "$profile" = release ]; then
    cargo rustc -p girens-bridge --lib --crate-type staticlib --target "$target" --release
else
    cargo rustc -p girens-bridge --lib --crate-type staticlib --target "$target"
fi
target_dir="${CARGO_TARGET_DIR:-target}"
library="$target_dir/$target/$profile/libgirens_bridge.a"
mkdir -p ios/.core/lib ios/.core/bindings
cp "$library" ios/.core/lib/

cargo run -q -p girens-bridge --features cli --bin uniffi-bindgen -- \
    generate --library "$library" --language swift --out-dir ios/.core/bindings
cp ios/.core/bindings/girens_bridgeFFI.h ios/Sources/girens_bridgeFFI/include/
mkdir -p ios/Sources/Girens/Generated
cp ios/.core/bindings/girens_bridge.swift ios/Sources/Girens/Generated/
python3 ios/make-strings.py >/dev/null
echo "The core for iOS is built ($profile)"
