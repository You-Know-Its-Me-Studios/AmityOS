"""Save a region of a design reference for a close look.

    python tooling/design/crop.py NN X0,Y0,X1,Y1 [SCALE]

Coordinates are logical pixels; SCALE is relative to the reference's pixels (default 1).
Writes .cache/tmp/compare/NN-crop.png.
"""
import sys
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import measure  # noqa: E402

number = sys.argv[1]
x0, y0, x1, y1 = (int(float(v) * 2) for v in sys.argv[2].split(','))
scale = float(sys.argv[3]) if len(sys.argv) > 3 else 1.0
image = Image.open(sorted(measure.SRC.glob(f'{number} - *.png'))[0]).convert('RGB').crop((x0, y0, x1, y1))
if scale != 1.0:
    image = image.resize((int(image.width * scale), int(image.height * scale)), Image.LANCZOS)
target = HERE.parent.parent / '.cache/tmp/compare' / f'{number}-crop.png'
target.parent.mkdir(parents=True, exist_ok=True)
image.save(target)
print(target, image.size)
