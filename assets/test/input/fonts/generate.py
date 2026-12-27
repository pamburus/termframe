# /// script
# requires-python = ">=3.12"
# dependencies = ["fonttools==4.69.1", "brotli==1.2.0"]
# ///
"""Generate synthetic MIT-licensed test fonts. Run with just generate-fonts."""

from pathlib import Path
from struct import pack
from tempfile import TemporaryDirectory

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import newTable
from fontTools.ttLib.tables._c_m_a_p import CmapSubtable
from fontTools.ttLib.tables._g_v_a_r import table__g_v_a_r
from fontTools.ttLib.tables.TupleVariation import TupleVariation

DIRECTORY = Path(__file__).resolve().parent
# A fixed OpenType timestamp makes the generated fixtures reproducible.
TIMESTAMP = 2082844800


def make_font(name, weight, ascender, characters, *, bold=False, axis=None, family="Test Font"):
    glyphs = {ord(char): f"uni{ord(char):04X}" for char in characters}
    order = [".notdef", *glyphs.values()]
    font = FontBuilder(1000, isTTF=True)
    font.setupHead(created=TIMESTAMP, modified=TIMESTAMP, macStyle=int(bold))
    font.font.recalcTimestamp = False
    font.setupGlyphOrder(order)
    font.setupCharacterMap(glyphs)

    pen = TTGlyphPen(None)
    pen.moveTo((100, 0))
    pen.lineTo((300, 700))
    pen.lineTo((500, 0))
    pen.closePath()
    shape = pen.glyph()
    font.setupGlyf(dict.fromkeys(order, shape))
    font.setupHorizontalMetrics(dict.fromkeys(order, (600, 100)))
    font.setupHorizontalHeader(ascent=ascender, descent=-200)
    font.setupNameTable({
        "familyName": family,
        "styleName": name,
        "typographicFamily": family,
        "typographicSubfamily": name,
    })
    font.setupOS2(usWeightClass=weight, fsSelection=32 if bold else 64)
    font.setupPost()
    if axis:
        font.setupFvar([axis], [])
        font.setupGvar({})
    return font.font


class LongOffsetGvar(table__g_v_a_r):
    """Emit a deliberately odd-length A record using 32-bit offsets."""

    def compileGlyphs_(self, font, axis_tags, shared_indices):
        glyphs = super().compileGlyphs_(font, axis_tags, shared_indices)
        index = font.getGlyphID("uni0041")
        assert len(glyphs[index]) == 18 and glyphs[index].endswith(b"\0")
        glyphs[index] = glyphs[index][:-1]
        return glyphs

    @staticmethod
    def compileOffsets_(offsets):
        return pack(f">{len(offsets)}I", *offsets), 1


def main():
    with TemporaryDirectory(dir=DIRECTORY) as staging:
        staging = Path(staging)
        characters = "".join(map(chr, range(32, 127))) + "•…"
        regular = make_font("Regular", 400, 920, characters)
        regular.flavor = "woff2"
        regular.save(staging / "TestRegular.woff2")
        # Braille and private-use icons exercise font fallback in the golden renders.
        icons = {c for c in (DIRECTORY.parent / "lsd.ansi").read_text(encoding="utf-8") if ord(c) >= 0xE000}
        symbols = "".join(map(chr, range(0x2800, 0x2900))) + "".join(sorted(icons))
        fallback = make_font("Regular", 400, 920, symbols, family="Test Symbols")
        fallback.flavor = "woff2"
        fallback.save(staging / "TestSymbols.woff2")
        make_font("Bold", 700, 800, "0A", bold=True).save(staging / "TestBold.ttf")
        make_font("Medium", 500, 800, "0A").save(staging / "TestMedium.ttf")
        make_font("ItalicAxis", 400, 750, "0A", axis=("ital", 0, 0, 1, "Italic")).save(
            staging / "TestItalicAxis.ttf"
        )
        variable = make_font(
            "Variable", 400, 800, " 0AQZ▀▄█", axis=("wght", 100, 400, 800, "Weight")
        )
        # Widen only A at the upper weight extreme. The last four entries
        # are phantom points, which keep the advance width constant.
        variable["gvar"].variations["uni0041"] = [
            TupleVariation({"wght": (0, 1, 1)}, [(-40, 0), (0, 0), (40, 0)] + [(0, 0)] * 4)
        ]
        avar = newTable("avar")
        avar.segments = {"wght": {-1.0: -1.0, 0.0: 0.0, 0.75: 0.5, 1.0: 1.0}}
        variable["avar"] = avar
        variable.flavor = "woff2"
        variable.save(staging / "TestVariable.woff2")
        variable.flavor = None
        legacy_cmap = CmapSubtable.newSubtable(0)
        legacy_cmap.platformID = 1
        legacy_cmap.platEncID = 0
        legacy_cmap.language = 0
        legacy_cmap.cmap = {ord(char): f"uni{ord(char):04X}" for char in " 0AQZ"}
        variable["cmap"].tables = [legacy_cmap]
        long_gvar = LongOffsetGvar("gvar")
        long_gvar.version = variable["gvar"].version
        long_gvar.reserved = variable["gvar"].reserved
        long_gvar.variations = variable["gvar"].variations
        variable["gvar"] = long_gvar
        variable.save(staging / "TestVariableLegacy.ttf")
        for fixture in staging.iterdir():
            fixture.replace(DIRECTORY / fixture.name)


if __name__ == "__main__":
    main()
