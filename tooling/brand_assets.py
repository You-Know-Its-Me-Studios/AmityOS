"""Derive the Amity emblem images from the supplied wallpaper.

    python tooling/brand_assets.py

The emblem is not redrawn: the wallpaper's own pixels are kept and the editable mask
`assets/icons/source/amity-mask.svg` removes everything around them (see
`assets/icons/BRAND-SOURCE.md`). The result is written at several sizes to
`crates/amity-ui/assets/emblem/`, because the interface shows the emblem from 16 to 124
logical pixels and a texture should not be scaled down by more than a factor of two.

Needs Pillow. Run it again only when the wallpaper or the mask changes; the outputs are
committed.
"""
import re
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
WALLPAPER = ROOT / 'assets/wallpapers/amity-default.png'
MASK = ROOT / 'assets/icons/source/amity-mask.svg'
OUT = ROOT / 'crates/amity-ui/assets/emblem'
SIZES = (48, 96, 192, 384)
SUPERSAMPLE = 4


def flatten(path_data):
    """Points of an SVG path that uses only absolute M, L, C and Z."""
    tokens = re.findall(r'[MLCZ]|-?\d+(?:\.\d+)?', path_data)
    points, numbers, command, index = [], [], None, 0
    current = (0.0, 0.0)

    def take(count):
        nonlocal index
        values = [float(v) for v in tokens[index:index + count]]
        index += count
        return values

    while index < len(tokens):
        token = tokens[index]
        if token in 'MLCZ':
            command = token
            index += 1
            if command == 'Z':
                continue
        if command in 'ML':
            x, y = take(2)
            current = (x, y)
            points.append(current)
        elif command == 'C':
            x1, y1, x2, y2, x3, y3 = take(6)
            x0, y0 = current
            for step in range(1, 33):
                t = step / 32
                a, b, c, d = (1 - t) ** 3, 3 * (1 - t) ** 2 * t, 3 * (1 - t) * t * t, t ** 3
                points.append((a * x0 + b * x1 + c * x2 + d * x3, a * y0 + b * y1 + c * y2 + d * y3))
            current = (x3, y3)
        else:
            raise ValueError(f'unsupported path command {command!r}')
    del numbers
    return points


def main():
    wallpaper = Image.open(WALLPAPER).convert('RGB')
    svg = MASK.read_text(encoding='utf-8')
    width, height = (int(v) for v in re.search(r'width="(\d+)" height="(\d+)"', svg).groups())
    if (width, height) != wallpaper.size:
        sys.exit(f'the mask is {width}x{height} but the wallpaper is {wallpaper.size}')

    big = (width * SUPERSAMPLE, height * SUPERSAMPLE)
    mask = Image.new('L', big, 0)
    draw = ImageDraw.Draw(mask)
    for fill, data in re.findall(r'<path fill="(#[0-9a-fA-F]{6})" d="([^"]+)"', svg):
        points = [(x * SUPERSAMPLE, y * SUPERSAMPLE) for x, y in flatten(data)]
        draw.polygon(points, fill=255 if fill.lower() == '#ffffff' else 0)
    mask = mask.resize((width, height), Image.LANCZOS)

    left, top, right, bottom = mask.getbbox()
    side = max(right - left, bottom - top)
    square = Image.new('RGBA', (side, side), (0, 0, 0, 0))
    cutout = wallpaper.crop((left, top, right, bottom)).convert('RGBA')
    cutout.putalpha(mask.crop((left, top, right, bottom)))
    square.paste(cutout, ((side - (right - left)) // 2, (side - (bottom - top)) // 2))

    OUT.mkdir(parents=True, exist_ok=True)
    # Scale with premultiplied alpha, so that removed background does not bleed into the edge.
    red, green, blue, alpha = square.split()
    premultiplied = Image.merge('RGBA', [ImageChops.multiply(c, alpha) for c in (red, green, blue)] + [alpha])
    for size in SIZES:
        small = premultiplied.resize((size, size), Image.LANCZOS)
        r, g, b, a = small.split()
        lut = a.point(lambda v: v)
        pixels = [
            (0, 0, 0, 0) if pa == 0 else (min(255, pr * 255 // pa), min(255, pg * 255 // pa), min(255, pb * 255 // pa), pa)
            for pr, pg, pb, pa in zip(r.getdata(), g.getdata(), b.getdata(), lut.getdata())
        ]
        out = Image.new('RGBA', (size, size))
        out.putdata(pixels)
        out.save(OUT / f'emblem-{size}.png', optimize=True)
        print(f'emblem-{size}.png', (OUT / f'emblem-{size}.png').stat().st_size, 'bytes')
    print('source square', side, 'px; emblem box', (left, top, right, bottom))


if __name__ == '__main__':
    main()
