#!/bin/sh
# Builds what the iOS app has in common with the other interfaces of
# Girens: girens-bridge as a static library for the iPhone, and the Swift
# file to call it with. Run it before `xtool dev`. With `--macos` it
# builds the library for the Mac, before `build-macos.sh`.
#
#     ios/build-core.sh [--macos | --simulator | --watch] [--debug] [--system-http]
#
# With `--simulator` it builds the library for the simulator of an iPhone on
# a Mac, in the place of the one for an iPhone itself.
#
# With `--watch` it builds the library for an Apple Watch, for the app on
# the watch to reach a server by itself: for the newer watches only (the
# ones watchOS 26 runs on as `arm64`), there is no core for the older.
# `make-store-project.py --watch` puts it in when it is there.
#
# It needs cargo with the target `aarch64-apple-ios`, a clang that builds
# for iOS (that of the Swift toolchain will do) in $CC_aarch64_apple_ios
# and the iPhoneOS SDK in $SDKROOT, which `xtool sdk install` took out of
# Xcode.
set -eu

cd "$(dirname "$0")/.."
profile=release
target=aarch64-apple-ios
platform=iPhoneOS
lib=lib
features=
for option in "$@"; do
    case "$option" in
    --debug) profile=debug ;;
    # The requests of the core through those of the system, as on a watch.
    --system-http) features="--features system-http" ;;
    --macos)
        target=aarch64-apple-darwin
        platform=MacOSX
        lib=lib-macos
        ;;
    --watch)
        target=aarch64-apple-watchos
        platform=WatchOS
        lib=lib-watch
        ;;
    --simulator)
        target=aarch64-apple-ios-sim
        platform=iPhoneSimulator
        ;;
    esac
done
if [ "$(uname)" = Darwin ]; then
    # On a Mac, Xcode has the SDK of every system, and what is built finds
    # its own: one that is named here would also be used for what is built
    # for the Mac itself along the way.
    unset SDKROOT
elif [ "$platform" = WatchOS ]; then
    # There is no SDK of a watch but on a Mac. With that of an iPhone the
    # core builds, which is enough to see that it does: nothing links it.
    SDKROOT="$HOME/.swiftpm/swift-sdks/darwin.artifactbundle/Developer/Platforms/iPhoneOS.platform/Developer/SDKs/iPhoneOS.sdk"
    export SDKROOT
    export CC_aarch64_apple_watchos="${CC_aarch64_apple_watchos:-${CC_aarch64_apple_ios:-clang}}"
    export AR_aarch64_apple_watchos="${AR_aarch64_apple_watchos:-${AR_aarch64_apple_ios:-llvm-ar}}"
    export CFLAGS_aarch64_apple_watchos="-isysroot $SDKROOT"
else
    export SDKROOT="${SDKROOT:-$HOME/.swiftpm/swift-sdks/darwin.artifactbundle/Developer/Platforms/$platform.platform/Developer/SDKs/$platform.sdk}"
fi
# The oldest iOS and macOS the app runs on; the same as in `Package.swift`.
export IPHONEOS_DEPLOYMENT_TARGET=17.0
export MACOSX_DEPLOYMENT_TARGET=15.0
# The first watchOS with watches that are `arm64`.
export WATCHOS_DEPLOYMENT_TARGET=26.0

# Only the static library: the dynamic one would need a linker for Apple's systems.
if [ "$profile" = release ]; then
    cargo rustc -p girens-bridge $features --lib --crate-type staticlib --target "$target" --release
else
    cargo rustc -p girens-bridge $features --lib --crate-type staticlib --target "$target"
fi
target_dir="${CARGO_TARGET_DIR:-target}"
library="$target_dir/$target/$profile/libgirens_bridge.a"
mkdir -p "ios/.core/$lib" ios/.core/bindings ios/Sources/girens_bridgeFFI/include
cp "$library" "ios/.core/$lib/"

cargo run -q -p girens-bridge --features cli --bin uniffi-bindgen -- \
    generate --library "$library" --language swift --out-dir ios/.core/bindings
cp ios/.core/bindings/girens_bridgeFFI.h ios/Sources/girens_bridgeFFI/include/
mkdir -p ios/Sources/Girens/Generated
cp ios/.core/bindings/girens_bridge.swift ios/Sources/Girens/Generated/
python3 ios/make-strings.py >/dev/null
echo "The core for $platform is built ($profile)"
