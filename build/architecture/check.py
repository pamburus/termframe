# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Check architecture rules and their diagnostic fixtures from the repository root."""

from os import environ
from pathlib import Path
import signal
import subprocess
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
CONFIG = HERE / "arch-lint.toml"

# Each fixture is parsed independently, without compiling or resolving the crate.
CASES = [
    ("src/animation.rs", "use super::render as painter;", True),
    ("src/app/screenshot.rs", "mod local { pub mod animate {} mod child { use super::animate; } }", False),
    ("src/animation.rs", "use crate::{term, render::{svg as painter}};", True),
    ("src/animation.rs", "use crate::{render::svg::Painter};", True),
    ("src/animation.rs", "use crate as root; use root::render::svg;", False),
    ("src/animation.rs", "pub use crate::render as painter;", True),
    ("src/animation.rs", "fn f() { crate::render::svg::paint(); }", True),
    ("src/animation/nested/module.rs", "use crate::render;", True),
    ("src/animation.rs", "#[cfg(windows)] mod os { use crate::render; }", True),
    ("src/animation/tests.rs", "#[cfg(test)] mod tests { use crate::render; }", True),
    ("src/animation.rs", "macro_rules! paint { () => { crate::render::svg::paint() } }", False),
    ("src/animation.rs", "use crate::other::render;", False),
    ("src/render/svg/animation.rs", "use crate::animation::CapturedPlayback;", False),
    ("src/app/screenshot.rs", "use super::animate::Options;", True),
    ("src/app/animate.rs", "use crate::app::screenshot;", True),
    ("src/app/animate.rs", "pub use crate::appearance::Appearance;", False),
    ("src/app/screenshot.rs", "use crate::animate::Options;", True),
    ("src/app/screenshot/nested.rs", "use crate::app::animate;", True),
    ("src/app/animate/nested.rs", "use crate::app::screenshot;", True),
    ("src/render/artwork.rs", "use crate::render::svg::SvgRenderer;", True),
    ("src/render/artwork.rs", "use crate::render::png::Options;", True),
    ("src/render/svg.rs", "use super::png::Options;", True),
    ("src/render/png.rs", "use super::svg::SvgRenderer;", True),
    ("src/render/png.rs", "use super::artwork::Composer;", False),
    ("src/render/artwork/screen/glyphs.rs", "use crate::animation::CapturedPlayback as Timing;", True),
    ("src/render/artwork/screen.rs", "use crate::render::svg::animation::render_playback;", True),
    ("src/render/artwork/screen.rs", "use crate::cast::parse;", True),
    ("src/render/artwork/screen.rs", "use crate::app::screenshot;", True),
    ("src/render/artwork/screen.rs", "use crate::config::Settings;", True),
    ("src/render/artwork/screen.rs", "use super::super::super::config::Settings;", True),
    ("src/render/artwork/screen.rs", "use crate::{term::ScreenRef, render::PaintOptions};", False),
    ("src/render/svg/animation.rs", "use crate::render::artwork::Composer;", False),
    ("src/animation.rs", "fn f() { std::io::stdin(); }", True),
    ("src/cast/format/v3.rs", "use std::io; fn f() { io::stdin(); }", True),
    ("src/cast/format/v3.rs", "fn fd() -> i32 { libc::STDIN_FILENO }", True),
    ("src/app/screenshot.rs", "use std::io::stdin as input;", True),
    ("src/app/animate.rs", "fn f() { same_file::Handle::stdin(); }", True),
    ("src/main.rs", "fn f() { std::io::stdin(); }", False),
    ("src/cast/recorder/unix.rs", "fn f() { std::io::stdin(); }", False),
    ("src/app/input.rs", "use std::fs::File; fn f() { File::open(\"x\"); }", False),
    ("src/lib.rs", "pub use app::animate;", False),
    ("src/main.rs", "use termframe::app::{animate, screenshot};", False),
    ("src/animation/private.rs", "use termframe::render;", True),
]


def check(path):
    return subprocess.run(
        [environ.get("ARCH_LINT", "arch-lint"), "check", "--config", str(CONFIG), "--format", "compact", str(path)],
        cwd=ROOT,
        text=True,
        capture_output=True,
    )


def main():
    for anchor in (
        "src/render/artwork/screen.rs", "src/cast.rs", "src/animation.rs",
        "src/app/animate.rs", "src/app/screenshot.rs", "src/config.rs",
        "src/app.rs", "src/render.rs", "src/render/svg/animation.rs",
        "src/cast/recorder.rs", "src/app/animate/live.rs",
        "src/render/artwork.rs", "src/render/png.rs", "src/render/svg.rs", "src/font.rs",
    ):
        if not (ROOT / anchor).is_file():
            raise SystemExit(f"Architecture scope moved: update the rule and fixtures for {anchor}")

    for filename, source, rejected in CASES:
        with TemporaryDirectory() as directory:
            tree = Path(directory)
            (tree / "Cargo.toml").write_text(
                '[package]\nname = "termframe"\nversion = "0.0.0"\nedition = "2024"\n',
                encoding="utf-8",
            )
            for module in (
                "lib", "render", "animation", "cast", "config", "app", "app/animate", "app/screenshot",
                "render/svg", "render/svg/animation", "render/png", "render/artwork", "render/artwork/screen",
            ):
                module_file = tree / "src" / f"{module}.rs"
                module_file.parent.mkdir(parents=True, exist_ok=True)
                module_file.touch()
            fixture = tree / filename
            fixture.parent.mkdir(parents=True, exist_ok=True)
            fixture.write_text(source + "\n", encoding="utf-8")
            result = check(directory)
            if result.returncode != int(rejected) or (rejected and not any(code in result.stdout for code in ("[ALD001]", "[ALD003]"))):
                raise SystemExit(f"{filename}: {source}\n{result.stdout}{result.stderr}")

    result = check(ROOT)
    print(result.stdout + result.stderr, end="")
    if result.returncode:
        raise SystemExit(result.returncode)
    print(f"Architecture checks passed ({len(CASES)} fixtures).")


def terminate(signum, _frame):
    # Unwind subprocess.run and TemporaryDirectory on a targeted SIGTERM.
    raise SystemExit(128 + signum)


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, terminate)
    main()
