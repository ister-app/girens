#!/usr/bin/env python3
"""Makes the icon of the application for the Mac out of `Icon.png`.

An icon on a Mac is a square with round corners that leaves some room
around it; the one for the iPhone fills its square, which iOS cuts itself.

    ios/make-icns.py <Girens.icns>
"""
import sys
from pathlib import Path

from PIL import Image, ImageDraw

SIDE = 1024
# The shape Apple draws icons in: 824 of 1024 across, the corners round.
BODY = 824
CORNER = 185


def mac_icon() -> Image.Image:
    """The icon as a Mac shows it, 1024 points wide."""
    picture = Image.open(Path(__file__).parent / "Icon.png").convert("RGBA").resize((BODY, BODY), Image.LANCZOS)
    # Drawn four times as large and made smaller, so that the edge is smooth.
    large = Image.new("L", (BODY * 4, BODY * 4), 0)
    ImageDraw.Draw(large).rounded_rectangle((0, 0, BODY * 4 - 1, BODY * 4 - 1), CORNER * 4, fill=255)
    picture.putalpha(large.resize((BODY, BODY), Image.LANCZOS))
    icon = Image.new("RGBA", (SIDE, SIDE), (0, 0, 0, 0))
    icon.paste(picture, ((SIDE - BODY) // 2, (SIDE - BODY) // 2), picture)
    return icon


def main() -> None:
    mac_icon().save(sys.argv[1], format="ICNS")


if __name__ == "__main__":
    main()
