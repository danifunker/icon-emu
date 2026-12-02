#!/usr/bin/env python3
"""Make the Linux app icons from the web page's icon (web/icons/icon-512.png,
the red Unisys ICON tile, as the Mac and Windows icons are): icon-64.png,
icon-128.png and icon-256.png for the hicolor theme, each the tile with
rounded corners on GNOME's icon grid (a little margin, so it sits with the
desktop's other app icons), resized from the original.

Needs Python 3 with Pillow. The outputs are committed, so packaging does not
run this; run it again when the web icon changes:

    python3 crates/icon-gtk/assets/make-icon.py
"""
from pathlib import Path

from PIL import Image, ImageDraw

LANCZOS = getattr(Image, "Resampling", Image).LANCZOS

HERE = Path(__file__).resolve().parent
SRC = HERE / "../../../web/icons/icon-512.png"
SIZES = [64, 128, 256]
# GNOME's app icons fill about 88% of their square.
FILL = 0.875


def tile(size: int, art: Image.Image) -> Image.Image:
    # Drawn at 4x and reduced, so the rounded corners are smooth.
    big = size * 4
    inner = round(big * FILL)
    img = art.resize((inner, inner), LANCZOS)
    mask = Image.new("L", (inner, inner), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, inner - 1, inner - 1), round(inner * 0.16), fill=255)
    img.putalpha(mask)
    canvas = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    off = (big - inner) // 2
    canvas.paste(img, (off, off), img)
    return canvas.resize((size, size), LANCZOS)


def main() -> None:
    art = Image.open(SRC).convert("RGBA")
    for s in SIZES:
        out = HERE / f"icon-{s}.png"
        tile(s, art).save(out, optimize=True)
        print(out)


if __name__ == "__main__":
    main()
