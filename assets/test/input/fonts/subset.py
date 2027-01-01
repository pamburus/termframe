# /// script
# requires-python = ">=3.12"
# dependencies = ["fonttools==4.69.1", "brotli==1.2.0", "filelock==4.7.0"]
# ///
"""Build the offline integration fonts from immutable upstream revisions."""

import signal
import sys
from contextlib import ExitStack
from io import BytesIO
from pathlib import Path
from shutil import copy2, rmtree
from tempfile import TemporaryDirectory, mkdtemp
from urllib.request import urlopen

from filelock import FileLock
from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

HERE = Path(__file__).resolve().parent
RAW = "https://raw.githubusercontent.com"
FONTS = f"{RAW}/pamburus/fonts/d2092c6500da3b7ce60ead814130917c1104dd99"
GOOGLE = f"{RAW}/google/fonts/99c71a05dd6b9e1224bd42d3ecef52ad91f72f65/ofl/cascadiamono"
NOTO = f"{RAW}/google/fonts/d50d12f162efc7bde4ce60f64b03949c56c9f317/ofl/notocoloremoji"
BITMAP = f"{RAW}/googlefonts/noto-emoji/22e564626297b4df0a40570ad81d6c05cc7c38bd/fonts/NotoColorEmoji.ttf"


def download(url):
    with urlopen(url, timeout=30) as response:
        return response.read()


def save_font(directory, url, name, characters, *, flavor="woff2"):
    font = TTFont(BytesIO(download(url)), recalcTimestamp=False)
    if "fvar" in font:
        instantiateVariableFont(font, {"wght": 400}, inplace=True)
    covered = characters.intersection(font.getBestCmap())
    if not covered:
        raise ValueError(f"No matching characters in {url}")
    # Use the COLRv1 representation served to modern browsers.
    if "SVG " in font:
        del font["SVG "]
    options = subset.Options()
    options.name_IDs = [0, 13, 14]  # Keep copyright and license notices.
    builder = subset.Subsetter(options)
    builder.populate(unicodes=covered)
    builder.subset(font)
    # Give modified faces their own names, including the PostScript name.
    for key, value in {1: name, 2: "Regular", 3: name, 4: name, 6: name}.items():
        font["name"].setName(value, key, 3, 1, 0x409)
    font.flavor = flavor
    font.save(directory / f"{name}.{flavor or 'ttf'}")
    characters.difference_update(covered)


def restore(path, target, backup):
    if path.exists():  # The staged file was never moved.
        return
    if backup is None:
        target.unlink()
    else:
        backup.replace(target)


def publish(directory):
    # Keep recovery copies outside staging in case a locked file blocks rollback.
    lock_dir = HERE / ".termframe-fonts-lock"
    lock_dir.mkdir(exist_ok=True)
    with FileLock(str(lock_dir / "publish.lock")):
        backups = Path(mkdtemp(dir=HERE, prefix=".termframe-backups-"))
        try:
            with ExitStack() as rollback:
                for path in sorted(directory.iterdir()):
                    target = HERE / path.name
                    backup = None
                    if target.exists():
                        backup = copy2(target, backups / (path.name + ".bak"))
                    rollback.callback(restore, path, target, backup)
                    path.replace(target)
                rollback.pop_all()
        except BaseException:
            print(f"Font update failed. Check recovery copies in {backups}", file=sys.stderr)
            raise
        rmtree(backups)


def terminate(signum, _frame):
    raise SystemExit(128 + signum)


def main():
    text = set(range(32, 127)) | {ord("•"), ord("…")}
    braille = set(range(0x2800, 0x2900))
    icons = {
        ord(c)
        for c in (HERE.parent / "lsd.ansi").read_text(encoding="utf-8")
        if ord(c) >= 0xE000
    }
    with TemporaryDirectory(dir=HERE, prefix=".termframe-fonts-") as temporary:
        directory = Path(temporary)
        for name, url in {
            "NotoColorEmoji": f"{NOTO}/OFL.txt",
            "JetBrainsMono": f"{FONTS}/JetBrainsMono/OFL.txt",
            "CascadiaMono": f"{GOOGLE}/OFL.txt",
            "SymbolsNerdFontMono": f"{FONTS}/SymbolsNerdFontMono/LICENSE",
        }.items():
            license_text = download(url).decode().splitlines()
            (directory / f"{name}-LICENSE.txt").write_bytes(
                "".join(line.rstrip() + "\n" for line in license_text).encode()
            )
        save_font(
            directory,
            f"{FONTS}/JetBrainsMono/fonts/variable/JetBrainsMono%5Bwght%5D.woff2",
            "FixtureText",
            text,
        )
        save_font(
            directory, f"{GOOGLE}/CascadiaMono%5Bwght%5D.ttf", "FixtureBraille", braille
        )
        for name, url, flavor in (
            ("TestColor", f"{NOTO}/NotoColorEmoji-Regular.ttf", "woff2"),
            ("TestBitmap", BITMAP, None),
        ):
            emoji = set(map(ord, "😀👩‍💻❤🦊"))
            save_font(directory, url, name, emoji, flavor=flavor)
            if emoji:
                raise ValueError(f"Missing characters in {name}: {sorted(emoji)}")
        for part in ("03", "04", "05", "08", "09", "10", "14"):
            save_font(
                directory,
                f"{FONTS}/SymbolsNerdFontMono/nf-s{part}.woff2",
                f"FixtureIcons{part}",
                icons,
            )
        if missing := text | braille | icons:
            raise ValueError(f"Missing characters: {sorted(missing)}")
        publish(directory)


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, terminate)
    main()
