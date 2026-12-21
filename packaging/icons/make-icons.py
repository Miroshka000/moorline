"""Draws the Moorline app icon and writes every file the installers take from this folder.

    python packaging/icons/make-icons.py      (needs Pillow)

The icon is a prompt chevron with a wave for a cursor on one flat colour: no gradients, glow or
shadows (CLAUDE.md, UI). Change the drawing here and run the script again; the files it writes
are committed, so builds never need Python.

- 32x32.png ... 512x512.png  Linux (deb, AppImage): hicolor icons, the largest is the AppImage icon
- moorline.ico               Windows (MSI shortcut and Apps & features), 16 to 256 px
- moorline.icns              macOS (.app and the DMG volume), drawn on Apple's 824/1024 icon grid
"""

import math
from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent
# Drawn this many times larger than the biggest output, then scaled down for smooth edges.
SUPERSAMPLE = 4
BACKGROUND = (20, 89, 138, 255)
GLYPH = (255, 255, 255, 255)
# Corner radius as a share of the tile side (close to the macOS and Windows 11 rounding).
CORNER = 0.225
STROKE = 0.09
CHEVRON = [(0.235, 0.31), (0.445, 0.49), (0.235, 0.67)]
WAVE_START_X, WAVE_END_X, WAVE_Y, WAVE_AMPLITUDE = 0.545, 0.785, 0.665, 0.045
WAVE_STEPS = 96
# Pen dabs per stroke width: a stroke is a row of round dabs, so its caps and joins are round.
DABS_PER_STROKE = 64

PNG_SIZES = [32, 64, 128, 256, 512]
ICO_SIZES = [16, 24, 32, 48, 64, 128, 256]
ICNS_SIZES = [32, 64, 128, 256, 512, 1024]
# Share of the canvas left empty on each side: macOS draws icons on an 824 px tile in a
# 1024 px canvas, Windows and Linux icons fill nearly all of it.
MACOS_MARGIN = 100 / 1024
FLAT_MARGIN = 1 / 32


def draw_icon(canvas: int, margin: float) -> Image.Image:
    """The icon on a transparent square `canvas` px wide, with `margin` of it empty on each side."""
    image = Image.new("RGBA", (canvas, canvas), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    left = canvas * margin
    side = canvas - 2 * left
    draw.rounded_rectangle(
        (left, left, left + side, left + side), radius=side * CORNER, fill=BACKGROUND
    )

    wave = [
        (
            WAVE_START_X + (WAVE_END_X - WAVE_START_X) * step / WAVE_STEPS,
            WAVE_Y - WAVE_AMPLITUDE * math.sin(2 * math.pi * step / WAVE_STEPS),
        )
        for step in range(WAVE_STEPS + 1)
    ]
    for path in (CHEVRON, wave):
        stroke(draw, [(left + x * side, left + y * side) for x, y in path], side * STROKE)
    return image


def stroke(draw: ImageDraw.ImageDraw, points, width: float) -> None:
    """A round-capped line through `points`, drawn as overlapping round dabs."""
    radius = width / 2
    spacing = width / DABS_PER_STROKE
    for (x0, y0), (x1, y1) in zip(points, points[1:]):
        dabs = max(1, math.ceil(math.hypot(x1 - x0, y1 - y0) / spacing))
        for dab in range(dabs + 1):
            x = x0 + (x1 - x0) * dab / dabs
            y = y0 + (y1 - y0) * dab / dabs
            draw.ellipse((x - radius, y - radius, x + radius, y + radius), fill=GLYPH)


def scaled(master: Image.Image, size: int) -> Image.Image:
    return master.resize((size, size), Image.Resampling.LANCZOS)


def main() -> None:
    biggest = max(PNG_SIZES + ICO_SIZES + ICNS_SIZES)
    flat = draw_icon(biggest * SUPERSAMPLE, FLAT_MARGIN)
    for size in PNG_SIZES:
        scaled(flat, size).save(HERE / f"{size}x{size}.png", optimize=True)

    ico_images = [scaled(flat, size) for size in ICO_SIZES]
    ico_images[-1].save(
        HERE / "moorline.ico",
        sizes=[(size, size) for size in ICO_SIZES],
        append_images=ico_images[:-1],
    )

    macos = draw_icon(biggest * SUPERSAMPLE, MACOS_MARGIN)
    icns_images = [scaled(macos, size) for size in ICNS_SIZES]
    icns_images[-1].save(HERE / "moorline.icns", append_images=icns_images[:-1])


if __name__ == "__main__":
    main()
