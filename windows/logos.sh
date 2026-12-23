#!/bin/bash
# Draws the pictures Windows shows for the installed app (its tiles, the
# taskbar, the Store) from the icon of the application, into
# windows/Girens/Assets. Needs ImageMagick.
#
#   windows/logos.sh
set -e
here="$(cd "$(dirname "$0")" && pwd)"
icon="$here/../data/icons/hicolor/scalable/apps/nl.g4d.Girens.svg"
assets="$here/Girens/Assets"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

magick -background none -density 768 "$icon" -trim +repage "$work/icon.png"

# The icon in the middle of a picture of the given size, as high as the
# given share of its height.
draw() { # name width height share
    local side=$(( $3 * $4 / 100 ))
    magick "$work/icon.png" -resize "${side}x${side}" -background none \
        -gravity center -extent "$2x$3" -strip "PNG32:$assets/$1.png"
}

for scale in 100 200 400; do
    draw "Square44x44Logo.scale-$scale" $(( 44 * scale / 100 )) $(( 44 * scale / 100 )) 80
    draw "Square150x150Logo.scale-$scale" $(( 150 * scale / 100 )) $(( 150 * scale / 100 )) 50
    draw "Wide310x150Logo.scale-$scale" $(( 310 * scale / 100 )) $(( 150 * scale / 100 )) 50
    draw "StoreLogo.scale-$scale" $(( 50 * scale / 100 )) $(( 50 * scale / 100 )) 80
done
# On the taskbar and in the list of apps, without a plate behind it.
for size in 16 24 32 48 256; do
    draw "Square44x44Logo.targetsize-$size" $size $size 100
    cp "$assets/Square44x44Logo.targetsize-$size.png" "$assets/Square44x44Logo.targetsize-${size}_altform-unplated.png"
    cp "$assets/Square44x44Logo.targetsize-$size.png" "$assets/Square44x44Logo.targetsize-${size}_altform-lightunplated.png"
done
