#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# dependencies = ["semver==3.2.2"]
# ///
"""Check the versions that scripts/bump-version.py bumps to, with Cargo replaced by a fake."""

import json
import runpy
import subprocess
from contextlib import redirect_stderr
from io import StringIO
from pathlib import Path
from typing import Any
from unittest import TestCase, main
from unittest.mock import patch

from semver import Version

script = runpy.run_path(str(Path(__file__).with_name("bump-version.py")))
next_prerelease = script["next_prerelease"]
BumpError = script["BumpError"]
bump = script["main"]


class NextPrerelease(TestCase):
    """The next pre-release for each level of change."""

    def check(self, cases: list[tuple[str, str, str]]) -> None:
        """Check each case of a current version, a level and the expected version."""
        for current, level, expected in cases:
            with self.subTest(current=current, level=level):
                self.assertEqual(str(next_prerelease(Version.parse(current), level)), expected)

    def test_after_release(self) -> None:
        """A release version moves to the first alpha of the next release of the level."""
        self.check(
            [
                ("0.11.1", "patch", "0.11.2-alpha.1"),
                ("0.11.1", "minor", "0.12.0-alpha.1"),
                ("0.11.1", "major", "0.12.0-alpha.1"),
                ("1.2.3", "patch", "1.2.4-alpha.1"),
                ("1.2.3", "minor", "1.3.0-alpha.1"),
                ("1.2.3", "major", "2.0.0-alpha.1"),
            ]
        )

    def test_target_covers_change(self) -> None:
        """A pre-release whose target covers the level only increments the alpha number."""
        self.check(
            [
                ("0.11.2-alpha.5", "patch", "0.11.2-alpha.6"),
                ("0.12.0-alpha.3", "patch", "0.12.0-alpha.4"),
                ("0.12.0-alpha.3", "minor", "0.12.0-alpha.4"),
                ("0.12.0-alpha.3", "major", "0.12.0-alpha.4"),
                ("1.0.0-alpha.1", "patch", "1.0.0-alpha.2"),
                ("1.0.0-alpha.1", "minor", "1.0.0-alpha.2"),
                ("1.0.0-alpha.1", "major", "1.0.0-alpha.2"),
                ("2.1.0-alpha.9", "minor", "2.1.0-alpha.10"),
            ]
        )

    def test_target_too_low(self) -> None:
        """A pre-release whose target is below the level moves to the first alpha of the next release of the level."""
        self.check(
            [
                ("0.11.2-alpha.5", "minor", "0.12.0-alpha.1"),
                ("0.11.2-alpha.5", "major", "0.12.0-alpha.1"),
                ("1.2.1-alpha.2", "minor", "1.3.0-alpha.1"),
                ("1.2.1-alpha.2", "major", "2.0.0-alpha.1"),
                ("1.2.0-alpha.2", "major", "2.0.0-alpha.1"),
            ]
        )

    def test_rejected(self) -> None:
        """Versions the rules do not allow to bump."""
        for current, level in [
            ("1.0.0-rc.1", "patch"),
            ("1.0.0-alpha", "patch"),
            ("1.0.0-alpha.x", "patch"),
            ("1.0.0-alpha.1.2", "patch"),
            ("1.0.0+build.1", "patch"),
        ]:
            with self.subTest(current=current, level=level), self.assertRaises(BumpError):
                next_prerelease(Version.parse(current), level)


class Main(TestCase):
    """Reading the version from Cargo and writing the bumped one back."""

    def bump(self, version: str | None, *args: str) -> list[list[str]]:
        """Run the script with a fake Cargo whose package has the given version, and return the Cargo commands.

        With no version, Cargo reports no termframe package. The commands are also kept in `self.commands`, for the
        tests where the script exits.
        """
        self.commands: list[list[str]] = []
        packages = [{"name": "other", "version": "9.9.9"}]
        if version is not None:
            packages.append({"name": "termframe", "version": version})

        def run(args: list[str], **_: Any) -> subprocess.CompletedProcess[str]:  # noqa: ANN401 # stands in for subprocess.run, whose options vary
            self.commands.append(args)
            return subprocess.CompletedProcess(args, 0, stdout=json.dumps({"packages": packages}))

        with patch("subprocess.run", run), patch("sys.argv", ["bump-version.py", *args]):
            bump()
        return self.commands

    def test_sets_next_prerelease(self) -> None:
        """The version Cargo reports for the package is bumped and written back with `cargo set-version`."""
        self.assertEqual(
            self.bump("0.11.2-alpha.5", "minor"),
            [
                ["cargo", "metadata", "--no-deps", "--format-version", "1"],
                ["cargo", "set-version", "--package", "termframe", "0.12.0-alpha.1"],
            ],
        )

    def test_from_version(self) -> None:
        """A version given with `--from` is bumped instead of the one Cargo reports."""
        self.assertEqual(
            self.bump("0.11.2-alpha.5", "minor", "--from", "0.12.0-alpha.3"),
            [["cargo", "set-version", "--package", "termframe", "0.12.0-alpha.4"]],
        )

    def test_dry_run(self) -> None:
        """With `--dry-run`, the bumped version is printed and nothing is written."""
        with patch("builtins.print") as print_:
            commands = self.bump("0.11.2-alpha.5", "minor", "--dry-run")
        self.assertEqual(commands, [["cargo", "metadata", "--no-deps", "--format-version", "1"]])
        print_.assert_called_once_with(Version.parse("0.12.0-alpha.1"))

    def test_invalid_from_version(self) -> None:
        """A `--from` value that is not a version is a usage error, before Cargo runs."""
        with patch("sys.stderr"), self.assertRaises(SystemExit) as exit_:
            self.bump("0.11.2-alpha.5", "patch", "--from", "next")
        self.assertEqual(exit_.exception.code, 2)
        self.assertEqual(self.commands, [])

    def test_refused_version(self) -> None:
        """A version the rules refuse exits with an error and writes nothing."""
        with self.assertRaises(SystemExit) as exit_:
            self.bump("1.0.0-rc.1", "patch")
        self.assertRegex(str(exit_.exception.code), "^error: cannot bump 1.0.0-rc.1")
        self.assertEqual(self.commands, [["cargo", "metadata", "--no-deps", "--format-version", "1"]])

    def test_metadata_failure(self) -> None:
        """Cargo failures exit with a diagnostic before any write."""
        command = ["cargo", "metadata", "--no-deps", "--format-version", "1"]
        for failure, message in [
            (subprocess.CalledProcessError(101, command), "error: cargo metadata failed with exit code 101"),
            (FileNotFoundError("not found"), "error: cannot run cargo metadata: not found"),
        ]:
            with self.subTest(failure=failure), patch("subprocess.run", side_effect=failure) as run:
                with (
                    patch("sys.argv", ["bump-version.py", "patch"]),
                    redirect_stderr(StringIO()) as stderr,
                    self.assertRaises(SystemExit) as exit_,
                ):
                    bump()
                self.assertNotIn("Traceback (most recent call last)", stderr.getvalue())
                self.assertEqual(exit_.exception.code, message)
                run.assert_called_once()
                self.assertEqual(run.call_args.args[0], command)
                if isinstance(failure, subprocess.CalledProcessError):
                    self.assertIs(run.call_args.kwargs.get("check"), True)

    def test_invalid_package_version(self) -> None:
        """Invalid SemVer from Cargo exits with an error and writes nothing."""
        with redirect_stderr(StringIO()) as stderr, self.assertRaises(SystemExit) as exit_:
            self.bump("next", "patch")
        self.assertNotIn("Traceback (most recent call last)", stderr.getvalue())
        self.assertEqual(exit_.exception.code, "error: invalid termframe version in cargo metadata: 'next'")
        self.assertEqual(self.commands, [["cargo", "metadata", "--no-deps", "--format-version", "1"]])

    def test_missing_package(self) -> None:
        """A workspace without the package exits with an error and writes nothing."""
        with self.assertRaises(SystemExit) as exit_:
            self.bump(None, "patch")
        self.assertEqual(exit_.exception.code, "error: package termframe not found in cargo metadata")
        self.assertEqual(self.commands, [["cargo", "metadata", "--no-deps", "--format-version", "1"]])

    def test_unknown_level(self) -> None:
        """A level other than patch, minor or major is a usage error, before Cargo runs."""
        with patch("sys.stderr"), self.assertRaises(SystemExit) as exit_:
            self.bump("0.11.2-alpha.5", "release")
        self.assertEqual(exit_.exception.code, 2)
        self.assertEqual(self.commands, [])


if __name__ == "__main__":
    main()
