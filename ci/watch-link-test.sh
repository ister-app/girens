#!/bin/sh
# Has the app for an Apple Watch talk to the app for the iPhone, on a Mac:
# the simulator of a watch that belongs to the simulator of an iPhone. On
# the iPhone Girens answers as a made-up phone (no server is needed); the
# watch is the real one, and so is what carries their words. Twice: with
# Girens open on the iPhone, and with Girens closed there, so that the
# question of the watch has to start it.
#
#     ci/watch-link-test.sh <folder for the results>
#
# Run `ios/build-core.sh --simulator` first.
set -eu

out=${1:?usage: ci/watch-link-test.sh <folder for the results>}
mkdir -p "$out"
out=$(cd "$out" && pwd)
cd "$(dirname "$0")/.."
phone_id=nl.g4d.Girens

python3 ios/make-store-project.py --watch
(cd ios/store && xcodegen generate)

# A watch that belongs to an iPhone, of the newest systems there are.
pair=$(xcrun simctl list -j | python3 -c '
import json, sys
all = json.load(sys.stdin)
newest = {}
for runtime, devices in all["devices"].items():
    for device in devices:
        if device.get("isAvailable"):
            newest[device["udid"]] = runtime
pairs = []
for pair in all.get("pairs", {}).values():
    watch, phone = pair["watch"]["udid"], pair["phone"]["udid"]
    if watch in newest and phone in newest and "unavailable" not in pair.get("state", ""):
        pairs.append((newest[watch], newest[phone], watch, phone))
if pairs:
    print(*max(pairs)[2:])
else:
    watches = sorted((runtime, udid) for udid, runtime in newest.items() if "watchOS" in runtime)
    phones = sorted((runtime, udid) for udid, runtime in newest.items() if "iOS" in runtime)
    if not watches or not phones:
        sys.exit("no simulator of a watch and of an iPhone")
    print(watches[-1][1], phones[-1][1], "new")
')
set -- $pair
watch=$1
phone=$2
if [ "${3:-}" = new ]; then
    xcrun simctl pair "$watch" "$phone"
fi
echo "Watch $watch with iPhone $phone"

# How the two stand to each other, and which pair they are.
pair_state() {
    xcrun simctl list pairs -j | python3 -c '
import json, sys
for id, pair in json.load(sys.stdin).get("pairs", {}).items():
    if pair["watch"]["udid"] == sys.argv[1] and pair["phone"]["udid"] == sys.argv[2]:
        print(id, pair.get("state", "").replace(" ", ""))
' "$watch" "$phone"
}
set -- $(pair_state)
pair_id=$1
# With its windows: simulators that run without them are on, but a watch
# among them does not reach its iPhone.
open -a Simulator || true
xcrun simctl boot "$phone" 2>/dev/null || true
xcrun simctl bootstatus "$phone" -b
xcrun simctl boot "$watch" 2>/dev/null || true
xcrun simctl bootstatus "$watch" -b
# An iPhone has one watch at a time: this one.
xcrun simctl pair_activate "$pair_id" || true
# The two find each other a while after both are on.
waited=0
until pair_state | grep -q "[(,]connected"; do
    [ "$waited" -lt 300 ] || { echo "The watch and the iPhone did not find each other: $(pair_state)"; exit 1; }
    sleep 5
    waited=$((waited + 5))
done
echo "They found each other after $waited seconds: $(pair_state)"
sleep 30

echo "== Girens for the iPhone"
built="$out/built"
set +e
xcodebuild build -project ios/store/Girens.xcodeproj -scheme Girens-iOS -configuration Debug \
    -destination "platform=iOS Simulator,id=$phone" -derivedDataPath "$built" \
    CODE_SIGNING_ALLOWED=NO > "$out/build.log" 2>&1
status=$?
set -e
grep -E "error:|\*\* BUILD" "$out/build.log" || true
[ "$status" -eq 0 ] || { tail -n 80 "$out/build.log"; exit 1; }
app="$built/Build/Products/Debug-iphonesimulator/Girens.app"
ls "$app/Watch"
xcrun simctl install "$phone" "$app"
xcrun simctl install "$watch" "$app"/Watch/*.app
# What it answers the watch, in the place of a server.
xcrun simctl spawn "$phone" defaults write "$phone_id" watch-fixture playing

try() {
    name=$1
    echo "== The watch asks, Girens on the iPhone $2"
    result="$out/$name.xcresult"
    rm -rf "$result"
    set +e
    xcodebuild test -project ios/store/Girens.xcodeproj -scheme Girens-watchOS \
        -destination "platform=watchOS Simulator,id=$watch" -derivedDataPath "$built" \
        -only-testing:Girens-watchOS-Tests/LinkTests -resultBundlePath "$result" \
        CODE_SIGNING_ALLOWED=NO > "$out/$name.log" 2>&1
    status=$?
    set -e
    grep -E "error:|Test Case .* (passed|failed)|\*\* TEST|XCTAssert|the watch shows" "$out/$name.log" || true
    mkdir -p "$out/$name"
    xcrun xcresulttool export attachments --path "$result" --output-path "$out/$name" > /dev/null 2>&1 || true
    rm -rf "$result"
    xcrun simctl io "$phone" screenshot "$out/$name/iphone.png" > /dev/null 2>&1 || true
    if [ "$status" -ne 0 ]; then
        tail -n 40 "$out/$name.log"
        xcrun simctl spawn "$phone" log show --last 3m --predicate 'process == "Girens" OR subsystem CONTAINS "WatchConnectivity"' \
            > "$out/$name-iphone.log" 2>&1 || true
        xcrun simctl spawn "$watch" log show --last 3m --predicate 'process == "GirensWatch" OR subsystem CONTAINS "WatchConnectivity"' \
            > "$out/$name-watch.log" 2>&1 || true
        # What the watch itself said of it.
        grep -E "girens: phone|WCSessionState|WCError|reachable" "$out/$name-watch.log" | cut -c1-400 | tail -n 15 || true
        return 1
    fi
}

failed=""
xcrun simctl launch "$phone" "$phone_id"
# Simulators that found each other need minutes more before an app on the
# watch reaches one on the iPhone.
sleep 240
try open "is open" || failed="$failed open"

# Closed, and the made-up phone starts over: it plays again.
xcrun simctl terminate "$phone" "$phone_id" || true
sleep 3
try closed "is closed" || failed="$failed closed"

[ -z "$failed" ] || { echo "The watch did not reach the iPhone:$failed"; exit 1; }
echo "The watch and the iPhone talk."
