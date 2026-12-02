#!/usr/bin/env python3
"""Make the Windows app icon from the web page's icon (web/icons/icon-512.png,
the red Unisys ICON tile): AppIcon.ico with 16, 24, 32, 48, 64 and 256 pixel
images, each resized from the original (the tile with Windows 11's gently
rounded corners), for the program's resources (app.rc).

Needs Python 3 with Pillow. The output is committed, so packaging does not run
this; run it again when the web icon changes:

    python crates/icon-win32/assets/make-icon.py
"""
from pathlib import Path

from PIL import Image, ImageDraw

LANCZOS = getattr(Image, "Resampling", Image).LANCZOS

HERE = Path(__file__).resolve().parent
SRC = HERE / "../../../web/icons/icon-512.png"
SIZES = [16, 24, 32, 48, 64, 256]


def tile(size: int, art: Image.Image) -> Image.Image:
    # Drawn at 4x and reduced, so the rounded corners are smooth.
    big = size * 4
    img = art.resize((big, big), LANCZOS)
    mask = Image.new("L", (big, big), 0)
    radius = max(2, round(big * 0.09))
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, big - 1, big - 1), radius, fill=255)
    img.putalpha(mask)
    return img.resize((size, size), LANCZOS)


def main() -> None:
    art = Image.open(SRC).convert("RGBA")
    images = [tile(s, art) for s in SIZES]
    out = HERE / "AppIcon.ico"
    images[-1].save(out, format="ICO", sizes=[(s, s) for s in SIZES], append_images=images[:-1])
    print(f"{out}: {', '.join(str(s) for s in SIZES)}")


if __name__ == "__main__":
    main()
