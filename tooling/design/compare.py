"""Compare a capture of the running interface with its design reference.

    python tooling/design/compare.py NN CAPTURE [--probes FILE] [--save] [--crop X0,Y0,X1,Y1]

NN is the reference's number (01 to 38); CAPTURE is the frame written by
tooling/design_capture.sh (PPM or PNG, same pixel size as the reference).

It prints how different the two images are, and with --probes how far each measured
part (probes as for measure.py) is from its place in the reference. The capture shows
this system's state, so its words and numbers are not the reference's: the difference of
the pixels says how alike the two pictures are as a whole, and the probes say whether
the parts stand where the reference has them. It always writes,
for looking at while working (not committed):

    .cache/tmp/compare/NN-pair.png    reference above, capture below, at half size
    .cache/tmp/compare/NN-diff.png    where they differ, brightened

--crop limits those two images to a region (logical pixels) at full size.
--save also writes docs/design/verification/NN-<name>.jpg (reference left, capture
right) and records the numbers in docs/design/verification/results.json.

Needs Pillow.
"""
import json
import re
import subprocess
import sys
from pathlib import Path

from PIL import Image, ImageChops

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
sys.path.insert(0, str(HERE))
import measure  # noqa: E402

WORK = ROOT / '.cache/tmp/compare'
VERIFY = ROOT / 'docs/design/verification'


def reference_path(number):
    return sorted(measure.SRC.glob(f'{number} - *.png'))[0]


def slug(path):
    name = path.stem.split(' - ', 1)[1]
    return re.sub(r'[^a-z0-9]+', '-', name.lower()).strip('-')


def metrics(reference, capture):
    difference = ImageChops.difference(reference, capture).convert('L')
    histogram = difference.histogram()
    total = sum(histogram)
    mean = sum(level * count for level, count in enumerate(histogram)) / total
    return {
        'mean_difference': round(mean, 3),
        'percent_over_8': round(100 * sum(histogram[9:]) / total, 2),
        'percent_over_32': round(100 * sum(histogram[33:]) / total, 2),
    }


def probe_lines(probe_file, image=None):
    command = [sys.executable, '-X', 'utf8', '-B', '-W', 'ignore', str(HERE / 'measure.py')]
    if image:
        command += ['--image', str(image)]
    command.append(str(probe_file))
    output = subprocess.run(command, capture_output=True, text=True, encoding='utf-8').stdout.splitlines()
    return [(output[i].rstrip(':'), output[i + 1].strip()) for i in range(0, len(output) - 1, 2)]


def numbers(text):
    return [float(v) for v in re.findall(r'(?<![#\w])-?\d+(?:\.\d+)?', text)]


def probe_report(probe_file, capture):
    worst = 0.0
    for (label, expected), (_, actual) in zip(probe_lines(probe_file), probe_lines(probe_file, capture)):
        kind = label.split()[1]
        if kind in ('words', 'wordsr'):
            # Text that says something else than the reference's (a date, a name, a
            # number of this system): where it begins (`wordsr`: where it ends, for text
            # that is set against its right edge) and how high its line stands.
            e, a = numbers(expected), numbers(actual)
            if len(e) >= 6 and len(a) >= 6:
                side = 1 if kind == 'wordsr' else 0
                dx, dy = a[side] - e[side], a[3] - e[3]
                worst = max(worst, abs(dx), abs(dy))
                flag = '' if max(abs(dx), abs(dy)) <= 1.0 else '   <<<'
                ink_e, ink_a = expected.split()[-1], actual.split()[-1]
                extra = '' if ink_e == ink_a else f'  ink {ink_a} (ref {ink_e})'
                edge = 'right' if side else 'left'
                print(f'{label:34} {edge} {dx:+6.1f} top {dy:+6.1f}{flag}{extra}')
            else:
                print(f'{label:34} nothing there   <<<')
            continue
        if kind in ('text', 'rect'):
            e, a = numbers(expected), numbers(actual)
            if len(e) >= 6 and len(a) >= 6:
                # x0 x1 [w] y0 y1 [h]
                dw, dh = a[2] - e[2], a[5] - e[5]
                if kind == 'text':
                    # Ink edges are soft, so a text is compared by its centre.
                    dx, dy = a[0] - e[0] + dw / 2, a[3] - e[3] + dh / 2
                else:
                    dx, dy = a[0] - e[0], a[3] - e[3]
                limit = 1.0 if kind == 'text' else 0.5
                worst = max(worst, abs(dx), abs(dy), abs(dw) / 2, abs(dh) / 2)
                flag = '' if max(abs(dx), abs(dy), abs(dw) / 2, abs(dh) / 2) <= limit else '   <<<'
                extra = ''
                if kind == 'rect':
                    extra = '  ' + ' '.join(actual.split('  ')[2:])
                    extra += '   (ref ' + ' '.join(expected.split('  ')[2:]) + ')'
                else:
                    ink_e, ink_a = expected.split()[-1], actual.split()[-1]
                    if ink_e != ink_a:
                        extra = f'  ink {ink_a} (ref {ink_e})'
                print(f'{label:34} dx {dx:+6.1f} dy {dy:+6.1f} dw {dw:+6.1f} dh {dh:+6.1f}{flag}{extra}')
                continue
        if kind == 'moved':
            # Where what follows is measured: for a part that is found, the capture says
            # something else than the reference, and that is no difference.
            print(f'{label:34} {actual}')
            continue
        if kind == 'corner':
            e, a = numbers(expected), numbers(actual)
            close = len(e) >= 1 and len(a) >= 1 and abs(e[0] - a[0]) <= 0.75
            print(f'{label:34} radius {a[0]:.1f} (ref {e[0]:.1f}){"" if close else "   <<<"}')
            continue
        marker = '' if expected == actual else '   <<<'
        print(f'{label:34} {actual}{marker}')
        if marker:
            print(f'{"":34} {expected}   (reference)')
    print(f'largest offset: {worst:.1f} px')


def main():
    args = sys.argv[1:]
    options = {}
    for name in ('--probes', '--crop'):
        if name in args:
            at = args.index(name)
            options[name] = args[at + 1]
            del args[at:at + 2]
    save = '--save' in args
    if save:
        args.remove('--save')
    number, capture_path = args[0], Path(args[1])

    reference_file = reference_path(number)
    reference = Image.open(reference_file).convert('RGB')
    capture = Image.open(capture_path).convert('RGB')
    if capture.size != reference.size:
        sys.exit(f'the capture is {capture.size} but the reference is {reference.size}')

    result = metrics(reference, capture)
    print(f'{reference_file.name}: mean difference {result["mean_difference"]} of 255; '
          f'{result["percent_over_8"]}% of pixels differ by more than 8, '
          f'{result["percent_over_32"]}% by more than 32')

    WORK.mkdir(parents=True, exist_ok=True)
    if '--crop' in options:
        box = tuple(int(float(v) * 2) for v in options['--crop'].split(','))
        ref_view, cap_view = reference.crop(box), capture.crop(box)
    else:
        half = (reference.width // 2, reference.height // 2)
        ref_view, cap_view = reference.resize(half, Image.LANCZOS), capture.resize(half, Image.LANCZOS)
    pair = Image.new('RGB', (ref_view.width, ref_view.height * 2 + 6), (255, 0, 255))
    pair.paste(ref_view, (0, 0))
    pair.paste(cap_view, (0, ref_view.height + 6))
    pair.save(WORK / f'{number}-pair.png')
    difference = ImageChops.difference(ref_view, cap_view).point(lambda v: min(255, v * 4))
    difference.save(WORK / f'{number}-diff.png')

    if '--probes' in options:
        probe_report(options['--probes'], capture_path)

    if save:
        VERIFY.mkdir(parents=True, exist_ok=True)
        half = (reference.width // 2, reference.height // 2)
        side = Image.new('RGB', (half[0] * 2 + 8, half[1]), (255, 255, 255))
        side.paste(reference.resize(half, Image.LANCZOS), (0, 0))
        side.paste(capture.resize(half, Image.LANCZOS), (half[0] + 8, 0))
        target = VERIFY / f'{number}-{slug(reference_file)}.jpg'
        side.save(target, quality=82, optimize=True)
        results_file = VERIFY / 'results.json'
        results = json.loads(results_file.read_text(encoding='utf-8')) if results_file.exists() else {}
        results[number] = {'reference': reference_file.name, 'comparison': target.name, **result}
        results_file.write_text(json.dumps(dict(sorted(results.items())), indent=2) + '\n', encoding='utf-8',
                                newline='\n')
        print(f'saved {target.relative_to(ROOT)} ({target.stat().st_size // 1024} KB)')


if __name__ == '__main__':
    main()
