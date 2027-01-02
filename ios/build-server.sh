#!/bin/sh
# Builds what "I have no server" at sign-in starts on a Mac, and what helps
# a cluster transcode: the Ister server, with the PostgreSQL and the FFmpeg
# it runs as programs, in `ios/.server`. `build-macos.sh` puts that folder
# in the application as `Contents/Helpers`, where
# `crates/girens-core/src/local_server.rs` looks for it.
#
#     ios/build-server.sh
#
# Only on a Mac, for its own processor: the server has C in it that is not
# cross-compiled from Linux. Which server, PostgreSQL and FFmpeg is in
# `ci/pins.env`. It needs cargo, git and the command line tools of Xcode.
# The application for the Mac App Store goes without: it may not start a
# database of its own.
set -eu

cd "$(dirname "$0")/.."
[ "$(uname)" = Darwin ] || { echo "The server for the Mac is only built on a Mac" >&2; exit 1; }
[ "$(uname -m)" = arm64 ] || { echo "The server is only built for a Mac with Apple's own processor" >&2; exit 1; }

pin() { sed -n "s/^$1=//p" ci/pins.env; }
server_ref=$(pin SERVER_REF)
postgres_version=$(pin POSTGRES_VERSION)
postgres_checksum=$(pin POSTGRES_SHA256_aarch64_apple_darwin)
target=aarch64-apple-darwin

work=ios/.server-build
out=ios/.server
wanted="$server_ref $postgres_version $(pin FFMPEG_TAG) $(pin FFMPEG_REF) $(pin X264_REF)"
if [ -f "$out/.built" ] && [ "$(cat "$out/.built")" = "$wanted" ]; then
    echo "The server for the Mac is already built"
    exit 0
fi
mkdir -p "$work"

# The server, from the commit that is pinned.
source="$work/server"
if [ "$(git -C "$source" rev-parse HEAD 2>/dev/null || true)" != "$server_ref" ]; then
    rm -rf "$source"
    git init -q "$source"
    git -C "$source" fetch -q --depth 1 https://github.com/ister-app/server "$server_ref"
    git -C "$source" checkout -q FETCH_HEAD
fi
# Its own directory for what is built, so that a new commit does not start
# from nothing.
MACOSX_DEPLOYMENT_TARGET=15.0 cargo build --release --locked -p ister-server --target "$target" \
    --manifest-path "$source/rust/Cargo.toml" --target-dir "$work/target"

# PostgreSQL, ready-made, checked against the checksum that is pinned.
postgres="postgresql-$postgres_version-$target"
if [ ! -x "$work/$postgres/bin/postgres" ]; then
    rm -rf "${work:?}/$postgres"
    curl -fsSL -o "$work/$postgres.tar.gz" \
        "https://github.com/theseus-rs/postgresql-binaries/releases/download/$postgres_version/$postgres.tar.gz"
    found=$(shasum -a 256 "$work/$postgres.tar.gz" | cut -d' ' -f1)
    [ "$found" = "$postgres_checksum" ] || {
        echo "$postgres.tar.gz has checksum $found, not $postgres_checksum" >&2
        exit 1
    }
    tar -xzf "$work/$postgres.tar.gz" -C "$work"
    rm "$work/$postgres.tar.gz"
fi

# FFmpeg, from source.
MACOSX_DEPLOYMENT_TARGET=15.0 build-aux/ffmpeg-server.sh "$work/ffmpeg-build" "$work/ffmpeg"

rm -rf "$out"
mkdir -p "$out/postgres"
cp "$work/target/$target/release/ister-server" "$work/ffmpeg/ffmpeg" "$work/ffmpeg/ffprobe" "$out/"
# Of PostgreSQL what runs it, and the licences of what it is made of; not
# what is there to build other programs against it.
for part in bin lib share COPYRIGHT LICENSE dependency-notices; do
    [ ! -e "$work/$postgres/$part" ] || cp -R "$work/$postgres/$part" "$out/postgres/"
done
echo "$wanted" > "$out/.built"
echo "The server for the Mac is in $out"
