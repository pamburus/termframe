# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Generate a four-second asciicast recording. Run uv run --script wave.py > dusk.cast."""

import json
from math import sin, tau

RESET = "\033[0m"
WIDTH = 64


def style(code, text):
    return f"\033[{code}m{text}{RESET}"


def gradient(x, depth):
    stops = [
        (98, 235, 209), (64, 147, 205), (113, 98, 203), (180, 84, 156),
        (250, 72, 137), (255, 148, 114), (255, 239, 153),
    ]
    position = (len(stops) - 1) * x / (WIDTH - 1)
    i = min(int(position), len(stops) - 2)
    crest = [round(a + (b - a) * (position - i)) for a, b in zip(stops[i], stops[i + 1])]
    shade = 0.87 * min(1, depth / 20) ** 0.85
    navy = (25, 37, 85)
    rgb = [round(a * (1 - shade) + b * shade) for a, b in zip(crest, navy)]
    return "38;2;" + ";".join(map(str, rgb))


def wave(phase):
    for row in range(4):
        line = ""
        for x in range(WIDTH):
            angle = tau * x / WIDTH
            height = 17 + 9 * sin(2 * angle - phase) + 5 * sin(3 * angle + phase)
            # Each cell spans eight block levels. Shade only below the crest.
            bottom = (3 - row) * 8
            level = min(8, max(0, round(height) - bottom))
            depth = max(0, height - (bottom + 8))
            line += style(gradient(x, depth), " ▁▂▃▄▅▆▇█"[level]) if level else " "
        yield line


def recording():
    print(json.dumps({"version": 2, "width": WIDTH + 4, "height": 15}))
    ansi = "".join(style(code, "   ") for code in [*range(40, 48), *range(100, 108)])
    indexed = "".join(style(f"48;5;{i}", "  ") for i in range(232, 256))
    dot = style(2, "•")
    divider = style("2;90", "─" * WIDTH)
    styles = [(1, "bold"), (2, "faint"), (3, "italic"), (4, "underline"), (9, "strike"), (7, " reverse ")]
    lines = {
        2: style("1;36", "❯ ") + style(1, "spectrum") + "  " + style(3, "pacific dusk") + " " * 30 + style("1;35", "24-bit RGB"),
        9: "ANSI 16         " + ansi,
        10: "xterm 256       " + indexed,
        11: divider,
        12: f" {dot} ".join(
            style(2, label) + " " + "".join(style(f"{weight}{start + i}", char) for i, char in enumerate("spectrum"))
            for label, weight, start in [("normal", "", 30), ("dim", "2;", 30), ("bright", "", 90), ("bold", "1;", 30)]
        ),
        13: divider,
        14: f"  {dot}  ".join(style(code, label) for code, label in styles),
    }
    for frame in range(40):
        lines.update(enumerate(wave(tau * frame / 40), 4))
        screen = "".join(f"\033[{row};3H{line}" for row, line in lines.items())
        print(json.dumps([frame / 10, "o", screen]))
        lines.clear()


if __name__ == "__main__":
    recording()
