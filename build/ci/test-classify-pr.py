# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Exercise classification against real Git history and NUL-delimited paths."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

CLASSIFIER = Path(__file__).resolve().with_name("classify-pr.py")
DOCS = ["documentation"]
OLD = "a" * 40
NEW = "b" * 40
CI = ".github/workflows/ci.yml"
SHARED = ".github/actions/shared/action.yaml"
NESTED = ".github/actions/nested/action.yml"
REUSE = ".github/workflows/reusable.yml"
WORKFLOW = f"""jobs:
  test:
    steps:
      - uses: 'actions/cache@{OLD}' # v1
  release-dry-run:
    steps:
      - uses: ./.github/actions/shared
  cross-build:
    uses: ./.github/workflows/reusable.yml
"""
COMPOSITE = """runs:
  using: composite
  steps:
    - uses: ./.github/actions/nested
"""
NESTED_COMPOSITE = f"""runs:
  using: composite
  steps:
    - uses: actions/setup-python@{OLD} # v1
"""
REUSABLE = """jobs:
  build:
    steps:
      - uses: ./.github/actions/shared
"""


class Classification(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.repo = Path(directory.name)
        self.git("init", "-q")
        self.git("config", "user.name", "CI fixture")
        self.git("config", "user.email", "ci@example.invalid")
        self.write("README.md", "docs")
        self.write("assets/data.txt", "data")
        self.base = self.commit()

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.repo, text=True).strip()

    def write(self, path, contents="changed"):
        target = self.repo / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(contents, encoding="utf-8")

    def commit(self):
        self.git("add", "-A")
        self.git("-c", "commit.gpgsign=false", "commit", "-qm", "fixture")
        return self.git("rev-parse", "HEAD")

    def classify(self, head, base=None, pin_jobs=None, merge=None):
        args = [base or self.base, head, *([merge] if merge else [])]
        output = subprocess.check_output(
            ["uv", "run", "--script", CLASSIFIER, *args],
            cwd=self.repo, text=True, stderr=subprocess.PIPE,
        )
        if not output:
            return None
        outputs = dict(line.split("=", 1) for line in output.splitlines())
        self.assertEqual(
            json.loads(outputs.get("pin_jobs", "null")),
            pin_jobs,
        )
        return json.loads(outputs["kinds"])

    def test_inherited_git_paths_do_not_redirect_fixture_writes(self):
        git = self.repo / ".git"
        files = [git / "index", git / "config", git / "HEAD"]
        before = [path.read_bytes() for path in files]
        env = dict(os.environ, GIT_DIR=str(git), GIT_WORK_TREE=str(self.repo), GIT_INDEX_FILE=str(git / "index"))
        subprocess.run([sys.executable, __file__, "Classification.test_docs_and_deletion"], env=env, check=True)
        self.assertEqual(before, [path.read_bytes() for path in files])
        self.assertEqual(self.git("rev-parse", "HEAD"), self.base)

    def test_docs_and_deletion(self):
        self.write("README.md")
        self.assertEqual(self.classify(self.commit()), DOCS)
        (self.repo / "README.md").unlink()
        self.assertEqual(self.classify(self.commit()), DOCS)

    def test_contributor_guides(self):
        for guide in sorted((CLASSIFIER.parents[2] / "doc/guidelines").glob("*.md")):
            self.write(f"doc/guidelines/{guide.name}")
        self.assertEqual(self.classify(self.commit()), DOCS)

    def test_shared_inputs_and_mixed_diff(self):
        for path, kind in (
            ("src/lib.rs", "rust"),
            ("crates/support/data.bin", "rust"),
            ("tools/tasks/src/main.rs", "build-tooling"),
            ("tools/tasks/Cargo.toml", "cargo"),
            (".github/workflows/ci.yml", "workflows"),
            (".github/actions/setup/action.yml", "actions"),
            ("Cargo.toml", "cargo"),
            ("Cargo.lock", "cargo"),
            ("rust-toolchain.toml", "cargo"),
            ("schema/json/config.schema.json", "schemas"),
            ("assets/embedded.txt", "assets"),
            ("templates/example.html", "templates"),
            ("tests/integration/cli.rs", "tests"),
            ("doc/help-dark.svg", "assets"),
            ("README.md other" if os.name == "nt" else "README.md\nother", "other"),
        ):
            with self.subTest(path=path):
                self.git("reset", "--hard", self.base)
                self.write("README.md")
                self.write(path)
                self.assertEqual(self.classify(self.commit()), sorted(["documentation", kind]))

    def test_nix_and_docs(self):
        self.write("README.md")
        self.write("flake.nix")
        self.assertEqual(self.classify(self.commit()), ["documentation", "nix"])

    def test_metadata(self):
        for name in ("check-release.py", "releasemetadata.py", "test-release-metadata.py", "test-release-gate.sh"):
            self.write("build/ci/" + name)
            self.assertEqual(self.classify(self.commit()), ["release-and-security-tooling"])

    def test_python_tooling(self):
        self.write("build/ci/release-notes.py")
        self.write("build/ci/test-release-replay.py")
        self.write("build/ci/test-release-regressions.py")
        self.write("build/ci/advisory-snapshot.py")
        self.write("build/ci/evaluate-release.py")
        self.write("build/ci/release-controls.json")
        self.write("build/ci/release-examples.jsonl")
        self.write("build/ci/releaseadvice.py")
        self.write("build/ci/release-note-check.py")
        self.assertEqual(self.classify(self.commit()), ["release-and-security-tooling"])

    def test_rename_out_of_and_into_docs(self):
        for old, new in (("README.md", "assets/manual.txt"), ("assets/data.txt", "CONTRIBUTING.md")):
            with self.subTest(old=old, new=new):
                self.git("reset", "--hard", self.base)
                self.git("mv", old, new)
                self.assertEqual(self.classify(self.commit()), ["assets", "documentation"])

    def test_compares_from_merge_base(self):
        self.write("README.md")
        head = self.commit()
        self.git("checkout", "--detach", self.base)
        self.write("src/lib.rs")
        self.assertEqual(self.classify(head, base=self.commit()), DOCS)

    def test_fork_merge_checkout(self):
        # Model a fork publishing a head that exists in the base repository
        # only as a parent of the synthetic PR merge commit.
        self.write("README.md")
        head = self.commit()
        self.git("checkout", "--detach", self.base)
        self.write("src/lib.rs")
        base = self.commit()
        self.git("-c", "commit.gpgsign=false", "merge", "--no-ff", "--no-edit", head)
        merge = self.git("rev-parse", "HEAD")
        self.assertEqual(self.classify(head, base), DOCS)
        self.assertEqual(self.classify(merge, self.base), ["documentation", "rust"])

    def setup_workflows(self):
        for path, source in ((CI, WORKFLOW), (SHARED, COMPOSITE),
                             (NESTED, NESTED_COMPOSITE), (REUSE, REUSABLE)):
            self.write(path, source)
        self.base = self.commit()

    def test_external_pin_in_ci_job(self):
        self.setup_workflows()
        self.write(CI, WORKFLOW.replace(OLD, NEW).replace("# v1", "# v2.1"))
        self.assertEqual(self.classify(self.commit(), pin_jobs=["test"]), ["action-pins"])

    def test_nested_action_reports_direct_and_reusable_workflow_callers(self):
        self.setup_workflows()
        self.write(NESTED, NESTED_COMPOSITE.replace(OLD, NEW))
        self.assertEqual(
            self.classify(self.commit(), pin_jobs=["cross-build", "release-dry-run"]),
            ["action-pins"],
        )

    def test_reports_callers_of_all_changed_pins(self):
        self.setup_workflows()
        self.write(CI, WORKFLOW.replace(OLD, NEW))
        self.write(NESTED, NESTED_COMPOSITE.replace(OLD, NEW))
        self.assertEqual(
            self.classify(self.commit(), pin_jobs=["cross-build", "release-dry-run", "test"]),
            ["action-pins"],
        )

    def test_branch_pin_uses_callers_from_the_synthetic_merge(self):
        self.setup_workflows()
        self.write(NESTED, NESTED_COMPOSITE.replace(OLD, NEW))
        head = self.commit()
        self.git("checkout", "--detach", self.base)
        self.write(CI, WORKFLOW + "  test-nix:\n    uses: ./.github/workflows/reusable.yml\n")
        base = self.commit()
        self.git("-c", "commit.gpgsign=false", "merge", "--no-ff", "--no-edit", head)
        merge = self.git("rev-parse", "HEAD")
        self.assertEqual(self.classify(head, base), ["actions"])
        self.assertEqual(self.classify(head, base, merge=head), ["actions"])
        self.assertEqual(
            self.classify(head, base, merge=merge,
                          pin_jobs=["cross-build", "release-dry-run", "test-nix"]),
            ["action-pins"],
        )

    def test_unrelated_workflow_pin_has_no_ci_callers(self):
        self.setup_workflows()
        path = ".github/workflows/unrelated.yml"
        source = f"jobs: {{build: {{steps: [{{uses: actions/cache@{OLD}}}]}}}}\n"
        self.write(path, source)
        self.base = self.commit()
        self.write(path, source.replace(OLD, NEW))
        self.assertEqual(self.classify(self.commit(), pin_jobs=[]), ["action-pins"])

    def test_other_yaml_edits_keep_workflow_kind(self):
        self.setup_workflows()
        for source in (
            WORKFLOW.replace("actions/cache", "actions/checkout").replace(OLD, NEW),
            WORKFLOW.replace(OLD, NEW) + "env: {VERSION: 2}\n",
            WORKFLOW.replace("# v1", "# v2"),
            WORKFLOW.replace(OLD, "v2"),
            WORKFLOW.replace(OLD, NEW) + "jobs: {}\n",
            WORKFLOW.replace(OLD, NEW) + "malformed: [\n",
            WORKFLOW.replace(OLD, NEW).replace("# v1", "# arbitrary comment"),
        ):
            with self.subTest(source=source):
                self.git("reset", "--hard", self.base)
                self.write(CI, source)
                self.assertEqual(self.classify(self.commit()), ["workflows"])

    def test_malformed_ref_cannot_match_the_normalization_slot(self):
        invalid = "@" * 40
        prefix = "jobs:\n  test:\n    steps:\n"
        steps = "      - uses: actions/cache@{}\n      - uses: actions/cache@{}\n"
        self.write(CI, prefix + steps.format(OLD, invalid))
        self.base = self.commit()
        self.write(CI, prefix + steps.format(invalid, NEW))
        self.assertEqual(self.classify(self.commit()), ["workflows"])

    def test_aliased_pin_in_another_field_keeps_workflow_kind(self):
        source = f"env: {{PIN: &pin actions/cache@{OLD}}}\njobs: {{test: {{steps: [{{uses: *pin}}]}}}}\n"
        self.write(CI, source)
        self.base = self.commit()
        self.write(CI, source.replace(OLD, NEW))
        self.assertEqual(self.classify(self.commit()), ["workflows"])

    def test_unresolved_local_call_keeps_action_kind(self):
        self.setup_workflows()
        self.write(SHARED, COMPOSITE.replace("actions/nested", "actions/missing"))
        self.base = self.commit()
        self.write(NESTED, NESTED_COMPOSITE.replace(OLD, NEW))
        self.assertEqual(self.classify(self.commit()), ["actions"])

    def test_mixed_rust_and_pin_keeps_full_kinds(self):
        self.setup_workflows()
        self.write(CI, WORKFLOW.replace(OLD, NEW))
        self.write("Cargo.toml")
        self.assertEqual(self.classify(self.commit()), ["cargo", "workflows"])

    def test_fallback(self):
        self.assertEqual(self.classify(self.base), [])
        self.assertIsNone(self.classify("0" * 40))
        self.assertIsNone(self.classify("not-a-sha"))
        self.write("README.md")
        head = self.commit()
        (self.repo / ".git/shallow").write_text(head + "\n", encoding="ascii")
        self.assertIsNone(self.classify(head))


if __name__ == "__main__":
    # All Git operations, including nested classifier calls, belong to the fixture.
    for key in list(os.environ):
        if key.startswith("GIT_"):
            del os.environ[key]
    unittest.main()
