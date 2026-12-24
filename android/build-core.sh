#!/bin/sh
# Builds what the Android app has in common with the other interfaces of
# Girens: girens-bridge as a library for each ABI, and the Kotlin file to
# call it with. Gradle runs this before it builds the app.
#
#     android/build-core.sh [--debug]
#
# It needs cargo with the Android targets (`rustup target add
# aarch64-linux-android`) and the NDK, which is looked for in
# $ANDROID_NDK_HOME, else the newest one of the SDK in $ANDROID_HOME or
# `local.properties`. $GIRENS_ABIS chooses the ABIs (default: arm64-v8a).
set -eu

cd "$(dirname "$0")/.."
profile=release
[ "${1:-}" = "--debug" ] && profile=debug
# The libmpv the app is built with; the same as in `app/build.gradle.kts`.
mpv_version=1.1.0
# The oldest Android the app runs on.
api=26

ndk="${ANDROID_NDK_HOME:-}"
if [ -z "$ndk" ]; then
    sdk="${ANDROID_HOME:-$(sed -n 's/^sdk\.dir=//p' android/local.properties 2>/dev/null)}"
    ndk="$(ls -d "$sdk"/ndk/* 2>/dev/null | sort -V | tail -n 1)"
fi
[ -d "$ndk" ] || { echo "No Android NDK found: set ANDROID_NDK_HOME" >&2; exit 1; }
bin="$(ls -d "$ndk"/toolchains/llvm/prebuilt/*/bin | head -n 1)"

work=android/.core
aar="$work/libmpv-$mpv_version.aar"
if [ ! -d "$work/mpv-$mpv_version" ]; then
    mkdir -p "$work"
    curl -sSfL -o "$aar" \
        "https://repo1.maven.org/maven2/dev/jdtech/mpv/libmpv/$mpv_version/libmpv-$mpv_version.aar"
    unzip -qo "$aar" 'jni/*' -d "$work/mpv-$mpv_version"
fi

for abi in ${GIRENS_ABIS:-arm64-v8a}; do
    case "$abi" in
        arm64-v8a) target=aarch64-linux-android ;;
        armeabi-v7a) target=armv7-linux-androideabi ;;
        x86_64) target=x86_64-linux-android ;;
        x86) target=i686-linux-android ;;
        *) echo "Unknown ABI $abi" >&2; exit 1 ;;
    esac
    clang="$target"
    [ "$abi" = armeabi-v7a ] && clang=armv7a-linux-androideabi
    env_name="$(echo "$target" | tr 'a-z-' 'A-Z_')"
    low_name="$(echo "$target" | tr '-' '_')"
    export "CARGO_TARGET_${env_name}_LINKER=$bin/$clang$api-clang"
    export "CARGO_TARGET_${env_name}_RUSTFLAGS=-L $PWD/$work/mpv-$mpv_version/jni/$abi"
    export "CC_$low_name=$bin/$clang$api-clang"
    export "CXX_$low_name=$bin/$clang$api-clang++"
    export "AR_$low_name=$bin/llvm-ar"
    export ANDROID_NDK_HOME="$ndk" ANDROID_NDK_ROOT="$ndk"
    # For 32 bits the bindings of libmpv are made here, from its headers:
    # those are read as the NDK would.
    export "BINDGEN_EXTRA_CLANG_ARGS_$low_name=--target=$clang$api --sysroot=$(dirname "$bin")/sysroot"
    if [ "$profile" = release ]; then
        cargo build -p girens-bridge --target "$target" --release
    else
        cargo build -p girens-bridge --target "$target"
    fi
    target_dir="${CARGO_TARGET_DIR:-target}"
    library="$target_dir/$target/$profile/libgirens_bridge.so"
    mkdir -p "android/app/src/main/jniLibs/$abi"
    cp "$library" "android/app/src/main/jniLibs/$abi/"
done

# The same for every ABI, so the last library will do.
cargo run -q -p girens-bridge --features cli --bin uniffi-bindgen -- \
    generate --library "$library" --language kotlin --no-format \
    --config crates/girens-bridge/uniffi.toml --out-dir android/app/src/generated/kotlin
echo "The core for Android is built ($profile)"
