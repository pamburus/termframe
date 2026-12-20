"""Exercise classification against real Git history and NUL-delimited paths."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

CLASSIFIER = Path(__file__).resolve().with_name("classify-pr.py")
DOCS = ["documentation"]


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

    def classify(self, head, base=None):
        output = subprocess.check_output(
            [sys.executable, CLASSIFIER, base or self.base, head],
            cwd=self.repo, text=True, stderr=subprocess.PIPE,
        )
        if not output:
            return None
        key, value = output.strip().split("=", 1)
        self.assertEqual(key, "kinds")
        return json.loads(value)

    def test_docs_and_deletion(self):
        self.write("README.md")
        self.assertEqual(self.classify(self.commit()), DOCS)
        (self.repo / "README.md").unlink()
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
            ("README.md\nother", "other"),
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

    def test_python_tooling(self):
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

    def test_fallback(self):
        self.assertEqual(self.classify(self.base), [])
        self.assertIsNone(self.classify("0" * 40))
        self.assertIsNone(self.classify("not-a-sha"))
        self.write("README.md")
        head = self.commit()
        (self.repo / ".git/shallow").write_text(head + "\n", encoding="ascii")
        self.assertIsNone(self.classify(head))


if __name__ == "__main__":
    unittest.main()
