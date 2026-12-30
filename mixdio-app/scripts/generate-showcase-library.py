#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 Tremors and contributors

"""Make the music library that the screenshots of Mixdio show.

Every artist, title, lyric, and cover is invented here, so that the pictures can be published. The
files are silent. Needs ffmpeg, NumPy, Pillow, and Mutagen.

    generate-showcase-library.py OUTPUT_FOLDER
"""

import math
import random
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
from mutagen.flac import FLAC, Picture
from PIL import Image, ImageDraw, ImageFilter, ImageFont

REPOSITORY = Path(__file__).resolve().parents[2]
FONTS = REPOSITORY / "assets" / "fonts"
EDGE = 1000

# Artist, album, year, genre, cover style, its colors from dark to light, and the tracks.
ALBUMS = [
    ("Isla Moreau", "Slow Tide", 2025, "Dream Pop", "sea", "0b1035 3a2a78 d9598c ffb48a fff0d6",
     "Low Water|Slow Tide|Salt on the Glass|Every Harbor Light|Undertow|A Room Facing West|Driftwood|Home by Morning"),
    ("Kuroi Sound", "Velvet Telemetry", 2024, "Electronic", "rings", "0a0612 40104f b3125f ff5c5c ffd3a1",
     "Handshake|Velvet Telemetry|Carrier Wave|Night Shift Protocol|Phase Lock|Soft Reset|Last Known Signal"),
    ("Nora Vance", "Cedar & Strings", 2023, "Folk", "hills", "14231f 2f5d50 8fae7a e9c98d fbf0da",
     "Porch Light|Cedar & Strings|Letters from August|The Long Way Down|Kindling|Wren|Fence Line|Quiet Company"),
    ("Aether & Pulse", "Midnight Frequencies", 2024, "Synthwave", "mesh", "070420 2b1a8f 8a2be2 ff4fa3 45d4ff",
     "Exit 9|Midnight Frequencies|Glass Avenue|Chrome Heart|Overpass|Neon Weather|Afterimage"),
    ("Tomás Arriaga", "Patio de Luz", 2022, "Latin Jazz", "shapes", "1d1a16 d6452b f2a541 2a7f86 f6ead4",
     "Mediodía|Patio de Luz|La Escalera|Azulejo|Café Frío|Tarde Lenta|Farol"),
    ("The Paper Lanterns", "Small Hours", 2021, "Indie Rock", "moon", "0a1322 1c3557 4a7ba6 f3d9a4 fff7e6",
     "Streetlight Season|Small Hours|Borrowed Coat|Telephone Wire|Half the City|Matchbook|Stay Till It Rains|Curtains"),
    ("Saoirse Lind", "Northern Room", 2025, "Ambient", "contours", "e9e6df 1f2a33 1f2a33 c8553d c8553d",
     "First Snow|Northern Room|Birch|Breath|Window Frost|Thaw"),
    ("Okonkwo Quartet", "Blue Ledger", 2019, "Jazz", "type", "0d2a6b f4efe2 0d2a6b ff5a36 ff5a36",
     "Opening Balance|Blue Ledger|Carry the One|Interest|Margin Notes|Closing Time"),
    ("Mira Solano", "Paloma", 2024, "R&B", "petals", "2a0a1e 8c1c4a e8517a ffb199 ffe9d6",
     "Paloma|Honey Hour|Say It Slower|Silk|Two Glasses|Undone|Sunday Skin"),
    ("Aether & Pulse", "Prism Weather", 2023, "Synthwave", "glass", "081226 0f4c81 19b5a5 f9d65c ff6f61",
     "Condensation|Prism Weather|Greenhouse|Refraction Study|Clear Skies|Pollen|Dew Point"),
    ("Halden", "Field Notes", 2020, "Post-Rock", "flow", "f1ece1 283044 e4572e 17bebb ffc914",
     "Survey|Field Notes|Marker 12|Tall Grass|Magnetic North|The Return"),
    ("June Avery", "Peach Season", 2025, "Pop", "circles", "ffe3d3 ff7a59 ff3d7f 7a3cff 2f2a5a",
     "Peach Season|Call Me Later|Lemonade Teeth|Parking Lot|Good at This|Confetti|Bad Timing"),
    ("Sable Wren", "Ash & Honey", 2022, "Soul", "dunes", "2a120c 7c2d12 d9732b f6b758 ffe9c2",
     "Ash & Honey|Slow Burn|Mama's Radio|Copper Moon|Tenderly|Hold the Door"),
    ("Ferro", "Concrete Garden", 2024, "Techno", "halftone", "0c0c0e f2f2f2 f2f2f2 e8ff3a e8ff3a",
     "Rebar|Concrete Garden|Pressure|Loading Dock|Steel Bloom|04:44"),
    ("Yuki Amano", "Paper Cranes", 2021, "Classical", "folds", "f4f0ea d94f4f 23395b 9fb8ad e8c07d",
     "Prelude: A Single Sheet|Paper Cranes|Valley Fold|Mountain Fold|A Thousand|Postlude"),
    ("Isla Moreau", "Lanterns", 2022, "Dream Pop", "bokeh", "120b2e 4b2a7b e66bb1 ffc36b fff1cf",
     "Lanterns|Paper Boats|Dusk Parade|Slow Dance|Fireflies|The Last Ferry"),
    ("Northbound Local", "Timetables", 2018, "Indie Rock", "stripes", "f3e9d2 114b5f e4572e f3a712 1a936f",
     "Platform 2|Timetables|Window Seat|Delay|Suburbs|Terminus"),
    ("Aether & Pulse", "Neon Shrine", 2022, "Synthwave", "sun", "0b0420 3b0a63 d1105a ff7a3d ffe27a",
     "Torii|Neon Shrine|Vending Machine Glow|Rain on Asphalt|Lucky Cat|Fade Lines"),
    ("Celeste Oduya", "Gold Standard", 2023, "Soul", "arcs", "1b1210 5a2a1a c9772c f0c05a fff2d0",
     "Gold Standard|Church Shoes|Everything She Said|Slow Applause|Velvet Rope|Encore"),
    ("Royal Ensemble", "Live at Symphony Hall", 2017, "Classical", "columns", "1a0d12 5c1a2b a63446 e0b973 f7ead0",
     "Overture|Adagio|Scherzo|Intermezzo|Finale"),
    ("Aether & Pulse", "Analog Dawn", 2021, "Synthwave", "horizon", "10052a 5b1a8b f0418c ff9c5b ffe8a3",
     "Warm Up|Analog Dawn|Patch Cables|Sunrise Drive|Tape Hiss|Slow Fade"),
    ("Low Meadow", "Rain Kit", 2024, "Lo-Fi", "drops", "10222b 1f4e5f 79a8a9 aacfd0 f4f7f7",
     "Drizzle|Rain Kit|Tea First|Page 40|Window Drum|Umbrella|Puddles"),
    ("Vera Koslov", "Nocturnes for No One", 2020, "Classical", "keys", "f5f3ee 16161a 16161a b08d57 b08d57",
     "Nocturne I|Nocturne II|Nocturne III|Nocturne IV|Nocturne V"),
    ("The Paper Lanterns", "Postcards", 2024, "Indie Rock", "stamps", "fbf3e4 ef6351 f7b267 2a9d8f 264653",
     "Greetings From|Postcards|Motel Pool|Wish You Were|Sunburn|Return to Sender"),
]

LYRICS = """The harbor hums a quarter tone too low
I count the boats and let the evening go
You left a light on somewhere past the pier
And every wave keeps saying you were here

Slow tide, carry me over
Slow tide, bring me in closer
All of the night in the palm of your hand
Turning to silver and turning to sand

The radio is talking in its sleep
It tells me all the secrets that you keep
I write your name in salt along the glass
And watch the morning wash it as I pass

Slow tide, carry me over
Slow tide, bring me in closer
All of the night in the palm of your hand
Turning to silver and turning to sand""".splitlines()


def rgb(color: str) -> np.ndarray:
    return np.array([int(color[i : i + 2], 16) for i in (0, 2, 4)], dtype=float)


def ramp(colors: list, t: np.ndarray) -> np.ndarray:
    """Colors along a line from 0 to 1."""
    t = np.clip(t, 0, 1) * (len(colors) - 1)
    low = np.minimum(t.astype(int), len(colors) - 2)
    table, part = np.array(colors), (t - low)[..., None]
    return table[low] * (1 - part) + table[low + 1] * part


def noise(rng: np.random.Generator, detail: int, size: int = EDGE) -> np.ndarray:
    """Soft clouds between 0 and 1."""
    total, weight = np.zeros((size, size)), 0.0
    for octave in range(4):
        cells = detail * 2**octave
        grid = Image.fromarray(rng.random((cells + 1, cells + 1)).astype(np.float32))
        layer = np.asarray(grid.resize((size, size), Image.Resampling.BICUBIC))
        total += layer / 2**octave
        weight += 1 / 2**octave
    total /= weight
    return (total - total.min()) / (total.max() - total.min())


def picture(pixels: np.ndarray) -> Image.Image:
    return Image.fromarray(np.clip(pixels, 0, 255).astype(np.uint8), "RGB")


def flat(color: np.ndarray) -> Image.Image:
    return Image.new("RGB", (EDGE, EDGE), tuple(int(part) for part in color))


def ink(color: np.ndarray, alpha: float = 1.0) -> tuple:
    return (*(int(part) for part in color), int(255 * alpha))


def draw_over(base: Image.Image, paint, scale: int = 2) -> Image.Image:
    """Let `paint` draw in coordinates from 0 to 1000, with smooth edges."""
    layer = Image.new("RGBA", (EDGE * scale, EDGE * scale), (0, 0, 0, 0))
    paint(ImageDraw.Draw(layer), lambda *points: [point * scale for point in points])
    layer = layer.resize((EDGE, EDGE), Image.Resampling.LANCZOS)
    return Image.alpha_composite(base.convert("RGBA"), layer).convert("RGB")


Y, X = np.mgrid[0:EDGE, 0:EDGE] / EDGE


def mesh(c, rng):
    field = np.zeros((EDGE, EDGE, 3)) + c[0]
    for color in (c[1], c[2], c[3], c[4], c[1], c[2]):
        x, y, reach = rng.uniform(0, 1), rng.uniform(0, 1), rng.uniform(0.25, 0.5)
        glow = np.exp(-(((X - x) ** 2 + (Y - y) ** 2) / reach**2) * 2)[..., None]
        field = field * (1 - glow) + color * glow
    return picture(field)


def sea(c, rng):
    sky = ramp([c[0], c[1], c[2], c[3]], Y / 0.62)
    disc = np.hypot(X - 0.5, Y - 0.5)
    glow = np.exp(-((disc / 0.3) ** 2))[..., None]
    sky = sky * (1 - glow * 0.7) + c[4] * glow * 0.7
    edge = np.clip((0.135 - disc) * 500, 0, 1)[..., None]
    sky = sky * (1 - edge) + c[4] * edge
    water = ramp([c[2], c[1], c[0]], (Y - 0.58) / 0.42)
    depth = np.clip(Y - 0.58, 1e-4, 1)
    ripple = np.sin(1 / (depth + 0.035) * 9 + noise(rng, 6) * 7)
    path = np.exp(-(((X - 0.5) / (0.07 + depth * 0.55)) ** 2))
    shine = np.clip(ripple * 0.5 + 0.35, 0, 1) * path
    water = water * (1 - shine[..., None]) + c[3] * shine[..., None]
    return picture(np.where((Y > 0.58)[..., None], water, sky))


def rings(c, rng):
    distance = np.hypot(X - 0.5, Y - 0.5)
    bands = 13
    step = np.floor(distance * bands * 1.45)
    turn = (np.arctan2(Y - 0.5, X - 0.5) / math.tau + step * 0.137) % 1
    tone = np.abs(turn * 2 - 1)
    color = ramp([c[0], c[1], c[2], c[3], c[4]], tone * (1.05 - distance * 0.9))
    gap = np.abs((distance * bands * 1.45) % 1 - 0.5) > 0.44
    color[gap] = c[0]
    color[distance > 0.655] = c[0]
    return picture(color)


def ridges(c, rng, start, rows, height, rough):
    image = ramp([c[4], c[3], c[2]], Y / 0.7)
    for row in range(rows):
        part = row / (rows - 1)
        line = np.interp(np.arange(EDGE), np.linspace(0, EDGE, rough), rng.random(rough))
        kernel = np.hanning(260 - int(part * 60))
        line = np.convolve(np.pad(line, 200, "edge"), kernel / kernel.sum(), "same")[200:-200]
        crest = start + (0.98 - start) * part - (line - 0.5) * height
        color = ramp([c[2], c[1], c[0]], np.array(part))
        fog = np.clip((Y - crest) * 3, 0, 0.35)[..., None]
        image = np.where((Y > crest)[..., None], color * (1 - fog) + c[3] * fog * (1 - part) + color * fog * part, image)
    return image


def hills(c, rng):
    image = ridges(c, rng, 0.42, 6, 0.42, 9)
    base = picture(image)
    return draw_over(base, lambda d, s: d.ellipse(s(610, 130, 770, 290), fill=ink(c[4])))


def dunes(c, rng):
    image = ridges(c, rng, 0.5, 5, 0.6, 5)
    return draw_over(picture(image), lambda d, s: d.ellipse(s(180, 170, 430, 420), fill=ink(c[4])))


def shapes(c, rng):
    def paint(d, s):
        q = 250
        d.rectangle(s(0, 0, 500, 500), fill=ink(c[1]))
        d.pieslice(s(0, 0, 1000, 1000), 180, 270, fill=ink(c[2]))
        d.rectangle(s(500, 0, 1000, 500), fill=ink(c[3]))
        d.ellipse(s(500 + 90, 90, 1000 - 90, 410), fill=ink(c[4]))
        d.pieslice(s(500 + 90, 90, 1000 - 90, 410), 90, 270, fill=ink(c[0]))
        d.rectangle(s(0, 500, 500, 1000), fill=ink(c[0]))
        for i in range(5):
            d.rectangle(s(0, 500 + i * 100, 500, 550 + i * 100), fill=ink(c[4]))
        d.rectangle(s(500, 500, 1000, 1000), fill=ink(c[2]))
        d.polygon(s(500, 1000, 1000, 500, 1000, 1000), fill=ink(c[1]))
        d.pieslice(s(500 - q, 500 - q, 500 + q, 500 + q), 0, 90, fill=ink(c[3]))
    return draw_over(flat(c[4]), paint)


def moon(c, rng):
    sky = ramp([c[0], c[1], c[2]], Y**1.4)
    stars = rng.random((EDGE, EDGE)) > 0.9994
    base = picture(sky)
    base = Image.composite(flat(c[4]), base, Image.fromarray((stars * 200).astype(np.uint8)).filter(ImageFilter.MaxFilter(3)))
    glow = np.exp(-((np.hypot(X - 0.5, Y - 0.4) / 0.36) ** 2)) * 150
    base = Image.composite(flat(c[3]), base, Image.fromarray(glow.astype(np.uint8)))

    def paint(d, s):
        d.ellipse(s(330, 230, 670, 570), fill=ink(c[3]))
        x = 0
        pick = random.Random(4)
        while x < 1000:
            wide, tall = pick.randint(60, 130), pick.randint(150, 330)
            d.rectangle(s(x, 1000 - tall, x + wide, 1000), fill=ink(c[0]))
            for wx in range(x + 14, x + wide - 20, 26):
                for wy in range(1000 - tall + 20, 985, 34):
                    if pick.random() < 0.28:
                        d.rectangle(s(wx, wy, wx + 11, wy + 16), fill=ink(c[3]))
            x += wide
    return draw_over(base, paint)


def contours(c, rng):
    field = noise(rng, 3) * 14
    slope = np.hypot(*np.gradient(field))
    near = np.abs(field - np.round(field)) / (slope + 1e-6)
    line = np.clip(1.9 - near, 0, 1)[..., None]
    image = c[0] * (1 - line) + c[1] * line
    base = picture(image)
    return draw_over(base, lambda d, s: d.ellipse(s(640, 180, 800, 340), fill=ink(c[3])))


def word(text, size, name="Manrope-ExtraBold"):
    return text, ImageFont.truetype(str(FONTS / f"{name}.ttf"), size * 2)


def type_cover(c, rng):
    def paint(d, s):
        d.rectangle(s(0, 0, 1000, 1000), fill=ink(c[0]))
        for i, text in enumerate(("Blue", "Led", "ger.")):
            text, font = word(text, 330)
            d.text(s(48, -50 + i * 290), text, font=font, fill=ink(c[1]))
        d.ellipse(s(720, 690, 930, 900), fill=ink(c[3]))
    return draw_over(flat(c[0]), paint)


def petals(c, rng):
    angle, distance = np.arctan2(Y - 0.5, X - 0.5), np.hypot(X - 0.5, Y - 0.5)
    image = np.zeros((EDGE, EDGE, 3)) + c[0]
    for layer in range(7):
        reach = 0.62 - layer * 0.08
        edge = reach * (0.72 + 0.28 * np.abs(np.cos(angle * 4 + layer * 0.55)))
        inside = np.clip((edge - distance) * 400, 0, 1)[..., None]
        shade = ramp([c[1], c[2], c[3], c[4]], np.clip(layer / 7 + (distance / edge) * 0.32, 0, 1))
        image = image * (1 - inside) + shade * inside
    return picture(image)


def glass(c, rng):
    base = np.asarray(mesh([c[0], c[1], c[2], c[3], c[4]], rng)).astype(float)
    bars = 14
    place = X * bars
    inside = place - np.floor(place)
    shifted = np.clip((np.floor(place) + 0.5) / bars + (inside - 0.5) * 0.5 * np.abs(inside - 0.5) * 3, 0, 0.999)
    image = base[(Y * EDGE).astype(int), (shifted * EDGE).astype(int)]
    light = 0.78 + 0.36 * inside
    return picture(image * light[..., None])


def flow(c, rng):
    field = noise(rng, 2) * math.tau * 1.3

    def paint(d, s):
        pick = random.Random(7)
        for _ in range(850):
            x, y = pick.uniform(-50, 1050), pick.uniform(-50, 1050)
            points = []
            for _ in range(46):
                points += [x, y]
                angle = field[int(np.clip(y, 0, 999)), int(np.clip(x, 0, 999))]
                x, y = x + math.cos(angle) * 7, y + math.sin(angle) * 7
            color = pick.choices((c[1], c[2], c[3], c[4]), (6, 2, 2, 1))[0]
            d.line(s(*points), fill=ink(color), width=pick.choice((4, 8, 14)), joint="curve")
    return draw_over(flat(c[0]), paint)


def circles(c, rng):
    image = np.zeros((EDGE, EDGE, 3)) + c[0]
    for x, y, r, color in ((0.36, 0.4, 0.3, c[1]), (0.64, 0.42, 0.3, c[2]), (0.5, 0.66, 0.3, c[3])):
        inside = np.clip((r - np.hypot(X - x, Y - y)) * 500, 0, 1)[..., None]
        image = image * (1 - inside) + image * color / 255 * inside
    return picture(image)


def halftone(c, rng):
    cells = 34
    cx, cy = (np.floor(X * cells) + 0.5) / cells, (np.floor(Y * cells) + 0.5) / cells
    light = np.clip(1.15 - np.hypot(cx - 0.38, cy - 0.34) * 2.1, 0.05, 1) * (np.hypot(cx - 0.5, cy - 0.5) < 0.42)
    dot = np.clip((light * 0.68 / cells - np.hypot(X - cx, Y - cy)) * 900, 0, 1)[..., None]
    image = c[0] * (1 - dot) + c[1] * dot
    base = picture(image)
    return draw_over(base, lambda d, s: d.rectangle(s(700, 780, 880, 960), fill=ink(c[3])))


def folds(c, rng):
    def paint(d, s):
        for x, y, turn, color in ((305, 305, 0, 1), (695, 305, 1, 2), (305, 695, 2, 3), (695, 695, 3, 4)):
            size = 190
            corners = [(-1, -1), (1, -1), (1, 1), (-1, 1)]
            corners = corners[turn:] + corners[:turn]
            at = [(x + a * size, y + b * size) for a, b in corners]
            for i, light in enumerate((1.0, 0.86, 0.7)):
                points = [*at[0], *at[i + 1], *(at[(i + 2) % 4] if i < 2 else (x, y))]
                d.polygon(s(*points), fill=ink(c[color] * light))
    return draw_over(flat(c[0]), paint)


def bokeh(c, rng):
    base = ramp([c[0], c[1]], Y * 0.9 + noise(rng, 2) * 0.3)
    for _ in range(46):
        x, y, r = rng.uniform(0, 1), rng.beta(2.2, 1.6), rng.uniform(0.02, 0.1)
        color = ramp([c[2], c[3], c[4]], np.array(rng.random()))
        distance = np.hypot(X - x, Y - y)
        inside = np.clip((r - distance) * 160, 0, 1) * (0.35 + 0.45 * np.clip(distance / r, 0, 1) ** 4)
        halo = np.exp(-((distance / (r * 2.4)) ** 2)) * 0.22
        glow = np.clip(inside * rng.uniform(0.5, 1) + halo, 0, 1)[..., None]
        base = base + (color - base) * glow
    return picture(base)


def stripes(c, rng):
    def paint(d, s):
        for i, color in enumerate((1, 2, 3, 4)):
            a = 120 + i * 86
            d.line(s(-60, a + 380, 420, a + 380), fill=ink(c[color]), width=2 * 62)
            r = 500 - i * 86
            d.arc(s(420 - r - 31, a + 380 - 31, 420 + r + 31, a + 380 + 2 * r + 31), 270, 360, fill=ink(c[color]), width=2 * 62)
            d.rectangle(s(420 + r - 31, a + 380 + r, 420 + r + 31, 1060), fill=ink(c[color]))
        d.ellipse(s(120, 100, 330, 310), fill=ink(c[2]))
    return draw_over(flat(c[0]), paint)


def sun(c, rng):
    image = ramp([c[0], c[1], c[2]], Y)
    distance = np.hypot(X - 0.5, Y - 0.48)
    disc = ramp([c[4], c[3], c[2]], (Y - 0.16) / 0.64)
    cut = (Y > 0.46) & (((Y - 0.46) * 17 % 1) < (Y - 0.4) * 1.35)
    inside = np.clip((0.32 - distance) * 500, 0, 1) * ~cut
    glow = np.exp(-((distance / 0.42) ** 2))[..., None] * 0.45
    image = image * (1 - glow) + c[2] * glow
    return picture(image * (1 - inside[..., None]) + disc * inside[..., None])


def arcs(c, rng):
    def paint(d, s):
        for row in range(4):
            for column in range(4):
                x, y = column * 250, row * 250
                for i, color in enumerate((1, 2, 3, 4)):
                    r = 250 - i * 56
                    if (row + column) % 2:
                        box, at = (x - r, y + 250 - r, x + r, y + 250 + r), (270, 360)
                    else:
                        box, at = (x + 250 - r, y + 250 - r, x + 250 + r, y + 250 + r), (180, 270)
                    d.pieslice(s(*box), *at, fill=ink(c[color]))
    return draw_over(flat(c[0]), paint)


def columns(c, rng):
    place = X * 9
    inside = place - np.floor(place)
    light = np.sin(inside * math.pi) ** 1.3
    fade = np.clip(1.25 - np.abs(X - 0.5) * 1.8, 0, 1) * np.clip(1.15 - Y * 0.75, 0, 1)
    return picture(ramp([c[0], c[1], c[2], c[3], c[4]], light * fade))


def horizon(c, rng):
    image = ramp([c[0], c[1], c[2], c[3], c[4]], Y / 0.6)
    depth = np.clip(Y - 0.6, 1e-4, 1)
    across = np.abs(((X - 0.5) / depth * 0.5) % 1 - 0.5) * depth * 2
    along = np.abs((0.32 / depth) % 1 - 0.5) * depth**2 * 6
    grid = np.clip(1 - np.minimum(across * 260, along * 160), 0, 1)
    floor = ramp([c[1], c[0]], depth / 0.25)
    floor = floor * (1 - grid[..., None]) + c[2] * grid[..., None]
    return picture(np.where((Y > 0.6)[..., None], floor, image))


def drops(c, rng):
    base = picture(ramp([c[0], c[1], c[2]], Y * 0.7 + noise(rng, 2) * 0.4))

    def paint(d, s):
        pick = random.Random(12)
        for _ in range(120):
            x, y, long = pick.uniform(0, 1000), pick.uniform(-100, 1000), pick.uniform(40, 190)
            wide = pick.choice((6, 10, 16))
            color = pick.choice((c[3], c[4], c[2]))
            d.rounded_rectangle(s(x, y, x + wide, y + long), radius=wide, fill=ink(color, pick.uniform(0.35, 0.95)))
    return draw_over(base, paint)


def keys(c, rng):
    def paint(d, s):
        for i in range(7):
            d.rectangle(s(i * 143 + 139, 0, i * 143 + 145, 1000), fill=ink(c[1], 0.22))
            if i not in (2, 6):
                d.rounded_rectangle(s(i * 143 + 98, -30, i * 143 + 186, 590), radius=20, fill=ink(c[1]))
        d.ellipse(s(466, 740, 530, 804), fill=ink(c[3]))
    return draw_over(flat(c[0]), paint)


def stamps(c, rng):
    def paint(d, s):
        for row in range(3):
            for column in range(3):
                x, y, color = 90 + column * 285, 90 + row * 285, (row * 2 + column) % 4 + 1
                d.rounded_rectangle(s(x, y, x + 250, y + 250), radius=28, fill=ink(c[color]))
                other = c[(color + 1) % 4 + 1]
                kind = (row + column * 2) % 3
                if kind == 0:
                    d.ellipse(s(x + 55, y + 55, x + 195, y + 195), fill=ink(c[0]))
                elif kind == 1:
                    d.pieslice(s(x + 25, y + 85, x + 225, y + 285), 180, 360, fill=ink(other))
                else:
                    d.polygon(s(x + 125, y + 45, x + 210, y + 200, x + 40, y + 200), fill=ink(c[0]))
    return draw_over(flat(c[0]), paint)


STYLES = {**{f.__name__: f for f in (
    mesh, sea, rings, hills, dunes, shapes, moon, contours, petals, glass, flow, circles, halftone,
    folds, bokeh, stripes, sun, arcs, columns, horizon, drops, keys, stamps)}, "type": type_cover}


def cover(style: str, colors: str, seed: int) -> Image.Image:
    rng = np.random.default_rng(seed)
    image = np.asarray(STYLES[style]([rgb(color) for color in colors.split()], rng)).astype(float)
    grain = rng.normal(0, 3.2, (EDGE, EDGE, 1))  # Like print, and it keeps gradients from banding.
    return picture(image + grain)


def lyrics() -> str:
    """Every word with its time."""
    pick, at, lines = random.Random(3), 14.0, []
    stamp = lambda t: f"{int(t // 60):02d}:{t % 60:05.2f}"
    for line in LYRICS:
        if not line:
            at += 6
            continue
        parts, start = [], at
        for text in line.split():
            parts.append(f"<{stamp(at)}> {text}")
            at += 0.22 + len(text) * 0.055 + pick.uniform(0, 0.12)
        lines.append(f"[{stamp(start)}] " + " ".join(parts) + f" <{stamp(at)}>")
        at += 0.9
    return "\n".join(lines) + "\n"


def make_track(file: Path, seconds: int, rate: int, tags: dict, art: Picture) -> None:
    source = f"anullsrc=channel_layout=stereo:sample_rate={rate}"
    depth = ["-sample_fmt", "s32", "-bits_per_raw_sample", "24"] if rate > 48000 else ["-sample_fmt", "s16"]
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", source, "-t", str(seconds),
                    *depth, str(file)], check=True)
    audio = FLAC(file)
    audio.update({key: str(value) for key, value in tags.items()})
    audio.add_picture(art)
    audio.save()


def main() -> None:
    output = Path(sys.argv[1])
    pick = random.Random(1)
    with ThreadPoolExecutor(3) as pool:
        jobs = []
        for number, (artist, album, year, genre, style, colors, names) in enumerate(ALBUMS):
            folder = output / artist / album
            folder.mkdir(parents=True, exist_ok=True)
            cover(style, colors, number).save(folder / "cover.jpg", quality=92)
            art = Picture()
            art.type, art.mime, art.data = 3, "image/jpeg", (folder / "cover.jpg").read_bytes()
            names, rate = names.split("|"), pick.choice((44100, 44100, 96000))
            for index, title in enumerate(names, 1):
                tags = {"title": title, "artist": artist, "albumartist": artist, "album": album, "date": year,
                        "genre": genre, "tracknumber": f"{index}/{len(names)}"}
                file = folder / f"{index:02d} {title.replace(':', ' -')}.flac"
                jobs.append(pool.submit(make_track, file, pick.randint(168, 312), rate, tags, art))
        for job in jobs:
            job.result()
    song = output / "Isla Moreau" / "Slow Tide" / "02 Slow Tide.lrc"
    song.write_text(lyrics(), encoding="utf-8")


if __name__ == "__main__":
    main()
