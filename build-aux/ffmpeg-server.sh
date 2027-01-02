#!/bin/sh
# Builds the FFmpeg the Ister server runs as a program, for the desktop apps
# that ship the server outside a Flatpak: `ffmpeg` and `ffprobe` with x264 in
# them, and nothing beside them to install.
#
#     build-aux/ffmpeg-server.sh <work directory> <directory for the programs> [<cross prefix>]
#
# On a Mac it builds for that Mac. For Windows it wants MinGW: in the MINGW64
# shell of MSYS2 as it is, or on Linux with the prefix of the cross compiler
# (`x86_64-w64-mingw32-`, next to the compiler of the computer itself, which
# builds the tools of the build). It needs git, make and nasm. Which sources is in
# ci/pins.env; the Flatpak builds the same FFmpeg as a module of its own.
set -eu

[ $# -ge 2 ] || { sed -n '2,12p' "$0" >&2; exit 2; }
root=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$1" "$2"
work=$(cd "$1" && pwd)
out=$(cd "$2" && pwd)
cross=${3:-}

pin() { sed -n "s/^$1=//p" "$root/ci/pins.env"; }
ffmpeg_ref=$(pin FFMPEG_REF)
x264_ref=$(pin X264_REF)
stamp="$out/.ffmpeg-server"
wanted="$(pin FFMPEG_TAG) $ffmpeg_ref $x264_ref $cross"
if [ -f "$stamp" ] && [ "$(cat "$stamp")" = "$wanted" ]; then
    echo "The FFmpeg of the server is already built"
    exit 0
fi

jobs=$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)
suffix=
windows=
case "${cross}$(uname -s)" in
    *mingw*|*MINGW*|*MSYS*) windows=1; suffix=.exe ;;
esac

# One commit of a repository, without its history.
checkout() {
    if [ "$(git -C "$2" rev-parse HEAD 2>/dev/null || true)" != "$3" ]; then
        rm -rf "$2"
        git init -q "$2"
        git -C "$2" fetch -q --depth 1 "$1" "$3"
        git -C "$2" checkout -q FETCH_HEAD
    fi
}
checkout https://code.videolan.org/videolan/x264.git "$work/x264" "$x264_ref"
# FFmpeg with its tag: the version it tells of itself comes from there, and
# the server refuses an FFmpeg that does not tell which release it is.
ffmpeg_tag=$(pin FFMPEG_TAG)
if [ "$(git -C "$work/ffmpeg" describe --tags --exact-match 2>/dev/null || true)" != "$ffmpeg_tag" ]; then
    rm -rf "$work/ffmpeg"
    git init -q "$work/ffmpeg"
    git -C "$work/ffmpeg" fetch -q --depth 1 https://github.com/FFmpeg/FFmpeg "refs/tags/$ffmpeg_tag:refs/tags/$ffmpeg_tag"
    git -C "$work/ffmpeg" checkout -q "$ffmpeg_tag"
fi
[ "$(git -C "$work/ffmpeg" rev-parse HEAD)" = "$ffmpeg_ref" ] || {
    echo "the tag $ffmpeg_tag of FFmpeg is not the commit $ffmpeg_ref" >&2
    exit 1
}

prefix="$work/prefix"
rm -rf "$prefix"

cd "$work/x264"
set -- --prefix="$prefix" --enable-static --enable-pic --disable-cli
[ -z "$cross" ] || set -- "$@" --host=x86_64-w64-mingw32 --cross-prefix="$cross"
./configure "$@"
make -j"$jobs"
make install

cd "$work/ffmpeg"
set -- --prefix="$prefix" --bindir="$out" \
    --disable-shared --enable-static --disable-doc --disable-ffplay --disable-avdevice \
    --disable-debug --enable-gpl --enable-libx264 --pkg-config-flags=--static \
    --extra-cflags="-I$prefix/include" --extra-ldflags="-L$prefix/lib"
if [ -n "$windows" ]; then
    # Nothing of the compiler to ship next to the programs.
    set -- "$@" --extra-ldflags="-L$prefix/lib -static"
    [ -z "$cross" ] || set -- "$@" --arch=x86_64 --target-os=mingw32 --cross-prefix="$cross" --pkg-config=pkg-config
fi
PKG_CONFIG_PATH="$prefix/lib/pkgconfig" PKG_CONFIG_LIBDIR="$prefix/lib/pkgconfig" ./configure "$@"
make -j"$jobs"
make install

for program in ffmpeg ffprobe; do
    [ -f "$out/$program$suffix" ] || { echo "$program was not built" >&2; exit 1; }
done
grep -q "FFMPEG_VERSION \"$ffmpeg_tag\"" libavutil/ffversion.h || {
    echo "the FFmpeg that was built does not call itself $ffmpeg_tag" >&2
    exit 1
}
echo "$wanted" > "$stamp"
echo "The FFmpeg of the server is in $out"
