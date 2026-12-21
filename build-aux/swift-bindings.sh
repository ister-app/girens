#!/bin/sh
# Writes what a Swift application needs to use girens-bridge: the Swift
# file, the C header and the module map, into the directory given (default
# `bindings/swift`). More arguments go to cargo, e.g. `--locked`.
#
# The Swift file is checked with `swiftc -typecheck` when there is a Swift
# compiler; building an application also takes the library itself, which
# `cargo build -p girens-bridge --release` makes for the machine it runs on.
set -eu

cd "$(dirname "$0")/.."
out="${1:-bindings/swift}"
[ $# -gt 0 ] && shift

cargo build -p girens-bridge "$@"
target="$(cargo metadata --format-version 1 --no-deps "$@" | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')"
library="$(ls "$target"/debug/libgirens_bridge.so "$target"/debug/libgirens_bridge.dylib 2>/dev/null | head -n 1)"

mkdir -p "$out"
cargo run -q -p girens-bridge --features cli --bin uniffi-bindgen "$@" -- \
    generate --library "$library" --language swift --out-dir "$out"
# The name under which Swift finds a module map by itself.
mv "$out/girens_bridgeFFI.modulemap" "$out/module.modulemap"

if command -v swiftc >/dev/null; then
    # With an example of their use, so that this also fails when a call an
    # application makes changed.
    swiftc -typecheck -parse-as-library -I "$out" "$out/girens_bridge.swift" \
        crates/girens-bridge/examples/swift/Example.swift
    echo "The Swift bindings are in $out, and Swift accepts them"
else
    echo "The Swift bindings are in $out (no Swift compiler here to check them)"
fi
