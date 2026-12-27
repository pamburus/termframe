# /// script
# requires-python = ">=3.10"
# dependencies = ["jinja2==3.1.6"]
# ///
"""Build the Pages guide from the release ref validated by the workflow."""

import argparse
import shutil
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

from jinja2 import Environment, StrictUndefined

DOC = Path(__file__).resolve().parents[2] / "doc"


def render_install(markdown: str, version: str) -> str:
    template = Environment(
        block_start_string="<!--",
        block_end_string="-->",
        variable_start_string="${",
        variable_end_string="}",
        undefined=StrictUndefined,
        keep_trailing_newline=True,
    ).from_string(markdown)
    return template.render(published=True, VERSION=version)


def build(release_ref: str, destination: Path) -> None:
    with TemporaryDirectory() as directory:
        book = Path(directory) / "doc"
        shutil.copytree(DOC, book)
        chapter = book / "guide/install.md"
        version = release_ref.removeprefix("refs/tags/v")
        chapter.write_text(
            render_install(chapter.read_text(encoding="utf-8"), version),
            encoding="utf-8",
        )
        subprocess.run(
            ["mdbook", "build", book, "--dest-dir", destination.resolve()], check=True
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("release_ref")
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    build(args.release_ref, args.destination)
