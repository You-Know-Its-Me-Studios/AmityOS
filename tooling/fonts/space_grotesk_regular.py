"""Makes SpaceGrotesk-Regular.ttf and SpaceGrotesk-SemiBold.ttf, the Regular (400) and
SemiBold (600) instances of the variable Space Grotesk.

The toolkit matches a font's weight exactly, and the variable font is registered at its
default instance (Light, 300): text at 400 in Space Grotesk (the lock screen's time,
design screenshot 05) needs a face of its own. Space Grotesk is under the SIL Open Font
License 1.1 with no Reserved Font Name (assets/fonts/SpaceGrotesk-OFL.txt), so an
instance may keep the name.

usage: python tooling/fonts/space_grotesk_regular.py
"""
from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

FONTS = Path(__file__).resolve().parents[2] / 'crates/amity-ui/assets/fonts'

# Regular for the lock screen's time; SemiBold for the titles (600), which would otherwise
# be matched to the Regular face once it is there.
# The font's own tables name 400 but not 600, so the names and the weight are set here.
for weight, name in ((400, 'Regular'), (600, 'SemiBold')):
    variable = TTFont(FONTS / 'SpaceGrotesk-Variable.ttf')
    instance = instancer.instantiateVariableFont(variable, {'wght': weight})
    instance['OS/2'].usWeightClass = weight
    names = instance['name']
    for record in list(names.names):
        if record.nameID in (16, 17, 25):
            names.removeNames(nameID=record.nameID)
    names.setName('Space Grotesk', 1, 3, 1, 0x409)
    names.setName(name, 2, 3, 1, 0x409)
    names.setName(f'Space Grotesk {name}', 4, 3, 1, 0x409)
    names.setName(f'SpaceGrotesk-{name}', 6, 3, 1, 0x409)
    instance.save(FONTS / f'SpaceGrotesk-{name}.ttf')
    print('written', FONTS / f'SpaceGrotesk-{name}.ttf')
