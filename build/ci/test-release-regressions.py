"""Offline integration tests. Use a private repository for all history changes."""

from contextlib import redirect_stderr
from importlib import import_module
from io import StringIO
import json
import os
from pathlib import Path
import shutil
import tempfile
import subprocess
import unittest
from unittest.mock import patch

release = import_module("release-notes")
git = release.git


def commit(title, *refs):
    args = ["commit", "--allow-empty", "-qm", title]
    if refs:
        args.extend(["-m", "\n".join(f"Regressed-by: #{n}" for n in refs)])
    git(*args)


def notes(reverse=False, advance=False, newcomer=True):
    tip = git("rev-parse", "HEAD").strip()
    revision = f"published..{tip}"
    context, = json.loads(subprocess.check_output([
        "git-cliff", "--offline", "--context", "--tag-pattern", "^published$", "--tag", "v2", revision,
    ]))
    for row in context["commits"]:
        subject = git("show", "-s", "--format=%s", row["id"]).strip()
        row["github"]["username"] = {"10": "alice", "11": "bob", "12": "alice",
                                     None: {"feat: add feature": "alice"}.get(subject, "bob")}.get(release.number(subject), "eve")
    if advance:
        commit("docs: next release (#99)")
    items = list(release.entries(context, revision, tip))
    context["github"]["contributors"] = [
        {"username": name, "pr_number": 11, "pr_labels": [], "is_first_time": first}
        for name, first in [(None, True), ("", True), ("alice", False), ("bob", newcomer)]
    ]
    if reverse:
        items.reverse()
    return release.render(context, items, "example/test", "published", "v2")


class RegressionTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        environment = patch.dict(os.environ, GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)
        environment.start()
        cls.addClassCleanup(environment.stop)
        for name in git("rev-parse", "--local-env-vars").splitlines():
            os.environ.pop(name, None)
        folder = tempfile.TemporaryDirectory()
        cls.addClassCleanup(folder.cleanup)
        cls.addClassCleanup(os.chdir, Path.cwd())
        shutil.copy(Path(__file__).resolve().parents[2] / "cliff.toml", folder.name)
        os.chdir(folder.name)
        git("init", "-q")
        git("config", "user.name", "Fixture")
        git("config", "user.email", "fixture@example.test")
        git("config", "commit.gpgsign", "false")
        commit("feat: base (#1)")
        git("tag", "published")

    def setUp(self):
        git("switch", "-q", "--detach", "published")

    def test_chain(self):
        commit("feat(cast): add animated SVGs (#10)")
        commit("fix(cast): prevent crash (#11)\n\n\nRegressed-by: #10\nRegressed-by: #10")
        commit("fix(cast): handle empty input (#12)", 11)
        commit("fix(svg): correct clipping (#13)\n\n\nRegressed-by: #1")
        expected = """## Added

- Added animated SVGs by @alice and @bob in #10, #11, #12

## Fixed

- Correct clipping by @eve in #13

## New Contributors

- @bob made their first contribution in #11

**Full Changelog**: https://github.com/example/test/compare/published...v2"""
        self.assertEqual(notes(), expected)
        self.assertEqual(notes(True), expected)
        self.assertEqual(notes(), expected)

    def test_anonymous_newcomers(self):
        commit("feat: add feature (#10)")
        result = notes(newcomer=False)
        self.assertNotIn("New Contributors", result)
        self.assertIn("Added feature by @alice in #10", result)

    def test_siblings(self):
        commit("feat: add zebra (#10)")
        commit("feat: add apple (#19)")
        commit("fix: one (#11)", 10)
        commit("fix: two (#13)", 10)
        result = notes()
        self.assertIn("Added zebra by @alice, @bob, and @eve in #10, #11, #13", result)
        self.assertLess(result.index("Added zebra"), result.index("Added apple"))
        self.assertEqual(result, notes(True))

    def test_multiple(self):
        commit("fix: ordinary (#10)")
        commit("change: behavior (#11)")
        commit("fix: shared (#12)", 10, 11)
        commit("fix: mixed (#13)", 1, 10)
        commit("test: maintenance (#14)", 11)
        result = notes()
        self.assertIn("## Changed\n\n- Behavior by @bob, @alice, and @eve in #11, #12, #14", result)
        self.assertIn("Ordinary by @alice and @eve in #10, #12, #13", result)
        self.assertIn("Mixed by @eve in #13", result)
        self.assertIn("## Other\n\n- Maintenance by @eve in #14", result)
        self.assertNotIn("Shared", result)

    def test_unresolved(self):
        commit("chore(release): skip (#20)")
        commit("feat: add root (#21)")
        for pr, refs in enumerate([(22,), (24,), (23,), (21, 26), (25,), (99,), (20,)], 22):
            commit(f"fix: symptom {pr} (#{pr})", *refs)
        with redirect_stderr(StringIO()) as warnings:
            result = notes()
        for ref in ("#99", "#26", "#22", "#20"):
            self.assertIn(ref, warnings.getvalue())
        for pr in range(22, 29):
            self.assertIn(f"Symptom {pr} by @eve in #{pr}", result)

    def test_nested(self):
        git("switch", "-qc", "outer")
        git("switch", "-qc", "inner")
        commit("feat: add feature")
        git("switch", "-q", "outer")
        git("merge", "-q", "--no-ff", "inner", "-m", "Merge pull request #10 from inner")
        git("switch", "-q", "--detach", "published")
        git("merge", "-q", "--no-ff", "outer", "-m", "Outer (#20)")
        base = git("rev-parse", "HEAD").strip()
        git("switch", "-qc", "repair")
        commit("fix: regression", 10)
        commit("docs: unrelated")
        git("switch", "-q", "--detach", base)
        git("merge", "-q", "--no-ff", "repair", "-m", "Repair (#11)\n\nRegressed-by: #10")
        commit("fix: no direct origin (#12)", 20)
        commit("fix: follow-up (#13)", 11)
        commit("feat: first claim (#14)")
        commit("feat: second claim (#14)")
        commit("fix: ambiguous (#15)", 14)
        with redirect_stderr(StringIO()) as warnings:
            result = notes()
        self.assertIn("ignored Regressed-by on merge", warnings.getvalue())
        self.assertIn("#14", warnings.getvalue())
        self.assertIn("Added feature by @alice, @bob, and @eve in #10, #11, #13", result)
        self.assertIn("Unrelated by @bob and @eve in #11, #13", result)
        self.assertIn("No direct origin by @alice in #12", result)
        self.assertNotIn("Follow-up", result)
        self.assertIn("Ambiguous by @eve in #15", result)

    def test_dependencies(self):
        commit("build(deps): bump lib from 1.0.0 to 1.0.2 (#10)")
        commit("build(deps): bump lib from 1.0.2 to 1.0.1 (#11)")
        commit("build(deps): bump lib from 1.0.1 to 1.0.3 (#14)")
        commit("fix: regression (#12)", 11)
        result = notes()
        self.assertIn("## Dependencies\n\n- Bump lib from 1.0.0 to 1.0.3 by @alice, @bob, and @eve in #10, #11, #12, #14", result)
        self.assertEqual(result, notes(True))
        self.assertNotIn("## Fixed", result)

    def test_moving_head(self):
        commit("feat: add stable (#10)")
        commit("fix: regression (#11)", 10)
        self.assertEqual(notes(), notes(advance=True))

    def test_sync_merge(self):
        git("switch", "-qc", "upgrade")
        commit("build(deps): bump lib from 1.0.0 to 1.2.0")
        git("switch", "-q", "--detach", "published")
        commit("build(deps): bump lib from 1.0.0 to 1.1.0 (#10)")
        tip = git("rev-parse", "HEAD").strip()
        git("switch", "-q", "upgrade")
        git("merge", "-q", "--no-ff", tip, "-m", "Sync main")
        git("switch", "-q", "--detach", tip)
        git("merge", "-q", "--no-ff", "upgrade", "-m", "Upgrade (#11)")
        self.assertIn("Bump lib from 1.0.0 to 1.2.0 by @alice and @bob in #10, #11", notes())

    def test_footer(self):
        self.assertEqual(release.causes("fix: title\n\n\nordinary prose"), ())
        self.assertEqual(release.causes("fix: title\n\n\nRegressed-by: #10"), ("10",))
        for text in ("> Regressed-by: #1", "Refs: #1", "Regressed-by: #1\n```", "    Regressed-by: #1"):
            self.assertEqual(release.causes("fix: title\n\n" + text), ())
        with self.assertRaises(ValueError):
            release.causes("fix: title\n\nRegressed-by: #1٢")
        for invalid in ("Regressed-by: 1", "Regressed-by : #10", "Regressed-by #10"):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                release.causes("fix: title\n\nRefs: #42\n" + invalid)
            self.assertEqual(release.causes("fix: title\n" + invalid), ())


if __name__ == "__main__":
    unittest.main()
