#!/bin/sh
# Builds the core of Girens for the browser and writes its JavaScript and
# TypeScript into web/src/core/pkg.
#
#     web/build-core.sh [--dev]
#
# Needs a Rust with the target wasm32-unknown-unknown and the wasm-bindgen
# command of the version in Cargo.lock (`cargo install wasm-bindgen-cli
# --version <that>`). A release is made smaller with wasm-opt when `npm
# install` in web/ has put it there.
set -eu
cd "$(dirname "$0")/.."
profile=release
flag=--release
if [ "${1:-}" = "--dev" ]; then
    profile=debug
    flag=
fi
target_dir=${CARGO_TARGET_DIR:-target}
cargo build -p girens-bridge --lib --target wasm32-unknown-unknown $flag
wasm-bindgen --target web --out-dir web/src/core/pkg \
    "$target_dir/wasm32-unknown-unknown/$profile/girens_bridge.wasm"
opt=web/node_modules/.bin/wasm-opt
if [ "$profile" = release ] && [ -x "$opt" ]; then
    "$opt" -Oz --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext \
        --enable-mutable-globals --enable-reference-types --enable-multivalue \
        -o web/src/core/pkg/girens_bridge_bg.wasm web/src/core/pkg/girens_bridge_bg.wasm
fi
