# /// script
# requires-python = ">=3.10"
# dependencies = []
# ///
"""Check the offline and published Cargo Binstall examples with mdBook."""

import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

DOC = Path(__file__).resolve().parents[2] / "doc"
BUILDER = Path(__file__).with_name("build-guide.py")


def check(book: Path, version: str | None) -> None:
    (index,) = book.glob("searchindex-*.js")
    for path in (book / "install.html", index):
        text = path.read_text(encoding="utf-8")
        argument = version or "${VERSION}"
        command = f"--version {argument} --strategies crate-meta-data termframe"
        before, found, _ = text.partition(command)
        # Limit the instruction check to this example, even in the shared search index.
        _, heading, instructions = before.rpartition("Cargo Binstall")
        if not found or not heading or ("VERSION" in instructions) != (version is None):
            raise ValueError(
                f"Unexpected Cargo Binstall instructions in {path}, expected {version}"
            )


if len(sys.argv) > 1:
    _, release_ref, site = sys.argv
    check(Path(site), release_ref.removeprefix("refs/tags/v"))


with TemporaryDirectory() as directory:
    root = Path(directory)
    for version in ("1.2.3", "2.0.0-rc.1"):
        output = root / version
        subprocess.run(
            ["uv", "run", "--script", BUILDER, f"refs/tags/v{version}", output],
            check=True,
        )
        check(output, version)

    preview = root / "preview"
    subprocess.run(["mdbook", "build", DOC, "--dest-dir", preview], check=True)
    check(preview, None)
