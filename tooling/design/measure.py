"""Measure the design screenshots (2x images; coordinates given and printed in logical px).

With `--image PATH` the same probes run on PATH instead, a capture of the running
interface at the same size; `compare.py` uses that to report how far each part is off.

Batch form: measure.py FILE, where each line of FILE is one probe:

    NN h Y [X0 X1 [MIN]]      runs of similar colour along the horizontal line y=Y
    NN v X [Y0 Y1 [MIN]]      runs along the vertical line x=X
    NN p X,Y [X,Y...]         colour at points
    NN box X0,Y0,X1,Y1        most common colours inside a rectangle
    NN corner X,Y tl|tr|bl|br fitted corner radius; X,Y is the outer corner point
    NN rect X,Y [BORDER]      the element around a point in its top-left padding: outer
                              rectangle, fill, border colour and corner radius
    NN text X0,Y0,X1,Y1       bounding box of the pixels that differ from what the text
                              stands on (text height, icon size)
    NN words X0,Y0,X1,Y1      the same for text whose words are the system's own (a date, a
                              name, a number): compare.py compares where it begins and
                              how high it stands, not how wide it is
    NN wordsr X0,Y0,X1,Y1     the same for such text set against its right edge
    NN moved DX,DY            in a capture, what follows stands DX,DY from the reference's
                              place (a dialog that is shorter than the reference's stands
                              lower): it is measured there. `NN moved 0,0` ends it
    NN moved find X0,Y0,X1,Y1 [RX,RY]
                              the same, for a part whose place in a capture depends on
                              the system (a popup above a taskbar button that stands
                              elsewhere): the capture is searched up to RX,RY (default
                              160,16) around the reference's place for the reference's
                              box X0,Y0,X1,Y1, and what follows is measured where it is

A single probe can also be given as arguments.
"""
import math
import sys
from collections import Counter
from pathlib import Path

from PIL import Image

import os

SRC = Path(os.environ.get('AMITY_DESIGN_SCREENS', 'C:/Users/Josh/Downloads/AmityOS-Screens'))
CACHE = {}


OVERRIDE = None  # an image to measure instead of the reference (a capture of the same screen)
MOVED = (0.0, 0.0)  # how far what follows stands from the reference's place in the capture


def load(number):
    if OVERRIDE is not None:
        number = OVERRIDE
    if number not in CACHE:
        if '/' in number or '.' in number:
            CACHE[number] = Image.open(number).convert('RGB')
        else:
            matches = sorted(SRC.glob(f'{number} - *.png'))
            CACHE[number] = Image.open(matches[0]).convert('RGB')
    if OVERRIDE is not None and MOVED != (0.0, 0.0):
        # The capture as if the part stood where the reference has it: every probe then
        # measures and prints in the reference's places.
        key = (number, MOVED)
        if key not in CACHE:
            back = Image.new('RGB', CACHE[number].size)
            back.paste(CACHE[number], (-round(MOVED[0] * 2), -round(MOVED[1] * 2)))
            CACHE[key] = back
        return CACHE[key]
    return CACHE[number]


def hexa(c):
    return '#%02X%02X%02X' % tuple(c)


def dist(a, b):
    return max(abs(x - y) for x, y in zip(a, b))


def runs(image, horizontal, fixed, start, end):
    px = image.load()
    out = []
    first, last = int(start * 2), int(end * 2)
    current, begin = None, first
    for i in range(first, last):
        c = px[i, int(fixed * 2)] if horizontal else px[int(fixed * 2), i]
        if current is None:
            current, begin = c, i
        elif dist(c, current) > 6:
            out.append((begin / 2, i / 2, current))
            current, begin = c, i
    out.append((begin / 2, last / 2, current))
    return out


def corner(image, x, y, which):
    """Fit the radius of a rounded corner from where each row first leaves the outside colour."""
    px = image.load()
    sx = 1 if which in ('tl', 'bl') else -1
    sy = 1 if which in ('tl', 'tr') else -1
    x0 = int(round(x * 2)) + (0 if sx == 1 else -1)
    y0 = int(round(y * 2)) + (0 if sy == 1 else -1)
    samples = []
    for depth in range(0, 40):
        row = y0 + sy * depth
        outside = px[x0 - sx * 6, row]
        for along in range(0, 90):
            if dist(px[x0 + sx * along, row], outside) > 10:
                samples.append((depth + 0.5, along))
                break
    best = None
    for tenth in range(20, 700, 5):
        r = tenth / 10.0
        error = 0.0
        count = 0
        for depth, along in samples:
            if depth >= r:
                expected = 0.0
            else:
                expected = r - math.sqrt(max(r * r - (r - depth) ** 2, 0.0))
            if depth < r * 0.8:
                error += (expected - along) ** 2
                count += 1
        if count >= 4:
            error /= count
            if best is None or error < best[0]:
                best = (error, r)
    return (best[1] / 2, math.sqrt(best[0]) / 2) if best else (0, 0)


def walk(image, x, y, dx, dy, limit=3000):
    """Physical pixels from (x, y) to where the element ends in direction (dx, dy)."""
    px = image.load()
    start = px[x, y]
    steps = 0
    while steps < limit:
        nx, ny = x + dx * (steps + 1), y + dy * (steps + 1)
        if not (0 <= nx < image.width and 0 <= ny < image.height):
            return steps
        if dist(px[nx, ny], start) > 8:
            away = True
            for look in range(2, 14):
                lx, ly = x + dx * (steps + look), y + dy * (steps + look)
                if not (0 <= lx < image.width and 0 <= ly < image.height):
                    break
                if dist(px[lx, ly], start) <= 8:
                    away = False
                    break
            if away:
                return steps
        steps += 1
    return steps


def rect_around(image, x, y, border):
    px = image.load()
    X, Y = int(x * 2), int(y * 2)
    left = X - walk(image, X, Y, -1, 0)
    right = X + walk(image, X, Y, 1, 0) + 1
    top = Y - walk(image, X, Y, 0, -1)
    bottom = Y + walk(image, X, Y, 0, 1) + 1
    b = int(border * 2)
    outer = ((left - b) / 2, (top - b) / 2, (right + b) / 2, (bottom + b) / 2)
    edge = px[left - 1, Y] if b else px[left, Y]
    radius, error = corner(image, outer[0], outer[1], 'tl')
    radius2, _ = corner(image, outer[2], outer[1], 'tr')
    return outer, px[X, Y], edge, radius, radius2, error


def text_box(image, rect):
    x0, y0, x1, y1 = (int(v * 2) for v in rect)
    crop = image.crop((x0, y0, x1, y1))
    # What the text stands on: the median of the box, channel by channel. On a flat fill
    # that is the fill; on glass, where no two pixels are quite alike and the text's own
    # colour would be the most frequent one, it is still the glass.
    pixels = list(crop.getdata())
    middle = len(pixels) // 2
    background = tuple(sorted(pixel[channel] for pixel in pixels)[middle] for channel in range(3))
    px = crop.load()
    xs, ys = [], []
    strongest, strongest_d = background, 0
    for j in range(crop.height):
        for i in range(crop.width):
            d = dist(px[i, j], background)
            if d > 40:
                xs.append(i)
                ys.append(j)
            if d > strongest_d:
                strongest, strongest_d = px[i, j], d
    if not xs:
        return None
    return ((x0 + min(xs)) / 2, (y0 + min(ys)) / 2, (x0 + max(xs) + 1) / 2, (y0 + max(ys) + 1) / 2,
            background, strongest)


def find_offset(number, box, reach):
    """Where the reference's part in `box` (logical px) stands in the capture: the offset,
    within `reach`, at which the capture is most like the reference there. First by whole
    logical pixels, then by half ones."""
    import numpy as np

    matches = sorted(SRC.glob(f'{number} - *.png'))
    reference = np.asarray(Image.open(matches[0]).convert('RGB'), dtype=np.float32)
    capture = np.asarray(load(number), dtype=np.float32)
    x0, y0, x1, y1 = (int(round(v * 2)) for v in box)
    rx, ry = (int(round(v * 2)) for v in reach)
    part = reference[y0:y1, x0:x1]

    def unlike(dx, dy):
        if y0 + dy < 0 or x0 + dx < 0 or y1 + dy > capture.shape[0] or x1 + dx > capture.shape[1]:
            return float('inf')
        return float(np.abs(capture[y0 + dy:y1 + dy, x0 + dx:x1 + dx] - part).mean())

    coarse = min((unlike(dx, dy), dx, dy) for dy in range(-ry, ry + 1, 2) for dx in range(-rx, rx + 1, 2))
    _, cx, cy = coarse
    fine = min((unlike(dx, dy), dx, dy) for dy in (cy - 1, cy, cy + 1) for dx in (cx - 1, cx, cx + 1))
    return fine[1] / 2, fine[2] / 2


def probe(args):
    global MOVED
    number, mode = args[0], args[1]
    if mode == 'moved' and args[2] == 'find':
        if OVERRIDE is None:
            MOVED = (0.0, 0.0)
            print(f'{" ".join(args)}:\n   what follows is measured where the part stands')
            return
        MOVED = (0.0, 0.0)
        box = [float(v) for v in args[3].split(',')]
        reach = [float(v) for v in args[4].split(',')] if len(args) > 4 else [160.0, 16.0]
        MOVED = find_offset(number, box, reach)
        print(f'{" ".join(args)}:\n   what follows is measured where the part stands: '
              f'{MOVED[0]:g},{MOVED[1]:g} from the reference\'s place')
        return
    if mode == 'moved':
        MOVED = tuple(float(v) for v in args[2].split(','))
        print(f'{" ".join(args)}:\n   what follows is measured {MOVED[0]:g},{MOVED[1]:g} from the reference\'s place')
        return
    image = load(number)
    w, h = image.width / 2, image.height / 2
    label = ' '.join(args)
    if mode in ('h', 'v'):
        fixed = float(args[2])
        limit = w if mode == 'h' else h
        start = float(args[3]) if len(args) > 3 else 0
        end = float(args[4]) if len(args) > 4 else limit
        minimum = float(args[5]) if len(args) > 5 else 1.0
        parts = []
        for a, b, c in runs(image, mode == 'h', fixed, start, end):
            if b - a >= minimum:
                parts.append(f'{a:g}-{b:g}[{b - a:g}]{hexa(c)}')
        print(f'{label}:\n   ' + '  '.join(parts))
    elif mode == 'p':
        px = image.load()
        parts = []
        for point in args[2:]:
            x, y = (float(v) for v in point.split(','))
            parts.append(f'{point}={hexa(px[int(x * 2), int(y * 2)])}')
        print(f'{label}:\n   ' + '  '.join(parts))
    elif mode == 'box':
        x0, y0, x1, y1 = (int(float(v) * 2) for v in args[2].split(','))
        counts = Counter(image.crop((x0, y0, x1, y1)).getdata())
        total = sum(counts.values())
        parts = [f'{hexa(c)} {100 * n / total:.0f}%' for c, n in counts.most_common(5)]
        print(f'{label}:\n   ' + '  '.join(parts))
    elif mode == 'corner':
        x, y = (float(v) for v in args[2].split(','))
        radius, error = corner(image, x, y, args[3])
        print(f'{label}:\n   radius {radius:.1f} (rms {error:.2f})')
    elif mode == 'rect':
        x, y = (float(v) for v in args[2].split(','))
        border = float(args[3]) if len(args) > 3 else 1.0
        outer, fill, edge, radius, radius2, error = rect_around(image, x, y, border)
        print(f'{label}:\n   x {outer[0]:g}..{outer[2]:g} [{outer[2] - outer[0]:g}]  y {outer[1]:g}..{outer[3]:g}'
              f' [{outer[3] - outer[1]:g}]  fill {hexa(fill)}  edge {hexa(edge)}  radius {radius:.1f}/{radius2:.1f}')
    elif mode in ('text', 'words', 'wordsr'):
        # `words` and `wordsr` are text whose words are this system's and not the
        # reference's: measured like any text, and compared by where it begins or ends
        # (compare.py).
        result = text_box(image, [float(v) for v in args[2].split(',')])
        if result is None:
            print(f'{label}:\n   nothing')
        else:
            x0, y0, x1, y1, background, strongest = result
            print(f'{label}:\n   x {x0:g}..{x1:g} [{x1 - x0:g}]  y {y0:g}..{y1:g} [{y1 - y0:g}]'
                  f'  on {hexa(background)}  ink {hexa(strongest)}')


def main():
    global OVERRIDE
    if '--image' in sys.argv:
        at = sys.argv.index('--image')
        OVERRIDE = sys.argv[at + 1]
        del sys.argv[at:at + 2]
    if len(sys.argv) == 2:
        for line in Path(sys.argv[1]).read_text(encoding='utf-8').splitlines():
            line = line.split('#')[0].strip()
            if line:
                try:
                    probe(line.split())
                except Exception as error:  # keep going: one bad probe must not hide the rest
                    print(f'{line}:\n   failed: {error}')
    else:
        probe(sys.argv[1:])


if __name__ == '__main__':
    main()
