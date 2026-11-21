"""Makes the fonts of the calendar's day numbers: the digits of Inter in their tabular
form (the font's feature `tnum`: every digit as wide as the others, the one with a foot),
as fonts of their own. The toolkit cannot ask a font for a feature, and the design's
calendar (screenshot 25) has these digits.

    python tooling/fonts/tabular_digits.py INTER_DIR OUT_DIR

INTER_DIR holds Inter-Regular.otf, Inter-Medium.otf and Inter-SemiBold.otf of Inter 4.1
(the package fonts-inter of the image). Writes AmityDigits-Regular.otf, -Medium.otf and
-SemiBold.otf: the ten digits, the colon of a time and the space, a few kilobytes each.

Inter is under the SIL Open Font License 1.1, and so are these files (the licence is
beside them, Inter-OFL.txt). They carry another name, as the licence asks of a changed
font. Needs fontTools.
"""
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

FAMILY = 'Amity Digits'
DIGITS = range(0x30, 0x3A)
# What stands between the digits of a time, in the form that goes with tabular digits
# where the font has one.
BETWEEN = [ord(':')]
NOTE = ('The digits of Inter in their tabular form, as a font of their own. '
        'Made from Inter 4.1 by tooling/fonts/tabular_digits.py of AmityOS.')
LICENCE = ('This Font Software is licensed under the SIL Open Font License, Version 1.1. '
           'This license is available with a FAQ at: https://openfontlicense.org')


def tabular(font):
    """What the feature `tnum` puts in a glyph's place: glyph name to glyph name."""
    table = font['GSUB'].table
    lookups = set()
    for record in table.FeatureList.FeatureRecord:
        if record.FeatureTag == 'tnum':
            lookups.update(record.Feature.LookupListIndex)
    mapping = {}
    for index in sorted(lookups):
        for sub in table.LookupList.Lookup[index].SubTable:
            # An extension lookup holds the real one.
            sub = getattr(sub, 'ExtSubTable', sub)
            if hasattr(sub, 'mapping'):
                mapping.update(sub.mapping)
    return mapping


def make(source, target, style, weight):
    font = TTFont(source)
    forms = tabular(font)
    cmap = font.getBestCmap()
    assert all(cmap[code] in forms for code in DIGITS), 'the font has no tabular form of a digit'
    # The font's tables of characters can share their entries: the forms are looked up
    # once, before any entry is changed.
    digits = {code: forms[cmap[code]] for code in DIGITS}
    digits.update({code: forms.get(cmap[code], cmap[code]) for code in BETWEEN})
    for table in font['cmap'].tables:
        for code, glyph in digits.items():
            if code in table.cmap:
                table.cmap[code] = glyph

    options = subset.Options()
    options.layout_features = []
    options.name_IDs = [0]
    options.notdef_outline = True
    options.glyph_names = False
    options.hinting = False
    options.desubroutinize = True
    chooser = subset.Subsetter(options)
    chooser.populate(unicodes=list(DIGITS) + BETWEEN + [0x20])
    chooser.subset(font)

    copyright_note = font['name'].getDebugName(0) or 'Copyright (c) 2016 The Inter Project Authors'
    name = font['name']
    name.names = []
    postscript = f'{FAMILY.replace(" ", "")}-{style}'
    for record, text in ((0, copyright_note), (1, FAMILY if weight == 400 else f'{FAMILY} {style}'),
                         (2, 'Regular'), (3, f'{postscript};AmityOS'), (4, f'{FAMILY} {style}'),
                         (5, 'Version 4.1;AmityOS tabular digits'), (6, postscript), (10, NOTE),
                         (13, LICENCE), (14, 'https://openfontlicense.org'), (16, FAMILY), (17, style)):
        name.setName(text, record, 3, 1, 0x409)
        name.setName(text, record, 1, 0, 0)
    font['OS/2'].usWeightClass = weight
    if 'CFF ' in font:
        cff = font['CFF '].cff
        cff.fontNames[0] = postscript
        top = cff.topDictIndex[0]
        top.FullName, top.FamilyName, top.Weight = f'{FAMILY} {style}', FAMILY, style
    font.save(target)

    # What was made: every digit the same width, and the one with its foot.
    made = TTFont(target)
    best = made.getBestCmap()
    widths = {made['hmtx'][best[code]][0] for code in DIGITS}
    assert len(widths) == 1, f'the digits are not one width: {widths}'
    print(f'{target.name}: {target.stat().st_size} bytes, {len(made.getGlyphOrder())} glyphs, '
          f'digits {widths.pop()} of {made["head"].unitsPerEm} wide, weight {made["OS/2"].usWeightClass}')


def main():
    source, target = Path(sys.argv[1]), Path(sys.argv[2])
    target.mkdir(parents=True, exist_ok=True)
    make(source / 'Inter-Regular.otf', target / 'AmityDigits-Regular.otf', 'Regular', 400)
    make(source / 'Inter-Medium.otf', target / 'AmityDigits-Medium.otf', 'Medium', 500)
    make(source / 'Inter-SemiBold.otf', target / 'AmityDigits-SemiBold.otf', 'SemiBold', 600)


if __name__ == '__main__':
    main()
