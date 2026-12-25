#!/bin/sh
# Tries the app for an Apple Watch on a Mac: what the watch and the iPhone
# say to each other (`ios/WatchLink`), and the pages of the watch in the
# simulator of the smallest and of the largest watch, on a made-up iPhone.
# The pictures of the pages are put in `<folder>/<watch>/`.
#
#     ci/watch-tests.sh <folder>
set -eu

out=${1:?usage: ci/watch-tests.sh <folder for the results>}
mkdir -p "$out"
out=$(cd "$out" && pwd)
cd "$(dirname "$0")/.."

echo "== What the watch and the iPhone say to each other"
(cd ios/WatchLink && swift test)

echo "== The project"
python3 ios/make-strings.py
python3 ios/make-store-project.py --watch
(cd ios/store && xcodegen generate)

# The smallest and the largest watch there is a simulator for.
watches=$(xcrun simctl list devices available -j | python3 -c '
import json, re, sys
found = {}
for runtime, devices in json.load(sys.stdin)["devices"].items():
    if "watchOS" not in runtime:
        continue
    for device in devices:
        size = re.search(r"\((\d+)mm\)", device["name"])
        if size:
            found[(runtime, int(size.group(1)), device["name"])] = device["udid"]
if not found:
    sys.exit("no simulator of a watch")
newest = max(runtime for runtime, _, _ in found)
ours = sorted((size, name, udid) for (runtime, size, name), udid in found.items() if runtime == newest)
for size, name, udid in (ours[0], ours[-1]):
    print(f"{udid} {size}mm")
' | sort -u)
echo "$watches"

echo "$watches" | while read -r udid size; do
    echo "== The pages on a watch of $size"
    result="$out/$size.xcresult"
    rm -rf "$result"
    # Started and settled first: the first app a simulator that has only
    # just started is asked to open often does not open.
    xcrun simctl bootstatus "$udid" -b || true
    set +e
    # A test that failed is tried again: the simulator of a watch loses a
    # tap or a start now and then, on the machines of the pipeline.
    # And all of it once more when not one test ran: the program that runs
    # them does not always get through to the simulator.
    for attempt in 1 2 3; do
        rm -rf "$result"
        xcodebuild test -project ios/store/Girens.xcodeproj -scheme Girens-watchOS \
            -destination "platform=watchOS Simulator,id=$udid" -resultBundlePath "$result" \
            -retry-tests-on-failure -test-iterations 3 \
            -skip-testing:Girens-watchOS-Tests/LinkTests \
            CODE_SIGNING_ALLOWED=NO > "$out/$size.log" 2>&1
        status=$?
        [ $status -ne 0 ] || break
        if grep -qE "Test Case .* (passed|failed)" "$out/$size.log"; then break; fi
        echo "No test ran on the watch of $size (attempt $attempt)"
        xcrun simctl shutdown "$udid" || true
        xcrun simctl bootstatus "$udid" -b || true
    done
    set -e
    grep -E "error:|Test Case .* (passed|failed)|\*\* TEST" "$out/$size.log" || true
    mkdir -p "$out/$size"
    xcrun xcresulttool export attachments --path "$result" --output-path "$out/$size" || true
    # By the names the tests gave them.
    python3 - "$out/$size" <<'PY'
import json, pathlib, sys
folder = pathlib.Path(sys.argv[1])
manifest = folder / "manifest.json"
if manifest.exists():
    for test in json.loads(manifest.read_text()):
        for attachment in test.get("attachments", []):
            file = folder / attachment["exportedFileName"]
            name = attachment.get("suggestedHumanReadableName", "").split("_")[0]
            if file.exists() and name:
                file.rename(folder / f"{name}.png")
PY
    rm -rf "$result"
    if [ "$status" -ne 0 ]; then
        tail -n 60 "$out/$size.log"
        touch "$out/failed"
    fi
done
[ ! -e "$out/failed" ] || { echo "The pages of the watch failed."; exit 1; }
echo "The watch passed."
