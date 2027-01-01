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


def low_confidence_then_yes(text, questions):
    key, = questions
    answer = {"release_note": {"choice": "change", "answer_confidence": .59},
              "new": {"noul": .90}}[key]
    return {"answers": {key: answer}, "usage": {"truncated": False}}


class ReleaseNoteCheckTests(unittest.TestCase):
    @unittest.skipUnless(shutil.which("bash") and shutil.which("jq"), "requires bash and jq")
    def test_workflow_requires_usable_squash_settings(self):
        workflow = (ROOT / ".github/workflows/release-note-check.yml").read_text(encoding="utf-8")
        step = workflow.split("- name: Read pull request metadata\n", 1)[1]
        script = textwrap.dedent(step.split("        run: |\n", 1)[1].split("\n      - ", 1)[0])
        for settings, valid in [
            ({}, False),
            ({"allow_squash_merge": True, "squash_merge_commit_title": "UNKNOWN"}, False),
            ({"allow_squash_merge": False}, True),
            ({"allow_squash_merge": True, "squash_merge_commit_title": "PR_TITLE"}, True),
            ({"allow_squash_merge": True, "squash_merge_commit_title": "COMMIT_OR_PR_TITLE"}, True),
        ]:
            with self.subTest(settings=settings), tempfile.TemporaryDirectory() as directory:
                gh = Path(directory) / "gh"
                gh.write_text(
                    '#!/bin/sh\n'
                    'case "$2" in\n'
                    '  graphql) printf "%s\\n" "$SETTINGS";;\n'
                    '  repos/example/repo/pulls/42) touch pr-requested; echo \'{"commits":1,"head":{"sha":"abc"}}\';;\n'
                    '  repos/example/repo/pulls/42/commits*) echo \'[{"sha":"abc"}]\';;\n'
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
                    metadata = json.loads((Path(directory) / "release-note-pr.json").read_text(encoding="utf-8"))
                    needs_commit = settings.get("squash_merge_commit_title") == "COMMIT_OR_PR_TITLE"
                    self.assertEqual(metadata["settings"], settings)
                    self.assertEqual(metadata["pr"], {"commits": 1, "head": {"sha": "abc"}})
                    self.assertEqual(metadata["commits"], [{"sha": "abc"}] if needs_commit else [])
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


    def test_second_opinion_only_for_low_confidence(self):
        pr = {"title": "change: bundled themes", "body": "x" * 4000}
        agent = Mock()
        primary = {"choice": "change", "answer_confidence": .59}
        followup = {"noul": .90}
        first = {"answers": {"release_note": primary}, "usage": {"truncated": False}}
        second = {"answers": {"new": followup}, "usage": {"truncated": False}}
        agent.predict_long.return_value = first
        self.assertEqual(check.classify(agent, pr)[0], "abstain")
        agent.predict_long.assert_called_once()
        for change, expected in (({}, "problem"), ({"noul": .899}, "abstain"),
                                 ({"noul": float("nan")}, "abstain"), ({"abstain": True}, "abstain")):
            with patch.dict(followup, change):
                agent.reset_mock()
                agent.predict_long.side_effect = [first, second]
                self.assertEqual(check.experiment(agent, "new", [pr["title"] + "\n\n" + pr["body"]], "Changed"), expected)
                self.assertEqual([list(call.args[1]) for call in agent.predict_long.call_args_list],
                                 [["release_note"], ["new"]])
                for call in agent.predict_long.call_args_list:
                    self.assertEqual(call.args[0], pr["title"] + "\n\n" + pr["body"])
        with patch.dict(second["usage"], truncated=True):
            agent.predict_long.side_effect = [first, second]
            self.assertEqual(check.classify(agent, pr, retry=True)[0], "abstain")
        for change, expected in (({"choice": "new", "answer_confidence": .60}, "new"),
                                 ({"answer_confidence": .60}, "change"), ({"choice": "unclear"}, "abstain"),
                                 ({"abstain": True}, "abstain"), ({"answer_confidence": -1}, "abstain")):
            with patch.dict(primary, change):
                agent.predict_long.side_effect = [first]
                self.assertEqual(check.classify(agent, pr, retry=True)[0], expected)
        with patch.dict(first["usage"], truncated=True):
            agent.predict_long.side_effect = [first]
            self.assertEqual(check.classify(agent, pr, retry=True)[0], "abstain")
        agent.predict.assert_not_called()

    def test_binary_headlines(self):
        for group in ("Added", "Fixed"):
            for score, expected in ((.75, "problem"), (.749, "abstain"), (.25, "acceptable"),
                                    (.251, "abstain"), (1.01, "abstain"), (float("nan"), "abstain")):
                agent = Mock()
                vote = {"noul": score}
                usage = {"truncated": False}
                agent.predict.return_value = {"answers": {"instruction": vote}, "usage": usage}
                self.assertEqual(check.decide(agent, group, ["Export options"]), expected)
                agent.predict.assert_called_once()
                self.assertEqual(list(agent.predict.call_args.args[1]), ["instruction"])
                with patch.dict(vote, abstain=True):
                    self.assertEqual(check.decide(agent, group, ["Export options"]), "abstain")
                with patch.dict(usage, truncated=True):
                    self.assertEqual(check.decide(agent, group, ["Export options"]), "abstain")

    def test_thresholds_and_conflicting_passages(self):
        for key, question in check.ADVICE.items():
            if key in ("Added", "Fixed"):
                continue
            with self.subTest(key=key):
                agent = Mock()
                answer = {"choice": "new" if key == "new" else "problem",
                          "answer_confidence": question.threshold}
                name = "release_note" if key == "new" else key
                result = {"answers": {name: answer}, "usage": {"truncated": False}}
                agent.predict.return_value = result
                self.assertEqual(check.decide(agent, key, ["one"]), "problem")
                for change in ({"abstain": True}, {"choice": "unclear"},
                               {"answer_confidence": question.threshold - .001},
                               {"answer_confidence": float("nan")}):
                    with patch.dict(answer, change):
                        self.assertEqual(check.decide(agent, key, ["one"]), "abstain")
                with patch.dict(result["usage"], truncated=True):
                    self.assertEqual(check.decide(agent, key, ["one"]), "abstain")
                other = dict(answer, choice="change" if key == "new" else "acceptable")
                agent.predict.side_effect = [result, dict(result, answers={name: other})]
                self.assertEqual(check.decide(agent, key, ["one", "two"]), "abstain")
                self.assertEqual(check.decide(agent, key, ["x"] * 4), "abstain")

    def test_routing(self):
        pr = {"title": "Implementation", "body": "Summary\n```\nexample\n```\n- [x] logs"}
        for title in ("SVG export", "termframe help", "Export options", "CLI"):
            questions = check.inputs(f"feat: {title} (#1)", "Added", pr, "message", "v1", [])
            self.assertEqual(questions["Added"], [title])
            self.assertNotIn("example", questions["visibility"][0])
            self.assertNotIn("logs", questions["visibility"][0])
        for title in ("build(deps): update crate", "refactor: extract helper", "chore(release): bump"):
            self.assertFalse(check.inputs(title, "Other", pr, "", "v1", []))
        args = ("fix: crash (#1)", "Fixed", pr, "fix: crash\n\nDetails", "v1", ["feat: recording (#2)"])
        self.assertIn("#2", check.inputs(*args)["cycle"][0])
        self.assertEqual(set(check.inputs(*args, folded=True)), {"visibility", "defect"})
        pr["body"] = "x" * 2000
        self.assertEqual(len(check.inputs(*args)["visibility"]), 3)

    def test_long_evidence_is_bounded_without_dropping_the_tail(self):
        title = "fix: missing output"
        pr = {"title": title, "body": "Observed symptom"}
        subject = title + " (#5)"
        prefix = f"{subject}\nPR: {title}\n"
        details = "a" * (2048 - len(prefix) - 5) + "missing symptom" + "b" * 1000
        questions = check.inputs(subject, "Fixed", pr, title + "\n\n" + details, "v1", [])
        self.assertIn("missing symptom", questions["visibility"][1])
        self.assertEqual(len(questions["visibility"]), 2)
        self.assertTrue(questions["visibility"][-1].endswith("Observed symptom"))
        features = [f"feat: {'b' * 50} (#{i})" for i in range(50)]
        cycle = check.inputs(subject, "Fixed", pr, title, "v1", features)["cycle"]
        self.assertGreater(len(cycle), 1)
        self.assertIn("(#49)", cycle[-1])
        for passage in questions["visibility"] + cycle:
            self.assertTrue(passage.startswith(subject))
            self.assertLessEqual(len(passage), 2048)
        oversized = check.inputs(subject, "Fixed", pr, title, "v1", features * 3)
        agent = Mock()
        self.assertEqual(check.decide(agent, "cycle", oversized["cycle"]), "abstain")
        agent.predict.assert_not_called()
        pr["body"] = "x" * 2499 + "!"
        passages = check.inputs(subject, "Fixed", pr, title, "v1", [])["visibility"]
        self.assertEqual(len(passages), 3)
        self.assertTrue(passages[-1].endswith("!"))
        pr["body"] += "x"
        self.assertEqual(check.inputs(subject, "Fixed", pr, title, "v1", [])["visibility"], [])

    def test_inventory_and_variants(self):
        from importlib import import_module
        replay = import_module("evaluate-release")
        with patch.object(replay.check, "section", side_effect=lambda config, title: {
            "feat": "Added", "fix": "Fixed", "change": "Changed",
        }[title.split(":")[0].split("(")[0]]), contextlib.redirect_stdout(io.StringIO()):
            examples = list(replay.examples())
        snapshot = import_module("advisory-snapshot")
        row, group, replay_inputs = next(example for example in examples
                                         if example[0]["pr"] == 973 and "variant" not in example[0])
        commit = replay.notes.git("log", "--fixed-strings", "--grep=" + row["subject"],
                                  "-1", "--format=%H", "v0.11.2..v0.12.0").strip()
        title = row["title"]
        data = {"pr": {"commits": 1, "title": title, "base": {"sha": commit + "^"},
                       "head": {"repo": None}},
                "settings": {"allow_squash_merge": True, "squash_merge_commit_title": "PR_TITLE",
                             "squash_merge_commit_message": "COMMIT_MESSAGES"},
                "commits": [{"commit": {"message": title}}]}
        with (patch.object(snapshot.notes, "published_baseline", return_value=row["baseline"]),
              patch.object(snapshot, "predict", return_value=Mock(causes=(), target=None))):
            context = snapshot.prepare(data, "repo")
        self.assertGreater(len(context["features"]), 1)
        message = replay.notes.git("show", "-s", "--format=%B", commit).strip()
        live = check.inputs(row["subject"], group, row, message, context["baseline"], context["features"])
        self.assertEqual(live["cycle"], replay_inputs["cycle"])
        originals = {row["pr"]: row for row, _, _ in examples if "variant" not in row}
        self.assertEqual(len(originals), 26)
        labels = {(row["pr"], row.get("variant")): replay.labels(row) for row, _, _ in examples}
        self.assertIs(labels[973, None]["cycle"], True)
        self.assertIs(labels[966, None]["cycle"], False)
        self.assertIsNone(labels[1049, None]["cycle"])
        self.assertIs(labels[1123, None]["visibility"], False)
        self.assertIsNone(labels[1123, None]["change"])
        self.assertIs(labels[1044, None]["visibility"], False)
        self.assertIs(labels[1044, None]["defect"], True)
        for number, group in ((966, "Fixed"), (1078, "Added")):
            self.assertIs(labels[number, None][group], True)
            self.assertIs(labels[number, "edited"][group], False)
        for row, _, questions in examples:
            self.assertEqual(row["split"], originals[row.get("root", row["pr"])]["split"])
            self.assertLessEqual(questions.keys(), replay.labels(row).keys())
            if row.get("variant") == "misfiled":
                self.assertTrue(replay.labels(row)["new"])
                self.assertTrue(replay.labels(row)["Changed"])

    def test_controls_cover_new_capabilities_and_ambiguous_headlines(self):
        from importlib import import_module
        replay = import_module("evaluate-release")
        data = json.loads((ROOT / "build/ci/release-controls.json").read_text(encoding="utf-8"))
        cases = data["capabilities"]
        self.assertEqual(len(cases), 22)
        self.assertEqual(len({row["pr"] for row in cases}), 22)
        self.assertEqual(sum(row["new"] for row in cases), 8)
        for row in cases:
            self.assertTrue(row["title"].startswith("change: "))
            self.assertLessEqual(len(row["body"]), 1400)
        self.assertEqual(len(set(data["headlines"])), 20)
        agent = Mock()
        agent.predict_long.side_effect = low_confidence_then_yes
        agent.predict.return_value = {"answers": {"instruction": {"noul": .75}},
                                      "usage": {"truncated": False}}
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            replay.controls(agent)
        self.assertIn("control 499 True abstain new", output.getvalue())
        self.assertIn("control headline problem Record playback", output.getvalue())

    def test_experiment_dependencies_follow_default_check(self):
        from importlib import import_module
        snapshot = import_module("advisory-snapshot")
        workflow = (ROOT / ".github/workflows/release-note-check.yml").read_text(encoding="utf-8")
        default, extra = workflow.split("      - name: Fetch trusted history for the experiment")
        self.assertIn('release-note-check.py "$RUNNER_TEMP/release-note-pr.json"', default)
        self.assertNotIn("RELEASE_NOTE_EXPERIMENT", default)
        self.assertEqual(extra.count("if: vars.RELEASE_NOTE_EXPERIMENT == 'true'"), 3)
        self.assertIn("release-note-check.py --experiment", extra)
        data = {"pr": {"commits": 1, "head": {"sha": "abc"}, "number": 42}, "commits": [],
                "settings": {"allow_squash_merge": True, "squash_merge_commit_title": "PR_TITLE"}}
        current = {"squashMergeAllowed": True, "squashMergeCommitTitle": "PR_TITLE",
                   "squashMergeCommitMessage": "COMMIT_MESSAGES"}
        with patch.object(snapshot.subprocess, "check_output") as get:
            get.side_effect = subprocess.CalledProcessError(1, "gh")
            with self.assertRaises(subprocess.CalledProcessError):
                snapshot.complete_snapshot(data, "example/repo")
            get.assert_called_once_with(["gh", "api", "repos/example/repo/pulls/42/commits?per_page=2"])
            get.side_effect = ['[{"sha":"different"}]']
            with self.assertRaisesRegex(ValueError, "head"):
                snapshot.complete_snapshot(data, "example/repo")
            get.side_effect = ['[{"sha":"abc"}]', json.dumps({"data": {"repository": current}})]
            snapshot.complete_snapshot(data, "example/repo")
            self.assertEqual(data["settings"]["squash_merge_commit_message"], "COMMIT_MESSAGES")
            self.assertEqual(data["commits"], [{"sha": "abc"}])
            current["squashMergeAllowed"] = False
            get.side_effect = [json.dumps({"data": {"repository": current}})]
            with self.assertRaisesRegex(ValueError, "settings"):
                snapshot.complete_snapshot(data, "example/repo")

    def test_snapshot(self):
        from importlib import import_module
        snapshot = import_module("advisory-snapshot")
        title = "feat: recording"
        data = {"pr": {"commits": 1, "title": title, "body": "", "base": {"sha": "base"},
                       "head": {"repo": {"full_name": "repo"}}, "user": {"id": 1}},
                "settings": {"allow_squash_merge": True, "squash_merge_commit_title": "PR_TITLE",
                             "squash_merge_commit_message": "COMMIT_MESSAGES"},
                "commits": [{"commit": {"message": title + "\n\nRefs: #1\nRelease-with: #2"}}]}
        with (patch.object(snapshot.notes, "published_baseline", return_value="v1"),
              patch.object(snapshot.notes, "tag_commit", return_value="tag"),
              patch.object(snapshot.notes, "git", return_value="feat: video (#2)") as log):
            self.assertEqual(snapshot.prepare(data, "repo")["linked"], ["feat: video (#2)"])
            log.assert_called_once_with("log", "--reverse", "--format=%s", "tag..base")
            log.return_value = ""
            with self.assertRaises(ValueError):
                snapshot.prepare(data, "repo")
            title = "change(themes): update two themes"
            data["pr"]["title"] = data["commits"][0]["commit"]["message"] = title
            with self.assertRaisesRegex(ValueError, "issue footer"):
                snapshot.prepare(data, "repo")
            data["pr"]["user"]["id"] = snapshot.APP
            self.assertEqual(snapshot.prepare(data, "repo")["message"], title)
            with self.assertRaisesRegex(ValueError, "issue footer"):
                snapshot.prepare(data, "other")
            data["pr"]["commits"] = 2
            self.assertIsNone(snapshot.prepare(data, "repo"))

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


    def test_default_cli_never_asks_for_a_second_opinion(self):
        pr = {"title": "change: command display", "body": "full description " * 300,
              "number": 499, "head": {"sha": "a" * 40}, "updated_at": "today"}
        data = {"pr": pr, "commits": [],
                "settings": {"allow_squash_merge": True, "squash_merge_commit_title": "PR_TITLE"}}
        laya = Mock()
        agent = laya.Agent.return_value
        agent.predict_long.side_effect = low_confidence_then_yes
        output = io.StringIO()
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "metadata.json"
            path.write_text(json.dumps(data))
            with (patch.object(sys, "argv", ["check", str(path)]),
                  patch.dict(sys.modules, {"laya": laya}),
                  patch.object(check, "section", return_value="Changed"),
                  contextlib.redirect_stdout(output)):
                check.main()
        agent.predict_long.assert_called_once_with(pr["title"] + "\n\n" + pr["body"], check.QUESTIONS)
        agent.predict.assert_not_called()
        self.assertIn("Laya classification: abstain", output.getvalue())
        self.assertNotIn("::warning::", output.getvalue())

    def test_experiment_never_annotates_and_surfaces_failure(self):
        title = "change: ##[warning] export 100% SVG"
        metadata = {
            "pr": {"title": title, "body": "Description", "number": 878,
                   "head": {"sha": "a" * 40}, "base": {"sha": "b" * 40}, "updated_at": "today"},
            "settings": {"allow_squash_merge": True, "squash_merge_commit_title": "PR_TITLE"},
            "commits": [],
            "context": {"baseline": "v1", "message": title, "linked": [], "features": []},
        }
        laya = Mock()
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "metadata.json"
            with (patch.object(sys, "argv", ["check", "--experiment", str(path)]),
                  patch.dict(sys.modules, {"laya": laya}),
                  patch.object(check, "section", return_value="Changed") as section):
                for timestamp in ("today", "tomorrow"):
                    metadata["pr"]["updated_at"] = timestamp
                    path.write_text(json.dumps(metadata))
                    output = io.StringIO()
                    with (patch.object(check, "experiment", return_value="problem"),
                          contextlib.redirect_stdout(output)):
                        check.main()
                    self.assertNotIn("::warning::", output.getvalue())
                    self.assertNotIn("##[", output.getvalue())
                    self.assertIn("%23%23[warning]", output.getvalue())
                    for key in ("visibility", "new", "detail", "Changed"):
                        self.assertIn("Evaluation only: " + check.ADVICE[key].advice, output.getvalue())
                    self.assertIn("100%25 SVG (#878) at " + "a" * 40, output.getvalue())
                    self.assertIn(f"PR updated {timestamp}", output.getvalue())
                section.return_value = "Fixed"
                metadata["pr"]["title"] = metadata["context"]["message"] = "fix: missing output"
                path.write_text(json.dumps(metadata))
                output = io.StringIO()
                with patch.object(check, "experiment", return_value="problem"), contextlib.redirect_stdout(output):
                    check.main()
                self.assertNotIn("::warning::", output.getvalue())
                self.assertIn("Evaluation only: " + check.ADVICE["new"].advice, output.getvalue())
                laya.Agent.side_effect = RuntimeError("model unavailable")
                with self.assertRaisesRegex(RuntimeError, "model unavailable"):
                    check.main()


if __name__ == "__main__":
    unittest.main()
