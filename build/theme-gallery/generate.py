"""Assemble a static catalog and guide using a termframe release binary and mdBook output."""

import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import tempfile

SAMPLE = (
    "   " + "  ".join(
        "".join(f"\x1b[{code}mAa\x1b[0m" for code in colors)
        for colors in (range(30, 38), range(90, 98))
    )
    + "\r\n\r\n"
    + "\x1b[1m$ git status --short\x1b[0m\r\n"
    "\x1b[32mA  src/palette.rs\x1b[0m\r\n"
    "\x1b[33m M README.md\x1b[0m\r\n\r\n"
    "\x1b[1mBold\x1b[0m   \x1b[3mItalic\x1b[0m   "
    "\x1b[4mUnderline\x1b[0m   \x1b[2mDim\x1b[0m\r\n"
    + "".join(f"\x1b[{code}m {code:>3} \x1b[0m" for code in range(40, 48))
    + "\r\n"
    + "".join(f"\x1b[{code}m {code:>3} \x1b[0m" for code in range(100, 108))
    + "\r\n"
).encode()


def generate(binary, output, config_home):
    env = {
        key: value for key, value in os.environ.items()
        if not key.upper().startswith("TERMFRAME_")
    }
    env.update(XDG_CONFIG_HOME=str(config_home), NO_COLOR="1", CLICOLOR_FORCE="0")

    def run(*args, sample=None):
        return subprocess.run(
            [binary, "--config", "-", *args], input=sample or b"",
            stdout=subprocess.PIPE, env=env, check=True,
        ).stdout

    names = run("--list-themes").decode("utf-8").splitlines()
    tags = {
        mode: set(run(f"--list-themes={mode}").decode("utf-8").splitlines())
        for mode in ("light", "dark")
    }
    if not names or len(names) != len(set(names)) or not all(names):
        raise ValueError("Expected a nonempty list of unique theme names")
    if any(tagged - set(names) for tagged in tags.values()):
        raise ValueError("A filtered list contains an unknown theme")

    previews = output / "previews"
    previews.mkdir()
    themes = []
    size = 0
    for name in names:
        modes = [mode for mode, tagged in tags.items() if name in tagged]
        images = {}
        # A theme tagged for both modes gets a preview of each palette.
        for mode in modes or ["dark"]:
            image = run(
                f"--theme={name}", f"--mode={mode}", "--width=40", "--height=9",
                "--font-family=JetBrains Mono,monospace", "--font-size=14",
                "--embed-fonts", "--subset-fonts", "--window-style=compact",
                "--title=termframe", sample=SAMPLE,
            )
            if b"<svg" not in image or b"data:font/" not in image:
                raise ValueError(f"Expected an SVG with embedded fonts for {name!r} ({mode})")
            # A tab can keep its catalog across deployments. Never reuse an
            # image URL for different artwork.
            digest = sha256(name.encode("utf-8") + b"\0" + image).hexdigest()
            path = f"previews/{digest}-{mode}.svg"
            (output / path).write_bytes(image)
            images[mode] = path
            size += len(image)
        themes.append(dict(name=name, modes=modes, images=images))

    version = run("--version").decode("utf-8").strip()
    (output / "catalog.json").write_text(
        json.dumps(dict(version=version, themes=themes), ensure_ascii=False), encoding="utf-8",
    )
    # Keep catalog and preview URLs stable for open tabs.
    (output / "themes").mkdir()
    shutil.copyfile(Path(__file__).with_name("index.html"), output / "themes/index.html")
    for filename in ("gallery.js", "gallery.css", "site-theme.js"):
        shutil.copyfile(Path(__file__).with_name(filename), output / filename)
    print(f"{version}: {len(themes)} themes, {sum(len(t['images']) for t in themes)} SVGs, {size:,} SVG bytes")


def include_guide(guide, site):
    # mdBook fingerprints the stylesheets. Require exactly one copy of each.
    variables, = guide.glob("css/variables-*.css")
    ayu_light, = guide.glob("ayu-light-*.css")
    shutil.copytree(guide, site)
    (site / "palette.css").write_bytes(variables.read_bytes() + b"\n" + ayu_light.read_bytes())


def terminate(signum, _frame):
    # Unwind subprocess.run and the temporary directories on graceful termination.
    raise SystemExit(128 + signum)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path, help="a new output directory")
    parser.add_argument("--guide", required=True, type=Path, help="built mdBook directory")
    args = parser.parse_args()
    if os.name != "posix":
        parser.error("the gallery generator requires Unix configuration isolation")
    output = args.output.absolute()
    if output.exists() or output.is_symlink():
        parser.error(f"output already exists: {output}")
    # Staging inside the guide would make copytree copy its own destination.
    if output.parent.resolve().is_relative_to(args.guide.resolve()):
        parser.error("output must be outside the guide directory")
    import fcntl

    signal.signal(signal.SIGTERM, terminate)
    with (
        tempfile.TemporaryDirectory() as config_home,
        tempfile.TemporaryDirectory(prefix=".theme-gallery-", dir=output.parent) as staging,
    ):
        site = Path(staging) / "site"
        include_guide(args.guide, site)
        generate(args.binary.resolve(), site, Path(config_home))
        # Serialize publication by generators sharing this parent. Closing the
        # descriptor releases the lock even if the process is terminated.
        parent_fd = os.open(output.parent, os.O_RDONLY)
        try:
            fcntl.flock(parent_fd, fcntl.LOCK_EX)
            if output.exists() or output.is_symlink():
                parser.error(f"output already exists: {output}")
            site.rename(output)
        finally:
            os.close(parent_fd)
