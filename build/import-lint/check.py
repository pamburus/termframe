# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Compare the import diagnostics with each fixture configuration."""

from itertools import product
import subprocess
from tempfile import TemporaryDirectory

for test, probe in product([False, True], repeat=2):
    flags = (["--cfg", "test"] if test else []) + (["--cfg", "probe"] if probe else [])
    for tool, lint in [("rustc", "unused_qualifications"), ("clippy-driver", "clippy::absolute_paths")]:
        with TemporaryDirectory() as output:
            print(tool, *flags, flush=True)
            subprocess.run([
                tool, "--edition=2024", "--crate-type=lib", "--emit=metadata",
                "-W", lint, *flags, "--out-dir", output, "build/import-lint/paths.rs",
            ], check=True)
