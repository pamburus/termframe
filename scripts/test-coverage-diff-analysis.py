#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Check how scripts/coverage-diff-analysis.py reports a failed coverage run, with the run replaced by a fake."""

import contextlib
import io
import runpy
import subprocess
from pathlib import Path
from typing import Any
from unittest import TestCase, main
from unittest.mock import patch

script = runpy.run_path(str(Path(__file__).with_name("coverage-diff-analysis.py")))
CoverageDiffError = script["CoverageDiffError"]
run_coverage_analysis = script["_run_coverage_analysis"]


def failing_run(stderr: str | None) -> Any:  # noqa: ANN401 # stands in for subprocess.run, whose options vary
    """Return a stand-in for `subprocess.run` that fails with the given error output."""

    def run(args: list[str], *, capture_output: bool, **_: Any) -> subprocess.CompletedProcess[str]:  # noqa: ANN401 # as above
        raise subprocess.CalledProcessError(1, args, output="" if capture_output else None, stderr=stderr if capture_output else None)

    return run


class FailedCoverage(TestCase):
    """A coverage run that fails."""

    def error(self, stderr: str | None, *, quiet: bool) -> str:
        """Return the message of the error raised for a coverage run that fails with the given error output."""
        with (
            patch("os.path.exists", lambda path: path == "justfile"),
            patch("subprocess.run", failing_run(stderr)),
            contextlib.redirect_stderr(io.StringIO()),
            self.assertRaises(CoverageDiffError) as raised,
        ):
            run_coverage_analysis(quiet)
        return str(raised.exception)

    def test_quiet_keeps_the_cause(self) -> None:
        """In quiet mode the error ends with the last lines of the captured error output."""
        lines = [f"compiling {n}" for n in range(20)] + ["error: the coverage report names sources that don't exist:", "/src/src/main.rs"]
        message = self.error("\n".join(lines) + "\n", quiet=True)
        self.assertTrue(message.endswith("\n" + "\n".join(lines[-10:])), message)
        self.assertNotIn("compiling 11\n", message)

    def test_without_captured_output(self) -> None:
        """When the output went to the terminal, the error names only the failed command."""
        message = self.error("error already printed by the subprocess", quiet=False)
        error = subprocess.CalledProcessError(1, ["just", "coverage"])
        self.assertEqual(message, f"Coverage analysis failed: {error}")


if __name__ == "__main__":
    main()
