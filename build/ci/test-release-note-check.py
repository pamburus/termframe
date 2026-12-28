# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
import contextlib
import importlib.util
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

SPEC = importlib.util.spec_from_file_location(
    "release_note_check", Path(__file__).with_name("release-note-check.py")
)
check = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(check)
ROOT = Path(__file__).resolve().parents[2]


class ReleaseNoteCheckTests(unittest.TestCase):
    @unittest.skipUnless(shutil.which("bash") and shutil.which("jq"), "requires bash and jq")
    def test_workflow_requires_usable_squash_settings(self):
        workflow = (ROOT / ".github/workflows/release-note-check.yml").read_text()
        step = workflow.split("- name: Read pull request metadata\n", 1)[1]
        script = textwrap.dedent(step.split("        run: |\n", 1)[1].split("\n      - ", 1)[0])
        for settings, valid in [
            ({}, False),
            ({"allow_squash_merge": True, "squash_merge_commit_title": "UNKNOWN"}, False),
            ({"allow_squash_merge": False}, True),
            ({"allow_squash_merge": True, "squash_merge_commit_title": "PR_TITLE"}, True),
        ]:
            with self.subTest(settings=settings), tempfile.TemporaryDirectory() as directory:
                gh = Path(directory) / "gh"
                gh.write_text(
                    '#!/bin/sh\n'
                    'case "$2" in\n'
                    '  graphql) printf "%s\\n" "$SETTINGS";;\n'
                    '  repos/example/repo/pulls/42) touch pr-requested; echo \'{"commits":1}\';;\n'
                    '  *) exit 2;;\n'
                    'esac\n'
                )
                gh.chmod(0o755)
                result = subprocess.run(
                    ["bash", "-e", "-c", script],
                    env={**os.environ, "PATH": directory + os.pathsep + os.environ["PATH"],
                         "RUNNER_TEMP": directory, "REPOSITORY": "example/repo",
                         "PR_NUMBER": "42", "SETTINGS": json.dumps(settings)},
                    capture_output=True, text=True,
                )
                self.assertEqual((Path(directory) / "pr-requested").exists(), valid)
                if valid:
                    self.assertEqual(result.returncode, 0, result.stderr)
                    metadata = json.loads((Path(directory) / "release-note-pr.json").read_text())
                    self.assertEqual(metadata, {"settings": settings, "pr": {"commits": 1}, "commits": []})
                else:
                    self.assertEqual(result.returncode, 1, result.stderr)
                    self.assertIn("did not return usable repository squash settings", result.stdout)

    def test_squash_subject_follows_repository_settings(self):
        pr = {"number": 878, "title": "feat(cast): export animated SVG", "commits": 1}
        commits = [{"commit": {"message": "feat(cast): add animated SVG export\n\nSome details"}}]
        self.assertEqual(
            check.squash_subject(pr, "COMMIT_OR_PR_TITLE", commits),
            "feat(cast): add animated SVG export (#878)",
        )
        commits[0]["commit"]["message"] = "feat(cast): add animated\r\nSVG export\r\n \r\nDetails"
        self.assertEqual(
            check.squash_subject(pr, "COMMIT_OR_PR_TITLE", commits),
            "feat(cast): add animated SVG export (#878)",
        )
        self.assertEqual(
            check.squash_subject(pr, "PR_TITLE", []),
            "feat(cast): export animated SVG (#878)",
        )
        pr["commits"] = 2
        self.assertEqual(
            check.squash_subject(pr, "COMMIT_OR_PR_TITLE", []),
            "feat(cast): export animated SVG (#878)",
        )

    @unittest.skipUnless(shutil.which("git-cliff"), "requires git-cliff")
    def test_original_and_revised_subjects(self):
        for subject, expected in [
            ("feat(cast): export animated SVGs from live sessions and asciicasts", "Added"),
            ("feat(cast): add animated SVG export", "Added"),
            ("fix(themes): use the published palette for light mode", "Fixed"),
            ("feat!: address selection", "Added"),
            ("feat(cli)!: support recordings", "Added"),
            ("change!: update defaults", "Changed"),
            ("refactor(svg): share paths", "Other"),
            ("fix(svg): use the published svgkit crate", "Dependencies"),
        ]:
            with self.subTest(subject=subject):
                self.assertEqual(check.section(ROOT / "cliff.toml", f"{subject} (#878)"), expected)

    @unittest.skipUnless(shutil.which("git-cliff"), "requires git-cliff")
    def test_section_leaves_caller_repository_untouched(self):
        with tempfile.TemporaryDirectory() as directory:
            repo = Path(directory)
            subprocess.run(["git", "init", "--quiet", directory], check=True)
            (repo / "staged").write_text("caller's staged contents")
            subprocess.run(["git", "-C", directory, "add", "staged"], check=True)
            git_dir = repo / ".git"
            index = git_dir / "index"
            before = index.read_bytes()
            with patch.dict(os.environ, {
                "GIT_DIR": str(git_dir),
                "GIT_WORK_TREE": directory,
                "GIT_INDEX_FILE": str(index),
            }):
                self.assertEqual(check.section(ROOT / "cliff.toml", "feat: add export"), "Added")
            self.assertEqual(index.read_bytes(), before)
            self.assertEqual(subprocess.check_output(
                ["git", "-C", directory, "diff", "--cached", "--name-only"], text=True,
            ), "staged\n")
            self.assertEqual(subprocess.run(
                ["git", "-C", directory, "rev-parse", "--verify", "HEAD"],
                capture_output=True,
            ).returncode, 128)

    def test_classification_preserves_description_and_handles_abstention(self):
        body = (
            "Support literal `<!--` in templates.\n\n"
            "Adds template preview in the editor.\n<!-- Generated notes\nwith multiple lines -->"
        )
        pr = {"title": "Title", "body": body}
        agent = Mock()
        answer = {"choice": "new", "answer_confidence": 0.8}
        usage = {"truncated": False}
        agent.predict_long.return_value = {"answers": {"release_note": answer}, "usage": usage}
        self.assertEqual(check.classify(agent, pr), ("new", 0.8))
        agent.predict_long.assert_called_once_with(f"Title\n\n{body}", check.QUESTIONS)
        usage["truncated"] = True
        self.assertEqual(check.classify(agent, pr), ("abstain", 0.8))
        usage["truncated"] = False
        answer["abstain"] = True
        self.assertEqual(check.classify(agent, pr), ("abstain", 0.8))
        answer["abstain"] = False
        answer["answer_confidence"] = 0.4
        self.assertEqual(check.classify(agent, pr), ("abstain", 0.4))


    def test_cli_warns_only_for_a_new_capability_in_changed(self):
        metadata = {
            "pr": {
                "title": "feat: export 100% SVG",
                "body": "Original description",
                "number": 878,
                "head": {"sha": "a" * 40},
                "updated_at": "2026-12-20T14:00:00Z",
            },
            "settings": {"allow_squash_merge": True, "squash_merge_commit_title": "PR_TITLE"},
            "commits": [],
        }
        laya = Mock()
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "metadata.json"
            for section, decision, timestamp, expect_warning in [
                ("Changed", "new", "2026-12-20T14:00:00Z", True),
                ("Changed", "new", "2026-12-20T14:01:00Z", True),
                ("Changed", "change", "2026-12-20T14:01:00Z", False),
                ("Changed", "abstain", "2026-12-20T14:01:00Z", False),
                ("Added", "new", "2026-12-20T14:01:00Z", False),
            ]:
                with self.subTest(section=section, decision=decision, timestamp=timestamp):
                    metadata["pr"]["updated_at"] = timestamp
                    if timestamp.endswith("01:00Z"):
                        metadata["pr"]["body"] = "Revised description"
                    path.write_text(json.dumps(metadata))
                    laya.reset_mock()
                    output = io.StringIO()
                    with (
                        patch.object(sys, "argv", ["check", str(path)]),
                        patch.dict(sys.modules, {"laya": laya}),
                        patch.object(check, "section", return_value=section),
                        patch.object(check, "classify", return_value=(decision, 0.8)),
                        contextlib.redirect_stdout(output),
                    ):
                        check.main()
                    self.assertEqual("::warning::" in output.getvalue(), expect_warning)
                    if expect_warning:
                        self.assertIn(
                            "feat: export 100%25 SVG (#878) at " + "a" * 40
                            + f" (PR updated {timestamp})",
                            output.getvalue(),
                        )
                    if section == "Added":
                        laya.Agent.assert_not_called()


if __name__ == "__main__":
    unittest.main()
