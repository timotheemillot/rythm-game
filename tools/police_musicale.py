"""Extrait de la police Bravura les seuls signes utilisés par le mode partition.

Usage : police_musicale.py <Bravura.otf>  (https://github.com/steinbergmedia/bravura, demande fonttools)
La licence OFL interdit de garder le nom « Bravura » pour une version modifiée : elle est renommée.
"""

import pathlib
import sys

from fontTools import subset
from fontTools.ttLib import TTFont

SIGNS = [
    0xE050, 0xE062,  # clés de sol et de fa
    *range(0xE080, 0xE08A),  # chiffres de mesure
    0xE0A2, 0xE0A3, 0xE0A4,  # têtes : ronde, blanche, noire
    *range(0xE1E7, 0xE1E8),  # point
    *range(0xE240, 0xE246),  # crochets
    *range(0xE260, 0xE265),  # altérations
    *range(0xE4E3, 0xE4E9),  # silences
    0xE511, 0xE51C, 0xE515, 0xE51D,  # 8va, 8vb, 15ma, 15mb
    0xE883, 0xE886,  # triolet, sextolet
]
font = TTFont(sys.argv[1])
missing = [hex(c) for c in SIGNS if c not in font.getBestCmap()]
if missing:
    sys.exit(f"signes absents : {missing}")
options = subset.Options(layout_features=[], name_IDs=[0, 1, 2, 4, 6, 13, 14], notdef_outline=True)
s = subset.Subsetter(options)
s.populate(unicodes=SIGNS)
s.subset(font)
for record in font["name"].names:
    if record.nameID in (1, 4, 6):
        record.string = "RythmGameMusic"
cff = font["CFF "].cff
cff.fontNames = ["RythmGameMusic"]
cff.topDictIndex[0].FullName = cff.topDictIndex[0].FamilyName = "RythmGameMusic"
out = pathlib.Path(__file__).parent.parent / "crates/app/assets/RythmGameMusic.otf"
font.save(out)
print(out, out.stat().st_size, "octets")
