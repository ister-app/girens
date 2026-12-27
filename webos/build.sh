#!/usr/bin/env bash
# Makes the application for LG televisions (webOS): the page of `web/`,
# built for the browser of a television, in the package one installs.
#
#     webos/build.sh [--no-build] [<folder to put the package in>]
#
# Needs what the page is built with (see web/README.md), and `ares-package`
# of LG's command line tools (`npm install @webos-tools/cli`) on the PATH
# or in `builddir-webos/node_modules/.bin`. `--no-build` packs the
# `web/dist-television` that is there.
#
# A television's browser is some years old (Chromium 87 on webOS 22), so
# the page is built for that: `build-core.sh --plain` and `vite build
# --mode television`. On a television the page shows as one by itself
# (`web/src/core/tv.ts` knows the browser of webOS), and "back" comes to
# the page as a key, as `disableBackHistoryAPI` in appinfo.json asks.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(dirname "$here")"
build=1
if [ "${1:-}" = "--no-build" ]; then
  build=0
  shift
fi
out="${1:-$here/dist}"

PATH="$root/builddir-webos/node_modules/.bin:$PATH"
command -v ares-package >/dev/null || {
  echo "ares-package is not there: npm install --prefix builddir-webos @webos-tools/cli" >&2
  exit 1
}

if [ "$build" = 1 ]; then
  (cd "$root/web" && ./build-core.sh --plain && npm run texts && npx vite build --mode television)
fi
[ -f "$root/web/dist-television/index.html" ] || { echo "web/dist-television is not built" >&2; exit 1; }

stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
cp -r "$root/web/dist-television/." "$stage/"
cp "$here/appinfo.json" "$here/icon.png" "$here/largeIcon.png" "$stage/"

mkdir -p "$out"
# The page is made small already; LG's tool would do it once more, and not
# understand all of it.
ares-package --no-minify "$stage" --outdir "$out"
ls -l "$out"/*.ipk
