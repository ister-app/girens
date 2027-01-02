#!/bin/sh
# Is the Ister server the Flatpak builds the one ci/pins.env names, and is
# ister-server-cargo-sources.json the list of its crates?
#
#     build-aux/check-server-pin.sh
#
# Needs the network: the Cargo.lock is read from the server's repository.
set -eu

cd "$(dirname "$0")/.."
ref=$(sed -n 's/^SERVER_REF=//p' ci/pins.env)
[ -n "$ref" ] || { echo "ci/pins.env names no SERVER_REF" >&2; exit 1; }

grep -q "commit: $ref\$" nl.g4d.Girens.yaml || {
    echo "nl.g4d.Girens.yaml does not build the server of SERVER_REF ($ref)" >&2
    exit 1
}

lock=$(mktemp)
trap 'rm -f "$lock"' EXIT
curl -fsSL "https://raw.githubusercontent.com/ister-app/server/$ref/rust/Cargo.lock" -o "$lock"
python3 build-aux/cargo-sources.py "$lock" ister-server-cargo-sources.json >/dev/null
git diff --exit-code --stat -- ister-server-cargo-sources.json || {
    echo "ister-server-cargo-sources.json is not that of the server at $ref: commit what was just written" >&2
    exit 1
}
echo "the server is pinned to $ref everywhere"
