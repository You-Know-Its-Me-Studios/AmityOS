"""Enlarge regions of a reference and a capture side by side, for a close look.

    python tooling/design/zoom.py NN CAPTURE X0,Y0,X1,Y1 [X0,Y0,X1,Y1 ...] [--scale 6]

Coordinates are logical pixels. Left: reference. Right: capture.
Writes .cache/tmp/compare/NN-zoom.png.
"""
import sys
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import measure  # noqa: E402

args = sys.argv[1:]
scale = 6
if '--scale' in args:
    at = args.index('--scale')
    scale = int(args[at + 1])
    del args[at:at + 2]
number, capture = args[0], args[1]
reference = Image.open(sorted(measure.SRC.glob(f'{number} - *.png'))[0]).convert('RGB')
shot = Image.open(capture).convert('RGB')
rows = []
for box in args[2:]:
    x0, y0, x1, y1 = (int(float(v) * 2) for v in box.split(','))
    pair = []
    for image in (reference, shot):
        crop = image.crop((x0, y0, x1, y1))
        pair.append(crop.resize((crop.width * scale // 2, crop.height * scale // 2), Image.NEAREST))
    row = Image.new('RGB', (pair[0].width * 2 + 8, pair[0].height), (255, 0, 255))
    row.paste(pair[0], (0, 0))
    row.paste(pair[1], (pair[0].width + 8, 0))
    rows.append(row)
out = Image.new('RGB', (max(r.width for r in rows), sum(r.height + 8 for r in rows)), (70, 70, 70))
y = 0
for row in rows:
    out.paste(row, (0, y))
    y += row.height + 8
target = HERE.parent.parent / '.cache/tmp/compare' / f'{number}-zoom.png'
target.parent.mkdir(parents=True, exist_ok=True)
out.save(target)
print(target, out.size)
