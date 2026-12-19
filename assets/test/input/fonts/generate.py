# /// script
# dependencies = ["fonttools==4.69.1", "brotli==1.2.0"]
# ///
"""Generate synthetic MIT-licensed test fonts. Run with uv run --script generate.py."""

from pathlib import Path
from tempfile import TemporaryDirectory

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen

DIRECTORY = Path(__file__).resolve().parent
# A fixed OpenType timestamp makes the generated fixtures reproducible.
TIMESTAMP = 2082844800


def make_font(name, weight, ascender, characters, *, bold=False, axis=None):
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
        "familyName": "Test Font",
        "styleName": name,
        "typographicFamily": "Test Font",
        "typographicSubfamily": name,
    })
    font.setupOS2(usWeightClass=weight, fsSelection=32 if bold else 64)
    font.setupPost()
    if axis:
        font.setupFvar([axis], [])
        font.setupGvar({})
    return font.font


def main():
    with TemporaryDirectory(dir=DIRECTORY) as staging:
        staging = Path(staging)
        make_font("Bold", 700, 800, "0A", bold=True).save(staging / "TestBold.ttf")
        make_font("Medium", 500, 800, "0A").save(staging / "TestMedium.ttf")
        make_font("ItalicAxis", 400, 750, "0A", axis=("ital", 0, 0, 1, "Italic")).save(
            staging / "TestItalicAxis.ttf"
        )
        variable = make_font(
            "Variable", 400, 800, " 0AQZ▀▄█", axis=("wght", 100, 400, 800, "Weight")
        )
        variable.flavor = "woff2"
        variable.save(staging / "TestVariable.woff2")
        for fixture in staging.iterdir():
            fixture.replace(DIRECTORY / fixture.name)


if __name__ == "__main__":
    main()
