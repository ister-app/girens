#!/bin/sh
# Builds the core of Girens for the browser and writes its JavaScript and
# TypeScript into web/src/core/pkg.
#
#     web/build-core.sh [--dev | --plain]
#
# `--plain` builds the core for the browser of a television into
# web/src/core/pkg-plain: without what WebAssembly got later (values of the
# page held by reference), which the televisions of some years ago do not
# read. `vite build --mode television` builds the page with it.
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
opt=web/node_modules/.bin/wasm-opt
if [ "${1:-}" = "--plain" ]; then
    [ -x "$opt" ] || { echo "wasm-opt is not there: npm install in web/" >&2; exit 1; }
    # Its own folder, as every crate is built again for it.
    plain="$target_dir/plain"
    RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=-reference-types" CARGO_TARGET_DIR="$plain" \
        cargo build -p girens-bridge --lib --target wasm32-unknown-unknown --release
    # The standard library is built with references and says so in the
    # list of what the module needs, though nothing of it uses them. That
    # list is what wasm-bindgen goes by: without it, it writes the plain way.
    "$opt" -O0 -g --strip-target-features -o "$plain/girens_bridge.wasm" \
        "$plain/wasm32-unknown-unknown/release/girens_bridge.wasm"
    wasm-bindgen --target web --out-dir web/src/core/pkg-plain "$plain/girens_bridge.wasm"
    "$opt" -Oz --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext \
        --enable-mutable-globals --enable-multivalue \
        -o web/src/core/pkg-plain/girens_bridge_bg.wasm web/src/core/pkg-plain/girens_bridge_bg.wasm
    exit 0
fi
cargo build -p girens-bridge --lib --target wasm32-unknown-unknown $flag
wasm-bindgen --target web --out-dir web/src/core/pkg \
    "$target_dir/wasm32-unknown-unknown/$profile/girens_bridge.wasm"
if [ "$profile" = release ] && [ -x "$opt" ]; then
    "$opt" -Oz --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext \
        --enable-mutable-globals --enable-reference-types --enable-multivalue \
        -o web/src/core/pkg/girens_bridge_bg.wasm web/src/core/pkg/girens_bridge_bg.wasm
fi
