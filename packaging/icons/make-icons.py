"""Builds every app icon file the installers take from this folder out of `moorline-source.png`.

    python packaging/icons/make-icons.py      (needs Pillow)

`moorline-source.png` is the master artwork: a 1024 px tile on a transparent background. Replace
it and run the script again; the files it writes are committed, so builds never need Python.

- 32x32.png ... 512x512.png  Linux (deb, AppImage): hicolor icons, the largest is the AppImage icon
- moorline.ico               Windows (MSI shortcut and Apps & features), 16 to 256 px
- moorline.icns              macOS (.app and the DMG volume), placed on Apple's 824/1024 icon grid
"""

from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
SOURCE = HERE / "moorline-source.png"

PNG_SIZES = [32, 64, 128, 256, 512]
ICO_SIZES = [16, 24, 32, 48, 64, 128, 256]
ICNS_SIZES = [32, 64, 128, 256, 512, 1024]
CANVAS = 1024
# Share of the canvas left empty on each side: macOS draws icons on an 824 px tile in a
# 1024 px canvas, Windows and Linux icons fill nearly all of it.
MACOS_MARGIN = 100 / 1024
FLAT_MARGIN = 1 / 64


def placed(tile: Image.Image, margin: float) -> Image.Image:
    """`tile` scaled into a transparent CANVAS px square with `margin` of it empty on each side."""
    side = round(CANVAS * (1 - 2 * margin))
    canvas = Image.new("RGBA", (CANVAS, CANVAS), (0, 0, 0, 0))
    offset = (CANVAS - side) // 2
    canvas.alpha_composite(tile.resize((side, side), Image.Resampling.LANCZOS), (offset, offset))
    return canvas


def scaled(master: Image.Image, size: int) -> Image.Image:
    return master.resize((size, size), Image.Resampling.LANCZOS)


def main() -> None:
    source = Image.open(SOURCE).convert("RGBA")
    # The tile without the transparent border around it, so both layouts can set their own margin.
    tile = source.crop(source.getchannel("A").getbbox())

    flat = placed(tile, FLAT_MARGIN)
    for size in PNG_SIZES:
        scaled(flat, size).save(HERE / f"{size}x{size}.png", optimize=True)

    ico_images = [scaled(flat, size) for size in ICO_SIZES]
    ico_images[-1].save(
        HERE / "moorline.ico",
        sizes=[(size, size) for size in ICO_SIZES],
        append_images=ico_images[:-1],
    )

    macos = placed(tile, MACOS_MARGIN)
    icns_images = [scaled(macos, size) for size in ICNS_SIZES]
    icns_images[-1].save(HERE / "moorline.icns", append_images=icns_images[:-1])


if __name__ == "__main__":
    main()
