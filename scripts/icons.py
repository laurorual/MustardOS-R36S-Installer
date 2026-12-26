#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Draws the app's icon (the card of its first screen, with an arrow into it)
for every system: scripts/icons.py   (needs Pillow)"""
from pathlib import Path
from PIL import Image, ImageDraw

APP = Path(__file__).resolve().parent.parent / 'app'
RES = APP / 'gen/android/app/src/main/res'
DARK, MUSTARD = (28, 27, 24, 255), (218, 172, 64, 255)
N = 2048


def card(height, ink=DARK):
    """The card on nothing, `height` of the picture's height."""
    im = Image.new('RGBA', (N, N))
    d = ImageDraw.Draw(im)
    u = N * height / 138  # the first screen's card is 106 x 138
    x, y = (N - 106 * u) / 2, (N - 138 * u) / 2
    box = lambda a, b, c, e: (x + a * u, y + b * u, x + c * u, y + e * u)
    d.rounded_rectangle(box(0, 0, 106, 138), 13 * u, MUSTARD, corners=(True, False, True, True))
    d.rectangle(box(70, -1, 107, 36), (0, 0, 0, 0))
    d.pieslice(box(34, 0, 106, 72), 268, 362, MUSTARD)
    for i in range(4):
        d.rectangle(box(17 + 16 * i, 17, 26 + 16 * i, 42), ink)
    d.rectangle(box(46, 60, 60, 94), ink)
    d.polygon([(x + a * u, y + b * u) for a, b in ((27, 88), (79, 88), (53, 118))], ink)
    return im


def on_dark(shape):
    im = Image.new('RGBA', (N, N))
    d = ImageDraw.Draw(im)
    if shape == 'round':
        d.ellipse((0, 0, N - 1, N - 1), DARK)
    else:
        d.rounded_rectangle((0, 0, N - 1, N - 1), N * 0.2, DARK)
    im.alpha_composite(card(0.6 if shape == 'round' else 0.7))
    return im


def save(im, path, size):
    path.parent.mkdir(parents=True, exist_ok=True)
    im.resize((size, size), Image.LANCZOS).save(path, optimize=True)


square, disc = on_dark('square'), on_dark('round')
# Android cuts its own shape out of these: only the middle 66 of 108 is safe
front, single = card(0.44), card(0.44, (0, 0, 0, 0))
save(square, APP / 'icons/icon.png', 512)
square.resize((256, 256), Image.LANCZOS).save(APP / 'icons/icon.ico', sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])
for name, scale in dict(mdpi=1, hdpi=1.5, xhdpi=2, xxhdpi=3, xxxhdpi=4).items():
    d = RES / f'mipmap-{name}'
    save(square, d / 'ic_launcher.png', int(48 * scale))
    save(disc, d / 'ic_launcher_round.png', int(48 * scale))
    save(front, d / 'ic_launcher_foreground.png', int(108 * scale))
    save(single, d / 'ic_launcher_monochrome.png', int(108 * scale))
