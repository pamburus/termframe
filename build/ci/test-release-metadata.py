# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Exercise the release metadata checker."""

from importlib import import_module
import json
import os
import subprocess
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.parse import parse_qs, urlsplit

from releasemetadata import parse, predict, subject

checker = import_module("check-release")
SETTINGS = dict(squashMergeAllowed=True, squashMergeCommitTitle="PR_TITLE", squashMergeCommitMessage="COMMIT_MESSAGES")
TITLE = "fix(cli): duplicate rows"
BASE = "v1.2.3"
ASSESS = """## Regression assessment

- Previous release: v1.2.3
- Reproduces on previous release: no
- Introducing PR: #10
- Evidence: --help lacks --cast on v1.2.3. On #10, --cast duplicates rows.
"""
MESSAGE = TITLE + "\n\nRegressed-by: #10\nRefs: #42"
PR = dict(title=TITLE, body=ASSESS, number=50, commits=1, user=dict(id=1, login="alice"),
          head=dict(sha="head", repo=dict(full_name="fork/project"), ref="branch"), base=dict(ref="main"))


class MetadataTests(unittest.TestCase):
    def test_audit_tip_peels_annotated_tags(self):
        with tempfile.TemporaryDirectory() as repo:
            # Keep hook-supplied index and repository paths out of the fixture.
            env = dict(PATH=os.environ["PATH"], HOME=repo, GIT_CONFIG_NOSYSTEM="1")

            def git(*args):
                return subprocess.check_output(["git", *args], cwd=repo, env=env, encoding="utf-8")

            git("init", "-q")
            git("config", "user.name", "Fixture")
            git("config", "user.email", "fixture@example.invalid")
            git("commit", "-q", "--allow-empty", "-m", "initial")
            git("tag", "lightweight")
            git("tag", "-a", "annotated", "-m", "release")
            commit = git("rev-parse", "HEAD").strip()
            self.assertNotEqual(git("rev-parse", "annotated").strip(), commit)
            with patch.object(checker, "git", git):
                for tip in ("HEAD", commit, "lightweight", "annotated"):
                    self.assertEqual(checker.audit_tip(tip), commit)

    @patch.object(checker.subprocess, "check_output")
    def test_paging(self, output):
        output.return_value = '[[], [{"actor":{"id":234988995}, "before":"base", "after":"tip"}]]'
        self.assertTrue(checker.pushed("main", checker.APP, "tip", "base"))
        self.assertEqual(output.call_args.args[0][:4], ["gh", "api", "--paginate", "--slurp"])
        output.return_value = '[{"workflow_runs":[]},{"workflow_runs":[{"id":2}]}]'
        self.assertEqual(list(checker.pages("runs", collection="workflow_runs")), [{"id": 2}])

    @patch.object(checker, "pages")
    def test_shared_status(self, pages):
        good = {"number": 1, "head": {"sha": "same"}}
        bad = {"number": 2, "head": {"sha": "same"}}
        for order in ([good, bad], [bad, good]):
            pages.return_value = order
            for number in (1, 2):
                with self.assertRaisesRegex(ValueError, "sharing head"):
                    checker.unique_head("same", number)
        pages.return_value = [good]
        checker.unique_head("same", 1)
        with self.assertRaises(ValueError):
            checker.unique_head("same", 2)

    @patch.dict(checker.os.environ, GITHUB_REF_NAME="main", VERSION="1.2.4")
    @patch.object(checker.notes, "published_baseline", return_value="v1.2.2")
    @patch.object(checker.notes, "history")
    @patch.object(checker.notes, "tag_commit", return_value="tag")
    @patch.object(checker.notes, "rollout", return_value="rollout")
    @patch.object(checker, "ancestor")
    @patch.object(checker, "pushed")
    @patch.object(checker, "parents", return_value=["tag", "ordinary"])
    @patch.object(checker, "check")
    @patch.object(checker, "pages", return_value=[dict(id=1, head_sha="source")])
    @patch.object(checker, "api")
    def test_next_release(self, api, runs, check, parents, pushed, ancestor, git, tag, history, published):
        ancestor.side_effect = lambda a, b: a in ("rollout", "source") or a == b or (a, b) == ("tag", "sync")
        target = checker.target_branch("release/1.x")
        pr = dict(PR, title="chore(release): merge v1.2.3 into release/1.x", base=dict(ref="release/1.x"),
                  user=dict(id=checker.APP),
                  head=dict(sha="sync", repo=dict(full_name=checker.REPO), ref="release-merge/v1.2.3"),
                  merged_at="today", merge_commit_sha="outer")
        responses = {"commits": [pr], "pulls": dict(merged=True, merge_commit_sha="ordinary"),
                     "releases": dict(tag_name=BASE, published_at="today", draft=False, author=dict(id=checker.APP))}
        api.side_effect = lambda path: responses[path.split("/")[0]]
        previous = "v1.2.2"
        responses["pulls"].update(PR, body=ASSESS.replace(BASE, previous))
        def assess(pr, parent, baseline, landed):
            return predict(pr, [MESSAGE], SETTINGS, baseline, False)
        check.side_effect = assess
        ordinary = (["source"], MESSAGE.replace(TITLE, TITLE + " (#50)"))
        history.return_value = {"outer": (["ordinary", "tag"], "direct"), "ordinary": ordinary}
        checker.audit("outer", BASE, None, target)
        check.assert_called_once_with(responses["pulls"], "source", previous, ordinary[1])
        published.assert_called_once_with(checker.REPO, "source")
        history.return_value = {"outer": (["ordinary", "sync"], "recovery"),
                                "sync": (["tag", "ordinary"], "sync"), "ordinary": ordinary}
        check.reset_mock()
        staged = Mock()
        standalone = "## Fixed\n\n- Duplicate rows by @bob in #50"
        staged.read_text.return_value = standalone
        commit = dict(id="ordinary", group="<!-- 2 -->Fixed", message="duplicate rows", scope=None)
        repair = checker.notes.Entry(commit, "50", "ordinary", "bob", True, ("10",), 1, "fix", None, None, ())
        with (patch.object(checker.subprocess, "check_output", return_value="[{}]"),
              patch.object(checker.notes, "entries", return_value=[repair]),
              patch.object(checker.notes, "render", return_value=standalone)):
            checker.audit("outer", BASE, staged, target)
        check.assert_called_once()
        with self.assertRaisesRegex(ValueError, "fold"):
            checker.verify_render([repair], standalone, {"50": parse(MESSAGE)})
        history.return_value["extra"] = (["ordinary", "unrelated"], "merge")
        with self.assertRaisesRegex(ValueError, "unexpected merge"):
            checker.audit("outer", BASE, None, target)

    @patch.dict(checker.os.environ, VERSION="1.2.4")
    @patch.object(checker.notes, "history", return_value={})
    @patch.object(checker.notes, "tag_commit", return_value="tag")
    @patch.object(checker.notes, "rollout", return_value="rollout")
    @patch.object(checker.subprocess, "check_output", return_value="[{}]")
    @patch.object(checker.notes, "entries", return_value=[])
    @patch.object(checker.notes, "render", return_value="current")
    def test_staged(self, *_):
        staged = Mock()
        staged.read_text.return_value = "current\n"
        checker.audit("tip", BASE, staged, "main")
        for changed in ("old", "    current\n", "current  \n", "current\n\n"):
            staged.read_text.return_value = changed
            with self.assertRaisesRegex(ValueError, "staged notes"):
                checker.audit("tip", BASE, staged, "main")

    @patch.dict(checker.os.environ, clear=True)
    @patch.object(checker, "git", return_value="release/1.x\n")
    def test_audit_target(self, git):
        self.assertEqual(checker.target_branch(None), "release/1.x")
        git.return_value = ""
        with self.assertRaisesRegex(ValueError, "--target"):
            checker.target_branch(None)
        self.assertEqual(checker.target_branch("release/2.x"), "release/2.x")
        checker.os.environ["GITHUB_REF_NAME"] = "main"
        self.assertEqual(checker.target_branch(None), "main")

    def test_squash_associations(self):
        feature = "feat: more playback\n\nRelease-with: #10\nRefs: #42"
        for message in (MESSAGE, feature):
            source = parse(message)
            for separator in ("\n", "\n\n", "\n\n---------\n\n"):
                raw = message.replace("\n", " (#50)\n", 1) + separator + "Co-authored-by: Alice <a@example.org>"
                context = {"commits": [dict(id="tip", github=dict(username="bob"), group="Added", message="playback", scope=None)]}
                with patch.object(checker.notes, "history", return_value={"tip": (["base"], raw)}):
                    item, = checker.notes.entries(context, "base..tip", "tip")
                self.assertEqual((item.causes, item.target), (source.causes, source.target))
                item.causes = ()
                item.target = None
                with self.assertRaisesRegex(ValueError, "rendered associations"):
                    checker.verify_render([item], "", {"50": source})

    def test_rendered_migration(self):
        title = "feat!: new layout"
        credit = "\n\nCo-authored-by: Alice <a@example.org>"
        rule = "\n\n---------"
        commit = dict(id="tip", github=dict(username="alice"), group="Added", message="new layout", scope=None)
        context = {"commits": [commit]}
        for authored in ("", rule):
            source = title + "\n\n\nRefs: #42\nBREAKING CHANGE: Use --new" + authored
            expected = {"50": parse(source)}
            for extra in ("", rule):
                raw = source.replace(title + "\n", title + " (#50)") + extra + credit
                replies = [dict(merged=True, merge_commit_sha="tip", commits=1), [dict(commit=dict(message=source))]]
                def generate():
                    item, = checker.notes.entries(context, "base..tip", "tip", repo=checker.REPO)
                    return item

                with (patch.object(checker.notes, "history", return_value={"tip": (["base"], raw)}),
                      patch.object(checker.notes, "git", return_value="rollout") as git,
                      patch.object(checker.subprocess, "run", return_value=Mock(returncode=0)),
                      patch.object(checker.subprocess, "check_output") as lookup):
                    git.return_value = ""
                    historical = generate()
                    lookup.assert_not_called()
                    git.return_value = "rollout"
                    if extra:
                        lookup.side_effect = subprocess.CalledProcessError(1, "gh")
                        with self.assertRaises(subprocess.CalledProcessError):
                            generate()
                        for change in (dict(merged=False), dict(commits=2), dict(merge_commit_sha="other")):
                            lookup.side_effect = [json.dumps(replies[0] | change), json.dumps(replies[1])]
                            self.assertEqual(generate().migrations, historical.migrations)
                    lookup.side_effect = list(map(json.dumps, replies))
                    item = generate()
                self.assertEqual(historical.migrations, ("Use --new" + authored + extra,))
                markdown = "## Added\n\n- New layout by @alice in #50\n\n  Use --new"
                if authored:
                    markdown += "\n\n  ---------"
                checker.verify_render([item], markdown, expected)
                if extra:
                    with self.assertRaisesRegex(ValueError, "rendered migration"):
                        checker.verify_render([historical], markdown, expected)

    def test_rendered_repair(self):
        def entry(number, author, causes):
            commit = dict(id=number, group="<!-- 0 -->Added", message="playback", scope=None)
            return checker.notes.Entry(commit, number, number, author, bool(causes), causes, int(number),
                                       "fix" if causes else "feat", None, None, ())

        items = [entry("10", "alice", ()), entry("50", "bob", ("10",))]
        markdown = "## Added\n\n- Playback by @alice and @bob in #10, #50"
        checker.verify_render(items, markdown, {"10": parse("feat: playback\n\nRefs: #1"), "50": parse(MESSAGE)})
        for bad in (markdown.replace("Added", "Fixed"), markdown.replace(", #50", ""),
                    markdown.replace("@bob", "@bobby"), markdown.replace("@bob", "")):
            with self.assertRaisesRegex(ValueError, "credits"):
                checker.verify_render(items, bad, {"50": parse(MESSAGE)})
        items[1].author = ""
        with self.assertRaisesRegex(ValueError, "attribution"):
            checker.verify_render(items, markdown, {"50": parse(MESSAGE)})

    @patch.object(checker, "api")
    def test_preview_credits(self, api):
        commits = [dict(id="feature", author=dict(name="Alice Smith"), github={}), dict(id="sync", github={"username": None}),
                   dict(id="fix", github={})]
        api.side_effect = [[dict(sha="other")] * 100, [dict(sha="sync", author=None, parents=[{}, {}]),
                           dict(sha="feature", author=dict(login="alice"), parents=[{}])]]
        checker.credit_preview(commits, "base", "fix", "bob")
        queries = [parse_qs(urlsplit(call.args[0]).query) for call in api.call_args_list]
        self.assertEqual(queries, [dict(sha=["base"], per_page=["100"], page=[page]) for page in ("1", "2")])
        self.assertEqual([c["github"]["username"] for c in commits], ["alice", None, "bob"])
        api.side_effect = [[dict(sha="feature", author=None, parents=[{}])]]
        checker.credit_preview([commits[0], commits[-1]], "base", "fix", "bob")
        self.assertIsNone(commits[0]["github"]["username"])
        with self.assertRaisesRegex(ValueError, "preview author"):
            checker.credit_preview(commits, "base", "fix", None)

    @patch.object(checker, "git")
    def test_new_release_tag(self, git):
        old = "aaa\trefs/tags/v1.0.0\n"
        git.side_effect = [old, old]
        checker.check_tags("v1.0.0")
        newer = old + "bbb\trefs/tags/v1.1.0\n"
        git.side_effect = [old, newer]
        checker.check_tags("v1.0.0")  # unrelated local tag
        for required in (("v1.1.0",), ("v1.0.0", "v1.1.0")):
            git.side_effect = [old, newer]
            with self.assertRaisesRegex(ValueError, "still on origin"):
                checker.check_tags(*required)
        git.side_effect = [newer, newer]
        checker.check_tags("v1.0.0", "v1.1.0")
        for remote in (old + "bbb\trefs/tags/v1.1.0\n", old.replace("aaa", "bbb"), ""):
            git.side_effect = [remote, old]
            with self.assertRaisesRegex(ValueError, "release tags"):
                checker.check_tags("v1.0.0")

    def test_titles(self):
        subject("feat: " + "a" * 63)
        subject('fix: --option="!" in v1.2.3')
        for title in ("feat: " + "a" * 64, "fix: ", "fix(): test", "fix: a.", "typo: rows", "fix: a\nb",
                      "fix: rows by @alice", "fix: rows (#1)", "chore(release): bump version"):
            with self.subTest(title=title), self.assertRaises(ValueError):
                subject(title)

    def test_details(self):
        raw = """change(cli)!: rename flag

Release notes:
Run this example.

```
Regressed-by: #100
End release notes
```
End release notes

BREAKING CHANGE: Replace --old with --new
Refs: #1"""
        self.assertEqual(parse(raw).migration, ("Replace --old with --new",))
        for bad in (raw.replace("!", ""), raw.replace("Release notes:", "Release notes:\nRelease notes:"),
                    raw.replace("End release notes", ""), raw.replace("BREAKING CHANGE:", "Migration:")):
            with self.assertRaises(ValueError):
                parse(bad)

    def test_assessment(self):
        for mode in ("PR_TITLE", "COMMIT_OR_PR_TITLE"):
            predict(PR, [MESSAGE], dict(SETTINGS, squashMergeCommitTitle=mode), BASE, False)
        shipped = ASSESS.replace("no", "yes").replace("- Introducing PR: #10\n", "")
        predict(dict(PR, body=shipped), [TITLE + "\n\nRefs: #42"], SETTINGS, BASE, False)
        for bad in ("", ASSESS * 2, ASSESS.split("- Evidence")[0], ASSESS.replace("#10", "#11"),
                    ASSESS.replace("no", "yes"), ASSESS + "\nRegressed-by: #10"):
            with self.assertRaises(ValueError):
                predict(dict(PR, body=bad), [MESSAGE], SETTINGS, BASE, False)
        with self.assertRaisesRegex(ValueError, "v2.0.0"):
            predict(PR, [MESSAGE], SETTINGS, "v2.0.0", False)
        for bad in ("Regressed-by: #10\nRegressed-by: #10", "Regressed-by: 10", "Regression: #10",
                    "Regressed-by: #0", "regressed-by: #10"):
            with self.assertRaises(ValueError):
                predict(PR, [MESSAGE.replace("Regressed-by: #10", bad)], SETTINGS, BASE, False)

    def test_defaults(self):
        for mode in ("PR_BODY", "BLANK", "UNKNOWN"):
            with self.assertRaises(ValueError):
                predict(PR, [MESSAGE], dict(SETTINGS, squashMergeCommitMessage=mode), BASE, False)
        with self.assertRaises(ValueError):
            predict(PR, [MESSAGE], {}, BASE, False)
        with self.assertRaises(ValueError):
            predict(dict(PR, title="fix: something else"), [MESSAGE], SETTINGS, BASE, False)
        bot = "build(deps): update crates"
        predict(dict(title=bot, body=""), [bot], dict(SETTINGS, squashMergeCommitMessage="BLANK"), BASE, True)
        with self.assertRaises(ValueError):
            parse(bot)

    @patch.object(checker, "settings", return_value=SETTINGS)
    @patch.object(checker, "validate_links")
    @patch.object(checker, "api")
    def test_landing(self, api, *_):
        api.return_value = [dict(sha="head", parents=[{}], commit=dict(message=MESSAGE))]
        landed = MESSAGE.replace(TITLE, TITLE + " (#50)")
        self.assertEqual(checker.check(PR, "base", BASE, landed), parse(MESSAGE))
        api.return_value[0]["commit"]["author"] = dict(name="Alice", email="a@example.org")
        credit = "\n\nCo-authored-by: Alice <a@example.org>"
        checker.check(PR, "base", BASE, landed + credit)
        for bad in (credit.replace("Alice", "Bob"), credit.replace("a@", "b@"), credit + credit[1:]):
            with self.assertRaisesRegex(ValueError, "credit"):
                checker.check(PR, "base", BASE, landed + bad)
        for bad in (landed.split("\n")[0], landed.replace("#10", "#12")):
            with self.assertRaisesRegex(ValueError, "landed message"):
                checker.check(PR, "base", BASE, bad)
        title = "feat!: new layout"
        pr = dict(PR, title=title, body="")
        authored = title + "\n\nRefs: #42\nBREAKING CHANGE: Use --new\n\n---------"
        api.return_value[0]["commit"]["message"] = authored
        squash = authored.replace(title, title + " (#50)")
        self.assertEqual(checker.notes.release_trailers(squash + credit)[1], ("Use --new\n\n---------",))
        for suffix in (credit, "\n\n---------" + credit):
            self.assertEqual(checker.check(pr, "base", BASE, squash + suffix), parse(authored))
        with self.assertRaisesRegex(ValueError, "landed message"):
            checker.check(pr, "base", BASE, squash.removesuffix("\n\n---------") + credit)
        api.return_value[0]["sha"] = "stale"
        with self.assertRaisesRegex(ValueError, "head"):
            checker.check(PR, "base", BASE)
        with self.assertRaisesRegex(ValueError, "count"):
            checker.check(dict(PR, commits=2, user=dict(id=checker.RENOVATE)), "base", BASE)

    @patch.object(checker, "api")
    @patch.object(checker.notes, "tag_commit", return_value="tag")
    @patch.object(checker, "ancestor")
    @patch.object(checker, "git", return_value="feat: playback (#10)")
    def test_history(self, git, ancestor, tag, api):
        api.side_effect = lambda path: {} if path.startswith("issues") else dict(merged=True, merge_commit_sha="cause")
        ancestor.side_effect = lambda sha, tip: tip == "base"
        checker.validate_links(parse(MESSAGE), 50, "base", BASE)
        for tip in ("tag", "other"):
            ancestor.side_effect = lambda sha, target: target in ("base", "tag") if tip == "tag" else False
            with self.assertRaises(ValueError):
                checker.validate_links(parse(MESSAGE), 50, "base", BASE)
        ancestor.side_effect = lambda sha, tip: tip == "base"
        with self.assertRaises(ValueError):
            checker.validate_links(parse(MESSAGE), 10, "base", BASE)
        git.return_value += "\n\nRelease-with: #50"
        with self.assertRaises(ValueError):
            checker.validate_links(parse("feat: extension\n\nRelease-with: #10\nRefs: #42"), 50, "base", BASE)

    @patch.object(checker, "api")
    @patch.object(checker.notes, "tag_commit", return_value="tag")
    @patch.object(checker, "ancestor", return_value=True)
    @patch.object(checker, "pushed", return_value=True)
    @patch.object(checker, "parents")
    @patch.object(checker, "pages", return_value=[dict(id=1, head_sha="a")])
    def test_merge_back(self, runs, parents, pushed, ancestor, tag, api):
        api.side_effect = lambda path: (dict(tag_name=BASE, published_at="today", draft=False, author=dict(id=checker.APP))
                                        if path.startswith("releases") else dict(workflow_runs=[dict(id=1, head_sha="a")]))
        pr = dict(PR, title="chore(release): merge v1.2.3 into main", user=dict(id=checker.APP),
                  head=dict(sha="tag", repo=dict(full_name=checker.REPO), ref="release-merge/v1.2.3"))
        checker.check(pr, "base", BASE)
        pr["head"]["sha"] = "merge"
        parents.return_value = ["tag", "base"]
        checker.check(pr, "base", BASE)
        for pair in (["tag"], ["tag", "base", "other"]):
            parents.return_value = pair
            with self.assertRaises(ValueError):
                checker.check(pr, "base", BASE)
        parents.return_value = ["tag", "base"]
        ancestor.side_effect = lambda sha, target: sha != "base"
        with self.assertRaisesRegex(ValueError, "merge-back"):
            checker.check(pr, "base", BASE)
        ancestor.side_effect = None
        pushed.side_effect = lambda branch, *_: not branch.startswith("release-prep-")
        with self.assertRaisesRegex(ValueError, "release run"):
            checker.check(pr, "base", BASE)
        pushed.side_effect = None
        pushed.return_value = False
        with self.assertRaises(ValueError):
            checker.check(pr, "base", BASE)

    @patch.object(checker, "parents", side_effect=lambda sha: ["first" if sha == "head" else "base"])
    @patch.object(checker, "pushed", return_value=True)
    @patch.object(checker.subprocess, "check_output", return_value="1.2.4-alpha.1")
    @patch.object(checker, "git")
    def test_bump(self, git, bump, pushed, parents):
        def output(command, *args):
            if command == "diff":
                return "Cargo.lock\nCargo.toml\n"
            if command == "ls-tree":
                return "100644 blob id"
            version = "1.2.4-alpha.1" if args[0].startswith("head:") else "1.2.3"
            return f'[package]\nname = "termframe"\nversion = "{version}"\n'

        args = ("renovate/cargo-patch-demo", "base", "first", "head")
        git.side_effect = output
        checker.verify_bump(*args)
        git.side_effect = lambda *a: output(*a) + ("extra" if a[-1] == "head:Cargo.lock" else "")
        with self.assertRaises(ValueError):
            checker.verify_bump(*args)
        git.side_effect = output
        pushed.side_effect = lambda branch, actor, *_: actor != checker.RENOVATE
        with self.assertRaisesRegex(ValueError, "Renovate ancestry"):
            checker.verify_bump(*args)
        pushed.side_effect = None
        pushed.return_value = False
        with self.assertRaises(ValueError):
            checker.verify_bump(*args)
        pushed.return_value = True
        parents.side_effect = lambda sha: ["other"]
        with self.assertRaises(ValueError):
            checker.verify_bump(*args)


if __name__ == "__main__":
    unittest.main()
