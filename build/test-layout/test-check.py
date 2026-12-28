# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Exercise the trial checks with realistic repository-relative paths."""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from check import CONFIG, ast_grep


class TestLayout(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        previous = Path.cwd()
        self.addCleanup(os.chdir, previous)
        os.chdir(directory.name)

    def write(self, path, source):
        file = Path(path)
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(source, encoding="utf-8")

    def run_trial(self, checker=CONFIG.with_name("check.py")):
        return subprocess.run(
            [sys.executable, checker],
            text=True, capture_output=True,
        )

    def test_scan_paths(self):
        launch = 'fn f() { Command::new(env!("CARGO_BIN_EXE_termframe")); }'
        test_module = "mod tests {}"
        self.write("tests/integration/support/nested/termframe.rs", launch)
        self.write("tests/integration/support_extra/termframe.rs", launch)
        self.write("src/nested/example.rs", test_module)
        self.write("src/launch_scope.rs", launch.replace("new(env!", "new(&env!"))
        self.write("src/lib.rs", "")
        self.write("src/main.rs", "")
        self.write("tools/task/src/main.rs", test_module)
        self.write("tests/example.rs", test_module)
        result = ast_grep(
            "scan", "--config", CONFIG, "--json=compact", "src", "tools", "tests",
            capture_output=True,
        )
        self.assertEqual(result.returncode, 1, result.stderr)
        matches = json.loads(result.stdout)
        self.assertCountEqual(
            (match["file"] for match in matches),
            [
                "tests/integration/support_extra/termframe.rs",
                "src/nested/example.rs",
                "tools/task/src/main.rs",
            ],
        )

        trial = self.run_trial()
        self.assertEqual(trial.returncode, 1, trial.stdout + trial.stderr)
        self.assertIn("tests/integration/support_extra/termframe.rs:1:", trial.stdout)
        self.assertIn("src/nested/example.rs:1:", trial.stdout)

    def write_clean_layout(self):
        self.write("src/lib.rs", "pub mod shared;")
        self.write("src/main.rs", "mod termination;")
        self.write("tools/task/src/lib.rs", "")
        self.write("tests/example.rs", "")

    def test_clean_trial(self):
        self.write_clean_layout()
        result = self.run_trial()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_rule_suite_failure(self):
        self.write_clean_layout()
        trial = Path("trial")
        shutil.copytree(CONFIG.parent, trial)
        self.write(
            "trial/tests/inline-tests-test.yml",
            "id: inline-tests\ninvalid:\n  - 'mod ordinary {}'\n",
        )
        result = self.run_trial(trial / "check.py")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("FAIL inline-tests", result.stdout)

    def test_missing_root(self):
        self.write("src/lib.rs", "pub mod shared;")
        self.write("tools/task/src/lib.rs", "")
        self.write("tests/example.rs", "")
        result = self.run_trial()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("src/main.rs", result.stderr)

    def test_root_inventory(self):
        self.write("src/lib.rs", "pub mod shared; mod separate; mod outer { mod private; } pub mod r#type;")
        self.write(
            "src/main.rs",
            "#[cfg(unix)] mod /* comment */ r#shared; mod termination; mod private {}\n"
            '#[path = "binary_separate.rs"]\n'
            "// ast-grep-ignore: root-module\n"
            "mod separate;\n"
            "mod r#type;\n",
        )
        self.write("tools/task/src/lib.rs", "")
        self.write("tests/example.rs", "")
        result = self.run_trial()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(
            result.stderr.strip(),
            "src/main.rs:1:32-40: Replace the module declaration with imports "
            "from termframe::r#shared.\n"
            "src/main.rs:5:5-11: Replace the module declaration with imports "
            "from termframe::r#type.",
        )


if __name__ == "__main__":
    unittest.main()
