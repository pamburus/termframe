#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Check the theme changes that scripts/theme-changes.py reports, with git replaced by a fake."""

import runpy
import subprocess
from pathlib import Path
from typing import Any
from unittest import TestCase, main
from unittest.mock import patch

script = runpy.run_path(str(Path(__file__).with_name("theme-changes.py")))
Changes = script["Changes"]
theme_changes = script["theme_changes"]
level = script["level"]
summary = script["summary"]
run_main = script["main"]

REPO = "owner/repo"
BASE = "b" * 40
HEAD = "h" * 40


class FakeGit:
    """Stands in for `subprocess.run`, answering git commands from a table and recording them."""

    def __init__(self, outputs: dict[str, str]) -> None:
        self.outputs = outputs
        self.commands: list[list[str]] = []

    def __call__(self, args: list[str], **_: Any) -> subprocess.CompletedProcess[str]:  # noqa: ANN401 # stands in for subprocess.run, whose options vary
        self.commands.append(args)
        return subprocess.CompletedProcess(args, 0, stdout=self.outputs[args[1]])


def name_status(*entries: tuple[str, str]) -> str:
    """Format `git diff -z --name-status` output."""
    return "".join(f"{status}\0{path}\0" for status, path in entries)


class ThemeChanges(TestCase):
    """Collecting the changed themes from git."""

    def changes(self, revisions: list[str], *entries: tuple[str, str]) -> tuple[Any, FakeGit]:
        """Return the changes between the revisions for the given diff entries, and the fake git that reported them."""
        git = FakeGit({"diff": name_status(*entries)})
        with patch("subprocess.run", git):
            return theme_changes(*revisions), git

    def test_groups_and_sorts(self) -> None:
        """Themes are grouped by kind of change and sorted ignoring case."""
        changes, _ = self.changes(
            ["base", "head"],
            ("A", "assets/themes/zenburn.toml"),
            ("A", "assets/themes/Alpha.toml"),
            ("M", "assets/themes/One Dark.toml"),
            ("D", "assets/themes/🇺🇸 U.S. Navy.toml"),
            ("D", "assets/themes/Ayu.toml"),
        )
        self.assertEqual(changes, Changes(["Alpha", "zenburn"], ["One Dark"], ["Ayu", "🇺🇸 U.S. Navy"]))

    def test_ignores_other_files(self) -> None:
        """Files other than theme files directly in the themes directory are not themes."""
        changes, _ = self.changes(
            ["base", "head"],
            ("M", "assets/themes/.aliases.json"),
            ("A", "assets/themes/nested/Theme.toml"),
            ("D", "assets/themes/README.md"),
            ("T", "assets/themes/Link.toml"),
        )
        self.assertEqual(changes, Changes())

    def test_revisions(self) -> None:
        """The diff compares two revisions, or a revision with the working tree."""
        for revisions in [["base", "head"], ["base"]]:
            with self.subTest(revisions=revisions):
                _, git = self.changes(revisions)
                self.assertEqual(
                    git.commands,
                    [["git", "diff", "-z", "--name-status", "--no-renames", *revisions, "--", "assets/themes"]],
                )


class Level(TestCase):
    """The level of the change for `just bump`."""

    def test_level(self) -> None:
        """Only deleted themes make the change a minor one."""
        self.assertEqual(level(Changes()), "patch")
        self.assertEqual(level(Changes(added=["A"], updated=["B"])), "patch")
        self.assertEqual(level(Changes(added=["A"], deleted=["C"])), "minor")


class Summary(TestCase):
    """The pull request body."""

    def test_links(self) -> None:
        """Added and updated themes link to their files at head, deleted ones at base, with quoted paths."""
        body = summary(Changes(["New (Dark)"], ["Old+1"], ["🇺🇸 Gone"]), REPO, BASE, HEAD)
        self.assertEqual(
            body,
            "Updates the bundled themes to the latest versions from"
            " [iTerm2-Color-Schemes](https://github.com/mbadolato/iTerm2-Color-Schemes).\n"
            "\n"
            "Some themes were deleted upstream, so this update bumps the minor version.\n"
            "\n"
            "### Added (1)\n"
            "\n"
            f"* [New (Dark)](https://github.com/owner/repo/blob/{HEAD}/assets/themes/New%20%28Dark%29.toml)\n"
            "\n"
            "### Updated (1)\n"
            "\n"
            f"* [Old+1](https://github.com/owner/repo/blob/{HEAD}/assets/themes/Old%2B1.toml)\n"
            "\n"
            "### Deleted (1)\n"
            "\n"
            f"* [🇺🇸 Gone](https://github.com/owner/repo/blob/{BASE}/assets/themes/%F0%9F%87%BA%F0%9F%87%B8%20Gone.toml)\n",
        )

    def test_empty_groups(self) -> None:
        """Each group is shown even when it is empty, and without deletions there is no note on the version."""
        body = summary(Changes(updated=["Theme"]), REPO, BASE, HEAD)
        self.assertNotIn("minor version", body)
        self.assertIn("### Added (0)\n\nNone.\n", body)
        self.assertTrue(body.endswith("### Deleted (0)\n\nNone.\n"))

    def test_too_long_for_links(self) -> None:
        """A body too long with links lists the names without links."""
        names = [f"Theme {i:04}" for i in range(600)]
        body = summary(Changes(added=names), REPO, BASE, HEAD)
        self.assertNotIn("https://github.com/owner", body)
        self.assertIn("* Theme 0599\n", body)
        self.assertLessEqual(len(body), script["BODY_LIMIT"])

    def test_too_long_for_names(self) -> None:
        """A body too long even without links shortens the lists, saying how many themes are left out."""
        names = [f"Theme {i:05}" for i in range(6000)]
        body = summary(Changes(added=names, deleted=names[:10]), REPO, BASE, HEAD)
        self.assertLessEqual(len(body), script["BODY_LIMIT"])
        self.assertIn("### Added (6000)\n\n* Theme 00000\n", body)
        self.assertRegex(body, r"\* … and \d+ more\n\n### Updated")
        self.assertIn("* Theme 00009\n", body.split("### Deleted")[1])


class Main(TestCase):
    """The command line."""

    def run_main(self, outputs: dict[str, str], *args: str) -> tuple[str, FakeGit]:
        """Run the script with a fake git and return its output and the fake."""
        git = FakeGit(outputs)
        with patch("subprocess.run", git), patch("sys.argv", ["theme-changes.py", *args]), patch("builtins.print") as print_:
            run_main()
        return "".join(str(call.args[0]) for call in print_.call_args_list), git

    def test_level(self) -> None:
        """`level` prints the level of the change against the working tree."""
        output, git = self.run_main({"diff": name_status(("D", "assets/themes/Gone.toml"))}, "level", "--base", "HEAD")
        self.assertEqual(output, "minor")
        self.assertEqual(git.commands[0][-4:], ["--no-renames", "HEAD", "--", "assets/themes"])

    def test_summary(self) -> None:
        """`summary` resolves the revisions to commits, so that the links do not change when branches move."""
        outputs = {"rev-parse": f"{HEAD}\n", "diff": name_status(("A", "assets/themes/New.toml"))}
        output, git = self.run_main(outputs, "summary", "--base", "main", "--head", "topic", "--repo", REPO)
        self.assertEqual(git.commands[0], ["git", "rev-parse", "--verify", "main^{commit}"])
        self.assertEqual(git.commands[1], ["git", "rev-parse", "--verify", "topic^{commit}"])
        self.assertIn(f"* [New](https://github.com/owner/repo/blob/{HEAD}/assets/themes/New.toml)\n", output)


if __name__ == "__main__":
    main()
