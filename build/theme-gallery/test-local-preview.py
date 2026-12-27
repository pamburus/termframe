# /// script
# requires-python = ">=3.12"
# dependencies = ["filelock==4.7.0"]
# ///
"""Check local staging and cleanup without opening a socket."""

from contextlib import chdir
import json
import runpy
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from filelock import FileLock, Timeout

import preview


class Preview(unittest.TestCase):
    def test_build_interrupt_propagates(self):
        with (
            patch("sys.argv", [preview.__file__, "guide-build"]),
            patch("signal.signal"),
            patch("subprocess.run", side_effect=KeyboardInterrupt),
            self.assertRaises(KeyboardInterrupt),
        ):
            runpy.run_path(preview.__file__, run_name="__main__")

    def test_private_book_and_cargo_artifact(self):
        with TemporaryDirectory() as root, chdir(root):
            shared = Path("target/guide")
            shared.mkdir(parents=True)
            stale = Path("target/debug/termframe")
            stale.parent.mkdir()
            stale.touch()
            target = Path("target/task-tools/preview").resolve()
            binary = target / "custom output/termframe"
            binary.parent.mkdir(parents=True)

            def render(snapshot, site, config):
                self.assertFalse(snapshot.is_relative_to(site.parent))
                self.assertEqual(snapshot.read_bytes(), b"worktree")
                binary.write_bytes(b"replacement")
                self.assertEqual(snapshot.read_bytes(), b"worktree")

            artifact = json.dumps({
                "reason": "compiler-artifact", "target": {"name": "termframe", "kind": ["bin"]},
                "executable": str(binary),
            }).encode()

            contender = FileLock(target / "build.lock", timeout=0)
            copy = preview.shutil.copy

            def snapshot(source, destination):
                with self.assertRaises(Timeout), contender:
                    self.fail("build lock released before snapshot")
                return copy(source, destination)

            def cargo(args):
                with self.assertRaises(Timeout), contender:
                    self.fail("build lock missing during Cargo")
                self.assertEqual(args[args.index("--target-dir") + 1], target)
                binary.write_bytes(b"worktree")
                stale.write_bytes(b"other checkout")
                return artifact

            def build(args, check):
                if args[1] == "build":
                    with contender:
                        binary.write_bytes(b"concurrent build")
                    self.assertEqual(args[2:4], ["doc", "--dest-dir"])
                    chapter = args[4] / "themes/index.html"
                    chapter.parent.mkdir(parents=True)
                    chapter.write_text("gallery")
                    shared.rmdir()  # A concurrent guide rebuild removes the shared output.

            with (
                patch.object(preview.shutil, "copy", side_effect=snapshot),
                patch.object(preview.subprocess, "run", side_effect=build),
                patch.object(preview.subprocess, "check_output", side_effect=cargo),
                patch.object(preview, "generate", side_effect=render) as generate,
                patch.object(preview, "ThreadingHTTPServer") as server,
            ):
                serve_forever = server.return_value.__enter__.return_value.serve_forever
                def interrupt():
                    root = Path(server.call_args.args[1].keywords["directory"])
                    self.assertEqual((root / "termframe/themes/index.html").read_text(), "gallery")
                    raise KeyboardInterrupt

                serve_forever.side_effect = interrupt
                preview.main("preview")
                serve_forever.assert_called_once_with()
                self.check_cleanup(generate, server)
                shared.mkdir()
                server.side_effect = OSError("bind failed")
                with self.assertRaises(OSError):
                    preview.main("preview")
                self.check_cleanup(generate, server)

    def check_cleanup(self, generate, server):
        actual, site, config = generate.call_args.args
        self.assertFalse(actual.parent.exists())
        address, handler = server.call_args.args
        self.assertEqual(address, ("127.0.0.1", 8000))
        self.assertEqual(site, Path(handler.keywords["directory"]).resolve() / "termframe")
        self.assertFalse(site.parent.exists())
        self.assertFalse(config.exists())


if __name__ == "__main__":
    unittest.main()
