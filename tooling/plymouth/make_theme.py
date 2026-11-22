"""Makes the boot splash's pictures (design screenshot 13) for the Plymouth theme in
image/mkosi.extra/usr/share/plymouth/themes/amityos: the emblem, the word "AmityOS", the
three phrases of the boot's phases, the line about recovery and the progress bar, each at
one and two pixels per logical pixel, fitted to the sizes measured on the screenshot.

The emblem is cut from the bundled emblem picture (crates/amity-ui/assets/emblem); the
words are drawn with Space Grotesk (crates/amity-ui/assets/fonts) and Inter (the build
root's fonts-inter, whose files are given with --inter).

usage: python tooling/plymouth/make_theme.py --inter FOLDER_WITH_Inter-Regular.otf
"""
import argparse
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / 'image/mkosi.extra/usr/share/plymouth/themes/amityos'

# Measured on screenshot 13 (logical pixels): ink widths and colours.
LOGO = (124.5, 112.0)
WORDMARK = ('AmityOS', 165.0, (0xF4, 0xF2, 0xFF))
PHRASES = {
    'status-system': 'Starting the system...',
    'status-services': 'Starting system services...',
    'status-session': 'Starting your session...',
}
STATUS_WIDTH = 173.5      # of "Starting system services..."
STATUS_INK = (0xA9, 0xA6, 0xC8)
RECOVERY = ('Press F2 for recovery options', 166.0, (0x8F, 0x8B, 0xB3))
BAR = (240, 4)
BAR_FILL = (0xA7, 0x8B, 0xFA)
BAR_TRACK = (0x1E, 0x1B, 0x3A)


def ink(image):
    """The image cut to what is drawn in it."""
    return image.crop(image.getchannel('A').getbbox())


def text(words, font_path, size, colour, variation=None):
    font = ImageFont.truetype(str(font_path), size=size)
    if variation is not None:
        font.set_variation_by_axes([variation])
    left, top, right, bottom = font.getbbox(words)
    image = Image.new('RGBA', (right - left + 8, bottom - top + 8), (0, 0, 0, 0))
    ImageDraw.Draw(image).text((4 - left, 4 - top), words, font=font, fill=colour + (255,))
    return ink(image)


def fitted(words, width, font_path, colour, variation=None):
    """The words at the size whose ink is `width` wide (found to a tenth of a pixel)."""
    low, high = 4.0, 400.0
    for _ in range(40):
        middle = (low + high) / 2
        if text(words, font_path, middle, colour, variation).width < width:
            low = middle
        else:
            high = middle
    return low


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--inter', required=True, type=Path)
    arguments = parser.parse_args()
    inter = arguments.inter / 'Inter-Regular.otf'
    grotesk = ROOT / 'crates/amity-ui/assets/fonts/SpaceGrotesk-Variable.ttf'
    emblem = ink(Image.open(ROOT / 'crates/amity-ui/assets/emblem/emblem-384.png').convert('RGBA'))
    OUT.mkdir(parents=True, exist_ok=True)
    for scale, suffix in ((1, ''), (2, '@2x')):
        logo = emblem.resize((round(LOGO[0] * scale), round(LOGO[1] * scale)), Image.LANCZOS)
        logo.save(OUT / f'logo{suffix}.png')
        words, width, colour = WORDMARK
        size = fitted(words, width * scale, grotesk, colour, variation=600)
        text(words, grotesk, size, colour, variation=600).save(OUT / f'wordmark{suffix}.png')
        size = fitted(PHRASES['status-services'], STATUS_WIDTH * scale, inter, STATUS_INK)
        for name, phrase in PHRASES.items():
            text(phrase, inter, size, STATUS_INK).save(OUT / f'{name}{suffix}.png')
        words, width, colour = RECOVERY
        size = fitted(words, width * scale, inter, colour)
        text(words, inter, size, colour).save(OUT / f'recovery{suffix}.png')
        for name, colour in (('bar-track', BAR_TRACK), ('bar-fill', BAR_FILL)):
            w, h = BAR[0] * scale, BAR[1] * scale
            bar = Image.new('RGBA', (w, h), (0, 0, 0, 0))
            ImageDraw.Draw(bar).rounded_rectangle((0, 0, w - 1, h - 1), radius=h / 2, fill=colour + (255,))
            bar.save(OUT / f'{name}{suffix}.png')
    for path in sorted(OUT.glob('*.png')):
        print(path.name, Image.open(path).size)


main()
