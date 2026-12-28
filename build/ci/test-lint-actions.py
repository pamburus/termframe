# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Verify which scan outcomes block CI without invoking Git or the linters."""

from pathlib import Path
import runpy
import unittest
from unittest.mock import patch

scan = runpy.run_path(str(Path(__file__).with_name("lint-actions.py")))["scan"]


class ScanTests(unittest.TestCase):
    @patch("subprocess.check_output", return_value=b"example script.sh\0")
    @patch("subprocess.run")
    def test_scan_status(self, run, _git):
        for status in (0, 1, 2, -9):
            with self.subTest(status=status):
                run.reset_mock()
                run.return_value.returncode = status
                if status in (0, 1):
                    scan(["shellcheck"], ["*.sh"])
                else:
                    with self.assertRaisesRegex(SystemExit, f"status {status}"):
                        scan(["shellcheck"], ["*.sh"])
                run.assert_called_once_with(["shellcheck", b"example script.sh"], check=False)

    @patch("subprocess.check_output", return_value=b"")
    @patch("subprocess.run")
    def test_empty_input_stops_before_scan(self, run, _git):
        with self.assertRaisesRegex(SystemExit, "No tracked inputs"):
            scan(["shellcheck"], ["*.sh"])
        run.assert_not_called()


if __name__ == "__main__":
    unittest.main()
