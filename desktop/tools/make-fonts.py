#!/usr/bin/env python3
"""Makes the desktop's fonts from the phone's.

The phone has one variable file for all weights. GPUI draws such a file only
in its normal weight on Linux, so the desktop gets one file for each weight.
Both families are under the SIL Open Font License with no reserved names.

Needs fonttools. Usage: make-fonts.py <the phone's fonts> <the desktop's fonts>
"""
import shutil
import sys
from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

source, target = map(Path, sys.argv[1:3])
for family in ("literata", "atkinson"):
    shutil.copy(source / f"{family}-license.txt", target)
    for slant in ("", "-italic"):
        for weight, name in ((400, ""), (700, "-bold")):
            font = TTFont(source / f"{family}{slant}.ttf")
            axes = {axis.axisTag: axis.defaultValue for axis in font["fvar"].axes} | {"wght": weight}
            font = instantiateVariableFont(font, axes)
            bold = weight == 700
            font["OS/2"].usWeightClass = weight
            font["OS/2"].fsSelection = font["OS/2"].fsSelection & ~0b1100000 | (0b100000 if bold else 0 if slant else 0b1000000)
            font["head"].macStyle = (1 if bold else 0) | (2 if slant else 0)
            style = {(False, False): "Regular", (True, False): "Bold", (False, True): "Italic", (True, True): "Bold Italic"}[bold, bool(slant)]
            names = font["name"]
            base = names.getBestFamilyName()
            for record in list(names.names):
                if record.nameID in (16, 17, 21, 22, 25):
                    names.removeNames(record.nameID)
            for number, text in ((1, base), (2, style), (4, f"{base} {style}"), (6, f"{base}-{style}".replace(" ", ""))):
                names.setName(text, number, 3, 1, 0x409)
            font.save(target / f"{family}{slant}{name}.ttf")
            print(family, style, (target / f"{family}{slant}{name}.ttf").stat().st_size // 1000, "KB")
