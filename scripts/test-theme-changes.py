#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Check the theme changes that scripts/theme-changes.py reports, with git replaced by a fake."""

from tempfile import TemporaryDirectory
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
PR_NUMBER = 1113
DIFF_URL = "https://github.com/owner/repo/pull/1113/changes"
HEAD = "h" * 40


class PackageVersion(TestCase):
    def test_manifest_and_lock(self):
        checker = Path(__file__).resolve().parents[1] / "build/ci/package-version.py"
        command = ["uv", "run", "--script", checker]
        with TemporaryDirectory() as directory:
            root = Path(directory)
            for manifest, lock in (("1", "1"), ("1", "0"), ("0", "1")):
                with self.subTest(manifest=manifest, lock=lock):
                    (root / "Cargo.toml").write_text(f'[package]\nversion = "{manifest}"')
                    (root / "Cargo.lock").write_text(f'[[package]]\nname = "termframe"\nversion = "{lock}"')
                    result = subprocess.run([*command, "1"], cwd=root, capture_output=True, text=True)
                    if manifest == lock:
                        self.assertEqual(result.returncode, 0, result.stderr)
                    else:
                        self.assertNotEqual(result.returncode, 0)
                        self.assertIn("version bump in both Cargo files", result.stderr)
            result = subprocess.check_output(command, cwd=root, input='[package]\nversion = "2"', text=True)
            self.assertEqual(result, "2\n")


class SubjectTests(TestCase):
    def test_subject(self):
        subject = script["subject"]
        self.assertEqual(subject(Changes()), "change(themes): update bundled theme aliases")
        self.assertEqual(subject(Changes(["A"])), "feat(themes): 1 new theme")
        self.assertEqual(subject(Changes(["A"], ["B"], ["C"])), "feat(themes): 1 new, 1 updated, 1 removed themes")
        self.assertEqual(subject(Changes([], ["A"], ["B"])), "change(themes): update 1 and remove 1 themes")
        self.assertEqual(subject(Changes(deleted=["A"])), "change(themes): remove 1 theme")


class FakeGit:
    """Stands in for `subprocess.run`, answering git commands from a table and recording them."""

    def __init__(self, outputs: dict[str | tuple[str, ...], str]) -> None:
        self.outputs = outputs
        self.commands: list[list[str]] = []

    def __call__(self, args: list[str], **_: Any) -> subprocess.CompletedProcess[bytes]:  # noqa: ANN401 # stands in for subprocess.run, whose options vary
        self.commands.append(args)
        key = tuple(args[1:])
        output = self.outputs[key] if key in self.outputs else self.outputs[args[1]]
        return subprocess.CompletedProcess(args, 0, stdout=output.encode("utf-8"))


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
        """All theme links use the raw path in the pull request diff."""
        body = summary(Changes(["Knurl Enamel Dark"], ["Old+1"], ["🇺🇸 Gone"]), REPO, PR_NUMBER)
        self.assertEqual(
            body,
            "Updates the bundled themes to the latest versions from"
            " [iTerm2-Color-Schemes](https://github.com/mbadolato/iTerm2-Color-Schemes).\n"
            "\n"
            f"[View the full pull request diff]({DIFF_URL}).\n"
            "\n"
            "Some themes were deleted upstream, so this update bumps the minor version.\n"
            "\n"
            "### Added (1)\n"
            "\n"
            f"* [Knurl Enamel Dark]({DIFF_URL}#diff-9a2e64a00b8c8e1f25e3e8e385fe2dc28f4a2c1bd90ce6d5e88efc80ccead1ab)\n"
            "\n"
            "### Updated (1)\n"
            "\n"
            f"* [Old+1]({DIFF_URL}#diff-432e0f9fc2838c2bdea06be90f944aa8e85bc5cc75424b22bd7212bc2c60e02e)\n"
            "\n"
            "### Deleted (1)\n"
            "\n"
            f"* [🇺🇸 Gone]({DIFF_URL}#diff-620c087a2897ebe1877508eda3ff745888d11bfa5550d4e3d371114ac24edf15)\n",
        )

    def test_empty_groups(self) -> None:
        """Each group is shown even when it is empty, and without deletions there is no note on the version."""
        body = summary(Changes(updated=["Theme"]), REPO, PR_NUMBER)
        self.assertNotIn("minor version", body)
        self.assertIn("### Added (0)\n\nNone.\n", body)
        self.assertTrue(body.endswith("### Deleted (0)\n\nNone.\n"))

    def test_too_long_for_all_themes(self) -> None:
        """An oversized body shortens the lists and preserves its remaining links."""
        names = [f"Theme {i:05}" for i in range(6000)]
        changes = Changes(added=names, deleted=names[:10])
        body = summary(changes, REPO, PR_NUMBER)
        self.assertLessEqual(len(body), script["BODY_LIMIT"])
        self.assertIn(f"[View the full pull request diff]({DIFF_URL}).", body)
        self.assertIn(f"### Added (6000)\n\n* [Theme 00000]({DIFF_URL}#diff-", body)
        self.assertRegex(body, r"\* … and \d+ more\n\n### Updated")
        self.assertIn(f"* [Theme 00009]({DIFF_URL}#diff-", body.split("### Deleted")[1])
        added_section = body.split("### Added")[1].split("### Updated")[0]
        shown = added_section.count("#diff-")
        self.assertGreater(len(script["render"](changes, DIFF_URL, shown + 1)), script["BODY_LIMIT"])


class Main(TestCase):
    """The command line."""

    def run_main(self, outputs: dict[str | tuple[str, ...], str], *args: str) -> tuple[str, FakeGit]:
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
        """`summary` resolves the revisions to commits, and links to the requested pull request."""
        base = "b" * 40
        diff = ("diff", "-z", "--name-status", "--no-renames", base, HEAD, "--", "assets/themes")
        outputs = {
            ("rev-parse", "--verify", "main^{commit}"): f"{base}\n",
            ("rev-parse", "--verify", "topic^{commit}"): f"{HEAD}\n",
            diff: name_status(("A", "assets/themes/New.toml")),
        }
        output, git = self.run_main(
            outputs, "summary", "--base", "main", "--head", "topic", "--repo", REPO, "--pr-number", "1114",
        )
        self.assertEqual(git.commands[0], ["git", "rev-parse", "--verify", "main^{commit}"])
        self.assertEqual(git.commands[1], ["git", "rev-parse", "--verify", "topic^{commit}"])
        self.assertIn(
            "* [New](https://github.com/owner/repo/pull/1114/changes"
            "#diff-b144300a8ed8d70063797c675b65d1ee52f95205bd78e0f78a87966175166f40)\n",
            output,
        )


if __name__ == "__main__":
    main()
