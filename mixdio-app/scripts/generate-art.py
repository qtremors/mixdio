#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 Tremors and contributors

"""Make the icons for Windows and Linux, and draw the parts of the Windows installer
that Windows has no controls for.

They are checked in, so this only runs after a change to the logo or the colors. Needs Pillow,
fontTools, and imagequant.
Each picture of the installer comes in the sizes of common display scales, on the color it lies on,
because bitmaps know no transparency.
"""

import io
import struct

from pathlib import Path

import imagequant
from fontTools import subset
from PIL import Image, ImageDraw

REPOSITORY = Path(__file__).resolve().parents[2]
ART = REPOSITORY / "mixdio-app" / "installer" / "art"
SCALES = (100, 125, 150, 200)
SMOOTH = 8  # Shapes are drawn this much larger, for smooth edges.

BACKGROUND = "#0f0f12"
ACCENT = "#fa2d48"
ACCENT_HOVER = "#fb4a61"
TRACK = "#3b3b47"
KNOB = "#ffffff"


def save(picture: Image.Image, name: str, scale: int) -> None:
    picture.convert("RGB").save(ART / f"{name}-{scale}.bmp")


def shape(width: int, height: int, scale: int, draw_on) -> Image.Image:
    size = (round(width * scale / 100), round(height * scale / 100))
    large = Image.new("RGB", (size[0] * SMOOTH, size[1] * SMOOTH), BACKGROUND)
    draw_on(ImageDraw.Draw(large), *large.size)
    return large.resize(size, Image.Resampling.LANCZOS)


def pill(color: str):
    def draw(on: ImageDraw.ImageDraw, width: int, height: int) -> None:
        on.rounded_rectangle((0, 0, width - 1, height - 1), height / 2, fill=color)

    return draw


def switch(on_: bool):
    def draw(on: ImageDraw.ImageDraw, width: int, height: int) -> None:
        pill(ACCENT if on_ else TRACK)(on, width, height)
        gap = height * 0.14
        knob = height - 2 * gap
        left = width - gap - knob if on_ else gap
        on.ellipse((left, gap, left + knob, gap + knob), fill=KNOB)

    return draw


def bitmap_entry(picture: Image.Image) -> bytes:
    """A small icon the way every version of Windows reads it."""
    width, height = picture.size
    header = struct.pack("<IiiHHIIiiII", 40, width, height * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    pixels = picture.transpose(Image.Transpose.FLIP_TOP_BOTTOM).tobytes("raw", "BGRA")
    mask = bytes((width + 31) // 32 * 4 * height)  # Transparency is in the pixels already.
    return header + pixels + mask


def picture_entry(picture: Image.Image) -> bytes:
    """The large icon. With fewer different colors it takes a third of the room."""
    few = imagequant.quantize_pil_image(picture, dithering_level=1.0, max_colors=256)
    file = io.BytesIO()
    few.convert("RGBA").save(file, "PNG", optimize=True)
    return file.getvalue()


def make_icon(logo: Image.Image) -> None:
    # What Windows shows at 100, 125, 150, and 200 percent. It scales the largest one for others.
    small = (16, 20, 24, 32, 40, 48, 64)
    sized = [logo.resize((edge, edge), Image.Resampling.LANCZOS) for edge in (*small, 256)]
    entries = [bitmap_entry(picture) for picture in sized[:-1]] + [picture_entry(sized[-1])]
    place = 6 + 16 * len(entries)
    head = struct.pack("<HHH", 0, 1, len(entries))
    for picture, entry in zip(sized, entries):
        edge = picture.width % 256
        head += struct.pack("<BBBBHHII", edge, edge, 0, 0, 1, 32, len(entry), place)
        place += len(entry)
    (REPOSITORY / "assets" / "Mixdio.ico").write_bytes(head + b"".join(entries))


def trim_font(name: str) -> None:
    """Keep the letters of European languages. Windows fills in others from its own fonts."""
    source = REPOSITORY / "assets" / "fonts" / f"{name}.ttf"
    options = subset.Options(layout_features=["kern", "mark"], hinting=True)
    font = subset.load_font(source, options)
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=[*range(0x20, 0x180), *range(0x2010, 0x2027)])
    subsetter.subset(font)
    subset.save_font(font, ART / f"{name}.ttf", options)


def main() -> None:
    ART.mkdir(exist_ok=True)
    logo = Image.open(REPOSITORY / "assets" / "Mixdio.png").convert("RGBA")
    make_icon(logo)
    for edge in (128, 256):
        icon = logo.resize((edge, edge), Image.Resampling.LANCZOS)
        icon.save(REPOSITORY / "assets" / f"Mixdio-{edge}.png", optimize=True)
    for name in ("Manrope-Regular", "Manrope-Bold"):
        trim_font(name)
    for scale in SCALES:
        edge = round(72 * scale / 100)
        icon = Image.new("RGBA", (edge, edge), BACKGROUND)
        icon.alpha_composite(logo.resize((edge, edge), Image.Resampling.LANCZOS))
        save(icon, "logo", scale)
        save(shape(152, 40, scale, pill(ACCENT)), "button", scale)
        save(shape(152, 40, scale, pill(ACCENT_HOVER)), "button-hover", scale)
        save(shape(40, 22, scale, switch(True)), "on", scale)
        save(shape(40, 22, scale, switch(False)), "off", scale)


if __name__ == "__main__":
    main()
