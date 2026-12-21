"""Draws the README banners: the boat of the app's icon moored at a quay, next to the name.

    python docs/assets/make-banner.py      (needs Pillow and Segoe UI Variable, so Windows 11)

The boat, its colours, the water and the mooring line are the ones the app draws itself
(`crates/moorline-app/src/brand`). Change the drawing or the words here and run the script
again; the images it writes are committed.
"""

import math
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
FONT = "C:/Windows/Fonts/SegUIVar.ttf"

WIDTH, HEIGHT = 1280, 400
CORNER = 24
# Pixels of the file per unit of the drawing, and how much larger it is drawn for smooth edges.
SCALE = 2
SUPERSAMPLE = 4

PLATE = "#0B63EC"
WATER = "#0951C2"
SAIL = "#FCF7F0"
FOLD = "#70D2FC"
HULL = "#FFFFFF"

# Outlines on the icon's grid of 1024 units: a start, then lines (one point) and cubic curves
# (two control points and the end).
SAIL_OUTLINE = [
    (211, 734.5),
    [(359.1, 566.6), (453.6, 356.2), (490, 136)],
    [(491.5, 121.5), (501, 111.5), (514, 111.5)],
    [(524, 111.5), (532, 116.5), (538.5, 126)],
    [(804.5, 398)],
    [(807.5, 401), (809, 405), (809, 409)],
    [(809, 711.5)],
    [(809, 724.2), (798.7, 734.5), (786, 734.5)],
]
FOLD_OUTLINE = [
    (538.5, 126),
    [(804.5, 398)],
    [(596, 398)],
    [(576, 398), (560.5, 383), (558.8, 364)],
]
HULL_OUTLINE = [
    (132.5, 777.5),
    [(234.9, 895.4), (358.5, 914.4), (511.7, 915.5)],
    [(664.9, 914.4), (788.5, 895.4), (890.9, 777.5)],
]
HULL_WIDTH = 758.4
WATERLINE_MIDDLE = (511.7, 800)
BOW = (868, 789)

BOAT_X, WATERLINE = 900, 304
BOAT_WIDTH = 270
LEAN = 0.04
# How deep the hull stands in the water, below its waterline.
DRAUGHT = 17
WAVE_HEIGHT, WAVE_LENGTH = 2.6, 148
# The quay on the right: its left edge and top, and the bollard the line is tied to.
QUAY = (1168, 262)
BOLLARD_X = 1192
LINE_WIDTH, SAG = 3.4, 34
TEXT_LEFT = 76

BANNERS = {
    "banner.png": ("SSH and SFTP for you", "and your AI agents"),
    "banner.ru.png": ("SSH и SFTP для вас", "и ваших ИИ-агентов"),
}


class Canvas:
    """A drawing in units of the banner, many times larger than the file it becomes."""

    def __init__(self) -> None:
        self.zoom = SCALE * SUPERSAMPLE
        self.image = Image.new("RGB", (WIDTH * self.zoom, HEIGHT * self.zoom), PLATE)
        self.draw = ImageDraw.Draw(self.image)

    def polygon(self, points, fill) -> None:
        self.draw.polygon([(x * self.zoom, y * self.zoom) for x, y in points], fill=fill)

    def box(self, left, top, right, bottom, radius, fill) -> None:
        corners = [edge * self.zoom for edge in (left, top, right, bottom)]
        self.draw.rounded_rectangle(corners, radius * self.zoom, fill=fill)

    def line(self, points, width, fill) -> None:
        scaled = [(x * self.zoom, y * self.zoom) for x, y in points]
        self.draw.line(scaled, fill=fill, width=round(width * self.zoom), joint="curve")

    def text(self, at, words, size, weight, fill) -> None:
        font = ImageFont.truetype(FONT, round(size * self.zoom))
        axes = {axis["name"]: axis for axis in font.get_variation_axes()}
        chosen = []
        for name, axis in axes.items():
            wanted = weight if b"eight" in name else axis["maximum"]
            chosen.append(min(max(wanted, axis["minimum"]), axis["maximum"]))
        font.set_variation_by_axes(chosen)
        self.draw.text((at[0] * self.zoom, at[1] * self.zoom), words, fill, font, anchor="ls")

    def save(self, path: Path) -> None:
        size = (WIDTH * SCALE, HEIGHT * SCALE)
        banner = self.image.resize(size, Image.Resampling.LANCZOS)
        mask = Image.new("L", self.image.size, 0)
        corners = (0, 0, self.image.width - 1, self.image.height - 1)
        ImageDraw.Draw(mask).rounded_rectangle(corners, CORNER * self.zoom, fill=255)
        banner.putalpha(mask.resize(size, Image.Resampling.LANCZOS))
        banner.save(path, optimize=True)


def flatten(outline, steps=64):
    """The points of an outline with its curves as short lines."""
    points = [outline[0]]
    for step in outline[1:]:
        if len(step) == 1:
            points.append(step[0])
            continue
        start, (first, second, end) = points[-1], step
        for number in range(1, steps + 1):
            t = number / steps
            weights = ((1 - t) ** 3, 3 * t * (1 - t) ** 2, 3 * t * t * (1 - t), t**3)
            corners = (start, first, second, end)
            points.append(
                tuple(sum(w * p[axis] for w, p in zip(weights, corners)) for axis in (0, 1))
            )
    return points


def place(point):
    """A point of the icon's grid on the banner, with the boat leaning around its waterline."""
    unit = BOAT_WIDTH / HULL_WIDTH
    x, y = ((point[axis] - WATERLINE_MIDDLE[axis]) * unit for axis in (0, 1))
    turned = (x * math.cos(LEAN) - y * math.sin(LEAN), x * math.sin(LEAN) + y * math.cos(LEAN))
    return BOAT_X + turned[0], WATERLINE + turned[1]


def mooring_line(steps=96):
    """From the bow to the neck of the bollard, sagging in the middle."""
    (x0, y0), (x1, y1) = place(BOW), (BOLLARD_X - 8, QUAY[1] - 13)
    return [
        (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t + SAG * 4 * t * (1 - t))
        for t in (number / steps for number in range(steps + 1))
    ]


def draw_quay(canvas) -> None:
    left, top = QUAY
    canvas.box(BOLLARD_X - 9, top - 24, BOLLARD_X + 9, top + 8, 3, HULL)
    canvas.box(BOLLARD_X - 17, top - 31, BOLLARD_X + 17, top - 19, 6, HULL)
    canvas.box(left, top, WIDTH + 20, HEIGHT + 20, 8, SAIL)


def water():
    surface = [
        (x, WATERLINE + DRAUGHT + WAVE_HEIGHT * math.sin(2 * math.pi * x / WAVE_LENGTH))
        for x in range(0, WIDTH + 1, 2)
    ]
    return [*surface, (WIDTH, HEIGHT), (0, HEIGHT)]


def main() -> None:
    for name, (first, second) in BANNERS.items():
        canvas = Canvas()
        draw_quay(canvas)
        canvas.line(mooring_line(), LINE_WIDTH, FOLD)
        # The turns of the line around the bollard.
        canvas.box(BOLLARD_X - 11, QUAY[1] - 17, BOLLARD_X + 11, QUAY[1] - 9, 3, FOLD)
        for outline, colour in ((SAIL_OUTLINE, SAIL), (FOLD_OUTLINE, FOLD), (HULL_OUTLINE, HULL)):
            canvas.polygon([place(point) for point in flatten(outline)], colour)
        canvas.polygon(water(), WATER)
        canvas.text((TEXT_LEFT - 5, 168), "Moorline", 112, 650, "#FFFFFF")
        canvas.text((TEXT_LEFT, 222), first, 33, 420, SAIL)
        canvas.text((TEXT_LEFT, 264), second, 33, 420, SAIL)
        canvas.save(HERE / name)


if __name__ == "__main__":
    main()
