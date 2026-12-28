# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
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


def notes(reverse=False, advance=False, newcomer=True, start="published"):
    tip = git("rev-parse", "HEAD").strip()
    revision = f"{start}..{tip}"
    context, = json.loads(subprocess.check_output([
        "git-cliff", "--offline", "--context", "--tag-pattern", "^published$", "--tag", "v2", revision,
    ]))
    for row in context["commits"]:
        subject = git("show", "-s", "--format=%s", row["id"]).strip()
        row["github"]["username"] = {"10": "alice", "11": "bob", "12": "alice", "80": "alice",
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

    def test_extension(self):
        commit("feat: SVG export (#10)\n\nRelease notes:\nUse `a.b`.\n\n```sh\necho test\n```\nEnd release notes")
        commit("feat(cli)!: playback defaults (#11)\n\nRelease-with: #10\nBREAKING CHANGE: Set defaults.")
        commit("fix: wrong speed (#12)", 11)
        self.assertEqual(notes(newcomer=False), """## Added

- SVG export by @alice and @bob in #10, #11, #12

  Use `a.b`.

  ```sh
  echo test
  ```

  Set defaults.

**Full Changelog**: https://github.com/example/test/compare/published...v2""")

    def test_bad_metadata(self):
        for body in ("Release notes:", "End release notes", "Release notes:\nEnd release notes"):
            with self.assertRaises(ValueError):
                release.metadata("feat: title\n\n" + body)
        commit("feat: self (#10)\n\nRelease-with: #10")
        with self.assertRaises(ValueError):
            notes()

    def test_pending_extension(self):
        commit("feat: recording (#10)")
        git("switch", "-qc", "pending")
        commit("feat: playback\n\nRelease-with: #10")
        git("switch", "-q", "--detach", "HEAD^")
        git("merge", "-q", "--no-ff", "pending", "-m", "Merge pending into main")
        self.assertIn("Recording by @alice and @bob in #10", notes())

    def test_shipped_target(self):
        commit("feat: recording (#10)")
        commit("feat: playback (#11)\n\nRelease-with: #10")
        self.assertIn("Recording by @alice and @bob in #10, #11", notes())
        with redirect_stderr(StringIO()) as warnings:
            result = notes(start="HEAD^")
        self.assertIn("outside range", warnings.getvalue())
        self.assertIn("Playback by @bob in #11", result)

    def test_fenced_trailers(self):
        commit("docs: example (#10)\n\nExample:\n\n```text\nRelease-with: #10\nBREAKING CHANGE: example only\n```\n\nRefs: #42")
        result = notes()
        self.assertIn("Example by @alice in #10", result)
        self.assertNotIn("example only", result)

    def test_multiline_migration(self):
        commit("change!: update defaults (#12)\n\nRefs: #42\nBREAKING CHANGE: Set defaults.\nUse --old for compatibility.")
        self.assertIn("  Set defaults.\n  Use --old for compatibility.", notes())

    def test_extension_with_multiline_migration(self):
        commit("feat: recording (#10)")
        commit("feat!: playback (#11)\n\nRefs: #42\nRelease-with: #10\nBREAKING CHANGE: Set defaults.\nUse --old for compatibility.")
        result = notes(newcomer=False)
        self.assertIn("Recording by @alice and @bob in #10, #11\n\n  Set defaults.\n  Use --old for compatibility.", result)
        self.assertNotIn("Playback", result)

    def test_extension_with_migration_paragraphs(self):
        commit("feat: recording (#10)")
        commit("feat!: playback (#11)\n\nRefs: #42\nRelease-with: #10\nBREAKING CHANGE: Set defaults.\n\nUse --old for compatibility.")
        result = notes(newcomer=False)
        self.assertIn("Recording by @alice and @bob in #10, #11\n\n  Set defaults.\n\n  Use --old for compatibility.", result)
        self.assertNotIn("Playback", result)

    def test_fenced_blank_lines(self):
        commit("feat: recording (#10)")
        commit("feat!: syntax (#11)\n\nRelease-with: #10\nBREAKING CHANGE: Use this format:\n```text\nfirst\n\nsecond\n```")
        commit("change!: defaults (#12)\n\nBREAKING CHANGE: Configure:\n```toml\n[a]\n\n[b]\n```\n\nRefs: #42")
        result = notes(newcomer=False)
        self.assertIn("Recording by @alice and @bob in #10, #11\n\n  Use this format:\n  ```text\n  first\n\n  second\n  ```", result)
        self.assertIn("  Configure:\n  ```toml\n  [a]\n\n  [b]\n  ```", result)

    def test_fenced_migration(self):
        commit("change!: new syntax (#11)\n\nBREAKING CHANGE: Use this format:\n```text\nRelease-with: #10\nBREAKING CHANGE: example only\n```")
        self.assertIn("New syntax by @bob in #11\n\n  Use this format:\n  ```text\n  Release-with: #10\n  BREAKING CHANGE: example only\n  ```",
                      notes(newcomer=False))

    def test_migration_paragraphs(self):
        commit("change!: defaults (#11)\n\nRefs: #42\nBREAKING CHANGE: Set defaults.\n\nUse --old for compatibility."
               "\n\n```text\nRefs: literal\n```")
        commit("fix(cli): change default (#12)\n\nBREAKING CHANGE: Follow these steps:\n  - one\n    - nested\n\nRefs: #42")
        result = notes(newcomer=False)
        self.assertIn("  Set defaults.\n\n  Use --old for compatibility.\n\n  ```text\n  Refs: literal\n  ```", result)
        self.assertIn("  Follow these steps:\n    - one\n      - nested", result)
        self.assertNotIn("Refs: #42", result)

    def test_indirect_extension(self):
        commit("feat: recording (#10)")
        commit("feat: playback (#20)\n\nRelease-with: #10")
        commit("feat!: speed (#30)\n\nRelease-with: #20\nBREAKING CHANGE: Set defaults.\n\nUse --old.")
        with self.assertRaisesRegex(ValueError, git("rev-parse", "HEAD").strip() + ".*standalone feature #20"):
            notes()

    def test_legacy_migration(self):
        commit("change!: defaults (#10)\n\nBREAKING CHANGE: Set defaults.\n\nRefs: #1")
        self.assertIn("  Set defaults.", notes())

    def test_new_root(self):
        commit("feat: playback (#11)\n\nRelease-with: #10")
        commit("feat: speed (#12)\n\nRelease-with: #11")
        self.assertIn("Playback by @bob and @alice in #11, #12", notes())

    def test_legacy_subject(self):
        commit("Update README (#10)")
        self.assertIn("## Other\n\n- Update README by @alice in #10", notes())

    def test_subject_boundary(self):
        commit("refactor(svg): share paths (#10)\n\nI added more examples.")
        commit("build(nix): update binary hashes for v0.12.0 (#11)\n\nRefs: #42")
        result = notes(newcomer=False)
        self.assertIn("## Other\n\n- Share paths by @alice in #10", result)
        self.assertNotIn("binary hashes", result)

    def test_chain(self):
        commit("feat(cast): add animated SVGs (#10)")
        commit("fix(cast): prevent crash (#11)\n\n\nRegressed-by: #10\nRegressed-by: #10")
        commit("fix(cast): handle empty input (#12)", 11)
        commit("fix(svg): correct clipping (#13)\n\n\nRegressed-by: #1")
        expected = """## Added

- Add animated SVGs by @alice and @bob in #10, #11, #12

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
        self.assertIn("Add feature by @alice in #10", result)

    def test_siblings(self):
        commit("feat: add zebra (#10)")
        commit("feat: add apple (#19)")
        commit("fix: one (#11)", 10)
        commit("fix: two (#13)", 10)
        result = notes()
        self.assertIn("Add zebra by @alice, @bob, and @eve in #10, #11, #13", result)
        self.assertLess(result.index("Add zebra"), result.index("Add apple"))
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
        self.assertIn("Add feature by @alice, @bob, and @eve in #10, #11, #13", result)
        self.assertIn("Unrelated by @bob and @eve in #11, #13", result)
        self.assertIn("No direct origin by @alice in #12", result)
        self.assertNotIn("Follow-up", result)
        self.assertIn("Ambiguous by @eve in #15", result)

    def test_routine_groups(self):
        commit("ci: first (#10)")
        commit("ci: second (#11)")
        commit("ci: third (#12)")
        commit("test: fourth (#80)")
        self.assertEqual(notes(newcomer=False), """## Other

- Update CI workflows by @alice in #10, #12
- Second by @bob in #11
- Fourth by @alice in #80

**Full Changelog**: https://github.com/example/test/compare/published...v2""")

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
