#!/bin/sh
# Checks that the app for the iPhone carries the one for an Apple Watch as
# Apple wants it, before it is handed in: what is wrong here is otherwise
# only found by Apple, or by a watch that does not get the app.
#
#     ci/check-watch-package.sh <Girens.app> [--core]
#
# With `--core` it also has to carry the core of Girens for the newer
# watches, which reach a server by themselves.
set -eu

app=${1:?usage: ci/check-watch-package.sh <Girens.app> [--core]}
core=${2:-}
fail() { echo "::error::watch: $*"; exit 1; }
read_key() { /usr/libexec/PlistBuddy -c "Print :$2" "$1/Info.plist" 2>/dev/null || true; }

set -- "$app"/Watch/*.app
[ -d "$1" ] || fail "no app for the watch in $app/Watch"
[ $# -eq 1 ] || fail "more than one app in $app/Watch"
watch=$1
echo "The app for the watch: $watch"

phone_id=$(read_key "$app" CFBundleIdentifier)
watch_id=$(read_key "$watch" CFBundleIdentifier)
[ "$watch_id" = "$phone_id.watchkitapp" ] || fail "it is called $watch_id, not $phone_id.watchkitapp"
[ "$(read_key "$watch" WKCompanionAppBundleIdentifier)" = "$phone_id" ] \
    || fail "it names $(read_key "$watch" WKCompanionAppBundleIdentifier) as its app on the iPhone, not $phone_id"
[ "$(read_key "$watch" WKApplication)" = true ] || fail "it does not say it is an app for a watch (WKApplication)"
for key in CFBundleShortVersionString CFBundleVersion; do
    [ -n "$(read_key "$watch" $key)" ] || fail "it has no $key"
    [ "$(read_key "$watch" $key)" = "$(read_key "$app" $key)" ] \
        || fail "$key is $(read_key "$watch" $key) on the watch and $(read_key "$app" $key) on the iPhone"
done
[ "$(read_key "$watch" CFBundleIconName)" = AppIcon ] || fail "it names no icon"
[ -f "$watch/Assets.car" ] || fail "it has no icon (Assets.car)"
[ "$(read_key "$watch" MinimumOSVersion)" = 10.0 ] || fail "it asks for watchOS $(read_key "$watch" MinimumOSVersion), not 10.0"
[ "$(read_key "$watch" DTPlatformName)" = watchos ] || fail "it is built for $(read_key "$watch" DTPlatformName), not for a watch"

program="$watch/$(read_key "$watch" CFBundleExecutable)"
[ -f "$program" ] || fail "it has no program"
built_for=$(lipo -archs "$program")
echo "Built for: $built_for"
for arch in arm64 arm64_32; do
    case " $built_for " in *" $arch "*) ;; *) fail "it is not built for $arch" ;; esac
done
if [ "$core" = --core ]; then
    # Something only the core says.
    lipo "$program" -thin arm64 -output "${TMPDIR:-/tmp}/girens-watch-arm64"
    strings -a "${TMPDIR:-/tmp}/girens-watch-arm64" | grep -q "the core was started before" \
        || fail "it does not carry the core for arm64"
    lipo "$program" -thin arm64_32 -output "${TMPDIR:-/tmp}/girens-watch-arm64_32"
    if strings -a "${TMPDIR:-/tmp}/girens-watch-arm64_32" | grep -q "the core was started before"; then
        fail "it carries the core for arm64_32, which there is none for"
    fi
    rm -f "${TMPDIR:-/tmp}/girens-watch-arm64" "${TMPDIR:-/tmp}/girens-watch-arm64_32"
    echo "It carries the core for the newer watches."
fi
for language in en nl; do
    [ -f "$watch/$language.lproj/Localizable.strings" ] || fail "it has no texts in $language"
done
echo "The app for the watch is as Apple wants it."
